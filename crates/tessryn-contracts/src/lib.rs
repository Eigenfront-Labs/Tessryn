//! Versioned JSON contracts shared by Tessryn's development tools.
//!
//! Every machine-readable output of the planned `tessryn` CLI, inspector and verifier is
//! wrapped in an [`Envelope`] that names its [`SchemaVersion`], a machine-readable
//! [`Status`] and any [`Diagnostic`]s. Acceptance checks report a [`RequirementResult`]
//! whose [`Verdict`] is `pass` only with evidence attached.
//!
//! Readers follow PRD §19: unknown optional fields are tolerated, while an unsupported
//! schema version or a missing required field fails closed with a stable
//! [`ContractError`] code.
//!
//! This crate belongs to the development plane (see `tools/layers.json`): crates that
//! ship inside apps must not depend on it.
//!
//! ```
//! use tessryn_contracts::{parse_envelope, Envelope, Status};
//!
//! let reply = Envelope::ok("r1", "abc123", "aarch64-apple-darwin", serde_json::json!({ "components": 0 }));
//! let json = reply.to_json().unwrap();
//! let back: Envelope<serde_json::Value> = parse_envelope(&json).unwrap();
//! assert_eq!(back.status, Status::Ok);
//! assert_eq!(back, reply);
//! ```

#![warn(missing_docs)]

mod diagnostic;
mod envelope;
mod error;
mod verdict;
mod version;

pub use diagnostic::{Diagnostic, DiagnosticCode, InvalidDiagnosticCode, Severity, SourceSpan};
pub use envelope::{Envelope, Status, parse_envelope};
pub use error::{ContractError, ERROR_CODES};
pub use verdict::{Evidence, RequirementResult, Verdict, parse_requirement_result};
pub use version::{InvalidSchemaVersion, SchemaVersion};
