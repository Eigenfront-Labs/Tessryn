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

mod cargo;
mod diagnostic;
mod envelope;
mod error;
mod inspect;
mod registry;
mod report;
mod verdict;
mod version;

pub use cargo::{CARGO_CODES, diagnostics_from_cargo};
pub use diagnostic::{Diagnostic, DiagnosticCode, InvalidDiagnosticCode, Severity, SourceSpan};
pub use envelope::{Envelope, Status, parse_envelope};
pub use error::{ContractError, ERROR_CODES};
pub use inspect::{
    FrameCounters, InspectCapability, InspectorPage, KeyInfo, NodeInfo, REDACTED, RectInfo,
    SNAPSHOT_CODES, SemanticsInfo, parse_inspector_page,
};
pub use registry::{
    ComponentContract, EventContract, PropContract, PropKind, REGISTRY_CODES, Registry, Stability,
    parse_registry,
};
pub use report::{
    Provenance, REPORT_CODES, VerdictSummary, VerificationReport, parse_verification_report,
};
pub use verdict::{Evidence, RequirementResult, Verdict, parse_requirement_result};
pub use version::{InvalidSchemaVersion, SchemaVersion};

use tessryn_types::DiagnosticDoc;
use tessryn_types::DiagnosticLevel::{Error, Warning};

/// Documentation for every code this crate reports: [`ERROR_CODES`],
/// [`REGISTRY_CODES`], [`SNAPSHOT_CODES`], [`REPORT_CODES`] and [`CARGO_CODES`].
pub const DIAGNOSTICS: &[DiagnosticDoc] = &[
    DiagnosticDoc {
        code: "contract.malformed-json",
        level: Error,
        summary: "A tool reply or document isn't valid JSON.",
        fix: "Send the tool's standard output unchanged; don't mix logs into it.",
    },
    DiagnosticDoc {
        code: "contract.missing-field",
        level: Error,
        summary: "A field needed to read the document at all, such as schema_version, is missing.",
        fix: "Produce documents with the contract types, which always write required fields.",
    },
    DiagnosticDoc {
        code: "contract.invalid-field",
        level: Error,
        summary: "A required field has an unusable value, such as a malformed schema version.",
        fix: "Check the field against the schema in schemas/README.md.",
    },
    DiagnosticDoc {
        code: "contract.unsupported-version",
        level: Error,
        summary: "The document's schema version is newer or older than this reader supports.",
        fix: "Use tools built from the same SDK revision, or upgrade the reader.",
    },
    DiagnosticDoc {
        code: "contract.invalid-document",
        level: Error,
        summary: "The document doesn't match the schema: a required field is missing or has the wrong type.",
        fix: "Compare the document with the schema and fixtures in schemas/v0.1.",
    },
    DiagnosticDoc {
        code: "contract.pass-without-evidence",
        level: Error,
        summary: "A requirement claims pass with no evidence attached.",
        fix: "Attach the test, log or artifact that shows the requirement passed, or report not-run.",
    },
    DiagnosticDoc {
        code: "contract.status-without-diagnostic",
        level: Error,
        summary: "A reply says error or blocked without a diagnostic explaining why.",
        fix: "Add a diagnostic naming the cause of the failure or block.",
    },
    DiagnosticDoc {
        code: "registry.invalid-id",
        level: Error,
        summary: "A component ID doesn't look like tessryn.widgets.Button.",
        fix: "Use a lowercase dotted namespace followed by the type name.",
    },
    DiagnosticDoc {
        code: "registry.duplicate-component",
        level: Error,
        summary: "Two components share an ID.",
        fix: "Give each public component its own ID.",
    },
    DiagnosticDoc {
        code: "registry.duplicate-member",
        level: Error,
        summary: "A component declares the same prop or event name twice.",
        fix: "Rename one of the members.",
    },
    DiagnosticDoc {
        code: "registry.missing-summary",
        level: Error,
        summary: "A public component, prop or event has no doc comment.",
        fix: "Add a doc comment; the registry uses it as the summary agents read.",
    },
    DiagnosticDoc {
        code: "registry.bad-default",
        level: Error,
        summary: "A required prop has a default, or an optional prop's default doesn't match its kind.",
        fix: "Required props take no default; give optional props a default of their declared kind.",
    },
    DiagnosticDoc {
        code: "registry.bad-event-name",
        level: Error,
        summary: "An event name doesn't start with on_.",
        fix: "Name events on_something, such as on_tap.",
    },
    DiagnosticDoc {
        code: "snapshot.value-without-capability",
        level: Error,
        summary: "An inspector page shows a field value or text key although the session lacks the values capability.",
        fix: "Leave values out unless the session was granted the values capability.",
    },
    DiagnosticDoc {
        code: "snapshot.unredacted-sensitive",
        level: Error,
        summary: "An inspector page shows the label or value of a node marked sensitive.",
        fix: "Replace a sensitive node's label and value with [redacted].",
    },
    DiagnosticDoc {
        code: "snapshot.duplicate-node",
        level: Error,
        summary: "An inspector page lists the same node twice.",
        fix: "Walk the tree once per snapshot.",
    },
    DiagnosticDoc {
        code: "snapshot.cursor-mismatch",
        level: Error,
        summary: "An inspector page says it is partial without a next cursor, or the reverse.",
        fix: "Set partial exactly when a next cursor is returned.",
    },
    DiagnosticDoc {
        code: "report.duplicate-requirement",
        level: Error,
        summary: "A verification report lists the same requirement twice.",
        fix: "Give each requirement in the manifest a unique ID.",
    },
    DiagnosticDoc {
        code: "report.summary-mismatch",
        level: Error,
        summary: "A verification report's summary doesn't match its results.",
        fix: "Compute the summary from the results; never write it separately.",
    },
    DiagnosticDoc {
        code: "report.status-mismatch",
        level: Error,
        summary: "A verification reply's status isn't the one its verdicts call for, such as ok with a failed requirement.",
        fix: "Use ok only when every requirement passed, error when any failed, and blocked otherwise.",
    },
    DiagnosticDoc {
        code: "rustc.compile-error",
        level: Error,
        summary: "The compiler reported an error without its own code. Errors with a code appear as rustc.<code>, such as rustc.e0308; Clippy lints as clippy.<lint>.",
        fix: "Read the message and source location; run rustc --explain for coded errors.",
    },
    DiagnosticDoc {
        code: "rustc.compile-warning",
        level: Warning,
        summary: "The compiler reported a warning without a lint name. Lints appear as rustc.<lint>, such as rustc.unused-variables.",
        fix: "Read the message and source location.",
    },
    DiagnosticDoc {
        code: "cargo.malformed-message",
        level: Warning,
        summary: "A line of Cargo output wasn't JSON, so it couldn't be read.",
        fix: "Run cargo with --message-format=json and pass its standard output unchanged.",
    },
];

#[cfg(test)]
mod catalogue_tests {
    use super::*;

    #[test]
    fn every_code_is_documented_once() {
        let mut documented: Vec<&str> = DIAGNOSTICS.iter().map(|d| d.code).collect();
        let mut emitted: Vec<&str> = ERROR_CODES
            .iter()
            .chain(REGISTRY_CODES)
            .chain(SNAPSHOT_CODES)
            .chain(REPORT_CODES)
            .chain(CARGO_CODES)
            .copied()
            .collect();
        documented.sort_unstable();
        emitted.sort_unstable();
        assert_eq!(documented, emitted);
    }
}
