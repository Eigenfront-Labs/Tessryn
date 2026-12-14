use std::any::Any;
use std::cell::RefCell;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::rc::Rc;

use tessryn_types::{Arena, ArenaId, RawId};

use crate::ReactiveError;

/// Effect passes allowed in one transaction before it is stopped as a loop.
const MAX_EFFECT_PASSES: u32 = 100;

mod sealed {
    use tessryn_types::{ArenaId, RawId};

    /// Internal key of a signal, memo or effect node.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct NodeKey(pub(crate) RawId);

    impl ArenaId for NodeKey {
        fn from_raw(raw: RawId) -> Self {
            Self(raw)
        }
        fn raw(self) -> RawId {
            self.0
        }
    }

    pub trait Sealed {
        fn node_key(self) -> NodeKey;
    }
}

use sealed::NodeKey;

/// The ID of an ownership scope. Disposing it disposes everything it owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScopeId(RawId);

impl ArenaId for ScopeId {
    fn from_raw(raw: RawId) -> Self {
        Self(raw)
    }
    fn raw(self) -> RawId {
        self.0
    }
}

/// A handle to a signal, memo or effect.
pub trait Handle: sealed::Sealed + Copy {
    /// What the handle points at, used in errors.
    const KIND: &'static str;
}

/// A handle whose value can be read: a [`Signal`] or a [`Memo`].
pub trait Readable: Handle {
    /// The value type.
    type Value: 'static;
}

macro_rules! typed_handle {
    ($name:ident, $kind:literal, $doc:literal) => {
        #[doc = $doc]
        pub struct $name<T> {
            key: NodeKey,
            _value: PhantomData<fn() -> T>,
        }

        impl<T> $name<T> {
            fn new(key: NodeKey) -> Self {
                Self {
                    key,
                    _value: PhantomData,
                }
            }
        }

        impl<T> Clone for $name<T> {
            fn clone(&self) -> Self {
                *self
            }
        }

        impl<T> Copy for $name<T> {}

        impl<T> PartialEq for $name<T> {
            fn eq(&self, other: &Self) -> bool {
                self.key == other.key
            }
        }

        impl<T> Eq for $name<T> {}

        impl<T> Hash for $name<T> {
            fn hash<H: Hasher>(&self, state: &mut H) {
                self.key.hash(state);
            }
        }

        impl<T> fmt::Debug for $name<T> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.key.0)
            }
        }

        impl<T> sealed::Sealed for $name<T> {
            fn node_key(self) -> NodeKey {
                self.key
            }
        }

        impl<T> Handle for $name<T> {
            const KIND: &'static str = $kind;
        }

        impl<T: 'static> Readable for $name<T> {
            type Value = T;
        }
    };
}

typed_handle!(
    Signal,
    "signal",
    "A writable reactive value owned by a scope."
);
typed_handle!(
    Memo,
    "memo",
    "A lazily computed, cached value derived from other signals and memos."
);

/// A handle to an effect: code that reruns after a transaction changes what it read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Effect {
    key: NodeKey,
}

impl sealed::Sealed for Effect {
    fn node_key(self) -> NodeKey {
        self.key
    }
}

impl Handle for Effect {
    const KIND: &'static str = "effect";
}

/// A handle to a watcher: a dependency set filled by [`Runtime::track`] that calls back
/// when something in it changes, without rerunning anything itself.
///
/// The frame scheduler uses one per node and phase, so a changed paint input marks only
/// paint dirty, and the work runs later, in the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Watcher {
    key: NodeKey,
}

impl sealed::Sealed for Watcher {
    fn node_key(self) -> NodeKey {
        self.key
    }
}

impl Handle for Watcher {
    const KIND: &'static str = "watcher";
}

/// Counters for tests and the inspector.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// Signals, memos and effects alive now.
    pub live_nodes: usize,
    /// Scopes alive now.
    pub live_scopes: usize,
    /// Memo computations since the runtime was created.
    pub memo_runs: u64,
    /// Effect runs since the runtime was created.
    pub effect_runs: u64,
    /// Committed transactions that changed at least one signal.
    pub version: u64,
}

