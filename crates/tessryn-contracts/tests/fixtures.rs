//! Runs every fixture in `schemas/v0.1/fixtures/` and checks it is accepted or rejected
//! with the expected stable error code. A fixture file without an entry here fails the
//! test, so new fixtures can't be added without an expectation.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use tessryn_contracts::{
    Envelope, PropKind, RequirementResult, Severity, Status, Verdict, diagnostics_from_cargo,
    parse_envelope, parse_inspector_page, parse_registry, parse_requirement_result,
    parse_verification_report,
};

/// What a fixture must produce: `None` to be accepted, or the expected error code.
const EXPECTED: &[(&str, Option<&str>)] = &[
    ("envelope.ok.json", None),
    ("envelope.unknown-fields.json", None),
    ("envelope.blocked.json", None),
    (
        "envelope.unsupported-version.json",
        Some("contract.unsupported-version"),
    ),
    ("envelope.bad-version.json", Some("contract.invalid-field")),
    (
        "envelope.missing-version.json",
        Some("contract.missing-field"),
    ),
    (
        "envelope.missing-status.json",
        Some("contract.invalid-document"),
    ),
    (
        "envelope.unknown-status.json",
        Some("contract.invalid-document"),
    ),
    (
        "envelope.error-without-diagnostic.json",
        Some("contract.status-without-diagnostic"),
    ),
    (
        "envelope.bad-diagnostic-code.json",
        Some("contract.invalid-document"),
    ),
    ("envelope.malformed.json", Some("contract.malformed-json")),
    ("requirement.pass.json", None),
    ("requirement.blocked.json", None),
    (
        "requirement.pass-without-evidence.json",
        Some("contract.pass-without-evidence"),
    ),
    (
        "requirement.unknown-verdict.json",
        Some("contract.invalid-document"),
    ),
    ("registry.ok.json", None),
    (
        "registry.duplicate-component.json",
        Some("registry.duplicate-component"),
    ),
    ("registry.invalid-id.json", Some("registry.invalid-id")),
    (
        "registry.missing-summary.json",
        Some("registry.missing-summary"),
    ),
    ("registry.bad-default.json", Some("registry.bad-default")),
    (
        "registry.required-with-default.json",
        Some("registry.bad-default"),
    ),
    (
        "registry.duplicate-member.json",
        Some("registry.duplicate-member"),
    ),
    (
        "registry.bad-event-name.json",
        Some("registry.bad-event-name"),
    ),
    (
        "registry.unknown-prop-kind.json",
        Some("contract.invalid-document"),
    ),
    ("inspect.ok.json", None),
    ("inspect.partial.json", None),
    ("inspect.values-granted.json", None),
    (
        "inspect.value-without-capability.json",
        Some("snapshot.value-without-capability"),
    ),
    (
        "inspect.key-without-capability.json",
        Some("snapshot.value-without-capability"),
    ),
    (
        "inspect.unredacted-value.json",
        Some("snapshot.unredacted-sensitive"),
    ),
    (
        "inspect.unredacted-label.json",
        Some("snapshot.unredacted-sensitive"),
    ),
    (
        "inspect.duplicate-node.json",
        Some("snapshot.duplicate-node"),
    ),
    (
        "inspect.partial-without-cursor.json",
        Some("snapshot.cursor-mismatch"),
    ),
    (
        "inspect.cursor-without-partial.json",
        Some("snapshot.cursor-mismatch"),
    ),
    // There is no capability to run code, so a document claiming one is rejected.
    (
        "inspect.unknown-capability.json",
        Some("contract.invalid-document"),
    ),
    ("report.ok.json", None),
    // Nothing checked is never ok: an empty report is blocked.
    ("report.empty.json", None),
    (
        "report.ok-over-blocked.json",
        Some("report.status-mismatch"),
    ),
    (
        "report.blocked-over-fail.json",
        Some("report.status-mismatch"),
    ),
    (
        "report.summary-mismatch.json",
        Some("report.summary-mismatch"),
    ),
    (
        "report.duplicate-requirement.json",
        Some("report.duplicate-requirement"),
    ),
    (
        "report.pass-without-evidence.json",
        Some("contract.pass-without-evidence"),
    ),
];

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/v0.1/fixtures")
}

fn read(name: &str) -> String {
    fs::read_to_string(dir().join(name)).unwrap_or_else(|e| panic!("reading fixture {name}: {e}"))
}

