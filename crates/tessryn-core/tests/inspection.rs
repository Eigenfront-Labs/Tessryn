//! The composer's inspection helpers and measurer swap: frame reports, pending
//! phases, node IDs and last sizes seen during composition.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use tessryn_core::layout::{FixedAdvance, LayoutSpec, Linear, TextStyle};
use tessryn_core::semantics::{Role, Semantics};
use tessryn_core::{Composer, FrameTime, NodeId, Phase, Signal, Size};

const VSYNC: Duration = Duration::from_nanos(16_666_667);
const STYLE: TextStyle = TextStyle {
    size: 10.0,
    line_height: 1.0,
};

type Seen = Rc<RefCell<Vec<(NodeId, Option<Size>)>>>;

/// A column with a text title and a box whose content records `(node_id, last_size)`
/// each time it composes. `tick` forces the box to compose again.
fn screen(seen: Seen, tick: Rc<RefCell<Option<Signal<u32>>>>) -> Composer {
    Composer::new(move |cx| {
        let t = cx.remember(|| 0_u32);
        *tick.borrow_mut() = Some(t);
        let seen = seen.clone();
        cx.node("Column")
            .layout(|_| LayoutSpec::column(Linear::default()))
            .content(move |cx| {
                cx.node("Title")
                    .layout(|_| LayoutSpec::text("Tasks", STYLE))
                    .semantics(|_| Semantics::new(Role::Header).label("Tasks"))
                    .mount();
                let seen = seen.clone();
                cx.node("Box")
                    .layout(|_| LayoutSpec::spacer().size(30.0, 20.0))
                    .content(move |cx| {
                        cx.rt().get(t);
                        seen.borrow_mut().push((cx.node_id(), cx.last_size()));
                    })
                    .mount();
            })
            .mount();
    })
}

fn title(ui: &Composer) -> NodeId {
    ui.semantic_tree().by_role_and_label(Role::Header, "Tasks")[0].id
}

#[test]
fn reports_count_frames_and_start_at_zero() {
    let mut ui = screen(Rc::default(), Rc::default());
    assert_eq!(ui.last_report().frame, 0, "no frame yet");
    let first = ui.frame(FrameTime::ZERO);
    assert_eq!(first.frame, 1);
    assert_eq!(
        ui.last_report(),
        &first,
        "last_report is the frame just run"
    );
    let second = ui.frame(FrameTime::ZERO + VSYNC);
    assert_eq!(
        (second.frame, second.composed, second.laid_out),
        (2, 0, 0),
        "nothing to do"
    );
    assert_eq!(ui.last_report().frame, 2);
    assert_eq!(ui.last_report().time, FrameTime::ZERO + VSYNC);
}

#[test]
fn pending_phases_show_what_the_next_frame_will_do_and_clear_after_it() {
    let seen: Seen = Rc::default();
    let tick = Rc::default();
    let mut ui = screen(Rc::clone(&seen), Rc::clone(&tick));
    let root = ui.root();
    assert!(
        ui.pending_phases(root).contains(&Phase::Compose),
        "the first frame composes the root"
    );
    ui.frame(FrameTime::ZERO);
    assert!(ui.pending_phases(root).is_empty());
    let boxed = seen.borrow()[0].0;
    assert!(ui.pending_phases(boxed).is_empty());

    let t = tick.borrow().unwrap();
    ui.rt().set(t, 1).unwrap();
    assert_eq!(
        ui.pending_phases(boxed),
        [Phase::Compose],
        "only the box read the signal"
    );
    assert!(
        ui.pending_phases(root).is_empty(),
        "its parent isn't waiting"
    );
    ui.frame(FrameTime::ZERO + VSYNC);
    assert!(ui.pending_phases(boxed).is_empty(), "the frame cleared it");
}

#[test]
fn compose_sees_its_own_node_and_its_last_laid_out_size() {
    let seen: Seen = Rc::default();
    let tick = Rc::default();
    let mut ui = screen(Rc::clone(&seen), Rc::clone(&tick));
    ui.frame(FrameTime::ZERO);
    let first = seen.borrow()[0];
    assert_eq!(first.1, None, "not laid out yet on the first compose");
    assert_eq!(
        ui.geometry(first.0).map(|g| g.size),
        Some(Size::new(30.0, 20.0))
    );

    let t = tick.borrow().unwrap();
    ui.rt().set(t, 1).unwrap();
    ui.frame(FrameTime::ZERO + VSYNC);
    let again = seen.borrow()[1];
    assert_eq!(again.0, first.0, "the same node composes again");
    assert_eq!(
        again.1,
        Some(Size::new(30.0, 20.0)),
        "it now knows its size"
    );
}

#[test]
fn a_new_text_measurer_remeasures_on_the_next_frame() {
    let mut ui = screen(Rc::default(), Rc::default());
    ui.frame(FrameTime::ZERO);
    let narrow = ui.geometry(title(&ui)).unwrap().size.width;
    ui.set_text_measurer(FixedAdvance { advance: 1.0 });
    assert!(ui.needs_frame(), "swapping the measurer schedules a frame");
    let r = ui.frame(FrameTime::ZERO + VSYNC);
    assert!(r.laid_out > 0 && r.composed == 0, "layout only: {r:?}");
    let wide = ui.geometry(title(&ui)).unwrap().size.width;
    assert_eq!(wide, narrow * 2.0, "twice the advance, twice the width");
}
