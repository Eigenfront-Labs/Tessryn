//! The golden scene the spike draws on the GPU and checks against the CPU reference
//! renderer. Pure: no GPU or window types.
//!
//! The spike's GPU path draws only solid, square-cornered rectangles in untransformed
//! groups: enough to prove a surface draws the right pixels. Rounded corners,
//! gradients, strokes, images, clips and transforms are the B07 renderer's job.

use std::fmt;

use tessryn_scene::{Color, Command, DrawOp, Fill, ImageStore, Pixmap, ReferenceRenderer, Scene};
use tessryn_types::{Rect, Size, Transform};

/// The golden scene's size, in pixels.
pub const SIZE: u32 = 64;

/// The allowed per-channel difference between the GPU and CPU drawings: one 8-bit
/// step for the GPU's rounding, plus one for the blend of a translucent colour.
pub const TOLERANCE: f32 = 2.0 / 255.0;

/// One rectangle for the GPU: pixel bounds and a premultiplied colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectInstance {
    /// x, y, width and height in pixels.
    pub rect: [f32; 4],
    /// Premultiplied RGBA in 0..=1.
    pub color: [f32; 4],
}

/// A scene the spike's rectangle path can't draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported(pub String);

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the spike's rectangle path can't draw {}", self.0)
    }
}

/// The golden scene: a background, overlapping opaque rectangles, and a translucent
/// one over both, all on whole pixels.
pub fn scene() -> Scene {
    let mut b = Scene::builder(Size::new(SIZE as f32, SIZE as f32));
    let rect = |x: f32, y: f32, w: f32, h: f32, color: Color| DrawOp::Rect {
        rect: Rect::new(x, y, w, h),
        radius: 0.0,
        fill: Fill::Solid(color),
    };
    b.draw(rect(0.0, 0.0, 64.0, 64.0, Color::rgb8(250, 246, 240)))
        .draw(rect(4.0, 4.0, 36.0, 24.0, Color::rgb8(192, 89, 44)))
        .draw(rect(20.0, 16.0, 40.0, 32.0, Color::rgb8(46, 125, 118)))
        .draw(rect(8.0, 36.0, 48.0, 20.0, Color::rgba8(20, 24, 40, 128)));
    b.finish().expect("the golden scene is valid")
}

/// The scene's rectangles in drawing order, or why the rectangle path can't draw it.
pub fn rects(scene: &Scene) -> Result<Vec<RectInstance>, Unsupported> {
    let mut out = Vec::new();
    for command in scene.commands() {
        match command {
            Command::Push(g) => {
                if g.transform != Transform::IDENTITY || g.clip.is_some() || g.opacity != 1.0 {
                    return Err(Unsupported(
                        "a group with a transform, clip or opacity".into(),
                    ));
                }
            }
            Command::Pop => {}
            Command::Draw(DrawOp::Rect {
                rect,
                radius,
                fill: Fill::Solid(color),
            }) if *radius == 0.0 => out.push(RectInstance {
                rect: [
                    rect.origin.x,
                    rect.origin.y,
                    rect.size.width,
                    rect.size.height,
                ],
                color: color.premultiplied(),
            }),
            Command::Draw(_) => {
                return Err(Unsupported(
                    "a rounded, gradient, stroke or image drawing".into(),
                ));
            }
        }
    }
    Ok(out)
}

/// The CPU reference drawing of a scene.
pub fn reference(scene: &Scene) -> Pixmap {
    ReferenceRenderer::new(1.0)
        .render(scene, &ImageStore::new(0))
        .expect("a scene of solid rectangles renders")
}

