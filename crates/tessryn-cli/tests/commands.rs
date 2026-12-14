//! The command's output contract: with `--json`, one JSON envelope on stdout; without
//! it, readable text. Either way the exit status matches the reply's status.

use std::path::PathBuf;

use serde_json::Value;
use tessryn_cli::{Output, Terminal, parse_test_output, run};
use tessryn_contracts::{Status, parse_envelope, parse_registry, parse_verification_report};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn raw(args: &[&str]) -> Output {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    // A pipe with no colour settings, whatever shell runs the tests.
    run(&args, &root().join("crates"), &Terminal::default())
}

/// Runs with `--json`.
fn tessryn(args: &[&str]) -> Output {
    let mut all = args.to_vec();
    all.push("--json");
    raw(&all)
}

fn envelope(out: &Output) -> tessryn_contracts::Envelope<Value> {
    parse_envelope(&out.stdout).unwrap_or_else(|e| panic!("not an envelope: {e}\n{}", out.stdout))
}

fn codes(out: &Output) -> Vec<String> {
    envelope(out)
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_owned())
        .collect()
}

#[test]
fn bad_arguments_exit_2_with_a_json_reply() {
    for args in [
        &[][..],
        &["launch-rockets"],
        &["components", "--yes"],
        &["check", "--timeout-secs", "0"],
    ] {
        let out = tessryn(args);
        assert_eq!(out.code, 2, "{args:?}");
        assert_eq!(codes(&out), ["cli.bad-arguments"], "{args:?}");
    }
    let help = raw(&["help", "--color", "never"]);
    assert_eq!(help.code, 0);
    assert!(help.stdout.contains("verify") && help.stdout.contains("--json"));
    // In text mode a bad argument explains itself and shows the help.
    let out = raw(&["launch-rockets", "--color", "never"]);
    assert_eq!(out.code, 2);
    assert!(
        out.stdout
            .contains("✗ error  unknown command \"launch-rockets\""),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains("commands:"));
    let out = raw(&["doctor", "--color", "sometimes"]);
    assert_eq!(out.code, 2);
    assert!(out.stdout.contains("--color takes auto, always or never"));
}

#[test]
fn components_and_diagnostics_return_valid_contracts() {
    let out = tessryn(&["components"]);
    assert_eq!(out.code, 0);
    let registry = parse_registry(&out.stdout).unwrap();
    assert_eq!(
        registry.data.components.len(),
        0,
        "no public widgets until B10"
    );

    let out = tessryn(&["diagnostics"]);
    assert_eq!(out.code, 0);
    let list = envelope(&out).data["diagnostics"]
        .as_array()
        .unwrap()
        .clone();
    assert!(list.iter().any(|d| d["code"] == "verify.test-missing"));
    assert!(list.iter().any(|d| d["code"] == "layout.fill-in-unbounded"));
}

#[test]
fn inspect_is_blocked_not_faked() {
    let out = tessryn(&["inspect"]);
    assert_eq!(out.code, 3);
    let e = envelope(&out);
    assert_eq!(e.status, Status::Blocked);
    assert_eq!(codes(&out), ["cli.no-transport"]);
}

#[test]
fn verify_refuses_a_missing_manifest_and_flags_an_edited_one() {
    let out = tessryn(&["verify", "--manifest", "acceptance/no-such.json"]);
    assert_eq!(
        (out.code, codes(&out)),
        (1, vec!["verify.bad-manifest".to_owned()])
    );

    // A manifest that isn't committed, with only device checks, so no cargo runs.
    let dir = root().join("target/tessryn-cli-tests");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("devices.json"),
        r#"{"manifest_version":"0.1","requirements":[{"id":"D-01","title":"phone","gate":"M4","checks":[{"kind":"device","platform":"ios","description":"render"}]}]}"#,
    )
    .unwrap();
    let out = tessryn(&[
        "verify",
        "--manifest",
        "target/tessryn-cli-tests/devices.json",
    ]);
    assert_eq!(out.code, 3, "{}", out.stdout);
    let report = parse_verification_report(&out.stdout).unwrap();
    assert_eq!(report.status, Status::Blocked);
    assert!(!report.data.provenance.manifest_committed);
    assert_eq!(report.data.provenance.manifest_sha256.len(), 64);
    assert!(codes(&out).contains(&"verify.manifest-modified".to_owned()));

    let out = tessryn(&[
        "verify",
        "--manifest",
        "target/tessryn-cli-tests/devices.json",
        "--require-committed",
    ]);
    assert_eq!(
        (out.code, codes(&out)),
        (1, vec!["verify.manifest-modified".to_owned()])
    );
}

