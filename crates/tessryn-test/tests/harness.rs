//! The harness's own edges: where a tap lands, which nodes can be tapped, frame
//! bookkeeping, values, and the snapshot text.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use tessryn_core::layout::{Arrange, CrossAlign, LayoutSpec, Linear};
use tessryn_core::semantics::{Action, Semantics};
use tessryn_core::{ComposeCx, Size};
use tessryn_test::{Harness, Selector, TestError, VSYNC};

fn linear(cross: CrossAlign) -> Linear {
    Linear {
        spacing: 0.0,
        arrange: Arrange::Start,
        cross,
    }
}

fn id(s: &str) -> Selector {
    Selector::TestId(s.into())
}

/// A 100x100 button with a 10-point strip along one edge that is a button of its own.
fn pad(cx: &mut ComposeCx<'_>, name: &'static str, along_left: bool, taps: Rc<Cell<u32>>) {
    let spec = if along_left {
        LayoutSpec::row(linear(CrossAlign::Stretch))
    } else {
        LayoutSpec::column(linear(CrossAlign::Stretch))
    };
    cx.node("Pad")
        .key(name)
        .layout(move |_| spec.clone().size(100.0, 100.0))
        .semantics(move |_| Semantics::button(name).test_id(name))
        .on_action(Action::Activate, move |_, _| taps.set(taps.get() + 1))
        .content(move |cx| {
            cx.node("Strip")
                .layout(move |_| {
                    if along_left {
                        LayoutSpec::spacer().width(10.0)
                    } else {
                        LayoutSpec::spacer().height(10.0)
                    }
                })
                .semantics(move |_| Semantics::button("Strip").test_id(format!("{name}-strip")))
                .on_action(Action::Activate, |_, _| {})
                .mount();
        })
        .mount();
}

fn spot(cx: &mut ComposeCx<'_>, name: &'static str, w: f32, h: f32) {
    cx.node("Spot")
        .key(name)
        .layout(move |_| LayoutSpec::spacer().size(w, h))
        .semantics(move |_| Semantics::button(name).test_id(name))
        .on_action(Action::Activate, |_, _| {})
        .mount();
}

fn ui(taps: Rc<Cell<u32>>) -> Harness {
    Harness::new(Size::new(300.0, 400.0), move |cx| {
        let taps = taps.clone();
        cx.node("Screen")
            .layout(|_| {
                LayoutSpec::column(linear(CrossAlign::Start))
                    .fill_width()
                    .fill_height()
            })
            .content(move |cx| {
                pad(cx, "left", true, taps.clone());
                pad(cx, "top", false, taps.clone());
                spot(cx, "thin", 0.0, 20.0);
                spot(cx, "flat", 20.0, 0.0);
                cx.node("Field")
                    .layout(|_| LayoutSpec::spacer().size(100.0, 20.0))
                    .semantics(|_| Semantics::text_field("Name", "Ada").test_id("field"))
                    .mount();
            })
            .mount();
    })
    .unwrap()
}

#[test]
fn taps_land_in_the_centre_clear_of_edge_children() {
    let taps = Rc::new(Cell::new(0));
    let mut h = ui(taps.clone());
    h.tap(&id("left")).unwrap();
    h.tap(&id("top")).unwrap();
    assert_eq!(taps.get(), 2, "both pads got their tap");
}

#[test]
fn nodes_without_area_on_either_axis_cannot_be_tapped() {
    let mut h = ui(Rc::default());
    for name in ["thin", "flat"] {
        assert!(h.exists(&id(name)));
        assert_eq!(
            h.tap(&id(name)).unwrap_err().code,
            "test.not-tappable",
            "{name}"
        );
    }
    assert!(!h.exists(&id("missing")));
}

#[test]
fn frames_are_recorded_and_advance_runs_one_per_vsync() {
    let mut h = ui(Rc::default());
    let before = h.frames().len();
    assert!(before >= 1);
    assert_eq!(h.frames().last(), Some(h.report()));
    let ran = h.advance(VSYNC * 2 + VSYNC / 2);
    assert_eq!(ran.len(), 3, "a part-vsync still runs a frame");
    assert_eq!(h.frames().len(), before + 3);
    assert_eq!(h.frames()[before..], ran[..]);
    assert_eq!(h.report(), ran.last().unwrap());
    assert!(h.report().frame > 1);
    assert!(h.advance(Duration::ZERO).is_empty());
}

#[test]
fn values_come_only_from_nodes_that_have_one() {
    let h = ui(Rc::default());
    assert_eq!(h.value(&id("field")).unwrap(), Some("Ada".into()));
    assert_eq!(h.value(&id("left")).unwrap(), None);
}

#[test]
fn snapshot_text_indents_children_under_their_parent() {
    let h = ui(Rc::default());
    let text = h.semantics_text();
    let indent = |needle: &str| {
        let line = text
            .lines()
            .find(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("{needle} in {text}"));
        line.len() - line.trim_start().len()
    };
    assert_eq!(indent("#left-strip"), indent("#left ") + 2, "{text}");
    assert_eq!(h.scene_text(), h.ui().scene().dump());
    assert!(!h.scene_text().is_empty());
}

#[test]
fn errors_and_the_harness_print_readably() {
    let mut h = ui(Rc::default());
    let err: TestError = h.tap(&id("missing")).unwrap_err();
    assert_eq!(err.to_string(), format!("{}: {}", err.code, err.message));
    assert!(err.to_string().starts_with("test.not-found: "), "{err}");
    let shown = format!("{h:?}");
    assert!(
        shown.starts_with("Harness") && shown.contains("inputs: 0"),
        "{shown}"
    );
}
