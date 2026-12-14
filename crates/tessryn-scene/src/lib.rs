//! The backend-neutral scene for Tessryn (PRD §8.1, ADR-002).
//!
//! - Each node paints a [`Drawing`]: ordered [`DrawOp`]s (rounded rectangles with solid
//!   or linear-gradient fills, outlines, images) and a group opacity.
//! - The composer assembles drawings into an immutable [`Scene`] of [`Command`]s: groups
//!   with a transform, an optional clip and an opacity, and the draws inside them. Scenes
//!   use logical units, straight-alpha sRGB colours and generation-checked [`ImageId`]s,
//!   never GPU handles, and carry a format version ([`SCENE_VERSION`]).
//! - [`Scene::damage`] compares two scenes and returns the area that changed, or
//!   [`Damage::Full`] when it can't bound the change, so damage is never underestimated.
//! - [`ReferenceRenderer`] is a slow CPU renderer that defines the expected pixels. GPU
//!   backends (B07) will be compared against it with documented tolerances. It refuses
//!   scenes that name removed images instead of drawing whatever reused the slot.
//!
//! Glyph runs and paths are not in the format yet: text drawing arrives with the text
//! service (B09).

#![warn(missing_docs)]

mod draw;
mod image;
mod raster;
mod scene;

pub use draw::{Color, DrawOp, Drawing, Fill};
pub use image::{Image, ImageStore, InvalidImage, OverBudget};
pub use raster::{Pixmap, ReferenceRenderer, RenderError};
pub use scene::{
    Command, DAMAGE_MARGIN, Damage, Group, SCENE_VERSION, Scene, SceneBuilder, SceneError,
};
pub use tessryn_types::ImageId;
