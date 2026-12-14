use std::collections::HashMap;

use tessryn_types::{Insets, NodeId, Point, Rect, Size, Transform};

use crate::constraints::Constraints;
use crate::spec::{Arrange, CrossAlign, LayoutKind, LayoutSpec, Linear, Modifier};
use crate::text::TextMeasurer;

/// A problem found during layout. Layout still finishes, using a safe fallback.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutDiagnostic {
    /// Stable code, such as `layout.fill-in-unbounded`.
    pub code: &'static str,
    /// The node involved.
    pub node: NodeId,
    /// Human-readable explanation.
    pub message: String,
}

/// What one layout pass did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayoutPass {
    /// Nodes measured. Clean nodes with unchanged constraints are reused, not counted.
    pub measured: usize,
    /// Nodes whose size changed.
    pub resized: Vec<NodeId>,
    /// Nodes whose size or placement changed, so their pixels and bounds moved.
    pub moved: Vec<NodeId>,
    /// Problems found.
    pub diagnostics: Vec<LayoutDiagnostic>,
}

/// A node's laid-out geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    /// The node's size.
    pub size: Size,
    /// Maps the node's local coordinates to its parent's.
    pub to_parent: Transform,
    /// Distance from the node's top to its first baseline, for text.
    pub baseline: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Measured {
    size: Size,
    baseline: Option<f32>,
}

struct LNode {
    spec: LayoutSpec,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
    dirty: bool,
    cache: Option<(Constraints, Measured)>,
    measured: Option<Measured>,
    position: Point,
    to_parent: Transform,
    placed: bool,
}

/// A retained layout tree. Nodes keep their last measurement and are measured again
/// only when they, or something inside them, changed, or their constraints changed.
#[derive(Default)]
pub struct LayoutTree {
    nodes: HashMap<NodeId, LNode>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Axis {
    Horizontal,
    Vertical,
}

/// Constraints and sizes expressed along a main axis and a cross axis.
fn axis_constraints(axis: Axis, main: (f32, f32), cross: (f32, f32)) -> Constraints {
    match axis {
        Axis::Vertical => Constraints {
            min_width: cross.0,
            max_width: cross.1,
            min_height: main.0,
            max_height: main.1,
        },
        Axis::Horizontal => Constraints {
            min_width: main.0,
            max_width: main.1,
            min_height: cross.0,
            max_height: cross.1,
        },
    }
}

fn main_cross(axis: Axis, size: Size) -> (f32, f32) {
    match axis {
        Axis::Vertical => (size.height, size.width),
        Axis::Horizontal => (size.width, size.height),
    }
}

fn from_main_cross(axis: Axis, main: f32, cross: f32) -> Size {
    match axis {
        Axis::Vertical => Size::new(cross, main),
        Axis::Horizontal => Size::new(main, cross),
    }
}

fn max_of(axis: Axis, c: &Constraints) -> (f32, f32) {
    match axis {
        Axis::Vertical => (c.max_height, c.max_width),
        Axis::Horizontal => (c.max_width, c.max_height),
    }
}

fn valid_length(v: f32) -> bool {
    v.is_finite() && v >= 0.0
}

struct Pass<'a> {
    out: LayoutPass,
    text: &'a dyn TextMeasurer,
}

impl Pass<'_> {
    fn diagnose(&mut self, code: &'static str, node: NodeId, message: String) {
        self.out.diagnostics.push(LayoutDiagnostic {
            code,
            node,
            message,
        });
    }
}

impl LayoutTree {
    /// An empty tree.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a node with the default spec (a top-left box). It starts dirty.
    pub fn insert(&mut self, id: NodeId, parent: Option<NodeId>) {
        self.nodes.insert(
            id,
            LNode {
                spec: LayoutSpec::default(),
                parent,
                children: Vec::new(),
                dirty: true,
                cache: None,
                measured: None,
                position: Point::ZERO,
                to_parent: Transform::IDENTITY,
                placed: false,
            },
        );
        if let Some(p) = parent {
            self.mark_dirty(p);
        }
    }

