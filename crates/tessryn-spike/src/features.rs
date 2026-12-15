//! The renderer comparison for ADR-0005: a scene that uses every B06 drawing feature,
//! the accuracy and timing measures, and the renderer a run uses. Pure: no GPU or
//! window types.

use std::time::{Duration, Instant};

use tessryn_scene::{Color, DrawOp, Fill, Group, Image, ImageStore, Pixmap, Scene};
use tessryn_types::{Point, Rect, Size, Transform};

use crate::golden;
use crate::report::{FeatureCheck, Timing, percentile};

/// The renderers the spike compares. A run uses one, from start to finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Renderer {
    /// The spike's own instanced-rectangle pipeline.
    #[default]
    Rects,
    /// Vello's compute renderer.
    Vello,
    /// vello_gpu, Vello's sparse-strips renderer: CPU path preparation, no compute.
    VelloGpu,
    /// No Vello: Tessryn's own CPU reference renderer draws each frame, redrawing
    /// only what changed, and the GPU just shows it. The stress test's baseline.
    Cpu,
}

impl Renderer {
    /// The name used in reports.
    pub fn name(self) -> &'static str {
        match self {
            Renderer::Rects => "rects",
            Renderer::Vello => "vello",
            Renderer::VelloGpu => "vello_gpu",
            Renderer::Cpu => "cpu",
        }
    }
}

impl Renderer {
    /// Every renderer, in the order the run scripts use.
    pub const ALL: [Renderer; 4] = [
        Renderer::Rects,
        Renderer::Vello,
        Renderer::VelloGpu,
        Renderer::Cpu,
    ];

    /// The renderer named `name` (as in reports), ignoring surrounding whitespace.
    pub fn parse(name: &str) -> Option<Renderer> {
        Renderer::ALL.into_iter().find(|r| r.name() == name.trim())
    }
}

/// The feature scene's size, in points. It is drawn at a scale, so it stays sharp.
pub const FEATURE_SIZE: f32 = 64.0;

/// A scene that uses every B06 drawing feature: solid and gradient fills, rounded
/// corners, an outline, a clip, a translucent group, a rotation and an image. Edges are
/// anti-aliased, so renderers differ there; its colours are opaque so straight and
/// premultiplied readbacks agree.
pub fn feature_scene() -> (Scene, ImageStore) {
    let mut images = ImageStore::new(1 << 16);
    let checker: Vec<u8> = (0..16)
        .flat_map(|i| {
            if (i % 4 + i / 4) % 2 == 0 {
                [20, 24, 40, 255]
            } else {
                [232, 180, 60, 255]
            }
        })
        .collect();
    let image = images
        .insert(Image::from_rgba8(4, 4, checker).expect("a 4x4 image"))
        .expect("the image fits");
    let solid = |rect: Rect, radius: f32, color: Color| DrawOp::Rect {
        rect,
        radius,
        fill: Fill::Solid(color),
    };
    let mut b = Scene::builder(Size::new(FEATURE_SIZE, FEATURE_SIZE));
    b.draw(solid(
        Rect::new(0.0, 0.0, FEATURE_SIZE, FEATURE_SIZE),
        0.0,
        Color::rgb8(250, 246, 240),
    ))
    .draw(DrawOp::Rect {
        rect: Rect::new(4.0, 4.0, 36.0, 24.0),
        radius: 8.0,
        fill: Fill::Linear {
            start: Point::new(4.0, 4.0),
            end: Point::new(40.0, 4.0),
            stops: vec![
                (0.0, Color::rgb8(192, 89, 44)),
                (1.0, Color::rgb8(46, 125, 118)),
            ],
        },
    })
    .draw(DrawOp::Stroke {
        rect: Rect::new(32.0, 8.0, 26.0, 18.0),
        radius: 6.0,
        width: 2.0,
        color: Color::rgb8(20, 24, 40),
    });
    b.push(Group {
        clip: Some(Rect::new(6.0, 32.0, 22.0, 24.0)),
        ..Group::new(None, Transform::IDENTITY)
    })
    .draw(solid(
        Rect::new(2.0, 30.0, 32.0, 32.0),
        16.0,
        Color::rgb8(46, 125, 118),
    ))
    .pop();
    b.push(Group {
        opacity: 0.5,
        ..Group::new(
            None,
            Transform::rotate(0.4).then(Transform::translate(44.0, 40.0)),
        )
    })
    .draw(solid(
        Rect::new(-10.0, -6.0, 20.0, 12.0),
        3.0,
        Color::rgb8(192, 89, 44),
    ))
    .pop();
    b.draw(DrawOp::Image {
        rect: Rect::new(34.0, 50.0, 24.0, 10.0),
        image,
    });
    (b.finish().expect("the feature scene is valid"), images)
}

