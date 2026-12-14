//! The diagnostic catalogue stays complete and in step with the code (gate M6: "diagnostic
//! codes documented").

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use tessryn_cli::diagnostic_catalog;
use tessryn_contracts::DiagnosticCode;
use tessryn_registry::diagnostics_markdown;

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn codes_are_valid_unique_and_fully_documented() {
    let docs = diagnostic_catalog();
    for pair in docs.windows(2) {
        assert_ne!(
            pair[0].code, pair[1].code,
            "{} is documented twice",
            pair[0].code
        );
    }
    for d in &docs {
        assert!(
            DiagnosticCode::new(d.code).is_ok(),
            "{} is not a valid code",
            d.code
        );
        assert!(
            d.summary.ends_with('.') && d.fix.ends_with('.'),
            "{}: summary and fix should be full sentences",
            d.code
        );
    }
}

#[test]
fn docs_diagnostics_md_is_up_to_date() {
    let path = workspace().join("docs/diagnostics.md");
    let on_disk = fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(
        on_disk,
        diagnostics_markdown(&diagnostic_catalog()),
        "docs/diagnostics.md is stale; run `cargo run -p tessryn-cli -- diagnostics --markdown > docs/diagnostics.md`"
    );
}

/// String literals in a Rust file, outside comments and `#[cfg(test)]` modules.
fn literals(src: &str) -> Vec<String> {
    let code = src.split("#[cfg(test)]").next().unwrap_or_default();
    let mut out = Vec::new();
    for line in code.lines() {
        let t = line.trim_start();
        if t.starts_with("//") {
            continue;
        }
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            if c != '"' {
                continue;
            }
            let mut lit = String::new();
            let mut escaped = false;
            for c in chars.by_ref() {
                match (c, escaped) {
                    ('\\', false) => escaped = true,
                    ('"', false) => break,
                    (c, _) => {
                        lit.push(c);
                        escaped = false;
                    }
                }
            }
            out.push(lit);
        }
    }
    out
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

const NAMESPACES: &[&str] = &[
    "cargo",
    "cli",
    "compose",
    "contract",
    "doctor",
    "frame",
    "image",
    "inspect",
    "layout",
    "phase",
    "reactive",
    "registry",
    "render",
    "report",
    "rustc",
    "scene",
    "semantics",
    "snapshot",
    "test",
    "verify",
];

/// A literal that is a diagnostic code, or starts with one followed by `:` as in an
/// error's display text.
fn as_code(lit: &str) -> Option<&str> {
    let head = lit.split(':').next()?;
    let ns = head.split('.').next()?;
    (NAMESPACES.contains(&ns) && DiagnosticCode::new(head).is_ok()).then_some(head)
}

/// Every code that appears in library source must be documented, and every documented
/// code must appear somewhere besides its own documentation entry.
#[test]
fn every_code_in_the_source_is_documented_and_used() {
    let mut files = Vec::new();
    for entry in fs::read_dir(workspace().join("crates")).unwrap().flatten() {
        rust_files(&entry.path().join("src"), &mut files);
    }
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for file in &files {
        for lit in literals(&fs::read_to_string(file).unwrap()) {
            if let Some(code) = as_code(&lit) {
                *seen.entry(code.to_owned()).or_default() += 1;
            }
        }
    }
    let documented: BTreeMap<&str, ()> =
        diagnostic_catalog().iter().map(|d| (d.code, ())).collect();
    let undocumented: Vec<_> = seen
        .keys()
        .filter(|c| !documented.contains_key(c.as_str()))
        .collect();
    assert!(
        undocumented.is_empty(),
        "codes used in source but not documented in a DIAGNOSTICS list: {undocumented:?}"
    );
    let unused: Vec<_> = documented
        .keys()
        .filter(|c| seen.get(**c).copied().unwrap_or(0) < 2)
        .collect();
    assert!(
        unused.is_empty(),
        "documented codes that nothing emits: {unused:?}"
    );
}

#[test]
fn the_scanner_finds_codes_in_display_text_and_skips_comments() {
    let src = r#"
        // "layout.commented-out"
        write!(f, "render.stale-resource: image {id} was removed");
        let x = "such as \"layout.example\" in prose";
        #[cfg(test)]
        mod tests { "layout.only-in-tests" }
    "#;
    let codes: Vec<String> = literals(src)
        .iter()
        .filter_map(|l| as_code(l))
        .map(str::to_owned)
        .collect();
    assert_eq!(codes, ["render.stale-resource"]);
}

/// Field paths and other dotted names that look like codes but aren't.
const NOT_CODES: &[&str] = &["evidence.kind"];

/// The scanner only finds codes in the namespaces above, so a new namespace would be
/// invisible to it. Any literal shaped like a code must use a known namespace or be
/// listed as not a code.
#[test]
fn every_code_shaped_literal_uses_a_known_namespace() {
    let mut files = Vec::new();
    for entry in fs::read_dir(workspace().join("crates")).unwrap().flatten() {
        rust_files(&entry.path().join("src"), &mut files);
    }
    let mut unknown = Vec::new();
    for file in &files {
        for lit in literals(&fs::read_to_string(file).unwrap()) {
            let head = lit.split(':').next().unwrap_or_default();
            let is_file = [".toml", ".json", ".md", ".rs", ".lock", ".wgsl"]
                .iter()
                .any(|ext| head.ends_with(ext));
            let shaped = head.contains('.')
                && head.starts_with(|c: char| c.is_ascii_lowercase())
                && head
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
                && !is_file
                && DiagnosticCode::new(head).is_ok();
            let ns = head.split('.').next().unwrap_or_default();
            if shaped && !NAMESPACES.contains(&ns) && !NOT_CODES.contains(&head) {
                unknown.push(format!("{head} in {}", file.display()));
            }
        }
    }
    assert!(
        unknown.is_empty(),
        "add the namespace to NAMESPACES (and document its codes), or list the literal in NOT_CODES: {unknown:?}"
    );
}
