use std::fmt;

use tessryn_types::{ImageId, Point, Rect, Transform};

use crate::draw::{DrawOp, Fill};
use crate::image::ImageStore;
use crate::scene::{Command, Damage, Scene};

/// Samples per pixel edge. Coverage is the share of a 4x4 grid of points inside the shape.
const GRID: u32 = 4;

/// Premultiplied RGBA pixels in `0..=1`, row by row.
#[derive(Clone, PartialEq)]
pub struct Pixmap {
    width: u32,
    height: u32,
    data: Vec<[f32; 4]>,
}

impl fmt::Debug for Pixmap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Pixmap({}x{})\n{}",
            self.width,
            self.height,
            self.ascii()
        )
    }
}

impl Pixmap {
    /// A transparent pixmap.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            data: vec![[0.0; 4]; (width * height) as usize],
        }
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Premultiplied RGBA at a pixel.
    pub fn pixel(&self, x: u32, y: u32) -> [f32; 4] {
        self.data[(y * self.width + x) as usize]
    }

    /// Straight-alpha RGBA8 at a pixel.
    pub fn rgba8(&self, x: u32, y: u32) -> [u8; 4] {
        let [r, g, b, a] = self.pixel(x, y);
        let un = |v: f32| {
            if a > 0.0 {
                (v / a * 255.0).round().clamp(0.0, 255.0) as u8
            } else {
                0
            }
        };
        [un(r), un(g), un(b), (a * 255.0).round() as u8]
    }

    /// The largest difference in any channel of any pixel, or `None` if the sizes differ.
    /// Snapshot tests compare against this with a stated tolerance.
    pub fn max_difference(&self, other: &Pixmap) -> Option<f32> {
        if (self.width, self.height) != (other.width, other.height) {
            return None;
        }
        Some(
            self.data
                .iter()
                .zip(&other.data)
                .flat_map(|(a, b)| (0..4).map(move |i| (a[i] - b[i]).abs()))
                .fold(0.0, f32::max),
        )
    }

    /// Alpha as text, one character per pixel: `.` empty, `-` under half, `+` over half,
    /// `#` opaque. Used for readable golden snapshots.
    pub fn ascii(&self) -> String {
        let mut out = String::new();
        for y in 0..self.height {
            for x in 0..self.width {
                let a = self.pixel(x, y)[3];
                out.push(match a {
                    a if a <= 0.0 => '.',
                    a if a < 0.5 => '-',
                    a if a < 1.0 => '+',
                    _ => '#',
                });
            }
            out.push('\n');
        }
        out
    }
}

/// Why a scene couldn't be drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    /// The scene names an image that was removed. Nothing was drawn.
    StaleImage(ImageId),
    /// The target pixmap doesn't match the scene's size at this scale.
    TargetSize {
        /// Size the scene needs.
        expected: (u32, u32),
        /// Size of the target.
        actual: (u32, u32),
    },
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderError::StaleImage(id) => {
                write!(f, "render.stale-resource: image {id} was removed")
            }
            RenderError::TargetSize { expected, actual } => {
                write!(
                    f,
                    "render.target-size: scene needs {expected:?} pixels, target is {actual:?}"
                )
            }
        }
    }
}

impl std::error::Error for RenderError {}

/// A slow, simple CPU renderer that defines what a scene should look like. GPU backends
/// are compared against it with documented tolerances (PRD §8.1–8.3, gate M4).
///
/// - Coverage anti-aliasing from a 4x4 sample grid per pixel.
/// - Source-over blending of premultiplied colours, in sRGB-encoded values.
/// - Groups with opacity below 1 draw into an offscreen layer, which is faded once.
/// - Clips are exact through any transform; images use nearest-pixel sampling.
#[derive(Debug, Clone, Copy)]
pub struct ReferenceRenderer {
    scale: f32,
}

impl Default for ReferenceRenderer {
    fn default() -> Self {
        Self { scale: 1.0 }
    }
}

