//! Reference renderer and scene tests (PRD §8.1, §8.3; B06 acceptance): drawing order,
//! clipping, alpha, gradients, images, stale resources, snapshots and damage.

use std::f32::consts::FRAC_PI_4;

use tessryn_scene::{
    Color, Damage, DrawOp, Drawing, Fill, Group, Image, ImageStore, Pixmap, ReferenceRenderer,
    RenderError, Scene,
};
use tessryn_types::{Arena, NodeId, Point, Rect, Size, Transform};

const RED: Color = Color::rgba(1.0, 0.0, 0.0, 1.0);
const BLUE: Color = Color::rgba(0.0, 0.0, 1.0, 1.0);
const EPS: f32 = 1e-5;

fn nodes(n: usize) -> Vec<NodeId> {
    let mut arena: Arena<(), NodeId> = Arena::new();
    (0..n).map(|_| arena.insert(())).collect()
}

fn store() -> ImageStore {
    ImageStore::new(1 << 20)
}

/// Builds a scene of top-level node groups, each `(transform, clip, drawing)`.
fn scene(size: f32, ids: &[NodeId], groups: &[(Transform, Option<Rect>, Drawing)]) -> Scene {
    let mut b = Scene::builder(Size::new(size, size));
    for (id, (t, clip, d)) in ids.iter().zip(groups) {
        b.push(Group {
            node: Some(*id),
            transform: *t,
            clip: *clip,
            opacity: d.opacity,
        });
        for op in &d.ops {
            b.draw(op.clone());
        }
        b.pop();
    }
    b.finish().unwrap()
}

fn render(s: &Scene) -> Pixmap {
    ReferenceRenderer::default().render(s, &store()).unwrap()
}

fn close(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < EPS)
}

#[test]
fn later_draws_paint_over_earlier_ones() {
    let ids = nodes(2);
    let s = scene(
        10.0,
        &ids,
        &[
            (
                Transform::IDENTITY,
                None,
                Drawing::new().rect(Rect::new(0.0, 0.0, 6.0, 6.0), RED),
            ),
            (
                Transform::translate(4.0, 4.0),
                None,
                Drawing::new().rect(Rect::new(0.0, 0.0, 6.0, 6.0), BLUE),
            ),
        ],
    );
    let p = render(&s);
    assert_eq!(p.rgba8(1, 1), [255, 0, 0, 255]);
    assert_eq!(p.rgba8(5, 5), [0, 0, 255, 255], "the later group is on top");
    assert_eq!(p.rgba8(9, 9), [0, 0, 255, 255]);
    assert_eq!(p.rgba8(9, 0), [0, 0, 0, 0]);
}

#[test]
fn rounded_rect_and_stroke_golden() {
    let ids = nodes(1);
    let d = Drawing::new()
        .rounded(Rect::new(1.0, 1.0, 10.0, 6.0), 3.0, RED)
        .stroke(Rect::new(1.0, 1.0, 10.0, 6.0), 3.0, 1.0, BLUE);
    let p = render(&scene(12.0, &ids, &[(Transform::IDENTITY, None, d)]));
    // The outline is centred on the edge, so it reaches half a pixel outside the
    // rectangle: the outer ring of pixels is half covered.
    let golden = "\
..-++++++-..
.-++####++-.
-+########+-
++########++
++########++
-+########+-
.-++####++-.
..-++++++-..
............
............
............
............
";
    assert_eq!(p.ascii(), golden, "\n{}", p.ascii());
    assert_eq!(
        p.rgba8(0, 4),
        [0, 0, 255, 128],
        "half-covered outline pixel"
    );
    assert_eq!(p.rgba8(5, 4), [255, 0, 0, 255], "fill inside the outline");
    assert_eq!(
        p.rgba8(5, 1),
        [128, 0, 128, 255],
        "the outline covers half of row 1, over the red fill"
    );
}

