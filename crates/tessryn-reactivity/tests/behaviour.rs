//! Behaviour of the reactive runtime: tracking, batching, cleanup, stale handles, keyed
//! identity and invalid operations.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use tessryn_reactivity::{ReactiveError, Runtime, ScopeId, Signal};
use tessryn_types::{Placement, reconcile};

/// A shared log that effects and cleanups append to.
fn log() -> Rc<RefCell<Vec<String>>> {
    Rc::new(RefCell::new(Vec::new()))
}

fn take(log: &Rc<RefCell<Vec<String>>>) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

#[test]
fn memos_are_lazy_and_recompute_only_after_a_change() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let a = rt.signal(root, 2).unwrap();
    let square = rt.memo(root, move |rt| rt.get(a) * rt.get(a)).unwrap();
    assert_eq!(rt.stats().memo_runs, 0, "nothing computes until read");

    assert_eq!(rt.get(square), 4);
    assert_eq!(rt.get(square), 4);
    assert_eq!(
        rt.stats().memo_runs,
        1,
        "a second read uses the cached value"
    );

    rt.set(a, 3).unwrap();
    assert_eq!(
        rt.stats().memo_runs,
        1,
        "a write marks the memo but doesn't compute it"
    );
    assert_eq!(rt.get(square), 9);
    assert_eq!(rt.stats().memo_runs, 2);
}

#[test]
fn writing_an_equal_value_changes_nothing() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let a = rt.signal(root, 1).unwrap();
    let runs = Rc::new(RefCell::new(0));
    let r = runs.clone();
    rt.effect(root, move |rt, _| {
        rt.get(a);
        *r.borrow_mut() += 1;
    })
    .unwrap();
    let before = rt.stats();

    assert_eq!(rt.set(a, 1), Ok(false));
    assert_eq!(*runs.borrow(), 1);
    assert_eq!(rt.stats(), before, "no runs and no new transaction version");

    assert_eq!(rt.set(a, 2), Ok(true));
    assert_eq!(*runs.borrow(), 2);
    assert_eq!(rt.stats().version, before.version + 1);
}

#[test]
fn an_unchanged_memo_stops_propagation() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let n = rt.signal(root, 2).unwrap();
    let is_even = rt.memo(root, move |rt| rt.get(n) % 2 == 0).unwrap();
    let seen = log();
    let s = seen.clone();
    rt.effect(root, move |rt, _| {
        s.borrow_mut().push(format!("even={}", rt.get(is_even)))
    })
    .unwrap();
    assert_eq!(take(&seen), ["even=true"]);

    rt.set(n, 4).unwrap();
    assert!(
        take(&seen).is_empty(),
        "parity didn't change, so the effect didn't rerun"
    );
    rt.set(n, 5).unwrap();
    assert_eq!(take(&seen), ["even=false"]);
}

#[test]
fn a_batch_is_one_transaction() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let first = rt.signal(root, "Ada".to_string()).unwrap();
    let last = rt.signal(root, "Lovelace".to_string()).unwrap();
    let seen = log();
    let s = seen.clone();
    rt.effect(root, move |rt, _| {
        s.borrow_mut()
            .push(format!("{} {}", rt.get(first), rt.get(last)))
    })
    .unwrap();
    take(&seen);
    let version = rt.stats().version;

    rt.batch(|rt| {
        rt.set(first, "Grace".into()).unwrap();
        rt.set(last, "Hopper".into()).unwrap();
        assert_eq!(
            rt.get(first),
            "Grace",
            "reads inside the batch see its writes"
        );
    })
    .unwrap();
    assert_eq!(
        take(&seen),
        ["Grace Hopper"],
        "one run, never the half-updated name"
    );
    assert_eq!(rt.stats().version, version + 1);

    rt.batch(|rt| {
        rt.batch(|rt| rt.set(first, "Alan".into()).unwrap())
            .unwrap()
    })
    .unwrap();
    assert_eq!(
        take(&seen),
        ["Alan Hopper"],
        "nested batches join the outer one"
    );
}

