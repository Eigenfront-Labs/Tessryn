//! Rule and geometry edges the render tests don't pin down: every validation rule on
//! its own, gradients off the axis, samples exactly on an edge, rounded corners, stroke
//! rings, images away from the origin, damage at a device scale, and every message.

use tessryn_scene::{
    Color, Damage, DrawOp, Drawing, Fill, Group, Image, ImageStore, Pixmap, ReferenceRenderer,
    RenderError, Scene,
};
use tessryn_types::{Arena, NodeId, Point, Rect, Size, Transform};

const RED: Color = Color::rgba(1.0, 0.0, 0.0, 1.0);

fn ids(n: usize) -> Vec<NodeId> {
    let mut arena: Arena<(), NodeId> = Arena::new();
    (0..n).map(|_| arena.insert(())).collect()
}

fn group(node: NodeId, opacity: f32) -> Group {
    Group {
        node: Some(node),
        transform: Transform::IDENTITY,
        clip: None,
        opacity,
    }
}

/// One node group holding `drawing`, on a `size` square surface.
fn one(size: f32, drawing: Drawing) -> Scene {
    let mut b = Scene::builder(Size::new(size, size));
    b.push(group(ids(1)[0], 1.0));
    for op in drawing.ops {
        b.draw(op);
    }
    b.pop();
    b.finish().unwrap()
}

fn draws(op: DrawOp) -> bool {
    let mut b = Scene::builder(Size::new(10.0, 10.0));
    b.draw(op);
    b.finish().is_ok()
}

fn alpha(p: &Pixmap, x: u32, y: u32) -> f32 {
    p.pixel(x, y)[3]
}

fn render(s: &Scene) -> Pixmap {
    ReferenceRenderer::default()
        .render(s, &ImageStore::new(1 << 16))
        .unwrap()
}

fn grey(start: Point, end: Point) -> Fill {
    Fill::Linear {
        start,
        end,
        stops: vec![(0.0, Color::BLACK), (1.0, Color::WHITE)],
    }
}

#[test]
fn gradients_project_points_onto_any_direction() {
    // Direction (4, 3), length 5: t is the projection divided by 25.
    let fill = grey(Point::new(2.0, 1.0), Point::new(6.0, 4.0));
    for (p, t) in [
        ((2.0, 1.0), 0.0),
        ((6.0, 4.0), 1.0),
        ((4.0, 2.5), 0.5),
        ((5.0, 0.0), 0.36),
        ((3.0, 4.0), 0.52),
    ] {
        let c = fill.color_at(Point::new(p.0, p.1));
        assert!((c.r - t).abs() < 1e-5, "{p:?}: {} instead of {t}", c.r);
    }
    let down = grey(Point::new(0.0, 0.0), Point::new(0.0, 4.0));
    assert!(
        (down.color_at(Point::new(9.0, 1.0)).r - 0.25).abs() < 1e-6,
        "x is ignored going down"
    );
}

#[test]
fn pixels_take_gradient_colours_at_their_centres() {
    let p = render(&one(
        4.0,
        Drawing::new().rect(
            Rect::new(0.0, 0.0, 4.0, 4.0),
            grey(Point::new(0.0, 0.0), Point::new(0.0, 4.0)),
        ),
    ));
    for y in 0..4 {
        let want = (y as f32 + 0.5) / 4.0;
        assert!(
            (p.pixel(0, y)[0] - want).abs() < 1e-5,
            "row {y}: {:?}",
            p.pixel(0, y)
        );
    }
}

