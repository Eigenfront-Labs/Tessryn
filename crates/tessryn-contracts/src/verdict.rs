use serde::{Deserialize, Serialize};

use crate::ContractError;

/// The outcome of one acceptance requirement (PRD §18.5). Only `pass` counts as success.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// The requirement's checks ran and succeeded, with evidence.
    Pass,
    /// The checks ran and failed.
    Fail,
    /// The checks couldn't run, for example because a device was missing.
    Blocked,
    /// The checks haven't run.
    NotRun,
}

impl Verdict {
    /// Whether this verdict counts as success. Only [`Verdict::Pass`] does.
    pub fn is_success(self) -> bool {
        self == Self::Pass
    }
}

/// One piece of evidence behind a verdict: a test, an artifact, or both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    /// What kind of evidence, such as `headless-test` or `device-report`.
    pub kind: String,
    /// The test that produced it, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test: Option<String>,
    /// Path or URL of the stored result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<String>,
}

/// The verifier's result for one requirement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequirementResult {
    /// The requirement's ID, such as `TASK-ADD-01`.
    pub requirement_id: String,
    /// The outcome.
    pub status: Verdict,
    /// What the outcome is based on. Required for `pass`.
    #[serde(default)]
    pub evidence: Vec<Evidence>,
    /// What this result doesn't establish, such as device keyboard behaviour.
    #[serde(default)]
    pub limitations: Vec<String>,
}

/// Requirement IDs are uppercase letters and digits in hyphen-separated groups.
fn valid_requirement_id(id: &str) -> bool {
    !id.is_empty()
        && id.split('-').all(|g| {
            !g.is_empty()
                && g.bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        })
}

impl RequirementResult {
    /// Checks the rules the type system can't. Above all, `pass` needs evidence: a
    /// verifier must never report success it can't back up.
    pub fn validate(&self) -> Result<(), ContractError> {
        if !valid_requirement_id(&self.requirement_id) {
            return Err(ContractError::InvalidField {
                field: "requirement_id",
                message: format!("{:?} should look like TASK-ADD-01", self.requirement_id),
            });
        }
        for e in &self.evidence {
            if e.kind.trim().is_empty() {
                return Err(ContractError::InvalidField {
                    field: "evidence.kind",
                    message: "must not be empty".into(),
                });
            }
            if e.test.is_none() && e.artifact.is_none() {
                return Err(ContractError::InvalidField {
                    field: "evidence",
                    message: format!("{} evidence needs a test or an artifact", e.kind),
                });
            }
        }
        if self.status == Verdict::Pass && self.evidence.is_empty() {
            return Err(ContractError::PassWithoutEvidence {
                requirement_id: self.requirement_id.clone(),
            });
        }
        Ok(())
    }
}

/// Parses and validates a requirement result.
pub fn parse_requirement_result(json: &str) -> Result<RequirementResult, ContractError> {
    let result: RequirementResult = serde_json::from_str(json).map_err(|e| {
        if e.is_syntax() || e.is_eof() {
            ContractError::MalformedJson {
                message: e.to_string(),
            }
        } else {
            ContractError::InvalidDocument {
                message: e.to_string(),
            }
        }
    })?;
    result.validate()?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(status: Verdict, evidence: Vec<Evidence>) -> RequirementResult {
        RequirementResult {
            requirement_id: "TASK-ADD-01".into(),
            status,
            evidence,
            limitations: vec![],
        }
    }

    #[test]
    fn only_pass_is_success() {
        assert!(Verdict::Pass.is_success());
        for v in [Verdict::Fail, Verdict::Blocked, Verdict::NotRun] {
            assert!(!v.is_success());
        }
    }

    #[test]
    fn not_run_and_blocked_need_no_evidence_but_pass_does() {
        assert!(result(Verdict::NotRun, vec![]).validate().is_ok());
        assert!(result(Verdict::Blocked, vec![]).validate().is_ok());
        assert_eq!(
            result(Verdict::Pass, vec![]).validate().unwrap_err().code(),
            "contract.pass-without-evidence"
        );
    }

    #[test]
    fn evidence_must_point_at_something() {
        let empty = Evidence {
            kind: "headless-test".into(),
            test: None,
            artifact: None,
        };
        assert_eq!(
            result(Verdict::Pass, vec![empty])
                .validate()
                .unwrap_err()
                .code(),
            "contract.invalid-field"
        );
    }

    #[test]
    fn requirement_ids_are_checked() {
        for bad in ["", "task-add-01", "TASK--01", "TASK_01", "-TASK"] {
            let mut r = result(Verdict::NotRun, vec![]);
            r.requirement_id = bad.into();
            assert!(r.validate().is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn verdicts_use_kebab_case() {
        assert_eq!(
            serde_json::to_string(&Verdict::NotRun).unwrap(),
            "\"not-run\""
        );
    }
}