#[test]
fn nested_and_rotated_clips() {
    let mut b = Scene::builder(Size::new(20.0, 20.0));
    b.push(Group {
        node: None,
        transform: Transform::IDENTITY,
        clip: Some(Rect::new(0.0, 0.0, 12.0, 12.0)),
        opacity: 1.0,
    });
    b.push(Group {
        node: None,
        transform: Transform::translate(6.0, 6.0),
        clip: Some(Rect::new(0.0, 0.0, 10.0, 10.0)),
        opacity: 1.0,
    });
    b.draw(DrawOp::Rect {
        rect: Rect::new(-6.0, -6.0, 20.0, 20.0),
        radius: 0.0,
        fill: RED.into(),
    });
    b.pop().pop();
    let p = render(&b.finish().unwrap());
    assert_eq!(p.rgba8(8, 8)[3], 255, "inside both clips");
    assert_eq!(p.rgba8(3, 3)[3], 0, "outside the inner clip");
    assert_eq!(p.rgba8(14, 14)[3], 0, "outside the outer clip");

    // A 10x10 clip rotated 45 degrees is a diamond; its bounding box corners stay empty.
    let mut b = Scene::builder(Size::new(20.0, 20.0));
    let t = Transform::rotate(FRAC_PI_4).then(Transform::translate(10.0, 2.0));
    b.push(Group {
        node: None,
        transform: t,
        clip: Some(Rect::new(0.0, 0.0, 10.0, 10.0)),
        opacity: 1.0,
    });
    b.draw(DrawOp::Rect {
        rect: Rect::new(-20.0, -20.0, 40.0, 40.0),
        radius: 0.0,
        fill: RED.into(),
    });
    b.pop();
    let p = render(&b.finish().unwrap());
    assert_eq!(p.rgba8(10, 8)[3], 255, "centre of the diamond");
    assert_eq!(
        p.rgba8(4, 3)[3],
        0,
        "bounding-box corner outside the diamond"
    );
}

#[test]
fn group_opacity_fades_overlapping_content_once() {
    let white_bg = Drawing::new().rect(Rect::new(0.0, 0.0, 10.0, 10.0), Color::WHITE);
    let pair = |fade: f32| {
        Drawing::new()
            .rect(Rect::new(0.0, 0.0, 6.0, 10.0), RED.fade(fade))
            .rect(Rect::new(4.0, 0.0, 6.0, 10.0), BLUE.fade(fade))
    };
    let ids = nodes(2);
    let group = scene(
        10.0,
        &ids,
        &[
            (Transform::IDENTITY, None, white_bg.clone()),
            (Transform::IDENTITY, None, pair(1.0).opacity(0.5)),
        ],
    );
    let p = render(&group);
    assert!(
        close(p.pixel(5, 5), [0.5, 0.5, 1.0, 1.0]),
        "overlap is blue at half strength over white: {:?}",
        p.pixel(5, 5)
    );
    assert!(
        close(p.pixel(1, 5), [1.0, 0.5, 0.5, 1.0]),
        "{:?}",
        p.pixel(1, 5)
    );

    // Fading each op instead lets red show through blue where they overlap.
    let per_op = scene(
        10.0,
        &ids,
        &[
            (Transform::IDENTITY, None, white_bg),
            (Transform::IDENTITY, None, pair(0.5)),
        ],
    );
    let q = render(&per_op);
    assert!(
        close(q.pixel(5, 5), [0.5, 0.25, 0.75, 1.0]),
        "{:?}",
        q.pixel(5, 5)
    );
}

#[test]
fn linear_gradients_interpolate_between_stops() {
    let fill = Fill::Linear {
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
        stops: vec![(0.0, Color::BLACK), (1.0, Color::WHITE)],
    };
    let ids = nodes(1);
    let p = render(&scene(
        10.0,
        &ids,
        &[(
            Transform::IDENTITY,
            None,
            Drawing::new().rect(Rect::new(0.0, 0.0, 10.0, 10.0), fill),
        )],
    ));
    assert!(
        close(p.pixel(0, 0), [0.05, 0.05, 0.05, 1.0]),
        "{:?}",
        p.pixel(0, 0)
    );
    assert!(
        close(p.pixel(9, 0), [0.95, 0.95, 0.95, 1.0]),
        "{:?}",
        p.pixel(9, 0)
    );
}

fn quad_image() -> Image {
    #[rustfmt::skip]
    let px = vec![
        255, 0, 0, 255,   0, 255, 0, 255,
        0, 0, 255, 255,   255, 255, 255, 128,
    ];
    Image::from_rgba8(2, 2, px).unwrap()
}