#[test]
fn every_paint_rule_is_checked_on_its_own() {
    let ok_rect = Rect::new(1.0, 1.0, 4.0, 4.0);
    let stroke = |rect, radius, width, color| DrawOp::Stroke {
        rect,
        radius,
        width,
        color,
    };
    let fill = |radius, fill| DrawOp::Rect {
        rect: ok_rect,
        radius,
        fill,
    };
    assert!(draws(stroke(ok_rect, 1.0, 2.0, RED)) && draws(fill(0.0, Fill::Solid(RED))));
    let nan = f32::NAN;
    for (name, op) in [
        (
            "negative width rect",
            stroke(Rect::new(0.0, 0.0, -1.0, 4.0), 1.0, 2.0, RED),
        ),
        (
            "negative height rect",
            stroke(Rect::new(0.0, 0.0, 4.0, -1.0), 1.0, 2.0, RED),
        ),
        (
            "NaN rect",
            stroke(Rect::new(nan, 0.0, 4.0, 4.0), 1.0, 2.0, RED),
        ),
        ("NaN stroke radius", stroke(ok_rect, nan, 2.0, RED)),
        ("negative stroke radius", stroke(ok_rect, -1.0, 2.0, RED)),
        ("NaN width", stroke(ok_rect, 1.0, nan, RED)),
        ("negative width", stroke(ok_rect, 1.0, -2.0, RED)),
        (
            "NaN stroke colour",
            stroke(ok_rect, 1.0, 2.0, Color::rgba(1.0, nan, 0.0, 1.0)),
        ),
        ("NaN fill radius", fill(nan, Fill::Solid(RED))),
        ("negative fill radius", fill(-1.0, Fill::Solid(RED))),
        (
            "NaN solid colour",
            fill(0.0, Fill::Solid(Color::rgba(0.0, 0.0, 0.0, nan))),
        ),
    ] {
        assert!(!draws(op), "{name} was accepted");
    }
}

#[test]
fn every_gradient_rule_is_checked_on_its_own() {
    let gradient = |start: Point, stops: Vec<(f32, Color)>| DrawOp::Rect {
        rect: Rect::new(0.0, 0.0, 4.0, 4.0),
        radius: 0.0,
        fill: Fill::Linear {
            start,
            end: Point::new(4.0, 0.0),
            stops,
        },
    };
    let origin = Point::new(0.0, 0.0);
    let two = vec![(0.0, RED), (1.0, Color::WHITE)];
    assert!(draws(gradient(origin, two.clone())));
    assert!(
        draws(gradient(origin, vec![(0.5, RED), (0.5, Color::WHITE)])),
        "equal offsets are a hard edge"
    );
    for (name, op) in [
        (
            "NaN start",
            gradient(Point::new(f32::NAN, 0.0), two.clone()),
        ),
        (
            "infinite start",
            gradient(Point::new(0.0, f32::INFINITY), two),
        ),
        ("no stops", gradient(origin, vec![])),
        ("NaN offset", gradient(origin, vec![(f32::NAN, RED)])),
        (
            "NaN stop colour",
            gradient(origin, vec![(0.0, Color::rgba(f32::NAN, 0.0, 0.0, 1.0))]),
        ),
        (
            "stops out of order",
            gradient(origin, vec![(0.6, RED), (0.4, Color::WHITE)]),
        ),
    ] {
        assert!(!draws(op), "{name} was accepted");
    }
}

#[test]
fn surface_sizes_must_be_finite_and_not_negative() {
    assert!(Scene::builder(Size::new(0.0, 0.0)).finish().is_ok());
    for (w, h) in [
        (f32::NAN, 1.0),
        (1.0, f32::INFINITY),
        (-1.0, 1.0),
        (1.0, -1.0),
    ] {
        let err = Scene::builder(Size::new(w, h)).finish().unwrap_err();
        assert!(
            err.to_string()
                .starts_with("scene.invalid: invalid surface size"),
            "{err}"
        );
    }
}

#[test]
fn a_stroke_reaches_half_its_width_past_the_rect() {
    let op = DrawOp::Stroke {
        rect: Rect::new(10.0, 10.0, 10.0, 10.0),
        radius: 0.0,
        width: 4.0,
        color: RED,
    };
    assert_eq!(op.bounds(), Rect::new(8.0, 8.0, 14.0, 14.0));
}

#[test]
fn a_stroke_covers_exactly_the_ring_between_its_outer_and_inner_shapes() {
    let white = Fill::Solid(Color::WHITE);
    let stroke = render(&one(
        16.0,
        Drawing::new().stroke(Rect::new(2.0, 2.0, 12.0, 12.0), 4.0, 2.0, Color::WHITE),
    ));
    let outer = render(&one(
        16.0,
        Drawing::new().rounded(Rect::new(1.0, 1.0, 14.0, 14.0), 5.0, white.clone()),
    ));
    let inner = render(&one(
        16.0,
        Drawing::new().rounded(Rect::new(3.0, 3.0, 10.0, 10.0), 3.0, white),
    ));
    for y in 0..16 {
        for x in 0..16 {
            let ring = alpha(&outer, x, y) - alpha(&inner, x, y);
            assert!(
                (alpha(&stroke, x, y) - ring).abs() < 1e-6,
                "pixel ({x}, {y})"
            );
        }
    }
}

