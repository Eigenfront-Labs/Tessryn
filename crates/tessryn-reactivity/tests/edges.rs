//! Edges the behaviour tests don't pin down: the exact effect-loop limit, run order
//! that includes watchers, scope bookkeeping after partial disposal, effects removed
//! mid-transaction, and the counters in `Stats`.

use std::cell::RefCell;
use std::rc::Rc;

use tessryn_reactivity::{ReactiveError, Runtime};

type Log = Rc<RefCell<Vec<&'static str>>>;

/// An effect that raises `n` by one per run until it reaches `target`, returning
/// whether the runtime let it finish and how many times it ran.
fn count_up(target: u32) -> (Result<(), ReactiveError>, u64) {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let n = rt.signal(root, 0_u32).unwrap();
    let result = rt
        .effect(root, move |rt, _| {
            let v = rt.get(n);
            if v < target {
                rt.set(n, v + 1).unwrap();
            }
        })
        .map(|_| ());
    (result, rt.stats().effect_runs)
}

#[test]
fn the_effect_loop_limit_is_exactly_100_passes() {
    // Reaching 99 takes 100 passes: 99 that write, and one that sees 99 and stops.
    assert_eq!(count_up(99), (Ok(()), 100));
    let (result, runs) = count_up(100);
    assert_eq!(result, Err(ReactiveError::EffectLoop { passes: 100 }));
    assert_eq!(runs, 100, "the 101st pass never starts");
}

#[test]
fn effects_and_watchers_run_in_creation_order_every_time() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let s = rt.signal(root, 0).unwrap();
    let log: Log = Rc::default();
    for name in ["e1", "e2"] {
        let l = log.clone();
        rt.effect(root, move |rt, _| {
            rt.get(s);
            l.borrow_mut().push(name);
        })
        .unwrap();
    }
    let l = log.clone();
    let w = rt.watcher(root, move || l.borrow_mut().push("w")).unwrap();
    rt.track(w, |rt| rt.get(s)).unwrap();
    log.borrow_mut().clear();
    // The effects re-subscribe after the watcher on every run, so later rounds see
    // them after the watcher in the subscriber list; order must still be creation order.
    for round in 1..=3 {
        rt.set(s, round).unwrap();
        assert_eq!(
            std::mem::take(&mut *log.borrow_mut()),
            ["e1", "e2", "w"],
            "round {round}"
        );
    }
}

#[test]
fn disposing_one_child_keeps_its_siblings_owned_by_the_parent() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let parent = rt.child_scope(root).unwrap();
    let (a, b) = (
        rt.child_scope(parent).unwrap(),
        rt.child_scope(parent).unwrap(),
    );
    let cleaned: Log = Rc::default();
    let c = cleaned.clone();
    rt.on_cleanup(b, move || c.borrow_mut().push("b")).unwrap();

    rt.dispose_scope(a).unwrap();
    assert!(!rt.is_scope_alive(a));
    assert!(rt.is_scope_alive(b) && rt.is_scope_alive(parent));
    rt.dispose_scope(parent).unwrap();
    assert!(
        !rt.is_scope_alive(b),
        "disposing the parent still reaches b"
    );
    assert_eq!(*cleaned.borrow(), ["b"]);
    assert_eq!(
        rt.dispose_scope(a),
        Err(ReactiveError::StaleHandle { kind: "scope" })
    );
}

#[test]
fn an_effect_disposed_mid_transaction_leaves_the_others_queued() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let s = rt.signal(root, 0).unwrap();
    let doomed = rt.child_scope(root).unwrap();
    let log: Log = Rc::default();
    for (scope, name) in [(doomed, "doomed"), (root, "kept"), (root, "kept too")] {
        let l = log.clone();
        rt.effect(scope, move |rt, _| {
            rt.get(s);
            l.borrow_mut().push(name);
        })
        .unwrap();
    }
    log.borrow_mut().clear();
    rt.batch(|rt| {
        rt.set(s, 1).unwrap();
        rt.dispose_scope(doomed).unwrap();
    })
    .unwrap();
    assert_eq!(*log.borrow(), ["kept", "kept too"]);
}

#[test]
fn stats_count_live_nodes_scopes_and_runs() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let base = rt.stats();
    assert_eq!(
        (base.live_scopes, base.live_nodes, base.effect_runs),
        (1, 0, 0),
        "just the root"
    );

    let child = rt.child_scope(root).unwrap();
    let s = rt.signal(child, 1).unwrap();
    let m = rt.memo(child, move |rt| rt.get(s) * 2).unwrap();
    rt.effect(child, move |rt, _| {
        rt.get(m);
    })
    .unwrap();
    let mid = rt.stats();
    // root, child, and the scope the effect's current run owns for its cleanups.
    assert_eq!((mid.live_scopes, mid.live_nodes), (3, 3));
    assert_eq!((mid.effect_runs, mid.memo_runs), (1, 1));

    rt.set(s, 2).unwrap();
    rt.set(s, 3).unwrap();
    assert_eq!(rt.stats().effect_runs, 3, "one more run per change");

    rt.dispose_scope(child).unwrap();
    let after = rt.stats();
    assert_eq!(
        (after.live_scopes, after.live_nodes),
        (1, 0),
        "everything in the child is gone"
    );
    assert_eq!(after.effect_runs, 3, "run counts are lifetime totals");
    let shown = format!("{rt:?}");
    assert!(
        shown.starts_with("Runtime") && shown.contains("live_nodes: 0"),
        "{shown}"
    );
}
