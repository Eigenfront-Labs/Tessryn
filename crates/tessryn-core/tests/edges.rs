//! Composer and helper edges the frame tests don't pin down: the clock, descriptor
//! names, frame reports and request counts, node lookups, handlers registered twice,
//! several senders and effects in one node, slots that change type, work that is
//! removed again, and lazy-list windows for bad row heights.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use tessryn_core::component::{
    IntoProp, Platform, PropKind, Stability, doc_text, public_components,
};
use tessryn_core::layout::LayoutSpec;
use tessryn_core::scene::{Color, Drawing, Fill};
use tessryn_core::semantics::{Action, Semantics};
use tessryn_core::services::SeededRng;
use tessryn_core::{
    Composer, Dispatch, FrameReport, FrameTime, Input, LazyList, NodeId, Rect, Signal, Size,
    VirtualClock,
};

fn at(ms: u64) -> FrameTime {
    FrameTime::from_duration(Duration::from_millis(ms))
}

fn ui(content: impl Fn(&mut tessryn_core::ComposeCx<'_>) + 'static) -> Composer {
    let mut ui = Composer::new(content);
    ui.set_viewport(Size::new(200.0, 200.0)).unwrap();
    ui.frame(at(0));
    ui
}

#[test]
fn the_virtual_clock_moves_only_when_told() {
    let mut clock = VirtualClock::new();
    assert_eq!(clock.now(), FrameTime::ZERO);
    assert_eq!(clock.advance(Duration::from_millis(16)), at(16));
    assert_eq!(clock.advance(Duration::from_millis(4)), at(20));
    assert_eq!(clock.now(), at(20));
}

#[test]
fn the_seeded_rng_spreads_values_below_its_bound() {
    let mut rng = SeededRng::new(7);
    let seen: std::collections::BTreeSet<u64> = (0..200).map(|_| rng.below(10)).collect();
    assert_eq!(seen.len(), 10, "every value in 0..10 shows up: {seen:?}");
    assert_eq!(rng.below(0), 0);
}

#[test]
fn descriptor_names_match_the_registry() {
    let kinds = [
        PropKind::Text,
        PropKind::Bool,
        PropKind::Number,
        PropKind::Integer,
        PropKind::Color,
    ];
    assert_eq!(
        kinds.map(PropKind::as_str),
        ["text", "bool", "number", "integer", "color"]
    );
    let stability = [
        Stability::Experimental,
        Stability::Stable,
        Stability::Deprecated,
    ];
    assert_eq!(
        stability.map(Stability::as_str),
        ["experimental", "stable", "deprecated"]
    );
    assert_eq!(
        [Platform::Android, Platform::Ios, Platform::Macos].map(Platform::as_str),
        ["android", "ios", "macos"]
    );
    assert_eq!(
        doc_text(&["  A box ", "", " you can tick. "]),
        "A box you can tick."
    );
    assert_eq!(IntoProp::<String>::into_prop("Buy milk"), "Buy milk");
    assert!(
        public_components().is_empty(),
        "no public widgets until B10"
    );
}

#[test]
fn a_frame_did_work_if_any_phase_ran() {
    assert!(!FrameReport::default().did_work());
    for phase in 0..4 {
        let mut r = FrameReport::default();
        *[
            &mut r.composed,
            &mut r.laid_out,
            &mut r.painted,
            &mut r.semantics_updated,
        ][phase] = 1;
        assert!(r.did_work(), "phase {phase} alone");
    }
}

#[test]
fn each_switch_from_idle_to_busy_is_one_frame_request() {
    let slot: Rc<Cell<Option<Signal<u32>>>> = Rc::default();
    let s = slot.clone();
    let mut ui = ui(move |cx| {
        let n = cx.remember(|| 0_u32);
        s.set(Some(n));
        cx.node("Label")
            .semantics(move |rt| Semantics::button(rt.get(n).to_string()))
            .mount();
    });
    let n = slot.get().unwrap();
    let start = ui.frame_requests();
    ui.rt().set(n, 1).unwrap();
    ui.rt().set(n, 2).unwrap();
    assert_eq!(
        ui.frame_requests(),
        start + 1,
        "two writes before a frame are one request"
    );
    ui.frame(at(16));
    ui.rt().set(n, 3).unwrap();
    assert_eq!(ui.frame_requests(), start + 2);
}

#[test]
fn two_frames_at_the_same_time_are_not_a_clock_error() {
    let mut ui = ui(|cx| {
        cx.node("Box").mount();
    });
    ui.take_diagnostics();
    ui.frame(at(0));
    assert!(ui.take_diagnostics().is_empty());
    ui.frame(at(0) + Duration::ZERO);
    ui.frame(FrameTime::ZERO);
    assert!(
        ui.take_diagnostics()
            .iter()
            .all(|d| d.code != "frame.clock-went-backwards")
    );
}

#[test]
fn nodes_report_their_kind_while_mounted() {
    let shown = Rc::new(Cell::new(true));
    let (s, ids) = (shown.clone(), Rc::new(RefCell::new(Vec::new())));
    let i = ids.clone();
    let flag: Rc<Cell<Option<Signal<bool>>>> = Rc::default();
    let f = flag.clone();
    let mut ui = ui(move |cx| {
        let on = cx.remember(|| true);
        f.set(Some(on));
        let _ = s.get();
        if cx.rt().get(on) {
            i.borrow_mut().push(cx.node("Badge").mount());
        }
    });
    let badge = ids.borrow()[0];
    assert!(ui.is_mounted(badge));
    assert_eq!(ui.kind(badge), Some("Badge"));
    ui.rt().set(flag.get().unwrap(), false).unwrap();
    ui.frame(at(16));
    assert!(!ui.is_mounted(badge));
    assert_eq!(ui.kind(badge), None);
    assert!(format!("{ui:?}").starts_with("Composer"), "{ui:?}");
}

fn act(ui: &mut Composer, node: NodeId, action: Action) -> Dispatch {
    ui.dispatch(Input::Action {
        node,
        action,
        text: Some("t".into()),
    })
}

#[test]
fn a_second_handler_for_an_action_replaces_only_that_action() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let (l1, l2, l3) = (log.clone(), log.clone(), log.clone());
    let node = Rc::new(Cell::new(None));
    let n = node.clone();
    let mut ui = ui(move |cx| {
        let (l1, l2, l3) = (l1.clone(), l2.clone(), l3.clone());
        n.set(Some(
            cx.node("Field")
                .semantics(|_| Semantics::text_field("Name", ""))
                .on_action(Action::Activate, move |_, _| {
                    l1.borrow_mut().push("first activate")
                })
                .on_action(Action::SetText, move |_, _| {
                    l2.borrow_mut().push("set text")
                })
                .on_action(Action::Activate, move |_, _| {
                    l3.borrow_mut().push("second activate")
                })
                .mount(),
        ));
    });
    let id = node.get().unwrap();
    act(&mut ui, id, Action::Activate);
    act(&mut ui, id, Action::SetText);
    assert_eq!(*log.borrow(), ["second activate", "set text"]);
}

