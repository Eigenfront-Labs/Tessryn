use std::any::Any;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};

use tessryn_layout::{Constraints, FixedAdvance, Geometry, LayoutSpec, LayoutTree, TextMeasurer};
use tessryn_reactivity::{ReactiveError, Runtime, ScopeId, Signal, Watcher};
use tessryn_scene::{Damage, Drawing, Group, Scene};
use tessryn_semantics::{Action, SemanticTree, Semantics};
use tessryn_types::{Arena, NodeId, Point, Rect, Size};

use crate::clock::FrameTime;
use crate::message::{Envelope, Sender};

/// Messages that can wait in the queue before senders get [`SendError::Full`](crate::SendError::Full).
const MESSAGE_QUEUE_CAPACITY: usize = 1024;

/// The phases of a frame, in the order they run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Phase {
    /// Running content functions and reconciling children.
    Compose,
    /// Measuring and placing.
    Layout,
    /// Producing scene content.
    Paint,
    /// Producing accessibility data.
    Semantics,
}

impl Phase {
    /// Every phase, in order.
    pub const ALL: [Phase; 4] = [
        Phase::Compose,
        Phase::Layout,
        Phase::Paint,
        Phase::Semantics,
    ];

    /// The phase's lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Compose => "compose",
            Phase::Layout => "layout",
            Phase::Paint => "paint",
            Phase::Semantics => "semantics",
        }
    }

    fn index(self) -> usize {
        self as usize
    }

    /// The slot for a layout, paint or semantics function. Compose has none.
    fn work_slot(self) -> Option<usize> {
        match self {
            Phase::Compose => None,
            other => Some(other.index() - 1),
        }
    }
}

/// A sibling key that keeps a child's identity, and its state, when the list changes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    /// A numeric key, such as a database ID.
    Int(i64),
    /// A text key.
    Str(Rc<str>),
}

impl From<&str> for Key {
    fn from(s: &str) -> Self {
        Key::Str(s.into())
    }
}

impl From<String> for Key {
    fn from(s: String) -> Self {
        Key::Str(s.into())
    }
}

impl From<i64> for Key {
    fn from(n: i64) -> Self {
        Key::Int(n)
    }
}

impl From<i32> for Key {
    fn from(n: i32) -> Self {
        Key::Int(n.into())
    }
}

impl From<u32> for Key {
    fn from(n: u32) -> Self {
        Key::Int(n.into())
    }
}

/// How a child is matched with its previous self when its parent recomposes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Ident {
    /// The n-th unkeyed child, of this kind. State follows the position, so dynamic
    /// lists need keys.
    Slot { index: usize, kind: &'static str },
    /// A keyed child of this kind. State follows the key.
    Keyed { key: Key, kind: &'static str },
}

/// A problem found while building a frame. Codes are stable; messages may change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreDiagnostic {
    /// Stable code, such as `compose.duplicate-key`.
    pub code: &'static str,
    /// Human-readable explanation.
    pub message: String,
    /// The node involved, when there is one.
    pub node: Option<NodeId>,
}

/// What one frame did. Counters are per frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FrameReport {
    /// Frame number, starting at 1.
    pub frame: u64,
    /// The frame's timestamp.
    pub time: FrameTime,
    /// The reactive transaction version after the frame.
    pub version: u64,
    /// Content functions run.
    pub composed: usize,
    /// Nodes measured by the layout engine. Clean nodes whose constraints didn't change
    /// are reused and not counted.
    pub laid_out: usize,
    /// Paint functions run.
    pub painted: usize,
    /// Semantics functions run.
    pub semantics_updated: usize,
    /// Whether the scene differs from the last frame's, so the host must render and
    /// present.
    pub scene_changed: bool,
    /// The part of the surface that changed. [`Damage::Full`] on the first frame and
    /// after a resize.
    pub damage: Damage,
    /// Whether any semantics output changed, so the accessibility tree must update.
    pub semantics_changed: bool,
    /// Nodes created.
    pub mounted: usize,
    /// Nodes removed, with their state, effects and message handlers.
    pub unmounted: usize,
    /// Effects started after the frame committed.
    pub effects_started: usize,
    /// Messages delivered to live handlers.
    pub messages_delivered: usize,
    /// Messages dropped because their node was unmounted.
    pub messages_dropped: usize,
}

impl FrameReport {
    /// Whether the frame did any phase work at all.
    pub fn did_work(&self) -> bool {
        self.composed + self.laid_out + self.painted + self.semantics_updated > 0
    }
}

type ContentFn = Rc<dyn Fn(&mut ComposeCx<'_>)>;
type ActionFn = Rc<dyn Fn(&Runtime, &ActionEvent)>;

/// An action delivered to a node's handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionEvent {
    /// What to do.
    pub action: Action,
    /// The new text, for [`Action::SetText`].
    pub text: Option<String>,
}

/// User input, in the form every host and the test harness hand to
/// [`Composer::dispatch`], so tests exercise the same routing as real devices.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// A tap or click at a point in root coordinates. It goes to the top-most enabled
    /// node with semantic actions under the point, as [`Composer::hit_test`] finds it,
    /// which receives [`Action::Activate`] or, failing that, [`Action::Toggle`].
    Tap(Point),
    /// An action sent straight to a node, as a screen reader or keyboard does.
    Action {
        /// The target.
        node: NodeId,
        /// What to do.
        action: Action,
        /// The new text, for [`Action::SetText`].
        text: Option<String>,
    },
}