/// How far a renderer's RGBA8 readback is from the CPU reference drawing, `None` when
/// the sizes don't match. Edge pixels differ by anti-aliasing method, so the result
/// counts the pixels over the tolerance as well as the worst one.
pub fn compare(cpu: &Pixmap, rgba: &[u8], width: u32, height: u32) -> Option<FeatureCheck> {
    if (cpu.width(), cpu.height()) != (width, height)
        || rgba.len() != (width as usize) * (height as usize) * 4
    {
        return None;
    }
    let (mut worst, mut total, mut over) = (0.0f32, 0.0f64, 0u64);
    let (mut interior_worst, mut interior_over) = (0.0f32, 0u64);
    for y in 0..height {
        for x in 0..width {
            let i = ((y * width + x) * 4) as usize;
            let reference = cpu.pixel(x, y);
            let mut pixel_worst = 0.0f32;
            for c in 0..4 {
                let d = (reference[c] - f32::from(rgba[i + c]) / 255.0).abs();
                pixel_worst = pixel_worst.max(d);
                total += f64::from(d);
            }
            worst = worst.max(pixel_worst);
            let interior = is_interior(cpu, x, y);
            if interior {
                interior_worst = interior_worst.max(pixel_worst);
            }
            if pixel_worst > golden::TOLERANCE {
                over += 1;
                if interior {
                    interior_over += 1;
                }
            }
        }
    }
    let pixels = u64::from(width) * u64::from(height);
    Some(FeatureCheck {
        width,
        height,
        max_difference: worst,
        mean_difference: (total / (pixels * 4) as f64) as f32,
        pixels_over_tolerance: over,
        interior_pixels_over_tolerance: interior_over,
        interior_max_difference: interior_worst,
        pixels,
        tolerance: golden::TOLERANCE,
    })
}

/// Whether the reference pixel at `x, y` is away from any edge: it has all eight
/// neighbours, and each is within the tolerance of it.
pub fn is_interior(cpu: &Pixmap, x: u32, y: u32) -> bool {
    if x == 0 || y == 0 || x + 1 >= cpu.width() || y + 1 >= cpu.height() {
        return false;
    }
    let centre = cpu.pixel(x, y);
    (y - 1..=y + 1).all(|ny| {
        (x - 1..=x + 1).all(|nx| {
            let n = cpu.pixel(nx, ny);
            (0..4).all(|c| (n[c] - centre[c]).abs() <= golden::TOLERANCE)
        })
    })
}

/// Bytes per row of a readback buffer for an RGBA8 texture `width` pixels wide: GPU
/// copies need rows padded to a multiple of 256 bytes.
pub fn padded_row(width: u32) -> u32 {
    (width * 4).div_ceil(256) * 256
}

/// Drops the padding from a readback of `height` rows of `padded` bytes, keeping
/// `width * 4` bytes of each.
pub fn unpad(data: &[u8], width: u32, height: u32, padded: u32) -> Vec<u8> {
    let row = (width * 4) as usize;
    (0..height as usize)
        .flat_map(|y| {
            let start = y * padded as usize;
            &data[start..start + row]
        })
        .copied()
        .collect()
}

