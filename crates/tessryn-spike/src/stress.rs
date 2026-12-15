//! The B02 hard-core renderer test (ADR-0005): animated, full-screen stress scenes in
//! Tessryn's scene format, the order a run plays them in, and dropped-frame counting.
//!
//! Pure: no GPU or window types. Scenes are numbered by frame, and their randomness is
//! seeded, so frame `k` of a scene is the same on every renderer and every run. Every
//! object sits in its own node group, so the CPU renderer can redraw only what changed.

use tessryn_scene::{Color, Damage, DrawOp, Fill, Group, Image, ImageStore, Scene, SceneBuilder};
use tessryn_types::{Arena, ImageId, NodeId, Point, Rect, Size, Transform};

use crate::report::{FeatureCheck, FrameTimes, SceneReport, Timing, work_summary};

/// One stress scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stress {
    /// This many rounded rectangles and circles in random colours, all moving.
    Shapes(u32),
    /// Overlapping see-through shapes inside nested translucent groups: blending and
    /// overdraw.
    Transparency,
    /// Hundreds of three-stop linear gradients whose angles turn.
    Gradients,
    /// Outlines of many widths and corner radii, moving.
    Strokes,
    /// Rotating, scaling groups with nested clips.
    ClipTransform,
    /// Several images, scaled and rotated.
    Images,
    /// A busy, still scene where only two objects change colour each frame.
    ChangeOne,
    /// The same scene where only the full-screen background changes colour.
    ChangeFull,
    /// The same scene where every object moves.
    ChangeAll,
    /// Shadows, star and curve paths, radial and sweep gradients and blend modes:
    /// outside the scene format, so only vello_gpu draws it.
    Extras,
}

impl Stress {
    /// Every scene, in the order a run plays them. [`Stress::Extras`] is last.
    pub const SUITE: [Stress; 12] = [
        Stress::Shapes(500),
        Stress::Shapes(2000),
        Stress::Shapes(5000),
        Stress::Transparency,
        Stress::Gradients,
        Stress::Strokes,
        Stress::ClipTransform,
        Stress::Images,
        Stress::ChangeOne,
        Stress::ChangeFull,
        Stress::ChangeAll,
        Stress::Extras,
    ];

    /// The name used in reports.
    pub fn name(self) -> &'static str {
        match self {
            Stress::Shapes(500) => "shapes-500",
            Stress::Shapes(2000) => "shapes-2000",
            Stress::Shapes(5000) => "shapes-5000",
            Stress::Shapes(_) => "shapes",
            Stress::Transparency => "transparency",
            Stress::Gradients => "gradients",
            Stress::Strokes => "strokes",
            Stress::ClipTransform => "clip-transform",
            Stress::Images => "images",
            Stress::ChangeOne => "change-two-objects",
            Stress::ChangeFull => "change-full-screen",
            Stress::ChangeAll => "change-everything",
            Stress::Extras => "vello-gpu-extras",
        }
    }

    /// Whether Tessryn's scene format (and so the CPU renderer) can draw it.
    pub fn in_scene_format(self) -> bool {
        self != Stress::Extras
    }
}

/// How long each scene plays in the window, in seconds of drawing.
pub const SCENE_SECONDS: f64 = 3.0;

/// Idle time between frames longer than this is a pause (the platform held the
/// window back), not a slow frame: it isn't a frame time and doesn't advance the
/// suite. Time spent drawing never counts, so a renderer that takes seconds per frame
/// still plays every scene.
pub const PAUSE_MS: f64 = 2000.0;

/// Whether a frame `interval_ms` after the last one, of which `work_ms` went into
/// drawing it, followed a pause: more than [`PAUSE_MS`] of the gap was idle.
pub fn is_pause(interval_ms: f64, work_ms: f64) -> bool {
    interval_ms - work_ms.max(0.0) > PAUSE_MS
}

/// Which of `count` scenes plays `elapsed_s` seconds into the window run, or `None`
/// once all have played. Before the start (or for a NaN time) it is the first.
pub fn scene_at(elapsed_s: f64, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    if elapsed_s.is_nan() || elapsed_s < 0.0 {
        return Some(0);
    }
    let i = (elapsed_s / SCENE_SECONDS).floor();
    (i < count as f64).then_some(i as usize)
}

/// How many frame intervals took longer than 1.5 display intervals at `refresh_hz`,
/// so the display showed a frame twice. A refresh rate that isn't positive counts as
/// 60 Hz.
pub fn dropped(intervals_ms: &[f64], refresh_hz: f64) -> usize {
    let hz = if refresh_hz > 0.0 { refresh_hz } else { 60.0 };
    let budget = 1500.0 / hz;
    intervals_ms.iter().filter(|i| **i > budget).count()
}

/// Where a run is in the suite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    /// Which of the run's scenes is playing.
    pub index: usize,
    /// The scene's frame number, 60 a second from the scene's start.
    pub frame: u64,
    /// Whether this is the first time through the suite, the one that is measured.
    pub first_pass: bool,
}

/// One scene's measurements.
#[derive(Debug, Clone, Default)]
pub struct SceneStats {
    /// Window frame intervals.
    pub times: FrameTimes,
    /// CPU milliseconds per frame.
    pub work_ms: Vec<f64>,
    /// The share of the window redrawn per frame.
    pub redrawn: Vec<f64>,
    /// Gaps with more than [`PAUSE_MS`] idle (see [`is_pause`]).
    pub pauses: usize,
}

/// Plays a run's scenes in the window in turn, [`SCENE_SECONDS`] each, then again
/// while the host exercises the lifecycle; only the first time through is measured.
#[derive(Debug, Clone)]
pub struct Playback {
    scenes: Vec<Stress>,
    stats: Vec<SceneStats>,
    last: Option<usize>,
}

impl Playback {
    /// Plays `scenes`, in order.
    pub fn new(scenes: Vec<Stress>) -> Self {
        let stats = vec![SceneStats::default(); scenes.len()];
        Self {
            scenes,
            stats,
            last: None,
        }
    }

    /// The scenes, in order.
    pub fn scenes(&self) -> &[Stress] {
        &self.scenes
    }

    /// The measurements of scene `index`.
    pub fn stats(&self, index: usize) -> &SceneStats {
        &self.stats[index]
    }

    /// How long one pass through the scenes takes.
    pub fn duration_s(&self) -> f64 {
        self.scenes.len() as f64 * SCENE_SECONDS
    }

    /// Whether the first pass is over `elapsed_s` into the run.
    pub fn completed(&self, elapsed_s: f64) -> bool {
        elapsed_s >= self.duration_s()
    }

    /// What plays `elapsed_s` into the run, or `None` when there are no scenes.
    pub fn at(&self, elapsed_s: f64) -> Option<Position> {
        let total = self.duration_s();
        if total <= 0.0 {
            return None;
        }
        let e = if elapsed_s.is_finite() {
            elapsed_s.max(0.0)
        } else {
            0.0
        };
        let within = e % total;
        let index = scene_at(within, self.scenes.len())?;
        let frame = ((within - index as f64 * SCENE_SECONDS) * 60.0).floor() as u64;
        Some(Position {
            index,
            frame,
            first_pass: e < total,
        })
    }