#[test]
fn images_render_and_removed_images_fail_explicitly() {
    let mut images = store();
    let img = images.insert(quad_image()).unwrap();
    let ids = nodes(1);
    let s = scene(
        4.0,
        &ids,
        &[(
            Transform::IDENTITY,
            None,
            Drawing::new().image(Rect::new(0.0, 0.0, 4.0, 4.0), img),
        )],
    );
    let r = ReferenceRenderer::default();
    let p = r.render(&s, &images).unwrap();
    assert_eq!(p.rgba8(0, 0), [255, 0, 0, 255]);
    assert_eq!(p.rgba8(3, 0), [0, 255, 0, 255]);
    assert_eq!(p.rgba8(0, 3), [0, 0, 255, 255]);
    assert_eq!(p.rgba8(3, 3), [255, 255, 255, 128]);

    images.remove(img).unwrap();
    let reused = images.insert(quad_image()).unwrap();
    assert_ne!(img, reused, "the slot is reused with a new generation");
    assert_eq!(r.render(&s, &images), Err(RenderError::StaleImage(img)));

    let mut target = p.clone();
    assert_eq!(
        r.render_damage(&s, &images, &mut target, Damage::Full),
        Err(RenderError::StaleImage(img))
    );
    assert_eq!(target, p, "nothing was drawn");
}

#[test]
fn image_store_enforces_its_byte_budget() {
    let mut images = ImageStore::new(20);
    let a = images.insert(quad_image()).unwrap();
    assert_eq!(images.bytes(), 16);
    let err = images.insert(quad_image()).unwrap_err();
    assert_eq!((err.requested, err.available), (16, 4));
    images.remove(a);
    assert_eq!(images.bytes(), 0);
    assert!(images.insert(quad_image()).is_ok());
    assert!(Image::from_rgba8(2, 2, vec![0; 15]).is_err());
}

#[test]
fn invalid_scenes_are_rejected() {
    let mut b = Scene::builder(Size::new(10.0, 10.0));
    b.pop();
    assert!(b.finish().is_err(), "pop without push");

    let mut b = Scene::builder(Size::new(10.0, 10.0));
    b.push(Group::new(None, Transform::IDENTITY));
    assert!(b.finish().unwrap_err().0.contains("left open"));

    let mut b = Scene::builder(Size::new(10.0, 10.0));
    b.draw(DrawOp::Rect {
        rect: Rect::new(f32::NAN, 0.0, 1.0, 1.0),
        radius: 0.0,
        fill: RED.into(),
    });
    assert!(b.finish().is_err(), "NaN geometry");

    let mut b = Scene::builder(Size::new(10.0, 10.0));
    b.push(Group {
        opacity: 2.0,
        ..Group::new(None, Transform::IDENTITY)
    })
    .pop();
    assert!(b.finish().is_err(), "opacity above 1");
}

#[test]
fn scene_dump_snapshot() {
    let ids = nodes(2);
    let s = scene(
        100.0,
        &ids,
        &[
            (
                Transform::IDENTITY,
                None,
                Drawing::new().rounded(
                    Rect::new(0.0, 0.0, 100.0, 40.0),
                    8.0,
                    Color::rgb8(0x1f, 0x6f, 0x6b),
                ),
            ),
            (
                Transform::translate(16.0, 12.0),
                Some(Rect::new(0.0, 0.0, 20.0, 20.0)),
                Drawing::new()
                    .stroke(Rect::new(0.0, 0.0, 20.0, 20.0), 4.0, 2.0, Color::WHITE)
                    .opacity(0.5),
            ),
        ],
    );
    let golden = "\
scene v1 100x100
group
  rect 0,0 100x40 r=8 #1f6f6bff
group [1 0 0 1 16 12] clip 0,0 20x20 alpha 0.5
  stroke 0,0 20x20 r=4 w=2 #ffffffff
";
    assert_eq!(s.dump(), golden);
    assert_eq!(s.op_count(), 2);
}