#[test]
fn effects_run_in_creation_order() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let a = rt.signal(root, 0).unwrap();
    let seen = log();
    for name in ["first", "second", "third"] {
        let s = seen.clone();
        rt.effect(root, move |rt, _| {
            rt.get(a);
            s.borrow_mut().push(name.into());
        })
        .unwrap();
    }
    take(&seen);
    rt.set(a, 1).unwrap();
    assert_eq!(take(&seen), ["first", "second", "third"]);
}

#[test]
fn reruns_replace_the_dependency_set() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let use_a = rt.signal(root, true).unwrap();
    let a = rt.signal(root, 1).unwrap();
    let b = rt.signal(root, 10).unwrap();
    let pick = rt
        .memo(
            root,
            move |rt| if rt.get(use_a) { rt.get(a) } else { rt.get(b) },
        )
        .unwrap();
    assert_eq!(rt.get(pick), 1);
    assert_eq!((rt.observer_count(a), rt.observer_count(b)), (Ok(1), Ok(0)));

    rt.set(use_a, false).unwrap();
    assert_eq!(rt.get(pick), 10);
    assert_eq!((rt.observer_count(a), rt.observer_count(b)), (Ok(0), Ok(1)));

    let runs = rt.stats().memo_runs;
    rt.set(a, 2).unwrap();
    assert_eq!(rt.get(pick), 10);
    assert_eq!(
        rt.stats().memo_runs,
        runs,
        "the branch no longer read doesn't trigger a recompute"
    );
}

#[test]
fn untracked_reads_are_not_dependencies() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let a = rt.signal(root, 1).unwrap();
    let b = rt.signal(root, 1).unwrap();
    let sum = rt
        .memo(root, move |rt| rt.get(a) + rt.peek(b).unwrap())
        .unwrap();
    assert_eq!(rt.get(sum), 2);
    assert_eq!(rt.source_count(sum), Ok(1));
    rt.set(b, 5).unwrap();
    assert_eq!(
        rt.get(sum),
        2,
        "the peeked signal didn't invalidate the memo"
    );
}

fn stale<T>(kind: &'static str) -> Result<T, ReactiveError> {
    Err(ReactiveError::StaleHandle { kind })
}

#[test]
fn disposing_a_scope_makes_every_handle_stale() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let child = rt.child_scope(root).unwrap();
    let grandchild = rt.child_scope(child).unwrap();
    let s = rt.signal(grandchild, 1).unwrap();
    let m = rt.memo(child, move |rt| rt.get(s) + 1).unwrap();
    let e = rt.effect(child, |_, _| {}).unwrap();
    assert_eq!(rt.get(m), 2);

    rt.dispose_scope(child).unwrap();
    assert_eq!(rt.try_get(s), stale("signal"));
    assert_eq!(rt.try_get(m), stale("memo"));
    assert_eq!(rt.set(s, 5), stale("signal"));
    assert_eq!(rt.dispose_scope(grandchild), stale("scope"));
    assert_eq!(rt.child_scope(child), stale("scope"));
    assert_eq!(rt.signal(child, 0).map(|_| ()), stale("scope"));
    assert!(!rt.is_alive(e));
    assert!(rt.is_scope_alive(root));
}

#[test]
fn stale_handles_never_reach_a_reused_slot() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let scope = rt.child_scope(root).unwrap();
    let old = rt.signal(scope, 1).unwrap();
    rt.dispose_scope(scope).unwrap();
    let new = rt.signal(root, 2).unwrap();
    assert_ne!(old, new);
    assert!(rt.try_get(old).is_err());
    assert_eq!(rt.get(new), 2);
}

#[test]
fn cleanups_run_children_first_then_in_reverse_order() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let parent = rt.child_scope(root).unwrap();
    let child = rt.child_scope(parent).unwrap();
    let seen = log();
    for (scope, name) in [
        (parent, "parent 1"),
        (child, "child 1"),
        (parent, "parent 2"),
        (child, "child 2"),
    ] {
        let s = seen.clone();
        rt.on_cleanup(scope, move || s.borrow_mut().push(name.into()))
            .unwrap();
    }
    rt.dispose_scope(parent).unwrap();
    assert_eq!(take(&seen), ["child 2", "child 1", "parent 2", "parent 1"]);
}

