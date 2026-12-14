use std::collections::HashMap;
use std::fmt::{self, Write as _};

use tessryn_types::{ArenaId, ImageId, NodeId, Rect, Size, Transform};

use crate::draw::{DrawOp, Fill};
use crate::image::ImageStore;

/// The scene format version. Renderers check it before drawing.
pub const SCENE_VERSION: u32 = 1;

/// Extra margin added to damage, in logical units, for anti-aliased edges.
pub const DAMAGE_MARGIN: f32 = 1.0;

/// A group: a transform, an optional clip and an opacity, applied to everything until
/// the matching [`Command::Pop`].
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// The UI node this group draws, used to track damage between scenes.
    pub node: Option<NodeId>,
    /// Maps the group's local space into its parent's.
    pub transform: Transform,
    /// Clips the group's content to this rectangle, in local space.
    pub clip: Option<Rect>,
    /// Opacity of the group as a whole. Overlapping content inside is composited first,
    /// then faded once.
    pub opacity: f32,
}

impl Group {
    /// A group for a node with no clip and full opacity.
    pub fn new(node: Option<NodeId>, transform: Transform) -> Self {
        Self {
            node,
            transform,
            clip: None,
            opacity: 1.0,
        }
    }
}

/// One scene command.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Starts a group.
    Push(Group),
    /// Draws in the current group.
    Draw(DrawOp),
    /// Ends the current group.
    Pop,
}

/// Why a scene couldn't be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneError(pub String);

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "scene.invalid: {}", self.0)
    }
}

impl std::error::Error for SceneError {}

/// An immutable, backend-neutral description of one frame (PRD §8.1).
///
/// Commands use logical units, straight-alpha sRGB colours and resource IDs, never GPU
/// handles. Paint order is command order: later commands draw over earlier ones. Pixel
/// edges are not rounded in the scene; the renderer decides how to sample.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    size: Size,
    commands: Vec<Command>,
}

impl Scene {
    /// An empty scene of this size.
    pub fn empty(size: Size) -> Self {
        Self {
            size,
            commands: Vec::new(),
        }
    }

    /// Starts building a scene.
    pub fn builder(size: Size) -> SceneBuilder {
        SceneBuilder {
            size,
            commands: Vec::new(),
            depth: 0,
            error: None,
        }
    }

    /// The surface size, in logical units.
    pub fn size(&self) -> Size {
        self.size
    }

    /// The commands, in paint order.
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// Draw commands.
    pub fn op_count(&self) -> usize {
        self.commands
            .iter()
            .filter(|c| matches!(c, Command::Draw(_)))
            .count()
    }

    /// Every image the scene uses, in order of first use.
    pub fn images(&self) -> Vec<ImageId> {
        let mut out = Vec::new();
        for c in &self.commands {
            if let Command::Draw(DrawOp::Image { image, .. }) = c
                && !out.contains(image)
            {
                out.push(*image);
            }
        }
        out
    }

    /// The first image the scene uses that the store no longer holds.
    pub fn stale_image(&self, images: &ImageStore) -> Option<ImageId> {
        self.images().into_iter().find(|id| !images.contains(*id))
    }

    /// A readable listing for snapshot tests. Node IDs are left out, so the same UI built
    /// twice gives the same text.
    pub fn dump(&self) -> String {
        let mut out = format!(
            "scene v{SCENE_VERSION} {}x{}\n",
            self.size.width, self.size.height
        );
        let mut depth = 0;
        for c in &self.commands {
            let pad = "  ".repeat(depth);
            match c {
                Command::Push(g) => {
                    let m = g.transform.m;
                    let _ = write!(out, "{pad}group");
                    if g.transform != Transform::IDENTITY {
                        let _ = write!(
                            out,
                            " [{} {} {} {} {} {}]",
                            m[0], m[1], m[2], m[3], m[4], m[5]
                        );
                    }
                    if let Some(r) = g.clip {
                        let _ = write!(
                            out,
                            " clip {},{} {}x{}",
                            r.origin.x, r.origin.y, r.size.width, r.size.height
                        );
                    }
                    if g.opacity != 1.0 {
                        let _ = write!(out, " alpha {}", g.opacity);
                    }
                    out.push('\n');
                    depth += 1;
                }
                Command::Draw(op) => {
                    let _ = writeln!(out, "{pad}{op}");
                }
                Command::Pop => depth = depth.saturating_sub(1),
            }
        }
        out
    }

