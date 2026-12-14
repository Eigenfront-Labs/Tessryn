//! The independent verifier (PRD §18.5, AGT-05).
//!
//! It reads the acceptance manifest, runs every check itself and records one verdict per
//! requirement. It takes no results as input, so it has nothing to copy a claimed pass
//! from: a test that is missing, ignored, doesn't compile or times out is never a pass,
//! and a check that needs a device it can't reach is `blocked`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;
use tessryn_contracts::{
    Diagnostic, DiagnosticCode, Envelope, Evidence, Provenance, RequirementResult, Severity,
    Status, Verdict, VerdictSummary, VerificationReport,
};

use crate::process::{self, Outcome};

/// The manifest's path in the workspace.
pub const MANIFEST_PATH: &str = "acceptance/manifest.json";

/// The default time limit for one check.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);

/// One check behind a requirement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Check {
    /// One Rust test, run by name with `cargo test -- --exact`.
    CargoTest {
        /// The package, such as `tessryn-core`.
        package: String,
        /// The integration test file's name, or `lib` for unit tests.
        target: String,
        /// The test's full name, such as `tests::stale_ids_miss`.
        test: String,
        /// Time limit in seconds; 600 if not given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_secs: Option<u64>,
    },
    /// A check that needs a physical device. There is no device runner yet, so these
    /// are always reported `blocked`.
    Device {
        /// `android` or `ios`.
        platform: String,
        /// What has to be shown on the device.
        description: String,
    },
}

/// One acceptance requirement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    /// Unique ID, such as `M7-REDACT-01`.
    pub id: String,
    /// What it requires, in plain words.
    pub title: String,
    /// The MVP gate it is evidence for, such as `M7`.
    pub gate: String,
    /// Every check must pass for the requirement to pass.
    pub checks: Vec<Check>,
    /// What a pass doesn't establish.
    #[serde(default)]
    pub limitations: Vec<String>,
}

/// The acceptance manifest: the requirements the verifier checks. Maintainers own it;
/// changes to it need review like any test change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Format version; `0.1`.
    pub manifest_version: String,
    /// The requirements, checked in order.
    pub requirements: Vec<Requirement>,
}

/// A problem with the manifest itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestError(pub String);

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.split('-').all(|g| {
            !g.is_empty()
                && g.bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        })
}

impl Manifest {
    /// Parses and checks a manifest: known version, valid unique IDs, and every
    /// requirement has at least one check.
    pub fn parse(json: &str) -> Result<Self, ManifestError> {
        let m: Self = serde_json::from_str(json).map_err(|e| ManifestError(e.to_string()))?;
        if m.manifest_version != "0.1" {
            return Err(ManifestError(format!(
                "unsupported manifest_version {:?}",
                m.manifest_version
            )));
        }
        let mut seen = std::collections::HashSet::new();
        for r in &m.requirements {
            if !valid_id(&r.id) {
                return Err(ManifestError(format!(
                    "{:?} is not a requirement ID like M7-REDACT-01",
                    r.id
                )));
            }
            if !seen.insert(&r.id) {
                return Err(ManifestError(format!("{} appears twice", r.id)));
            }
            if r.checks.is_empty() {
                return Err(ManifestError(format!("{} has no checks", r.id)));
            }
            for c in &r.checks {
                if let Check::CargoTest {
                    package,
                    target,
                    test,
                    ..
                } = c
                    && (package.is_empty() || target.is_empty() || test.is_empty())
                {
                    return Err(ManifestError(format!(
                        "{} has a cargo-test check with an empty field",
                        r.id
                    )));
                }
            }
        }
        Ok(m)
    }
}

/// Runs cargo tests. The real one shells out; tests substitute recorded output.
pub trait Runner {
    /// Runs one test and returns what the process produced.
    fn cargo_test(&self, package: &str, target: &str, test: &str, timeout: Duration) -> Outcome;
}