#[test]
fn disposing_removes_subscriptions() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let source = rt.signal(root, 0).unwrap();
    let row = rt.child_scope(root).unwrap();
    let runs = Rc::new(RefCell::new(0));
    let r = runs.clone();
    rt.effect(row, move |rt, _| {
        rt.get(source);
        *r.borrow_mut() += 1;
    })
    .unwrap();
    let doubled = rt.memo(row, move |rt| rt.get(source) * 2).unwrap();
    rt.get(doubled);
    assert_eq!(rt.observer_count(source), Ok(2));

    rt.dispose_scope(row).unwrap();
    assert_eq!(rt.observer_count(source), Ok(0));
    rt.set(source, 1).unwrap();
    assert_eq!(*runs.borrow(), 1, "the disposed effect didn't run");
}

#[test]
fn effect_cleanups_run_before_each_rerun_and_on_dispose() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let owner = rt.child_scope(root).unwrap();
    let n = rt.signal(root, 1).unwrap();
    let seen = log();
    let s = seen.clone();
    rt.effect(owner, move |rt, run_scope| {
        let value = rt.get(n);
        s.borrow_mut().push(format!("run {value}"));
        let s = s.clone();
        rt.on_cleanup(run_scope, move || {
            s.borrow_mut().push(format!("cleanup {value}"))
        })
        .unwrap();
    })
    .unwrap();
    rt.set(n, 2).unwrap();
    rt.dispose_scope(owner).unwrap();
    assert_eq!(take(&seen), ["run 1", "cleanup 1", "run 2", "cleanup 2"]);
}

#[test]
fn values_created_in_an_effect_run_are_disposed_before_the_next_run() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let n = rt.signal(root, 0).unwrap();
    let created: Rc<RefCell<Vec<Signal<i32>>>> = Rc::default();
    let c = created.clone();
    rt.effect(root, move |rt, run_scope| {
        let v = rt.get(n);
        c.borrow_mut().push(rt.signal(run_scope, v).unwrap());
    })
    .unwrap();
    let live = rt.stats().live_nodes;
    for v in 1..50 {
        rt.set(n, v).unwrap();
    }
    assert_eq!(
        rt.stats().live_nodes,
        live,
        "each run's signal is gone by the next run"
    );
    let created = created.borrow();
    assert!(
        created[..created.len() - 1]
            .iter()
            .all(|s| !rt.is_alive(*s))
    );
    assert!(rt.is_alive(created[created.len() - 1]));
}

#[test]
fn effects_can_write_signals_within_the_same_transaction() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let celsius = rt.signal(root, 0.0_f64).unwrap();
    let fahrenheit = rt.signal(root, 32.0_f64).unwrap();
    rt.effect(root, move |rt, _| {
        let f = rt.get(celsius) * 9.0 / 5.0 + 32.0;
        rt.set(fahrenheit, f).unwrap();
    })
    .unwrap();
    let seen = log();
    let s = seen.clone();
    rt.effect(root, move |rt, _| {
        s.borrow_mut().push(format!("{}F", rt.get(fahrenheit)))
    })
    .unwrap();
    take(&seen);
    let version = rt.stats().version;

    rt.set(celsius, 100.0).unwrap();
    assert_eq!(take(&seen), ["212F"]);
    assert_eq!(
        rt.stats().version,
        version + 1,
        "the effect's write joined the same transaction"
    );
}