/// What [`Composer::dispatch`] did with an input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dispatch {
    /// A handler ran.
    Handled {
        /// The node whose handler ran.
        node: NodeId,
        /// The action it received.
        action: Action,
    },
    /// Nothing actionable is under the tap.
    NoTarget,
    /// The target node was removed.
    StaleNode,
    /// The target is disabled, so nothing ran.
    Disabled {
        /// The target.
        node: NodeId,
    },
    /// The target has no handler for the action.
    Unhandled {
        /// The target.
        node: NodeId,
        /// The action nobody handles there.
        action: Action,
    },
}
/// Layout, paint or semantics work. Paint gets the node's laid-out size.
type WorkFn = Rc<dyn Fn(&Runtime, Size) -> Rc<dyn Any>>;
type EqFn = fn(&dyn Any, &dyn Any) -> bool;
type Handler = Rc<dyn Fn(&Runtime, Box<dyn Any + Send>)>;
type PendingEffect = (NodeId, Box<dyn FnMut(&Runtime, ScopeId)>);

fn eq_any<T: PartialEq + 'static>(a: &dyn Any, b: &dyn Any) -> bool {
    matches!((a.downcast_ref::<T>(), b.downcast_ref::<T>()), (Some(a), Some(b)) if a == b)
}

/// Layout, paint or semantics work for one node, with its own dependency tracking.
struct WorkSlot {
    run: WorkFn,
    eq: EqFn,
    watcher: Watcher,
    output: Option<Rc<dyn Any>>,
}

struct NodeData {
    kind: &'static str,
    ident: Ident,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
    depth: u32,
    scope: ScopeId,
    content: Option<ContentFn>,
    compose_watcher: Option<Watcher>,
    work: [Option<WorkSlot>; 3],
    remembered: Vec<Box<dyn Any>>,
    effects: usize,
    senders: Vec<Box<dyn Any>>,
    handlers: Vec<u64>,
    actions: Vec<(Action, ActionFn)>,
}

/// Nodes waiting for each phase. Watchers add to it when their inputs change.
#[derive(Default)]
struct Dirty {
    phases: [Vec<NodeId>; 4],
    waker: Option<Rc<dyn Fn()>>,
    requests: u64,
}

impl Dirty {
    fn is_empty(&self) -> bool {
        self.phases.iter().all(Vec::is_empty)
    }

    fn mark(&mut self, node: NodeId, phase: Phase) {
        let was_empty = self.is_empty();
        self.phases[phase.index()].push(node);
        if was_empty {
            self.requests += 1;
            if let Some(waker) = &self.waker {
                waker();
            }
        }
    }

    fn take(&mut self, phase: Phase) -> Vec<NodeId> {
        std::mem::take(&mut self.phases[phase.index()])
    }
}

struct Tree {
    nodes: Arena<NodeData, NodeId>,
    dirty: Rc<RefCell<Dirty>>,
    pending_effects: Vec<PendingEffect>,
    handlers: HashMap<u64, (NodeId, Handler)>,
    next_handler: u64,
    tx: SyncSender<Envelope>,
    queued: Arc<AtomicUsize>,
    diagnostics: Vec<CoreDiagnostic>,
    report: FrameReport,
    layout: LayoutTree,
    viewport: Constraints,
    text: Box<dyn TextMeasurer>,
    /// Lazy lists and the viewport height their last composition used.
    lazy: HashMap<NodeId, f32>,
    root: Option<NodeId>,
    /// The last committed scene; `None` before the first frame.
    scene: Option<Arc<Scene>>,
    /// Set when the tree's shape or a layout spec changed, which can change the scene
    /// without any paint output changing or any node moving.
    scene_dirty: bool,
    /// The report of the last finished frame.
    last_report: FrameReport,
}

impl Tree {
    fn mark(&self, node: NodeId, phase: Phase) {
        self.dirty.borrow_mut().mark(node, phase);
    }

    fn diagnose(&mut self, code: &'static str, node: Option<NodeId>, message: String) {
        self.diagnostics.push(CoreDiagnostic {
            code,
            message,
            node,
        });
    }

    /// Turns errors the runtime recorded during a phase into diagnostics for this node.
    fn collect_reactive_errors(&mut self, rt: &Runtime, node: NodeId, phase: Phase) {
        for error in rt.take_errors() {
            let (code, message) = match error {
                ReactiveError::WriteDuringDerivation => (
                    "phase.write-during-phase",
                    format!(
                        "state was written during {}; only event handlers, messages and effects may write",
                        phase.as_str()
                    ),
                ),
                other => (other.code(), other.to_string()),
            };
            self.diagnose(code, Some(node), message);
        }
    }

    fn watcher(&self, rt: &Runtime, scope: ScopeId, node: NodeId, phase: Phase) -> Watcher {
        let dirty = self.dirty.clone();
        rt.watcher(scope, move || dirty.borrow_mut().mark(node, phase))
            .expect("a node's scope is alive while the node is mounted")
    }
}

/// Owns the reactive runtime and the retained node tree, and builds frames.
pub struct Composer {
    rt: Runtime,
    tree: Tree,
    rx: Receiver<Envelope>,
    root: NodeId,
    frame: u64,
    last_time: Option<FrameTime>,
}

impl fmt::Debug for Composer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Composer")
            .field("frame", &self.frame)
            .field("nodes", &self.tree.nodes.len())
            .finish()
    }
}

