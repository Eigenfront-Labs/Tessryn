use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{ContractError, Diagnostic, SchemaVersion};

/// The machine-readable outcome of a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// The request succeeded and `data` holds the result.
    Ok,
    /// The request failed. Diagnostics explain why.
    Error,
    /// The request couldn't run, for example because a device or tool is missing.
    /// Never treated as success.
    Blocked,
}

impl Status {
    /// The status as written in JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Error => "error",
            Self::Blocked => "blocked",
        }
    }
}

/// The wrapper around every tool reply (PRD §18.6 and §19).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope<T> {
    /// The schema version the document was written with.
    pub schema_version: SchemaVersion,
    /// Echoes the caller's request ID.
    pub request_id: String,
    /// The outcome.
    pub status: Status,
    /// The source revision of the SDK that produced the reply.
    pub sdk_revision: String,
    /// The target triple or host the reply is about.
    pub target: String,
    /// The capabilities available to the caller, such as `registry` or `headless-test`.
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// The command-specific payload.
    pub data: T,
    /// Diagnostics about the request. Required when `status` is `error` or `blocked`.
    #[serde(default)]
    pub diagnostics: Vec<Diagnostic>,
    /// Where to continue a paged result, or `null` when the result is complete.
    #[serde(default)]
    pub next_cursor: Option<String>,
}

impl<T> Envelope<T> {
    /// A successful reply at the current schema version, with no diagnostics.
    pub fn ok(
        request_id: impl Into<String>,
        sdk_revision: impl Into<String>,
        target: impl Into<String>,
        data: T,
    ) -> Self {
        Self {
            schema_version: SchemaVersion::CURRENT,
            request_id: request_id.into(),
            status: Status::Ok,
            sdk_revision: sdk_revision.into(),
            target: target.into(),
            capabilities: Vec::new(),
            data,
            diagnostics: Vec::new(),
            next_cursor: None,
        }
    }

    /// Checks rules the type system can't: an `error` or `blocked` reply must explain itself.
    pub fn validate(&self) -> Result<(), ContractError> {
        if self.status != Status::Ok && self.diagnostics.is_empty() {
            return Err(ContractError::StatusWithoutDiagnostic {
                status: self.status,
            });
        }
        Ok(())
    }
}

impl<T: Serialize> Envelope<T> {
    /// Serializes after checking [`validate`](Self::validate), so invalid replies are never written.
    pub fn to_json(&self) -> Result<String, ContractError> {
        self.validate()?;
        serde_json::to_string(self).map_err(|e| ContractError::InvalidDocument {
            message: e.to_string(),
        })
    }
}

/// Reads the schema version first, so a document from an unsupported version fails with
/// `contract.unsupported-version` rather than a confusing field error.
pub(crate) fn check_version(value: &serde_json::Value) -> Result<(), ContractError> {
    let raw = value
        .get("schema_version")
        .ok_or(ContractError::MissingField {
            field: "schema_version",
        })?;
    let text = raw.as_str().ok_or_else(|| ContractError::InvalidField {
        field: "schema_version",
        message: "expected a string such as \"0.1\"".into(),
    })?;
    let found: SchemaVersion =
        text.parse().map_err(
            |e: crate::InvalidSchemaVersion| ContractError::InvalidField {
                field: "schema_version",
                message: e.to_string(),
            },
        )?;
    if SchemaVersion::CURRENT.can_read(found) {
        Ok(())
    } else {
        Err(ContractError::UnsupportedVersion {
            found,
            supported: SchemaVersion::CURRENT,
        })
    }
}

/// Parses and validates an envelope. Unknown fields are ignored; an unsupported version,
/// a missing required field or an unexplained failure status is rejected.
pub fn parse_envelope<T: DeserializeOwned>(json: &str) -> Result<Envelope<T>, ContractError> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| ContractError::MalformedJson {
            message: e.to_string(),
        })?;
    if !value.is_object() {
        return Err(ContractError::InvalidDocument {
            message: "expected a JSON object".into(),
        });
    }
    check_version(&value)?;
    let envelope: Envelope<T> =
        serde_json::from_value(value).map_err(|e| ContractError::InvalidDocument {
            message: e.to_string(),
        })?;
    envelope.validate()?;
    Ok(envelope)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DiagnosticCode, Severity};

    #[test]
    fn refuses_to_write_an_unexplained_failure() {
        let mut e = Envelope::ok("r1", "abc", "host", ());
        e.status = Status::Blocked;
        assert_eq!(
            e.to_json().unwrap_err().code(),
            "contract.status-without-diagnostic"
        );
        e.diagnostics.push(Diagnostic::new(
            DiagnosticCode::new("device.not-connected").unwrap(),
            Severity::Error,
            "No device",
        ));
        assert!(e.to_json().is_ok());
    }

    #[test]
    fn rejects_a_non_object_document() {
        assert_eq!(
            parse_envelope::<()>("[1, 2]").unwrap_err().code(),
            "contract.invalid-document"
        );
    }
}