#[test]
fn a_memo_that_reads_itself_reports_a_cycle() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    type Slot = Rc<RefCell<Option<tessryn_reactivity::Memo<i32>>>>;
    let a_slot: Slot = Rc::default();
    let b_slot: Slot = Rc::default();
    let (bs, as_) = (b_slot.clone(), a_slot.clone());
    let a = rt
        .memo(root, move |rt| {
            rt.try_get(bs.borrow().unwrap()).unwrap_or(0) + 1
        })
        .unwrap();
    let b = rt
        .memo(root, move |rt| {
            rt.try_get(as_.borrow().unwrap()).unwrap_or(0) + 1
        })
        .unwrap();
    *a_slot.borrow_mut() = Some(a);
    *b_slot.borrow_mut() = Some(b);

    rt.get(a);
    assert_eq!(rt.take_errors(), [ReactiveError::Cycle]);
    let panic = catch_unwind(AssertUnwindSafe(|| {
        let s = rt.signal(root, 0).unwrap();
        let selfish: Slot = Rc::default();
        let me = selfish.clone();
        let m = rt
            .memo(root, move |rt| rt.get(s) + rt.get(me.borrow().unwrap()))
            .unwrap();
        *selfish.borrow_mut() = Some(m);
        rt.get(m)
    }));
    assert!(panic.is_err(), "get panics on a cycle");
    assert_eq!(rt.take_errors(), [ReactiveError::Cycle]);
}

#[test]
fn memos_cannot_write_signals() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let target = rt.signal(root, 0).unwrap();
    let source = rt.signal(root, 1).unwrap();
    let m = rt
        .memo(root, move |rt| {
            rt.set(target, rt.get(source)).map_err(|e| e.code())
        })
        .unwrap();
    assert_eq!(rt.get(m), Err("reactive.write-in-derived"));
    assert_eq!(rt.get(target), 0);
    assert_eq!(rt.take_errors(), [ReactiveError::WriteDuringDerivation]);
}

#[test]
fn effect_loops_are_stopped_and_the_runtime_stays_usable() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let n = rt.signal(root, 0).unwrap();
    let looping = rt.child_scope(root).unwrap();
    let result = rt.effect(looping, move |rt, _| {
        let v = rt.get(n);
        rt.set(n, v + 1).unwrap();
    });
    assert_eq!(
        result.map(|_| ()),
        Err(ReactiveError::EffectLoop { passes: 100 })
    );
    assert_eq!(
        rt.take_errors(),
        [ReactiveError::EffectLoop { passes: 100 }]
    );

    rt.dispose_scope(looping).unwrap();
    rt.set(n, 0).unwrap();
    assert_eq!(rt.get(n), 0);
}

#[test]
fn a_panicking_memo_does_not_wedge_the_runtime() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let n = rt.signal(root, 0).unwrap();
    let m = rt
        .memo(root, move |rt| {
            let v = rt.get(n);
            assert!(v != 1, "boom");
            v * 10
        })
        .unwrap();
    assert_eq!(rt.get(m), 0);
    rt.set(n, 1).unwrap();
    assert!(catch_unwind(AssertUnwindSafe(|| rt.get(m))).is_err());
    rt.set(n, 2).unwrap();
    assert_eq!(
        rt.get(m),
        20,
        "writes are allowed again and the memo recomputes"
    );
}

/// One keyed row: its own scope and state.
struct Row {
    key: &'static str,
    scope: ScopeId,
    checked: Signal<bool>,
}

