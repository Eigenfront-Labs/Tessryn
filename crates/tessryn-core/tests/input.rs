//! Input routing through `Composer::dispatch`, the one path hosts and tests share.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use tessryn_core::layout::{Arrange, CrossAlign, LayoutSpec, Linear};
use tessryn_core::semantics::{Action, Semantics};
use tessryn_core::{Composer, Dispatch, FrameTime, Input, NodeId, Point, Signal, Size};

type Log = Rc<RefCell<Vec<String>>>;
type State = (Signal<u32>, Signal<bool>);

struct Fixture {
    ui: Composer,
    log: Log,
    count: Signal<u32>,
    enabled: Signal<bool>,
    nodes: Rc<RefCell<Vec<NodeId>>>,
}

/// A column with: a button that counts taps (disabled while `enabled` is false), a
/// checkbox, a node listing Activate with no handler, and a text field.
fn fixture() -> Fixture {
    let log: Log = Rc::default();
    let slots: Rc<RefCell<Option<State>>> = Rc::default();
    let nodes: Rc<RefCell<Vec<NodeId>>> = Rc::default();
    let (l, sl, nd) = (log.clone(), slots.clone(), nodes.clone());
    let mut ui = Composer::new(move |cx| {
        let count = cx.remember(|| 0_u32);
        let enabled = cx.remember(|| true);
        *sl.borrow_mut() = Some((count, enabled));
        let (l, nd) = (l.clone(), nd.clone());
        cx.node("Column")
            .layout(|_| {
                LayoutSpec::column(Linear {
                    spacing: 0.0,
                    arrange: Arrange::Start,
                    cross: CrossAlign::Stretch,
                })
            })
            .content(move |cx| {
                let l2 = l.clone();
                // The handler captures the label read at composition, so a recomposed
                // handler must replace the old one.
                let label = format!("Count {}", cx.rt().get(count));
                let button = cx
                    .node("Button")
                    .layout(|_| LayoutSpec::spacer().height(40.0))
                    .semantics(move |rt| {
                        let s = Semantics::button("Count");
                        if rt.get(enabled) { s } else { s.disabled() }
                    })
                    .on_action(Action::Activate, move |rt, e| {
                        l2.borrow_mut().push(format!("{label}: {:?}", e.action));
                        let n = rt.get(count);
                        // Two writes in one handler are one transaction.
                        rt.set(count, n + 1).unwrap();
                        rt.set(count, n + 2).unwrap();
                        rt.set(count, n + 1).unwrap();
                    })
                    .mount();
                let l3 = l.clone();
                let check = cx
                    .node("Check")
                    .layout(|_| LayoutSpec::spacer().height(40.0))
                    .semantics(|_| Semantics::checkbox("Done", false))
                    .on_action(Action::Toggle, move |_, e| {
                        l3.borrow_mut().push(format!("toggle {:?}", e.text))
                    })
                    .mount();
                let mute = cx
                    .node("Mute")
                    .layout(|_| LayoutSpec::spacer().height(40.0))
                    .semantics(|_| Semantics::button("No handler"))
                    .mount();
                let l4 = l.clone();
                let field = cx
                    .node("Field")
                    .layout(|_| LayoutSpec::spacer().height(40.0))
                    .semantics(|_| Semantics::text_field("Name", ""))
                    .on_action(Action::SetText, move |_, e| {
                        l4.borrow_mut().push(format!("text {:?}", e.text))
                    })
                    .mount();
                *nd.borrow_mut() = vec![button, check, mute, field];
            })
            .mount();
    });
    ui.set_viewport(Size::new(200.0, 400.0)).unwrap();
    ui.frame(FrameTime::ZERO);
    let (count, enabled) = slots.borrow().unwrap();
    Fixture {
        ui,
        log,
        count,
        enabled,
        nodes,
    }
}

fn at(ms: u64) -> FrameTime {
    FrameTime::ZERO + Duration::from_millis(ms)
}