#[test]
fn samples_exactly_on_an_edge_are_inside() {
    // Samples sit at 0.125, 0.375, 0.625 and 0.875 in each pixel, so this rect's left
    // and top edges pass exactly through the second sample row and column.
    let p = render(&one(
        2.0,
        Drawing::new().rect(Rect::new(0.375, 0.375, 1.0, 1.0), Fill::Solid(Color::WHITE)),
    ));
    assert_eq!(alpha(&p, 0, 0), 9.0 / 16.0);
    // Outside samples never count, even next to a covered pixel.
    let half = render(&one(
        2.0,
        Drawing::new().rect(Rect::new(0.5, 0.0, 1.0, 2.0), Fill::Solid(Color::WHITE)),
    ));
    assert_eq!((alpha(&half, 0, 0), alpha(&half, 1, 0)), (0.5, 0.5));
}

#[test]
fn rounded_corners_are_round_on_both_axes() {
    let p = render(&one(
        8.0,
        Drawing::new().rounded(
            Rect::new(0.0, 0.0, 8.0, 8.0),
            3.0,
            Fill::Solid(Color::WHITE),
        ),
    ));
    assert_eq!(alpha(&p, 0, 0), 0.0, "the corner pixel is outside the arc");
    assert_eq!(alpha(&p, 4, 0), 1.0);
    for y in 0..8 {
        for x in 0..8 {
            assert_eq!(
                alpha(&p, x, y),
                alpha(&p, y, x),
                "({x}, {y}) mirrors ({y}, {x})"
            );
        }
    }
}

fn quad() -> Image {
    #[rustfmt::skip]
    let px = vec![
        255, 0, 0, 255,   0, 255, 0, 255,
        0, 0, 255, 255,   255, 255, 255, 255,
    ];
    Image::from_rgba8(2, 2, px).unwrap()
}

#[test]
fn images_are_sampled_from_their_own_rect() {
    let mut images = ImageStore::new(1 << 10);
    let id = images.insert(quad()).unwrap();
    let scene = one(4.0, Drawing::new().image(Rect::new(2.0, 2.0, 2.0, 2.0), id));
    let p = ReferenceRenderer::default()
        .render(&scene, &images)
        .unwrap();
    assert_eq!(
        [p.rgba8(2, 2), p.rgba8(3, 2), p.rgba8(2, 3), p.rgba8(3, 3)],
        [
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [255, 255, 255, 255]
        ]
    );
    assert_eq!(p.rgba8(1, 1), [0, 0, 0, 0]);
}

#[test]
fn pixels_past_the_edge_repeat_the_edge_pixel() {
    let px: Vec<u8> = (0..6).flat_map(|i| [i * 40, 0, 0, 255]).collect();
    let img = Image::from_rgba8(3, 2, px).unwrap();
    assert_eq!(img.pixel(7, 0), img.pixel(2, 0));
    assert_eq!(img.pixel(0, 9), img.pixel(0, 1));
    assert_eq!(img.pixel(7, 9), img.pixel(2, 1));
    assert_eq!(img.pixel(2, 1), [200, 0, 0, 255]);
    assert_eq!(format!("{img:?}"), "Image(3x2)");
}

#[test]
fn empty_images_are_rejected_even_with_matching_bytes() {
    for (w, h) in [(0, 2), (2, 0), (0, 0)] {
        let err = Image::from_rgba8(w, h, vec![]).unwrap_err();
        assert!(err.to_string().starts_with("image.invalid: "), "{err}");
    }
}

#[test]
fn the_store_accepts_an_image_that_exactly_fills_the_budget() {
    let mut store = ImageStore::new(32);
    store.insert(quad()).unwrap();
    store.insert(quad()).expect("16 + 16 is exactly the budget");
    let err = store.insert(quad()).unwrap_err();
    assert_eq!(
        err.to_string(),
        "image.over-budget: 16 bytes requested, 0 available"
    );
}