/// Runs `cargo test` in a workspace.
#[derive(Debug, Clone)]
pub struct CargoRunner {
    /// The workspace root.
    pub workspace: PathBuf,
}

impl Runner for CargoRunner {
    fn cargo_test(&self, package: &str, target: &str, test: &str, timeout: Duration) -> Outcome {
        let target_args: Vec<&str> = if target == "lib" {
            vec!["--lib"]
        } else {
            vec!["--test", target]
        };
        let mut args = vec!["test", "--locked", "-p", package];
        args.extend(target_args);
        args.extend(["--", "--exact", test]);
        process::run("cargo", &args, &self.workspace, timeout)
    }
}

/// The verdict for one check, with the codes that explain anything short of a pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckResult {
    /// The outcome.
    pub verdict: Verdict,
    /// Why it isn't a pass, as `(code, message)`.
    pub problem: Option<(&'static str, String)>,
}

/// Reads libtest's line for exactly this test.
fn test_line<'a>(stdout: &'a str, test: &str) -> Option<&'a str> {
    stdout.lines().find_map(|l| {
        let rest = l.strip_prefix("test ")?;
        let (name, result) = rest.split_once(" ... ")?;
        (name == test).then_some(result.trim())
    })
}

/// Decides a cargo-test check from the process outcome alone.
pub fn classify(outcome: &Outcome, test: &str) -> CheckResult {
    let r = |verdict, code: &'static str, message: String| CheckResult {
        verdict,
        problem: Some((code, message)),
    };
    if let Some(e) = &outcome.spawn_error {
        return r(
            Verdict::Blocked,
            "verify.tool-missing",
            format!("could not start cargo: {e}"),
        );
    }
    if outcome.timed_out {
        return r(
            Verdict::Fail,
            "verify.timeout",
            format!("{test} was stopped at its time limit"),
        );
    }
    match test_line(&outcome.stdout, test) {
        Some("ok") if outcome.success() => CheckResult {
            verdict: Verdict::Pass,
            problem: None,
        },
        Some("ok") => r(
            Verdict::Fail,
            "verify.test-failed",
            format!("{test} passed but the run exited with {:?}", outcome.code),
        ),
        Some(s) if s.starts_with("FAILED") => r(
            Verdict::Fail,
            "verify.test-failed",
            format!("{test} failed"),
        ),
        Some(s) if s.starts_with("ignored") => r(
            Verdict::NotRun,
            "verify.test-ignored",
            format!("{test} is marked #[ignore]"),
        ),
        Some(other) => r(
            Verdict::Fail,
            "verify.test-failed",
            format!("{test} reported {other:?}"),
        ),
        None if outcome.stderr.contains("could not compile") => r(
            Verdict::Fail,
            "verify.build-failed",
            format!("the code for {test} doesn't compile"),
        ),
        None => r(
            Verdict::NotRun,
            "verify.test-missing",
            format!("no test named exactly {test} ran"),
        ),
    }
}

/// Ranks verdicts for combining: one failed check fails the requirement, and so on.
fn rank(v: Verdict) -> u8 {
    match v {
        Verdict::Pass => 0,
        Verdict::NotRun => 1,
        Verdict::Blocked => 2,
        Verdict::Fail => 3,
    }
}

fn diagnostic(
    code: &'static str,
    severity: Severity,
    message: String,
    requirement: Option<&str>,
) -> Diagnostic {
    let mut d = Diagnostic::new(
        DiagnosticCode::new(code).expect("verify codes are valid"),
        severity,
        message,
    );
    if let Some(r) = requirement {
        d.details = json!({ "requirement_id": r });
    }
    d
}

/// Checks every requirement in order. Logs go to `log_dir`, which evidence points to.
pub fn verify(
    manifest: &Manifest,
    runner: &dyn Runner,
    log_dir: &Path,
) -> (Vec<RequirementResult>, Vec<Diagnostic>) {
    verify_with_progress(manifest, runner, log_dir, &mut |_, _, _| {})
}

