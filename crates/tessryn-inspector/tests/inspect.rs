//! Inspector acceptance (PRD B12: "snapshot consistency, stale IDs, redaction and release
//! isolation tests"; gate M7).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use tessryn_contracts::{InspectCapability, REDACTED, parse_inspector_page};
use tessryn_core::layout::{Arrange, CrossAlign, LayoutSpec, Linear};
use tessryn_core::semantics::{Role, Semantics};
use tessryn_core::{Composer, FrameTime, Signal, Size};
use tessryn_inspector::{
    DEFAULT_CAPABILITIES, InspectError, Inspector, Selector, SnapshotDiff, diff,
};

const SECRET: &str = "hunter2-correct-horse";
const NOTE: &str = "private note about the dentist";

type Tasks = Signal<Vec<(i64, String)>>;

fn tasks(n: i64) -> Vec<(i64, String)> {
    (1..=n).map(|i| (i, format!("Task {i}"))).collect()
}

/// A list of tasks, a password field and a note field. Returns the UI before its first
/// frame and the signal holding the task list.
fn screen(n: i64) -> (Composer, Tasks) {
    let slot: Rc<RefCell<Option<Tasks>>> = Rc::default();
    let out = slot.clone();
    let mut ui = Composer::new(move |cx| {
        let list = cx.remember(|| tasks(n));
        *out.borrow_mut() = Some(list);
        cx.node("Screen")
            .layout(|_| {
                LayoutSpec::column(Linear {
                    spacing: 0.0,
                    arrange: Arrange::Start,
                    cross: CrossAlign::Stretch,
                })
                .fill_width()
                .fill_height()
            })
            .semantics(|_| Semantics::new(Role::List))
            .content(move |cx| {
                for (id, title) in cx.rt().get(list) {
                    cx.node("Row")
                        .key(id)
                        .layout(|_| LayoutSpec::spacer().height(48.0))
                        .semantics(move |_| {
                            Semantics::checkbox(title.clone(), false).test_id(format!("task-{id}"))
                        })
                        .mount();
                }
                cx.node("Password")
                    .layout(|_| LayoutSpec::spacer().height(48.0))
                    .semantics(|_| {
                        Semantics::text_field("Password", SECRET)
                            .sensitive()
                            .test_id("password")
                    })
                    .mount();
                cx.node("Note")
                    .layout(|_| LayoutSpec::spacer().height(48.0))
                    .semantics(|_| Semantics::text_field("Note", NOTE).test_id("note"))
                    .mount();
            })
            .mount();
    });
    ui.set_viewport(Size::new(360.0, 640.0)).unwrap();
    ui.frame(FrameTime::ZERO);
    let list = slot.borrow().expect("the first frame composed the root");
    (ui, list)
}

/// The UI after one frame.
fn framed(n: i64) -> (Composer, Tasks) {
    screen(n)
}

fn at(ms: u64) -> FrameTime {
    FrameTime::ZERO + Duration::from_millis(ms)
}

fn inspector(caps: &[InspectCapability], page: usize) -> Inspector {
    Inspector::new("s1", caps, page).unwrap()
}

