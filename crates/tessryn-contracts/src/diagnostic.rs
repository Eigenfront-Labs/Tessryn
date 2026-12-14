use std::fmt;

use serde::{Deserialize, Serialize};

/// A stable, namespaced diagnostic code such as `contract.unsupported-version`.
///
/// Codes are two or more dot-separated segments of lowercase ASCII letters and digits,
/// with single hyphens inside a segment, at most 96 bytes long. Tools match on the code;
/// the human message may change between releases (PRD §18.3).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DiagnosticCode(String);

/// A string that doesn't follow the diagnostic code format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidDiagnosticCode(pub String);

impl fmt::Display for InvalidDiagnosticCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} is not a diagnostic code; expected dot-separated lowercase segments, such as \"layout.unbounded-child\"",
            self.0
        )
    }
}

impl std::error::Error for InvalidDiagnosticCode {}

fn valid_segment(seg: &str) -> bool {
    !seg.is_empty()
        && seg.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

impl DiagnosticCode {
    /// Longest code accepted, in bytes.
    pub const MAX_LEN: usize = 96;

    /// Validates and wraps a code.
    pub fn new(code: impl Into<String>) -> Result<Self, InvalidDiagnosticCode> {
        let code = code.into();
        let mut segments = code.split('.');
        let ok = code.len() <= Self::MAX_LEN
            && segments.clone().count() >= 2
            && segments.all(valid_segment);
        if ok {
            Ok(Self(code))
        } else {
            Err(InvalidDiagnosticCode(code))
        }
    }

    /// The code as a string.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The first segment, which names the subsystem that owns the code.
    pub fn namespace(&self) -> &str {
        self.0.split('.').next().unwrap_or_default()
    }
}

impl TryFrom<String> for DiagnosticCode {
    type Error = InvalidDiagnosticCode;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::new(s)
    }
}

impl From<DiagnosticCode> for String {
    fn from(code: DiagnosticCode) -> Self {
        code.0
    }
}

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// How serious a diagnostic is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// The operation failed or its result can't be trusted.
    Error,
    /// The operation succeeded, but something needs attention.
    Warning,
    /// Context that doesn't need action.
    Info,
}

/// A location in source code. Lines and columns count from 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceSpan {
    /// Path relative to the workspace root.
    pub file: String,
    /// Line, counting from 1.
    pub line: u32,
    /// Column, counting from 1.
    pub column: u32,
}

/// One structured diagnostic (PRD §18.3).
///
/// Diagnostics must not carry application data: `details` holds typed facts about the
/// fault, such as constraint values, never user content.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    /// Stable code that tools match on.
    pub code: DiagnosticCode,
    /// How serious it is.
    pub severity: Severity,
    /// Human-readable explanation. May change between releases.
    pub message: String,
    /// Where in source the fault comes from, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceSpan>,
    /// The component involved, such as `tessryn.widgets.Button`, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_id: Option<String>,
    /// The frame phase involved, such as `layout`, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    /// A suggested fix, when one is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// Typed facts about the fault. `null` when there are none.
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub details: serde_json::Value,
}

impl Diagnostic {
    /// A diagnostic with only a code, severity and message.
    pub fn new(code: DiagnosticCode, severity: Severity, message: impl Into<String>) -> Self {
        Self {
            code,
            severity,
            message: message.into(),
            source: None,
            component_id: None,
            phase: None,
            hint: None,
            details: serde_json::Value::Null,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_namespaced_codes() {
        for ok in [
            "contract.malformed-json",
            "layout.unbounded-child",
            "render.gpu.device-lost",
            "a.b",
            "x1.y2-z3",
        ] {
            assert!(DiagnosticCode::new(ok).is_ok(), "{ok:?} should be accepted");
        }
        assert_eq!(
            DiagnosticCode::new("render.gpu.device-lost")
                .unwrap()
                .namespace(),
            "render"
        );
    }

    #[test]
    fn rejects_malformed_codes() {
        let long = format!("a.{}", "b".repeat(DiagnosticCode::MAX_LEN));
        for bad in [
            "",
            "contract",
            "Contract.bad",
            "contract..x",
            "contract.-x",
            "contract.x-",
            "contract.x--y",
            "contract.x_y",
            "contract.x y",
            ".x",
            "x.",
            long.as_str(),
        ] {
            assert!(
                DiagnosticCode::new(bad).is_err(),
                "{bad:?} should be rejected"
            );
        }
    }

    #[test]
    fn optional_fields_are_left_out_of_json() {
        let d = Diagnostic::new(
            DiagnosticCode::new("layout.unbounded-child").unwrap(),
            Severity::Warning,
            "Child has no width bound",
        );
        let json = serde_json::to_value(&d).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "code": "layout.unbounded-child", "severity": "warning", "message": "Child has no width bound" })
        );
    }
}