#[test]
fn doctor_reports_each_item_without_changing_anything() {
    let out = tessryn(&["doctor"]);
    let e = envelope(&out);
    assert_eq!(out.code, tessryn_cli::exit_code(e.status));
    let items = e.data["items"].as_array().unwrap();
    let ids: Vec<_> = items.iter().map(|i| i["id"].as_str().unwrap()).collect();
    assert_eq!(ids[..2], ["rustc", "cargo"]);
    assert!(ids.contains(&"android-ndk") && ids.contains(&"xcode"));
    let rustc = &items[0];
    assert_eq!(
        rustc["status"], "ok",
        "the pinned toolchain runs these tests: {rustc}"
    );
    // Every missing item explains itself with a diagnostic.
    let missing = items.iter().filter(|i| i["status"] != "ok").count();
    assert_eq!(e.diagnostics.len(), missing);
    // A fix is only offered for something that needs fixing.
    for i in items {
        assert_eq!(i["status"] == "ok", i["fix"].is_null(), "{i}");
    }
}

#[test]
fn text_output_is_readable_and_matches_the_json_reply() {
    // The same reply in both forms: same exit status, and every item and verdict shows.
    let json = tessryn(&["doctor"]);
    let text = raw(&["doctor", "--color", "never"]);
    assert_eq!(json.code, text.code);
    assert!(
        !text.stdout.contains('\x1b'),
        "--color never writes no escapes"
    );
    assert!(
        parse_envelope::<Value>(&text.stdout).is_err(),
        "text isn't JSON"
    );
    assert!(text.stdout.contains("tessryn › doctor"));
    for section in ["Toolchain", "Android", "iOS"] {
        assert!(text.stdout.contains(section), "{section}\n{}", text.stdout);
    }
    let e = envelope(&json);
    assert!(text.stdout.contains("✓ rustc"));
    for d in &e.diagnostics {
        assert!(
            text.stdout.contains(d.hint.as_deref().unwrap()),
            "every fix is shown: {}",
            d.code
        );
    }
    let last = text.stdout.trim_end().lines().last().unwrap();
    let expected = match e.status {
        Status::Ok => "✓ ready",
        Status::Blocked => "◐ blocked",
        Status::Error => "✗ not ready",
    };
    assert!(last.trim_start().starts_with(expected), "{last}");

    // Colour only when asked or on a terminal. Auto mode decides from the
    // terminal it's given, never from the shell running the tests.
    assert!(!raw(&["inspect"]).stdout.contains('\x1b'));
    let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let tty = Terminal {
        stdout_is_terminal: true,
        term: Some("xterm-256color".into()),
        ..Terminal::default()
    };
    let crates = root().join("crates");
    assert!(
        run(&args(&["inspect"]), &crates, &tty)
            .stdout
            .contains("\x1b[")
    );
    let no_color = Terminal {
        no_color: Some("1".into()),
        ..tty.clone()
    };
    assert!(
        !run(&args(&["inspect"]), &crates, &no_color)
            .stdout
            .contains('\x1b')
    );
    let coloured = raw(&["inspect", "--color", "always"]);
    assert!(coloured.stdout.contains("\x1b[") && coloured.stdout.contains("\x1b[0m"));
    assert_eq!(coloured.code, 3);
}

#[test]
fn verify_text_shows_every_requirement_with_its_verdict() {
    let dir = root().join("target/tessryn-cli-tests");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("devices-text.json"),
        r#"{"manifest_version":"0.1","requirements":[{"id":"D-01","title":"Renders on a phone","gate":"M4","checks":[{"kind":"device","platform":"ios","description":"render"}]}]}"#,
    )
    .unwrap();
    let out = raw(&[
        "verify",
        "--manifest",
        "target/tessryn-cli-tests/devices-text.json",
        "--color",
        "never",
    ]);
    assert_eq!(out.code, 3);
    let s = &out.stdout;
    assert!(
        s.contains("◐ D-01") && s.contains("blocked") && s.contains("Renders on a phone"),
        "{s}"
    );
    assert!(
        s.contains("needs a physical ios device"),
        "the reason is shown: {s}"
    );
    assert!(
        s.contains("0 passed · 0 failed · 1 blocked · 0 not run"),
        "{s}"
    );
    assert!(s.contains("not committed"), "{s}");
    assert!(s.contains("Only a pass counts."), "{s}");
}

#[test]
fn test_totals_come_from_libtest_lines() {
    let stdout = "\
running 2 tests
test a ... ok
test b ... FAILED

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

running 3 tests
test c ... ok
test d ... ignored
test m::e ... FAILED

test result: FAILED. 1 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
";
    assert_eq!(
        parse_test_output(stdout),
        (2, 2, 1, vec!["b".to_owned(), "m::e".to_owned()])
    );
    assert_eq!(parse_test_output(""), (0, 0, 0, vec![]));
}