#[test]
fn damage_covers_exactly_what_changed() {
    let ids = nodes(3);
    let base = |c: Color, x: f32, alpha: f32| {
        scene(
            50.0,
            &ids,
            &[
                (
                    Transform::IDENTITY,
                    None,
                    Drawing::new().rect(Rect::new(0.0, 0.0, 10.0, 10.0), c),
                ),
                (
                    Transform::translate(x, 20.0),
                    None,
                    Drawing::new()
                        .rect(Rect::new(0.0, 0.0, 5.0, 5.0), BLUE)
                        .opacity(alpha),
                ),
                (Transform::translate(40.0, 40.0), None, Drawing::new()),
            ],
        )
    };
    let a = base(RED, 20.0, 1.0);
    assert_eq!(Scene::damage(&a, &a.clone()), Damage::None);
    assert_eq!(
        Scene::damage(&a, &base(BLUE, 20.0, 1.0)),
        Damage::Area(Rect::new(0.0, 0.0, 11.0, 11.0)),
        "recoloured; clamped at the surface edge"
    );
    assert_eq!(
        Scene::damage(&a, &base(RED, 30.0, 1.0)),
        Damage::Area(Rect::new(19.0, 19.0, 17.0, 7.0)),
        "moved: old and new positions"
    );
    assert_eq!(
        Scene::damage(&a, &base(RED, 20.0, 0.5)),
        Damage::Area(Rect::new(19.0, 19.0, 7.0, 7.0)),
        "faded"
    );

    let bigger = Scene::builder(Size::new(60.0, 50.0)).finish().unwrap();
    assert_eq!(Scene::damage(&a, &bigger), Damage::Full, "resized");

    let mut loose = Scene::builder(Size::new(50.0, 50.0));
    loose.draw(DrawOp::Rect {
        rect: Rect::new(0.0, 0.0, 1.0, 1.0),
        radius: 0.0,
        fill: RED.into(),
    });
    assert_eq!(
        Scene::damage(
            &Scene::empty(Size::new(50.0, 50.0)),
            &loose.finish().unwrap()
        ),
        Damage::Full,
        "a draw outside any node"
    );

    let fewer = scene(
        50.0,
        &ids[..1],
        &[(
            Transform::IDENTITY,
            None,
            Drawing::new().rect(Rect::new(0.0, 0.0, 10.0, 10.0), RED),
        )],
    );
    assert_eq!(
        Scene::damage(&a, &fewer),
        Damage::Area(Rect::new(19.0, 19.0, 7.0, 7.0)),
        "a removed node"
    );
}

#[test]
fn a_parent_change_damages_its_children() {
    let ids = nodes(2);
    let build = |parent_x: f32| {
        let mut b = Scene::builder(Size::new(40.0, 40.0));
        b.push(Group::new(
            Some(ids[0]),
            Transform::translate(parent_x, 0.0),
        ));
        b.push(Group::new(Some(ids[1]), Transform::translate(0.0, 10.0)));
        b.draw(DrawOp::Rect {
            rect: Rect::new(0.0, 0.0, 4.0, 4.0),
            radius: 0.0,
            fill: RED.into(),
        });
        b.pop().pop();
        b.finish().unwrap()
    };
    assert_eq!(
        Scene::damage(&build(0.0), &build(10.0)),
        Damage::Area(Rect::new(0.0, 9.0, 15.0, 6.0))
    );
}

/// Deterministic pseudo-random numbers for the damage test.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % u64::from(n)) as u32
    }
    fn f(&mut self, n: u32) -> f32 {
        self.below(n * 4) as f32 / 4.0
    }
}

#[derive(Clone)]
struct Item {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    rotate: bool,
    clip: bool,
    opacity: f32,
    color: Color,
    stroke: bool,
}

fn random_item(rng: &mut Rng) -> Item {
    let colors = [RED, BLUE, Color::rgba(0.2, 0.8, 0.3, 0.7), Color::WHITE];
    Item {
        x: rng.f(24),
        y: rng.f(24),
        w: 1.0 + rng.f(10),
        h: 1.0 + rng.f(10),
        radius: rng.f(4),
        rotate: rng.below(4) == 0,
        clip: rng.below(3) == 0,
        opacity: [1.0, 1.0, 0.5, 0.25][rng.below(4) as usize],
        color: colors[rng.below(4) as usize],
        stroke: rng.below(3) == 0,
    }
}