/// The largest per-channel difference between the CPU drawing and a GPU readback of
/// premultiplied RGBA8 rows, `None` when the sizes don't match.
pub fn max_difference(cpu: &Pixmap, gpu_rgba: &[u8], width: u32, height: u32) -> Option<f32> {
    if (cpu.width(), cpu.height()) != (width, height)
        || gpu_rgba.len() != (width * height * 4) as usize
    {
        return None;
    }
    let mut worst = 0.0f32;
    for y in 0..height {
        for x in 0..width {
            let cpu_px = cpu.pixel(x, y);
            let i = ((y * width + x) * 4) as usize;
            for c in 0..4 {
                let gpu = f32::from(gpu_rgba[i + c]) / 255.0;
                worst = worst.max((cpu_px[c] - gpu).abs());
            }
        }
    }
    Some(worst)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessryn_scene::Group;

    fn to_rgba8(p: &Pixmap) -> Vec<u8> {
        let mut out = Vec::new();
        for y in 0..p.height() {
            for x in 0..p.width() {
                out.extend(p.pixel(x, y).map(|v| (v * 255.0).round() as u8));
            }
        }
        out
    }

    #[test]
    fn the_golden_scene_is_four_rects_in_order() {
        let r = rects(&scene()).unwrap();
        assert_eq!(r.len(), 4);
        assert_eq!(r[0].rect, [0.0, 0.0, 64.0, 64.0]);
        assert_eq!(r[3].rect, [8.0, 36.0, 48.0, 20.0]);
        let half = 128.0 / 255.0;
        let [red, _, _, alpha] = r[3].color;
        assert!(
            (alpha - half).abs() < 1e-6 && (red - 20.0 / 255.0 * half).abs() < 1e-6,
            "premultiplied"
        );
    }

    #[test]
    fn other_drawings_and_groups_are_refused() {
        let size = Size::new(8.0, 8.0);
        let mut b = Scene::builder(size);
        b.draw(DrawOp::Rect {
            rect: Rect::new(0.0, 0.0, 4.0, 4.0),
            radius: 2.0,
            fill: Fill::Solid(Color::rgb8(1, 2, 3)),
        });
        assert!(rects(&b.finish().unwrap()).is_err(), "rounded");

        for group in [
            Group::new(None, Transform::translate(1.0, 0.0)),
            Group {
                clip: Some(Rect::new(0.0, 0.0, 2.0, 2.0)),
                ..Group::new(None, Transform::IDENTITY)
            },
            Group {
                opacity: 0.5,
                ..Group::new(None, Transform::IDENTITY)
            },
        ] {
            let mut b = Scene::builder(size);
            b.push(group).pop();
            let err = rects(&b.finish().unwrap()).unwrap_err();
            assert!(
                err.to_string().contains("transform, clip or opacity"),
                "{err}"
            );
        }
        let mut b = Scene::builder(size);
        b.push(Group::new(None, Transform::IDENTITY)).pop();
        assert_eq!(
            rects(&b.finish().unwrap()),
            Ok(vec![]),
            "a plain group is fine"
        );
    }

    #[test]
    fn a_matching_readback_is_within_tolerance_and_a_wrong_one_is_not() {
        let cpu = reference(&scene());
        let mut gpu = to_rgba8(&cpu);
        let diff = max_difference(&cpu, &gpu, SIZE, SIZE).unwrap();
        assert!(diff <= 0.5 / 255.0 + 1e-6, "only rounding: {diff}");
        assert!(diff <= TOLERANCE);

        let last = gpu.len() - 4;
        gpu[last] = gpu[last].saturating_sub(40);
        let diff = max_difference(&cpu, &gpu, SIZE, SIZE).unwrap();
        assert!(
            diff > TOLERANCE && (diff - 40.0 / 255.0).abs() < 0.01,
            "{diff}"
        );

        assert_eq!(
            max_difference(&cpu, &gpu, SIZE, SIZE - 1),
            None,
            "wrong size"
        );
        assert_eq!(
            max_difference(&cpu, &gpu[4..], SIZE, SIZE),
            None,
            "short buffer"
        );
    }

    #[test]
    fn the_reference_covers_every_pixel_with_the_expected_colours() {
        let cpu = reference(&scene());
        assert_eq!(cpu.rgba8(0, 0), [250, 246, 240, 255], "background");
        assert_eq!(cpu.rgba8(5, 5), [192, 89, 44, 255], "rust");
        assert_eq!(cpu.rgba8(50, 20), [46, 125, 118, 255], "teal over rust");
        let blend = cpu.pixel(30, 40);
        assert!(
            (blend[3] - 1.0).abs() < 1e-6,
            "translucent over opaque stays opaque"
        );
    }
}
