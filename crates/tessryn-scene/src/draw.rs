use std::fmt;

use tessryn_types::{ImageId, Point, Rect};

/// An sRGB colour with straight (not premultiplied) alpha, each channel in `0..=1`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    /// Red.
    pub r: f32,
    /// Green.
    pub g: f32,
    /// Blue.
    pub b: f32,
    /// Alpha: 0 is transparent, 1 opaque.
    pub a: f32,
}

impl Color {
    /// Fully transparent.
    pub const TRANSPARENT: Color = Color::rgba(0.0, 0.0, 0.0, 0.0);
    /// Opaque black.
    pub const BLACK: Color = Color::rgba(0.0, 0.0, 0.0, 1.0);
    /// Opaque white.
    pub const WHITE: Color = Color::rgba(1.0, 1.0, 1.0, 1.0);

    /// A colour from channels in `0..=1`.
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// An opaque colour from 8-bit channels.
    pub fn rgb8(r: u8, g: u8, b: u8) -> Self {
        Self::rgba8(r, g, b, 255)
    }

    /// A colour from 8-bit channels.
    pub fn rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        let f = |v: u8| f32::from(v) / 255.0;
        Self::rgba(f(r), f(g), f(b), f(a))
    }

    /// The same colour with its alpha multiplied by `alpha`.
    pub fn fade(self, alpha: f32) -> Self {
        Self {
            a: self.a * alpha,
            ..self
        }
    }

    /// Premultiplied `[r, g, b, a]`, with each channel clamped to `0..=1`.
    pub fn premultiplied(self) -> [f32; 4] {
        let c = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        let a = c(self.a);
        [c(self.r) * a, c(self.g) * a, c(self.b) * a, a]
    }

    fn is_finite(self) -> bool {
        [self.r, self.g, self.b, self.a]
            .iter()
            .all(|v| v.is_finite())
    }

    fn lerp(self, other: Color, t: f32) -> Color {
        let l = |a: f32, b: f32| a + (b - a) * t;
        Color::rgba(
            l(self.r, other.r),
            l(self.g, other.g),
            l(self.b, other.b),
            l(self.a, other.a),
        )
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        write!(
            f,
            "#{:02x}{:02x}{:02x}{:02x}",
            b(self.r),
            b(self.g),
            b(self.b),
            b(self.a)
        )
    }
}

/// How a shape is filled.
#[derive(Debug, Clone, PartialEq)]
pub enum Fill {
    /// One colour.
    Solid(Color),
    /// A linear gradient between two points in the shape's local space. Stops are
    /// `(offset in 0..=1, colour)` in increasing order. Colours are interpolated in
    /// straight-alpha sRGB, then premultiplied.
    Linear {
        /// Where offset 0 lies.
        start: Point,
        /// Where offset 1 lies.
        end: Point,
        /// The colour stops.
        stops: Vec<(f32, Color)>,
    },
}

