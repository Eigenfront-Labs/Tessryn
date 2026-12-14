//! Layout, semantics, hit testing and virtualization through the composer
//! (PRD §7, B05 acceptance, gate M3 fixture).

use std::cell::RefCell;
use std::f32::consts::FRAC_PI_4;
use std::rc::Rc;
use std::time::Duration;

use tessryn_core::layout::{Arrange, CrossAlign, LayoutSpec, Linear, TextStyle};
use tessryn_core::semantics::{Role, Semantics};
use tessryn_core::{Composer, FrameTime, Key, LazyList, NodeId, Point, Rect, Signal, Size};
use tessryn_types::Transform;

const VSYNC: Duration = Duration::from_nanos(16_666_667);

fn task_screen() -> Composer {
    let mut ui = Composer::new(|cx| {
        cx.node("Screen")
            .layout(|_| {
                LayoutSpec::column(Linear {
                    spacing: 8.0,
                    arrange: Arrange::Start,
                    cross: CrossAlign::Stretch,
                })
                .padding(tessryn_types::Insets::all(16.0))
                .fill_width()
                .fill_height()
            })
            .semantics(|_| Semantics::new(Role::List))
            .content(|cx| {
                cx.node("Title")
                    .layout(|_| {
                        LayoutSpec::text(
                            "Tasks",
                            TextStyle {
                                size: 20.0,
                                line_height: 1.2,
                            },
                        )
                    })
                    .semantics(|_| Semantics::new(Role::Header).label("Tasks"))
                    .mount();
                cx.node("Row")
                    .layout(|_| LayoutSpec::spacer().height(48.0))
                    .semantics(|_| Semantics::checkbox("Buy milk", false).test_id("task-1"))
                    .mount();
                cx.node("Tiny")
                    .layout(|_| LayoutSpec::spacer().size(20.0, 20.0))
                    .semantics(|_| Semantics::button("Delete"))
                    .mount();
            })
            .mount();
    });
    ui.set_viewport(Size::new(360.0, 640.0)).unwrap();
    ui.frame(FrameTime::ZERO);
    ui
}

#[test]
fn the_semantic_tree_carries_layout_bounds() {
    let ui = task_screen();
    let tree = ui.semantic_tree();
    let roles: Vec<_> = tree.nodes().iter().map(|n| n.semantics.role).collect();
    assert_eq!(
        roles,
        [Role::List, Role::Header, Role::Checkbox, Role::Button]
    );
    assert_eq!(tree.nodes()[0].children, [1, 2, 3]);

    assert_eq!(tree.nodes()[0].bounds, Rect::new(0.0, 0.0, 360.0, 640.0));
    let row = tree.by_test_id("task-1").unwrap();
    assert_eq!(
        row.bounds,
        Rect::new(16.0, 16.0 + 24.0 + 8.0, 328.0, 48.0),
        "stretched across the padded column"
    );

    let issues: Vec<_> = tree.validate().into_iter().map(|i| i.code).collect();
    assert_eq!(
        issues,
        ["semantics.small-touch-target"],
        "the 20x20 delete button"
    );
}

#[test]
fn hit_testing_finds_actionable_nodes_only() {
    let ui = task_screen();
    let tree = ui.semantic_tree();
    let row = tree.by_test_id("task-1").unwrap().id;
    assert_eq!(ui.hit_test(Point::new(100.0, 70.0)), Some(row));
    assert_eq!(
        ui.hit_test(Point::new(100.0, 30.0)),
        None,
        "the header has no actions"
    );
    assert_eq!(ui.hit_test(Point::new(350.0, 630.0)), None, "padding");
}

#[test]
fn hit_testing_follows_a_rotated_control() {
    let mut ui = Composer::new(|cx| {
        cx.node("Knob")
            .layout(|_| {
                LayoutSpec::spacer()
                    .size(100.0, 100.0)
                    .transform(Transform::rotate(FRAC_PI_4))
                    .offset(100.0, 0.0)
            })
            .semantics(|_| Semantics::button("Knob"))
            .mount();
    });
    ui.set_viewport(Size::new(300.0, 300.0)).unwrap();
    ui.frame(FrameTime::ZERO);
    let knob = ui.children(ui.root())[0];
    assert_eq!(
        ui.hit_test(Point::new(100.0, 70.0)),
        Some(knob),
        "inside the diamond"
    );
    assert_eq!(
        ui.hit_test(Point::new(40.0, 10.0)),
        None,
        "inside its bounding box only"
    );
}

#[test]
fn viewport_changes_relayout_and_layout_problems_become_diagnostics() {
    let mut ui = task_screen();
    assert!(ui.set_viewport(Size::new(f32::NAN, 1.0)).is_err());
    ui.set_viewport(Size::new(400.0, 640.0)).unwrap();
    assert!(ui.needs_frame());
    let r = ui.frame(FrameTime::ZERO + VSYNC);
    assert_eq!(r.composed, 0);
    assert!(r.laid_out > 0 && r.scene_changed && r.semantics_changed);
    let row = ui.semantic_tree().by_test_id("task-1").unwrap().bounds;
    assert_eq!(row.size.width, 368.0);

    let mut bad = Composer::new(|cx| {
        cx.node("Wide")
            .layout(|_| LayoutSpec::spacer().fill_width())
            .mount();
    });
    bad.frame(FrameTime::ZERO);
    let codes: Vec<_> = bad.take_diagnostics().into_iter().map(|d| d.code).collect();
    assert_eq!(
        codes,
        ["layout.fill-in-unbounded"],
        "no viewport set, so the width is unbounded"
    );
}