#[test]
fn several_senders_and_effects_in_one_node_stay_separate() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let senders = Rc::new(RefCell::new(Vec::new()));
    let (l, s) = (log.clone(), senders.clone());
    let mut ui = ui(move |cx| {
        let (l2, s2) = (l.clone(), s.clone());
        cx.node("Pair")
            .content(move |cx| {
                let (l, s) = (&l2, &s2);
                for name in ["a", "b"] {
                    let l = l.clone();
                    s.borrow_mut().push(
                        cx.sender(move |_, m: u32| l.borrow_mut().push(format!("{name}{m}"))),
                    );
                }
                for name in ["e1", "e2"] {
                    let l = l.clone();
                    cx.effect(move |_, _| l.borrow_mut().push(name.to_string()));
                }
            })
            .mount();
        let l = l.clone();
        s.borrow_mut()
            .push(cx.sender(move |_, m: u32| l.borrow_mut().push(format!("root{m}"))));
    });
    ui.frame(at(16));
    assert_eq!(*log.borrow(), ["e1", "e2"], "both effects started");
    log.borrow_mut().clear();
    let all = senders.borrow().clone();
    for (i, sender) in all.iter().take(3).enumerate() {
        sender.try_send(i as u32).unwrap();
    }
    ui.frame(at(32));
    assert_eq!(*log.borrow(), ["a0", "b1", "root2"]);
    assert!(format!("{:?}", all[0]).starts_with("Sender"));
}