type AnyValue = Rc<dyn Any>;
type ComputeFn = Rc<dyn Fn(&Runtime) -> AnyValue>;
type EffectFn = Rc<RefCell<dyn FnMut(&Runtime, ScopeId)>>;
type EqFn = fn(&dyn Any, &dyn Any) -> bool;
type NotifyFn = Rc<RefCell<dyn FnMut()>>;

fn eq_any<T: PartialEq + 'static>(a: &dyn Any, b: &dyn Any) -> bool {
    matches!((a.downcast_ref::<T>(), b.downcast_ref::<T>()), (Some(a), Some(b)) if a == b)
}

/// Clean: up to date. Check: an upstream memo may have changed. Dirty: must rerun.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Color {
    Clean,
    Check,
    Dirty,
}

enum Kind {
    Signal,
    Memo {
        compute: ComputeFn,
        eq: EqFn,
    },
    Effect {
        run: EffectFn,
        owner: ScopeId,
        order: u64,
        run_scope: Option<ScopeId>,
    },
    Watcher {
        notify: NotifyFn,
        order: u64,
    },
}

struct Node {
    kind: Kind,
    value: Option<AnyValue>,
    color: Color,
    sources: Vec<NodeKey>,
    observers: Vec<NodeKey>,
    computing: bool,
    /// The write counter when this signal was last written.
    written_at: u64,
}

impl Node {
    fn new(kind: Kind, value: Option<AnyValue>, color: Color) -> Self {
        Self {
            kind,
            value,
            color,
            sources: Vec::new(),
            observers: Vec::new(),
            computing: false,
            written_at: 0,
        }
    }

    fn is_memo(&self) -> bool {
        matches!(self.kind, Kind::Memo { .. })
    }
}

#[derive(Default)]
struct ScopeData {
    parent: Option<ScopeId>,
    children: Vec<ScopeId>,
    nodes: Vec<NodeKey>,
    cleanups: Vec<Box<dyn FnOnce()>>,
}

/// Reads made while a memo or effect runs are collected in its frame.
struct Frame {
    node: Option<NodeKey>,
    sources: Vec<NodeKey>,
    derived: bool,
}

#[derive(Default)]
struct Inner {
    nodes: Arena<Node, NodeKey>,
    scopes: Arena<ScopeData, ScopeId>,
    frames: Vec<Frame>,
    batch_depth: u32,
    pending: Vec<NodeKey>,
    flushing: bool,
    changed: bool,
    next_order: u64,
    writes: u64,
    stats: Stats,
    errors: Vec<ReactiveError>,
}

/// Owns all reactive state for one UI owner. Single-threaded by design.
#[derive(Default)]
pub struct Runtime {
    inner: RefCell<Inner>,
}

impl fmt::Debug for Runtime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Runtime")
            .field("stats", &self.stats())
            .finish()
    }
}

fn stale(kind: &'static str) -> ReactiveError {
    ReactiveError::StaleHandle { kind }
}

/// Pops a tracking frame even if user code panics, so the runtime stays usable.
struct Tracking<'a> {
    rt: &'a Runtime,
    key: Option<NodeKey>,
    derived: bool,
    done: bool,
}

impl<'a> Tracking<'a> {
    fn start(rt: &'a Runtime, key: Option<NodeKey>, derived: bool) -> Self {
        rt.inner.borrow_mut().frames.push(Frame {
            node: key,
            sources: Vec::new(),
            derived,
        });
        Self {
            rt,
            key,
            derived,
            done: false,
        }
    }

    fn finish(mut self) -> Vec<NodeKey> {
        self.done = true;
        self.rt
            .inner
            .borrow_mut()
            .frames
            .pop()
            .map(|f| f.sources)
            .unwrap_or_default()
    }
}

