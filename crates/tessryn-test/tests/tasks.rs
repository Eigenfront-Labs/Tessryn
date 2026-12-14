//! Deterministic add, toggle, delete and filter tests on a small task list (B13
//! acceptance shape; the real check runs on the B15 reference app once B10's widgets
//! exist). The app is built from plain nodes, with injectable bugs, to show that the
//! harness's assertions catch real defects rather than passing everything.

use std::cell::RefCell;
use std::rc::Rc;

use tessryn_core::layout::{Arrange, CrossAlign, LayoutSpec, Linear};
use tessryn_core::semantics::{Action, Role, Semantics};
use tessryn_core::{ComposeCx, Size};
use tessryn_test::{Harness, MemoryStorage, SeededRng, Selector, Storage, TestError, expect_eq};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bug {
    None,
    /// Toggling a task toggles the first task instead.
    ToggleFirst,
    /// Delete does nothing.
    DeleteIgnored,
    /// The Done filter shows every task.
    DoneFilterShowsAll,
    /// The field keeps its text after adding.
    DraftNotCleared,
    /// Changes are never saved.
    NotSaved,
    /// An invisible control sits on top of the Add button.
    AddCovered,
    /// Add is enabled with an empty field and adds a blank task.
    AddsBlank,
}

const BUGS: [Bug; 7] = [
    Bug::ToggleFirst,
    Bug::DeleteIgnored,
    Bug::DoneFilterShowsAll,
    Bug::DraftNotCleared,
    Bug::NotSaved,
    Bug::AddCovered,
    Bug::AddsBlank,
];

#[derive(Debug, Clone, PartialEq, Eq)]
struct Task {
    id: i64,
    title: String,
    done: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Active,
    Done,
}

impl Filter {
    fn name(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Active => "Active",
            Self::Done => "Done",
        }
    }

    fn shows(self, t: &Task) -> bool {
        match self {
            Self::All => true,
            Self::Active => !t.done,
            Self::Done => t.done,
        }
    }
}

fn save(storage: &dyn Storage, tasks: &[Task]) {
    let lines: Vec<String> = tasks
        .iter()
        .map(|t| format!("{}|{}|{}", t.id, u8::from(t.done), t.title))
        .collect();
    storage.put("tasks", lines.join("\n"));
}

fn load(storage: &dyn Storage) -> Vec<Task> {
    storage
        .get("tasks")
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut parts = l.splitn(3, '|');
            Some(Task {
                id: parts.next()?.parse().ok()?,
                done: parts.next()? == "1",
                title: parts.next()?.to_owned(),
            })
        })
        .collect()
}

fn column() -> LayoutSpec {
    LayoutSpec::column(Linear {
        spacing: 0.0,
        arrange: Arrange::Start,
        cross: CrossAlign::Stretch,
    })
}

fn row() -> LayoutSpec {
    LayoutSpec::row(Linear {
        spacing: 0.0,
        arrange: Arrange::Start,
        cross: CrossAlign::Center,
    })
}