fn apply_keys(rt: &Runtime, parent: ScopeId, rows: Vec<Row>, keys: &[&'static str]) -> Vec<Row> {
    let current: Vec<_> = rows.iter().map(|r| (r.key, r.scope)).collect();
    let plan = reconcile(&current, keys).unwrap();
    for scope in &plan.removed {
        rt.dispose_scope(*scope).unwrap();
    }
    let mut by_scope: Vec<Option<Row>> = rows.into_iter().map(Some).collect();
    keys.iter()
        .zip(plan.placements)
        .map(|(key, placement)| match placement {
            Placement::Keep(scope) => by_scope
                .iter_mut()
                .find(|r| r.as_ref().is_some_and(|r| r.scope == scope))
                .and_then(Option::take)
                .unwrap(),
            Placement::Create => {
                let scope = rt.child_scope(parent).unwrap();
                Row {
                    key,
                    scope,
                    checked: rt.signal(scope, false).unwrap(),
                }
            }
        })
        .collect()
}

#[test]
fn keyed_reorder_keeps_state_with_its_key() {
    let rt = Runtime::new();
    let list = rt.root_scope();
    let mut rows = apply_keys(&rt, list, Vec::new(), &["milk", "eggs", "bread"]);
    rt.set(rows[1].checked, true).unwrap(); // check "eggs"
    let removed_bread = rows[2].checked;

    rows = apply_keys(&rt, list, rows, &["eggs", "tea", "milk"]);
    let state: Vec<_> = rows.iter().map(|r| (r.key, rt.get(r.checked))).collect();
    assert_eq!(
        state,
        [("eggs", true), ("tea", false), ("milk", false)],
        "state followed the key, not the position"
    );
    assert!(
        rt.try_get(removed_bread).is_err(),
        "the removed row's state is disposed"
    );

    let duplicate = reconcile(
        &rows.iter().map(|r| (r.key, r.scope)).collect::<Vec<_>>(),
        &["tea", "tea"],
    );
    assert_eq!(duplicate.unwrap_err().keys, ["tea"]);
}

#[test]
fn repeated_mount_and_unmount_does_not_leak() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let shared = rt.signal(root, 0).unwrap();
    let baseline = rt.stats();
    for i in 0..10_000 {
        let scope = rt.child_scope(root).unwrap();
        let local = rt.signal(scope, i).unwrap();
        let sum = rt
            .memo(scope, move |rt| rt.get(shared) + rt.get(local))
            .unwrap();
        rt.effect(scope, move |rt, _| {
            rt.get(sum);
        })
        .unwrap();
        rt.dispose_scope(scope).unwrap();
    }
    let after = rt.stats();
    assert_eq!(
        (after.live_nodes, after.live_scopes),
        (baseline.live_nodes, baseline.live_scopes)
    );
    assert_eq!(rt.observer_count(shared), Ok(0));
}

#[test]
fn watchers_notify_once_per_transaction_and_never_rerun_work() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let color = rt.signal(root, "red").unwrap();
    let size = rt.signal(root, 10).unwrap();
    let hits = Rc::new(RefCell::new(0));
    let h = hits.clone();
    let w = rt.watcher(root, move || *h.borrow_mut() += 1).unwrap();

    assert_eq!(rt.track(w, |rt| rt.get(color)), Ok("red"));
    rt.set(size, 11).unwrap();
    assert_eq!(*hits.borrow(), 0, "size isn't a dependency");
    rt.batch(|rt| {
        rt.set(color, "blue").unwrap();
        rt.set(color, "green").unwrap();
    })
    .unwrap();
    assert_eq!(*hits.borrow(), 1, "one notification for the transaction");

    rt.track(w, |rt| rt.get(size)).unwrap();
    rt.set(color, "red").unwrap();
    assert_eq!(*hits.borrow(), 1, "the new track replaced the dependencies");
    rt.set(size, 12).unwrap();
    assert_eq!(*hits.borrow(), 2);
}

#[test]
fn tracked_work_cannot_write_and_a_disposed_watcher_is_silent() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let owner = rt.child_scope(root).unwrap();
    let a = rt.signal(root, 1).unwrap();
    let hits = Rc::new(RefCell::new(0));
    let h = hits.clone();
    let w = rt.watcher(owner, move || *h.borrow_mut() += 1).unwrap();
    let attempt = rt.track(w, |rt| rt.set(a, rt.get(a) + 1)).unwrap();
    assert_eq!(attempt, Err(ReactiveError::WriteDuringDerivation));
    assert_eq!(rt.take_errors(), [ReactiveError::WriteDuringDerivation]);

    rt.dispose_scope(owner).unwrap();
    rt.set(a, 5).unwrap();
    assert_eq!(*hits.borrow(), 0);
    assert_eq!(
        rt.track(w, |_| ()),
        Err(ReactiveError::StaleHandle { kind: "watcher" })
    );
    assert_eq!(rt.observer_count(a), Ok(0));
}

