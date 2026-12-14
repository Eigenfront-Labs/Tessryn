//! Deterministic constraint layout for Tessryn (PRD §7).
//!
//! - [`Constraints`] are validated: NaN, negative values, infinite minimums and a
//!   maximum below its minimum are rejected. Unbounded axes are explicit.
//! - A [`LayoutSpec`] is a kind ([`LayoutKind`]: box, row, column, spacer, text, scroll
//!   or lazy column) plus ordered [`Modifier`]s, outermost first.
//! - A [`LayoutTree`] keeps each node's last measurement and measures again only nodes
//!   that changed, sit above a change, or get different constraints. Each pass reports
//!   how many nodes it measured and which nodes moved.
//! - Mistakes such as filling an unbounded axis produce [`LayoutDiagnostic`]s with stable
//!   codes, and layout falls back safely instead of failing.
//! - Hit testing inverts each node's transform, so rotated and scaled nodes are hit
//!   where they are drawn, and clipping nodes hide children outside them.
//! - Text is measured through the [`TextMeasurer`] interface. [`FixedAdvance`] is a
//!   deterministic stand-in until the text service (B09).
//!
//! Layout does no I/O and keeps fractional logical units; rounding to pixels happens
//! when drawing.

#![warn(missing_docs)]

mod constraints;
mod engine;
mod spec;
mod text;

pub use constraints::{Constraints, InvalidConstraints};
pub use engine::{Geometry, LayoutDiagnostic, LayoutPass, LayoutTree};
pub use spec::{Align2, Arrange, CrossAlign, LayoutKind, LayoutSpec, Linear, Modifier};
pub use text::{FixedAdvance, TextMeasurer, TextMetrics, TextStyle};

use tessryn_types::DiagnosticLevel::{Error, Warning};

/// Every diagnostic code layout emits. Layout always finishes, using a safe fallback.
pub const DIAGNOSTICS: &[tessryn_types::DiagnosticDoc] = &[
    tessryn_types::DiagnosticDoc {
        code: "layout.fill-in-unbounded",
        level: Warning,
        summary: "A node asked to fill an axis that has no maximum, so the fill was ignored.",
        fix: "Give the parent a bounded size on that axis, or use a fixed size instead of fill.",
    },
    tessryn_types::DiagnosticDoc {
        code: "layout.weight-in-unbounded",
        level: Warning,
        summary: "A row or column has weighted children but no maximum on its main axis, so the weights were ignored.",
        fix: "Bound the row's width or the column's height, or remove the weights.",
    },
    tessryn_types::DiagnosticDoc {
        code: "layout.scroll-unbounded",
        level: Warning,
        summary: "A scroll container or lazy column got an unbounded height, so it can't scroll.",
        fix: "Give the scroll container a fixed or filled height inside a bounded parent.",
    },
    tessryn_types::DiagnosticDoc {
        code: "layout.invalid-modifier",
        level: Error,
        summary: "A padding or size modifier had a negative, NaN or infinite value, so it was ignored.",
        fix: "Pass finite, non-negative lengths to padding and size modifiers.",
    },
    tessryn_types::DiagnosticDoc {
        code: "layout.invalid-text-style",
        level: Error,
        summary: "Text had a zero, negative or non-finite font size or line height, so it was laid out as empty.",
        fix: "Use a positive font size and line height.",
    },
];
