use std::fmt;

use tessryn_types::{Insets, Size};

/// Size limits a parent gives a child, in logical units. A maximum of
/// `f32::INFINITY` means the axis is unbounded.
///
/// Built only through [`Constraints::new`] and methods that keep the invariants:
/// finite, non-negative minimums, maximums at least the minimums, and no NaN.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Constraints {
    pub(crate) min_width: f32,
    pub(crate) max_width: f32,
    pub(crate) min_height: f32,
    pub(crate) max_height: f32,
}

/// Why constraints were rejected.
#[derive(Debug, Clone, PartialEq)]
pub struct InvalidConstraints {
    /// What is wrong.
    pub reason: String,
}

impl fmt::Display for InvalidConstraints {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid constraints: {}", self.reason)
    }
}

impl std::error::Error for InvalidConstraints {}

impl Constraints {
    /// Validated constraints. Rejects NaN, negative values, infinite minimums and a
    /// maximum below its minimum.
    pub fn new(
        min_width: f32,
        max_width: f32,
        min_height: f32,
        max_height: f32,
    ) -> Result<Self, InvalidConstraints> {
        let axes = [
            ("width", min_width, max_width),
            ("height", min_height, max_height),
        ];
        for (axis, min, max) in axes {
            let reason = if min.is_nan() || max.is_nan() {
                Some(format!("{axis} is NaN"))
            } else if min < 0.0 || max < 0.0 {
                Some(format!("{axis} is negative ({min}..{max})"))
            } else if !min.is_finite() {
                Some(format!("minimum {axis} is infinite"))
            } else if max < min {
                Some(format!("maximum {axis} {max} is below the minimum {min}"))
            } else {
                None
            };
            if let Some(reason) = reason {
                return Err(InvalidConstraints { reason });
            }
        }
        Ok(Self {
            min_width,
            max_width,
            min_height,
            max_height,
        })
    }

    /// Exactly this size.
    pub fn tight(size: Size) -> Result<Self, InvalidConstraints> {
        Self::new(size.width, size.width, size.height, size.height)
    }

    /// Anything from zero up to this size.
    pub fn loose(max: Size) -> Result<Self, InvalidConstraints> {
        Self::new(0.0, max.width, 0.0, max.height)
    }

    /// No limits on either axis.
    pub const UNBOUNDED: Constraints = Constraints {
        min_width: 0.0,
        max_width: f32::INFINITY,
        min_height: 0.0,
        max_height: f32::INFINITY,
    };

    /// Minimum width.
    pub fn min_width(&self) -> f32 {
        self.min_width
    }
    /// Maximum width; infinite when unbounded.
    pub fn max_width(&self) -> f32 {
        self.max_width
    }
    /// Minimum height.
    pub fn min_height(&self) -> f32 {
        self.min_height
    }
    /// Maximum height; infinite when unbounded.
    pub fn max_height(&self) -> f32 {
        self.max_height
    }

    /// Whether the width has a finite maximum.
    pub fn has_bounded_width(&self) -> bool {
        self.max_width.is_finite()
    }

    /// Whether the height has a finite maximum.
    pub fn has_bounded_height(&self) -> bool {
        self.max_height.is_finite()
    }

    /// The closest size these constraints allow.
    pub fn constrain(&self, size: Size) -> Size {
        let w = if size.width.is_nan() {
            self.min_width
        } else {
            size.width
        };
        let h = if size.height.is_nan() {
            self.min_height
        } else {
            size.height
        };
        Size::new(
            w.clamp(self.min_width, self.max_width),
            h.clamp(self.min_height, self.max_height),
        )
    }

    /// The same maximums with the minimums dropped to zero.
    pub fn loosen(&self) -> Self {
        Self {
            min_width: 0.0,
            min_height: 0.0,
            ..*self
        }
    }

    /// Shrunk by `insets` on every side, never below zero.
    pub fn deflate(&self, insets: Insets) -> Self {
        let (h, v) = (insets.horizontal().max(0.0), insets.vertical().max(0.0));
        let shrink = |v_: f32, by: f32| (v_ - by).max(0.0);
        Self {
            min_width: shrink(self.min_width, h),
            max_width: shrink(self.max_width, h),
            min_height: shrink(self.min_height, v),
            max_height: shrink(self.max_height, v),
        }
    }

    /// Narrows to `width` and/or `height` where given, kept within these constraints.
    pub fn exact(&self, width: Option<f32>, height: Option<f32>) -> Self {
        let mut c = *self;
        if let Some(w) = width {
            let w = w.clamp(self.min_width, self.max_width);
            (c.min_width, c.max_width) = (w, w);
        }
        if let Some(h) = height {
            let h = h.clamp(self.min_height, self.max_height);
            (c.min_height, c.max_height) = (h, h);
        }
        c
    }

    /// Raises the minimums to at least `width` and `height`, without passing the maximums.
    pub fn at_least(&self, width: f32, height: f32) -> Self {
        Self {
            min_width: self.min_width.max(width.min(self.max_width)),
            min_height: self.min_height.max(height.min(self.max_height)),
            ..*self
        }
    }

    /// Sets the minimum width to the maximum, when bounded.
    pub fn fill_width(&self) -> Self {
        if self.has_bounded_width() {
            Self {
                min_width: self.max_width,
                ..*self
            }
        } else {
            *self
        }
    }

    /// Sets the minimum height to the maximum, when bounded.
    pub fn fill_height(&self) -> Self {
        if self.has_bounded_height() {
            Self {
                min_height: self.max_height,
                ..*self
            }
        } else {
            *self
        }
    }

    /// The same constraints with the height unbounded and its minimum zero.
    pub(crate) fn unbounded_height(&self) -> Self {
        Self {
            min_height: 0.0,
            max_height: f32::INFINITY,
            ..*self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_constraints_are_rejected() {
        for (args, why) in [
            ((f32::NAN, 1.0, 0.0, 1.0), "NaN"),
            ((-1.0, 1.0, 0.0, 1.0), "negative"),
            ((0.0, 1.0, f32::INFINITY, f32::INFINITY), "infinite"),
            ((5.0, 4.0, 0.0, 1.0), "below the minimum"),
        ] {
            let err = Constraints::new(args.0, args.1, args.2, args.3).unwrap_err();
            assert!(err.reason.contains(why), "{err}");
        }
        assert!(
            Constraints::new(0.0, f32::INFINITY, 0.0, 10.0).is_ok(),
            "an unbounded maximum is allowed"
        );
    }

    #[test]
    fn helpers_keep_the_invariants() {
        let c = Constraints::new(10.0, 100.0, 0.0, 50.0).unwrap();
        assert_eq!(
            c.constrain(Size::new(500.0, f32::NAN)),
            Size::new(100.0, 0.0)
        );
        let d = c.deflate(Insets::all(60.0));
        assert_eq!(
            (d.min_width(), d.max_width(), d.max_height()),
            (0.0, 0.0, 0.0)
        );
        let e = c.exact(Some(500.0), Some(20.0));
        assert_eq!(
            (e.min_width(), e.max_width(), e.min_height(), e.max_height()),
            (100.0, 100.0, 20.0, 20.0)
        );
        assert_eq!(
            Constraints::UNBOUNDED.fill_width(),
            Constraints::UNBOUNDED,
            "fill does nothing on an unbounded axis"
        );
    }
}
