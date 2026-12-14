use std::rc::Rc;

use tessryn_types::{Insets, Point, Transform};

use crate::text::TextStyle;

/// How a node arranges its children.
#[derive(Debug, Clone, PartialEq)]
pub enum LayoutKind {
    /// Children stacked on top of each other, aligned inside the box. Also the layout of
    /// a node without a spec.
    Box {
        /// Where children sit inside the box.
        align: Align2,
    },
    /// Children in a vertical line.
    Column(Linear),
    /// Children in a horizontal line.
    Row(Linear),
    /// Empty space. Give it a size or a weight.
    Spacer,
    /// Measured text.
    Text {
        /// The text.
        text: Rc<str>,
        /// Font size and line height.
        style: TextStyle,
    },
    /// One child, scrolled vertically by `offset`, clipped to the node.
    Scroll {
        /// Distance scrolled from the top, in logical units.
        offset: f32,
    },
    /// A window of uniform rows from a longer list, laid out as if the whole list were
    /// there. Its children are rows `first..first + children`.
    LazyColumn {
        /// Height of every row.
        row_height: f32,
        /// Index of the first child row in the full list.
        first: usize,
        /// Rows in the full list.
        count: usize,
        /// Distance scrolled from the top.
        offset: f32,
    },
}

/// Settings shared by rows and columns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Linear {
    /// Space between children along the main axis.
    pub spacing: f32,
    /// How children are distributed along the main axis.
    pub arrange: Arrange,
    /// How children are aligned across the main axis.
    pub cross: CrossAlign,
}

impl Default for Linear {
    fn default() -> Self {
        Self {
            spacing: 0.0,
            arrange: Arrange::Start,
            cross: CrossAlign::Start,
        }
    }
}

/// Main-axis distribution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrange {
    /// Packed at the start.
    Start,
    /// Packed in the centre.
    Center,
    /// Packed at the end.
    End,
    /// First and last at the edges, equal gaps between.
    SpaceBetween,
}

/// Cross-axis alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossAlign {
    /// At the start (left or top).
    Start,
    /// Centred.
    Center,
    /// At the end (right or bottom).
    End,
    /// Stretched to the full cross size, when it is bounded.
    Stretch,
}

/// Alignment inside a box: each axis from 0 (start) to 1 (end).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Align2 {
    /// Horizontal: 0 left, 0.5 centre, 1 right.
    pub x: f32,
    /// Vertical: 0 top, 0.5 centre, 1 bottom.
    pub y: f32,
}

impl Align2 {
    /// Top-left.
    pub const TOP_LEFT: Align2 = Align2 { x: 0.0, y: 0.0 };
    /// Centre.
    pub const CENTER: Align2 = Align2 { x: 0.5, y: 0.5 };
    /// Bottom-right.
    pub const BOTTOM_RIGHT: Align2 = Align2 { x: 1.0, y: 1.0 };
}

/// One step in a node's modifier chain. Modifiers apply in order, outermost first, so
/// `padding` then `size` gives a box larger than `size` then `padding`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Modifier {
    /// Space around the rest of the chain.
    Padding(Insets),
    /// A fixed width and/or height, within the incoming constraints.
    Size {
        /// Fixed width.
        width: Option<f32>,
        /// Fixed height.
        height: Option<f32>,
    },
    /// At least this size, within the incoming constraints.
    MinSize {
        /// Minimum width.
        width: f32,
        /// Minimum height.
        height: f32,
    },
    /// Take the full bounded width.
    FillWidth,
    /// Take the full bounded height.
    FillHeight,
    /// Share of the leftover main-axis space in a row or column.
    Weight(f32),
    /// Moves the node after layout. Doesn't affect the parent's layout.
    Offset(Point),
    /// Transforms the node after layout, about its top-left corner. Affects hit testing
    /// and drawing, not the parent's layout.
    Transform(Transform),
    /// Clips children, for drawing and hit testing, to the node's bounds.
    Clip,
}

/// A node's full layout description: what it is and its ordered modifiers.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutSpec {
    /// How the node arranges its children.
    pub kind: LayoutKind,
    /// Modifiers, outermost first.
    pub modifiers: Vec<Modifier>,
}