impl Composer {
    /// A composer whose root node runs `content`. Nothing runs until the first frame.
    pub fn new(content: impl Fn(&mut ComposeCx<'_>) + 'static) -> Self {
        let rt = Runtime::new();
        let root_scope = rt.root_scope();
        let (tx, rx) = mpsc::sync_channel(MESSAGE_QUEUE_CAPACITY);
        let mut tree = Tree {
            nodes: Arena::new(),
            dirty: Rc::default(),
            pending_effects: Vec::new(),
            handlers: HashMap::new(),
            next_handler: 0,
            tx,
            queued: Arc::default(),
            diagnostics: Vec::new(),
            report: FrameReport::default(),
            layout: LayoutTree::new(),
            viewport: Constraints::UNBOUNDED,
            text: Box::new(FixedAdvance::default()),
            lazy: HashMap::new(),
            root: None,
            scene: None,
            scene_dirty: false,
            last_report: FrameReport::default(),
        };
        let root = create_node(
            &rt,
            &mut tree,
            "root",
            Ident::Slot {
                index: 0,
                kind: "root",
            },
            None,
            root_scope,
            0,
        );
        tree.root = Some(root);
        if let Some(node) = tree.nodes.get_mut(root) {
            node.content = Some(Rc::new(content));
        }
        tree.mark(root, Phase::Compose);
        Self {
            rt,
            tree,
            rx,
            root,
            frame: 0,
            last_time: None,
        }
    }

    /// The reactive runtime, for event handlers that write state between frames.
    pub fn rt(&self) -> &Runtime {
        &self.rt
    }

    /// The root node.
    pub fn root(&self) -> NodeId {
        self.root
    }

    /// Whether there is work for a frame: dirty phases or queued messages.
    pub fn needs_frame(&self) -> bool {
        !self.tree.dirty.borrow().is_empty() || self.tree.queued.load(Ordering::SeqCst) > 0
    }

    /// Registers the host's callback for "a frame is needed". It is called when the
    /// composer goes from idle to having dirty work, not once per change.
    pub fn set_frame_waker(&mut self, waker: impl Fn() + 'static) {
        self.tree.dirty.borrow_mut().waker = Some(Rc::new(waker));
    }

    /// How many times the composer went from idle to needing a frame.
    pub fn frame_requests(&self) -> u64 {
        self.tree.dirty.borrow().requests
    }

    /// Builds one frame: delivers queued messages, then runs composition, layout, paint
    /// and semantics for dirty nodes, then starts effects mounted in this frame.
    pub fn frame(&mut self, now: FrameTime) -> FrameReport {
        self.frame += 1;
        let time = match self.last_time {
            Some(last) if now < last => {
                self.tree.diagnose(
                    "frame.clock-went-backwards",
                    None,
                    format!("frame time {now:?} is earlier than the previous frame's {last:?}"),
                );
                last
            }
            _ => now,
        };
        self.last_time = Some(time);
        self.tree.report = FrameReport {
            frame: self.frame,
            time,
            ..FrameReport::default()
        };

        self.deliver_messages();
        let rt = &self.rt;
        let tree = &mut self.tree;
        run_compose(rt, tree);
        run_layout(rt, tree);
        for phase in [Phase::Paint, Phase::Semantics] {
            run_simple_phase(rt, tree, phase);
        }
        if tree.report.scene_changed || tree.scene_dirty || tree.scene.is_none() {
            tree.scene_dirty = false;
            commit_scene(tree);
        }
        for (node, effect) in std::mem::take(&mut tree.pending_effects) {
            let Some(scope) = tree.nodes.get(node).map(|n| n.scope) else {
                continue;
            };
            match rt.effect(scope, effect) {
                Ok(_) => tree.report.effects_started += 1,
                Err(e) => tree.diagnose(e.code(), Some(node), e.to_string()),
            }
        }
        tree.report.version = rt.stats().version;
        tree.last_report = tree.report.clone();
        tree.report.clone()
    }

    /// Delivers the messages queued when the frame started. A message sent by a handler
    /// during delivery waits for the next frame, so a handler that keeps sending can't
    /// hold one frame forever.
    fn deliver_messages(&mut self) {
        let waiting = self.tree.queued.load(Ordering::SeqCst);
        for _ in 0..waiting {
            let Ok((handler, payload)) = self.rx.try_recv() else {
                break;
            };
            self.tree.queued.fetch_sub(1, Ordering::SeqCst);
            let target = self
                .tree
                .handlers
                .get(&handler)
                .filter(|(node, _)| self.tree.nodes.contains(*node));
            let Some((node, handler)) = target.map(|(n, h)| (*n, h.clone())) else {
                self.tree.report.messages_dropped += 1;
                continue;
            };
            if let Err(e) = self.rt.batch(|rt| handler(rt, payload)) {
                self.tree.diagnose(e.code(), Some(node), e.to_string());
            }
            self.tree.report.messages_delivered += 1;
        }
    }

    // ----- input -----

    /// Routes one input to a node's action handler and runs it as one transaction.
    /// Targets are found from the last frame's layout and semantics; the writes take
    /// effect in the next frame. Every host and the test harness use this one path.
    pub fn dispatch(&mut self, input: Input) -> Dispatch {
        let (node, action, text) = match input {
            Input::Tap(point) => {
                let Some(node) = self.hit_test(point) else {
                    return Dispatch::NoTarget;
                };
                let has = |a: Action| {
                    self.tree
                        .nodes
                        .get(node)
                        .is_some_and(|n| n.actions.iter().any(|(x, _)| *x == a))
                };
                let action = if has(Action::Activate) || !has(Action::Toggle) {
                    Action::Activate
                } else {
                    Action::Toggle
                };
                (node, action, None)
            }
            Input::Action { node, action, text } => (node, action, text),
        };
        let Some(data) = self.tree.nodes.get(node) else {
            return Dispatch::StaleNode;
        };
        if self.semantics(node).is_some_and(|s| s.disabled) {
            return Dispatch::Disabled { node };
        }
        let Some(handler) = data
            .actions
            .iter()
            .find(|(a, _)| *a == action)
            .map(|(_, h)| h.clone())
        else {
            return Dispatch::Unhandled { node, action };
        };
        let event = ActionEvent { action, text };
        if let Err(e) = self.rt.batch(|rt| handler(rt, &event)) {
            self.tree.diagnose(e.code(), Some(node), e.to_string());
        }
        Dispatch::Handled { node, action }
    }

    // ----- inspection -----

    /// The report of the last finished frame: its number, transaction version and phase
    /// counters. Frame 0 means no frame has run yet.
    pub fn last_report(&self) -> &FrameReport {
        &self.tree.last_report
    }

    /// Phases the node is waiting for: its dirty flags, which the next frame clears.
    pub fn pending_phases(&self, node: NodeId) -> Vec<Phase> {
        let dirty = self.tree.dirty.borrow();
        Phase::ALL
            .into_iter()
            .filter(|p| dirty.phases[p.index()].contains(&node))
            .collect()
    }

    /// The node's semantics from the last frame, if it has any.
    pub fn semantics(&self, node: NodeId) -> Option<Semantics> {
        output_of::<Semantics>(&self.tree, node, Phase::Semantics)
    }

    /// Whether the node is still mounted.
    pub fn is_mounted(&self, node: NodeId) -> bool {
        self.tree.nodes.contains(node)
    }

    /// The node's kind, such as `Text`.
    pub fn kind(&self, node: NodeId) -> Option<&'static str> {
        self.tree.nodes.get(node).map(|n| n.kind)
    }

