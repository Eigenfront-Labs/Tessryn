use serde_json::Value;

use crate::{Diagnostic, DiagnosticCode, Severity, SourceSpan};

/// Codes the Cargo adapter produces besides the compiler's own.
pub const CARGO_CODES: &[&str] = &[
    "rustc.compile-error",
    "rustc.compile-warning",
    "cargo.malformed-message",
];

/// Turns a compiler code or lint name into a Tessryn code: `E0308` becomes
/// `rustc.e0308`, `unused_variables` becomes `rustc.unused-variables` and
/// `clippy::needless_return` becomes `clippy.needless-return`.
fn map_code(code: Option<&str>, severity: Severity) -> DiagnosticCode {
    let fallback = || {
        let name = if severity == Severity::Error {
            "rustc.compile-error"
        } else {
            "rustc.compile-warning"
        };
        DiagnosticCode::new(name).expect("valid")
    };
    let Some(code) = code else { return fallback() };
    let (namespace, name) = match code.split_once("::") {
        Some((tool, lint)) => (tool, lint),
        None => ("rustc", code),
    };
    let name: String = name
        .chars()
        .map(|c| {
            if c == '_' {
                '-'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    DiagnosticCode::new(format!("{namespace}.{name}")).unwrap_or_else(|_| fallback())
}

/// Makes an absolute path relative to the workspace root when it lies inside it.
fn relative(file: &str, root: Option<&str>) -> String {
    match root.map(|r| r.trim_end_matches('/')) {
        Some(r) if !r.is_empty() => file
            .strip_prefix(r)
            .map_or(file, |f| f.trim_start_matches('/'))
            .to_owned(),
        _ => file.to_owned(),
    }
}

fn one(msg: &Value, root: Option<&str>) -> Option<Diagnostic> {
    let severity = match msg.get("level")?.as_str()? {
        l if l.starts_with("error") => Severity::Error,
        "warning" => Severity::Warning,
        _ => Severity::Info,
    };
    let spans = msg.get("spans")?.as_array()?;
    // Summary lines such as "aborting due to 1 previous error" have no span; skip them.
    let primary = spans
        .iter()
        .find(|s| s.get("is_primary").and_then(Value::as_bool) == Some(true))?;
    let code = msg
        .get("code")
        .and_then(|c| c.get("code"))
        .and_then(Value::as_str);
    let mut d = Diagnostic::new(
        map_code(code, severity),
        severity,
        msg.get("message")?.as_str()?,
    );
    let num = |k: &str| {
        primary
            .get(k)
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
    };
    d.source = Some(SourceSpan {
        file: relative(primary.get("file_name")?.as_str()?, root),
        line: num("line_start")?,
        column: num("column_start")?,
    });
    d.phase = Some("compile".into());
    let children = msg
        .get("children")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let help = children
        .iter()
        .find(|c| c.get("level").and_then(Value::as_str) == Some("help"));
    d.hint = help.and_then(|h| {
        let text = h.get("message")?.as_str()?.to_owned();
        let replacement = h.get("spans").and_then(Value::as_array).and_then(|s| {
            s.iter()
                .find_map(|s| s.get("suggested_replacement").and_then(Value::as_str))
        });
        Some(match replacement {
            Some(r) => format!("{text}: `{r}`"),
            None => text,
        })
    });
    if let Some(label) = primary.get("label").and_then(Value::as_str) {
        d.details = serde_json::json!({ "label": label });
    }
    Some(d)
}

/// Reads the output of `cargo build --message-format=json` (one JSON object per line)
/// and returns the compiler's errors and warnings as Tessryn [`Diagnostic`]s with source
/// spans, so tools see compile errors in the same shape as runtime diagnostics.
///
/// Lines that aren't compiler messages, such as build-script and artifact notices, are
/// skipped, as are summary messages with no source span. A line that isn't JSON becomes
/// a `cargo.malformed-message` warning rather than being dropped silently. Paths inside
/// `workspace_root` are made relative to it.
pub fn diagnostics_from_cargo(output: &str, workspace_root: Option<&str>) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (i, line) in output.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            let mut d = Diagnostic::new(
                DiagnosticCode::new("cargo.malformed-message").expect("valid"),
                Severity::Warning,
                format!("line {} of the Cargo output is not JSON", i + 1),
            );
            d.hint = Some(
                "Run cargo with --message-format=json and pass its standard output unchanged"
                    .into(),
            );
            out.push(d);
            continue;
        };
        if value.get("reason").and_then(Value::as_str) != Some("compiler-message") {
            continue;
        }
        if let Some(d) = value.get("message").and_then(|m| one(m, workspace_root)) {
            out.push(d);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_compiler_codes_and_lints() {
        assert_eq!(
            map_code(Some("E0308"), Severity::Error).as_str(),
            "rustc.e0308"
        );
        assert_eq!(
            map_code(Some("unused_variables"), Severity::Warning).as_str(),
            "rustc.unused-variables"
        );
        assert_eq!(
            map_code(Some("clippy::needless_return"), Severity::Warning).as_str(),
            "clippy.needless-return"
        );
        assert_eq!(
            map_code(None, Severity::Error).as_str(),
            "rustc.compile-error"
        );
        assert_eq!(
            map_code(Some("weird__code"), Severity::Warning).as_str(),
            "rustc.compile-warning",
            "falls back when the name can't be a code"
        );
        assert_eq!(relative("/w/s/src/main.rs", Some("/w/s/")), "src/main.rs");
        assert_eq!(relative("/elsewhere/x.rs", Some("/w/s")), "/elsewhere/x.rs");
    }
}