impl Drop for Tracking<'_> {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        if let Ok(mut inner) = self.rt.inner.try_borrow_mut() {
            inner.frames.pop();
            if let Some(node) = self.key.and_then(|k| inner.nodes.get_mut(k)) {
                node.computing = false;
                if self.derived {
                    node.color = Color::Dirty;
                }
            }
        }
    }
}

struct DepthGuard<'a>(&'a Runtime);

impl Drop for DepthGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.0.inner.try_borrow_mut() {
            inner.batch_depth -= 1;
        }
    }
}

struct FlushGuard<'a>(&'a Runtime);

impl Drop for FlushGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.0.inner.try_borrow_mut() {
            inner.flushing = false;
            if inner.changed {
                inner.changed = false;
                inner.stats.version += 1;
            }
        }
    }
}

impl Runtime {
    /// An empty runtime.
    pub fn new() -> Self {
        Self::default()
    }

    // ----- scopes -----

    /// Creates a scope with no parent.
    pub fn root_scope(&self) -> ScopeId {
        self.inner.borrow_mut().scopes.insert(ScopeData::default())
    }

    /// Creates a scope owned by `parent`. Disposing the parent disposes it.
    pub fn child_scope(&self, parent: ScopeId) -> Result<ScopeId, ReactiveError> {
        let mut inner = self.inner.borrow_mut();
        if !inner.scopes.contains(parent) {
            return Err(stale("scope"));
        }
        let id = inner.scopes.insert(ScopeData {
            parent: Some(parent),
            children: Vec::new(),
            nodes: Vec::new(),
            cleanups: Vec::new(),
        });
        if let Some(p) = inner.scopes.get_mut(parent) {
            p.children.push(id);
        }
        Ok(id)
    }

    /// Whether the scope is still alive.
    pub fn is_scope_alive(&self, scope: ScopeId) -> bool {
        self.inner.borrow().scopes.contains(scope)
    }

    /// Registers code to run when the scope is disposed. Cleanups run child scopes
    /// first, then in reverse registration order.
    pub fn on_cleanup(
        &self,
        scope: ScopeId,
        cleanup: impl FnOnce() + 'static,
    ) -> Result<(), ReactiveError> {
        let mut inner = self.inner.borrow_mut();
        let data = inner.scopes.get_mut(scope).ok_or(stale("scope"))?;
        data.cleanups.push(Box::new(cleanup));
        Ok(())
    }

    /// Disposes the scope and everything it owns: child scopes, signals, memos and
    /// effects. Cleanups run, subscriptions are removed and every handle becomes stale.
    pub fn dispose_scope(&self, scope: ScopeId) -> Result<(), ReactiveError> {
        let data = {
            let mut inner = self.inner.borrow_mut();
            let data = inner.scopes.remove(scope).ok_or(stale("scope"))?;
            if let Some(parent) = data.parent.and_then(|p| inner.scopes.get_mut(p)) {
                parent.children.retain(|c| *c != scope);
            }
            data
        };
        self.teardown(data);
        Ok(())
    }

    fn teardown(&self, data: ScopeData) {
        for child in data.children.iter().rev() {
            let child_data = self.inner.borrow_mut().scopes.remove(*child);
            if let Some(child_data) = child_data {
                self.teardown(child_data);
            }
        }
        for cleanup in data.cleanups.into_iter().rev() {
            cleanup();
        }
        for key in data.nodes {
            self.remove_node(key);
        }
    }

    fn remove_node(&self, key: NodeKey) {
        let removed = {
            let mut inner = self.inner.borrow_mut();
            let Inner { nodes, pending, .. } = &mut *inner;
            let Some(node) = nodes.remove(key) else {
                return;
            };
            for s in &node.sources {
                if let Some(n) = nodes.get_mut(*s) {
                    n.observers.retain(|o| *o != key);
                }
            }
            for o in &node.observers {
                if let Some(n) = nodes.get_mut(*o) {
                    n.sources.retain(|s| *s != key);
                }
            }
            pending.retain(|k| *k != key);
            node
        };
        // Dropped outside the borrow: user values and closures may run arbitrary drop code.
        if let Kind::Effect {
            run_scope: Some(scope),
            ..
        } = removed.kind
        {
            let _ = self.dispose_scope(scope);
        }
    }