    /// The node's children, in order.
    pub fn children(&self, node: NodeId) -> &[NodeId] {
        self.tree.nodes.get(node).map_or(&[], |n| &n.children)
    }

    /// The node's sibling key, if it has one.
    pub fn key(&self, node: NodeId) -> Option<&Key> {
        match &self.tree.nodes.get(node)?.ident {
            Ident::Keyed { key, .. } => Some(key),
            Ident::Slot { .. } => None,
        }
    }

    /// The latest output of a node's layout, paint or semantics function.
    pub fn output<T: Clone + 'static>(&self, node: NodeId, phase: Phase) -> Option<T> {
        let slot = self.tree.nodes.get(node)?.work[phase.work_slot()?].as_ref()?;
        slot.output.as_ref()?.downcast_ref::<T>().cloned()
    }

    /// The scene committed by the last frame. It is immutable: a renderer can keep it
    /// while the next frame is built.
    pub fn scene(&self) -> Arc<Scene> {
        self.tree
            .scene
            .clone()
            .unwrap_or_else(|| Arc::new(Scene::empty(Size::ZERO)))
    }

    /// The node's laid-out geometry from the last frame.
    pub fn geometry(&self, node: NodeId) -> Option<Geometry> {
        self.tree.layout.geometry(node)
    }

    /// The node's bounds in root coordinates from the last frame.
    pub fn bounds(&self, node: NodeId) -> Option<Rect> {
        self.tree.layout.world_bounds(node)
    }

    /// The top-most node under `point` that has semantic actions, such as a button.
    /// Uses the same transforms and clips as drawing.
    pub fn hit_test(&self, point: Point) -> Option<NodeId> {
        let actionable = |n: NodeId| {
            output_of::<Semantics>(&self.tree, n, Phase::Semantics)
                .is_some_and(|s| !s.actions.is_empty() && !s.disabled)
        };
        self.tree.layout.hit_test(self.root, point, &actionable)
    }

    /// A snapshot of every node's semantics with its bounds, in document order.
    pub fn semantic_tree(&self) -> SemanticTree {
        let mut out = SemanticTree::new();
        let mut stack: Vec<(NodeId, Option<usize>)> = vec![(self.root, None)];
        while let Some((id, parent)) = stack.pop() {
            let mut here = parent;
            if let Some(s) = output_of::<Semantics>(&self.tree, id, Phase::Semantics) {
                let bounds = self.bounds(id).unwrap_or_default();
                here = Some(out.push(id, s, bounds, parent));
            }
            for child in self.children(id).iter().rev() {
                stack.push((*child, here));
            }
        }
        out
    }

    /// Sets the window size. The root is laid out to exactly this size.
    pub fn set_viewport(&mut self, size: Size) -> Result<(), tessryn_layout::InvalidConstraints> {
        let c = Constraints::tight(size)?;
        if c != self.tree.viewport {
            self.tree.viewport = c;
            self.tree.layout.mark_dirty(self.root);
            self.tree.mark(self.root, Phase::Layout);
        }
        Ok(())
    }

    /// Replaces the text measurer. Every node is measured again on the next frame.
    pub fn set_text_measurer(&mut self, measurer: impl TextMeasurer + 'static) {
        self.tree.text = Box::new(measurer);
        self.tree.layout.invalidate_all();
        self.tree.mark(self.root, Phase::Layout);
    }

    /// Mounted nodes, including the root.
    pub fn node_count(&self) -> usize {
        self.tree.nodes.len()
    }

    /// Diagnostics found since the last call. Clears the list.
    pub fn take_diagnostics(&mut self) -> Vec<CoreDiagnostic> {
        std::mem::take(&mut self.tree.diagnostics)
    }
}

fn create_node(
    rt: &Runtime,
    tree: &mut Tree,
    kind: &'static str,
    ident: Ident,
    parent: Option<NodeId>,
    parent_scope: ScopeId,
    depth: u32,
) -> NodeId {
    let scope = rt
        .child_scope(parent_scope)
        .expect("the parent's scope is alive while it composes");
    let id = tree.nodes.insert(NodeData {
        kind,
        ident,
        parent,
        children: Vec::new(),
        depth,
        scope,
        content: None,
        compose_watcher: None,
        work: [None, None, None],
        remembered: Vec::new(),
        effects: 0,
        senders: Vec::new(),
        handlers: Vec::new(),
        actions: Vec::new(),
    });
    let watcher = tree.watcher(rt, scope, id, Phase::Compose);
    if let Some(node) = tree.nodes.get_mut(id) {
        node.compose_watcher = Some(watcher);
    }
    tree.layout.insert(id, parent);
    tree.scene_dirty = true;
    tree.report.mounted += 1;
    id
}