/// Each item is a node; every third node is a child of the one before it.
fn build_items(ids: &[NodeId], items: &[Item]) -> Scene {
    let mut b = Scene::builder(Size::new(32.0, 32.0));
    let mut open = 0;
    for (i, (id, it)) in ids.iter().zip(items).enumerate() {
        if i % 3 != 2 {
            for _ in 0..open {
                b.pop();
            }
            open = 0;
        }
        let mut t = Transform::translate(it.x, it.y);
        if it.rotate {
            t = Transform::rotate(0.3).then(t);
        }
        let rect = Rect::new(0.0, 0.0, it.w, it.h);
        b.push(Group {
            node: Some(*id),
            transform: t,
            clip: it.clip.then_some(Rect::new(0.0, 0.0, it.w * 0.75, it.h)),
            opacity: it.opacity,
        });
        open += 1;
        if it.stroke {
            b.draw(DrawOp::Stroke {
                rect,
                radius: it.radius,
                width: 1.5,
                color: it.color,
            });
        } else {
            b.draw(DrawOp::Rect {
                rect,
                radius: it.radius,
                fill: it.color.into(),
            });
        }
    }
    for _ in 0..open {
        b.pop();
    }
    b.finish().unwrap()
}

/// Redrawing only the damaged area over the previous frame must give the same pixels as
/// drawing the new frame from scratch (PRD §8.3: compare incremental updates against a
/// full rebuild).
#[test]
fn redrawing_only_damage_matches_a_full_redraw() {
    let r = ReferenceRenderer::default();
    let images = store();
    let mut partial_frames = 0;
    for seed in 0..60 {
        let mut rng = Rng(seed);
        let ids = nodes(8);
        let mut items: Vec<Item> = (0..8).map(|_| random_item(&mut rng)).collect();
        let mut old = build_items(&ids, &items);
        let mut screen = r.render(&old, &images).unwrap();
        for step in 0..6 {
            let i = rng.below(8) as usize;
            match rng.below(4) {
                0 => items[i].color = random_item(&mut rng).color,
                1 => (items[i].x, items[i].y) = (rng.f(24), rng.f(24)),
                2 => items[i].opacity = [1.0, 0.5, 0.0][rng.below(3) as usize],
                _ => items[i] = random_item(&mut rng),
            }
            let new = build_items(&ids, &items);
            let damage = Scene::damage(&old, &new);
            if matches!(damage, Damage::Area(_)) {
                partial_frames += 1;
            }
            r.render_damage(&new, &images, &mut screen, damage).unwrap();
            let full = r.render(&new, &images).unwrap();
            assert_eq!(
                screen.max_difference(&full),
                Some(0.0),
                "seed {seed} step {step}: {damage:?}\nincremental:\n{}\nfull:\n{}",
                screen.ascii(),
                full.ascii()
            );
            old = new;
        }
    }
    assert!(
        partial_frames > 200,
        "most frames should redraw only part of the surface: {partial_frames}"
    );
}

#[test]
fn rendering_at_a_device_scale() {
    let ids = nodes(1);
    let s = scene(
        4.0,
        &ids,
        &[(
            Transform::IDENTITY,
            None,
            Drawing::new().rect(Rect::new(1.0, 1.0, 2.0, 2.0), RED),
        )],
    );
    let p = ReferenceRenderer::new(2.0).render(&s, &store()).unwrap();
    assert_eq!((p.width(), p.height()), (8, 8));
    assert_eq!(p.rgba8(2, 2), [255, 0, 0, 255]);
    assert_eq!(p.rgba8(1, 1)[3], 0);
    let mut wrong = Pixmap::new(4, 4);
    assert!(matches!(
        ReferenceRenderer::new(2.0).render_damage(&s, &store(), &mut wrong, Damage::Full),
        Err(RenderError::TargetSize { .. })
    ));
}

#[test]
fn premultiplied_clamps_channels_and_zeroes_non_finite_ones() {
    assert_eq!(
        Color::rgba(1.0, 0.5, 0.0, 0.5).premultiplied(),
        [0.5, 0.25, 0.0, 0.5]
    );
    assert_eq!(
        Color::rgba(2.0, -1.0, 0.5, 1.0).premultiplied(),
        [1.0, 0.0, 0.5, 1.0]
    );
    assert_eq!(
        Color::rgba(f32::NAN, 1.0, f32::INFINITY, 1.0).premultiplied(),
        [0.0, 1.0, 0.0, 1.0]
    );
    assert_eq!(
        Color::rgba(1.0, 1.0, 1.0, f32::NAN).premultiplied(),
        [0.0; 4],
        "no alpha, no colour"
    );
    assert_eq!(Color::rgba(1.0, 1.0, 1.0, 3.0).premultiplied(), [1.0; 4]);
}