    /// What a renderer must redraw to turn `old` into `new`: the union of the old and new
    /// bounds of every node whose drawing, placement, clip or opacity changed, plus
    /// [`DAMAGE_MARGIN`]. Returns [`Damage::Full`] when the surface size changed or a
    /// changed draw isn't attributed to a node, so damage is never underestimated.
    pub fn damage(old: &Scene, new: &Scene) -> Damage {
        if old.size != new.size {
            return Damage::Full;
        }
        let (a, b) = (visuals(old), visuals(new));
        if a.loose != b.loose {
            return Damage::Full;
        }
        let mut area = Rect::default();
        for (node, va) in &a.nodes {
            match b.nodes.get(node) {
                Some(vb) if vb == va => {}
                Some(vb) => area = area.union(&va.bounds).union(&vb.bounds),
                None => area = area.union(&va.bounds),
            }
        }
        for (node, vb) in &b.nodes {
            if !a.nodes.contains_key(node) {
                area = area.union(&vb.bounds);
            }
        }
        if area.is_empty() {
            return Damage::None;
        }
        let surface = Rect::from_size(new.size);
        match area.inflate(DAMAGE_MARGIN).intersection(&surface) {
            Some(r) => Damage::Area(r),
            None => Damage::None,
        }
    }
}

/// The part of the surface that changed between two scenes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Damage {
    /// Nothing visible changed.
    #[default]
    None,
    /// Only this area, in logical units, changed.
    Area(Rect),
    /// Redraw everything: the first frame, a resize, or a change that couldn't be bounded.
    Full,
}

/// Builds a [`Scene`], checking that groups are balanced and values are finite.
pub struct SceneBuilder {
    size: Size,
    commands: Vec<Command>,
    depth: usize,
    error: Option<String>,
}

impl SceneBuilder {
    /// Starts a group.
    pub fn push(&mut self, group: Group) -> &mut Self {
        let ok = group.transform.m.iter().all(|v| v.is_finite())
            && group.opacity.is_finite()
            && (0.0..=1.0).contains(&group.opacity)
            && group.clip.is_none_or(|r| {
                [r.origin.x, r.origin.y, r.size.width, r.size.height]
                    .iter()
                    .all(|v| v.is_finite())
            });
        if !ok {
            self.fail(format!(
                "invalid group {group:?}: transform and clip must be finite and opacity in 0..=1"
            ));
        }
        self.depth += 1;
        self.commands.push(Command::Push(group));
        self
    }

    /// Draws in the current group.
    pub fn draw(&mut self, op: DrawOp) -> &mut Self {
        if let Err(e) = op.validate() {
            self.fail(e);
        }
        self.commands.push(Command::Draw(op));
        self
    }

    /// Ends the current group.
    pub fn pop(&mut self) -> &mut Self {
        if self.depth == 0 {
            self.fail("pop without a matching push".into());
        } else {
            self.depth -= 1;
            self.commands.push(Command::Pop);
        }
        self
    }

    /// Finishes the scene.
    pub fn finish(self) -> Result<Scene, SceneError> {
        if let Some(e) = self.error {
            return Err(SceneError(e));
        }
        if self.depth != 0 {
            return Err(SceneError(format!("{} group(s) left open", self.depth)));
        }
        if !(self.size.width.is_finite()
            && self.size.height.is_finite()
            && self.size.width >= 0.0
            && self.size.height >= 0.0)
        {
            return Err(SceneError(format!("invalid surface size {:?}", self.size)));
        }
        Ok(Scene {
            size: self.size,
            commands: self.commands,
        })
    }

    fn fail(&mut self, message: String) {
        self.error.get_or_insert(message);
    }
}

/// Everything that decides a node's pixels, as exact bit patterns. Compared for
/// equality, not hashed, so no change can hide behind a collision.
type Fingerprint = Vec<u32>;

#[derive(PartialEq)]
struct Visual {
    bounds: Rect,
    fingerprint: Fingerprint,
}

struct Visuals {
    nodes: HashMap<NodeId, Visual>,
    /// Draws not inside any node group.
    loose: Fingerprint,
}

struct Frame {
    node: Option<NodeId>,
    to_world: Transform,
    clip: Option<Rect>,
    opacity: f32,
    bounds: Rect,
    fingerprint: Fingerprint,
}

fn hash_f32s(h: &mut Fingerprint, values: &[f32]) {
    h.extend(values.iter().map(|v| v.to_bits()));
}

