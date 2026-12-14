//! Rule edges the fixtures don't reach: each validation rule just inside and just
//! outside its limit, every error's message, and verdict summaries for every mix.

use serde_json::{Value, json};
use tessryn_contracts::{
    ContractError, DiagnosticCode, Evidence, InvalidDiagnosticCode, InvalidSchemaVersion,
    RequirementResult, Status, Verdict, VerdictSummary, diagnostics_from_cargo, parse_registry,
    parse_requirement_result,
};

fn registry_fixture() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../schemas/v0.1/fixtures/registry.ok.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The fixture with its first component changed by `edit`, as a parse result.
fn registry_with(edit: impl FnOnce(&mut Value)) -> Result<(), String> {
    let mut doc = registry_fixture();
    edit(&mut doc["data"]["components"][0]);
    parse_registry(&doc.to_string())
        .map(|_| ())
        .map_err(|e| e.code().to_owned())
}

#[test]
fn component_ids_need_two_lowercase_namespace_parts_and_a_type_name() {
    let id = |s: &str| registry_with(|c| c["id"] = json!(s));
    assert_eq!(id("tessryn.widgets.Checkbox"), Ok(()));
    assert_eq!(id("app2.ui.Row9"), Ok(()), "digits are fine");
    for bad in [
        "tessryn..Checkbox",
        "tessryn.Checkbox",
        "Tessryn.widgets.Checkbox",
        "tessryn.wid-gets.Checkbox",
        "tessryn.widgets.checkbox",
        "tessryn.widgets.Check_box",
        "tessryn.widgets.",
        "",
    ] {
        assert!(id(bad).is_err(), "{bad:?} was accepted");
    }
}

/// Sets the default of the prop at `index` and its kind.
fn prop_default(kind: &str, default: Value) -> Result<(), String> {
    registry_with(|c| {
        c["props"][1]["kind"] = json!(kind);
        c["props"][1]["default"] = default;
    })
}

#[test]
fn defaults_must_match_their_prop_kind() {
    assert_eq!(
        prop_default("integer", json!(-3)),
        Ok(()),
        "negative integers are integers"
    );
    assert_eq!(prop_default("integer", json!(3)), Ok(()));
    assert!(prop_default("integer", json!(2.5)).is_err());
    assert_eq!(prop_default("number", json!(2.5)), Ok(()));
    assert!(prop_default("number", json!("2.5")).is_err());
    assert_eq!(prop_default("color", json!("#1f6f6bff")), Ok(()));
    for bad in [
        "#1f6f6b",
        "#1f6f6bff0",
        "x1f6f6bff",
        "#1F6F6BFF",
        "#1f6f6bfg",
        "1f6f6bff0",
    ] {
        assert!(
            prop_default("color", json!(bad)).is_err(),
            "{bad:?} was accepted as a colour"
        );
    }
    assert!(prop_default("color", json!(255)).is_err());
}

fn result(status: Verdict, evidence: Vec<Evidence>) -> RequirementResult {
    RequirementResult {
        requirement_id: "M1-X-01".into(),
        status,
        evidence,
        limitations: vec![],
    }
}

fn evidence(test: Option<&str>, artifact: Option<&str>) -> Evidence {
    Evidence {
        kind: "headless-test".into(),
        test: test.map(Into::into),
        artifact: artifact.map(Into::into),
    }
}

#[test]
fn evidence_needs_a_test_or_an_artifact_and_either_is_enough() {
    let check = |e: Evidence| result(Verdict::Pass, vec![e]).validate();
    assert!(check(evidence(Some("a_test"), None)).is_ok());
    assert!(check(evidence(None, Some("target/report.json"))).is_ok());
    assert!(check(evidence(Some("a_test"), Some("log.txt"))).is_ok());
    assert!(matches!(
        check(evidence(None, None)),
        Err(ContractError::InvalidField {
            field: "evidence",
            ..
        })
    ));
}

#[test]
fn bad_json_is_malformed_but_wrong_shapes_are_invalid_documents() {
    for broken in [
        "{\"requirement_id\": ",
        "{not json}",
        "",
        "{\"status\": \"pass\",",
    ] {
        assert!(
            matches!(
                parse_requirement_result(broken),
                Err(ContractError::MalformedJson { .. })
            ),
            "{broken:?}"
        );
    }
    let wrong = r#"{"requirement_id": 5, "status": "pass"}"#;
    assert!(matches!(
        parse_requirement_result(wrong),
        Err(ContractError::InvalidDocument { .. })
    ));
}