impl Default for LayoutSpec {
    fn default() -> Self {
        Self::boxed(Align2::TOP_LEFT)
    }
}

impl LayoutSpec {
    fn of(kind: LayoutKind) -> Self {
        Self {
            kind,
            modifiers: Vec::new(),
        }
    }

    /// A box with aligned, stacked children.
    pub fn boxed(align: Align2) -> Self {
        Self::of(LayoutKind::Box { align })
    }

    /// A column.
    pub fn column(linear: Linear) -> Self {
        Self::of(LayoutKind::Column(linear))
    }

    /// A row.
    pub fn row(linear: Linear) -> Self {
        Self::of(LayoutKind::Row(linear))
    }

    /// Empty space.
    pub fn spacer() -> Self {
        Self::of(LayoutKind::Spacer)
    }

    /// Text.
    pub fn text(text: impl Into<Rc<str>>, style: TextStyle) -> Self {
        Self::of(LayoutKind::Text {
            text: text.into(),
            style,
        })
    }

    /// A vertical scroll container.
    pub fn scroll(offset: f32) -> Self {
        Self::of(LayoutKind::Scroll { offset })
    }

    /// A window of uniform rows.
    pub fn lazy_column(row_height: f32, first: usize, count: usize, offset: f32) -> Self {
        Self::of(LayoutKind::LazyColumn {
            row_height,
            first,
            count,
            offset,
        })
    }

    /// Adds a modifier at the inner end of the chain.
    pub fn with(mut self, modifier: Modifier) -> Self {
        self.modifiers.push(modifier);
        self
    }

    /// Adds padding.
    pub fn padding(self, insets: Insets) -> Self {
        self.with(Modifier::Padding(insets))
    }

    /// Adds a fixed size.
    pub fn size(self, width: f32, height: f32) -> Self {
        self.with(Modifier::Size {
            width: Some(width),
            height: Some(height),
        })
    }

    /// Adds a fixed width.
    pub fn width(self, width: f32) -> Self {
        self.with(Modifier::Size {
            width: Some(width),
            height: None,
        })
    }

    /// Adds a fixed height.
    pub fn height(self, height: f32) -> Self {
        self.with(Modifier::Size {
            width: None,
            height: Some(height),
        })
    }

    /// Takes the full bounded width.
    pub fn fill_width(self) -> Self {
        self.with(Modifier::FillWidth)
    }

    /// Takes the full bounded height.
    pub fn fill_height(self) -> Self {
        self.with(Modifier::FillHeight)
    }

    /// Adds a weight for the parent row or column.
    pub fn weight(self, weight: f32) -> Self {
        self.with(Modifier::Weight(weight))
    }

    /// Moves the node after layout.
    pub fn offset(self, x: f32, y: f32) -> Self {
        self.with(Modifier::Offset(Point::new(x, y)))
    }

    /// Transforms the node after layout.
    pub fn transform(self, transform: Transform) -> Self {
        self.with(Modifier::Transform(transform))
    }

    /// Clips children to the node.
    pub fn clip(self) -> Self {
        self.with(Modifier::Clip)
    }

    /// The node's weight in a row or column, if it has a valid one.
    pub fn weight_value(&self) -> Option<f32> {
        self.modifiers.iter().find_map(|m| match m {
            Modifier::Weight(w) if w.is_finite() && *w > 0.0 => Some(*w),
            _ => None,
        })
    }

    /// Whether the node clips its children.
    pub fn clips(&self) -> bool {
        self.modifiers.contains(&Modifier::Clip)
            || matches!(
                self.kind,
                LayoutKind::Scroll { .. } | LayoutKind::LazyColumn { .. }
            )
    }

    /// The transform applied after placement: offsets and transforms, in chain order.
    pub fn post_transform(&self) -> Transform {
        self.modifiers
            .iter()
            .fold(Transform::IDENTITY, |t, m| match m {
                Modifier::Offset(p) => t.then(Transform::translate(p.x, p.y)),
                Modifier::Transform(x) => t.then(*x),
                _ => t,
            })
    }
}
