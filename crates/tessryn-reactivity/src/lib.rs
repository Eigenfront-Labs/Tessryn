//! Owner-scoped signals, memos and effects for Tessryn (PRD §6.1–6.2).
//!
//! - A [`Runtime`] owns every reactive value. There is no global singleton: code gets the
//!   runtime explicitly, and the runtime is single-threaded (it belongs to the UI owner).
//! - Every [`Signal`], [`Memo`] and [`Effect`] belongs to a [`ScopeId`]. Disposing a scope
//!   disposes its child scopes, runs their cleanups, removes their subscriptions and makes
//!   their handles stale. Stale handles return [`ReactiveError::StaleHandle`]; they never
//!   reach a value that reused the slot.
//! - Reads inside a memo or effect are tracked. Each rerun replaces the dependency set,
//!   so dependencies that a branch stops reading stop causing reruns.
//! - Writes are equality-aware: setting an equal value changes nothing. Memos are lazy
//!   and equality-aware too, so an unchanged memo doesn't rerun what reads it.
//! - Writes are grouped into transactions with [`Runtime::batch`]. Effects run once per
//!   transaction, after it commits, in creation order.
//! - Memos must be pure: writing a signal while a memo computes is rejected, and a memo
//!   that reads itself, directly or indirectly, reports a cycle.
//! - A [`Watcher`] records what a read-only closure read, then calls back when any of it
//!   changes. The frame scheduler in `tessryn-core` uses watchers for phase dirty flags.
//!
//! ```
//! use tessryn_reactivity::Runtime;
//!
//! let rt = Runtime::new();
//! let root = rt.root_scope();
//! let count = rt.signal(root, 1).unwrap();
//! let doubled = rt.memo(root, move |rt| rt.get(count) * 2).unwrap();
//! assert_eq!(rt.get(doubled), 2);
//!
//! rt.set(count, 5).unwrap();
//! assert_eq!(rt.get(doubled), 10);
//!
//! rt.dispose_scope(root).unwrap();
//! assert!(rt.try_get(count).is_err(), "handles are stale after their scope is disposed");
//! ```

#![warn(missing_docs)]

mod error;
mod runtime;

pub use error::ReactiveError;

use tessryn_types::DiagnosticLevel::Error;

/// The diagnostic codes [`ReactiveError::code`] returns, documented for `docs/diagnostics.md`.
pub const DIAGNOSTICS: &[tessryn_types::DiagnosticDoc] = &[
    tessryn_types::DiagnosticDoc {
        code: "reactive.stale-handle",
        level: Error,
        summary: "A signal, memo or effect handle was used after its scope was disposed.",
        fix: "Keep handles only as long as the scope that created them, or create them in a longer-lived scope.",
    },
    tessryn_types::DiagnosticDoc {
        code: "reactive.cycle",
        level: Error,
        summary: "A memo reads its own value, directly or through other memos.",
        fix: "Break the loop: compute the value from signals the memo doesn't derive.",
    },
    tessryn_types::DiagnosticDoc {
        code: "reactive.write-in-derived",
        level: Error,
        summary: "A signal was written while a memo was computing; memos must be pure.",
        fix: "Move the write into an effect or an event handler.",
    },
    tessryn_types::DiagnosticDoc {
        code: "reactive.effect-loop",
        level: Error,
        summary: "Effects kept triggering each other, so the runtime stopped them.",
        fix: "Make each effect's write stop changing the value it reads, or merge the effects.",
    },
];
pub use runtime::{Effect, Handle, Memo, Readable, Runtime, ScopeId, Signal, Stats, Watcher};