/// Removes a node and its subtree. Their scopes are disposed, which runs cleanups and
/// cancels effects; their message handlers are removed.
fn unmount(rt: &Runtime, tree: &mut Tree, id: NodeId) {
    let mut stack = vec![id];
    let mut removed = Vec::new();
    while let Some(n) = stack.pop() {
        if let Some(node) = tree.nodes.remove(n) {
            stack.extend(node.children.iter().copied());
            for handler in &node.handlers {
                tree.handlers.remove(handler);
            }
            removed.push((n, node.scope));
        }
    }
    tree.pending_effects
        .retain(|(n, _)| removed.iter().all(|(r, _)| r != n));
    tree.report.unmounted += removed.len();
    tree.scene_dirty = true;
    tree.layout.remove(id);
    for (n, _) in &removed {
        tree.lazy.remove(n);
    }
    // The subtree's scopes are children of the top node's scope.
    if let Some((_, scope)) = removed.first() {
        let _ = rt.dispose_scope(*scope);
    }
}

/// Live nodes, parents first, without repeats.
fn alive_sorted(tree: &Tree, mut nodes: Vec<NodeId>) -> Vec<NodeId> {
    nodes.retain(|n| tree.nodes.contains(*n));
    nodes.sort_by_key(|n| (tree.nodes.get(*n).map_or(0, |d| d.depth), *n));
    nodes.dedup();
    nodes
}

fn run_compose(rt: &Runtime, tree: &mut Tree) {
    loop {
        let dirty = tree.dirty.borrow_mut().take(Phase::Compose);
        if dirty.is_empty() {
            return;
        }
        let order = alive_sorted(tree, dirty);
        // Requeue them: composing a parent mounts its children inline, and
        // `compose_node` takes each node it composes off the queue, so a child already
        // composed by its parent isn't composed again below.
        tree.dirty.borrow_mut().phases[Phase::Compose.index()].extend(order.iter().copied());
        for node in order {
            let queued = tree.dirty.borrow().phases[Phase::Compose.index()].contains(&node);
            if queued && tree.nodes.contains(node) {
                compose_node(rt, tree, node);
            }
        }
    }
}

/// Runs a node's content function and reconciles its children against the last run.
fn compose_node(rt: &Runtime, tree: &mut Tree, id: NodeId) {
    let Some(node) = tree.nodes.get_mut(id) else {
        return;
    };
    let old_children = std::mem::take(&mut node.children);
    let (content, watcher) = (node.content.clone(), node.compose_watcher);
    tree.dirty.borrow_mut().phases[Phase::Compose.index()].retain(|n| *n != id);

    let mut cx = ComposeCx {
        rt,
        tree,
        node: id,
        old_children,
        new_children: Vec::new(),
        unkeyed: 0,
        keys: Vec::new(),
        remember_at: 0,
        effect_at: 0,
        sender_at: 0,
    };
    if let (Some(content), Some(watcher)) = (content, watcher) {
        let _ = rt.track(watcher, |_| content(&mut cx));
    }
    let ComposeCx {
        tree,
        old_children,
        new_children,
        ..
    } = cx;
    for leftover in old_children {
        unmount(rt, tree, leftover);
    }
    tree.layout.set_children(id, new_children.clone());
    if let Some(node) = tree.nodes.get_mut(id) {
        if node.children != new_children {
            tree.scene_dirty = true;
        }
        node.children = new_children;
    }
    tree.report.composed += 1;
    tree.collect_reactive_errors(rt, id, Phase::Compose);
}

/// Runs one layout, paint or semantics function. Returns whether its output changed.
fn run_work(rt: &Runtime, tree: &mut Tree, id: NodeId, phase: Phase) -> bool {
    let Some(slot_index) = phase.work_slot() else {
        return false;
    };
    let Some(slot) = tree.nodes.get(id).and_then(|n| n.work[slot_index].as_ref()) else {
        return false;
    };
    let (run, watcher) = (slot.run.clone(), slot.watcher);
    let size = tree.layout.geometry(id).map_or(Size::ZERO, |g| g.size);
    let Ok(value) = rt.track(watcher, |rt| run(rt, size)) else {
        return false;
    };
    let report = &mut tree.report;
    match phase {
        // Layout is counted as engine measurements in `run_layout`.
        Phase::Layout => {}
        Phase::Paint => report.painted += 1,
        Phase::Semantics => report.semantics_updated += 1,
        Phase::Compose => {}
    }
    let mut changed = false;
    if let Some(slot) = tree
        .nodes
        .get_mut(id)
        .and_then(|n| n.work[slot_index].as_mut())
    {
        changed = slot
            .output
            .as_ref()
            .is_none_or(|old| !(slot.eq)(&**old, &*value));
        slot.output = Some(value);
    }
    tree.collect_reactive_errors(rt, id, phase);
    changed
}

/// Evaluates dirty layout specs, then lays out the tree. Only nodes that changed, sit
/// above a change, or get new constraints are measured. Resized nodes repaint. A lazy
/// list whose viewport changed is recomposed and laid out again, at most twice a frame.
fn run_layout(rt: &Runtime, tree: &mut Tree) {
    for _ in 0..3 {
        let dirty = tree.dirty.borrow_mut().take(Phase::Layout);
        for node in alive_sorted(tree, dirty) {
            if run_work(rt, tree, node, Phase::Layout) {
                tree.scene_dirty = true;
            }
            let spec = output_of::<LayoutSpec>(tree, node, Phase::Layout).unwrap_or_default();
            tree.layout.set_spec(node, spec);
        }
        let Some(root) = tree.root else { return };
        let pass = tree.layout.layout(root, tree.viewport, tree.text.as_ref());
        tree.report.laid_out += pass.measured;
        for d in pass.diagnostics {
            tree.diagnose(d.code, Some(d.node), d.message);
        }
        for node in &pass.resized {
            if has_work(tree, *node, Phase::Paint) {
                tree.mark(*node, Phase::Paint);
            }
        }
        if !pass.moved.is_empty() {
            tree.report.scene_changed = true;
            let moved: HashSet<NodeId> = pass.moved.iter().copied().collect();
            if semantic_nodes_moved(tree, &moved) {
                tree.report.semantics_changed = true;
            }
        }
        let stale: Vec<NodeId> = tree
            .lazy
            .iter()
            .filter(|(n, used)| {
                tree.layout
                    .geometry(**n)
                    .is_some_and(|g| g.size.height != **used)
            })
            .map(|(n, _)| *n)
            .collect();
        if stale.is_empty() {
            return;
        }
        for node in stale {
            if tree.nodes.contains(node) {
                compose_node(rt, tree, node);
            }
        }
    }
}

