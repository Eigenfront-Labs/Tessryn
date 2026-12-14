//! The verifier can't report a pass it didn't observe (B14 acceptance, AGT-05).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use tessryn_cli::process::Outcome;
use tessryn_cli::verify::{
    CargoRunner, Check, Manifest, Runner, classify, reply, verify, verify_with_progress,
};
use tessryn_contracts::{Provenance, Severity, Status, Verdict, parse_verification_report};

/// Real libtest output for one test run with `--exact`.
fn libtest(name: &str, result: &str) -> String {
    format!(
        "\nrunning 1 test\ntest {name} ... {result}\n\ntest result: {}. 1 passed; 0 failed; 0 ignored; 0 measured; 41 filtered out; finished in 0.01s\n\n",
        if result == "ok" { "ok" } else { "FAILED" }
    )
}

fn outcome(code: Option<i32>, stdout: &str, stderr: &str) -> Outcome {
    Outcome {
        code,
        stdout: stdout.into(),
        stderr: stderr.into(),
        ..Outcome::default()
    }
}

#[test]
fn only_an_observed_ok_with_a_clean_exit_is_a_pass() {
    let v = |o: Outcome| classify(&o, "a_test").verdict;
    let code = |o: Outcome| classify(&o, "a_test").problem.map(|p| p.0);

    assert_eq!(
        v(outcome(Some(0), &libtest("a_test", "ok"), "")),
        Verdict::Pass
    );
    assert_eq!(
        v(outcome(Some(101), &libtest("a_test", "FAILED"), "")),
        Verdict::Fail
    );
    assert_eq!(
        v(outcome(Some(101), &libtest("a_test", "ok"), "")),
        Verdict::Fail,
        "ok line but a failing exit"
    );
    assert_eq!(
        v(outcome(Some(0), &libtest("a_test", "ignored"), "")),
        Verdict::NotRun
    );
    assert_eq!(
        code(outcome(Some(0), &libtest("a_test", "ignored"), "")),
        Some("verify.test-ignored")
    );

    // A test whose name only starts with the wanted name is not the wanted test.
    assert_eq!(
        v(outcome(Some(0), &libtest("a_test_longer", "ok"), "")),
        Verdict::NotRun
    );
    assert_eq!(
        v(outcome(Some(0), &libtest("mod::a_test", "ok"), "")),
        Verdict::NotRun
    );
    let none = "\nrunning 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 12 filtered out\n";
    assert_eq!(
        code(outcome(Some(0), none, "")),
        Some("verify.test-missing")
    );
    assert_eq!(
        code(outcome(
            Some(101),
            "",
            "error: no test target named `nope` in `tessryn-core` package\n"
        )),
        Some("verify.test-missing")
    );

    let broken = "error[E0308]: mismatched types\nerror: could not compile `tessryn-core` (test \"frames\") due to 1 previous error\n";
    assert_eq!(v(outcome(Some(101), "", broken)), Verdict::Fail);
    assert_eq!(
        code(outcome(Some(101), "", broken)),
        Some("verify.build-failed")
    );

    let timed_out = Outcome {
        timed_out: true,
        stdout: libtest("a_test", "ok"),
        ..Outcome::default()
    };
    assert_eq!(
        v(timed_out),
        Verdict::Fail,
        "a timeout is a failure even if the test line appeared"
    );
    let missing = Outcome {
        spawn_error: Some("cargo: not found".into()),
        ..Outcome::default()
    };
    assert_eq!(
        (v(missing.clone()), code(missing)),
        (Verdict::Blocked, Some("verify.tool-missing"))
    );
}

/// Answers from a table, recording each call.
struct Recorded {
    answers: HashMap<String, Outcome>,
    calls: RefCell<Vec<String>>,
}

impl Runner for Recorded {
    fn cargo_test(&self, package: &str, target: &str, test: &str, _: Duration) -> Outcome {
        self.calls
            .borrow_mut()
            .push(format!("{package}/{target}::{test}"));
        self.answers
            .get(test)
            .cloned()
            .unwrap_or_else(|| outcome(Some(0), "\nrunning 0 tests\n", ""))
    }
}