    /// Removes a node and everything below it.
    pub fn remove(&mut self, id: NodeId) {
        let parent = self.nodes.get(&id).and_then(|n| n.parent);
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            if let Some(node) = self.nodes.remove(&n) {
                stack.extend(node.children);
            }
        }
        if let Some(p) = parent.filter(|p| self.nodes.contains_key(p)) {
            if let Some(node) = self.nodes.get_mut(&p) {
                node.children.retain(|c| *c != id);
            }
            self.mark_dirty(p);
        }
    }

    /// Whether the node is in the tree.
    pub fn contains(&self, id: NodeId) -> bool {
        self.nodes.contains_key(&id)
    }

    /// Nodes in the tree.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether the tree is empty.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Replaces the node's spec. An equal spec changes nothing.
    pub fn set_spec(&mut self, id: NodeId, spec: LayoutSpec) {
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        if node.spec != spec {
            node.spec = spec;
            self.mark_dirty(id);
        }
    }

    /// The node's spec.
    pub fn spec(&self, id: NodeId) -> Option<&LayoutSpec> {
        self.nodes.get(&id).map(|n| &n.spec)
    }

    /// Replaces the node's children, in order. An equal list changes nothing.
    pub fn set_children(&mut self, id: NodeId, children: Vec<NodeId>) {
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        if node.children == children {
            return;
        }
        node.children = children.clone();
        for c in children {
            if let Some(child) = self.nodes.get_mut(&c) {
                child.parent = Some(id);
            }
        }
        self.mark_dirty(id);
    }

    /// Marks every node for measuring, for example after the text measurer changes.
    pub fn invalidate_all(&mut self) {
        for node in self.nodes.values_mut() {
            node.dirty = true;
        }
    }

    /// Marks the node, and every ancestor, for measuring.
    pub fn mark_dirty(&mut self, id: NodeId) {
        let mut next = Some(id);
        while let Some(n) = next {
            let Some(node) = self.nodes.get_mut(&n) else {
                return;
            };
            if node.dirty && n != id {
                return;
            }
            node.dirty = true;
            next = node.parent;
        }
    }

    /// Lays out the tree under `root` within `constraints`. The root sits at the origin.
    pub fn layout(
        &mut self,
        root: NodeId,
        constraints: Constraints,
        text: &dyn TextMeasurer,
    ) -> LayoutPass {
        let mut pass = Pass {
            out: LayoutPass::default(),
            text,
        };
        if self.nodes.contains_key(&root) {
            self.measure(root, constraints, &mut pass);
            self.place(root, Point::ZERO, &mut pass);
        }
        pass.out
    }

    /// The node's geometry from the last pass.
    pub fn geometry(&self, id: NodeId) -> Option<Geometry> {
        let n = self.nodes.get(&id)?;
        let m = n.measured?;
        Some(Geometry {
            size: m.size,
            to_parent: n.to_parent,
            baseline: m.baseline,
        })
    }

    /// Maps the node's local coordinates to the root's.
    pub fn world_transform(&self, id: NodeId) -> Option<Transform> {
        let mut t = self.nodes.get(&id)?.to_parent;
        let mut next = self.nodes.get(&id)?.parent;
        while let Some(p) = next {
            let node = self.nodes.get(&p)?;
            t = t.then(node.to_parent);
            next = node.parent;
        }
        Some(t)
    }

    /// The node's bounds in root coordinates: the axis-aligned box around its
    /// transformed rectangle.
    pub fn world_bounds(&self, id: NodeId) -> Option<Rect> {
        let size = self.geometry(id)?.size;
        let t = self.world_transform(id)?;
        let corners = Rect::new(0.0, 0.0, size.width, size.height)
            .corners()
            .map(|p| t.apply(p));
        Some(Rect::bounding(&corners))
    }

    /// The top-most node under `point` (in root coordinates) that `accept` allows.
    /// Later children are on top. Transforms are inverted exactly, so rotated and scaled
    /// nodes hit where they are drawn, and clipping nodes hide children outside them.
    pub fn hit_test(
        &self,
        root: NodeId,
        point: Point,
        accept: &dyn Fn(NodeId) -> bool,
    ) -> Option<NodeId> {
        self.hit(root, point, accept)
    }

    fn hit(&self, id: NodeId, in_parent: Point, accept: &dyn Fn(NodeId) -> bool) -> Option<NodeId> {
        let node = self.nodes.get(&id)?;
        let size = node.measured?.size;
        let local = node.to_parent.inverse()?.apply(in_parent);
        let inside = Rect::new(0.0, 0.0, size.width, size.height).contains(local);
        if inside || !node.spec.clips() {
            for child in node.children.iter().rev() {
                if let Some(hit) = self.hit(*child, local, accept) {
                    return Some(hit);
                }
            }
        }
        (inside && accept(id)).then_some(id)
    }

    // ----- measuring -----

    fn measure(&mut self, id: NodeId, c: Constraints, pass: &mut Pass<'_>) -> Measured {
        let Some(node) = self.nodes.get(&id) else {
            return Measured {
                size: c.constrain(Size::ZERO),
                baseline: None,
            };
        };
        if !node.dirty
            && let Some((cached_c, m)) = node.cache
            && cached_c == c
        {
            return m;
        }
        pass.out.measured += 1;
        let spec = node.spec.clone();
        let (m, content_origin) = self.measure_chain(id, &spec, 0, c, pass);
        let children = self
            .nodes
            .get(&id)
            .map(|n| n.children.clone())
            .unwrap_or_default();
        for child in children {
            if let Some(n) = self.nodes.get_mut(&child) {
                n.position = n.position + content_origin;
            }
        }
        if let Some(node) = self.nodes.get_mut(&id) {
            if node.measured.map(|old| old.size) != Some(m.size) {
                pass.out.resized.push(id);
                pass.out.moved.push(id);
            }
            node.measured = Some(m);
            node.cache = Some((c, m));
            node.dirty = false;
            // Measured again, so it and its children must be placed again.
            node.placed = false;
            // Children's final placement is applied when this node is placed.
            for child in node.children.clone() {
                self.place_pending(child);
            }
        }
        m
    }

    fn place_pending(&mut self, child: NodeId) {
        if let Some(n) = self.nodes.get_mut(&child) {
            n.placed = false;
        }
    }

    /// Commits positions as transforms, top-down, recording what moved.
    fn place(&mut self, id: NodeId, position: Point, pass: &mut Pass<'_>) {
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        let to_parent = node
            .spec
            .post_transform()
            .then(Transform::translate(position.x, position.y));
        let was_placed = node.placed;
        if node.to_parent != to_parent || !was_placed {
            if node.to_parent != to_parent && !pass.out.moved.contains(&id) {
                pass.out.moved.push(id);
            }
            node.to_parent = to_parent;
        }
        node.placed = true;
        if was_placed {
            return; // Its subtree wasn't measured again, so its children didn't move.
        }
        for child in node.children.clone() {
            let pos = self.nodes.get(&child).map_or(Point::ZERO, |n| n.position);
            self.place(child, pos, pass);
        }
    }

    fn measure_chain(
        &mut self,
        id: NodeId,
        spec: &LayoutSpec,
        i: usize,
        c: Constraints,
        pass: &mut Pass<'_>,
    ) -> (Measured, Point) {
        let Some(modifier) = spec.modifiers.get(i) else {
            return (self.measure_kind(id, &spec.kind, c, pass), Point::ZERO);
        };
        match *modifier {
            Modifier::Padding(p) => {
                let p = if [p.left, p.top, p.right, p.bottom]
                    .into_iter()
                    .all(valid_length)
                {
                    p
                } else {
                    pass.diagnose(
                        "layout.invalid-modifier",
                        id,
                        format!("padding {p:?} must be finite and non-negative"),
                    );
                    Insets::default()
                };
                let (inner, origin) = self.measure_chain(id, spec, i + 1, c.deflate(p), pass);
                let size = c.constrain(Size::new(
                    inner.size.width + p.horizontal(),
                    inner.size.height + p.vertical(),
                ));
                (
                    Measured {
                        size,
                        baseline: inner.baseline.map(|b| b + p.top),
                    },
                    origin + Point::new(p.left, p.top),
                )
            }
            Modifier::Size { width, height } => {
                let check = |v: Option<f32>, pass: &mut Pass<'_>, what: &str| match v {
                    Some(v) if !valid_length(v) => {
                        pass.diagnose(
                            "layout.invalid-modifier",
                            id,
                            format!("{what} {v} must be finite and non-negative"),
                        );
                        None
                    }
                    other => other,
                };
                let (w, h) = (check(width, pass, "width"), check(height, pass, "height"));
                self.measure_chain(id, spec, i + 1, c.exact(w, h), pass)
            }
            Modifier::MinSize { width, height } => {
                let (w, h) = (
                    if valid_length(width) { width } else { 0.0 },
                    if valid_length(height) { height } else { 0.0 },
                );
                self.measure_chain(id, spec, i + 1, c.at_least(w, h), pass)
            }
            Modifier::FillWidth => {
                if !c.has_bounded_width() {
                    pass.diagnose(
                        "layout.fill-in-unbounded",
                        id,
                        "fill width inside an unbounded width; it has no effect".into(),
                    );
                }
                self.measure_chain(id, spec, i + 1, c.fill_width(), pass)
            }
            Modifier::FillHeight => {
                if !c.has_bounded_height() {
                    pass.diagnose(
                        "layout.fill-in-unbounded",
                        id,
                        "fill height inside an unbounded height; it has no effect".into(),
                    );
                }
                self.measure_chain(id, spec, i + 1, c.fill_height(), pass)
            }
            Modifier::Weight(_) | Modifier::Offset(_) | Modifier::Transform(_) | Modifier::Clip => {
                self.measure_chain(id, spec, i + 1, c, pass)
            }
        }
    }

    fn children(&self, id: NodeId) -> Vec<NodeId> {
        self.nodes
            .get(&id)
            .map(|n| n.children.clone())
            .unwrap_or_default()
    }

    fn set_position(&mut self, id: NodeId, p: Point) {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.position = p;
        }
    }

    fn measure_kind(
        &mut self,
        id: NodeId,
        kind: &LayoutKind,
        c: Constraints,
        pass: &mut Pass<'_>,
    ) -> Measured {
        let children = self.children(id);
        match kind {
            LayoutKind::Box { align } => {
                let sizes: Vec<Size> = children
                    .iter()
                    .map(|ch| self.measure(*ch, c.loosen(), pass).size)
                    .collect();
                let size = c.constrain(Size::new(
                    sizes.iter().map(|s| s.width).fold(0.0, f32::max),
                    sizes.iter().map(|s| s.height).fold(0.0, f32::max),
                ));
                for (ch, s) in children.iter().zip(sizes) {
                    let p = Point::new(
                        (size.width - s.width) * align.x,
                        (size.height - s.height) * align.y,
                    );
                    self.set_position(*ch, p);
                }
                Measured {
                    size,
                    baseline: None,
                }
            }
            LayoutKind::Column(lin) => self.linear(id, Axis::Vertical, lin, c, &children, pass),
            LayoutKind::Row(lin) => self.linear(id, Axis::Horizontal, lin, c, &children, pass),
            LayoutKind::Spacer => Measured {
                size: c.constrain(Size::ZERO),
                baseline: None,
            },
            LayoutKind::Text { text, style } => {
                if !(style.size.is_finite()
                    && style.size > 0.0
                    && style.line_height.is_finite()
                    && style.line_height > 0.0)
                {
                    pass.diagnose(
                        "layout.invalid-text-style",
                        id,
                        format!("text style {style:?} needs a positive size and line height"),
                    );
                    return Measured {
                        size: c.constrain(Size::ZERO),
                        baseline: None,
                    };
                }
                let metrics = pass.text.measure(text, *style, c.max_width);
                Measured {
                    size: c.constrain(metrics.size),
                    baseline: Some(metrics.baseline),
                }
            }
            LayoutKind::Scroll { offset } => {
                if !c.has_bounded_height() {
                    pass.diagnose(
                        "layout.scroll-unbounded",
                        id,
                        "a scroll container needs a bounded height".into(),
                    );
                }
                let child_c = c.loosen().unbounded_height();
                let sizes: Vec<Size> = children
                    .iter()
                    .map(|ch| self.measure(*ch, child_c, pass).size)
                    .collect();
                let content = Size::new(
                    sizes.iter().map(|s| s.width).fold(0.0, f32::max),
                    sizes.iter().map(|s| s.height).fold(0.0, f32::max),
                );
                let size = c.constrain(content);
                let max_offset = (content.height - size.height).max(0.0);
                let offset = if offset.is_finite() {
                    offset.clamp(0.0, max_offset)
                } else {
                    0.0
                };
                for ch in &children {
                    self.set_position(*ch, Point::new(0.0, -offset));
                }
                Measured {
                    size,
                    baseline: None,
                }
            }
            LayoutKind::LazyColumn {
                row_height,
                first,
                count,
                offset,
            } => {
                if !c.has_bounded_height() {
                    pass.diagnose(
                        "layout.scroll-unbounded",
                        id,
                        "a lazy column needs a bounded height".into(),
                    );
                }
                let row_height = if valid_length(*row_height) {
                    *row_height
                } else {
                    0.0
                };
                let width = if c.has_bounded_width() {
                    c.max_width
                } else {
                    c.min_width
                };
                let row_c = Constraints {
                    min_width: width,
                    max_width: width,
                    min_height: row_height,
                    max_height: row_height,
                };
                for (i, ch) in children.iter().enumerate() {
                    self.measure(*ch, row_c, pass);
                    let y = (first + i) as f32 * row_height - offset;
                    self.set_position(*ch, Point::new(0.0, y));
                }
                let size = c.constrain(Size::new(width, *count as f32 * row_height));
                Measured {
                    size,
                    baseline: None,
                }
            }
        }
    }

    fn linear(
        &mut self,
        id: NodeId,
        axis: Axis,
        lin: &Linear,
        c: Constraints,
        children: &[NodeId],
        pass: &mut Pass<'_>,
    ) -> Measured {
        let (main_max, cross_max) = max_of(axis, &c);
        let spacing = if valid_length(lin.spacing) {
            lin.spacing
        } else {
            0.0
        };
        let mut weights: Vec<Option<f32>> = children
            .iter()
            .map(|ch| self.nodes.get(ch).and_then(|n| n.spec.weight_value()))
            .collect();
        if !main_max.is_finite() && weights.iter().any(Option::is_some) {
            pass.diagnose(
                "layout.weight-in-unbounded",
                id,
                "weighted children need a bounded main axis; their weights are ignored".into(),
            );
            weights.iter_mut().for_each(|w| *w = None);
        }
        let stretch = lin.cross == CrossAlign::Stretch && cross_max.is_finite();
        let cross_range = if stretch {
            (cross_max, cross_max)
        } else {
            (0.0, cross_max)
        };
        let gaps = spacing * children.len().saturating_sub(1) as f32;

        let mut sizes = vec![Size::ZERO; children.len()];
        let mut used = gaps;
        for (i, ch) in children.iter().enumerate() {
            if weights[i].is_none() {
                sizes[i] = self
                    .measure(
                        *ch,
                        axis_constraints(axis, (0.0, f32::INFINITY), cross_range),
                        pass,
                    )
                    .size;
                used += main_cross(axis, sizes[i]).0;
            }
        }
        let total_weight: f32 = weights.iter().flatten().sum();
        if total_weight > 0.0 {
            let remaining = (main_max - used).max(0.0);
            for (i, ch) in children.iter().enumerate() {
                if let Some(w) = weights[i] {
                    let share = remaining * w / total_weight;
                    sizes[i] = self
                        .measure(
                            *ch,
                            axis_constraints(axis, (share, share), cross_range),
                            pass,
                        )
                        .size;
                    used += main_cross(axis, sizes[i]).0;
                }
            }
        }
        let content_cross = sizes
            .iter()
            .map(|s| main_cross(axis, *s).1)
            .fold(0.0, f32::max);
        let size = c.constrain(from_main_cross(axis, used, content_cross));
        let (main_size, cross_size) = main_cross(axis, size);

        let free = (main_size - used).max(0.0);
        let n = children.len();
        let (mut pos, gap) = match lin.arrange {
            Arrange::Start => (0.0, spacing),
            Arrange::Center => (free / 2.0, spacing),
            Arrange::End => (free, spacing),
            Arrange::SpaceBetween if n > 1 => (0.0, spacing + free / (n - 1) as f32),
            Arrange::SpaceBetween => (0.0, spacing),
        };
        for (ch, s) in children.iter().zip(&sizes) {
            let (m, cr) = main_cross(axis, *s);
            let cross_pos = match lin.cross {
                CrossAlign::Start | CrossAlign::Stretch => 0.0,
                CrossAlign::Center => (cross_size - cr) / 2.0,
                CrossAlign::End => cross_size - cr,
            };
            let p = match axis {
                Axis::Vertical => Point::new(cross_pos, pos),
                Axis::Horizontal => Point::new(pos, cross_pos),
            };
            self.set_position(*ch, p);
            pos += m + gap;
        }
        // A row's baseline is its first text child's, so text in a row can line up.
        let baseline = if axis == Axis::Horizontal {
            children.iter().find_map(|ch| {
                let n = self.nodes.get(ch)?;
                Some(n.position.y + n.measured?.baseline?)
            })
        } else {
            None
        };
        Measured { size, baseline }
    }
}