struct ListApp {
    ui: Composer,
    list: NodeId,
    scroll: Signal<f32>,
}

const ROWS: usize = 100_000;
const ROW_HEIGHT: f32 = 40.0;
const OVERSCAN: usize = 2;
const VIEWPORT: f32 = 800.0;

fn list_app() -> ListApp {
    let scroll = Rc::new(RefCell::new(None));
    let s2 = scroll.clone();
    let mut ui = Composer::new(move |cx| {
        let offset = cx.remember(|| 0.0_f32);
        *s2.borrow_mut() = Some(offset);
        let list = LazyList::new(ROWS, ROW_HEIGHT, offset)
            .overscan(OVERSCAN)
            .key(|i| Key::Int(i as i64 * 7));
        cx.lazy_column(list, |cx, i| {
            cx.node("Label")
                .layout(move |_| LayoutSpec::text(format!("Task {i}"), TextStyle::default()))
                .semantics(move |_| Semantics::text(format!("Task {i}")))
                .mount();
        });
    });
    ui.set_viewport(Size::new(400.0, VIEWPORT)).unwrap();
    ui.frame(FrameTime::ZERO);
    let list = ui.children(ui.root())[0];
    let scroll = scroll.borrow().expect("composed");
    ListApp { ui, list, scroll }
}

fn row_key(ui: &Composer, row: NodeId) -> i64 {
    match ui.key(row) {
        Some(Key::Int(k)) => *k,
        other => panic!("unexpected key {other:?}"),
    }
}

/// Gate M3: mounted rows ≤ visible + configured overscan + fixed overhead.
#[test]
fn a_hundred_thousand_row_list_mounts_only_what_is_in_view() {
    let mut app = list_app();
    let visible = (VIEWPORT / ROW_HEIGHT).ceil() as usize;
    // Fixed overhead: the root and the list node. Each row is a row node plus one label.
    let budget = 2 + 2 * (visible + 2 * OVERSCAN);

    let rows = app.ui.children(app.list);
    assert_eq!(
        rows.len(),
        visible + OVERSCAN,
        "rows 0..22: nothing above the top"
    );
    assert!(
        app.ui.node_count() <= budget,
        "{} nodes",
        app.ui.node_count()
    );
    assert!(
        !app.ui.needs_frame(),
        "the list settled within the first frame"
    );

    // Scroll to row 50 000.
    app.ui.rt().set(app.scroll, 50_000.0 * ROW_HEIGHT).unwrap();
    app.ui.frame(FrameTime::ZERO + VSYNC);
    let rows = app.ui.children(app.list);
    assert_eq!(rows.len(), visible + 2 * OVERSCAN);
    assert_eq!(row_key(&app.ui, rows[0]), (50_000 - OVERSCAN as i64) * 7);
    assert!(
        app.ui.node_count() <= budget,
        "{} nodes",
        app.ui.node_count()
    );
    let top = app.ui.bounds(rows[OVERSCAN]).unwrap();
    assert_eq!(
        top,
        Rect::new(0.0, 0.0, 400.0, ROW_HEIGHT),
        "row 50 000 sits at the top of the viewport"
    );

    // A small scroll keeps the rows that stay in view as the same nodes.
    let before: Vec<(i64, NodeId)> = rows.iter().map(|r| (row_key(&app.ui, *r), *r)).collect();
    app.ui.rt().set(app.scroll, 50_003.0 * ROW_HEIGHT).unwrap();
    let r = app.ui.frame(FrameTime::ZERO + VSYNC * 2);
    let after: Vec<(i64, NodeId)> = app
        .ui
        .children(app.list)
        .iter()
        .map(|n| (row_key(&app.ui, *n), *n))
        .collect();
    let kept = after.iter().filter(|a| before.contains(a)).count();
    assert_eq!(
        kept,
        before.len() - 3,
        "every row still in the window keeps its node"
    );
    assert_eq!(r.mounted, 3 * 2, "three new rows, each with a label");
    assert_eq!(r.unmounted, 3 * 2);
}

#[test]
fn the_list_follows_a_viewport_resize_in_the_same_frame() {
    let mut app = list_app();
    app.ui
        .set_viewport(Size::new(400.0, VIEWPORT * 2.0))
        .unwrap();
    app.ui.frame(FrameTime::ZERO + VSYNC);
    assert_eq!(
        app.ui.children(app.list).len(),
        2 * (VIEWPORT / ROW_HEIGHT) as usize + OVERSCAN
    );
    assert!(!app.ui.needs_frame());
}