    // ----- creation -----

    fn add_node(&self, scope: ScopeId, node: Node) -> Result<NodeKey, ReactiveError> {
        let mut inner = self.inner.borrow_mut();
        if !inner.scopes.contains(scope) {
            return Err(stale("scope"));
        }
        let key = inner.nodes.insert(node);
        if let Some(data) = inner.scopes.get_mut(scope) {
            data.nodes.push(key);
        }
        Ok(key)
    }

    /// Creates a signal owned by `scope`.
    pub fn signal<T: 'static>(&self, scope: ScopeId, value: T) -> Result<Signal<T>, ReactiveError> {
        let node = Node::new(Kind::Signal, Some(Rc::new(value)), Color::Clean);
        self.add_node(scope, node).map(Signal::new)
    }

    /// Creates a memo owned by `scope`. It computes on first read and recomputes only
    /// when something it read has changed. `compute` must not write signals.
    pub fn memo<T: PartialEq + 'static>(
        &self,
        scope: ScopeId,
        compute: impl Fn(&Runtime) -> T + 'static,
    ) -> Result<Memo<T>, ReactiveError> {
        let compute: ComputeFn = Rc::new(move |rt| Rc::new(compute(rt)) as AnyValue);
        let node = Node::new(
            Kind::Memo {
                compute,
                eq: eq_any::<T>,
            },
            None,
            Color::Dirty,
        );
        self.add_node(scope, node).map(Memo::new)
    }

    /// Creates an effect owned by `scope`. It runs once now (or when the current
    /// transaction commits), then after each transaction that changes what it read.
    ///
    /// Each run gets a fresh child scope, disposed before the next run and when the
    /// effect is disposed, so cleanups registered on it run at the right time.
    pub fn effect(
        &self,
        scope: ScopeId,
        run: impl FnMut(&Runtime, ScopeId) + 'static,
    ) -> Result<Effect, ReactiveError> {
        let order = {
            let mut inner = self.inner.borrow_mut();
            inner.next_order += 1;
            inner.next_order
        };
        let run: EffectFn = Rc::new(RefCell::new(run));
        let node = Node::new(
            Kind::Effect {
                run,
                owner: scope,
                order,
                run_scope: None,
            },
            None,
            Color::Dirty,
        );
        let key = self.add_node(scope, node)?;
        self.inner.borrow_mut().pending.push(key);
        self.flush_if_idle()?;
        Ok(Effect { key })
    }

    /// Creates a watcher owned by `scope`. `notify` is called after a transaction
    /// changes anything read by the watcher's latest [`track`](Self::track) call. It
    /// keeps the same dependencies until the next `track`.
    pub fn watcher(
        &self,
        scope: ScopeId,
        notify: impl FnMut() + 'static,
    ) -> Result<Watcher, ReactiveError> {
        let order = {
            let mut inner = self.inner.borrow_mut();
            inner.next_order += 1;
            inner.next_order
        };
        let notify: NotifyFn = Rc::new(RefCell::new(notify));
        let node = Node::new(Kind::Watcher { notify, order }, None, Color::Clean);
        self.add_node(scope, node).map(|key| Watcher { key })
    }

    /// Runs `f`, replacing the watcher's dependencies with what `f` reads. `f` is
    /// read-only: writing a signal inside it fails with
    /// [`ReactiveError::WriteDuringDerivation`], like a memo.
    pub fn track<U>(
        &self,
        watcher: Watcher,
        f: impl FnOnce(&Runtime) -> U,
    ) -> Result<U, ReactiveError> {
        {
            let mut inner = self.inner.borrow_mut();
            let node = inner.nodes.get_mut(watcher.key).ok_or(stale("watcher"))?;
            node.color = Color::Clean;
        }
        let tracking = Tracking::start(self, Some(watcher.key), true);
        let out = f(self);
        let sources = tracking.finish();
        replace_sources(&mut self.inner.borrow_mut().nodes, watcher.key, sources);
        Ok(out)
    }

    // ----- reads -----

    /// The current value, tracked as a dependency when called from a memo or effect.
    pub fn try_get<R: Readable>(&self, handle: R) -> Result<R::Value, ReactiveError>
    where
        R::Value: Clone,
    {
        self.try_with(handle, R::Value::clone)
    }

    /// Like [`try_get`](Self::try_get), but panics on a stale handle or a cycle.
    ///
    /// # Panics
    ///
    /// If the handle is stale or a memo depends on itself.
    #[track_caller]
    pub fn get<R: Readable>(&self, handle: R) -> R::Value
    where
        R::Value: Clone,
    {
        match self.try_get(handle) {
            Ok(value) => value,
            Err(e) => panic!("{e} ({})", e.code()),
        }
    }

    /// Calls `f` with a reference to the current value, without cloning it. Tracked like
    /// [`try_get`](Self::try_get).
    pub fn try_with<R: Readable, U>(
        &self,
        handle: R,
        f: impl FnOnce(&R::Value) -> U,
    ) -> Result<U, ReactiveError> {
        let value = self.read_node(handle.node_key(), R::KIND)?;
        let typed = value
            .downcast_ref::<R::Value>()
            .expect("a typed handle always matches its stored value");
        Ok(f(typed))
    }

    /// Runs `f` without tracking its reads.
    pub fn untrack<U>(&self, f: impl FnOnce(&Runtime) -> U) -> U {
        let tracking = Tracking::start(self, None, false);
        let out = f(self);
        tracking.finish();
        out
    }

    /// The current value without tracking it as a dependency.
    pub fn peek<R: Readable>(&self, handle: R) -> Result<R::Value, ReactiveError>
    where
        R::Value: Clone,
    {
        self.untrack(|rt| rt.try_get(handle))
    }

    fn read_node(&self, key: NodeKey, kind: &'static str) -> Result<AnyValue, ReactiveError> {
        self.refresh(key, kind)?;
        let mut inner = self.inner.borrow_mut();
        let Inner { nodes, frames, .. } = &mut *inner;
        let value = nodes
            .get(key)
            .and_then(|n| n.value.clone())
            .ok_or(stale(kind))?;
        if let Some(frame) = frames.last_mut()
            && frame.node.is_some()
            && !frame.sources.contains(&key)
        {
            frame.sources.push(key);
        }
        Ok(value)
    }

    /// Brings a memo up to date. Signals are always up to date.
    fn refresh(&self, key: NodeKey, kind: &'static str) -> Result<(), ReactiveError> {
        let is_memo = {
            let mut inner = self.inner.borrow_mut();
            let node = inner.nodes.get(key).ok_or(stale(kind))?;
            let (computing, is_memo) = (node.computing, node.is_memo());
            if computing {
                inner.errors.push(ReactiveError::Cycle);
                return Err(ReactiveError::Cycle);
            }
            is_memo
        };
        if is_memo && self.needs_run(key)? {
            self.recompute_memo(key);
        }
        Ok(())
    }

    /// Resolves a `Check` node by refreshing its memo sources. Returns whether the node
    /// must rerun.
    fn needs_run(&self, key: NodeKey) -> Result<bool, ReactiveError> {
        let (color, sources) = {
            let inner = self.inner.borrow();
            let Some(node) = inner.nodes.get(key) else {
                return Ok(false);
            };
            let sources = if node.color == Color::Check {
                node.sources.clone()
            } else {
                Vec::new()
            };
            (node.color, sources)
        };
        match color {
            Color::Clean => Ok(false),
            Color::Dirty => Ok(true),
            Color::Check => {
                for source in sources {
                    let source_is_memo = self
                        .inner
                        .borrow()
                        .nodes
                        .get(source)
                        .is_some_and(Node::is_memo);
                    if source_is_memo {
                        self.refresh(source, "memo")?;
                    }
                    if self.color(key) == Some(Color::Dirty) {
                        return Ok(true);
                    }
                }
                if let Some(node) = self.inner.borrow_mut().nodes.get_mut(key) {
                    node.color = Color::Clean;
                }
                Ok(false)
            }
        }
    }

    fn color(&self, key: NodeKey) -> Option<Color> {
        self.inner.borrow().nodes.get(key).map(|n| n.color)
    }

    fn recompute_memo(&self, key: NodeKey) {
        let compute = {
            let mut inner = self.inner.borrow_mut();
            let Some(node) = inner.nodes.get_mut(key) else {
                return;
            };
            node.computing = true;
            node.color = Color::Clean;
            let Kind::Memo { compute, .. } = &node.kind else {
                return;
            };
            compute.clone()
        };
        let tracking = Tracking::start(self, Some(key), true);
        let value = compute(self);
        let sources = tracking.finish();

        let mut inner = self.inner.borrow_mut();
        inner.stats.memo_runs += 1;
        let nodes = &mut inner.nodes;
        if !nodes.contains(key) {
            return;
        }
        replace_sources(nodes, key, sources);
        let Some(node) = nodes.get_mut(key) else {
            return;
        };
        node.computing = false;
        let changed = match (&node.value, &node.kind) {
            (Some(old), Kind::Memo { eq, .. }) => !eq(&**old, &*value),
            _ => true,
        };
        node.value = Some(value);
        if changed {
            let observers = node.observers.clone();
            for o in observers {
                if let Some(n) = nodes.get_mut(o)
                    && n.color == Color::Check
                {
                    n.color = Color::Dirty;
                }
            }
        }
    }

    // ----- writes -----

    /// Sets a signal. Returns `false` and changes nothing if the value is equal to the
    /// current one. Outside [`batch`](Self::batch), effects run before this returns.
    pub fn set<T: PartialEq + 'static>(
        &self,
        signal: Signal<T>,
        value: T,
    ) -> Result<bool, ReactiveError> {
        self.check_writable(signal.key)?;
        let same = {
            let inner = self.inner.borrow();
            inner
                .nodes
                .get(signal.key)
                .and_then(|n| n.value.as_ref())
                .and_then(|v| v.downcast_ref::<T>())
                == Some(&value)
        };
        if same {
            return Ok(false);
        }
        self.store(signal.key, Rc::new(value))?;
        Ok(true)
    }

    /// Sets a signal and notifies readers even if the value is unchanged, for types
    /// without `PartialEq`.
    pub fn set_forced<T: 'static>(&self, signal: Signal<T>, value: T) -> Result<(), ReactiveError> {
        self.check_writable(signal.key)?;
        self.store(signal.key, Rc::new(value))
    }

    /// Changes a signal in place through a copy, then sets it like [`set`](Self::set).
    /// The read isn't tracked.
    pub fn update<T: Clone + PartialEq + 'static>(
        &self,
        signal: Signal<T>,
        f: impl FnOnce(&mut T),
    ) -> Result<bool, ReactiveError> {
        let mut value = self.peek(signal)?;
        f(&mut value);
        self.set(signal, value)
    }

    fn check_writable(&self, key: NodeKey) -> Result<(), ReactiveError> {
        let mut inner = self.inner.borrow_mut();
        if inner.frames.iter().any(|f| f.derived) {
            inner.errors.push(ReactiveError::WriteDuringDerivation);
            return Err(ReactiveError::WriteDuringDerivation);
        }
        if !inner.nodes.contains(key) {
            return Err(stale("signal"));
        }
        Ok(())
    }

    fn store(&self, key: NodeKey, value: AnyValue) -> Result<(), ReactiveError> {
        {
            let mut inner = self.inner.borrow_mut();
            inner.writes += 1;
            let writes = inner.writes;
            let node = inner.nodes.get_mut(key).ok_or(stale("signal"))?;
            node.value = Some(value);
            node.written_at = writes;
            inner.changed = true;
            mark_observers(&mut inner, key);
        }
        self.flush_if_idle()
    }

    /// Runs `f` as one transaction: effects run once, after `f` returns, however many
    /// signals it wrote. Nested batches join the outer one.
    pub fn batch<U>(&self, f: impl FnOnce(&Runtime) -> U) -> Result<U, ReactiveError> {
        self.inner.borrow_mut().batch_depth += 1;
        let guard = DepthGuard(self);
        let out = f(self);
        drop(guard);
        self.flush_if_idle()?;
        Ok(out)
    }

    // ----- effects -----

    fn flush_if_idle(&self) -> Result<(), ReactiveError> {
        let idle = {
            let inner = self.inner.borrow();
            inner.batch_depth == 0 && !inner.flushing
        };
        if idle { self.flush() } else { Ok(()) }
    }

    fn flush(&self) -> Result<(), ReactiveError> {
        self.inner.borrow_mut().flushing = true;
        let guard = FlushGuard(self);
        let result = self.run_pending_effects();
        if let Err(e) = &result {
            let mut inner = self.inner.borrow_mut();
            let Inner {
                nodes,
                pending,
                errors,
                ..
            } = &mut *inner;
            for key in pending.drain(..) {
                if let Some(n) = nodes.get_mut(key) {
                    n.color = Color::Clean;
                }
            }
            errors.push(e.clone());
        }
        drop(guard);
        result
    }

    fn run_pending_effects(&self) -> Result<(), ReactiveError> {
        let mut passes = 0;
        loop {
            let mut batch = std::mem::take(&mut self.inner.borrow_mut().pending);
            if batch.is_empty() {
                return Ok(());
            }
            passes += 1;
            if passes > MAX_EFFECT_PASSES {
                self.inner.borrow_mut().pending = batch;
                return Err(ReactiveError::EffectLoop {
                    passes: MAX_EFFECT_PASSES,
                });
            }
            {
                let inner = self.inner.borrow();
                batch.sort_by_key(|k| match inner.nodes.get(*k).map(|n| &n.kind) {
                    Some(Kind::Effect { order, .. } | Kind::Watcher { order, .. }) => *order,
                    _ => u64::MAX,
                });
                batch.dedup();
            }
            for key in batch {
                if self.needs_run(key)? {
                    self.run_pending(key);
                }
            }
        }
    }

    fn run_pending(&self, key: NodeKey) {
        let notify = {
            let mut inner = self.inner.borrow_mut();
            let Some(node) = inner.nodes.get_mut(key) else {
                return;
            };
            match &node.kind {
                Kind::Watcher { notify, .. } => {
                    node.color = Color::Clean;
                    notify.clone()
                }
                _ => {
                    drop(inner);
                    return self.run_effect(key);
                }
            }
        };
        (notify.borrow_mut())();
    }

    fn run_effect(&self, key: NodeKey) {
        let (run, owner, old_scope, started_at) = {
            let mut inner = self.inner.borrow_mut();
            let started_at = inner.writes;
            let Some(node) = inner.nodes.get_mut(key) else {
                return;
            };
            node.color = Color::Clean;
            let Kind::Effect {
                run,
                owner,
                run_scope,
                ..
            } = &mut node.kind
            else {
                return;
            };
            (run.clone(), *owner, run_scope.take(), started_at)
        };
        if let Some(scope) = old_scope {
            let _ = self.dispose_scope(scope);
        }
        let Ok(scope) = self.child_scope(owner) else {
            return;
        };
        if let Some(Kind::Effect { run_scope, .. }) = self
            .inner
            .borrow_mut()
            .nodes
            .get_mut(key)
            .map(|n| &mut n.kind)
        {
            *run_scope = Some(scope);
        }
        let tracking = Tracking::start(self, Some(key), false);
        (run.borrow_mut())(self, scope);
        let sources = tracking.finish();
        let mut inner = self.inner.borrow_mut();
        inner.stats.effect_runs += 1;
        let Inner { nodes, pending, .. } = &mut *inner;
        // A signal read during this run and written later in the same run changed after
        // it was read, but the effect only subscribed now: queue it, as a later run would.
        let stale_read = sources
            .iter()
            .any(|s| nodes.get(*s).is_some_and(|n| n.written_at > started_at));
        replace_sources(nodes, key, sources);
        if stale_read
            && let Some(node) = nodes.get_mut(key)
            && node.color != Color::Dirty
        {
            node.color = Color::Dirty;
            pending.push(key);
        }
    }

    // ----- inspection -----

    /// Whether the handle still refers to a live node.
    pub fn is_alive<H: Handle>(&self, handle: H) -> bool {
        self.inner.borrow().nodes.contains(handle.node_key())
    }

    /// How many memos and effects currently depend on this node.
    pub fn observer_count<H: Handle>(&self, handle: H) -> Result<usize, ReactiveError> {
        self.inner
            .borrow()
            .nodes
            .get(handle.node_key())
            .map(|n| n.observers.len())
            .ok_or(stale(H::KIND))
    }

    /// How many signals and memos this node read on its last run.
    pub fn source_count<H: Handle>(&self, handle: H) -> Result<usize, ReactiveError> {
        self.inner
            .borrow()
            .nodes
            .get(handle.node_key())
            .map(|n| n.sources.len())
            .ok_or(stale(H::KIND))
    }

    /// Counters for tests and the inspector.
    pub fn stats(&self) -> Stats {
        let inner = self.inner.borrow();
        Stats {
            live_nodes: inner.nodes.len(),
            live_scopes: inner.scopes.len(),
            ..inner.stats
        }
    }

    /// Errors found during the last operations, including those caught inside memos
    /// that handled them (a cycle read with `try_get`, for example). Clears the list.
    pub fn take_errors(&self) -> Vec<ReactiveError> {
        std::mem::take(&mut self.inner.borrow_mut().errors)
    }
}

