//! Frame scheduling and phase invalidation (PRD §6.3–6.4, B04 acceptance).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use tessryn_core::layout::{LayoutSpec, Linear};
use tessryn_core::scene::{Color, Damage, DrawOp, Drawing, Fill};
use tessryn_core::semantics::Semantics;
use tessryn_core::{
    Composer, FrameTime, Key, NodeId, Phase, Rect, SendError, Signal, VirtualClock,
};

const VSYNC: Duration = Duration::from_nanos(16_666_667);

/// Hands a signal created inside composition out to the test.
fn slot<T>() -> Rc<RefCell<Option<Signal<T>>>> {
    Rc::new(RefCell::new(None))
}

fn get<T>(slot: &Rc<RefCell<Option<Signal<T>>>>) -> Signal<T> {
    slot.borrow().expect("composed")
}

/// A drawing that records a number as a rectangle's width, so a test can check which
/// value paint saw.
fn mark(n: f32) -> Drawing {
    Drawing::new().rect(Rect::new(0.0, 0.0, n, 1.0), Color::BLACK)
}

fn named(color: &str) -> Color {
    match color {
        "red" => Color::rgb8(255, 0, 0),
        "blue" => Color::rgb8(0, 0, 255),
        "green" => Color::rgb8(0, 255, 0),
        other => panic!("no colour named {other}"),
    }
}

/// The fill colour of a node's first draw.
fn fill_of(ui: &Composer, node: NodeId) -> Option<Color> {
    match ui.output::<Drawing>(node, Phase::Paint)?.ops.first()? {
        DrawOp::Rect {
            fill: Fill::Solid(c),
            ..
        } => Some(*c),
        _ => None,
    }
}

type Log = Rc<RefCell<Vec<String>>>;

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

/// A card whose layout reads `width`, paint reads `color` and semantics reads `label`.
struct Card {
    ui: Composer,
    width: Signal<u32>,
    color: Signal<&'static str>,
    label: Signal<&'static str>,
}

fn card() -> Card {
    let (w, c, l) = (slot(), slot(), slot());
    let (w2, c2, l2) = (w.clone(), c.clone(), l.clone());
    let mut ui = Composer::new(move |cx| {
        let width = cx.remember(|| 100_u32);
        let color = cx.remember(|| "red");
        let label = cx.remember(|| "Buy milk");
        (*w2.borrow_mut(), *c2.borrow_mut(), *l2.borrow_mut()) =
            (Some(width), Some(color), Some(label));
        cx.node("Column")
            .layout(|_| LayoutSpec::column(Linear::default()))
            .content(move |cx| {
                cx.node("Card")
                    .layout(move |rt| LayoutSpec::spacer().size(rt.get(width) as f32, 44.0))
                    .paint(move |rt, size| {
                        Drawing::new().rect(Rect::from_size(size), named(rt.get(color)))
                    })
                    .semantics(move |rt| Semantics::text(rt.get(label)))
                    .mount();
            })
            .mount();
    });
    let first = ui.frame(FrameTime::ZERO);
    assert_eq!(
        (
            first.composed,
            first.laid_out,
            first.painted,
            first.semantics_updated
        ),
        (2, 3, 1, 1),
        "root, column and card are each measured once"
    );
    assert!(first.scene_changed && first.semantics_changed);
    assert!(!ui.needs_frame());
    Card {
        ui,
        width: get(&w),
        color: get(&c),
        label: get(&l),
    }
}

#[test]
fn a_paint_only_change_skips_composition_and_layout() {
    let mut c = card();
    c.ui.rt().set(c.color, "blue").unwrap();
    assert!(c.ui.needs_frame());
    let r = c.ui.frame(FrameTime::ZERO + VSYNC);
    assert_eq!(
        (r.composed, r.laid_out, r.painted, r.semantics_updated),
        (0, 0, 1, 0)
    );
    assert!(r.scene_changed);
    assert!(!r.semantics_changed);
    assert_eq!(
        r.damage,
        Damage::Area(Rect::new(0.0, 0.0, 100.0, 44.0)),
        "the card, which fills the surface"
    );
    assert_eq!(c.ui.scene().op_count(), 1);
}