/// Builds an immutable scene from every node's drawing and geometry, then records what
/// changed since the last scene. An invalid drawing keeps the last scene and reports a
/// diagnostic, so one bad node can't blank the screen.
fn commit_scene(tree: &mut Tree) {
    let Some(root) = tree.root else { return };
    let size = tree.layout.geometry(root).map_or(Size::ZERO, |g| g.size);
    let mut builder = Scene::builder(size);
    let mut stack = vec![(root, false)];
    while let Some((id, close)) = stack.pop() {
        if close {
            builder.pop();
            continue;
        }
        let Some(g) = tree.layout.geometry(id) else {
            continue;
        };
        let drawing = output_of::<Drawing>(tree, id, Phase::Paint).unwrap_or_default();
        let clip = tree
            .layout
            .spec(id)
            .is_some_and(|s| s.clips())
            .then(|| Rect::from_size(g.size));
        builder.push(Group {
            node: Some(id),
            transform: g.to_parent,
            clip,
            opacity: drawing.opacity,
        });
        for op in drawing.ops {
            builder.draw(op);
        }
        stack.push((id, true));
        if let Some(n) = tree.nodes.get(id) {
            stack.extend(n.children.iter().rev().map(|c| (*c, false)));
        }
    }
    match builder.finish() {
        Ok(scene) => {
            let damage = match &tree.scene {
                Some(old) => Scene::damage(old, &scene),
                None => Damage::Full,
            };
            let changed = tree.scene.as_deref() != Some(&scene);
            tree.report.scene_changed = changed;
            tree.report.damage = if changed { damage } else { Damage::None };
            tree.scene = Some(Arc::new(scene));
        }
        Err(e) => {
            tree.diagnose("scene.invalid", None, e.0);
            tree.report.scene_changed = false;
        }
    }
}

/// Whether any node with semantics, or an ancestor of one, moved.
fn semantic_nodes_moved(tree: &Tree, moved: &HashSet<NodeId>) -> bool {
    tree.nodes.iter().any(|(id, n)| {
        n.work[Phase::Semantics.work_slot().unwrap_or(2)].is_some() && {
            let mut next = Some(id);
            let mut hit = false;
            while let Some(c) = next {
                if moved.contains(&c) {
                    hit = true;
                    break;
                }
                next = tree.nodes.get(c).and_then(|d| d.parent);
            }
            hit
        }
    })
}

fn output_of<T: Clone + 'static>(tree: &Tree, node: NodeId, phase: Phase) -> Option<T> {
    let slot = tree.nodes.get(node)?.work[phase.work_slot()?].as_ref()?;
    slot.output.as_ref()?.downcast_ref::<T>().cloned()
}

fn run_simple_phase(rt: &Runtime, tree: &mut Tree, phase: Phase) {
    let dirty = tree.dirty.borrow_mut().take(phase);
    for node in alive_sorted(tree, dirty) {
        if run_work(rt, tree, node, phase) {
            match phase {
                Phase::Paint => tree.report.scene_changed = true,
                Phase::Semantics => tree.report.semantics_changed = true,
                _ => {}
            }
        }
    }
}

fn has_work(tree: &Tree, node: NodeId, phase: Phase) -> bool {
    phase
        .work_slot()
        .is_some_and(|i| tree.nodes.get(node).is_some_and(|n| n.work[i].is_some()))
}

/// The explicit composition context passed to content functions.
///
/// It mounts child nodes, keeps state across recompositions with
/// [`remember`](Self::remember), and registers effects and message handlers that live as
/// long as the node.
pub struct ComposeCx<'a> {
    rt: &'a Runtime,
    tree: &'a mut Tree,
    node: NodeId,
    old_children: Vec<NodeId>,
    new_children: Vec<NodeId>,
    unkeyed: usize,
    keys: Vec<(Key, &'static str)>,
    remember_at: usize,
    effect_at: usize,
    sender_at: usize,
}

impl<'a> ComposeCx<'a> {
    /// The reactive runtime. Reads here are tracked for this node's composition.
    pub fn rt(&self) -> &Runtime {
        self.rt
    }

    /// The node being composed.
    pub fn node_id(&self) -> NodeId {
        self.node
    }

    /// This node's size from the last layout, if it has been laid out.
    pub fn last_size(&self) -> Option<Size> {
        self.tree.layout.geometry(self.node).map(|g| g.size)
    }