#[test]
fn a_slot_that_changes_type_is_replaced_once_and_then_kept() {
    let as_text: Rc<Cell<Option<Signal<bool>>>> = Rc::default();
    let tick: Rc<Cell<Option<Signal<u32>>>> = Rc::default();
    let texts: Rc<RefCell<Vec<Signal<String>>>> = Rc::default();
    let senders: Rc<RefCell<Vec<tessryn_core::Sender<String>>>> = Rc::default();
    let (a, tk, t, sd) = (
        as_text.clone(),
        tick.clone(),
        texts.clone(),
        senders.clone(),
    );
    let mut ui = Composer::new(move |cx| {
        let flag = cx.remember(|| false);
        let ticks = cx.remember(|| 0_u32);
        a.set(Some(flag));
        tk.set(Some(ticks));
        cx.rt().get(ticks);
        if cx.rt().get(flag) {
            let s = cx.remember(|| "fresh".to_string());
            t.borrow_mut().push(s);
            sd.borrow_mut().push(cx.sender(|_, _: String| {}));
        } else {
            let _ = cx.remember(|| 0_u32);
            let _ = cx.sender(|_, _: u32| {});
        }
    });
    ui.set_viewport(Size::new(10.0, 10.0)).unwrap();
    ui.frame(at(0));
    let flag = as_text.get().unwrap();
    ui.rt().set(flag, true).unwrap();
    ui.frame(at(16));
    let first = *texts.borrow().last().unwrap();
    let sender_after_switch = format!("{:?}", senders.borrow().last().unwrap());
    ui.rt().set(first, "kept".to_string()).unwrap();
    ui.rt().set(tick.get().unwrap(), 1).unwrap();
    ui.frame(at(32));
    assert_eq!(texts.borrow().len(), 2, "recomposed after the switch");
    assert_eq!(
        format!("{:?}", senders.borrow().last().unwrap()),
        sender_after_switch,
        "the new sender is kept too"
    );
    let changed = ui
        .take_diagnostics()
        .iter()
        .filter(|d| d.code == "compose.remember-order-changed")
        .count();
    assert_eq!(changed, 1, "reported once, at the switch");
    assert_eq!(
        ui.rt().get(*texts.borrow().last().unwrap()),
        "kept",
        "the new slot kept its state"
    );
}

#[test]
fn unkeyed_children_of_one_kind_are_separate_nodes() {
    let rows = Rc::new(RefCell::new(Vec::new()));
    let r = rows.clone();
    let tick: Rc<Cell<Option<Signal<u32>>>> = Rc::default();
    let tk = tick.clone();
    let mut ui = ui(move |cx| {
        let t = cx.remember(|| 0_u32);
        tk.set(Some(t));
        cx.rt().get(t);
        r.borrow_mut().clear();
        for i in 0..3 {
            r.borrow_mut().push(
                cx.node("Row")
                    .semantics(move |_| Semantics::button(format!("row {i}")))
                    .mount(),
            );
        }
    });
    let first: Vec<NodeId> = rows.borrow().clone();
    let distinct: std::collections::BTreeSet<_> = first.iter().map(ToString::to_string).collect();
    assert_eq!(distinct.len(), 3);
    ui.rt().set(tick.get().unwrap(), 1).unwrap();
    ui.frame(at(16));
    assert_eq!(*rows.borrow(), first, "each row matched its own node again");
}