#[test]
fn a_semantics_only_change_produces_no_scene_change() {
    let mut c = card();
    c.ui.rt().set(c.label, "Buy oat milk").unwrap();
    let r = c.ui.frame(FrameTime::ZERO + VSYNC);
    assert_eq!(
        (r.composed, r.laid_out, r.painted, r.semantics_updated),
        (0, 0, 0, 1)
    );
    assert!(
        !r.scene_changed,
        "pixels are unchanged, so no GPU frame is needed"
    );
    assert_eq!(r.damage, Damage::None);
    assert!(r.semantics_changed);
}

#[test]
fn a_layout_change_reaches_the_parent_and_the_nodes_later_phases() {
    let mut c = card();
    c.ui.rt().set(c.width, 120).unwrap();
    let r = c.ui.frame(FrameTime::ZERO + VSYNC);
    assert_eq!(r.composed, 0);
    assert_eq!(
        r.laid_out, 3,
        "the card, then its column and the root above it"
    );
    assert_eq!(
        (r.painted, r.semantics_updated),
        (1, 0),
        "the resized card repaints; its semantics are unchanged, only its bounds"
    );
    assert!(r.scene_changed && r.semantics_changed, "bounds changed");
    assert_eq!(
        c.ui.bounds(c.ui.children(c.ui.children(c.ui.root())[0])[0])
            .map(|b| b.size.width),
        Some(120.0)
    );
}

#[test]
fn a_static_screen_requests_no_frames_for_sixty_seconds() {
    let mut c = card();
    let requests = Rc::new(RefCell::new(0));
    let r = requests.clone();
    c.ui.set_frame_waker(move || *r.borrow_mut() += 1);
    let before = c.ui.frame_requests();

    let mut clock = VirtualClock::new();
    let mut frames = 0;
    for _ in 0..60 * 60 {
        let now = clock.advance(VSYNC);
        if c.ui.needs_frame() {
            c.ui.frame(now);
            frames += 1;
        }
    }
    assert_eq!(frames, 0, "no frames while idle");
    assert_eq!(c.ui.frame_requests(), before);
    assert_eq!(*requests.borrow(), 0);

    // One change wakes the host once, however many writes it makes before the vsync.
    c.ui.rt().set(c.color, "blue").unwrap();
    c.ui.rt().set(c.color, "green").unwrap();
    c.ui.rt().set(c.label, "Done").unwrap();
    assert_eq!(*requests.borrow(), 1);
    let r = c.ui.frame(clock.advance(VSYNC));
    assert_eq!(
        (r.painted, r.semantics_updated),
        (1, 1),
        "coalesced into one frame"
    );
    assert_eq!(
        fill_of(&c.ui, c.ui.children(c.ui.children(c.ui.root())[0])[0]),
        Some(named("green"))
    );
    assert!(!c.ui.needs_frame());
}

#[test]
fn writing_an_equal_value_requests_no_frame() {
    let c = card();
    c.ui.rt().set(c.color, "red").unwrap();
    assert!(!c.ui.needs_frame());
}

/// Each row's key and its remembered `checked` flag.
type Checks = Rc<RefCell<Vec<(&'static str, Signal<bool>)>>>;

/// A keyed list of rows. Each row remembers a `checked` flag and paints its key and flag.
struct List {
    ui: Composer,
    items: Signal<Vec<&'static str>>,
    checks: Checks,
    log: Log,
}

fn list(initial: Vec<&'static str>) -> List {
    let items_slot = slot();
    let checks: Checks = Rc::default();
    let log: Log = Rc::default();
    let (s, ch, lg) = (items_slot.clone(), checks.clone(), log.clone());
    let mut ui = Composer::new(move |cx| {
        let items = cx.remember(|| initial.clone());
        *s.borrow_mut() = Some(items);
        for item in cx.rt().get(items) {
            let (ch, lg) = (ch.clone(), lg.clone());
            cx.node("Row")
                .key(item)
                .content(move |cx| {
                    let checked = cx.remember(|| false);
                    ch.borrow_mut().retain(|(k, _)| *k != item);
                    ch.borrow_mut().push((item, checked));
                    let lg = lg.clone();
                    cx.effect(move |rt, run_scope| {
                        lg.borrow_mut().push(format!("start {item}"));
                        let lg = lg.clone();
                        rt.on_cleanup(run_scope, move || {
                            lg.borrow_mut().push(format!("cancel {item}"))
                        })
                        .unwrap();
                    });
                    cx.node("Label")
                        .paint(move |rt, _| mark(if rt.get(checked) { 1.0 } else { 0.0 }))
                        .mount();
                })
                .mount();
        }
    });
    ui.frame(FrameTime::ZERO);
    let items = get(&items_slot);
    List {
        ui,
        items,
        checks,
        log,
    }
}

impl List {
    fn check(&self, key: &str) -> Signal<bool> {
        self.checks
            .borrow()
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, s)| *s)
            .expect("row exists")
    }

    fn painted(&self) -> Vec<String> {
        let ui = &self.ui;
        ui.children(ui.root())
            .iter()
            .map(|row| {
                let Some(Key::Str(item)) = ui.key(*row) else {
                    panic!("text key")
                };
                let checked = ui
                    .output::<Drawing>(ui.children(*row)[0], Phase::Paint)
                    .unwrap()
                    == mark(1.0);
                format!("{item}:{checked}")
            })
            .collect()
    }
}