#[test]
fn gradient_colours_follow_the_stops_and_clamp_past_the_ends() {
    let g = Fill::Linear {
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
        stops: vec![(0.0, RED), (0.5, BLUE), (1.0, Color::TRANSPARENT)],
    };
    assert_eq!(g.color_at(Point::new(-5.0, 3.0)), RED, "before the start");
    assert_eq!(
        g.color_at(Point::new(0.0, 99.0)),
        RED,
        "only the axis direction counts"
    );
    assert_eq!(g.color_at(Point::new(5.0, 0.0)), BLUE);
    let quarter = g.color_at(Point::new(2.5, 0.0)).premultiplied();
    assert!(
        (quarter[0] - 0.5).abs() < EPS && (quarter[2] - 0.5).abs() < EPS,
        "{quarter:?}"
    );
    assert_eq!(
        g.color_at(Point::new(50.0, 0.0)),
        Color::TRANSPARENT,
        "past the end"
    );

    let no_stops = Fill::Linear {
        start: Point::ZERO,
        end: Point::new(1.0, 0.0),
        stops: vec![],
    };
    assert_eq!(no_stops.color_at(Point::ZERO), Color::TRANSPARENT);
    let zero_length = Fill::Linear {
        start: Point::new(3.0, 3.0),
        end: Point::new(3.0, 3.0),
        stops: vec![(0.0, BLUE), (1.0, RED)],
    };
    assert_eq!(
        zero_length.color_at(Point::new(9.0, 9.0)),
        BLUE,
        "a point gradient is its first stop"
    );
    assert_eq!(Fill::Solid(RED).color_at(Point::new(123.0, -4.0)), RED);
}

#[test]
fn image_sizes_and_the_store_budget_count_bytes() {
    let img = quad_image();
    assert_eq!((img.width(), img.height(), img.byte_len()), (2, 2, 16));
    let mut images = store();
    assert_eq!(images.bytes(), 0);
    let id = images.insert(img).unwrap();
    assert_eq!(images.bytes(), 16);
    images.remove(id);
    assert_eq!(images.bytes(), 0, "removing gives the budget back");
}

#[test]
fn target_size_rounds_up_to_whole_pixels_at_the_scale() {
    let s = Scene::builder(Size::new(10.5, 3.0)).finish().unwrap();
    assert_eq!(ReferenceRenderer::new(1.0).target_size(&s), (11, 3));
    assert_eq!(ReferenceRenderer::new(2.0).target_size(&s), (21, 6));
    for bad in [0.0, -2.0, f32::NAN, f32::INFINITY] {
        assert_eq!(
            ReferenceRenderer::new(bad).target_size(&s),
            (11, 3),
            "scale {bad} falls back to 1"
        );
    }
}

#[test]
fn stale_image_names_the_first_removed_image_only() {
    let mut images = store();
    let (a, b) = (
        images.insert(quad_image()).unwrap(),
        images.insert(quad_image()).unwrap(),
    );
    let ids = nodes(2);
    let full = Rect::new(0.0, 0.0, 4.0, 4.0);
    let s = scene(
        4.0,
        &ids,
        &[
            (Transform::IDENTITY, None, Drawing::new().image(full, a)),
            (Transform::IDENTITY, None, Drawing::new().image(full, b)),
        ],
    );
    assert_eq!(s.stale_image(&images), None);
    images.remove(b);
    assert_eq!(s.stale_image(&images), Some(b));
    images.remove(a);
    assert_eq!(
        s.stale_image(&images),
        Some(a),
        "the first one in drawing order"
    );
    let plain = Scene::builder(Size::new(1.0, 1.0)).finish().unwrap();
    assert_eq!(
        plain.stale_image(&ImageStore::new(0)),
        None,
        "no images, nothing stale"
    );
}