fn manifest(json: &str) -> Manifest {
    Manifest::parse(json).unwrap()
}

fn provenance(committed: bool) -> Provenance {
    Provenance {
        manifest: "acceptance/manifest.json".into(),
        manifest_sha256: "0".repeat(64),
        manifest_committed: committed,
        source_revision: "abc123".into(),
        source_dirty: false,
        toolchain: "rustc 1.92.0".into(),
    }
}

fn log_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("verify-logs")
}

const MIXED: &str = r#"{
  "manifest_version": "0.1",
  "requirements": [
    { "id": "A-PASS-01", "title": "passes", "gate": "M7", "checks": [
      { "kind": "cargo-test", "package": "p", "target": "t", "test": "good" } ], "limitations": ["headless"] },
    { "id": "A-FAIL-01", "title": "fails", "gate": "M7", "checks": [
      { "kind": "cargo-test", "package": "p", "target": "t", "test": "good" },
      { "kind": "cargo-test", "package": "p", "target": "t", "test": "bad" } ] },
    { "id": "A-DEVICE-01", "title": "needs a phone", "gate": "M4", "checks": [
      { "kind": "cargo-test", "package": "p", "target": "t", "test": "good" },
      { "kind": "device", "platform": "android", "description": "render" } ] },
    { "id": "A-MISSING-01", "title": "names a test that doesn't exist", "gate": "M7", "checks": [
      { "kind": "cargo-test", "package": "p", "target": "lib", "test": "renamed" } ] }
  ]
}"#;

fn runner() -> Recorded {
    let answers = HashMap::from([
        (
            "good".to_owned(),
            outcome(Some(0), &libtest("good", "ok"), ""),
        ),
        (
            "bad".to_owned(),
            outcome(Some(101), &libtest("bad", "FAILED"), ""),
        ),
    ]);
    Recorded {
        answers,
        calls: RefCell::default(),
    }
}