#[test]
fn keyed_rows_keep_their_state_when_reordered() {
    let mut l = list(vec!["milk", "eggs", "bread"]);
    l.ui.rt().set(l.check("eggs"), true).unwrap();
    l.ui.frame(FrameTime::ZERO + VSYNC);
    let eggs_node = l.ui.children(l.ui.root())[1];

    l.ui.rt()
        .set(l.items, vec!["eggs", "bread", "milk"])
        .unwrap();
    let r = l.ui.frame(FrameTime::ZERO + VSYNC * 2);
    assert_eq!(l.painted(), ["eggs:true", "bread:false", "milk:false"]);
    assert_eq!(
        l.ui.children(l.ui.root())[0],
        eggs_node,
        "the same node moved"
    );
    assert_eq!((r.mounted, r.unmounted), (0, 0));
}

#[test]
fn effects_start_after_commit_and_are_cancelled_on_unmount() {
    let mut l = list(vec!["milk", "eggs"]);
    let first = take(&l.log);
    assert_eq!(first, ["start milk", "start eggs"]);

    l.ui.rt().set(l.items, vec!["eggs", "tea"]).unwrap();
    let r = l.ui.frame(FrameTime::ZERO + VSYNC);
    assert_eq!(
        take(&l.log),
        ["cancel milk", "start tea"],
        "eggs kept running; milk was cancelled"
    );
    assert_eq!(
        (r.mounted, r.unmounted, r.effects_started),
        (2, 2, 1),
        "tea and its label in, milk and its label out"
    );
    assert!(
        l.ui.rt().try_get(l.check("milk")).is_err(),
        "milk's remembered state is disposed"
    );
}

#[test]
fn an_effect_write_schedules_the_next_frame_instead_of_recomposing_now() {
    let count = slot();
    let c2 = count.clone();
    let mut ui = Composer::new(move |cx| {
        let n = cx.remember(|| 0_u32);
        *c2.borrow_mut() = Some(n);
        cx.effect(move |rt, _| {
            if rt.peek(n).unwrap() == 0 {
                rt.set(n, 1).unwrap();
            }
        });
        cx.node("Text")
            .paint(move |rt, _| mark(rt.get(n) as f32))
            .mount();
    });
    let first = ui.frame(FrameTime::ZERO);
    assert_eq!((first.painted, first.effects_started), (1, 1));
    assert_eq!(
        ui.output::<Drawing>(ui.children(ui.root())[0], Phase::Paint),
        Some(mark(0.0)),
        "this frame used the committed value"
    );
    assert!(
        ui.needs_frame(),
        "the effect's write asks for another frame"
    );
    let second = ui.frame(FrameTime::ZERO + VSYNC);
    assert_eq!((second.composed, second.painted), (0, 1));
    assert_eq!(
        ui.output::<Drawing>(ui.children(ui.root())[0], Phase::Paint),
        Some(mark(1.0))
    );
    assert_eq!(ui.rt().get(get(&count)), 1);
}

#[test]
fn composition_layout_and_paint_cannot_write_state() {
    let mut ui = Composer::new(|cx| {
        let n = cx.remember(|| 0_u32);
        let _ = cx.rt().set(n, 1);
        cx.node("Bad")
            .layout(move |rt| {
                let _ = rt.set(n, 2);
                LayoutSpec::default()
            })
            .paint(move |rt, _| mark(if rt.set(n, 3).is_err() { 1.0 } else { 0.0 }))
            .mount();
    });
    let r = ui.frame(FrameTime::ZERO);
    let codes: Vec<_> = ui
        .take_diagnostics()
        .iter()
        .map(|d| (d.code, d.message.split(' ').nth(4).unwrap_or("").to_owned()))
        .collect();
    assert_eq!(
        codes,
        [
            ("phase.write-during-phase", "compose;".to_owned()),
            ("phase.write-during-phase", "layout;".to_owned()),
            ("phase.write-during-phase", "paint;".to_owned()),
        ]
    );
    assert_eq!(
        ui.output::<Drawing>(ui.children(ui.root())[0], Phase::Paint),
        Some(mark(1.0)),
        "the write was refused"
    );
    assert!(
        !ui.needs_frame(),
        "a rejected write doesn't cause hidden repeated work"
    );
    assert_eq!(r.composed, 1);
}

