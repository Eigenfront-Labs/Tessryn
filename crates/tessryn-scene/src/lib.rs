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

use tessryn_types::DiagnosticLevel::Error;

/// Every diagnostic code the scene, image store and reference renderer report.
pub const DIAGNOSTICS: &[tessryn_types::DiagnosticDoc] = &[
    tessryn_types::DiagnosticDoc {
        code: "scene.invalid",
        level: Error,
        summary: "A drawing had non-finite geometry, a negative size, an opacity outside 0 to 1, or unbalanced groups; the previous scene was kept.",
        fix: "Check the values the paint function returns.",
    },
    tessryn_types::DiagnosticDoc {
        code: "image.invalid",
        level: Error,
        summary: "Image pixel data didn't match its width and height.",
        fix: "Pass exactly width x height x 4 bytes of RGBA8 data.",
    },
    tessryn_types::DiagnosticDoc {
        code: "image.over-budget",
        level: Error,
        summary: "Adding an image would exceed the image store's byte budget.",
        fix: "Remove unused images first, or raise the budget deliberately.",
    },
    tessryn_types::DiagnosticDoc {
        code: "render.stale-resource",
        level: Error,
        summary: "A scene names an image that was removed; nothing was drawn.",
        fix: "Rebuild the scene after removing an image, or keep the image until no scene uses it.",
    },
    tessryn_types::DiagnosticDoc {
        code: "render.target-size",
        level: Error,
        summary: "The render target's pixel size doesn't match the scene at the renderer's scale.",
        fix: "Create the target with the size the renderer reports for the scene.",
    },
];