fn app(bug: Bug, storage: Rc<dyn Storage>) -> impl Fn(&mut ComposeCx<'_>) + 'static {
    move |cx| {
        let st = storage.clone();
        let tasks = cx.remember(move || load(&*st));
        let draft = cx.remember(String::new);
        let filter = cx.remember(|| Filter::All);
        let storage = storage.clone();
        let commit = Rc::new(move |rt: &tessryn_core::Runtime, list: Vec<Task>| {
            if bug != Bug::NotSaved {
                save(&*storage, &list);
            }
            rt.set(tasks, list).unwrap();
        });
        cx.node("Screen")
            .layout(|_| column().fill_width().fill_height())
            .content(move |cx| {
                cx.node("Draft")
                    .layout(|_| LayoutSpec::spacer().height(48.0))
                    .semantics(move |rt| {
                        Semantics::text_field("New task", rt.get(draft)).test_id("draft")
                    })
                    .on_action(Action::SetText, move |rt, e| {
                        rt.set(draft, e.text.clone().unwrap_or_default())
                            .map(drop)
                            .unwrap()
                    })
                    .mount();
                let c = commit.clone();
                cx.node("Add")
                    .layout(|_| LayoutSpec::spacer().height(48.0))
                    .semantics(move |rt| {
                        let s = Semantics::button("Add").test_id("add");
                        if rt.get(draft).trim().is_empty() && bug != Bug::AddsBlank {
                            s.disabled()
                        } else {
                            s
                        }
                    })
                    .on_action(Action::Activate, move |rt, _| {
                        let title = rt.get(draft).trim().to_owned();
                        if title.is_empty() && bug != Bug::AddsBlank {
                            return;
                        }
                        let mut list = rt.get(tasks);
                        let id = list.iter().map(|t| t.id).max().unwrap_or(0) + 1;
                        list.push(Task {
                            id,
                            title,
                            done: false,
                        });
                        c(rt, list);
                        if bug != Bug::DraftNotCleared {
                            rt.set(draft, String::new()).unwrap();
                        }
                    })
                    .mount();
                cx.node("Filters")
                    .layout(|_| row().height(40.0))
                    .content(move |cx| {
                        for f in [Filter::All, Filter::Active, Filter::Done] {
                            cx.node("Filter")
                                .key(f.name())
                                .layout(|_| LayoutSpec::spacer().size(80.0, 40.0))
                                .semantics(move |rt| {
                                    let mut s = Semantics::button(f.name())
                                        .test_id(format!("filter-{}", f.name()));
                                    s.checked = Some(rt.get(filter) == f);
                                    s
                                })
                                .on_action(Action::Activate, move |rt, _| {
                                    rt.set(filter, f).map(drop).unwrap()
                                })
                                .mount();
                        }
                    })
                    .mount();
                let c = commit.clone();
                cx.node("List")
                    .layout(|_| column())
                    .content(move |cx| {
                        let shown = cx.rt().get(filter);
                        let all = cx.rt().get(tasks);
                        for t in all.iter().filter(|t| {
                            shown.shows(t)
                                || (bug == Bug::DoneFilterShowsAll && shown == Filter::Done)
                        }) {
                            let (id, title, done) = (t.id, t.title.clone(), t.done);
                            let (c1, c2) = (c.clone(), c.clone());
                            cx.node("Task")
                                .key(id)
                                .layout(|_| row().height(48.0))
                                .content(move |cx| {
                                    let (c1, c2) = (c1.clone(), c2.clone());
                                    let (title1, title2) = (title.clone(), title.clone());
                                    cx.node("Check")
                                        .layout(|_| LayoutSpec::spacer().size(280.0, 48.0))
                                        .semantics(move |_| {
                                            Semantics::checkbox(title1.clone(), done)
                                                .test_id(format!("task-{id}"))
                                        })
                                        .on_action(Action::Toggle, move |rt, _| {
                                            let mut list = rt.get(tasks);
                                            let target = if bug == Bug::ToggleFirst {
                                                list.first().map(|t| t.id)
                                            } else {
                                                Some(id)
                                            };
                                            for t in
                                                list.iter_mut().filter(|t| Some(t.id) == target)
                                            {
                                                t.done = !t.done;
                                            }
                                            c1(rt, list);
                                        })
                                        .mount();
                                    cx.node("Delete")
                                        .layout(|_| LayoutSpec::spacer().size(48.0, 48.0))
                                        .semantics(move |_| {
                                            Semantics::button(format!("Delete {title2}"))
                                                .test_id(format!("delete-{id}"))
                                        })
                                        .on_action(Action::Activate, move |rt, _| {
                                            if bug != Bug::DeleteIgnored {
                                                let list = rt
                                                    .get(tasks)
                                                    .into_iter()
                                                    .filter(|t| t.id != id)
                                                    .collect();
                                                c2(rt, list);
                                            }
                                        })
                                        .mount();
                                })
                                .mount();
                        }
                    })
                    .mount();
                if bug == Bug::AddCovered {
                    // A full-width invisible control in the Add button's row, drawn on top.
                    cx.node("Toast")
                        .layout(|_| {
                            LayoutSpec::spacer()
                                .height(48.0)
                                .offset(0.0, -(48.0 + 40.0) - 48.0)
                        })
                        .semantics(|_| Semantics::button("Dismiss"))
                        .on_action(Action::Activate, |_, _| {})
                        .mount();
                }
            })
            .mount();
    }
}

fn harness(bug: Bug, storage: Rc<MemoryStorage>) -> Harness {
    Harness::new(Size::new(360.0, 640.0), app(bug, storage)).unwrap()
}

fn id(s: &str) -> Selector {
    Selector::TestId(s.into())
}

fn add(h: &mut Harness, title: &str) -> Result<(), TestError> {
    h.set_text(&id("draft"), title)?;
    h.tap(&id("add"))
}

/// The acceptance script: add, toggle, filter, delete, persistence and the empty-field rule.
fn acceptance(h: &mut Harness, storage: &MemoryStorage) -> Result<(), TestError> {
    for title in ["Buy milk", "Walk dog", "Pay rent"] {
        add(h, title)?;
    }
    expect_eq(
        "tasks after adding",
        h.labels("checkbox"),
        vec!["Buy milk".into(), "Walk dog".into(), "Pay rent".into()],
    )?;
    expect_eq(
        "field after adding",
        h.value(&id("draft"))?,
        Some(String::new()),
    )?;

    h.tap(&id("task-2"))?;
    expect_eq(
        "checked after toggling Walk dog",
        h.checked("checkbox"),
        vec![Some(false), Some(true), Some(false)],
    )?;

    h.tap(&id("filter-Done"))?;
    expect_eq(
        "Done filter",
        h.labels("checkbox"),
        vec!["Walk dog".to_owned()],
    )?;
    h.tap(&id("filter-Active"))?;
    expect_eq(
        "Active filter",
        h.labels("checkbox"),
        vec!["Buy milk".to_owned(), "Pay rent".into()],
    )?;
    h.tap(&id("filter-All"))?;
    expect_eq("All filter", h.labels("checkbox").len(), 3)?;

    h.tap(&id("delete-1"))?;
    expect_eq(
        "tasks after deleting Buy milk",
        h.labels("checkbox"),
        vec!["Walk dog".to_owned(), "Pay rent".into()],
    )?;
    expect_eq("deleted task is gone", h.exists(&id("task-1")), false)?;

    expect_eq(
        "saved tasks",
        storage.get("tasks"),
        Some("2|1|Walk dog\n3|0|Pay rent".to_owned()),
    )?;

    match h.tap(&id("add")) {
        Err(e) if e.code == "test.input-rejected" => {}
        other => {
            return Err(TestError {
                code: "test.assertion",
                message: format!("Add with an empty field: {other:?}"),
            });
        }
    }
    expect_eq(
        "tasks after tapping Add with an empty field",
        h.labels("checkbox").len(),
        2,
    )
}

#[test]
fn the_task_list_passes_its_acceptance_script() {
    let storage = Rc::new(MemoryStorage::new());
    let mut h = harness(Bug::None, storage.clone());
    acceptance(&mut h, &storage).unwrap();

    // Reopening the app reads the saved list back.
    let h2 = harness(Bug::None, storage.clone());
    assert_eq!(h2.labels("checkbox"), ["Walk dog", "Pay rent"]);
    assert_eq!(h2.checked("checkbox"), [Some(true), Some(false)]);
}

#[test]
fn every_injected_bug_is_caught() {
    for bug in BUGS {
        let storage = Rc::new(MemoryStorage::new());
        let mut h = harness(bug, storage.clone());
        let err = acceptance(&mut h, &storage)
            .expect_err(&format!("{bug:?} passed the acceptance script"));
        let expected = if bug == Bug::AddCovered {
            "test.tap-intercepted"
        } else {
            "test.assertion"
        };
        assert_eq!(err.code, expected, "{bug:?}: {err}");
    }
}

/// Runs a seeded random session of adds, toggles, deletes and filter changes, checking
/// the UI against a plain model after every step. Returns everything observable.
fn random_session(
    seed: u64,
) -> (
    Vec<String>,
    String,
    String,
    Vec<tessryn_core::FrameReport>,
    Option<String>,
) {
    let storage = Rc::new(MemoryStorage::new());
    let mut h = harness(Bug::None, storage.clone());
    let mut rng = SeededRng::new(seed);
    let mut model: Vec<Task> = Vec::new();
    let mut filter = Filter::All;
    for step in 0..30 {
        let visible: Vec<&Task> = model.iter().filter(|t| filter.shows(t)).collect();
        match rng.below(4) {
            0 if model.len() < 8 => {
                let title = format!("T{}", rng.below(1000));
                add(&mut h, &title).unwrap();
                // The app numbers a new task one past the highest existing ID.
                let id_ = model.iter().map(|t| t.id).max().unwrap_or(0) + 1;
                model.push(Task {
                    id: id_,
                    title,
                    done: false,
                });
            }
            1 if !visible.is_empty() => {
                let id_ = visible[rng.below(visible.len() as u64) as usize].id;
                h.tap(&id(&format!("task-{id_}"))).unwrap();
                model
                    .iter_mut()
                    .filter(|t| t.id == id_)
                    .for_each(|t| t.done = !t.done);
            }
            2 if !visible.is_empty() => {
                let id_ = visible[rng.below(visible.len() as u64) as usize].id;
                h.tap(&id(&format!("delete-{id_}"))).unwrap();
                model.retain(|t| t.id != id_);
            }
            _ => {
                filter = [Filter::All, Filter::Active, Filter::Done][rng.below(3) as usize];
                h.tap(&id(&format!("filter-{}", filter.name()))).unwrap();
            }
        }
        let want: Vec<&Task> = model.iter().filter(|t| filter.shows(t)).collect();
        assert_eq!(
            h.labels("checkbox"),
            want.iter().map(|t| t.title.clone()).collect::<Vec<_>>(),
            "seed {seed} step {step}"
        );
        assert_eq!(
            h.checked("checkbox"),
            want.iter().map(|t| Some(t.done)).collect::<Vec<_>>(),
            "seed {seed} step {step}"
        );
        assert!(!h.ui().needs_frame(), "settled after every step");
    }
    (
        h.inputs().to_vec(),
        h.semantics_text(),
        h.scene_text(),
        h.frames().to_vec(),
        storage.get("tasks"),
    )
}

#[test]
fn the_same_inputs_give_the_same_frames_scene_and_semantics() {
    for seed in 0..20 {
        let a = random_session(seed);
        let b = random_session(seed);
        assert!(!a.0.is_empty());
        assert_eq!(a.0, b.0, "seed {seed}: inputs");
        assert_eq!(a.1, b.1, "seed {seed}: semantics");
        assert_eq!(a.2, b.2, "seed {seed}: scene");
        assert_eq!(
            a.3, b.3,
            "seed {seed}: frame reports, including times and work counts"
        );
        assert_eq!(a.4, b.4, "seed {seed}: storage");
    }
    assert_ne!(
        random_session(1).0,
        random_session(2).0,
        "different seeds explore different sessions"
    );
}

#[test]
fn snapshots_are_readable_text() {
    let storage = Rc::new(MemoryStorage::new());
    let mut h = harness(Bug::None, storage);
    add(&mut h, "Buy milk").unwrap();
    let text = h.semantics_text();
    assert!(
        text.contains("text-field \"New task\" value=\"\" #draft @0,0 360x48"),
        "{text}"
    );
    assert!(
        text.contains("checkbox \"Buy milk\" [ ] #task-1 @0,136 280x48"),
        "{text}"
    );
    assert!(text.contains("button \"Add\" disabled #add"), "{text}");
    assert_eq!(
        h.inputs(),
        [
            "set-text TestId(\"draft\") \"Buy milk\"",
            "tap TestId(\"add\")"
        ],
        "inputs are logged for reports"
    );
}

#[test]
fn failures_name_the_problem() {
    let storage = Rc::new(MemoryStorage::new());
    let mut h = harness(Bug::None, storage);
    assert_eq!(h.tap(&id("nope")).unwrap_err().code, "test.not-found");
    assert_eq!(
        h.tap(&id("add")).unwrap_err().code,
        "test.input-rejected",
        "disabled while the field is empty"
    );
    let checkbox_role = Selector::Role {
        role: Role::Checkbox.as_str().into(),
        label: None,
    };
    add(&mut h, "A").unwrap();
    add(&mut h, "B").unwrap();
    assert_eq!(
        h.tap(&checkbox_role).unwrap_err().code,
        "test.not-found",
        "two checkboxes: ambiguous"
    );
    assert_eq!(
        h.act(&id("task-1"), Action::SetText).unwrap_err().code,
        "test.input-rejected",
        "no handler"
    );
}

#[test]
fn a_ui_that_never_settles_is_reported() {
    // A message handler that sends itself another message on every delivery keeps
    // asking for frames, like a runaway animation.
    let err = Harness::new(Size::new(100.0, 100.0), |cx| {
        let me: Rc<RefCell<Option<tessryn_core::Sender<u32>>>> = Rc::default();
        let again = me.clone();
        let sender = cx.sender(move |_, n: u32| {
            if let Some(s) = again.borrow().as_ref() {
                let _ = s.try_send(n + 1);
            }
        });
        let _ = sender.try_send(0);
        *me.borrow_mut() = Some(sender);
        cx.node("Spinner").mount();
    })
    .unwrap_err();
    assert_eq!(err.code, "test.not-settled");
}