/// [`verify`], calling `progress(index, total, requirement_id)` before each requirement.
pub fn verify_with_progress(
    manifest: &Manifest,
    runner: &dyn Runner,
    log_dir: &Path,
    progress: &mut dyn FnMut(usize, usize, &str),
) -> (Vec<RequirementResult>, Vec<Diagnostic>) {
    let _ = std::fs::create_dir_all(log_dir);
    let mut results = Vec::new();
    let mut diagnostics = Vec::new();
    let total = manifest.requirements.len();
    for (index, req) in manifest.requirements.iter().enumerate() {
        progress(index, total, &req.id);
        let mut verdict = Verdict::Pass;
        let mut evidence = Vec::new();
        for (i, check) in req.checks.iter().enumerate() {
            let result = match check {
                Check::CargoTest {
                    package,
                    target,
                    test,
                    timeout_secs,
                } => {
                    let timeout = timeout_secs.map_or(DEFAULT_TIMEOUT, Duration::from_secs);
                    let outcome = runner.cargo_test(package, target, test, timeout);
                    let log = log_dir.join(format!("{}-{i}.log", req.id));
                    let _ = std::fs::write(
                        &log,
                        format!("{}\n--- stderr ---\n{}", outcome.stdout, outcome.stderr),
                    );
                    let result = classify(&outcome, test);
                    if result.verdict == Verdict::Pass {
                        evidence.push(Evidence {
                            kind: "cargo-test".into(),
                            test: Some(format!("{package}/{target}::{test}")),
                            artifact: Some(log.to_string_lossy().into_owned()),
                        });
                    }
                    result
                }
                Check::Device {
                    platform,
                    description,
                } => CheckResult {
                    verdict: Verdict::Blocked,
                    problem: Some((
                        "verify.no-device",
                        format!(
                            "needs a physical {platform} device, which the verifier can't reach yet: {description}"
                        ),
                    )),
                },
            };
            if let Some((code, message)) = result.problem {
                let severity = if result.verdict == Verdict::Fail {
                    Severity::Error
                } else {
                    Severity::Warning
                };
                diagnostics.push(diagnostic(
                    code,
                    severity,
                    format!("{}: {message}", req.id),
                    Some(&req.id),
                ));
            }
            if rank(result.verdict) > rank(verdict) {
                verdict = result.verdict;
            }
        }
        if verdict != Verdict::Pass {
            evidence.clear();
        }
        results.push(RequirementResult {
            requirement_id: req.id.clone(),
            status: verdict,
            evidence,
            limitations: req.limitations.clone(),
        });
    }
    (results, diagnostics)
}

/// Builds the reply: the report, its provenance, and the status its verdicts call for.
pub fn reply(
    request_id: &str,
    target: &str,
    provenance: Provenance,
    results: Vec<RequirementResult>,
    mut diagnostics: Vec<Diagnostic>,
) -> Envelope<VerificationReport> {
    let summary = VerdictSummary::of(&results);
    if !provenance.manifest_committed {
        diagnostics.push(diagnostic(
            "verify.manifest-modified",
            Severity::Warning,
            format!("{} differs from the committed version, so this report isn't evidence for the committed requirements", provenance.manifest),
            None,
        ));
    }
    if results.is_empty() {
        diagnostics.push(diagnostic(
            "verify.empty-manifest",
            Severity::Warning,
            "the manifest lists no requirements".into(),
            None,
        ));
    }
    let report = VerificationReport {
        provenance: provenance.clone(),
        summary,
        results,
    };
    let mut e = Envelope::ok(request_id, &provenance.source_revision, target, report);
    e.status = summary.status();
    e.capabilities = vec!["verify".into()];
    e.diagnostics = diagnostics;
    if e.status != Status::Ok && e.diagnostics.is_empty() {
        e.diagnostics.push(diagnostic(
            "verify.empty-manifest",
            Severity::Warning,
            "no requirement passed".into(),
            None,
        ));
    }
    e
}