fn hash_op(h: &mut Fingerprint, op: &DrawOp) {
    let rect = |h: &mut Fingerprint, r: &Rect| {
        hash_f32s(h, &[r.origin.x, r.origin.y, r.size.width, r.size.height])
    };
    match op {
        DrawOp::Rect {
            rect: r,
            radius,
            fill,
        } => {
            h.push(0);
            rect(h, r);
            hash_f32s(h, &[*radius]);
            match fill {
                Fill::Solid(c) => hash_f32s(h, &[c.r, c.g, c.b, c.a]),
                Fill::Linear { start, end, stops } => {
                    h.push(stops.len() as u32);
                    hash_f32s(h, &[start.x, start.y, end.x, end.y]);
                    for (o, c) in stops {
                        hash_f32s(h, &[*o, c.r, c.g, c.b, c.a]);
                    }
                }
            }
        }
        DrawOp::Stroke {
            rect: r,
            radius,
            width,
            color: c,
        } => {
            h.push(1);
            rect(h, r);
            hash_f32s(h, &[*radius, *width, c.r, c.g, c.b, c.a]);
        }
        DrawOp::Image { rect: r, image } => {
            h.push(2);
            rect(h, r);
            h.extend([image.raw().index(), image.raw().generation()]);
        }
    }
}

/// Each node's own visible bounds in surface space, clipped, and a fingerprint of
/// everything that decides its pixels: its ops, world transform, clip and effective
/// opacity. A change to a parent's transform, clip or opacity changes every descendant's
/// fingerprint, so damage covers them too.
fn visuals(scene: &Scene) -> Visuals {
    let mut nodes = HashMap::new();
    let mut loose = Fingerprint::new();
    let mut stack: Vec<Frame> = Vec::new();
    for c in &scene.commands {
        match c {
            Command::Push(g) => {
                let (parent_t, parent_clip, parent_opacity) =
                    stack.last().map_or((Transform::IDENTITY, None, 1.0), |f| {
                        (f.to_world, f.clip, f.opacity)
                    });
                let to_world = g.transform.then(parent_t);
                let own_clip = g
                    .clip
                    .map(|r| Rect::bounding(&r.corners().map(|p| to_world.apply(p))));
                let clip = match (parent_clip, own_clip) {
                    (Some(a), Some(b)) => Some(a.intersection(&b).unwrap_or_default()),
                    (a, b) => a.or(b),
                };
                let opacity = parent_opacity * g.opacity;
                let mut fingerprint = Fingerprint::new();
                hash_f32s(&mut fingerprint, &to_world.m);
                hash_f32s(&mut fingerprint, &[opacity]);
                if let Some(r) = clip {
                    hash_f32s(
                        &mut fingerprint,
                        &[r.origin.x, r.origin.y, r.size.width, r.size.height],
                    );
                }
                stack.push(Frame {
                    node: g.node,
                    to_world,
                    clip,
                    opacity,
                    bounds: Rect::default(),
                    fingerprint,
                });
            }
            Command::Draw(op) => {
                // Placed with the innermost group, attributed to the nearest node.
                let Some(inner) = stack.last() else {
                    hash_op(&mut loose, op);
                    continue;
                };
                let (to_world, clip, opacity) = (inner.to_world, inner.clip, inner.opacity);
                let world = Rect::bounding(&op.bounds().corners().map(|p| to_world.apply(p)));
                let visible = match clip {
                    Some(clip) => world.intersection(&clip).unwrap_or_default(),
                    None => world,
                };
                match stack.iter_mut().rev().find(|f| f.node.is_some()) {
                    Some(frame) => {
                        frame.bounds = frame.bounds.union(&visible);
                        hash_f32s(&mut frame.fingerprint, &to_world.m);
                        hash_f32s(&mut frame.fingerprint, &[opacity]);
                        if let Some(r) = clip {
                            hash_f32s(
                                &mut frame.fingerprint,
                                &[r.origin.x, r.origin.y, r.size.width, r.size.height],
                            );
                        }
                        hash_op(&mut frame.fingerprint, op);
                    }
                    None => {
                        hash_f32s(&mut loose, &to_world.m);
                        hash_op(&mut loose, op);
                    }
                }
            }
            Command::Pop => {
                if let Some(f) = stack.pop()
                    && let Some(node) = f.node
                {
                    nodes.insert(
                        node,
                        Visual {
                            bounds: f.bounds,
                            fingerprint: f.fingerprint,
                        },
                    );
                }
            }
        }
    }
    Visuals { nodes, loose }
}