#[test]
fn a_tap_reaches_the_control_under_it_as_one_transaction() {
    let mut f = fixture();
    let button = f.nodes.borrow()[0];
    let before = f.ui.rt().stats().version;
    assert_eq!(
        f.ui.dispatch(Input::Tap(Point::new(100.0, 20.0))),
        Dispatch::Handled {
            node: button,
            action: Action::Activate
        }
    );
    assert_eq!(f.ui.rt().get(f.count), 1);
    assert_eq!(
        f.ui.rt().stats().version,
        before + 1,
        "three writes, one transaction"
    );
    assert!(
        f.ui.needs_frame(),
        "the write schedules a frame; it doesn't run one"
    );
    assert_eq!(*f.log.borrow(), ["Count 0: Activate"]);

    // After the frame, the recomposed handler replaced the old one.
    f.ui.frame(at(16));
    f.ui.dispatch(Input::Tap(Point::new(100.0, 20.0)));
    assert_eq!(f.log.borrow().last().unwrap(), "Count 1: Activate");
}

#[test]
fn a_tap_on_a_checkbox_toggles_it_and_empty_space_does_nothing() {
    let mut f = fixture();
    let check = f.nodes.borrow()[1];
    assert_eq!(
        f.ui.dispatch(Input::Tap(Point::new(10.0, 60.0))),
        Dispatch::Handled {
            node: check,
            action: Action::Toggle
        }
    );
    assert_eq!(
        f.ui.dispatch(Input::Tap(Point::new(100.0, 300.0))),
        Dispatch::NoTarget
    );
    assert_eq!(
        f.ui.dispatch(Input::Tap(Point::new(-5.0, 20.0))),
        Dispatch::NoTarget,
        "outside the window"
    );
    assert_eq!(*f.log.borrow(), ["toggle None"]);
}

#[test]
fn disabled_unhandled_and_removed_targets_run_nothing() {
    let mut f = fixture();
    let [button, _, mute, field] = f.nodes.borrow()[..] else {
        unreachable!()
    };
    assert_eq!(
        f.ui.dispatch(Input::Tap(Point::new(100.0, 100.0))),
        Dispatch::Unhandled {
            node: mute,
            action: Action::Activate
        }
    );
    assert_eq!(
        f.ui.dispatch(Input::Action {
            node: button,
            action: Action::Toggle,
            text: None
        }),
        Dispatch::Unhandled {
            node: button,
            action: Action::Toggle
        }
    );

    f.ui.rt().set(f.enabled, false).unwrap();
    f.ui.frame(at(16));
    let direct = Input::Action {
        node: button,
        action: Action::Activate,
        text: None,
    };
    assert_eq!(
        f.ui.dispatch(direct.clone()),
        Dispatch::Disabled { node: button }
    );
    assert_eq!(
        f.ui.dispatch(Input::Tap(Point::new(100.0, 20.0))),
        Dispatch::NoTarget,
        "taps skip disabled controls"
    );
    assert_eq!(f.ui.rt().get(f.count), 0);
    assert!(f.log.borrow().is_empty());

    let text = Input::Action {
        node: field,
        action: Action::SetText,
        text: Some("Ada".into()),
    };
    assert!(matches!(f.ui.dispatch(text), Dispatch::Handled { .. }));
    assert_eq!(*f.log.borrow(), ["text Some(\"Ada\")"]);

    let gone: NodeId = "n999v0".parse().unwrap();
    assert_eq!(
        f.ui.dispatch(Input::Action {
            node: gone,
            action: Action::Activate,
            text: None
        }),
        Dispatch::StaleNode
    );
}

#[test]
fn a_handler_that_keeps_sending_gets_one_delivery_per_frame() {
    let delivered = Rc::new(RefCell::new(0_u32));
    let d = delivered.clone();
    let mut ui = Composer::new(move |cx| {
        let me: Rc<RefCell<Option<tessryn_core::Sender<u32>>>> = Rc::default();
        let (again, d) = (me.clone(), d.clone());
        let sender = cx.sender(move |_, n: u32| {
            *d.borrow_mut() += 1;
            if let Some(s) = again.borrow().as_ref() {
                let _ = s.try_send(n + 1);
            }
        });
        let _ = sender.try_send(0);
        *me.borrow_mut() = Some(sender);
        cx.node("Spinner").mount();
    });
    ui.frame(FrameTime::ZERO);
    for i in 1..=5 {
        let report = ui.frame(at(16 * i));
        assert_eq!(report.messages_delivered, 1, "frame {i}");
        assert!(
            ui.needs_frame(),
            "the resent message asks for the next frame"
        );
    }
    assert_eq!(*delivered.borrow(), 5);
}