#[test]
fn messages_from_other_threads_are_delivered_or_dropped_with_their_node() {
    let show = slot();
    let total = slot();
    let sender = Rc::new(RefCell::new(None));
    let (sh, to, se) = (show.clone(), total.clone(), sender.clone());
    let mut ui = Composer::new(move |cx| {
        let visible = cx.remember(|| true);
        let sum = cx.remember(|| 0_u64);
        *sh.borrow_mut() = Some(visible);
        *to.borrow_mut() = Some(sum);
        if cx.rt().get(visible) {
            let se = se.clone();
            cx.node("Downloader")
                .content(move |cx| {
                    *se.borrow_mut() = Some(cx.sender(move |rt, bytes: u64| {
                        rt.update(sum, |s| *s += bytes).unwrap();
                    }));
                })
                .mount();
        }
    });
    ui.frame(FrameTime::ZERO);
    let tx = sender.borrow().clone().unwrap();

    let worker = std::thread::spawn({
        let tx = tx.clone();
        move || {
            tx.try_send(40).unwrap();
            tx.try_send(2).unwrap();
        }
    });
    worker.join().unwrap();
    assert!(ui.needs_frame(), "queued messages need a frame");
    let r = ui.frame(FrameTime::ZERO + VSYNC);
    assert_eq!((r.messages_delivered, r.messages_dropped), (2, 0));
    assert_eq!(ui.rt().get(get(&total)), 42);

    ui.rt().set(get(&show), false).unwrap();
    ui.frame(FrameTime::ZERO + VSYNC * 2);
    tx.try_send(100).unwrap();
    let r = ui.frame(FrameTime::ZERO + VSYNC * 3);
    assert_eq!(
        (r.messages_delivered, r.messages_dropped),
        (0, 1),
        "the node is gone, so the message is dropped"
    );
    assert_eq!(ui.rt().get(get(&total)), 42);

    let mut full = None;
    for i in 0..2000 {
        if let Err(e) = tx.try_send(i) {
            full = Some(e);
            break;
        }
    }
    assert!(
        matches!(full, Some(SendError::Full(_))),
        "the queue is bounded"
    );
    drop(ui);
    assert_eq!(tx.try_send(1), Err(SendError::Closed(1)));
}

#[test]
fn duplicate_keys_and_a_backwards_clock_are_diagnosed() {
    let mut ui = Composer::new(|cx| {
        for _ in 0..2 {
            cx.node("Row").key("same").mount();
        }
    });
    ui.frame(FrameTime::ZERO + VSYNC);
    ui.frame(FrameTime::ZERO);
    let codes: Vec<_> = ui.take_diagnostics().into_iter().map(|d| d.code).collect();
    assert_eq!(
        codes,
        ["compose.duplicate-key", "frame.clock-went-backwards"]
    );
    assert_eq!(ui.children(ui.root()).len(), 2, "both rows still mount");
}

#[test]
fn removing_a_branch_unmounts_its_subtree() {
    let show = slot();
    let sh = show.clone();
    let mut ui = Composer::new(move |cx| {
        let visible = cx.remember(|| true);
        *sh.borrow_mut() = Some(visible);
        if cx.rt().get(visible) {
            cx.node("Panel")
                .content(|cx| {
                    for i in 0..3 {
                        cx.node("Item")
                            .key(i)
                            .paint(move |_, _| mark(i as f32))
                            .mount();
                    }
                })
                .mount();
        }
    });
    ui.frame(FrameTime::ZERO);
    assert_eq!(ui.node_count(), 5);
    let panel = ui.children(ui.root())[0];
    ui.rt().set(get(&show), false).unwrap();
    let r = ui.frame(FrameTime::ZERO + VSYNC);
    assert_eq!(r.unmounted, 4);
    assert_eq!(ui.node_count(), 1);
    assert!(!ui.is_mounted(panel));
    assert!(!ui.needs_frame());
}
