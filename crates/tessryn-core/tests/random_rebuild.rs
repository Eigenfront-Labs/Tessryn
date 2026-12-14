//! Randomized incremental-versus-full-rebuild check (PRD §6.4).
//!
//! A keyed list where every row has state read in different phases: its label in
//! composition, its width in layout, its colour in paint and its "done" flag in
//! semantics, plus a shared scale read by every row's layout. Each seed applies random
//! edits (insert, remove, move, and changes to each kind of state) frame by frame. After
//! every frame the incrementally updated tree must match a composer built from scratch
//! from the same model: same rows in the same order, same outputs in every phase.
//!
//! The model also says which phases each edit should touch, and the frame report must
//! not do more: a colour edit must not compose or lay out, for example.
//!
//! The committed scene must match the rebuild's too, and redrawing only the damage the
//! frame reported, over the previous frame's pixels, must give exactly the pixels of a
//! full redraw (PRD §8.1, §8.3).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use tessryn_core::layout::{Align2, LayoutSpec};
use tessryn_core::scene::{Color, Damage, Drawing, ImageStore, ReferenceRenderer};
use tessryn_core::semantics::Semantics;
use tessryn_core::{Composer, FrameReport, FrameTime, NodeId, Phase, Rect, Signal, Size};

/// Cell colours; one is translucent so overlapping cells blend.
const PALETTE: [Color; 3] = [
    Color::rgba(0.9, 0.2, 0.1, 1.0),
    Color::rgba(0.1, 0.4, 0.9, 1.0),
    Color::rgba(0.2, 0.8, 0.3, 0.6),
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// One row of the model, and the app state that mirrors it.
#[derive(Clone, Debug, PartialEq)]
struct RowModel {
    id: i64,
    label: String,
    width: u32,
    color: u32,
    done: bool,
}

#[derive(Clone, Copy)]
struct RowState {
    label: Signal<String>,
    width: Signal<u32>,
    color: Signal<u32>,
    done: Signal<bool>,
}

/// The app: rows keyed by ID; each row's state lives in signals owned by the app's
/// store, so the rebuild can start from the same model.
struct App {
    ui: Composer,
    order: Signal<Vec<i64>>,
    scale: Signal<u32>,
    rows: Rc<RefCell<Vec<(i64, RowState)>>>,
}

fn build(model: &[RowModel], scale: u32) -> App {
    let rows: Rc<RefCell<Vec<(i64, RowState)>>> = Rc::default();
    let handles = Rc::new(RefCell::new(None));
    let (r, h) = (rows.clone(), handles.clone());
    let model = model.to_vec();
    let mut ui = Composer::new(move |cx| {
        let rt = cx.rt();
        if h.borrow().is_none() {
            let root = rt.root_scope();
            let order = rt
                .signal(root, model.iter().map(|m| m.id).collect::<Vec<_>>())
                .unwrap();
            let scale = rt.signal(root, scale).unwrap();
            for m in &model {
                r.borrow_mut().push((m.id, new_state(rt, root, m)));
            }
            *h.borrow_mut() = Some((order, scale, root));
        }
        let (order, scale, _) = h.borrow().unwrap();
        for id in rt.get(order) {
            let state = r
                .borrow()
                .iter()
                .find(|(i, _)| *i == id)
                .map(|(_, s)| *s)
                .unwrap();
            // Rows sit on a grid by ID, so they keep their place when the order changes
            // and some of them overlap.
            let (x, y) = ((id % 4) as f32 * 14.0, ((id / 4) % 8) as f32 * 7.0);
            cx.node("Row")
                .key(id)
                .layout(move |_| LayoutSpec::boxed(Align2::TOP_LEFT).offset(x, y))
                .content(move |cx| {
                    let label = cx.rt().get(state.label);
                    cx.node("Cell")
                        .layout(move |rt| {
                            LayoutSpec::spacer()
                                .size((rt.get(state.width) * rt.get(scale)) as f32, 6.0)
                        })
                        .paint(move |rt, size| {
                            Drawing::new().rounded(
                                Rect::from_size(size),
                                2.0,
                                PALETTE[rt.get(state.color) as usize],
                            )
                        })
                        .semantics(move |rt| Semantics::checkbox(label.clone(), rt.get(state.done)))
                        .mount();
                })
                .mount();
        }
    });
    ui.set_viewport(Size::new(64.0, 64.0)).unwrap();
    ui.frame(FrameTime::ZERO);
    let (order, scale, _) = handles.borrow().unwrap();
    App {
        ui,
        order,
        scale,
        rows,
    }
}

fn new_state(rt: &tessryn_core::Runtime, scope: tessryn_core::ScopeId, m: &RowModel) -> RowState {
    RowState {
        label: rt.signal(scope, m.label.clone()).unwrap(),
        width: rt.signal(scope, m.width).unwrap(),
        color: rt.signal(scope, m.color).unwrap(),
        done: rt.signal(scope, m.done).unwrap(),
    }
}

type Snapshot = Vec<(
    i64,
    Option<u32>,
    Option<Drawing>,
    Option<(Option<String>, Option<bool>)>,
)>;

fn snapshot(ui: &Composer) -> Snapshot {
    let cell = |row: NodeId| ui.children(row)[0];
    ui.children(ui.root())
        .iter()
        .map(|row| {
            let id = match ui.key(*row) {
                Some(tessryn_core::Key::Int(i)) => *i,
                other => panic!("unexpected key {other:?}"),
            };
            let c = cell(*row);
            (
                id,
                ui.geometry(c).map(|g| g.size.width as u32),
                ui.output(c, Phase::Paint),
                ui.output::<Semantics>(c, Phase::Semantics)
                    .map(|s| (s.label, s.checked)),
            )
        })
        .collect()
}

/// Which phases an edit may cause.
#[derive(Default, Clone, Copy)]
struct Allowed {
    compose: bool,
    layout: bool,
    paint: bool,
    semantics: bool,
}

/// A structural edit recomposes the parent, and recomposition reruns every phase of the
/// subtree it mounts (PRD §6.4: "reconcile affected scope, layout, paint, semantics").
/// Skipping unchanged children needs comparable inputs and is later work.
const STRUCTURAL: Allowed = Allowed {
    compose: true,
    layout: true,
    paint: true,
    semantics: true,
};

fn check_allowed(seed: u64, step: usize, allowed: Allowed, r: &FrameReport) {
    let msg = |what| format!("seed {seed} step {step}: {what} ran but no edit needed it: {r:?}");
    assert!(allowed.compose || r.composed == 0, "{}", msg("composition"));
    assert!(allowed.layout || r.laid_out == 0, "{}", msg("layout"));
    assert!(allowed.paint || r.painted == 0, "{}", msg("paint"));
    assert!(
        allowed.semantics || r.semantics_updated == 0,
        "{}",
        msg("semantics")
    );
}

fn run_seed(seed: u64) {
    let mut rng = Rng(seed);
    let mut next_id = 0;
    let mut new_row = |rng: &mut Rng| {
        next_id += 1;
        RowModel {
            id: next_id,
            label: format!("row {next_id}"),
            width: 1 + rng.below(4) as u32,
            color: rng.below(3) as u32,
            done: false,
        }
    };
    let mut model: Vec<RowModel> = (0..1 + rng.below(5)).map(|_| new_row(&mut rng)).collect();
    let mut scale = 1;
    let app = build(&model, scale);
    let mut ui = app.ui;
    let renderer = ReferenceRenderer::default();
    let images = ImageStore::new(0);
    let mut screen = renderer.render(&ui.scene(), &images).unwrap();

    for step in 0..40 {
        let edits = 1 + rng.below(3);
        let mut allowed = Allowed::default();
        let rt = ui.rt();
        rt.batch(|rt| {
            for _ in 0..edits {
                let state = |id: i64| {
                    app.rows
                        .borrow()
                        .iter()
                        .find(|(i, _)| *i == id)
                        .map(|(_, s)| *s)
                        .unwrap()
                };
                match (rng.below(8), model.is_empty()) {
                    (0, _) | (_, true) => {
                        let row = new_row(&mut rng);
                        let root = rt.root_scope();
                        app.rows
                            .borrow_mut()
                            .push((row.id, new_state(rt, root, &row)));
                        let at = rng.below(model.len() + 1);
                        model.insert(at, row);
                        allowed = STRUCTURAL;
                    }
                    (1, _) => {
                        model.remove(rng.below(model.len()));
                        allowed = STRUCTURAL;
                    }
                    (2, _) => {
                        let row = model.remove(rng.below(model.len()));
                        model.insert(rng.below(model.len() + 1), row);
                        allowed = STRUCTURAL;
                    }
                    (3, _) => {
                        let i = rng.below(model.len());
                        model[i].label = format!("{} *", model[i].label);
                        rt.set(state(model[i].id).label, model[i].label.clone())
                            .unwrap();
                        // A new label recomposes the row, which remounts its cell's work.
                        allowed = STRUCTURAL;
                    }
                    (4, _) => {
                        let i = rng.below(model.len());
                        model[i].width = 1 + rng.below(4) as u32;
                        rt.set(state(model[i].id).width, model[i].width).unwrap();
                        // A resized cell repaints. Its semantics don't rerun: only bounds move.
                        (allowed.layout, allowed.paint) = (true, true);
                    }
                    (5, _) => {
                        let i = rng.below(model.len());
                        model[i].color = rng.below(3) as u32;
                        rt.set(state(model[i].id).color, model[i].color).unwrap();
                        allowed.paint = true;
                    }
                    (6, _) => {
                        let i = rng.below(model.len());
                        model[i].done = !model[i].done;
                        rt.set(state(model[i].id).done, model[i].done).unwrap();
                        allowed.semantics = true;
                    }
                    _ => {
                        scale = 1 + rng.below(3) as u32;
                        rt.set(app.scale, scale).unwrap();
                        (allowed.layout, allowed.paint) = (true, true);
                    }
                }
            }
            rt.set(app.order, model.iter().map(|m| m.id).collect())
                .unwrap();
        })
        .unwrap();

        let report = ui.frame(FrameTime::ZERO + Duration::from_millis(16 * (step as u64 + 1)));
        check_allowed(seed, step, allowed, &report);
        assert!(
            !ui.needs_frame(),
            "seed {seed} step {step}: work left after the frame"
        );

        let fresh = build(&model, scale);
        assert_eq!(
            snapshot(&ui),
            snapshot(&fresh.ui),
            "seed {seed} step {step}: incremental tree differs from a rebuild"
        );
        assert_eq!(
            ui.scene().dump(),
            fresh.ui.scene().dump(),
            "seed {seed} step {step}: incremental scene differs from a rebuild"
        );
        if !report.scene_changed {
            assert_eq!(report.damage, Damage::None, "seed {seed} step {step}");
        }
        renderer
            .render_damage(&ui.scene(), &images, &mut screen, report.damage)
            .unwrap();
        let full = renderer.render(&ui.scene(), &images).unwrap();
        assert_eq!(
            screen.max_difference(&full),
            Some(0.0),
            "seed {seed} step {step}: redrawing {:?} missed a change",
            report.damage
        );
        assert!(
            ui.take_diagnostics().is_empty(),
            "seed {seed} step {step}: unexpected diagnostics"
        );
    }
}

#[test]
fn incremental_frames_match_a_full_rebuild() {
    for seed in 0..200 {
        run_seed(seed);
    }
}
