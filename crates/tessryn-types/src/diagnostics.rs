/// How serious a documented diagnostic is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiagnosticLevel {
    /// Something failed or was refused.
    Error,
    /// Work continued with a fallback, but the code is probably wrong.
    Warning,
}

impl DiagnosticLevel {
    /// `"error"` or `"warning"`, as in the JSON contracts.
    pub fn as_str(self) -> &'static str {
        match self {
            DiagnosticLevel::Error => "error",
            DiagnosticLevel::Warning => "warning",
        }
    }
}

/// The documentation for one stable diagnostic code (PRD §18.3).
///
/// Each crate lists the codes it emits in a `DIAGNOSTICS` constant next to the code that
/// emits them. The registry tool collects these lists into `docs/diagnostics.md`, and a
/// test fails if a crate emits a code that isn't listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiagnosticDoc {
    /// The stable code, such as `layout.fill-in-unbounded`.
    pub code: &'static str,
    /// How serious it is.
    pub level: DiagnosticLevel,
    /// What happened, in one sentence.
    pub summary: &'static str,
    /// How to fix it, in one sentence.
    pub fix: &'static str,
}