/// Runs `draw` until it has run `runs` times or `budget` has passed (at least once),
/// and summarizes the time each run took. `draw` must wait for the GPU to finish, so
/// the times are whole frames.
pub fn time_runs(
    scene: &'static str,
    size: (u32, u32),
    runs: usize,
    budget: Duration,
    mut draw: impl FnMut() -> Result<(), String>,
) -> Result<Timing, String> {
    let started = Instant::now();
    let mut times = Vec::with_capacity(runs);
    while times.len() < runs.max(1) && (times.is_empty() || started.elapsed() < budget) {
        let t = Instant::now();
        draw()?;
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    Ok(Timing {
        scene,
        width: size.0,
        height: size.1,
        runs: times.len(),
        p50_ms: percentile(&times, 50.0),
        p95_ms: percentile(&times, 95.0),
        max_ms: times.last().copied(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessryn_scene::{Command, ReferenceRenderer};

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
    fn renderers_have_names() {
        use Renderer::*;
        assert_eq!(Rects.name(), "rects");
        assert_eq!(Vello.name(), "vello");
        assert_eq!(VelloGpu.name(), "vello_gpu");
        assert_eq!(Cpu.name(), "cpu");
        assert_eq!(Renderer::default(), Rects);
        for r in Renderer::ALL {
            assert_eq!(Renderer::parse(r.name()), Some(r));
        }
        assert_eq!(Renderer::parse(" vello_gpu\n"), Some(VelloGpu));
        assert_eq!(Renderer::parse("vello-gpu"), None);
        assert_eq!(Renderer::parse(""), None);
    }

    #[test]
    fn the_feature_scene_uses_every_drawing_feature() {
        let (scene, images) = feature_scene();
        let draws: Vec<&DrawOp> = scene
            .commands()
            .iter()
            .filter_map(|c| match c {
                Command::Draw(op) => Some(op),
                _ => None,
            })
            .collect();
        assert!(draws.iter().any(
            |d| matches!(d, DrawOp::Rect { fill: Fill::Linear { .. }, radius, .. } if *radius > 0.0)
        ));
        assert!(draws.iter().any(|d| matches!(d, DrawOp::Stroke { .. })));
        assert!(draws.iter().any(|d| matches!(d, DrawOp::Image { .. })));
        let groups: Vec<&Group> = scene
            .commands()
            .iter()
            .filter_map(|c| match c {
                Command::Push(g) => Some(g),
                _ => None,
            })
            .collect();
        assert!(groups.iter().any(|g| g.clip.is_some()));
        assert!(
            groups
                .iter()
                .any(|g| g.opacity < 1.0 && g.transform != Transform::IDENTITY)
        );
        assert!(
            golden::rects(&scene).is_err(),
            "the rectangle path can't draw it"
        );
        let id = draws
            .iter()
            .find_map(|d| match d {
                DrawOp::Image { image, .. } => Some(*image),
                _ => None,
            })
            .unwrap();
        let img = images.get(id).unwrap();
        let (ink, gold) = ([20, 24, 40, 255], [232, 180, 60, 255]);
        assert_eq!((img.width(), img.height()), (4, 4));
        for (x, y, want) in [
            (0, 0, ink),
            (1, 0, gold),
            (0, 1, gold),
            (1, 1, ink),
            (3, 0, gold),
            (2, 3, gold),
            (3, 3, ink),
        ] {
            assert_eq!(img.pixel(x, y), want, "checker at {x},{y}");
        }
        let p = ReferenceRenderer::new(2.0).render(&scene, &images).unwrap();
        assert_eq!((p.width(), p.height()), (128, 128));
        assert_eq!(p.pixel(0, 0)[3], 1.0, "an opaque background");
        let background = p.pixel(2, 120);
        // The translucent rotated rectangle is centred on its group's origin, (44, 40).
        let centre = p.pixel(88, 80);
        assert!(
            centre[0] < background[0] - 0.1 && centre[2] < background[2] - 0.2,
            "{centre:?}"
        );
    }

    #[test]
    fn compare_counts_differences_and_refuses_wrong_sizes() {
        let (scene, images) = feature_scene();
        let p = ReferenceRenderer::new(1.0).render(&scene, &images).unwrap();
        let mut rgba = to_rgba8(&p);
        let same = compare(&p, &rgba, 64, 64).unwrap();
        assert_eq!(same.pixels, 64 * 64);
        assert_eq!(same.pixels_over_tolerance, 0);
        assert!(
            same.max_difference <= 0.5 / 255.0 + 1e-6,
            "{}",
            same.max_difference
        );
        rgba[0] = rgba[0].wrapping_add(128);
        rgba[4 * 70 + 2] = rgba[4 * 70 + 2].wrapping_add(1);
        let off = compare(&p, &rgba, 64, 64).unwrap();
        assert_eq!(
            off.pixels_over_tolerance, 1,
            "a 1-step change is within tolerance"
        );
        assert!(off.max_difference > 0.49, "{}", off.max_difference);
        assert!(off.mean_difference > same.mean_difference);
        assert!(off.mean_difference < off.max_difference);
        assert_eq!(off.tolerance, golden::TOLERANCE);
        assert_eq!(
            off.interior_pixels_over_tolerance, 0,
            "pixel 0 is on the border"
        );
        assert_eq!(
            same.interior_max_difference,
            same.interior_max_difference.min(0.5 / 255.0 + 1e-6)
        );
        // A flat pixel well inside the background: (10, 1) is not, (1, 1) is.
        let i = (60 * 64 + 60) * 4;
        rgba[i + 1] = rgba[i + 1].wrapping_add(100);
        let inner = compare(&p, &rgba, 64, 64).unwrap();
        assert!(is_interior(&p, 60, 60), "the background's corner is flat");
        assert_eq!(inner.interior_pixels_over_tolerance, 1);
        assert!(inner.interior_max_difference > 0.39);
        assert_eq!(inner.pixels_over_tolerance, 2);
        assert!(compare(&p, &rgba, 32, 64).is_none());
        assert!(compare(&p, &rgba[4..], 64, 64).is_none());
    }

    #[test]
    fn the_mean_difference_is_per_channel() {
        let mut b = Scene::builder(Size::new(4.0, 4.0));
        b.draw(DrawOp::Rect {
            rect: Rect::new(0.0, 0.0, 4.0, 4.0),
            radius: 0.0,
            fill: Fill::Solid(Color::rgb8(10, 20, 30)),
        });
        let p = ReferenceRenderer::new(1.0)
            .render(&b.finish().unwrap(), &ImageStore::new(0))
            .unwrap();
        let mut rgba = to_rgba8(&p);
        assert_eq!(compare(&p, &rgba, 4, 4).unwrap().mean_difference, 0.0);
        rgba[5] += 51;
        let c = compare(&p, &rgba, 4, 4).unwrap();
        assert!(
            (c.mean_difference - 0.2 / 64.0).abs() < 1e-6,
            "{}",
            c.mean_difference
        );
        assert!((c.max_difference - 0.2).abs() < 1e-6);
    }

    fn split(horizontal: bool) -> Pixmap {
        let mut b = Scene::builder(Size::new(8.0, 8.0));
        b.draw(DrawOp::Rect {
            rect: Rect::new(0.0, 0.0, 8.0, 8.0),
            radius: 0.0,
            fill: Fill::Solid(Color::WHITE),
        })
        .draw(DrawOp::Rect {
            rect: if horizontal {
                Rect::new(0.0, 0.0, 8.0, 4.0)
            } else {
                Rect::new(0.0, 0.0, 4.0, 8.0)
            },
            radius: 0.0,
            fill: Fill::Solid(Color::BLACK),
        });
        ReferenceRenderer::new(1.0)
            .render(&b.finish().unwrap(), &ImageStore::new(0))
            .unwrap()
    }

    #[test]
    fn each_neighbour_counts_for_interior() {
        let h = split(true);
        assert!(is_interior(&h, 3, 2) && is_interior(&h, 3, 5));
        assert!(!is_interior(&h, 3, 3), "the row below differs");
        assert!(!is_interior(&h, 3, 4), "the row above differs");
        let v = split(false);
        assert!(is_interior(&v, 2, 3) && is_interior(&v, 5, 3));
        assert!(!is_interior(&v, 3, 3), "the column to the right differs");
        assert!(!is_interior(&v, 4, 3), "the column to the left differs");
    }

    #[test]
    fn interior_pixels_are_away_from_edges_and_borders() {
        let (scene, images) = feature_scene();
        let p = ReferenceRenderer::new(1.0).render(&scene, &images).unwrap();
        assert!(
            !is_interior(&p, 0, 30) && !is_interior(&p, 30, 0),
            "left and top border"
        );
        assert!(
            !is_interior(&p, 63, 30) && !is_interior(&p, 30, 63),
            "right and bottom border"
        );
        assert!(is_interior(&p, 1, 1), "flat background");
        assert!(!is_interior(&p, 4, 14), "the gradient's left edge");
        assert!(!is_interior(&p, 20, 3), "next to the gradient's top edge");
    }

    #[test]
    fn readback_rows_are_padded_to_256_bytes_and_unpadded() {
        assert_eq!(padded_row(64), 256);
        assert_eq!(padded_row(65), 512);
        assert_eq!(padded_row(1), 256);
        assert_eq!(padded_row(1024), 4096);
        let padded = padded_row(2);
        let mut data = vec![0u8; (padded * 2) as usize];
        data[..8].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        data[padded as usize..padded as usize + 8].copy_from_slice(&[9; 8]);
        let rows = unpad(&data, 2, 2, padded);
        assert_eq!(rows.len(), 16);
        assert_eq!(&rows[..8], &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(&rows[8..], &[9; 8]);
    }

    #[test]
    fn timing_runs_until_the_count_or_the_budget_and_stops_on_errors() {
        let mut n = 0;
        let t = time_runs("s", (4, 2), 5, Duration::from_secs(60), || {
            n += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!((n, t.runs, t.scene, t.width, t.height), (5, 5, "s", 4, 2));
        assert!(t.p50_ms.unwrap() <= t.p95_ms.unwrap() && t.p95_ms <= t.max_ms);
        let t = time_runs("s", (1, 1), 2, Duration::from_secs(60), || {
            std::thread::sleep(Duration::from_millis(3));
            Ok(())
        })
        .unwrap();
        let ms = t.p50_ms.unwrap();
        assert!(
            (3.0..1000.0).contains(&ms),
            "times are in milliseconds: {ms}"
        );
        let mut slow = 0;
        let t = time_runs("s", (1, 1), 1000, Duration::ZERO, || {
            slow += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!((slow, t.runs), (1, 1), "an expired budget still runs once");
        let mut tries = 0;
        let e = time_runs("s", (1, 1), 3, Duration::from_secs(60), || {
            tries += 1;
            Err("boom".into())
        });
        assert_eq!((e.unwrap_err(), tries), ("boom".to_owned(), 1));
    }
}