    /// A vertical list of `list.count` uniform rows that mounts only the rows in view,
    /// plus `list.overscan` rows on each side. `row` composes one row by index; rows are
    /// keyed by `list.key`, so a row that stays in view keeps its node and state.
    ///
    /// The window comes from the list's size in the last layout. When that size changes,
    /// the list is recomposed and laid out again in the same frame.
    pub fn lazy_column(
        &mut self,
        list: LazyList,
        row: impl Fn(&mut ComposeCx<'_>, usize) + 'static,
    ) -> NodeId {
        let list = Rc::new(list);
        let row = Rc::new(row);
        let for_layout = list.clone();
        self.node("LazyColumn")
            .layout(move |rt| {
                let offset = rt.get(for_layout.scroll);
                let (first, _) = for_layout.window(offset, 0.0);
                LayoutSpec::lazy_column(for_layout.row_height, first, for_layout.count, offset)
            })
            .content(move |cx| {
                let offset = cx.rt().get(list.scroll);
                let viewport = cx.last_size().map_or(0.0, |s| s.height);
                let node = cx.node;
                cx.tree.lazy.insert(node, viewport);
                let (first, end) = list.window(offset, viewport);
                for index in first..end {
                    let row = row.clone();
                    cx.node("LazyRow")
                        .key((list.key)(index))
                        .content(move |cx| row(cx, index))
                        .mount();
                }
            })
            .mount()
    }

    fn data(&mut self) -> &mut NodeData {
        self.tree
            .nodes
            .get_mut(self.node)
            .expect("the node being composed is mounted")
    }

    /// State that lives as long as this node. The `n`-th call on each composition
    /// returns the same signal, so call `remember` unconditionally and in the same order.
    pub fn remember<T: 'static>(&mut self, init: impl FnOnce() -> T) -> Signal<T> {
        let index = self.remember_at;
        self.remember_at += 1;
        let existing = self
            .data()
            .remembered
            .get(index)
            .map(|b| b.downcast_ref::<Signal<T>>().copied());
        match existing {
            Some(Some(signal)) => return signal,
            Some(None) => {
                let node = self.node;
                self.tree.diagnose(
                    "compose.remember-order-changed",
                    Some(node),
                    format!("remember call {index} changed type between compositions; its state was reset"),
                );
            }
            None => {}
        }
        let scope = self.data().scope;
        let value = self.rt.untrack(|_| init());
        let signal = self
            .rt
            .signal(scope, value)
            .expect("the node's scope is alive while it composes");
        let remembered = &mut self.data().remembered;
        if index < remembered.len() {
            remembered[index] = Box::new(signal);
        } else {
            remembered.push(Box::new(signal));
        }
        signal
    }

    /// An effect owned by this node. It starts once, after the frame that first mounts
    /// it commits, then reruns when what it reads changes. Unmounting the node cancels
    /// it and runs its cleanups. Later compositions don't restart it.
    pub fn effect(&mut self, run: impl FnMut(&Runtime, ScopeId) + 'static) {
        let index = self.effect_at;
        self.effect_at += 1;
        let node = self.node;
        let data = self.data();
        if index < data.effects {
            return;
        }
        data.effects += 1;
        self.tree.pending_effects.push((node, Box::new(run)));
    }

    /// A sender for messages to this node, usable from other threads. `handler` runs on
    /// the UI owner in its own transaction at the start of the next frame. The latest
    /// composition's handler is used. Messages that arrive after the node is unmounted
    /// are dropped.
    pub fn sender<M: Send + 'static>(
        &mut self,
        handler: impl Fn(&Runtime, M) + 'static,
    ) -> Sender<M> {
        let index = self.sender_at;
        self.sender_at += 1;
        let node = self.node;
        let handler: Handler = Rc::new(move |rt, payload| {
            if let Ok(message) = payload.downcast::<M>() {
                handler(rt, *message);
            }
        });
        let existing = self
            .data()
            .senders
            .get(index)
            .and_then(|b| b.downcast_ref::<Sender<M>>().cloned());
        if let Some(sender) = existing {
            self.tree.handlers.insert(sender.handler, (node, handler));
            return sender;
        }
        let id = self.tree.next_handler;
        self.tree.next_handler += 1;
        self.tree.handlers.insert(id, (node, handler));
        let sender = Sender {
            tx: self.tree.tx.clone(),
            handler: id,
            queued: self.tree.queued.clone(),
            _message: PhantomData,
        };
        let data = self.data();
        data.handlers.push(id);
        if index < data.senders.len() {
            data.senders[index] = Box::new(sender.clone());
        } else {
            data.senders.push(Box::new(sender.clone()));
        }
        sender
    }

    /// Starts describing a child node of the given kind.
    pub fn node(&mut self, kind: &'static str) -> NodeBuilder<'_, 'a> {
        NodeBuilder {
            cx: self,
            kind,
            key: None,
            content: None,
            work: [None, None, None],
            actions: Vec::new(),
        }
    }

    fn identify(&mut self, kind: &'static str, key: Option<Key>) -> Ident {
        if let Some(key) = key {
            if !self.keys.iter().any(|(k, kd)| *k == key && *kd == kind) {
                self.keys.push((key.clone(), kind));
                return Ident::Keyed { key, kind };
            }
            let node = self.node;
            self.tree.diagnose(
                "compose.duplicate-key",
                Some(node),
                format!("two {kind} children share the key {key:?}; the repeat is matched by position instead"),
            );
        }
        let index = self.unkeyed;
        self.unkeyed += 1;
        Ident::Slot { index, kind }
    }
}

/// Describes a child node; [`mount`](Self::mount) adds or updates it.
pub struct NodeBuilder<'c, 'a> {
    cx: &'c mut ComposeCx<'a>,
    kind: &'static str,
    key: Option<Key>,
    content: Option<ContentFn>,
    work: [Option<(WorkFn, EqFn)>; 3],
    actions: Vec<(Action, ActionFn)>,
}

impl NodeBuilder<'_, '_> {
    /// A sibling key, so the node keeps its identity and state when siblings move.
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// The node's children, composed with their own dependency tracking.
    pub fn content(mut self, content: impl Fn(&mut ComposeCx<'_>) + 'static) -> Self {
        self.content = Some(Rc::new(content));
        self
    }

    fn work<T: PartialEq + 'static>(
        mut self,
        phase: Phase,
        run: impl Fn(&Runtime, Size) -> T + 'static,
    ) -> Self {
        let run: WorkFn = Rc::new(move |rt, size| Rc::new(run(rt, size)) as Rc<dyn Any>);
        if let Some(i) = phase.work_slot() {
            self.work[i] = Some((run, eq_any::<T>));
        }
        self
    }