    /// Records a presented frame at `at`: the interval since the last frame, the CPU
    /// time spent on it and the share of the window it redrew. The first frame of a
    /// scene gets no interval, so a scene doesn't inherit the previous one's last
    /// frame, and a pause is counted, not timed; nothing after the first pass is
    /// recorded.
    pub fn record(&mut self, at: Position, interval_ms: Option<f64>, work_ms: f64, redrawn: f64) {
        if !at.first_pass {
            self.last = None;
            return;
        }
        let interval = if self.last == Some(at.index) {
            interval_ms
        } else {
            None
        };
        self.last = Some(at.index);
        let s = &mut self.stats[at.index];
        let paused = interval.is_some_and(|ms| is_pause(ms, work_ms));
        s.pauses += usize::from(paused);
        let interval = interval.filter(|_| !paused);
        s.times.record(interval);
        s.work_ms.push(work_ms);
        s.redrawn.push(redrawn);
    }

    /// Forgets the last frame, so the next one gets no interval: after a pause, a
    /// resize or a resume.
    pub fn interrupt(&mut self) {
        self.last = None;
    }

    /// A report for every scene in [`Stress::SUITE`], in order, with what this run
    /// measured. `checks` holds each suite scene's offscreen timing, comparison and
    /// errors, by suite position; `refresh_hz` decides what counts as dropped.
    pub fn reports(&self, refresh_hz: f64, checks: &[SceneChecks]) -> Vec<SceneReport> {
        Stress::SUITE
            .iter()
            .enumerate()
            .map(|(i, stress)| {
                let check = checks.get(i).cloned().unwrap_or_default();
                let played = self.scenes.iter().position(|s| s == stress);
                let empty = SceneStats::default();
                let stats = played.map_or(&empty, |j| &self.stats[j]);
                let summary = stats.times.summary();
                let redrawn = (!stats.redrawn.is_empty())
                    .then(|| stats.redrawn.iter().sum::<f64>() / stats.redrawn.len() as f64);
                SceneReport {
                    name: stress.name(),
                    available: played.is_some(),
                    fps: played.map(|_| summary.frames as f64 / SCENE_SECONDS),
                    frames: summary,
                    dropped: dropped(stats.times.intervals(), refresh_hz),
                    work: work_summary(&stats.work_ms),
                    redrawn,
                    pauses: stats.pauses,
                    offscreen: check.offscreen,
                    correctness: check.correctness,
                    errors: check.errors,
                }
            })
            .collect()
    }
}

/// What the offscreen checks found for one suite scene.
#[derive(Debug, Clone, Default)]
pub struct SceneChecks {
    /// One full frame timed offscreen.
    pub offscreen: Option<Timing>,
    /// The renderer's pixels compared with the CPU reference.
    pub correctness: Option<FeatureCheck>,
    /// Errors.
    pub errors: Vec<String>,
}

/// The logical size whose pixel size at `scale` rounds up to exactly `width` by
/// `height`, so a scene fills the window without a stray extra row or column.
pub fn logical_size(width: u32, height: u32, scale: f64) -> Size {
    let s = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let side = |px: u32| ((f64::from(px) - 0.25).max(0.0) / s) as f32;
    Size::new(side(width), side(height))
}

/// The pixels `damage` covers on a `size` pixel target at `scale` pixels per logical
/// unit, as `(x, y, width, height)`, rounded outwards plus one pixel and clipped to
/// the target. `None` when nothing needs redrawing.
pub fn damage_box(damage: Damage, scale: f32, size: (u32, u32)) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = size;
    match damage {
        Damage::None => None,
        Damage::Full => (w > 0 && h > 0).then_some((0, 0, w, h)),
        Damage::Area(r) => {
            let clip = |v: f32, max: u32| (v.max(0.0) as u32).min(max);
            let x0 = clip((r.origin.x * scale).floor() - 1.0, w);
            let y0 = clip((r.origin.y * scale).floor() - 1.0, h);
            let x1 = clip(((r.origin.x + r.size.width) * scale).ceil() + 1.0, w);
            let y1 = clip(((r.origin.y + r.size.height) * scale).ceil() + 1.0, h);
            (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
        }
    }
}

