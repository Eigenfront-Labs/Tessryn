//! Translates a Tessryn scene into a Vello scene, for the ADR-0005 comparison. Builds
//! Vello's encoding only: no GPU types.

use std::sync::Arc;

use vello::kurbo::{self, Affine, RoundedRect, Stroke};
use vello::peniko::{
    self, Blob, Fill as FillRule, ImageAlphaType, ImageBrush, ImageData, ImageFormat, ImageQuality,
    Mix,
};

use tessryn_scene::{Color, Command, DrawOp, Fill, ImageStore, Scene};
use tessryn_types::{Rect, Transform};

use crate::golden::RectInstance;

pub(crate) fn affine(t: Transform) -> Affine {
    Affine::new(t.m.map(f64::from))
}

pub(crate) fn kurbo_rect(r: Rect) -> kurbo::Rect {
    kurbo::Rect::new(
        f64::from(r.origin.x),
        f64::from(r.origin.y),
        f64::from(r.origin.x + r.size.width),
        f64::from(r.origin.y + r.size.height),
    )
}

/// A rounded rectangle. kurbo clamps the radius to half the shorter side, as B06 does;
/// a negative radius means square corners here, where kurbo would flip its sign.
pub(crate) fn rounded(r: Rect, radius: f32) -> RoundedRect {
    RoundedRect::from_rect(kurbo_rect(r), f64::from(radius.max(0.0)))
}

/// The scene's whole area in device pixels.
fn device_bounds(size: tessryn_types::Size, scale: f32) -> kurbo::Rect {
    kurbo::Rect::new(
        0.0,
        0.0,
        f64::from(size.width * scale),
        f64::from(size.height * scale),
    )
}

/// Maps an image's pixel grid onto `rect`.
pub(crate) fn image_placement(rect: Rect, width: u32, height: u32) -> Affine {
    Affine::translate((f64::from(rect.origin.x), f64::from(rect.origin.y)))
        * Affine::scale_non_uniform(
            f64::from(rect.size.width) / f64::from(width),
            f64::from(rect.size.height) / f64::from(height),
        )
}

/// A premultiplied RGBA colour as a straight-alpha one (transparent stays black).
pub(crate) fn straight([r, g, b, a]: [f32; 4]) -> Color {
    let s = |v: f32| if a > 0.0 { v / a } else { 0.0 };
    Color::rgba(s(r), s(g), s(b), a)
}