#[test]
fn damage_is_scaled_to_device_pixels() {
    let scene = one(
        4.0,
        Drawing::new().rect(Rect::new(0.0, 0.0, 4.0, 4.0), Fill::Solid(RED)),
    );
    let r = ReferenceRenderer::new(2.0);
    let mut target = Pixmap::new(8, 8);
    r.render_damage(
        &scene,
        &ImageStore::new(0),
        &mut target,
        Damage::Area(Rect::new(1.0, 1.0, 3.0, 1.0)),
    )
    .unwrap();
    for y in 0..8 {
        for x in 0..8 {
            let inside = (2..8).contains(&x) && (2..4).contains(&y);
            assert_eq!(
                alpha(&target, x, y),
                if inside { 1.0 } else { 0.0 },
                "({x}, {y})"
            );
        }
    }
}

#[test]
fn unbounded_damage_redraws_the_whole_target() {
    let scene = one(
        4.0,
        Drawing::new().rect(Rect::new(0.0, 0.0, 4.0, 4.0), Fill::Solid(RED)),
    );
    let mut target = Pixmap::new(4, 4);
    let huge = Rect::new(0.0, 0.0, f32::INFINITY, f32::INFINITY);
    ReferenceRenderer::default()
        .render_damage(&scene, &ImageStore::new(0), &mut target, Damage::Area(huge))
        .unwrap();
    assert_eq!(target.max_difference(&render(&scene)), Some(0.0));
}

#[test]
fn pixmaps_report_their_largest_difference() {
    let a = render(&one(2.0, Drawing::new()));
    let b = render(&one(
        2.0,
        Drawing::new().rect(
            Rect::new(1.0, 0.0, 1.0, 1.0),
            Fill::Solid(Color::rgba(1.0, 0.0, 0.0, 0.5)),
        ),
    ));
    assert_eq!(a.max_difference(&a), Some(0.0));
    assert_eq!(a.max_difference(&b), Some(0.5));
    assert_eq!(a.max_difference(&Pixmap::new(3, 2)), None);
    assert!(format!("{a:?}").starts_with("Pixmap(2x2)\n"), "{a:?}");
}

#[test]
fn render_errors_name_their_code() {
    let mut images = ImageStore::new(1 << 10);
    let id = images.insert(quad()).unwrap();
    let scene = one(2.0, Drawing::new().image(Rect::new(0.0, 0.0, 2.0, 2.0), id));
    images.remove(id);
    let stale = ReferenceRenderer::default()
        .render(&scene, &images)
        .unwrap_err();
    assert!(matches!(stale, RenderError::StaleImage(_)));
    assert!(
        stale
            .to_string()
            .starts_with("render.stale-resource: image ")
            && stale.to_string().ends_with(" was removed"),
        "{stale}"
    );
    let mut wrong = Pixmap::new(3, 3);
    let size = ReferenceRenderer::default()
        .render_damage(&one(2.0, Drawing::new()), &images, &mut wrong, Damage::Full)
        .unwrap_err();
    assert_eq!(
        size.to_string(),
        "render.target-size: scene needs (2, 2) pixels, target is (3, 3)"
    );
}

/// A parent group with no drawing of its own around a child that draws.
fn nested(parent_opacity: f32, child_opacity: f32) -> Scene {
    let n = ids(2);
    let mut b = Scene::builder(Size::new(8.0, 8.0));
    b.push(group(n[0], parent_opacity));
    b.push(group(n[1], child_opacity));
    b.draw(DrawOp::Rect {
        rect: Rect::new(1.0, 1.0, 2.0, 2.0),
        radius: 0.0,
        fill: Fill::Solid(RED),
    });
    b.pop().pop();
    b.finish().unwrap()
}

#[test]
fn a_child_is_damaged_when_its_combined_opacity_changes() {
    // Same sum, different product; and same ratio, different product.
    for (before, after) in [((0.5, 0.5), (0.25, 0.75)), ((0.5, 0.5), (0.25, 0.25))] {
        let d = Scene::damage(&nested(before.0, before.1), &nested(after.0, after.1));
        assert!(
            matches!(d, Damage::Area(_)),
            "{before:?} -> {after:?} gave {d:?}"
        );
    }
    assert_eq!(
        Scene::damage(&nested(0.5, 0.5), &nested(0.5, 0.5)),
        Damage::None
    );
}