fn summary(pass: usize, fail: usize, blocked: usize, not_run: usize) -> VerdictSummary {
    VerdictSummary {
        pass,
        fail,
        blocked,
        not_run,
    }
}

#[test]
fn summaries_count_each_verdict_and_pick_the_worst_status() {
    let rs: Vec<_> = [
        Verdict::Pass,
        Verdict::Pass,
        Verdict::Fail,
        Verdict::Blocked,
        Verdict::NotRun,
        Verdict::NotRun,
        Verdict::NotRun,
    ]
    .into_iter()
    .map(|v| result(v, vec![]))
    .collect();
    assert_eq!(VerdictSummary::of(&rs), summary(2, 1, 1, 3));
    assert_eq!(VerdictSummary::of(&[]), summary(0, 0, 0, 0));

    assert_eq!(summary(3, 0, 0, 0).status(), Status::Ok);
    assert_eq!(
        summary(1, 0, 0, 0).status(),
        Status::Ok,
        "one pass is enough"
    );
    assert_eq!(
        summary(0, 0, 0, 0).status(),
        Status::Blocked,
        "nothing ran is not a pass"
    );
    assert_eq!(summary(5, 1, 0, 0).status(), Status::Error);
    assert_eq!(
        summary(0, 1, 3, 3).status(),
        Status::Error,
        "a failure outranks blocked"
    );
    assert_eq!(summary(5, 0, 1, 0).status(), Status::Blocked);
    assert_eq!(summary(5, 0, 0, 1).status(), Status::Blocked);
}

#[test]
fn every_error_and_status_has_its_documented_text() {
    assert_eq!(
        [Status::Ok, Status::Error, Status::Blocked].map(Status::as_str),
        ["ok", "error", "blocked"]
    );
    let code = DiagnosticCode::new("layout.fill-in-unbounded").unwrap();
    assert_eq!(code.to_string(), "layout.fill-in-unbounded");
    let bad = InvalidDiagnosticCode("Not A Code".into()).to_string();
    assert!(
        bad.contains("\"Not A Code\"") && bad.contains("dot-separated"),
        "{bad}"
    );
    let version = InvalidSchemaVersion("v1".into()).to_string();
    assert!(
        version.contains("\"v1\"") && version.contains("MAJOR.MINOR"),
        "{version}"
    );

    let errors = [
        (
            ContractError::MalformedJson {
                message: "eof".into(),
            },
            "not valid JSON: eof",
        ),
        (
            ContractError::MissingField { field: "status" },
            "`status` is missing",
        ),
        (
            ContractError::InvalidField {
                field: "kind",
                message: "empty".into(),
            },
            "`kind` is invalid: empty",
        ),
    ];
    for (e, text) in errors {
        assert!(e.to_string().contains(text), "{e}");
    }
}

#[test]
fn paths_are_made_relative_only_to_a_real_workspace_root() {
    let msg = |file: &str| {
        json!({
            "reason": "compiler-message",
            "message": {
                "level": "error",
                "message": "mismatched types",
                "code": {"code": "E0308"},
                "spans": [{"file_name": file, "is_primary": true, "line_start": 3, "column_start": 7}],
                "children": []
            }
        })
        .to_string()
    };
    let file = |out: &str, root: Option<&str>| {
        diagnostics_from_cargo(out, root)[0]
            .source
            .as_ref()
            .unwrap()
            .file
            .clone()
    };
    let abs = msg("/work/app/src/main.rs");
    assert_eq!(file(&abs, Some("/work/app")), "src/main.rs");
    assert_eq!(
        file(&abs, Some("/work/app/")),
        "src/main.rs",
        "a trailing slash is fine"
    );
    assert_eq!(
        file(&abs, Some("/elsewhere")),
        "/work/app/src/main.rs",
        "outside the root"
    );
    assert_eq!(file(&abs, None), "/work/app/src/main.rs");
    assert_eq!(
        file(&abs, Some("/")),
        "/work/app/src/main.rs",
        "the filesystem root isn't a workspace"
    );
    assert_eq!(file(&abs, Some("")), "/work/app/src/main.rs");
}