#[test]
fn removing_one_kind_of_work_keeps_the_others() {
    let mode: Rc<Cell<Option<Signal<u8>>>> = Rc::default();
    let node = Rc::new(Cell::new(None));
    let (m, n) = (mode.clone(), node.clone());
    let mut ui = ui(move |cx| {
        let which = cx.remember(|| 0_u8);
        m.set(Some(which));
        let w = cx.rt().get(which);
        let mut b = cx.node("Box");
        if w != 2 {
            b = b.layout(|_| LayoutSpec::spacer().size(50.0, 40.0));
        }
        if w != 1 {
            b = b.paint(|_, s| Drawing::new().rect(Rect::from_size(s), Fill::Solid(Color::WHITE)));
        }
        n.set(Some(b.mount()));
    });
    let id = node.get().unwrap();
    let which = mode.get().unwrap();
    assert_eq!(ui.bounds(id).unwrap().size, Size::new(50.0, 40.0));
    ui.rt().set(which, 1).unwrap();
    let r = ui.frame(at(16));
    assert_eq!(
        ui.bounds(id).unwrap().size,
        Size::new(50.0, 40.0),
        "dropping paint keeps the layout"
    );
    assert_eq!(r.laid_out, 0, "and doesn't even measure it again");
    ui.rt().set(which, 2).unwrap();
    ui.frame(at(32));
    assert_eq!(
        ui.bounds(id).unwrap().size,
        Size::ZERO,
        "dropping layout resets it"
    );
}

#[test]
fn equal_semantics_are_not_a_change_and_moves_without_semantics_cost_nothing() {
    let slot: Rc<Cell<Option<Signal<u32>>>> = Rc::default();
    let s = slot.clone();
    let mut ui = ui(move |cx| {
        let n = cx.remember(|| 0_u32);
        s.set(Some(n));
        cx.node("Parity")
            .semantics(move |rt| Semantics::button(if rt.get(n) % 2 == 0 { "even" } else { "odd" }))
            .mount();
        cx.node("Spacer")
            .layout(move |rt| LayoutSpec::spacer().size(10.0, 10.0 + rt.get(n) as f32))
            .mount();
        cx.node("Plain")
            .layout(|_| LayoutSpec::spacer().size(10.0, 10.0))
            .mount();
    });
    let n = slot.get().unwrap();
    ui.rt().set(n, 2).unwrap();
    let r = ui.frame(at(16));
    assert_eq!(r.semantics_updated, 1, "the parity node reran");
    assert!(
        !r.semantics_changed,
        "even stayed even, and only plain boxes moved"
    );
    ui.rt().set(n, 3).unwrap();
    assert!(ui.frame(at(32)).semantics_changed);
}

#[test]
fn lazy_lists_with_bad_row_heights_mount_nothing() {
    for (height, count) in [
        (0.0, 5),
        (-10.0, 5),
        (f32::INFINITY, 5),
        (f32::NAN, 5),
        (10.0, 0),
    ] {
        let mounted = Rc::new(Cell::new(0));
        let m = mounted.clone();
        let mut ui = Composer::new(move |cx| {
            let scroll = cx.remember(|| 0.0_f32);
            let m = m.clone();
            cx.lazy_column(
                LazyList::new(count, height, scroll).overscan(2),
                move |cx, _| {
                    m.set(m.get() + 1);
                    cx.node("Row").mount();
                },
            );
        });
        ui.set_viewport(Size::new(100.0, 100.0)).unwrap();
        ui.frame(at(0));
        ui.frame(at(16));
        assert_eq!(mounted.get(), 0, "row height {height}, {count} rows");
    }
}