/// Replaces a node's dependencies with the set read on its latest run, updating the
/// reverse edges so dropped dependencies no longer notify it.
fn replace_sources(nodes: &mut Arena<Node, NodeKey>, key: NodeKey, mut new: Vec<NodeKey>) {
    new.retain(|s| nodes.contains(*s));
    let Some(node) = nodes.get_mut(key) else {
        return;
    };
    let old = std::mem::replace(&mut node.sources, new.clone());
    for s in &old {
        if !new.contains(s)
            && let Some(n) = nodes.get_mut(*s)
        {
            n.observers.retain(|o| *o != key);
        }
    }
    for s in &new {
        if !old.contains(s)
            && let Some(n) = nodes.get_mut(*s)
        {
            n.observers.push(key);
        }
    }
}

/// Marks a changed signal's direct readers dirty and everything further downstream
/// `Check`, queueing effects as they are reached.
fn mark_observers(inner: &mut Inner, source: NodeKey) {
    let Inner { nodes, pending, .. } = inner;
    let mut stack: Vec<(NodeKey, Color)> = nodes
        .get(source)
        .map(|n| n.observers.iter().map(|o| (*o, Color::Dirty)).collect())
        .unwrap_or_default();
    while let Some((key, color)) = stack.pop() {
        let Some(node) = nodes.get_mut(key) else {
            continue;
        };
        if node.color >= color {
            continue;
        }
        let was_clean = node.color == Color::Clean;
        node.color = color;
        if was_clean {
            if matches!(node.kind, Kind::Effect { .. } | Kind::Watcher { .. }) {
                pending.push(key);
            }
            stack.extend(node.observers.iter().map(|o| (*o, Color::Check)));
        }
    }
}