#[test]
fn reads_inside_untrack_are_not_dependencies() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let (tracked, hidden) = (rt.signal(root, 1).unwrap(), rt.signal(root, 10).unwrap());
    let seen = log();
    let s = seen.clone();
    rt.effect(root, move |rt, _| {
        let sum = rt.get(tracked) + rt.untrack(|rt| rt.get(hidden));
        s.borrow_mut().push(sum.to_string());
    })
    .unwrap();
    assert_eq!(take(&seen), ["11"]);
    rt.set(hidden, 20).unwrap();
    assert!(
        take(&seen).is_empty(),
        "an untracked read doesn't rerun the effect"
    );
    rt.set(tracked, 2).unwrap();
    assert_eq!(
        take(&seen),
        ["22"],
        "a tracked change reruns it and sees the new hidden value"
    );
    assert_eq!(rt.untrack(|_| 7), 7, "untrack returns the closure's value");
}

#[test]
fn try_with_reads_by_reference_and_tracks_like_get() {
    let rt = Runtime::new();
    let root = rt.root_scope();
    let words = rt
        .signal(root, vec!["a".to_owned(), "b".to_owned()])
        .unwrap();
    assert_eq!(rt.try_with(words, |w| w.len()), Ok(2));
    let lengths = log();
    let l = lengths.clone();
    rt.effect(root, move |rt, _| {
        let n = rt.try_with(words, |w| w.join("").len()).unwrap();
        l.borrow_mut().push(n.to_string());
    })
    .unwrap();
    rt.update(words, |w| w.push("cd".into())).unwrap();
    assert_eq!(
        take(&lengths),
        ["2", "4"],
        "the effect depends on what try_with read"
    );

    let gone = rt.child_scope(root).unwrap();
    let stale = rt.signal(gone, 1).unwrap();
    rt.dispose_scope(gone).unwrap();
    assert!(
        rt.try_with(stale, |v| *v).is_err(),
        "a disposed signal is an error, not a panic"
    );
}

#[test]
fn set_forced_notifies_even_when_the_value_is_equal() {
    #[derive(Clone)]
    struct NoEq(u32);
    let rt = Runtime::new();
    let root = rt.root_scope();
    let s = rt.signal(root, NoEq(1)).unwrap();
    let runs = Rc::new(RefCell::new(0));
    let r = runs.clone();
    rt.effect(root, move |rt, _| {
        rt.get(s);
        *r.borrow_mut() += 1;
    })
    .unwrap();
    rt.set_forced(s, NoEq(1)).unwrap();
    rt.set_forced(s, NoEq(1)).unwrap();
    assert_eq!(*runs.borrow(), 3, "first run plus one per forced write");
    assert_eq!(rt.get(s).0, 1);

    let gone = rt.child_scope(root).unwrap();
    let stale = rt.signal(gone, NoEq(0)).unwrap();
    rt.dispose_scope(gone).unwrap();
    assert!(rt.set_forced(stale, NoEq(2)).is_err());
}

#[test]
fn every_error_has_a_documented_code_and_a_message_that_explains_it() {
    let all = [
        (ReactiveError::StaleHandle { kind: "signal" }, "signal"),
        (ReactiveError::Cycle, "its own value"),
        (ReactiveError::WriteDuringDerivation, "pure"),
        (ReactiveError::EffectLoop { passes: 7 }, "7 passes"),
    ];
    let documented: Vec<_> = tessryn_reactivity::DIAGNOSTICS
        .iter()
        .map(|d| d.code)
        .collect();
    let mut codes = Vec::new();
    for (err, detail) in &all {
        let code = err.code();
        assert!(documented.contains(&code), "{code} isn't in DIAGNOSTICS");
        assert!(
            err.to_string().contains(detail),
            "{err}: should mention {detail:?}"
        );
        let as_error: &dyn std::error::Error = err;
        assert_eq!(as_error.to_string(), err.to_string());
        codes.push(code);
    }
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(codes.len(), all.len(), "two errors share a code");
}