#[test]
fn unkeyed_children_are_matched_by_position_among_all_unkeyed_siblings() {
    let header: Rc<Cell<Option<Signal<bool>>>> = Rc::default();
    let row = Rc::new(Cell::new(None));
    let (h, r) = (header.clone(), row.clone());
    let mut ui = ui(move |cx| {
        let show = cx.remember(|| true);
        h.set(Some(show));
        if cx.rt().get(show) {
            cx.node("Header").mount();
        }
        r.set(Some(cx.node("Row").mount()));
    });
    let before = row.get().unwrap();
    ui.rt().set(header.get().unwrap(), false).unwrap();
    ui.frame(at(16));
    assert_ne!(
        row.get().unwrap(),
        before,
        "the row moved from position 1 to 0, so it's a new node"
    );
}

#[test]
fn a_parent_and_child_that_both_change_compose_once_each() {
    // C's slot is reused from a removed node, so C's ID sorts before its parent's; the
    // composer must still compose the parent first, by depth.
    type Flags = (Signal<bool>, Signal<bool>, Signal<u32>, Signal<u32>);
    let sig: Rc<Cell<Option<Flags>>> = Rc::default();
    let s = sig.clone();
    let mut ui = ui(move |cx| {
        let flags = (
            cx.remember(|| true),
            cx.remember(|| false),
            cx.remember(|| 0_u32),
            cx.remember(|| 0_u32),
        );
        s.set(Some(flags));
        let (show_a, show_c, parent_reads, child_reads) = flags;
        if cx.rt().get(show_a) {
            cx.node("A").mount();
        }
        cx.node("B")
            .content(move |cx| {
                cx.rt().get(parent_reads);
                if cx.rt().get(show_c) {
                    cx.node("C")
                        .content(move |cx| {
                            cx.rt().get(child_reads);
                        })
                        .mount();
                }
            })
            .mount();
    });
    let (show_a, show_c, parent_reads, child_reads) = sig.get().unwrap();
    ui.rt().set(show_a, false).unwrap();
    ui.frame(at(16));
    ui.rt().set(show_c, true).unwrap();
    ui.frame(at(32));
    let b = ui.children(ui.root())[0];
    let c = ui.children(b)[0];
    assert!(c < b, "C reused A's slot");
    ui.rt()
        .batch(|rt| {
            rt.set(parent_reads, 1).unwrap();
            rt.set(child_reads, 1).unwrap();
        })
        .unwrap();
    assert_eq!(ui.frame(at(48)).composed, 2, "B, then C once");
}

#[test]
fn resizing_a_node_without_paint_asks_for_no_extra_frame() {
    let slot: Rc<Cell<Option<Signal<f32>>>> = Rc::default();
    let s = slot.clone();
    let mut ui = ui(move |cx| {
        let h = cx.remember(|| 10.0_f32);
        s.set(Some(h));
        cx.node("Gap")
            .layout(move |rt| LayoutSpec::spacer().size(10.0, rt.get(h)))
            .mount();
    });
    ui.rt().set(slot.get().unwrap(), 20.0).unwrap();
    let requested = ui.frame_requests();
    let r = ui.frame(at(16));
    assert_eq!(
        (r.painted, ui.frame_requests()),
        (0, requested),
        "nothing to paint, nothing queued"
    );
    assert!(!ui.needs_frame());
}

#[test]
fn lazy_lists_print_their_settings() {
    let rt = tessryn_core::Runtime::new();
    let scroll = rt.signal(rt.root_scope(), 0.0_f32).unwrap();
    let shown = format!("{:?}", LazyList::new(7, 12.0, scroll).overscan(3));
    assert!(
        shown.starts_with("LazyList")
            && shown.contains("count: 7")
            && shown.contains("overscan: 3"),
        "{shown}"
    );
}
