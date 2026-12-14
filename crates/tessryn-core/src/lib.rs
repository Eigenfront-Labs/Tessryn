//! Platform-independent core of Tessryn: composition and frame scheduling (PRD §6.1–6.4).
//!
//! A [`Composer`] owns the reactive runtime and the retained node tree. App code describes
//! nodes through an explicit [`ComposeCx`]; there are no macros yet. Each node can have
//! layout, paint and semantics work, and each kind of work tracks what it reads on its
//! own, so a change marks only the phases that read it:
//!
//! - a value read only in paint repaints, with no composition or layout;
//! - a value read only in semantics updates semantics, and no scene changes;
//! - a value read in composition reconciles that node's children, then lays out and
//!   paints what it mounted.
//!
//! The host calls [`Composer::frame`] only when [`Composer::needs_frame`] says there is
//! work, or when the [`frame waker`](Composer::set_frame_waker) fires, so a static
//! screen requests no frames. Composition, layout, paint and semantics are read-only:
//! writing state there is rejected with a diagnostic. Effects start after the frame
//! commits and are cancelled with their node. Messages from other threads arrive through
//! a bounded queue and are dropped if their node is gone.
//!
//! Current limits:
//!
//! - Recomposing a node reruns its whole subtree, including every layout, paint and
//!   semantics function in it, because new closures can't be compared with old ones.
//!   Skipping unchanged children needs comparable inputs and comes later.
//! - Each frame that changes something visible commits an immutable [`scene::Scene`]
//!   and reports the damaged area, so a renderer redraws only what changed.
//!
//! ```
//! use tessryn_core::scene::{Color, Drawing};
//! use tessryn_core::{Composer, FrameTime, Rect};
//!
//! let mut ui = Composer::new(|cx| {
//!     let color = cx.remember(|| Color::rgb8(0x1f, 0x6f, 0x6b));
//!     cx.node("Box")
//!         .paint(move |rt, size| Drawing::new().rect(Rect::from_size(size), rt.get(color)))
//!         .mount();
//! });
//! let first = ui.frame(FrameTime::ZERO);
//! assert_eq!((first.composed, first.mounted, first.painted), (1, 1, 1));
//! assert!(!ui.needs_frame(), "nothing to do until something changes");
//! ```

#![warn(missing_docs)]

mod clock;
mod composer;
mod message;

pub use clock::{FrameTime, VirtualClock};
pub use composer::{
    ComposeCx, Composer, CoreDiagnostic, FrameReport, Key, LazyList, NodeBuilder, Phase,
};
pub use message::{SendError, Sender};
pub use tessryn_layout as layout;
pub use tessryn_reactivity::{ReactiveError, Runtime, ScopeId, Signal};
pub use tessryn_scene as scene;
pub use tessryn_semantics as semantics;
pub use tessryn_types::{NodeId, Point, Rect, Size};