#[test]
fn each_requirement_gets_its_worst_checks_verdict_and_only_passes_carry_evidence() {
    let r = runner();
    let (results, diagnostics) = verify(&manifest(MIXED), &r, &log_dir());
    let verdicts: Vec<_> = results
        .iter()
        .map(|r| (r.requirement_id.as_str(), r.status))
        .collect();
    assert_eq!(
        verdicts,
        [
            ("A-PASS-01", Verdict::Pass),
            ("A-FAIL-01", Verdict::Fail),
            ("A-DEVICE-01", Verdict::Blocked),
            ("A-MISSING-01", Verdict::NotRun)
        ]
    );
    assert_eq!(results[0].evidence.len(), 1);
    assert_eq!(results[0].evidence[0].test.as_deref(), Some("p/t::good"));
    assert!(
        std::path::Path::new(results[0].evidence[0].artifact.as_deref().unwrap()).exists(),
        "the log is kept"
    );
    assert!(
        results[1..].iter().all(|r| r.evidence.is_empty()),
        "a passing check doesn't lend evidence to a failed requirement"
    );
    assert_eq!(results[0].limitations, ["headless"]);
    assert_eq!(
        r.calls.borrow().len(),
        5,
        "every cargo-test check ran; the device check ran nothing"
    );

    let codes: Vec<_> = diagnostics
        .iter()
        .map(|d| {
            (
                d.code.as_str(),
                d.details["requirement_id"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        codes,
        [
            ("verify.test-failed", "A-FAIL-01"),
            ("verify.no-device", "A-DEVICE-01"),
            ("verify.test-missing", "A-MISSING-01")
        ]
    );

    let e = reply("verify", "test", provenance(true), results, diagnostics);
    assert_eq!(e.status, Status::Error);
    let parsed = parse_verification_report(&e.to_json().unwrap()).unwrap();
    assert_eq!(
        (
            parsed.data.summary.pass,
            parsed.data.summary.fail,
            parsed.data.summary.blocked,
            parsed.data.summary.not_run
        ),
        (1, 1, 1, 1)
    );
}

#[test]
fn the_reply_status_follows_the_verdicts() {
    let only = |id: &str| {
        let m: Manifest = manifest(MIXED);
        Manifest {
            requirements: m.requirements.into_iter().filter(|r| r.id == id).collect(),
            ..m
        }
    };
    let status = |id: &str, committed: bool| {
        let (results, diagnostics) = verify(&only(id), &runner(), &log_dir());
        let e = reply(
            "verify",
            "test",
            provenance(committed),
            results,
            diagnostics,
        );
        assert!(parse_verification_report(&e.to_json().unwrap()).is_ok());
        (
            e.status,
            e.diagnostics
                .iter()
                .map(|d| d.code.as_str().to_owned())
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(status("A-PASS-01", true), (Status::Ok, vec![]));
    assert_eq!(status("A-DEVICE-01", true).0, Status::Blocked);
    assert_eq!(
        status("A-MISSING-01", true).0,
        Status::Blocked,
        "not-run is never success"
    );
    let (s, codes) = status("A-PASS-01", false);
    assert_eq!(s, Status::Ok);
    assert_eq!(
        codes,
        ["verify.manifest-modified"],
        "an edited manifest is flagged even when everything passes"
    );

    let empty = Manifest {
        manifest_version: "0.1".into(),
        requirements: vec![],
    };
    let (results, diagnostics) = verify(&empty, &runner(), &log_dir());
    let e = reply("verify", "test", provenance(true), results, diagnostics);
    assert_eq!(e.status, Status::Blocked, "nothing to check is not a pass");
}

#[test]
fn bad_manifests_are_refused() {
    let one = |req: &str| format!(r#"{{"manifest_version":"0.1","requirements":[{req}]}}"#);
    let good = r#"{"id":"A-01","title":"t","gate":"M7","checks":[{"kind":"cargo-test","package":"p","target":"t","test":"x"}]}"#;
    assert!(Manifest::parse(&one(good)).is_ok());
    for (why, json) in [
        ("duplicate ID", one(&format!("{good},{good}"))),
        ("lowercase ID", one(&good.replace("A-01", "a-01"))),
        (
            "no checks",
            one(r#"{"id":"A-01","title":"t","gate":"M7","checks":[]}"#),
        ),
        (
            "empty test name",
            one(&good.replace(r#""test":"x""#, r#""test":"""#)),
        ),
        (
            "empty package",
            one(&good.replace(r#""package":"p""#, r#""package":"""#)),
        ),
        (
            "empty target",
            one(&good.replace(r#""target":"t""#, r#""target":"""#)),
        ),
        (
            "unknown check kind",
            one(&good.replace("cargo-test", "self-report")),
        ),
        (
            "unknown field",
            one(&good.replace(r#""gate":"M7""#, r#""gate":"M7","status":"pass""#)),
        ),
        ("unknown version", one(good).replace("\"0.1\"", "\"9.9\"")),
        ("not JSON", "{".into()),
    ] {
        assert!(Manifest::parse(&json).is_err(), "{why} was accepted");
    }
}

/// Every test the real manifest names exists in the source, so a typo can't hide as
/// not-run forever.
#[test]
fn the_committed_manifest_names_real_tests() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let m =
        Manifest::parse(&std::fs::read_to_string(root.join("acceptance/manifest.json")).unwrap())
            .unwrap();
    let mut devices = 0;
    for req in &m.requirements {
        for check in &req.checks {
            match check {
                Check::CargoTest {
                    package,
                    target,
                    test,
                    ..
                } => {
                    let dir = root.join("crates").join(package);
                    let file = if target == "lib" {
                        dir.join("src/lib.rs")
                    } else {
                        dir.join(format!("tests/{target}.rs"))
                    };
                    let src = std::fs::read_to_string(&file)
                        .unwrap_or_else(|e| panic!("{}: {} {e}", req.id, file.display()));
                    let name = test.rsplit("::").next().unwrap();
                    assert!(
                        src.contains(&format!("fn {name}(")),
                        "{}: no test {test} in {}",
                        req.id,
                        file.display()
                    );
                }
                Check::Device { .. } => devices += 1,
            }
        }
    }
    assert!(
        devices > 0,
        "device requirements stay in the manifest as blocked, not dropped"
    );
}

#[test]
fn progress_is_reported_once_per_requirement_before_it_runs() {
    let r = runner();
    let m = manifest(MIXED);
    let ids: Vec<String> = m.requirements.iter().map(|q| q.id.clone()).collect();
    let mut seen = Vec::new();
    let (results, _) = verify_with_progress(&m, &r, &log_dir(), &mut |i, total, id| {
        // Called before the requirement runs, so its checks haven't been called yet.
        seen.push((i, total, id.to_owned(), r.calls.borrow().len()));
    });
    let expected: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| (i, ids.len(), id.clone()))
        .collect();
    let got: Vec<_> = seen
        .iter()
        .map(|(i, t, id, _)| (*i, *t, id.clone()))
        .collect();
    assert_eq!(got, expected);
    let calls_before: Vec<_> = seen.iter().map(|s| s.3).collect();
    assert!(
        calls_before.windows(2).all(|w| w[0] <= w[1]) && calls_before[0] == 0,
        "{calls_before:?}"
    );
    assert_eq!(results.len(), ids.len());
    let (plain, _) = verify(&m, &runner(), &log_dir());
    assert_eq!(
        plain
            .iter()
            .map(|r| (r.requirement_id.clone(), r.status))
            .collect::<Vec<_>>(),
        results
            .iter()
            .map(|r| (r.requirement_id.clone(), r.status))
            .collect::<Vec<_>>(),
        "watching progress doesn't change the verdicts"
    );
}

#[test]
fn the_workspace_is_the_nearest_folder_with_a_workspace_manifest() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let found = tessryn_cli::find_workspace(&here)
        .unwrap()
        .canonicalize()
        .unwrap();
    assert_eq!(
        found, root,
        "a crate's own Cargo.toml has no [workspace], so it keeps looking up"
    );
    assert_eq!(tessryn_cli::find_workspace(std::path::Path::new("/")), None);
}

#[test]
fn failures_and_odd_statuses_say_what_happened() {
    let problem = |stdout: String| classify(&outcome(Some(101), &stdout, ""), "a_test");
    let failed = problem(libtest("a_test", "FAILED"));
    assert_eq!(failed.verdict, Verdict::Fail);
    assert_eq!(failed.problem.unwrap().1, "a_test failed");
    let odd = problem(libtest("a_test", "bench"));
    assert_eq!(
        odd.verdict,
        Verdict::Fail,
        "an unknown status is not a pass or an ignore"
    );
    assert_eq!(odd.problem.unwrap().0, "verify.test-failed");
}

#[test]
fn failures_are_errors_and_other_problems_are_warnings() {
    let (_, diagnostics) = verify(&manifest(MIXED), &runner(), &log_dir());
    let severity = |id: &str| {
        diagnostics
            .iter()
            .find(|d| d.message.starts_with(id))
            .unwrap_or_else(|| panic!("no diagnostic for {id}"))
            .severity
    };
    assert_eq!(severity("A-FAIL-01"), Severity::Error);
    assert_eq!(severity("A-DEVICE-01"), Severity::Warning);
    assert_eq!(severity("A-MISSING-01"), Severity::Warning);
}

/// The real runner, on two small tests of this workspace: one in a library's unit
/// tests and one in an integration test file.
#[test]
fn the_cargo_runner_runs_one_exact_test() {
    let runner = CargoRunner {
        workspace: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    };
    let limit = Duration::from_secs(600);
    for (target, test) in [
        ("lib", "geometry::tests::rect_edges_and_bounds"),
        ("arena", "ids_expose_their_slot_and_generation"),
    ] {
        let o = runner.cargo_test("tessryn-types", target, test, limit);
        assert!(o.success(), "{target}: {o:?}");
        assert!(
            o.stdout.contains(&format!("test {test} ... ok")),
            "{target}: {}",
            o.stdout
        );
        assert!(
            o.stdout.contains("1 passed"),
            "--exact runs only that test: {}",
            o.stdout
        );
    }
}
