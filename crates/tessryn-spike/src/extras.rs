//! The stress scene Tessryn's scene format can't express yet (ADR-0005): blurred
//! shadows, star and curve paths, radial and sweep gradients and blend modes, built
//! straight in vello_gpu's scene. There is no CPU reference for it, so it is timed and
//! pictured but not compared.

use std::f64::consts::TAU;

use vello_gpu::Scene;
use vello_gpu::kurbo::{Affine, BezPath, Circle, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello_gpu::peniko::{BlendMode, Color, Compose, Gradient, Mix};

use crate::stress::unit;

/// What the scene draws, for the report.
pub const CONTENTS: &str = "24 cards with blurred shadows, 40 rotating stars with radial \
     gradients, 30 animated cubic curves with sweep gradients, and 4 groups of circles \
     blended with multiply, screen, overlay and difference";

/// The blend modes the scene uses, one group each.
pub const BLENDS: [Mix; 4] = [Mix::Multiply, Mix::Screen, Mix::Overlay, Mix::Difference];

/// A star with `points` tips, outer radius `outer` and inner radius `inner`, centred
/// on the origin with a tip pointing up.
pub fn star(points: usize, outer: f64, inner: f64) -> BezPath {
    let mut path = BezPath::new();
    let n = points.max(2) * 2;
    for i in 0..n {
        let r = if i % 2 == 0 { outer } else { inner };
        let a = i as f64 / n as f64 * TAU - TAU / 4.0;
        let p = Point::new(a.cos() * r, a.sin() * r);
        if i == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
    path.close_path();
    path
}

fn hue(h: f64, a: f32) -> Color {
    let c = crate::stress::hue_rgb(h as f32);
    Color::new([c[0], c[1], c[2], a])
}

/// Frame `frame` (60 a second) of the scene, `width` by `height` pixels, drawn at
/// `scale` pixels per logical unit.
pub fn scene(frame: u64, width: u16, height: u16, scale: f64) -> Scene {
    let mut s = Scene::new(width, height);
    let (w, h) = (f64::from(width) / scale, f64::from(height) / scale);
    let u = w.min(h).max(1.0) / 400.0;
    let t = frame as f64 / 60.0;
    let r = |object: u64, slot: u64| f64::from(unit(11, object, slot));
    let base = Affine::scale(scale);

    s.set_transform(base);
    s.set_paint(Color::from_rgb8(24, 26, 34));
    s.fill_rect(&Rect::new(0.0, 0.0, w, h));

    // Cards with drop shadows that rise and fall.
    for i in 0..24u64 {
        let (cw, ch) = ((40.0 + 40.0 * r(i, 1)) * u, (30.0 + 30.0 * r(i, 2)) * u);
        let (x, y) = (r(i, 3) * (w - cw), r(i, 4) * (h - ch));
        let lift = (1.0 + (t * (0.5 + r(i, 5)) + r(i, 6) * TAU).sin()) * 4.0 * u;
        let card = Rect::new(x, y, x + cw, y + ch);
        s.set_paint(Color::new([0.0, 0.0, 0.0, 0.45]));
        let shadow = card + Vec2::new(lift, 2.0 * lift);
        s.fill_blurred_rounded_rect(&shadow, 8.0 * u as f32, (2.0 + 2.0 * lift) as f32);
        s.set_paint(hue(r(i, 7), 1.0));
        s.fill_path(&RoundedRect::from_rect(card, 8.0 * u).to_path(0.1));
    }

    // Rotating stars with radial gradients.
    for i in 0..40u64 {
        let outer = (10.0 + 18.0 * r(100 + i, 1)) * u;
        let path = star(5 + (i % 4) as usize, outer, outer * 0.45);
        let at = Affine::rotate(t * (r(100 + i, 2) - 0.5) * 2.0)
            .then_translate((r(100 + i, 3) * w, r(100 + i, 4) * h).into());
        s.set_transform(base * at);
        s.set_paint(
            Gradient::new_radial((0.0, 0.0), outer as f32)
                .with_stops([hue(r(100 + i, 5), 1.0), hue(r(100 + i, 5) + 0.4, 0.6)].as_slice()),
        );
        s.fill_path(&path);
    }
    s.set_transform(base);

    // Animated cubic curves with sweep gradients.
    for i in 0..30u64 {
        let p = |slot: u64, swing: f64| {
            let wobble = (t * (0.4 + r(200 + i, slot + 10)) + r(200 + i, slot + 20) * TAU).sin();
            Point::new(
                r(200 + i, slot) * w + wobble * swing * u,
                r(200 + i, slot + 1) * h,
            )
        };
        let mut curve = BezPath::new();
        curve.move_to(p(1, 10.0));
        curve.curve_to(p(3, 60.0), p(5, 60.0), p(7, 10.0));
        let centre = p(3, 0.0);
        s.set_stroke(Stroke::new((1.0 + 5.0 * r(200 + i, 30)) * u));
        s.set_paint(
            Gradient::new_sweep(centre, 0.0, std::f32::consts::TAU).with_stops(
                [
                    hue(r(200 + i, 31), 1.0),
                    hue(r(200 + i, 31) + 0.5, 1.0),
                    hue(r(200 + i, 31), 1.0),
                ]
                .as_slice(),
            ),
        );
        s.stroke_path(&curve);
    }

    // Overlapping circles in four blend-mode groups along the bottom.
    for (g, mix) in BLENDS.into_iter().enumerate() {
        let cx = w * (g as f64 + 0.5) / BLENDS.len() as f64;
        let cy = h * 0.82;
        s.push_blend_layer(BlendMode::new(mix, Compose::SrcOver));
        for k in 0..3u64 {
            let a = k as f64 / 3.0 * TAU + t;
            let c = Circle::new((cx + a.cos() * 14.0 * u, cy + a.sin() * 14.0 * u), 22.0 * u);
            s.set_paint(hue(k as f64 / 3.0, 0.85));
            s.fill_path(&c.to_path(0.1));
        }
        s.pop_layer();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_alternate_tips_and_valleys() {
        let path = star(5, 10.0, 4.0);
        let points: Vec<Point> = path
            .elements()
            .iter()
            .filter_map(|e| e.end_point())
            .collect();
        assert_eq!(points.len(), 10);
        for (i, p) in points.iter().enumerate() {
            let d = p.to_vec2().hypot();
            let want = if i % 2 == 0 { 10.0 } else { 4.0 };
            assert!((d - want).abs() < 1e-9, "point {i} at {d}");
        }
        assert!(
            (points[0].x).abs() < 1e-9 && (points[0].y + 10.0).abs() < 1e-9,
            "tip up"
        );
        assert_eq!(
            star(1, 2.0, 1.0)
                .elements()
                .iter()
                .filter_map(|e| e.end_point())
                .count(),
            4
        );
    }

    #[test]
    fn the_scene_matches_its_recorded_fingerprints() {
        // Recorded with the stress module's `record_fingerprints` test. vello_gpu's
        // `Debug` output includes its encoded scene, so a vello_gpu upgrade means
        // re-recording these too. The structure isn't compared: vello's strips come
        // from rasterizing, so their layout could shift with float rounding.
        for (frame, w, h, scale, count, decimals, wholes) in [
            (0, 400, 800, 1.0, 202057, 1780465.7644746907, 19238550165.0),
            (
                97,
                1080,
                2310,
                2.625,
                655090,
                12650159.080138374,
                163045811745.0,
            ),
        ] {
            crate::stress::assert_fingerprint(
                &format!("extras frame {frame}"),
                &format!("{:?}", scene(frame, w, h, scale)),
                count,
                decimals,
                wholes,
                None,
            );
        }
    }

    #[test]
    fn the_scene_builds_for_any_frame_and_size() {
        for (frame, w, h, scale) in [(0, 400, 800, 1.0), (90, 1080, 2424, 2.625), (7, 1, 1, 1.0)] {
            let s = scene(frame, w, h, scale);
            assert_eq!((s.width(), s.height()), (w, h));
        }
        assert_eq!(BLENDS.len(), 4);
        assert!(CONTENTS.contains("blurred shadows"));
    }
}