impl Fill {
    /// The colour at a local point.
    pub fn color_at(&self, p: Point) -> Color {
        match self {
            Fill::Solid(c) => *c,
            Fill::Linear { start, end, stops } => {
                let (dx, dy) = (end.x - start.x, end.y - start.y);
                let len2 = dx * dx + dy * dy;
                let t = if len2 > 0.0 {
                    (((p.x - start.x) * dx + (p.y - start.y) * dy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let Some(first) = stops.first() else {
                    return Color::TRANSPARENT;
                };
                if t <= first.0 {
                    return first.1;
                }
                for pair in stops.windows(2) {
                    let ((o0, c0), (o1, c1)) = (pair[0], pair[1]);
                    if t <= o1 {
                        let span = o1 - o0;
                        return if span > 0.0 {
                            c0.lerp(c1, (t - o0) / span)
                        } else {
                            c1
                        };
                    }
                }
                stops.last().map_or(Color::TRANSPARENT, |s| s.1)
            }
        }
    }

    fn is_valid(&self) -> bool {
        match self {
            Fill::Solid(c) => c.is_finite(),
            Fill::Linear { start, end, stops } => {
                [start.x, start.y, end.x, end.y]
                    .iter()
                    .all(|v| v.is_finite())
                    && !stops.is_empty()
                    && stops.iter().all(|(o, c)| o.is_finite() && c.is_finite())
                    && stops.windows(2).all(|w| w[0].0 <= w[1].0)
            }
        }
    }
}

impl From<Color> for Fill {
    fn from(c: Color) -> Self {
        Fill::Solid(c)
    }
}

/// One drawing command, in the local space of the group it sits in.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawOp {
    /// A filled rectangle with corner radius.
    Rect {
        /// The rectangle.
        rect: Rect,
        /// Corner radius, clamped to half the shorter side.
        radius: f32,
        /// The fill.
        fill: Fill,
    },
    /// A rectangle outline centred on the rectangle's edge.
    Stroke {
        /// The rectangle the line follows.
        rect: Rect,
        /// Corner radius of that rectangle.
        radius: f32,
        /// Line width.
        width: f32,
        /// Line colour.
        color: Color,
    },
    /// An image stretched over a rectangle, sampled at the nearest pixel.
    Image {
        /// Where it is drawn.
        rect: Rect,
        /// Which image.
        image: ImageId,
    },
}

impl DrawOp {
    /// Local bounds that contain everything the op can touch.
    pub fn bounds(&self) -> Rect {
        match self {
            DrawOp::Rect { rect, .. } | DrawOp::Image { rect, .. } => *rect,
            DrawOp::Stroke { rect, width, .. } => rect.inflate(width / 2.0),
        }
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        let rect_ok = |r: &Rect| {
            [r.origin.x, r.origin.y, r.size.width, r.size.height]
                .iter()
                .all(|v| v.is_finite())
                && r.size.width >= 0.0
                && r.size.height >= 0.0
        };
        let ok = match self {
            DrawOp::Rect { rect, radius, fill } => {
                rect_ok(rect) && radius.is_finite() && *radius >= 0.0 && fill.is_valid()
            }
            DrawOp::Stroke {
                rect,
                radius,
                width,
                color,
            } => {
                rect_ok(rect)
                    && radius.is_finite()
                    && *radius >= 0.0
                    && width.is_finite()
                    && *width >= 0.0
                    && color.is_finite()
            }
            DrawOp::Image { rect, .. } => rect_ok(rect),
        };
        if ok {
            Ok(())
        } else {
            Err(format!(
                "invalid draw op {self:?}: values must be finite and sizes non-negative"
            ))
        }
    }
}

impl fmt::Display for DrawOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let r = |r: &Rect| {
            format!(
                "{},{} {}x{}",
                r.origin.x, r.origin.y, r.size.width, r.size.height
            )
        };
        match self {
            DrawOp::Rect {
                rect,
                radius,
                fill: Fill::Solid(c),
            } => write!(f, "rect {} r={radius} {c}", r(rect)),
            DrawOp::Rect {
                rect,
                radius,
                fill: Fill::Linear { start, end, stops },
            } => {
                write!(
                    f,
                    "rect {} r={radius} linear {},{}->{},{}",
                    r(rect),
                    start.x,
                    start.y,
                    end.x,
                    end.y
                )?;
                for (o, c) in stops {
                    write!(f, " {o}:{c}")?;
                }
                Ok(())
            }
            DrawOp::Stroke {
                rect,
                radius,
                width,
                color,
            } => write!(f, "stroke {} r={radius} w={width} {color}", r(rect)),
            DrawOp::Image { rect, image } => write!(f, "image {} {image}", r(rect)),
        }
    }
}

/// What one node draws: its ops, in order, and the opacity of the node and its subtree
/// as one group.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    /// Ops in paint order: later ops draw over earlier ones.
    pub ops: Vec<DrawOp>,
    /// Group opacity, applied once to the node and everything under it.
    pub opacity: f32,
}

impl Default for Drawing {
    fn default() -> Self {
        Self {
            ops: Vec::new(),
            opacity: 1.0,
        }
    }
}

impl Drawing {
    /// Draws nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a filled rectangle.
    pub fn rect(mut self, rect: Rect, fill: impl Into<Fill>) -> Self {
        self.ops.push(DrawOp::Rect {
            rect,
            radius: 0.0,
            fill: fill.into(),
        });
        self
    }

    /// Adds a filled rounded rectangle.
    pub fn rounded(mut self, rect: Rect, radius: f32, fill: impl Into<Fill>) -> Self {
        self.ops.push(DrawOp::Rect {
            rect,
            radius,
            fill: fill.into(),
        });
        self
    }

    /// Adds an outline.
    pub fn stroke(mut self, rect: Rect, radius: f32, width: f32, color: Color) -> Self {
        self.ops.push(DrawOp::Stroke {
            rect,
            radius,
            width,
            color,
        });
        self
    }

    /// Adds an image.
    pub fn image(mut self, rect: Rect, image: ImageId) -> Self {
        self.ops.push(DrawOp::Image { rect, image });
        self
    }

    /// Sets the group opacity.
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }
}
