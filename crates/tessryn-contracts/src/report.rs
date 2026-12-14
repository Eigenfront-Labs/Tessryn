use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::{ContractError, Envelope, RequirementResult, Status, Verdict, parse_envelope};

/// Every code [`VerificationReport::validate`] and [`parse_verification_report`] can return.
pub const REPORT_CODES: &[&str] = &[
    "report.duplicate-requirement",
    "report.summary-mismatch",
    "report.status-mismatch",
];

/// How many requirements ended in each verdict.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerdictSummary {
    /// Requirements that passed.
    pub pass: usize,
    /// Requirements that failed.
    pub fail: usize,
    /// Requirements whose checks couldn't run.
    pub blocked: usize,
    /// Requirements whose checks didn't run.
    pub not_run: usize,
}

impl VerdictSummary {
    /// Counts the verdicts in `results`.
    pub fn of(results: &[RequirementResult]) -> Self {
        let mut s = Self::default();
        for r in results {
            match r.status {
                Verdict::Pass => s.pass += 1,
                Verdict::Fail => s.fail += 1,
                Verdict::Blocked => s.blocked += 1,
                Verdict::NotRun => s.not_run += 1,
            }
        }
        s
    }

    /// The envelope status these verdicts call for: `ok` only when every requirement
    /// passed, `error` when any failed, and `blocked` otherwise.
    pub fn status(&self) -> Status {
        if self.fail > 0 {
            Status::Error
        } else if self.blocked > 0 || self.not_run > 0 || self.pass == 0 {
            Status::Blocked
        } else {
            Status::Ok
        }
    }
}

/// What a verification run was checked against, so a report can be traced to its inputs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    /// Path of the acceptance manifest, relative to the workspace.
    pub manifest: String,
    /// SHA-256 of the manifest's bytes, in lowercase hex.
    pub manifest_sha256: String,
    /// Whether the manifest matches the committed version. A report from an edited
    /// manifest is not evidence for the committed requirements.
    pub manifest_committed: bool,
    /// The source revision checked, such as a git commit.
    pub source_revision: String,
    /// Whether the working tree had uncommitted changes.
    pub source_dirty: bool,
    /// The compiler that built the checks, such as `rustc 1.100.1`.
    pub toolchain: String,
}

/// The verifier's report (PRD §18.5): one result per requirement in the manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationReport {
    /// What was checked.
    pub provenance: Provenance,
    /// Counts of each verdict.
    pub summary: VerdictSummary,
    /// One result per requirement, in manifest order.
    pub results: Vec<RequirementResult>,
}

fn invalid(code: &'static str, message: String) -> ContractError {
    debug_assert!(REPORT_CODES.contains(&code));
    ContractError::InvalidReport { code, message }
}

impl VerificationReport {
    /// Checks each result (a pass needs evidence), that requirement IDs are unique and
    /// that the summary counts the results.
    pub fn validate(&self) -> Result<(), ContractError> {
        let mut seen = HashSet::new();
        for r in &self.results {
            r.validate()?;
            if !seen.insert(r.requirement_id.as_str()) {
                return Err(invalid(
                    "report.duplicate-requirement",
                    format!("{} appears twice", r.requirement_id),
                ));
            }
        }
        let counted = VerdictSummary::of(&self.results);
        if counted != self.summary {
            return Err(invalid(
                "report.summary-mismatch",
                format!(
                    "the summary says {:?} but the results count {counted:?}",
                    self.summary
                ),
            ));
        }
        Ok(())
    }
}

/// Parses a verification reply: the envelope, the report rules, and that the envelope's
/// status is the one the verdicts call for, so a reply can't say `ok` over a failure.
pub fn parse_verification_report(
    json: &str,
) -> Result<Envelope<VerificationReport>, ContractError> {
    let envelope: Envelope<VerificationReport> = parse_envelope(json)?;
    envelope.data.validate()?;
    let expected = envelope.data.summary.status();
    if envelope.status != expected {
        return Err(invalid(
            "report.status-mismatch",
            format!(
                "status is {} but the verdicts call for {}",
                envelope.status.as_str(),
                expected.as_str()
            ),
        ));
    }
    Ok(envelope)
}