pub(crate) fn color(c: Color) -> peniko::Color {
    let c01 = |v: f32| {
        if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    peniko::Color::new([c01(c.r), c01(c.g), c01(c.b), c01(c.a)])
}

pub(crate) fn brush(fill: &Fill) -> peniko::Brush {
    match fill {
        Fill::Solid(c) => color(*c).into(),
        Fill::Linear { start, end, stops } => {
            let stops: Vec<(f32, peniko::Color)> =
                stops.iter().map(|(o, c)| (*o, color(*c))).collect();
            peniko::Gradient::new_linear(
                (f64::from(start.x), f64::from(start.y)),
                (f64::from(end.x), f64::from(end.y)),
            )
            .with_stops(stops.as_slice())
            .into()
        }
    }
}

/// The Vello scene for `scene` drawn at `scale`: the same groups, clips, opacity and
/// drawings. Images missing from `images` draw nothing, as in the reference renderer.
pub fn encode(scene: &Scene, images: &ImageStore, scale: f32) -> vello::Scene {
    let mut out = vello::Scene::new();
    let root = Affine::scale(f64::from(scale));
    let bounds = device_bounds(scene.size(), scale);
    // Each open group: its transform to device pixels, and whether it opened a layer.
    let mut stack: Vec<(Affine, bool)> = Vec::new();
    for command in scene.commands() {
        let current = stack.last().map_or(root, |s| s.0);
        match command {
            Command::Push(g) => {
                let transform = current * affine(g.transform);
                let layer = g.clip.is_some() || g.opacity < 1.0;
                if layer {
                    let alpha = g.opacity.clamp(0.0, 1.0);
                    match g.clip {
                        Some(clip) => out.push_layer(
                            FillRule::NonZero,
                            Mix::Normal,
                            alpha,
                            transform,
                            &kurbo_rect(clip),
                        ),
                        None => out.push_layer(
                            FillRule::NonZero,
                            Mix::Normal,
                            alpha,
                            Affine::IDENTITY,
                            &bounds,
                        ),
                    }
                }
                stack.push((transform, layer));
            }
            Command::Pop => {
                if stack.pop().is_some_and(|s| s.1) {
                    out.pop_layer();
                }
            }
            Command::Draw(op) => match op {
                DrawOp::Rect { rect, radius, fill } => out.fill(
                    FillRule::NonZero,
                    current,
                    &brush(fill),
                    None,
                    &rounded(*rect, *radius),
                ),
                DrawOp::Stroke {
                    rect,
                    radius,
                    width,
                    color: c,
                } => out.stroke(
                    &Stroke::new(f64::from(*width)),
                    current,
                    color(*c),
                    None,
                    &rounded(*rect, *radius),
                ),
                DrawOp::Image { rect, image } => {
                    let Some(img) = images.get(*image) else {
                        continue;
                    };
                    let (w, h) = (img.width(), img.height());
                    let pixels: Vec<u8> = (0..h)
                        .flat_map(|y| (0..w).map(move |x| (x, y)))
                        .flat_map(|(x, y)| img.pixel(x, y))
                        .collect();
                    let data = ImageData {
                        data: Blob::new(Arc::new(pixels)),
                        format: ImageFormat::Rgba8,
                        alpha_type: ImageAlphaType::Alpha,
                        width: w,
                        height: h,
                    };
                    let place = image_placement(*rect, w, h);
                    let brush = ImageBrush::new(data).with_quality(ImageQuality::Low);
                    out.draw_image(&brush, current * place);
                }
            },
        }
    }
    out
}

/// The Vello scene for the window's rectangles (premultiplied colours), drawn as is.
pub fn from_rects(rects: &[RectInstance]) -> vello::Scene {
    let mut out = vello::Scene::new();
    for r in rects {
        let [x, y, w, h] = r.rect;
        out.fill(
            FillRule::NonZero,
            Affine::IDENTITY,
            color(straight(r.color)),
            None,
            &kurbo_rect(Rect::new(x, y, w, h)),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{features, golden};
    use tessryn_scene::{Group, Image};
    use tessryn_types::{Point, Size};

    #[test]
    fn the_golden_scene_becomes_four_paths_and_no_layers() {
        let v = encode(&golden::scene(), &ImageStore::new(0), 1.0);
        let e = v.encoding();
        assert_eq!((e.n_paths, e.n_clips, e.n_open_clips), (4, 0, 0));
    }

    #[test]
    fn the_feature_scene_keeps_every_drawing_and_closes_its_layers() {
        let (scene, images) = features::feature_scene();
        let v = encode(&scene, &images, 2.0);
        let e = v.encoding();
        // Background, gradient, outline, clipped circle, rotated rect, image: six
        // drawings, and two layers (the clip and the translucent group), both closed.
        assert_eq!(e.n_open_clips, 0);
        assert_eq!(e.n_clips, 4, "each layer has a begin and an end");
        // Vello counts two paths per layer: its clip shape and the layer's end.
        assert_eq!(
            e.n_paths,
            6 + 2 * 2,
            "the drawings, plus two paths per layer"
        );

        let missing = encode(&scene, &ImageStore::new(0), 2.0);
        assert_eq!(
            missing.encoding().n_paths,
            5 + 2 * 2,
            "a missing image draws nothing"
        );
    }

    #[test]
    fn groups_without_clip_or_opacity_open_no_layer_and_extra_pops_are_ignored() {
        let mut b = Scene::builder(Size::new(8.0, 8.0));
        b.push(Group::new(None, Transform::translate(1.0, 1.0)))
            .draw(DrawOp::Rect {
                rect: Rect::new(0.0, 0.0, 2.0, 2.0),
                radius: 0.0,
                fill: Fill::Solid(Color::BLACK),
            })
            .pop();
        let v = encode(&b.finish().unwrap(), &ImageStore::new(0), 1.0);
        assert_eq!((v.encoding().n_paths, v.encoding().n_clips), (1, 0));
    }

    #[test]
    fn transforms_radii_colours_and_images_convert_exactly() {
        let t = Transform::rotate(0.5).then(Transform::translate(3.0, 4.0));
        let a = affine(t).as_coeffs();
        for (got, want) in a.iter().zip(t.m) {
            assert!((got - f64::from(want)).abs() < 1e-6);
        }
        let r = rounded(Rect::new(1.0, 2.0, 10.0, 4.0), 9.0);
        assert_eq!(r.rect(), kurbo::Rect::new(1.0, 2.0, 11.0, 6.0));
        assert_eq!(r.radii().top_left, 2.0, "clamped to half the shorter side");
        assert_eq!(
            rounded(Rect::new(0.0, 0.0, 4.0, 4.0), 1.5).radii().top_left,
            1.5
        );
        assert_eq!(
            rounded(Rect::new(0.0, 0.0, 4.0, 4.0), -1.0)
                .radii()
                .top_left,
            0.0
        );
        let c = color(Color::rgba(2.0, f32::NAN, 0.25, 0.5)).components;
        assert_eq!(c, [1.0, 0.0, 0.25, 0.5]);

        let mut images = ImageStore::new(1 << 10);
        let id = images
            .insert(Image::from_rgba8(1, 1, vec![9, 8, 7, 255]).unwrap())
            .unwrap();
        let mut b = Scene::builder(Size::new(4.0, 4.0));
        b.draw(DrawOp::Image {
            rect: Rect::new(0.0, 0.0, 4.0, 4.0),
            image: id,
        });
        let v = encode(&b.finish().unwrap(), &images, 1.0);
        assert_eq!(v.encoding().n_paths, 1);
        assert!(matches!(
            brush(&Fill::Linear {
                start: Point::new(0.0, 0.0),
                end: Point::new(1.0, 0.0),
                stops: vec![(0.0, Color::BLACK), (1.0, Color::WHITE)],
            }),
            peniko::Brush::Gradient(g) if g.stops.len() == 2
        ));
    }

    #[test]
    fn bounds_placement_and_unpremultiplying_are_exact() {
        assert_eq!(
            device_bounds(Size::new(64.0, 32.0), 2.0),
            kurbo::Rect::new(0.0, 0.0, 128.0, 64.0)
        );
        let place = image_placement(Rect::new(10.0, 20.0, 24.0, 10.0), 4, 2);
        assert_eq!(place.as_coeffs(), [6.0, 0.0, 0.0, 5.0, 10.0, 20.0]);
        let c = straight([0.25, 0.1, 0.5, 0.5]);
        assert!((c.r - 0.5).abs() < 1e-6 && (c.g - 0.2).abs() < 1e-6 && (c.b - 1.0).abs() < 1e-6);
        assert_eq!(c.a, 0.5);
        assert_eq!(
            straight([0.3, 0.3, 0.3, 0.0]),
            Color::rgba(0.0, 0.0, 0.0, 0.0)
        );
        assert_eq!(
            straight([0.2, 0.4, 0.6, 1.0]),
            Color::rgba(0.2, 0.4, 0.6, 1.0)
        );
    }

    #[test]
    fn window_rectangles_become_straight_alpha_fills() {
        let rects = [
            RectInstance {
                rect: [0.0, 0.0, 4.0, 4.0],
                color: [0.25, 0.0, 0.0, 0.5],
            },
            RectInstance {
                rect: [1.0, 1.0, 1.0, 1.0],
                color: [0.0; 4],
            },
        ];
        let v = from_rects(&rects);
        assert_eq!(v.encoding().n_paths, 2);
        assert!(from_rects(&[]).encoding().is_empty());
    }
}