#[test]
fn a_snapshot_shows_tree_geometry_semantics_and_counters() {
    let (ui, _) = framed(2);
    let (page, next) = inspector(DEFAULT_CAPABILITIES, 100)
        .snapshot(&ui, None)
        .unwrap();
    assert_eq!(next, None);
    assert!(!page.partial);
    assert_eq!((page.epoch, page.session_id.as_str()), (1, "s1"));
    let kinds: Vec<_> = page.nodes.iter().map(|n| n.kind.as_str()).collect();
    assert_eq!(
        kinds[1..],
        ["Screen", "Row", "Row", "Password", "Note"],
        "depth-first after the root"
    );
    assert_eq!(page.total_nodes, page.nodes.len());

    let screen = &page.nodes[1];
    assert_eq!(
        screen.children,
        page.nodes[2..]
            .iter()
            .map(|n| n.id.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(page.nodes[2].parent.as_deref(), Some(screen.id.as_str()));
    let row = page.nodes[3].bounds.unwrap();
    assert_eq!((row.y, row.width, row.height), (48.0, 360.0, 48.0));
    let sem = page.nodes[2].semantics.as_ref().unwrap();
    assert_eq!(
        (sem.role.as_str(), sem.label.as_deref(), sem.checked),
        ("checkbox", Some("Task 1"), Some(false))
    );
    assert_eq!(sem.test_id.as_deref(), Some("task-1"));
    assert!(sem.actions.contains(&"toggle".to_owned()));
    assert!(
        page.nodes.iter().all(|n| n.pending.is_empty()),
        "nothing is waiting after a frame"
    );
    let counters = page.counters.unwrap();
    assert_eq!(
        counters.mounted,
        page.total_nodes - 1,
        "every node but the root was mounted by frame 1"
    );
}

#[test]
fn values_keys_and_sensitive_nodes_are_redacted() {
    let (ui, _) = framed(1);
    let dump = |caps: &[InspectCapability]| {
        let i = inspector(caps, 100);
        serde_json::to_string(&i.snapshot_reply(&ui, None, "rev", "test")).unwrap()
    };

    // Default capabilities: no values, no keys, and the password field shows nothing.
    let default = dump(DEFAULT_CAPABILITIES);
    assert!(
        !default.contains(SECRET) && !default.contains(NOTE),
        "values need the values capability"
    );
    let page = parse_inspector_page(&default).unwrap().data;
    let row = &page.nodes[2];
    assert_eq!(
        row.key
            .as_ref()
            .map(|k| (k.kind.as_str(), k.value.is_none())),
        Some(("int", true))
    );
    let pw = page
        .nodes
        .iter()
        .find(|n| n.kind == "Password")
        .unwrap()
        .semantics
        .clone()
        .unwrap();
    assert!(pw.redacted);
    assert_eq!(
        (pw.label.as_deref(), pw.value.as_deref()),
        (Some(REDACTED), None)
    );

    // With values: ordinary values and keys appear, the password still never does.
    let mut all = DEFAULT_CAPABILITIES.to_vec();
    all.push(InspectCapability::Values);
    let full = dump(&all);
    assert!(full.contains(NOTE) && !full.contains(SECRET));
    let page = parse_inspector_page(&full).unwrap().data;
    assert_eq!(
        page.nodes[2].key.as_ref().unwrap().value.as_deref(),
        Some("1")
    );
    let pw = page
        .nodes
        .iter()
        .find(|n| n.kind == "Password")
        .unwrap()
        .semantics
        .clone()
        .unwrap();
    assert_eq!(
        (pw.label.as_deref(), pw.value.as_deref()),
        (Some(REDACTED), Some(REDACTED))
    );

    // Tree only: no bounds, semantics or counters at all.
    let page = parse_inspector_page(&dump(&[])).unwrap().data;
    assert!(page.counters.is_none());
    assert!(
        page.nodes
            .iter()
            .all(|n| n.bounds.is_none() && n.semantics.is_none())
    );
}

#[test]
fn a_label_selector_cannot_guess_a_sensitive_label() {
    let (ui, _) = framed(1);
    let i = inspector(DEFAULT_CAPABILITIES, 100);
    let by_label = |label: &str| Selector::Role {
        role: "text-field".into(),
        label: Some(label.into()),
    };
    assert_eq!(i.find(&ui, &by_label("Note")).unwrap().kind, "Note");
    assert_eq!(
        i.find(&ui, &by_label("Password")).unwrap_err().code,
        "inspect.no-match"
    );
    // The test ID still finds it, showing only the redacted form.
    let pw = i.find(&ui, &Selector::TestId("password".into())).unwrap();
    assert!(pw.semantics.unwrap().redacted);
}

#[test]
fn pages_come_from_one_frame_and_old_cursors_are_refused() {
    let (mut ui, list) = framed(10);
    let i = inspector(DEFAULT_CAPABILITIES, 4);
    let (first, next) = i.snapshot(&ui, None).unwrap();
    assert!(first.partial && first.nodes.len() == 4);
    let all = i.snapshot_all(&ui).unwrap();
    assert_eq!(all.len(), first.total_nodes, "pages cover every node once");
    let mut ids: Vec<_> = all.iter().map(|n| n.id.clone()).collect();
    ids.dedup();
    assert_eq!(ids.len(), all.len());

    // A frame between pages makes the cursor stale instead of mixing two frames.
    ui.rt().set(list, tasks(3)).unwrap();
    ui.frame(at(16));
    let err = i.snapshot(&ui, next.as_deref()).unwrap_err();
    assert_eq!(err.code, "inspect.stale-cursor");

    for bad in ["", "e1", "e1.o", "eX.o4", "e2.o0", "e2.o999", "garbage"] {
        let code = i.snapshot(&ui, Some(bad)).unwrap_err().code;
        assert!(
            matches!(code, "inspect.bad-cursor" | "inspect.stale-cursor"),
            "{bad:?} gave {code}"
        );
    }
    // Cursors at the very start or end of the current frame were never issued.
    let (now, _) = i.snapshot(&ui, None).unwrap();
    let epoch = now.epoch;
    for edge in [0, now.total_nodes, now.total_nodes + 1] {
        let made_up = format!("e{epoch}.o{edge}");
        let code = i.snapshot(&ui, Some(&made_up)).unwrap_err().code;
        assert_eq!(code, "inspect.bad-cursor", "{made_up}");
    }
    let last = format!("e{epoch}.o{}", now.total_nodes - 1);
    assert_eq!(
        i.snapshot(&ui, Some(&last)).unwrap().0.nodes.len(),
        1,
        "the last node is a valid page"
    );

    let reply = i.snapshot_reply(&ui, Some("e1.o4"), "rev", "test");
    assert_eq!(reply.diagnostics[0].code.as_str(), "inspect.stale-cursor");
    assert!(
        parse_inspector_page(&serde_json::to_string(&reply).unwrap()).is_err(),
        "an error reply has no page"
    );
}

#[test]
fn removed_nodes_give_stale_errors_not_new_nodes() {
    let (mut ui, list) = framed(3);
    let i = inspector(DEFAULT_CAPABILITIES, 100);
    let task2 = i.find(&ui, &Selector::TestId("task-2".into())).unwrap();
    assert_eq!(
        i.find(&ui, &Selector::Node(task2.id.clone())).unwrap(),
        task2
    );

    ui.rt()
        .set(list, vec![(1, "Task 1".into()), (3, "Task 3".into())])
        .unwrap();
    ui.frame(at(16));
    assert_eq!(
        i.find(&ui, &Selector::Node(task2.id.clone()))
            .unwrap_err()
            .code,
        "inspect.stale-node"
    );
    // A new row may reuse the slot, but the old ID still never finds it.
    ui.rt()
        .set(
            list,
            vec![
                (1, "Task 1".into()),
                (4, "Task 4".into()),
                (3, "Task 3".into()),
            ],
        )
        .unwrap();
    ui.frame(at(32));
    assert_eq!(
        i.find(&ui, &Selector::Node(task2.id.clone()))
            .unwrap_err()
            .code,
        "inspect.stale-node"
    );
    assert_eq!(
        i.find(&ui, &Selector::TestId("task-2".into()))
            .unwrap_err()
            .code,
        "inspect.no-match"
    );
    for bad in ["", "3v0", "n3", "nXv0"] {
        assert_eq!(
            i.find(&ui, &Selector::Node(bad.into())).unwrap_err().code,
            "inspect.bad-node-id"
        );
    }
}

#[test]
fn selectors_refuse_ambiguity_and_missing_capabilities() {
    let (ui, _) = framed(3);
    let i = inspector(DEFAULT_CAPABILITIES, 100);
    let checkbox = |label: Option<&str>| Selector::Role {
        role: "checkbox".into(),
        label: label.map(Into::into),
    };
    let err = i.find(&ui, &checkbox(None)).unwrap_err();
    assert_eq!(err.code, "inspect.ambiguous-selector");
    assert!(err.message.starts_with("3 nodes match"));
    assert_eq!(
        i.find(&ui, &checkbox(Some("Task 2")))
            .unwrap()
            .semantics
            .unwrap()
            .test_id
            .as_deref(),
        Some("task-2")
    );

    let tree_only = inspector(&[], 100);
    assert_eq!(
        tree_only
            .find(&ui, &Selector::TestId("task-1".into()))
            .unwrap_err()
            .code,
        "inspect.missing-capability"
    );
    assert_eq!(
        tree_only.find(&ui, &checkbox(None)).unwrap_err().code,
        "inspect.missing-capability"
    );
}

#[test]
fn snapshots_diff_by_node_and_show_dirty_flags() {
    let (mut ui, list) = framed(2);
    let i = inspector(DEFAULT_CAPABILITIES, 100);
    let before = i.snapshot_all(&ui).unwrap();
    assert!(
        diff(&before, &i.snapshot_all(&ui).unwrap()).is_empty(),
        "same frame, same snapshot"
    );

    // A write is visible as a dirty flag before the frame that applies it.
    ui.rt()
        .set(list, vec![(2, "Task 2".into()), (5, "Task 5".into())])
        .unwrap();
    let waiting = i.snapshot_all(&ui).unwrap();
    assert_eq!(
        waiting.iter().find(|n| n.kind == "Screen").unwrap().pending,
        ["compose"]
    );

    ui.frame(at(16));
    let after = i.snapshot_all(&ui).unwrap();
    let d = diff(&before, &after);
    let id_of = |nodes: &[tessryn_contracts::NodeInfo], test_id: &str| {
        nodes
            .iter()
            .find(|n| n.semantics.as_ref().and_then(|s| s.test_id.as_deref()) == Some(test_id))
            .unwrap()
            .id
            .clone()
    };
    assert_eq!(d.removed, [id_of(&before, "task-1")]);
    assert_eq!(d.added, [id_of(&after, "task-5")]);
    assert!(
        d.changed.contains(&id_of(&after, "task-2")),
        "task 2 moved up"
    );
    assert_eq!(
        id_of(&before, "task-2"),
        id_of(&after, "task-2"),
        "keyed rows keep their ID"
    );
}

#[test]
fn sessions_are_bounded_and_need_a_frame() {
    assert_eq!(
        Inspector::new("s", &[], 0).unwrap_err().code,
        "inspect.bad-page-size"
    );
    assert_eq!(
        Inspector::new("s", &[], 1001).unwrap_err().code,
        "inspect.bad-page-size"
    );
    let i = Inspector::new(
        "s",
        &[InspectCapability::Values, InspectCapability::Values],
        1,
    )
    .unwrap();
    assert_eq!(
        i.capabilities(),
        [InspectCapability::Tree, InspectCapability::Values]
    );

    let ui = Composer::new(|cx| {
        cx.node("Empty").mount();
    });
    assert_eq!(i.snapshot(&ui, None).unwrap_err().code, "inspect.no-frame");
}

#[test]
fn inspecting_never_changes_the_ui() {
    let (mut ui, _) = framed(3);
    let wakes = Rc::new(Cell::new(0));
    let w = wakes.clone();
    ui.set_frame_waker(move || w.set(w.get() + 1));
    let version = ui.rt().stats().version;
    let mut all = DEFAULT_CAPABILITIES.to_vec();
    all.push(InspectCapability::Values);
    let i = inspector(&all, 2);
    for _ in 0..3 {
        i.snapshot_all(&ui).unwrap();
        let _ = i.find(&ui, &Selector::TestId("task-2".into()));
    }
    assert_eq!(ui.rt().stats().version, version, "no state was written");
    assert!(!ui.needs_frame());
    assert_eq!(wakes.get(), 0, "no frame was requested");
    let report = ui.frame(at(16));
    assert!(!report.did_work(), "the next frame has nothing to do");
}

#[test]
fn a_diff_is_empty_only_when_all_three_lists_are() {
    let one = |field: usize| {
        let mut d = SnapshotDiff::default();
        [&mut d.added, &mut d.removed, &mut d.changed][field].push("n1v0".into());
        d
    };
    assert!(SnapshotDiff::default().is_empty());
    for field in 0..3 {
        assert!(!one(field).is_empty(), "list {field} alone");
    }
}

#[test]
fn errors_show_their_code_then_their_message() {
    let (ui, _) = framed(1);
    let err: InspectError = inspector(DEFAULT_CAPABILITIES, 4)
        .snapshot(&ui, Some("garbage"))
        .unwrap_err();
    assert_eq!(err.to_string(), format!("{}: {}", err.code, err.message));
    assert!(err.to_string().starts_with("inspect.bad-cursor: "));
}
