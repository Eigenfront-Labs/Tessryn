use std::fmt;

use crate::{Diagnostic, DiagnosticCode, SchemaVersion, Severity, Status};

/// Why a contract document was rejected. Each variant has a stable [`code`](Self::code).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ContractError {
    /// The input isn't JSON.
    MalformedJson {
        /// The parser's explanation.
        message: String,
    },
    /// A field needed before the document can be read at all is missing.
    MissingField {
        /// The missing field.
        field: &'static str,
    },
    /// A field is present but its value is unusable.
    InvalidField {
        /// The field.
        field: &'static str,
        /// What's wrong with it.
        message: String,
    },
    /// The document's schema version can't be read by this crate.
    UnsupportedVersion {
        /// The version in the document.
        found: SchemaVersion,
        /// The version this crate reads.
        supported: SchemaVersion,
    },
    /// The document doesn't match the schema: a required field is missing or has the wrong type.
    InvalidDocument {
        /// The decoder's explanation.
        message: String,
    },
    /// A requirement reports `pass` with no evidence attached.
    PassWithoutEvidence {
        /// The requirement.
        requirement_id: String,
    },
    /// A component registry breaks one of its rules. `code` is one of
    /// [`REGISTRY_CODES`](crate::REGISTRY_CODES).
    InvalidRegistry {
        /// The stable code.
        code: &'static str,
        /// What's wrong, naming the component and member.
        message: String,
    },
    /// An inspector page leaks data its capabilities don't allow or is inconsistent.
    /// `code` is one of [`SNAPSHOT_CODES`](crate::SNAPSHOT_CODES).
    InvalidSnapshot {
        /// The stable code.
        code: &'static str,
        /// What's wrong, naming the node.
        message: String,
    },
    /// A verification report is inconsistent. `code` is one of
    /// [`REPORT_CODES`](crate::REPORT_CODES).
    InvalidReport {
        /// The stable code.
        code: &'static str,
        /// What's wrong.
        message: String,
    },
    /// A reply reports `error` or `blocked` without a diagnostic explaining why.
    StatusWithoutDiagnostic {
        /// The status reported.
        status: Status,
    },
}

/// Every code [`ContractError::code`] can return. Codes are stable: once released, a code
/// keeps its meaning and is never reused.
pub const ERROR_CODES: &[&str] = &[
    "contract.malformed-json",
    "contract.missing-field",
    "contract.invalid-field",
    "contract.unsupported-version",
    "contract.invalid-document",
    "contract.pass-without-evidence",
    "contract.status-without-diagnostic",
];

impl ContractError {
    /// The stable code for this error, one of [`ERROR_CODES`] or
    /// [`REGISTRY_CODES`](crate::REGISTRY_CODES).
    pub fn code(&self) -> &'static str {
        match self {
            Self::MalformedJson { .. } => ERROR_CODES[0],
            Self::MissingField { .. } => ERROR_CODES[1],
            Self::InvalidField { .. } => ERROR_CODES[2],
            Self::UnsupportedVersion { .. } => ERROR_CODES[3],
            Self::InvalidDocument { .. } => ERROR_CODES[4],
            Self::PassWithoutEvidence { .. } => ERROR_CODES[5],
            Self::StatusWithoutDiagnostic { .. } => ERROR_CODES[6],
            Self::InvalidRegistry { code, .. }
            | Self::InvalidSnapshot { code, .. }
            | Self::InvalidReport { code, .. } => code,
        }
    }

    /// This error as an error-severity [`Diagnostic`], for reporting in an envelope.
    pub fn to_diagnostic(&self) -> Diagnostic {
        let code = DiagnosticCode::new(self.code())
            .expect("ERROR_CODES and REGISTRY_CODES are valid diagnostic codes");
        let mut d = Diagnostic::new(code, Severity::Error, self.to_string());
        if let Self::UnsupportedVersion { found, supported } = self {
            d.details = serde_json::json!({ "found": found.to_string(), "supported": supported.to_string() });
        }
        d
    }
}

impl fmt::Display for ContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MalformedJson { message } => write!(f, "input is not valid JSON: {message}"),
            Self::MissingField { field } => write!(f, "required field `{field}` is missing"),
            Self::InvalidField { field, message } => {
                write!(f, "field `{field}` is invalid: {message}")
            }
            Self::UnsupportedVersion { found, supported } => write!(
                f,
                "schema version {found} is not supported; this reader supports {supported}"
            ),
            Self::InvalidDocument { message } => {
                write!(f, "document does not match the schema: {message}")
            }
            Self::PassWithoutEvidence { requirement_id } => write!(
                f,
                "requirement {requirement_id} reports pass without evidence"
            ),
            Self::InvalidRegistry { message, .. } => write!(f, "invalid registry: {message}"),
            Self::InvalidSnapshot { message, .. } => {
                write!(f, "invalid inspector snapshot: {message}")
            }
            Self::InvalidReport { message, .. } => {
                write!(f, "invalid verification report: {message}")
            }
            Self::StatusWithoutDiagnostic { status } => write!(
                f,
                "status `{}` needs at least one diagnostic explaining it",
                status.as_str()
            ),
        }
    }
}

impl std::error::Error for ContractError {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_error_code_is_a_valid_unique_contract_code() {
        let unique: HashSet<_> = ERROR_CODES.iter().collect();
        assert_eq!(unique.len(), ERROR_CODES.len());
        for code in ERROR_CODES {
            assert_eq!(DiagnosticCode::new(*code).unwrap().namespace(), "contract");
        }
    }

    #[test]
    fn unsupported_version_diagnostic_carries_both_versions() {
        let e = ContractError::UnsupportedVersion {
            found: SchemaVersion::new(0, 2),
            supported: SchemaVersion::CURRENT,
        };
        let d = e.to_diagnostic();
        assert_eq!(d.code.as_str(), "contract.unsupported-version");
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(
            d.details,
            serde_json::json!({ "found": "0.2", "supported": "0.1" })
        );
    }
}