/// Parses a fixture with the parser its name selects, returning the error code if rejected.
fn outcome(name: &str) -> Option<String> {
    let json = read(name);
    let err = if name.starts_with("envelope.") {
        parse_envelope::<Value>(&json).err()
    } else if name.starts_with("requirement.") {
        parse_requirement_result(&json).err()
    } else if name.starts_with("registry.") {
        parse_registry(&json).err()
    } else if name.starts_with("inspect.") {
        parse_inspector_page(&json).err()
    } else if name.starts_with("report.") {
        parse_verification_report(&json).err()
    } else {
        panic!(
            "fixture {name} must start with envelope., requirement., registry., inspect. or report."
        );
    };
    err.map(|e| e.code().to_owned())
}

#[test]
fn every_fixture_gives_its_expected_result() {
    let mut failures = Vec::new();
    for (name, expected) in EXPECTED {
        let got = outcome(name);
        if got.as_deref() != *expected {
            failures.push(format!("{name}: expected {expected:?}, got {got:?}"));
        }
    }
    assert!(
        failures.is_empty(),
        "fixture mismatches:\n{}",
        failures.join("\n")
    );
}

#[test]
fn every_fixture_file_has_an_expectation() {
    let on_disk: BTreeSet<String> = fs::read_dir(dir())
        .expect("fixture directory exists")
        .map(|e| {
            e.expect("readable entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let listed: BTreeSet<String> = EXPECTED.iter().map(|(n, _)| (*n).to_owned()).collect();
    assert_eq!(on_disk, listed, "fixtures on disk and in EXPECTED differ");
}

#[test]
fn accepted_envelopes_round_trip_unchanged() {
    for name in [
        "envelope.ok.json",
        "envelope.unknown-fields.json",
        "envelope.blocked.json",
    ] {
        let first: Envelope<Value> = parse_envelope(&read(name)).unwrap();
        let again: Envelope<Value> = parse_envelope(&first.to_json().unwrap()).unwrap();
        assert_eq!(first, again, "{name} changed on round trip");
    }
}

#[test]
fn accepted_fixtures_decode_the_expected_values() {
    let ok: Envelope<Value> = parse_envelope(&read("envelope.ok.json")).unwrap();
    assert_eq!(ok.status, Status::Ok);
    assert_eq!(ok.diagnostics[0].code.as_str(), "layout.unbounded-child");
    assert_eq!(ok.diagnostics[0].source.as_ref().map(|s| s.line), Some(42));

    let blocked: Envelope<Value> = parse_envelope(&read("envelope.blocked.json")).unwrap();
    assert_eq!(blocked.status, Status::Blocked);

    let pass: RequirementResult = parse_requirement_result(&read("requirement.pass.json")).unwrap();
    assert!(pass.status.is_success());
    let not_pass = parse_requirement_result(&read("requirement.blocked.json")).unwrap();
    assert_eq!(not_pass.status, Verdict::Blocked);
    assert!(!not_pass.status.is_success());
}

#[test]
fn the_registry_fixture_decodes_and_round_trips() {
    let reg = parse_registry(&read("registry.ok.json")).unwrap();
    let c = &reg.data.components[0];
    assert_eq!(
        (c.id.as_str(), c.role.as_deref()),
        ("tessryn.widgets.Checkbox", Some("checkbox"))
    );
    assert_eq!(c.props[2].kind, PropKind::Color);
    let again = parse_registry(&reg.to_json().unwrap()).unwrap();
    assert_eq!(reg, again);
}

/// Real `cargo build --message-format=json` output from a small crate: one build with an
/// unused variable, one with a type error, and a line that isn't JSON.
#[test]
fn cargo_json_becomes_source_linked_diagnostics() {
    let output = fs::read_to_string(dir().join("../cargo/broken-crate.jsonl")).unwrap();
    let ds = diagnostics_from_cargo(&output, Some("/workspace/broken"));
    let summary: Vec<_> = ds
        .iter()
        .map(|d| {
            (
                d.code.as_str(),
                d.severity,
                d.source
                    .as_ref()
                    .map(|s| (s.file.as_str(), s.line, s.column)),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (
                "rustc.unused-variables",
                Severity::Warning,
                Some(("src/main.rs", 2, 9))
            ),
            ("cargo.malformed-message", Severity::Warning, None),
            ("rustc.e0308", Severity::Error, Some(("src/main.rs", 3, 18))),
        ],
        "artifact lines and the summary note are skipped"
    );
    assert_eq!(
        ds[0].hint.as_deref(),
        Some("if this is intentional, prefix it with an underscore: `_unused`")
    );
    assert_eq!(ds[2].message, "mismatched types");
    assert_eq!(ds[2].phase.as_deref(), Some("compile"));
    assert_eq!(ds[2].details["label"], "expected `u32`, found `&str`");
}
