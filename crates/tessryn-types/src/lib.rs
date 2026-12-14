//! Shared value types for Tessryn.
//!
//! - [`Arena`] stores values under generation-checked IDs. Removing a value bumps its
//!   slot's generation, so an old ID can never reach the value that reuses the slot
//!   (PRD §6.2). A slot whose generation would wrap around is retired instead.
//! - [`NodeId`] is the ID of a retained UI node: `(index, generation)`.
//! - [`reconcile`] matches a new list of child keys against the current children, so
//!   keyed children keep their identity when they move and duplicate keys are rejected.
//!
//! This crate has no dependencies and no platform code.

#![warn(missing_docs)]

mod arena;
mod keyed;

pub use arena::{Arena, ArenaId, NodeId, RawId};
pub use keyed::{DuplicateKeys, Placement, Reconciliation, reconcile};