struct State {
    to_device: Transform,
    inverse: Option<Transform>,
    clips: Vec<(Transform, Rect)>,
    /// Pixel box draws can touch: the region, narrowed by clips.
    cull: PixelBox,
    layer: Option<(usize, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PixelBox {
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
}

impl PixelBox {
    fn around(r: Rect, width: u32, height: u32) -> Self {
        let clamp = |v: f32, max: u32| {
            if v.is_finite() {
                v.clamp(0.0, max as f32) as u32
            } else if v > 0.0 {
                max
            } else {
                0
            }
        };
        Self {
            x0: clamp(r.origin.x.floor(), width),
            y0: clamp(r.origin.y.floor(), height),
            x1: clamp(r.max_x().ceil(), width),
            y1: clamp(r.max_y().ceil(), height),
        }
    }

    fn intersect(self, o: PixelBox) -> Self {
        let b = Self {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        };
        if b.x0 >= b.x1 || b.y0 >= b.y1 {
            Self {
                x0: 0,
                y0: 0,
                x1: 0,
                y1: 0,
            }
        } else {
            b
        }
    }
}

fn in_rounded(p: Point, rect: Rect, radius: f32) -> bool {
    if rect.is_empty() {
        return false;
    }
    let (hw, hh) = (rect.size.width / 2.0, rect.size.height / 2.0);
    let (dx, dy) = (
        (p.x - rect.origin.x - hw).abs(),
        (p.y - rect.origin.y - hh).abs(),
    );
    if dx > hw || dy > hh {
        return false;
    }
    let r = radius.min(hw).min(hh).max(0.0);
    let (qx, qy) = (dx - (hw - r), dy - (hh - r));
    qx <= 0.0 || qy <= 0.0 || qx * qx + qy * qy <= r * r
}

fn covers(op: &DrawOp, p: Point) -> bool {
    match op {
        DrawOp::Rect { rect, radius, .. } => in_rounded(p, *rect, *radius),
        DrawOp::Image { rect, .. } => in_rounded(p, *rect, 0.0),
        DrawOp::Stroke {
            rect,
            radius,
            width,
            ..
        } => {
            let half = width / 2.0;
            in_rounded(p, rect.inflate(half), radius + half)
                && !in_rounded(p, rect.inflate(-half), (radius - half).max(0.0))
        }
    }
}

fn over(dst: &mut [f32; 4], src: [f32; 4]) {
    let k = 1.0 - src[3];
    for i in 0..4 {
        dst[i] = src[i] + dst[i] * k;
    }
}

impl ReferenceRenderer {
    /// A renderer with this many device pixels per logical unit.
    pub fn new(scale: f32) -> Self {
        Self {
            scale: if scale.is_finite() && scale > 0.0 {
                scale
            } else {
                1.0
            },
        }
    }

    /// The pixel size of a scene at this scale.
    pub fn target_size(&self, scene: &Scene) -> (u32, u32) {
        let px = |v: f32| (v * self.scale).ceil().max(0.0) as u32;
        (px(scene.size().width), px(scene.size().height))
    }

    /// Draws the whole scene into a new pixmap.
    pub fn render(&self, scene: &Scene, images: &ImageStore) -> Result<Pixmap, RenderError> {
        let (w, h) = self.target_size(scene);
        let mut target = Pixmap::new(w, h);
        self.render_damage(scene, images, &mut target, Damage::Full)?;
        Ok(target)
    }

    /// Redraws only the damaged part of `target`, which must hold the previous frame.
    /// Pixels outside the damage are left alone. Drawing nothing for [`Damage::None`].
    pub fn render_damage(
        &self,
        scene: &Scene,
        images: &ImageStore,
        target: &mut Pixmap,
        damage: Damage,
    ) -> Result<(), RenderError> {
        let expected = self.target_size(scene);
        if expected != (target.width, target.height) {
            return Err(RenderError::TargetSize {
                expected,
                actual: (target.width, target.height),
            });
        }
        if let Some(id) = scene.stale_image(images) {
            return Err(RenderError::StaleImage(id));
        }
        let (w, h) = expected;
        let region = match damage {
            Damage::None => return Ok(()),
            Damage::Full => PixelBox {
                x0: 0,
                y0: 0,
                x1: w,
                y1: h,
            },
            Damage::Area(r) => {
                let s = self.scale;
                PixelBox::around(
                    Rect::new(
                        r.origin.x * s,
                        r.origin.y * s,
                        r.size.width * s,
                        r.size.height * s,
                    ),
                    w,
                    h,
                )
            }
        };
        for y in region.y0..region.y1 {
            for x in region.x0..region.x1 {
                target.data[(y * w + x) as usize] = [0.0; 4];
            }
        }
        let to_device = Transform::scale(self.scale, self.scale);
        let mut layers: Vec<Pixmap> = Vec::new();
        let mut stack = vec![State {
            to_device,
            inverse: to_device.inverse(),
            clips: Vec::new(),
            cull: region,
            layer: None,
        }];
        for command in scene.commands() {
            match command {
                Command::Push(g) => {
                    let parent = stack.last().expect("root state");
                    let to_device = g.transform.then(parent.to_device);
                    let inverse = to_device.inverse();
                    let mut clips = parent.clips.clone();
                    let mut cull = parent.cull;
                    if let Some(clip) = g.clip {
                        match inverse {
                            Some(inv) => clips.push((inv, clip)),
                            None => {
                                cull = PixelBox {
                                    x0: 0,
                                    y0: 0,
                                    x1: 0,
                                    y1: 0,
                                }
                            }
                        }
                        let device = Rect::bounding(&clip.corners().map(|p| to_device.apply(p)));
                        cull = cull.intersect(PixelBox::around(device, w, h));
                    }
                    let layer = if g.opacity < 1.0 {
                        layers.push(Pixmap::new(w, h));
                        Some((layers.len() - 1, g.opacity))
                    } else {
                        parent.layer.map(|(i, _)| (i, 1.0))
                    };
                    // `layer` names where draws go; only the group that created a layer
                    // composites it, recorded by the opacity below 1.
                    stack.push(State {
                        to_device,
                        inverse,
                        clips,
                        cull,
                        layer,
                    });
                }
                Command::Pop => {
                    let Some(state) = stack.pop() else { continue };
                    if let Some((index, opacity)) = state.layer
                        && opacity < 1.0
                        && index + 1 == layers.len()
                    {
                        let layer = layers.pop().expect("layer");
                        let parent_layer = stack.last().and_then(|s| s.layer.map(|(i, _)| i));
                        let dst = match parent_layer {
                            Some(i) => &mut layers[i],
                            None => &mut *target,
                        };
                        for y in region.y0..region.y1 {
                            for x in region.x0..region.x1 {
                                let i = (y * w + x) as usize;
                                let s = layer.data[i].map(|v| v * opacity);
                                over(&mut dst.data[i], s);
                            }
                        }
                    }
                }
                Command::Draw(op) => {
                    let state = stack.last().expect("root state");
                    let Some(inverse) = state.inverse else {
                        continue;
                    };
                    let device =
                        Rect::bounding(&op.bounds().corners().map(|p| state.to_device.apply(p)));
                    let area = PixelBox::around(device, w, h).intersect(state.cull);
                    let dst = match state.layer {
                        Some((i, _)) => &mut layers[i],
                        None => &mut *target,
                    };
                    for y in area.y0..area.y1 {
                        for x in area.x0..area.x1 {
                            let mut hits = 0;
                            for j in 0..GRID {
                                for i in 0..GRID {
                                    let step = 1.0 / GRID as f32;
                                    let sample = Point::new(
                                        x as f32 + (i as f32 + 0.5) * step,
                                        y as f32 + (j as f32 + 0.5) * step,
                                    );
                                    if state
                                        .clips
                                        .iter()
                                        .all(|(inv, r)| r.contains(inv.apply(sample)))
                                        && covers(op, inverse.apply(sample))
                                    {
                                        hits += 1;
                                    }
                                }
                            }
                            if hits == 0 {
                                continue;
                            }
                            let centre = inverse.apply(Point::new(x as f32 + 0.5, y as f32 + 0.5));
                            let color = match op {
                                DrawOp::Rect { fill, .. } => fill.color_at(centre).premultiplied(),
                                DrawOp::Stroke { color, .. } => color.premultiplied(),
                                DrawOp::Image { rect, image } => {
                                    sample_image(images, *image, *rect, centre)
                                }
                            };
                            let coverage = hits as f32 / (GRID * GRID) as f32;
                            over(
                                &mut dst.data[(y * w + x) as usize],
                                color.map(|v| v * coverage),
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

fn sample_image(images: &ImageStore, id: ImageId, rect: Rect, p: Point) -> [f32; 4] {
    let Some(img) = images.get(id) else {
        return [0.0; 4];
    };
    let u = ((p.x - rect.origin.x) / rect.size.width * img.width() as f32)
        .floor()
        .max(0.0) as u32;
    let v = ((p.y - rect.origin.y) / rect.size.height * img.height() as f32)
        .floor()
        .max(0.0) as u32;
    let [r, g, b, a] = img.pixel(u, v);
    let f = |c: u8| f32::from(c) / 255.0;
    Fill::Solid(crate::draw::Color::rgba(f(r), f(g), f(b), f(a)))
        .color_at(p)
        .premultiplied()
}