/// A 32-bit, top-down BMP of `width` by `height` straight RGBA pixels, for the report's
/// pictures. `None` when `rgba` is the wrong length.
pub fn bmp(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let pixels = (width as usize) * (height as usize);
    if rgba.len() != pixels * 4 || width == 0 || height == 0 {
        return None;
    }
    let size = 54 + pixels * 4;
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(-(height as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for px in rgba.as_chunks::<4>().0 {
        out.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    Some(out)
}

fn mix(x: u64) -> u64 {
    // splitmix64's finaliser.
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A number in `0..1` for `(seed, object, slot)`, the same on every run.
pub fn unit(seed: u64, object: u64, slot: u64) -> f32 {
    (mix(seed ^ mix(object ^ mix(slot))) >> 40) as f32 / (1u64 << 24) as f32
}

/// The red, green and blue of a saturated colour for hue `h` in `0..1`.
pub fn hue_rgb(h: f32) -> [f32; 3] {
    let x = (h.fract() * 6.0).max(0.0);
    let f = |o: f32| {
        let k = (x + o) % 6.0;
        (1.0 - (k.min(4.0 - k).clamp(0.0, 1.0))).clamp(0.0, 1.0)
    };
    [f(5.0), f(3.0), f(1.0)]
}

/// A saturated colour for hue `h` in `0..1`, with alpha `a`.
fn hue(h: f32, a: f32) -> Color {
    let [r, g, b] = hue_rgb(h);
    Color::rgba(r, g, b, a)
}

/// The background colour, which turns through hues in [`Stress::ChangeFull`].
fn background(frame: Option<u64>) -> Color {
    match frame {
        Some(f) => {
            let c = hue(f as f32 / 120.0, 1.0);
            Color::rgba(0.15 + 0.2 * c.r, 0.15 + 0.2 * c.g, 0.15 + 0.2 * c.b, 1.0)
        }
        None => Color::rgb8(24, 26, 34),
    }
}

/// The node IDs and images the scenes draw with, made once per run.
pub struct Suite {
    ids: Vec<NodeId>,
    images: ImageStore,
    image_ids: Vec<ImageId>,
}

/// The most objects any scene uses, plus the background.
const MAX_OBJECTS: usize = 6000;

impl Default for Suite {
    fn default() -> Self {
        Self::new()
    }
}

impl Suite {
    /// Node IDs for every object and four generated test images.
    pub fn new() -> Self {
        let mut arena: Arena<(), NodeId> = Arena::new();
        let ids = (0..=MAX_OBJECTS).map(|_| arena.insert(())).collect();
        let mut images = ImageStore::new(1 << 20);
        let image_ids = test_images()
            .into_iter()
            .map(|img| images.insert(img).expect("the test images fit the budget"))
            .collect();
        Self {
            ids,
            images,
            image_ids,
        }
    }

    /// The images the scenes draw.
    pub fn images(&self) -> &ImageStore {
        &self.images
    }

    /// Frame `frame` of `stress` filling `size`, or `None` for [`Stress::Extras`],
    /// which the scene format can't express.
    pub fn scene(&self, stress: Stress, frame: u64, size: Size) -> Option<Scene> {
        let mut b = Scene::builder(size);
        let full = Rect::new(0.0, 0.0, size.width, size.height);
        let bg = match stress {
            Stress::ChangeFull => background(Some(frame)),
            _ => background(None),
        };
        object(
            &mut b,
            self.ids[0],
            Transform::IDENTITY,
            rect(full, 0.0, Fill::Solid(bg)),
        );
        let u = size.width.min(size.height).max(1.0) / 400.0;
        let t = frame as f32 / 60.0;
        let ids = &self.ids[1..];
        match stress {
            Stress::Shapes(n) => shapes(&mut b, ids, n as usize, Some(t), size, u, 1, None),
            Stress::ChangeOne => shapes(&mut b, ids, 1500, None, size, u, 2, Some(frame)),
            Stress::ChangeFull => shapes(&mut b, ids, 1500, None, size, u, 2, None),
            Stress::ChangeAll => shapes(&mut b, ids, 1500, Some(t), size, u, 2, None),
            Stress::Transparency => transparency(&mut b, ids, t, size, u),
            Stress::Gradients => gradients(&mut b, ids, t, size, u),
            Stress::Strokes => strokes(&mut b, ids, t, size, u),
            Stress::ClipTransform => clip_transform(&mut b, ids, t, size, u),
            Stress::Images => images(&mut b, ids, &self.image_ids, t, size, u),
            Stress::Extras => return None,
        }
        Some(b.finish().expect("stress scenes are balanced"))
    }
}

fn rect(rect: Rect, radius: f32, fill: Fill) -> DrawOp {
    DrawOp::Rect { rect, radius, fill }
}

/// Draws `op` in its own node group at `transform`.
fn object(b: &mut SceneBuilder, node: NodeId, transform: Transform, op: DrawOp) {
    b.push(Group {
        node: Some(node),
        transform,
        clip: None,
        opacity: 1.0,
    });
    b.draw(op);
    b.pop();
}

/// Where object `i` sits at time `t` (or at rest for `None`): a seeded spot on screen
/// plus a seeded orbit.
fn spot(seed: u64, i: u64, t: Option<f32>, size: Size, reach: f32) -> Point {
    let r = |slot| unit(seed, i, slot);
    let (mut x, mut y) = (r(10) * size.width, r(11) * size.height);
    if let Some(t) = t {
        let speed = 0.5 + 2.0 * r(12);
        let phase = r(13) * std::f32::consts::TAU;
        x += (t * speed + phase).sin() * reach;
        y += (t * speed * 0.8 + phase).cos() * reach;
    }
    Point::new(x, y)
}

/// `n` rounded rectangles and circles. `highlight` turns objects 7 and 8 through hues
/// with the frame number, for [`Stress::ChangeOne`].
#[allow(clippy::too_many_arguments)]
fn shapes(
    b: &mut SceneBuilder,
    ids: &[NodeId],
    n: usize,
    t: Option<f32>,
    size: Size,
    u: f32,
    seed: u64,
    highlight: Option<u64>,
) {
    for (i, node) in ids.iter().take(n).enumerate() {
        let r = |slot| unit(seed, i as u64, slot);
        let w = (4.0 + 20.0 * r(1)) * u;
        let circle = r(2) < 0.4;
        let h = if circle { w } else { (4.0 + 20.0 * r(3)) * u };
        let radius = if circle {
            w / 2.0
        } else {
            r(4) * w.min(h) / 2.0
        };
        let colour = match highlight {
            Some(f) if i == 7 || i == 8 => hue(f as f32 / 30.0 + i as f32 * 0.5, 1.0),
            _ => hue(r(5), 0.6 + 0.4 * r(6)),
        };
        let p = spot(seed, i as u64, t, size, 30.0 * u);
        object(
            b,
            *node,
            Transform::translate(p.x, p.y),
            rect(
                Rect::new(-w / 2.0, -h / 2.0, w, h),
                radius,
                Fill::Solid(colour),
            ),
        );
    }
}

/// Six translucent layers of large see-through shapes, each with a nested translucent
/// group inside.
fn transparency(b: &mut SceneBuilder, ids: &[NodeId], t: f32, size: Size, u: f32) {
    let mut next = ids.iter();
    for layer in 0..6u64 {
        let node = *next.next().expect("enough node IDs");
        b.push(Group {
            node: Some(node),
            transform: Transform::IDENTITY,
            clip: None,
            opacity: 0.7,
        });
        for half in 0..2u64 {
            if half == 1 {
                b.push(Group {
                    node: next.next().copied(),
                    transform: Transform::IDENTITY,
                    clip: None,
                    opacity: 0.6,
                });
            }
            for i in 0..40u64 {
                let k = layer * 100 + half * 50 + i;
                let r = |slot| unit(3, k, slot);
                let w = (20.0 + 60.0 * r(1)) * u;
                let p = spot(3, k, Some(t), size, 40.0 * u);
                b.draw(rect(
                    Rect::new(p.x - w / 2.0, p.y - w / 2.0, w, w),
                    w * r(2) / 2.0,
                    Fill::Solid(hue(r(3), 0.3 + 0.2 * r(4))),
                ));
            }
            if half == 1 {
                b.pop();
            }
        }
        b.pop();
    }
}

/// Three hundred rounded rectangles with linear gradients whose angles turn.
fn gradients(b: &mut SceneBuilder, ids: &[NodeId], t: f32, size: Size, u: f32) {
    for (i, node) in ids.iter().take(300).enumerate() {
        let r = |slot| unit(4, i as u64, slot);
        let w = (10.0 + 30.0 * r(1)) * u;
        let h = (10.0 + 30.0 * r(2)) * u;
        let p = spot(4, i as u64, None, size, 0.0);
        let angle = t * (0.5 + r(3)) + r(4) * std::f32::consts::TAU;
        let (dx, dy) = (angle.cos() * w / 2.0, angle.sin() * h / 2.0);
        let fill = Fill::Linear {
            start: Point::new(-dx, -dy),
            end: Point::new(dx, dy),
            stops: vec![
                (0.0, hue(r(5), 1.0)),
                (0.5, hue(r(5) + 0.33, 0.8)),
                (1.0, hue(r(5) + 0.66, 1.0)),
            ],
        };
        object(
            b,
            *node,
            Transform::translate(p.x, p.y),
            rect(Rect::new(-w / 2.0, -h / 2.0, w, h), 4.0 * u * r(6), fill),
        );
    }
}

/// Four hundred outlines, 0.5 to 6 units wide, with varied corner radii, moving.
fn strokes(b: &mut SceneBuilder, ids: &[NodeId], t: f32, size: Size, u: f32) {
    for (i, node) in ids.iter().take(400).enumerate() {
        let r = |slot| unit(5, i as u64, slot);
        let w = (8.0 + 30.0 * r(1)) * u;
        let h = (8.0 + 30.0 * r(2)) * u;
        let p = spot(5, i as u64, Some(t), size, 25.0 * u);
        object(
            b,
            *node,
            Transform::translate(p.x, p.y),
            DrawOp::Stroke {
                rect: Rect::new(-w / 2.0, -h / 2.0, w, h),
                radius: r(3) * w.min(h) / 2.0,
                width: (0.5 + 5.5 * r(4)) * u,
                color: hue(r(5), 0.7 + 0.3 * r(6)),
            },
        );
    }
}

/// Forty rotating, scaling, clipped groups, each holding eight shapes and a nested
/// group that turns the other way inside a smaller clip.
fn clip_transform(b: &mut SceneBuilder, ids: &[NodeId], t: f32, size: Size, u: f32) {
    for (i, node) in ids.iter().take(40).enumerate() {
        let r = |slot| unit(6, i as u64, slot);
        let p = spot(6, i as u64, None, size, 0.0);
        let s = 0.7 + 0.5 * (t * (0.5 + r(1)) + r(2) * 6.0).sin().abs();
        let half = 30.0 * u;
        b.push(Group {
            node: Some(*node),
            transform: Transform::rotate(t * (0.3 + r(3)))
                .then(Transform::scale(s, s))
                .then(Transform::translate(p.x, p.y)),
            clip: Some(Rect::new(-half, -half, 2.0 * half, 2.0 * half)),
            opacity: 1.0,
        });
        for k in 0..8u64 {
            let q = |slot| unit(7, i as u64 * 16 + k, slot);
            let w = (10.0 + 30.0 * q(1)) * u;
            b.draw(rect(
                Rect::new((q(2) - 0.5) * 80.0 * u, (q(3) - 0.5) * 80.0 * u, w, w * 0.6),
                q(4) * 8.0 * u,
                Fill::Solid(hue(q(5), 0.85)),
            ));
        }
        b.push(Group {
            node: None,
            transform: Transform::rotate(-2.0 * t),
            clip: Some(Rect::new(-half / 2.0, -half / 2.0, half, half)),
            opacity: 1.0,
        });
        for k in 0..4u64 {
            let q = |slot| unit(8, i as u64 * 16 + k, slot);
            b.draw(rect(
                Rect::new(-half, (q(1) - 0.5) * half, 2.0 * half, 6.0 * u),
                0.0,
                Fill::Solid(hue(q(2), 1.0)),
            ));
        }
        b.pop();
        b.pop();
    }
}

/// Sixty draws of the four test images, scaled and rotated.
fn images(b: &mut SceneBuilder, ids: &[NodeId], images: &[ImageId], t: f32, size: Size, u: f32) {
    for (i, node) in ids.iter().take(60).enumerate() {
        let r = |slot| unit(9, i as u64, slot);
        let w = (20.0 + 50.0 * r(1)) * u;
        let p = spot(9, i as u64, Some(t), size, 20.0 * u);
        let image = images[i % images.len()];
        object(
            b,
            *node,
            Transform::rotate(t * (r(2) - 0.5)).then(Transform::translate(p.x, p.y)),
            DrawOp::Image {
                rect: Rect::new(-w / 2.0, -w / 2.0, w, w * (0.6 + 0.4 * r(3))),
                image,
            },
        );
    }
}

/// Four generated images: a checkerboard, a gradient, rings and seeded noise, with
/// some see-through pixels.
pub fn test_images() -> Vec<Image> {
    let make = |n: u32, f: &dyn Fn(u32, u32) -> [u8; 4]| {
        let px = (0..n * n).flat_map(|i| f(i % n, i / n)).collect();
        Image::from_rgba8(n, n, px).expect("the size matches the pixels")
    };
    vec![
        make(64, &|x, y| {
            if (x / 8 + y / 8).is_multiple_of(2) {
                [20, 24, 40, 255]
            } else {
                [232, 180, 60, 255]
            }
        }),
        make(128, &|x, y| [(x * 2) as u8, (y * 2) as u8, 160, 255]),
        make(96, &|x, y| {
            let (dx, dy) = (x as f32 - 48.0, y as f32 - 48.0);
            let d = (dx * dx + dy * dy).sqrt();
            let on = ((d / 6.0) as u32).is_multiple_of(2);
            if d > 47.0 {
                [0, 0, 0, 0]
            } else if on {
                [46, 125, 118, 255]
            } else {
                [250, 246, 240, 200]
            }
        }),
        make(32, &|x, y| {
            let v = (mix(u64::from(x) << 8 | u64::from(y)) >> 56) as u8;
            [v, 255 - v, v / 2, 255]
        }),
    ]
}

/// A fingerprint of a scene's `Debug` output, for snapshot tests: how many numbers it
/// has, position-weighted sums of its decimal and its whole numbers with the matching
/// sums of their sizes (which set each tolerance), and a hash of the text with the
/// numbers taken out, which catches a change of structure, such as a group closed in
/// a different place, that leaves the numbers alone. Whole numbers from 2^31 up are
/// packed flags in vello_gpu's encoding: they're counted but not summed, so they don't
/// swamp the tolerance.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Fingerprint {
    pub count: usize,
    pub decimals: f64,
    pub decimal_size: f64,
    pub wholes: f64,
    pub whole_size: f64,
    pub shape: u64,
}

#[cfg(test)]
pub(crate) fn fingerprint(debug: &str) -> Fingerprint {
    let mut f = Fingerprint {
        count: 0,
        decimals: 0.0,
        decimal_size: 0.0,
        wholes: 0.0,
        whole_size: 0.0,
        shape: 0xcbf2_9ce4_8422_2325,
    };
    let mut hash = |byte: u8| f.shape = (f.shape ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    let bytes = debug.as_bytes();
    let (mut count, mut decimals, mut decimal_size, mut wholes, mut whole_size) =
        (0, 0.0, 0.0, 0.0, 0.0);
    let mut i = 0;
    while i < bytes.len() {
        let starts = bytes[i].is_ascii_digit()
            || (bytes[i] == b'-' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit));
        let in_word = i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if !starts || in_word {
            hash(bytes[i]);
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < bytes.len()
            && (bytes[j].is_ascii_digit()
                || bytes[j] == b'.'
                || bytes[j] == b'e'
                || (bytes[j] == b'-' && bytes[j - 1] == b'e'))
        {
            j += 1;
        }
        let text = &debug[i..j];
        if let Ok(v) = text.parse::<f64>() {
            hash(b'#');
            let w = 1.0 + (count % 89) as f64;
            if text.contains(['.', 'e']) {
                decimals += v * w;
                decimal_size += v.abs() * w;
            } else if v.abs() < 2_147_483_648.0 {
                wholes += v * w;
                whole_size += v.abs() * w;
            }
            count += 1;
        } else {
            text.bytes().for_each(&mut hash);
        }
        i = j;
    }
    Fingerprint {
        count,
        decimals,
        decimal_size,
        wholes,
        whole_size,
        ..f
    }
}

/// Checks `debug` against a recorded fingerprint: the same count of numbers, both sums
/// within 2e-7 of their size (about one f32 rounding step), and, when `shape` is given,
/// the same structure.
#[cfg(test)]
pub(crate) fn assert_fingerprint(
    what: &str,
    debug: &str,
    count: usize,
    decimals: f64,
    wholes: f64,
    shape: Option<u64>,
) {
    let f = fingerprint(debug);
    assert_eq!(f.count, count, "{what}: number count");
    let near = |got: f64, want: f64, size: f64| (got - want).abs() <= 2e-7 * size + 1e-6;
    assert!(
        near(f.decimals, decimals, f.decimal_size),
        "{what}: decimals {} != {decimals}",
        f.decimals
    );
    assert!(
        near(f.wholes, wholes, f.whole_size),
        "{what}: whole numbers {} != {wholes}",
        f.wholes
    );
    if let Some(shape) = shape {
        assert_eq!(f.shape, shape, "{what}: structure");
    }
}

#[cfg(test)]
mod tests {

    /// Each scene's recorded fingerprint at frame 0 on a 400 × 800 canvas and frame 97
    /// on a 411 × 880 one: name, frame, count, decimals, whole numbers, structure. A
    /// scene that changes on purpose is re-recorded with
    /// `cargo test -p tessryn-spike --lib record_fingerprints -- --ignored --nocapture`.
    const FINGERPRINTS: &[(&str, u64, usize, f64, f64, u64)] = &[
        (
            "shapes-500",
            0,
            9020,
            14102668.972130148,
            5632895.0,
            0x2037c92f09f4daa,
        ),
        (
            "shapes-500",
            97,
            9020,
            15116438.644947413,
            5632895.0,
            0x2037c92f09f4daa,
        ),
        (
            "shapes-2000",
            0,
            36020,
            56026977.07641849,
            89900674.0,
            0x68fbedd0e4801dea,
        ),
        (
            "shapes-2000",
            97,
            36020,
            60220206.179127015,
            89900674.0,
            0x68fbedd0e4801dea,
        ),
        (
            "shapes-5000",
            0,
            90020,
            139888064.10201102,
            562312604.0,
            0xc25018f041a4856a,
        ),
        (
            "shapes-5000",
            97,
            90020,
            150385743.4551597,
            562312604.0,
            0xc25018f041a4856a,
        ),
        (
            "transparency",
            0,
            4448,
            14226957.358753553,
            4001.0,
            0xc7e957cee61e5382,
        ),
        (
            "transparency",
            97,
            4448,
            15273935.991530873,
            4001.0,
            0xc7e957cee61e5382,
        ),
        (
            "gradients",
            0,
            9920,
            8637989.443362087,
            2026080.0,
            0x9c78110535e84a2,
        ),
        (
            "gradients",
            97,
            9920,
            9260720.336479533,
            2026080.0,
            0x9c78110535e84a2,
        ),
        (
            "strokes",
            0,
            7620,
            11330652.292439952,
            3613867.0,
            0xe64589263018570a,
        ),
        (
            "strokes",
            97,
            7620,
            12181536.451790266,
            3613867.0,
            0xe64589263018570a,
        ),
        (
            "clip-transform",
            0,
            5300,
            2050725.766023628,
            35169.0,
            0x25c6dbafe53c9bea,
        ),
        (
            "clip-transform",
            97,
            5300,
            2146265.543927849,
            35169.0,
            0x25c6dbafe53c9bea,
        ),
        (
            "images",
            0,
            920,
            1926383.6256786587,
            90669.0,
            0x101a09b6ef9160d2,
        ),
        (
            "images",
            97,
            920,
            2067795.6391350063,
            90669.0,
            0x101a09b6ef9160d2,
        ),
        (
            "change-two-objects",
            0,
            27020,
            41564845.49848524,
            50830852.0,
            0xebd41d695e6c402a,
        ),
        (
            "change-two-objects",
            97,
            27020,
            44636290.99132725,
            50830852.0,
            0xebd41d695e6c402a,
        ),
        (
            "change-full-screen",
            0,
            27020,
            41564839.79083575,
            50830852.0,
            0xebd41d695e6c402a,
        ),
        (
            "change-full-screen",
            97,
            27020,
            44636331.173570506,
            50830852.0,
            0xebd41d695e6c402a,
        ),
        (
            "change-everything",
            0,
            27020,
            41676827.66221747,
            50830852.0,
            0xebd41d695e6c402a,
        ),
        (
            "change-everything",
            97,
            27020,
            44556052.27460969,
            50830852.0,
            0xebd41d695e6c402a,
        ),
    ];

    #[test]
    fn scenes_match_their_recorded_fingerprints() {
        let suite = Suite::new();
        let mut checked = 0;
        for stress in Stress::SUITE {
            for (frame, size) in [(0, SIZE), (97, Size::new(411.0, 880.0))] {
                let Some(scene) = suite.scene(stress, frame, size) else {
                    continue;
                };
                let &(_, _, count, decimals, wholes, shape) = FINGERPRINTS
                    .iter()
                    .find(|f| f.0 == stress.name() && f.1 == frame)
                    .expect("every scene has a recorded fingerprint");
                assert_fingerprint(
                    &format!("{} frame {frame}", stress.name()),
                    &format!("{scene:?}"),
                    count,
                    decimals,
                    wholes,
                    Some(shape),
                );
                checked += 1;
            }
        }
        assert_eq!(checked, FINGERPRINTS.len());
    }

    #[test]
    fn fingerprints_split_numbers_and_hash_the_rest() {
        let f = fingerprint("Rect { x: 1.5, y: -2 } id7 NodeId(3) 1e-2 2147483648");
        assert_eq!(f.count, 5);
        assert_eq!((f.decimals, f.decimal_size), (1.5 + 0.04, 1.5 + 0.04));
        assert_eq!(
            (f.wholes, f.whole_size),
            (-4.0 + 9.0, 4.0 + 9.0),
            "2^31 and up is counted, not summed"
        );
        assert_eq!(
            fingerprint("a 1 b").shape,
            fingerprint("a 2 b").shape,
            "numbers don't change the structure"
        );
        assert_ne!(
            fingerprint("Push 1 Pop").shape,
            fingerprint("Pop 1 Push").shape
        );
        assert_eq!(fingerprint("no numbers_9 here").count, 0);
        let ok = fingerprint("a 1.0 b 2");
        assert_fingerprint("same", "a 1.0 b 2", 2, 1.0, 4.0, Some(ok.shape));
        for (what, text) in [
            ("moved", "a 1.1 b 2"),
            ("whole", "a 1.0 b 3"),
            ("extra", "a 1.0 b 2 c 0"),
            ("shape", "a 1.0 c 2"),
        ] {
            let r = std::panic::catch_unwind(|| {
                assert_fingerprint(what, text, 2, 1.0, 4.0, Some(ok.shape))
            });
            assert!(r.is_err(), "{what} fails");
        }
    }

    #[test]
    #[ignore = "prints fingerprints to record"]
    fn record_fingerprints() {
        let suite = Suite::new();
        for stress in Stress::SUITE {
            for (frame, size) in [(0, SIZE), (97, Size::new(411.0, 880.0))] {
                if let Some(scene) = suite.scene(stress, frame, size) {
                    let f = fingerprint(&format!("{scene:?}"));
                    println!(
                        "FP (\"{}\", {frame}, {}, {:?}, {:?}, {:#x}),",
                        stress.name(),
                        f.count,
                        f.decimals,
                        f.wholes,
                        f.shape
                    );
                }
            }
        }
        for (frame, w, h, scale) in [(0, 400, 800, 1.0), (97, 1080, 2310, 2.625)] {
            let f = fingerprint(&format!("{:?}", crate::extras::scene(frame, w, h, scale)));
            println!(
                "FPX ({frame}, {w}, {h}, {scale:?}, {}, {:?}, {:?}),",
                f.count, f.decimals, f.wholes
            );
        }
    }

    use super::*;
    use tessryn_scene::{Command, Damage};

    const SIZE: Size = Size::new(400.0, 800.0);

    #[test]
    fn the_suite_has_every_scene_once_with_extras_last() {
        let names: Vec<&str> = Stress::SUITE.iter().map(|s| s.name()).collect();
        assert_eq!(
            names,
            [
                "shapes-500",
                "shapes-2000",
                "shapes-5000",
                "transparency",
                "gradients",
                "strokes",
                "clip-transform",
                "images",
                "change-two-objects",
                "change-full-screen",
                "change-everything",
                "vello-gpu-extras"
            ]
        );
        assert!(Stress::SUITE[..11].iter().all(|s| s.in_scene_format()));
        assert!(!Stress::Extras.in_scene_format());
        assert_eq!(Stress::Shapes(7).name(), "shapes");
    }

    #[test]
    fn scenes_play_in_turn_for_three_seconds() {
        assert_eq!(scene_at(0.0, 3), Some(0));
        assert_eq!(scene_at(2.99, 3), Some(0));
        assert_eq!(scene_at(3.0, 3), Some(1));
        assert_eq!(scene_at(8.99, 3), Some(2));
        assert_eq!(scene_at(9.0, 3), None);
        assert_eq!(scene_at(-1.0, 3), Some(0));
        assert_eq!(scene_at(f64::NAN, 3), Some(0));
        assert_eq!(scene_at(1.0, 0), None);
    }

    #[test]
    fn dropped_frames_are_over_one_and_a_half_intervals() {
        // 60 Hz: 25 ms is the edge.
        assert_eq!(dropped(&[16.7, 25.0, 25.1, 33.4], 60.0), 2);
        // 120 Hz: 12.5 ms is the edge.
        assert_eq!(dropped(&[8.3, 12.5, 12.6], 120.0), 1);
        assert_eq!(dropped(&[25.1], 0.0), 1, "unknown refresh counts as 60 Hz");
        assert_eq!(dropped(&[25.1], -5.0), 1);
        assert_eq!(dropped(&[], 60.0), 0);
    }

    #[test]
    fn units_are_seeded_and_in_range() {
        assert_eq!(unit(1, 2, 3), unit(1, 2, 3));
        assert_ne!(unit(1, 2, 3), unit(1, 2, 4));
        assert_ne!(unit(1, 2, 3), unit(2, 2, 3));
        assert_ne!(unit(1, 2, 3), unit(1, 3, 3));
        for i in 0..1000 {
            let v = unit(7, i, 1);
            assert!((0.0..1.0).contains(&v), "{v}");
        }
        let mean = (0..10_000).map(|i| unit(9, i, 2)).sum::<f32>() / 10_000.0;
        assert!((mean - 0.5).abs() < 0.02, "{mean}");
    }

    #[test]
    fn hues_cover_the_wheel() {
        let rgb = |h: f32| {
            let c = hue(h, 0.5);
            ([c.r, c.g, c.b], c.a)
        };
        assert_eq!(rgb(0.0), ([1.0, 0.0, 0.0], 0.5));
        assert_eq!(rgb(1.0 / 3.0).0, [0.0, 1.0, 0.0]);
        assert_eq!(rgb(2.0 / 3.0).0, [0.0, 0.0, 1.0]);
        assert_eq!(rgb(0.5).0, [0.0, 1.0, 1.0]);
        assert_eq!(rgb(1.0).0, rgb(0.0).0);
        assert_eq!(rgb(1.0 / 6.0).0, [1.0, 1.0, 0.0]);
    }

    #[test]
    fn backgrounds_stay_dark_and_turn() {
        let a = background(Some(0));
        let b = background(Some(40));
        assert_ne!(a, b);
        for c in [a, b, background(None)] {
            // 0.15 + 0.2 * 1.0 rounds a hair above 0.35 in f32.
            assert!(c.r <= 0.351 && c.g <= 0.351 && c.b <= 0.351 && c.a == 1.0);
        }
        assert_eq!(background(None), Color::rgb8(24, 26, 34));
        let near = |x: f32, y: f32| (x - y).abs() < 1e-6;
        assert!(near(a.r, 0.35) && near(a.g, 0.15) && near(a.b, 0.15));
    }

    fn draws(scene: &Scene) -> usize {
        scene
            .commands()
            .iter()
            .filter(|c| matches!(c, Command::Draw(_)))
            .count()
    }

    #[test]
    fn boundaries_are_exact() {
        // The last scene ends exactly at count × SCENE_SECONDS.
        assert_eq!(scene_at(2.0 * SCENE_SECONDS, 2), None);
        assert_eq!(scene_at(0.5, 2), Some(0));
        // At exactly one full pass, the position wraps and the first pass is over.
        let playback = Playback::new(vec![Stress::Shapes(500), Stress::Strokes]);
        let end = playback.at(playback.duration_s()).unwrap();
        assert_eq!((end.index, end.frame, end.first_pass), (0, 0, false));
        // A zero-sized window or a damage box clipped to nothing redraws nothing.
        assert_eq!(damage_box(Damage::Full, 1.0, (0, 5)), None);
        assert_eq!(damage_box(Damage::Full, 1.0, (5, 0)), None);
        let outside = Damage::Area(Rect::new(500.0, 10.0, 20.0, 20.0));
        assert_eq!(damage_box(outside, 1.0, (100, 100)), None);
        let below = Damage::Area(Rect::new(10.0, 500.0, 20.0, 20.0));
        assert_eq!(damage_box(below, 1.0, (100, 100)), None);
        // An empty image isn't written, even though its byte count matches.
        assert_eq!(bmp(0, 0, &[]), None);
        assert_eq!(bmp(0, 3, &[]), None);
    }

    #[test]
    fn change_two_objects_turns_objects_7_and_8_through_hues() {
        let suite = Suite::new();
        let colours = |frame| -> Vec<Color> {
            let scene = suite.scene(Stress::ChangeOne, frame, SIZE).unwrap();
            scene
                .commands()
                .iter()
                .filter_map(|c| match c {
                    Command::Draw(DrawOp::Rect {
                        fill: Fill::Solid(c),
                        ..
                    }) => Some(*c),
                    _ => None,
                })
                .skip(1)
                .collect()
        };
        for frame in [0, 7, 45] {
            let c = colours(frame);
            let f = frame as f32 / 30.0;
            assert_eq!(c[7], hue(f + 3.5, 1.0), "frame {frame}");
            assert_eq!(c[8], hue(f + 4.0, 1.0), "frame {frame}");
            assert_eq!(c[6], colours(frame + 1)[6], "the others stay still");
        }
    }

    #[test]
    fn the_animated_background_stays_dark_and_changes() {
        let mut seen = std::collections::HashSet::new();
        for f in 0..240 {
            let c = background(Some(f));
            for v in [c.r, c.g, c.b] {
                assert!((0.15..=0.35 + 1e-6).contains(&v), "frame {f}: {v}");
            }
            assert_eq!(c.a, 1.0);
            seen.insert([c.r, c.g, c.b].map(f32::to_bits));
        }
        assert!(seen.len() > 100, "the colour moves every frame");
        assert_eq!(background(None), Color::rgb8(24, 26, 34));
    }

    #[test]
    fn each_scene_draws_what_it_says() {
        let suite = Suite::new();
        let count = |s| draws(&suite.scene(s, 5, SIZE).unwrap());
        assert_eq!(count(Stress::Shapes(500)), 501);
        assert_eq!(count(Stress::Shapes(5000)), 5001);
        assert_eq!(count(Stress::Transparency), 1 + 6 * 80);
        assert_eq!(count(Stress::Gradients), 301);
        assert_eq!(count(Stress::Strokes), 401);
        assert_eq!(count(Stress::ClipTransform), 1 + 40 * 12);
        assert_eq!(count(Stress::Images), 61);
        for s in [Stress::ChangeOne, Stress::ChangeFull, Stress::ChangeAll] {
            assert_eq!(count(s), 1501);
        }
        assert!(suite.scene(Stress::Extras, 0, SIZE).is_none());
        let images = suite.scene(Stress::Images, 0, SIZE).unwrap().images();
        assert_eq!(images.len(), 4);
        assert!(suite.images().get(images[0]).is_some());
    }

    #[test]
    fn the_kinds_of_drawing_match_the_scene() {
        let suite = Suite::new();
        let ops = |s| {
            suite
                .scene(s, 3, SIZE)
                .unwrap()
                .commands()
                .iter()
                .filter_map(|c| match c {
                    Command::Draw(op) => Some(op.clone()),
                    _ => None,
                })
                .skip(1)
                .collect::<Vec<_>>()
        };
        assert!(
            ops(Stress::Gradients)
                .iter()
                .all(|o| matches!(o, DrawOp::Rect { fill: Fill::Linear { stops, .. }, .. } if stops.len() == 3))
        );
        assert!(
            ops(Stress::Strokes)
                .iter()
                .all(|o| matches!(o, DrawOp::Stroke { .. }))
        );
        assert!(
            ops(Stress::Images)
                .iter()
                .all(|o| matches!(o, DrawOp::Image { .. }))
        );
        let shapes = ops(Stress::Shapes(500));
        let circles = shapes
            .iter()
            .filter(|o| matches!(o, DrawOp::Rect { rect, radius, .. } if (*radius - rect.size.width / 2.0).abs() < 1e-4 && rect.size.width == rect.size.height))
            .count();
        assert!((150..=250).contains(&circles), "{circles} circles");
        let groups = |s| {
            suite
                .scene(s, 3, SIZE)
                .unwrap()
                .commands()
                .iter()
                .filter_map(|c| match c {
                    Command::Push(g) => Some(g.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let t = groups(Stress::Transparency);
        assert_eq!(t.iter().filter(|g| g.opacity == 0.7).count(), 6);
        assert_eq!(t.iter().filter(|g| g.opacity == 0.6).count(), 6);
        let c = groups(Stress::ClipTransform);
        assert_eq!(c.iter().filter(|g| g.clip.is_some()).count(), 80);
    }

    #[test]
    fn scenes_are_the_same_every_time_and_animate() {
        let a = Suite::new();
        let b = Suite::new();
        for s in Stress::SUITE.into_iter().filter(|s| s.in_scene_format()) {
            let f10 = a.scene(s, 10, SIZE).unwrap();
            assert_eq!(f10, b.scene(s, 10, SIZE).unwrap(), "{}", s.name());
            let f11 = a.scene(s, 11, SIZE).unwrap();
            assert_ne!(f10, f11, "{} should change between frames", s.name());
        }
    }

    #[test]
    fn the_change_scenes_damage_what_they_change() {
        let suite = Suite::new();
        let area = |s| {
            let (a, b) = (
                suite.scene(s, 20, SIZE).unwrap(),
                suite.scene(s, 21, SIZE).unwrap(),
            );
            match Scene::damage(&a, &b) {
                Damage::Area(r) => r.size.width * r.size.height,
                Damage::Full => f32::INFINITY,
                Damage::None => 0.0,
            }
        };
        let screen = SIZE.width * SIZE.height;
        let two = area(Stress::ChangeOne);
        assert!(two > 0.0 && two < screen * 0.2, "{two}");
        assert!(area(Stress::ChangeFull) >= screen, "full screen");
        assert!(area(Stress::ChangeAll) >= screen * 0.9);
    }

    fn pos(index: usize, frame: u64) -> Position {
        Position {
            index,
            frame,
            first_pass: true,
        }
    }

    #[test]
    fn playback_steps_through_scenes_then_loops_unmeasured() {
        let p = Playback::new(vec![Stress::Shapes(500), Stress::Strokes]);
        assert_eq!(p.duration_s(), 6.0);
        assert_eq!(p.at(0.0), Some(pos(0, 0)));
        assert_eq!(p.at(1.0), Some(pos(0, 60)));
        assert_eq!(p.at(3.5), Some(pos(1, 30)));
        assert_eq!(
            p.at(6.5),
            Some(Position {
                index: 0,
                frame: 30,
                first_pass: false
            })
        );
        assert_eq!(p.at(-2.0), Some(pos(0, 0)));
        assert_eq!(p.at(f64::NAN), Some(pos(0, 0)));
        assert!(!p.completed(5.9) && p.completed(6.0));
        assert_eq!(Playback::new(vec![]).at(1.0), None);
        assert_eq!(p.scenes(), [Stress::Shapes(500), Stress::Strokes]);
    }

    #[test]
    fn playback_records_only_the_first_pass_with_clean_scene_starts() {
        let mut p = Playback::new(vec![Stress::Shapes(500), Stress::Strokes]);
        p.record(pos(0, 0), Some(99.0), 1.0, 1.0);
        p.record(pos(0, 1), Some(16.0), 2.0, 0.5);
        p.record(pos(1, 0), Some(50.0), 3.0, 1.0);
        p.record(pos(1, 1), Some(17.0), 4.0, 1.0);
        p.interrupt();
        p.record(pos(1, 2), Some(500.0), 5.0, 1.0);
        let late = Position {
            index: 0,
            frame: 0,
            first_pass: false,
        };
        p.record(late, Some(16.0), 9.0, 1.0);
        let a = p.stats(0);
        assert_eq!(a.times.frames(), 2);
        assert_eq!(a.times.intervals(), [16.0]);
        assert_eq!(a.work_ms, [1.0, 2.0]);
        assert_eq!(a.redrawn, [1.0, 0.5]);
        let b = p.stats(1);
        assert_eq!(b.times.frames(), 3);
        assert_eq!(
            b.times.intervals(),
            [17.0],
            "no interval across scenes or a pause"
        );
        p.record(pos(0, 3), Some(16.0), 1.0, 1.0);
        assert_eq!(
            p.stats(0).times.intervals(),
            [16.0],
            "the late frame reset the scene"
        );
        p.record(pos(0, 4), Some(2001.0), 1.0, 1.0);
        p.record(pos(0, 5), Some(2001.1), 1.0, 1.0);
        assert_eq!(
            p.stats(0).times.intervals(),
            [16.0, 2001.0],
            "a pause isn't a frame time"
        );
        assert_eq!(p.stats(0).pauses, 1);
        p.record(pos(0, 6), Some(2500.0), 2400.0, 1.0);
        assert_eq!(
            p.stats(0).times.intervals(),
            [16.0, 2001.0, 2500.0],
            "a slow frame is a frame time, not a pause"
        );
        assert_eq!(p.stats(0).pauses, 1);
    }

    #[test]
    fn only_idle_time_makes_a_pause() {
        assert!(!is_pause(2000.0, 0.0), "exactly the limit isn't a pause");
        assert!(is_pause(2000.5, 0.0));
        assert!(!is_pause(5000.0, 3000.0), "slow drawing isn't a pause");
        assert!(is_pause(5000.0, 2999.0));
        assert!(is_pause(2500.0, -100.0), "negative work counts as none");
    }

    #[test]
    fn reports_cover_the_whole_suite() {
        let mut p = Playback::new(vec![Stress::Shapes(500)]);
        p.record(pos(0, 0), None, 2.0, 1.0);
        p.record(pos(0, 1), Some(30.0), 4.0, 0.5);
        let mut checks = vec![SceneChecks::default(); Stress::SUITE.len()];
        checks[0].errors.push("x".into());
        let r = p.reports(60.0, &checks);
        assert_eq!(r.len(), Stress::SUITE.len());
        assert_eq!(r[0].name, "shapes-500");
        assert!(r[0].available);
        assert_eq!(r[0].frames.frames, 2);
        assert_eq!(r[0].fps, Some(2.0 / SCENE_SECONDS));
        assert_eq!(r[0].dropped, 1);
        assert_eq!(r[0].work.p50_ms, Some(2.0));
        assert_eq!(r[0].redrawn, Some(0.75));
        assert_eq!(r[0].errors, ["x"]);
        assert_eq!(r[0].pauses, 0);
        assert!(!r[1].available && r[1].fps.is_none() && r[1].redrawn.is_none());
        assert_eq!(r[11].name, "vello-gpu-extras");
        assert_eq!(p.reports(60.0, &[]).len(), 12, "missing checks are empty");
    }

    #[test]
    fn logical_sizes_round_back_to_the_window() {
        for (w, h, scale) in [
            (1080, 2424, 2.625),
            (1206, 2622, 3.0),
            (1600, 1200, 2.0),
            (801, 599, 1.0),
            (1, 1, 3.0),
        ] {
            let size = logical_size(w, h, scale);
            let px = |v: f32| (v * scale as f32).ceil() as u32;
            assert_eq!(
                (px(size.width), px(size.height)),
                (w, h),
                "{w}x{h} at {scale}"
            );
        }
        assert_eq!(logical_size(100, 50, 0.0), logical_size(100, 50, 1.0));
        assert_eq!(logical_size(100, 50, f64::NAN), logical_size(100, 50, 1.0));
        assert_eq!(logical_size(0, 0, 2.0), Size::new(0.0, 0.0));
    }

    #[test]
    fn damage_boxes_round_out_and_clip() {
        let size = (100, 50);
        assert_eq!(damage_box(Damage::None, 2.0, size), None);
        assert_eq!(damage_box(Damage::Full, 2.0, size), Some((0, 0, 100, 50)));
        assert_eq!(damage_box(Damage::Full, 2.0, (0, 5)), None);
        let area = |x, y, w, h| Damage::Area(Rect::new(x, y, w, h));
        assert_eq!(
            damage_box(area(10.0, 5.0, 4.0, 2.0), 2.0, size),
            Some((19, 9, 10, 6))
        );
        assert_eq!(
            damage_box(area(10.2, 5.0, 4.0, 2.0), 1.0, size),
            Some((9, 4, 7, 4))
        );
        assert_eq!(
            damage_box(area(-5.0, -5.0, 200.0, 200.0), 1.0, size),
            Some((0, 0, 100, 50))
        );
        assert_eq!(damage_box(area(200.0, 0.0, 5.0, 5.0), 1.0, size), None);
    }

    #[test]
    fn bmps_are_top_down_bgra() {
        let px = [1, 2, 3, 4, 5, 6, 7, 8];
        let b = bmp(2, 1, &px).unwrap();
        assert_eq!(&b[..2], b"BM");
        assert_eq!(u32::from_le_bytes(b[2..6].try_into().unwrap()), 62);
        assert_eq!(u32::from_le_bytes(b[10..14].try_into().unwrap()), 54);
        assert_eq!(u32::from_le_bytes(b[14..18].try_into().unwrap()), 40);
        assert_eq!(i32::from_le_bytes(b[18..22].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(b[22..26].try_into().unwrap()), -1);
        assert_eq!(u16::from_le_bytes(b[26..28].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(b[28..30].try_into().unwrap()), 32);
        assert!(b[30..54].iter().all(|v| *v == 0));
        assert_eq!(&b[54..], [3, 2, 1, 4, 7, 6, 5, 8]);
        assert_eq!(bmp(2, 2, &px), None);
        assert_eq!(bmp(0, 0, &[]), None);
    }

    #[test]
    fn test_images_have_their_patterns() {
        let imgs = test_images();
        assert_eq!(
            imgs.iter()
                .map(|i| (i.width(), i.height()))
                .collect::<Vec<_>>(),
            [(64, 64), (128, 128), (96, 96), (32, 32)]
        );
        assert_eq!(imgs[0].pixel(0, 0), [20, 24, 40, 255]);
        assert_eq!(imgs[0].pixel(8, 0), [232, 180, 60, 255]);
        assert_eq!(imgs[0].pixel(8, 8), [20, 24, 40, 255]);
        assert_eq!(imgs[1].pixel(10, 20), [20, 40, 160, 255]);
        assert_eq!(imgs[2].pixel(0, 0), [0, 0, 0, 0]);
        assert_eq!(imgs[2].pixel(48, 48), [46, 125, 118, 255]);
        assert_eq!(imgs[2].pixel(48, 55), [250, 246, 240, 200]);
        let n = imgs[3].pixel(3, 4);
        assert_eq!(n[1], 255 - n[0]);
        assert_eq!(n[2], n[0] / 2);
    }

    #[test]
    fn shapes_stay_on_screen_and_scale_with_it() {
        let suite = Suite::new();
        let big = suite
            .scene(Stress::Shapes(500), 0, Size::new(800.0, 1600.0))
            .unwrap();
        let small = suite.scene(Stress::Shapes(500), 0, SIZE).unwrap();
        let first_width = |s: &Scene| {
            s.commands()
                .iter()
                .filter_map(|c| match c {
                    Command::Draw(DrawOp::Rect { rect, .. }) => Some(rect.size.width),
                    _ => None,
                })
                .nth(1)
                .unwrap()
        };
        assert!((first_width(&big) / first_width(&small) - 2.0).abs() < 1e-4);
        for c in small.commands() {
            if let Command::Push(g) = c {
                let (x, y) = (g.transform.m[4], g.transform.m[5]);
                assert!((-60.0..=460.0).contains(&x) && (-60.0..=860.0).contains(&y));
            }
        }
    }
}