    /// The node's layout: its kind and ordered modifiers. Reads here mark only layout
    /// dirty. A node without one is a top-left box around its children.
    pub fn layout(self, run: impl Fn(&Runtime) -> LayoutSpec + 'static) -> Self {
        self.work(Phase::Layout, move |rt, _| run(rt))
    }

    /// What the node draws, given its laid-out size, in its own local space. Reads here
    /// mark only paint dirty; a resize reruns it.
    pub fn paint(self, run: impl Fn(&Runtime, Size) -> Drawing + 'static) -> Self {
        self.work(Phase::Paint, run)
    }

    /// The node's semantics for accessibility and tests. Reads here mark only
    /// semantics dirty; bounds come from layout.
    pub fn semantics(self, run: impl Fn(&Runtime) -> Semantics + 'static) -> Self {
        self.work(Phase::Semantics, move |rt, _| run(rt))
    }

    /// Handles `action` when [`Composer::dispatch`] routes it here. Writes inside the
    /// handler are batched into one transaction. List the action in the node's
    /// [`semantics`](Self::semantics) too, so taps and screen readers can find it.
    pub fn on_action(
        mut self,
        action: Action,
        run: impl Fn(&Runtime, &ActionEvent) + 'static,
    ) -> Self {
        self.actions.retain(|(a, _)| *a != action);
        self.actions.push((action, Rc::new(run)));
        self
    }

    /// Adds the node, or updates the matching node from the last composition, and
    /// composes its content.
    pub fn mount(self) -> NodeId {
        let NodeBuilder {
            cx,
            kind,
            key,
            content,
            work,
            actions,
        } = self;
        let ident = cx.identify(kind, key);
        let reused = cx
            .old_children
            .iter()
            .position(|c| cx.tree.nodes.get(*c).is_some_and(|n| n.ident == ident))
            .map(|i| cx.old_children.remove(i));
        let id = match reused {
            Some(id) => id,
            None => {
                let parent = cx.node;
                let (scope, depth) = {
                    let d = cx.data();
                    (d.scope, d.depth)
                };
                create_node(cx.rt, cx.tree, kind, ident, Some(parent), scope, depth + 1)
            }
        };

        // New closures may capture new values, so every phase they cover reruns.
        for (i, new_work) in work.into_iter().enumerate() {
            let phase = Phase::ALL[i + 1];
            let scope = cx
                .tree
                .nodes
                .get(id)
                .map(|n| n.scope)
                .expect("just mounted");
            match new_work {
                Some((run, eq)) => {
                    let existing = cx
                        .tree
                        .nodes
                        .get(id)
                        .and_then(|n| n.work[i].as_ref().map(|s| s.watcher));
                    let watcher =
                        existing.unwrap_or_else(|| cx.tree.watcher(cx.rt, scope, id, phase));
                    let output = cx
                        .tree
                        .nodes
                        .get_mut(id)
                        .and_then(|n| n.work[i].take())
                        .and_then(|s| s.output);
                    if let Some(node) = cx.tree.nodes.get_mut(id) {
                        node.work[i] = Some(WorkSlot {
                            run,
                            eq,
                            watcher,
                            output,
                        });
                    }
                    cx.tree.mark(id, phase);
                }
                None => {
                    let had = cx
                        .tree
                        .nodes
                        .get_mut(id)
                        .and_then(|n| n.work[i].take())
                        .is_some();
                    if had && phase == Phase::Layout {
                        cx.tree.layout.set_spec(id, LayoutSpec::default());
                    }
                }
            }
        }
        let has_content = content.is_some();
        if let Some(node) = cx.tree.nodes.get_mut(id) {
            node.content = content;
            node.actions = actions;
        }
        if has_content || !cx.tree.nodes.get(id).is_some_and(|n| n.children.is_empty()) {
            compose_node(cx.rt, cx.tree, id);
        }
        cx.new_children.push(id);
        id
    }
}

/// A virtualized list for [`ComposeCx::lazy_column`].
pub struct LazyList {
    /// Rows in the full list.
    pub count: usize,
    /// Height of every row.
    pub row_height: f32,
    /// Extra rows mounted above and below the viewport.
    pub overscan: usize,
    /// Distance scrolled from the top. Write it from scroll events.
    pub scroll: Signal<f32>,
    /// The key for a row index. Defaults to the index.
    pub key: Rc<dyn Fn(usize) -> Key>,
}

impl LazyList {
    /// A list keyed by index, with two rows of overscan.
    pub fn new(count: usize, row_height: f32, scroll: Signal<f32>) -> Self {
        Self {
            count,
            row_height,
            overscan: 2,
            scroll,
            key: Rc::new(|i| Key::Int(i as i64)),
        }
    }

    /// Keys rows with `key`, so state follows items when the list changes.
    pub fn key(mut self, key: impl Fn(usize) -> Key + 'static) -> Self {
        self.key = Rc::new(key);
        self
    }

    /// Sets the overscan.
    pub fn overscan(mut self, rows: usize) -> Self {
        self.overscan = rows;
        self
    }

    /// The rows to mount, `first..end`, for a scroll offset and viewport height.
    fn window(&self, offset: f32, viewport: f32) -> (usize, usize) {
        if !(self.row_height > 0.0 && self.row_height.is_finite()) || self.count == 0 {
            return (0, 0);
        }
        let offset = if offset.is_finite() {
            offset.max(0.0)
        } else {
            0.0
        };
        let top = (offset / self.row_height).floor() as usize;
        let bottom = ((offset + viewport.max(0.0)) / self.row_height).ceil() as usize;
        let first = top.saturating_sub(self.overscan).min(self.count);
        let end = bottom.saturating_add(self.overscan).min(self.count);
        (first, end.max(first))
    }
}

impl fmt::Debug for LazyList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LazyList")
            .field("count", &self.count)
            .field("row_height", &self.row_height)
            .field("overscan", &self.overscan)
            .finish()
    }
}
