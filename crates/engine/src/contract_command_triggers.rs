//! Pure harness-fault trigger detection for contract command assertions.
//!
//! When a contract command assertion fails in a milestone validation round
//! for a reason no worker can fix (it could not start, the shell rejected it
//! before the program ran, or it fails with the same failure digest after a
//! fix cycle meant to address it), the milestone should block for the
//! operator instead of spawning another fix feature. This module decides
//! WHETHER a given failure is such a harness fault and builds the evidence
//! text for the block/decision records. It does no I/O, spawns no
//! processes, and never touches the orchestrator directly.

use crate::command_result::{CommandStage, ContractCommandResult};
use crate::events::{Event, EventKind};
use crate::types::Finding;
use std::collections::HashSet;
use std::sync::OnceLock;

/// Why a contract command assertion's failure is a harness fault rather than
/// something a worker could fix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HarnessFaultTrigger {
    CouldNotStart,
    ShellRejected,
    SameFailureAfterFix,
    OrchestratorJudgement(String),
}

impl HarnessFaultTrigger {
    pub(crate) fn label(&self) -> String {
        match self {
            HarnessFaultTrigger::CouldNotStart => "could not start".to_string(),
            HarnessFaultTrigger::ShellRejected => {
                "shell rejected the command before the program ran".to_string()
            }
            HarnessFaultTrigger::SameFailureAfterFix => {
                "same failure digest after a fix cycle meant to address it".to_string()
            }
            HarnessFaultTrigger::OrchestratorJudgement(diagnosis) => {
                format!("orchestrator judged the command author-broken: {diagnosis}")
            }
        }
    }
}

fn shell_syntax_error_re() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| {
        regex::Regex::new(
            r#"(?mi)^(?:[^\s:]+[/\\])?(?:sh|bash|dash)(?:\.exe)?:[^\n]*\b(?:syntax error|unexpected EOF while looking for matching)\b"#,
        )
        .expect("valid regex")
    })
}

fn cmd_syntax_error_re() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| {
        regex::Regex::new(r"(?mi)was unexpected at this time\.\s*$").expect("valid regex")
    })
}

/// True only for shell PARSE errors (the shell rejected the command before
/// the program ran), never for command-not-found or a program's own exit-2.
pub(crate) fn shell_rejected(result: &ContractCommandResult) -> bool {
    if result.exit_code == Some(2) && shell_syntax_error_re().is_match(&result.stderr_tail) {
        return true;
    }
    if cmd_syntax_error_re().is_match(&result.stderr_tail)
        || cmd_syntax_error_re().is_match(&result.stdout_tail)
    {
        return true;
    }
    false
}

/// A harness fault that can be detected immediately from one result, without
/// looking at prior rounds. `None` if the result passed, timed out, or
/// failed for an ordinary reason a worker could fix.
pub(crate) fn immediate_trigger(result: &ContractCommandResult) -> Option<HarnessFaultTrigger> {
    if result.passed {
        return None;
    }
    if result.could_not_start {
        return Some(HarnessFaultTrigger::CouldNotStart);
    }
    if shell_rejected(result) {
        return Some(HarnessFaultTrigger::ShellRejected);
    }
    None
}

/// True only if a prior round recorded the SAME failing digest for this
/// milestone/assertion in a validation stage, a validation finding naming
/// that assertion was recorded after it, and a fix feature for this
/// milestone was created after that finding — i.e. a fix cycle was run to
/// address this exact failure and it came back unchanged.
pub(crate) fn same_failure_after_fix(
    prior_events: &[Event],
    milestone_id: &str,
    assertion_id: &str,
    current_digest: &str,
) -> bool {
    let Some((prior_idx, prior_result)) =
        prior_events
            .iter()
            .enumerate()
            .rev()
            .find_map(|(idx, event)| match &event.kind {
                EventKind::ContractCommandResult {
                    milestone_id: mid,
                    result,
                } if mid == milestone_id
                    && result.assertion_id == assertion_id
                    && result.stage == CommandStage::Validation =>
                {
                    Some((idx, result))
                }
                _ => None,
            })
    else {
        return false;
    };

    if prior_result.passed || prior_result.failure_digest.as_deref() != Some(current_digest) {
        return false;
    }

    // A fix from another validation round or another finding is not
    // evidence that this assertion was retried after a targeted repair.
    let mut subjects = HashSet::new();
    for event in &prior_events[prior_idx + 1..] {
        match &event.kind {
            EventKind::MilestoneValidating { milestone_id: mid } if mid == milestone_id => break,
            EventKind::ValidationFinding {
                milestone_id: mid,
                finding,
                ..
            } if mid == milestone_id => {
                subjects.insert(finding.subject.trim());
            }
            EventKind::FixFeatureCreated {
                milestone_id: mid,
                feature,
            } if mid == milestone_id && subjects.contains(assertion_id) => {
                // Legacy fix specs have no structured link. A single subject
                // is unambiguous. For mixed rounds require an explicit match.
                if let Some(target) = feature.title.strip_prefix("Fix finding: ") {
                    if target.trim() == assertion_id {
                        return true;
                    }
                } else if subjects.len() == 1
                    || feature
                        .validation_criteria
                        .iter()
                        .any(|criterion| criterion.trim() == assertion_id)
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Sets `class = "command-assertion"` on any finding whose trimmed subject
/// names a command assertion and whose class is still empty. Never
/// overwrites a non-empty class set by another classifier.
pub(crate) fn tag_command_assertion_findings(
    findings: &mut [(String, Finding)],
    command_assertion_ids: &HashSet<String>,
) {
    for (_, finding) in findings.iter_mut() {
        if finding.class.is_empty() && command_assertion_ids.contains(finding.subject.trim()) {
            finding.class = "command-assertion".to_string();
        }
    }
}

/// One assertion's harness-fault judgement, paired with its recorded result
/// (if any) for evidence rendering.
pub(crate) struct HarnessFaultEntry<'a> {
    pub assertion_id: &'a str,
    pub trigger: HarnessFaultTrigger,
    pub result: Option<&'a ContractCommandResult>,
}

/// Cuts `text` to its last `max_bytes` bytes, on a UTF-8 char boundary.
fn tail_bytes(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut start = text.len() - max_bytes;
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

fn outcome_marker(result: Option<&ContractCommandResult>) -> String {
    match result {
        None => "no recorded command result".to_string(),
        Some(r) => {
            if r.could_not_start {
                format!(
                    "could not start: {}",
                    r.start_error.as_deref().unwrap_or("unknown error")
                )
            } else if r.timed_out {
                "timed out".to_string()
            } else if let Some(code) = r.exit_code {
                format!("exit code {code}")
            } else if let Some(signal) = r.signal {
                format!("signal {signal}")
            } else {
                "no recorded command result".to_string()
            }
        }
    }
}

fn output_tail(result: Option<&ContractCommandResult>) -> &str {
    match result {
        None => "",
        Some(r) => {
            if !r.stderr_tail.is_empty() {
                &r.stderr_tail
            } else if !r.stdout_tail.is_empty() {
                &r.stdout_tail
            } else {
                r.start_error.as_deref().unwrap_or("")
            }
        }
    }
}

const OPERATOR_OPTIONS: &str = "Operator options: correct the contract (an approved assertion's command cannot be changed by `kranz revise` today, so this means abandoning and re-planning with a corrected contract), or abandon the mission with `kranz abandon`.";

/// Builds the text for `milestone.blocked`: names the milestone and every
/// entry's assertion id, trigger, outcome marker, and an 800-byte (char
/// boundary) output tail; states that no fix feature was created; and
/// closes with truthful operator options.
pub(crate) fn harness_fault_block_reason(
    milestone_id: &str,
    entries: &[HarnessFaultEntry],
) -> String {
    let mut out = format!(
        "Milestone {milestone_id} is blocked: {} contract command assertion(s) failed for reasons no worker can fix (evidence below). No fix feature was created.\n",
        entries.len()
    );
    for entry in entries {
        let marker = outcome_marker(entry.result);
        let tail = tail_bytes(output_tail(entry.result), 800);
        out.push_str(&format!(
            "- assertion {}: {} ({}); output tail: {}\n",
            entry.assertion_id,
            entry.trigger.label(),
            marker,
            tail
        ));
    }
    out.push_str(OPERATOR_OPTIONS);
    out
}

/// Harness-fault judgement for every DUE command result that failed
/// (`passed == false`) in this round: [`immediate_trigger`] first, then —
/// only when the result carries a failure digest — [`same_failure_after_fix`]
/// against `prior_events` (already bounded to the round's start boundary by
/// the caller). Returns one entry per record that triggered; a record with
/// no trigger is silently dropped.
pub(crate) fn harness_fault_entries<'a>(
    records: &'a [ContractCommandResult],
    prior_events: &[Event],
    milestone_id: &str,
) -> Vec<HarnessFaultEntry<'a>> {
    records
        .iter()
        .filter(|r| !r.passed)
        .filter_map(|r| {
            let trigger = immediate_trigger(r).or_else(|| {
                let digest = r.failure_digest.as_deref()?;
                same_failure_after_fix(prior_events, milestone_id, &r.assertion_id, digest)
                    .then_some(HarnessFaultTrigger::SameFailureAfterFix)
            })?;
            Some(HarnessFaultEntry {
                assertion_id: &r.assertion_id,
                trigger,
                result: Some(r),
            })
        })
        .collect()
}

/// Builds the detail text for the orchestrator's decision record: the full
/// stdout/stderr tails, start error, and failure digest per entry.
pub(crate) fn harness_fault_block_detail(entries: &[HarnessFaultEntry]) -> String {
    let mut out = String::new();
    for entry in entries {
        out.push_str(&format!(
            "assertion {}: trigger={}\n",
            entry.assertion_id,
            entry.trigger.label()
        ));
        match entry.result {
            None => out.push_str("  no recorded command result\n"),
            Some(r) => {
                out.push_str(&format!("  stdout_tail: {}\n", r.stdout_tail));
                out.push_str(&format!("  stderr_tail: {}\n", r.stderr_tail));
                out.push_str(&format!(
                    "  start_error: {}\n",
                    r.start_error.as_deref().unwrap_or("")
                ));
                out.push_str(&format!(
                    "  failure_digest: {}\n",
                    r.failure_digest.as_deref().unwrap_or("")
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timestamp::Timestamp;
    use crate::types::{Feature, FeatureOrigin, FeatureStatus};

    fn base_result(assertion_id: &str) -> ContractCommandResult {
        ContractCommandResult {
            assertion_id: assertion_id.to_string(),
            stage: CommandStage::Validation,
            passed: false,
            exit_code: None,
            signal: None,
            timed_out: false,
            could_not_start: false,
            start_error: None,
            duration_ms: 0,
            stdout_tail: String::new(),
            stderr_tail: String::new(),
            stdout_truncated: false,
            stderr_truncated: false,
            failure_digest: Some("sha256:abc".to_string()),
            artefact_ref: None,
        }
    }

    // --- shell_rejected ---

    #[test]
    fn shell_rejected_true_for_dash_and_bash_as_sh_syntax_errors() {
        let mut dash = base_result("a-1");
        dash.exit_code = Some(2);
        dash.stderr_tail = "sh: 1: Syntax error: Unterminated quoted string".to_string();
        assert!(shell_rejected(&dash));

        let mut bash_eof = base_result("a-1");
        bash_eof.exit_code = Some(2);
        bash_eof.stderr_tail =
            "sh: -c: line 0: unexpected EOF while looking for matching `\"'".to_string();
        assert!(shell_rejected(&bash_eof));

        let mut bash_syntax = base_result("a-1");
        bash_syntax.exit_code = Some(2);
        bash_syntax.stderr_tail =
            "sh: -c: line 1: syntax error: unexpected end of file".to_string();
        assert!(shell_rejected(&bash_syntax));

        let mut bash_near_unexpected = base_result("a-1");
        bash_near_unexpected.exit_code = Some(2);
        bash_near_unexpected.stderr_tail =
            "sh: line 1: syntax error near unexpected token `)'".to_string();
        assert!(shell_rejected(&bash_near_unexpected));
    }

    #[test]
    fn shell_rejected_true_for_cmd_was_unexpected() {
        let mut result = base_result("a-1");
        result.exit_code = Some(1);
        result.stderr_tail = "\")\" was unexpected at this time.".to_string();
        assert!(shell_rejected(&result));
    }

    #[test]
    fn shell_rejected_false_for_not_found_and_not_recognized() {
        let mut not_found = base_result("a-1");
        not_found.exit_code = Some(127);
        not_found.stderr_tail = "sh: 1: foo: not found".to_string();
        assert!(!shell_rejected(&not_found));

        let mut not_recognized = base_result("a-1");
        not_recognized.exit_code = Some(9009);
        not_recognized.stderr_tail =
            "'foo' is not recognized as an internal or external command".to_string();
        assert!(!shell_rejected(&not_recognized));
    }

    #[test]
    fn shell_rejected_false_for_program_exit_2_and_unprefixed_syntax_error() {
        let mut program_exit2 = base_result("a-1");
        program_exit2.exit_code = Some(2);
        program_exit2.stderr_tail = "ls: cannot access 'x': No such file or directory".to_string();
        assert!(!shell_rejected(&program_exit2));

        let mut cd_exit2 = base_result("a-1");
        cd_exit2.exit_code = Some(2);
        cd_exit2.stderr_tail = "sh: 1: cd: can't cd to x".to_string();
        assert!(!shell_rejected(&cd_exit2));

        let mut unprefixed = base_result("a-1");
        unprefixed.exit_code = Some(2);
        unprefixed.stderr_tail = "error: syntax error in fixture".to_string();
        assert!(!shell_rejected(&unprefixed));
    }

    // --- immediate_trigger ---

    #[test]
    fn immediate_trigger_matches_could_not_start_shell_rejected_and_benign_cases() {
        let mut could_not_start = base_result("a-1");
        could_not_start.could_not_start = true;
        could_not_start.start_error = Some("spawn failed".to_string());
        assert_eq!(
            immediate_trigger(&could_not_start),
            Some(HarnessFaultTrigger::CouldNotStart)
        );

        let mut shell_rej = base_result("a-1");
        shell_rej.exit_code = Some(2);
        shell_rej.stderr_tail = "sh: 1: Syntax error: Unterminated quoted string".to_string();
        assert_eq!(
            immediate_trigger(&shell_rej),
            Some(HarnessFaultTrigger::ShellRejected)
        );

        let mut passed = base_result("a-1");
        passed.passed = true;
        passed.failure_digest = None;
        assert_eq!(immediate_trigger(&passed), None);

        let mut timed_out = base_result("a-1");
        timed_out.timed_out = true;
        assert_eq!(immediate_trigger(&timed_out), None);

        let mut ordinary = base_result("a-1");
        ordinary.exit_code = Some(1);
        ordinary.stderr_tail = "assertion failed: expected 2 got 3".to_string();
        assert_eq!(immediate_trigger(&ordinary), None);
    }

    // --- same_failure_after_fix ---

    fn event(seq: u64, mission_id: &str, kind: EventKind) -> Event {
        Event {
            seq,
            ts: Timestamp::now(),
            mission_id: mission_id.to_string(),
            kind,
        }
    }

    fn feature_stub() -> Feature {
        Feature {
            id: "f-1".to_string(),
            title: "fix it".to_string(),
            spec: "fix it".to_string(),
            validation_criteria: vec![],
            origin: FeatureOrigin::Fix,
            status: FeatureStatus::Pending,
            worker_runs: vec![],
            commits: vec![],
            respawns: 0,
        }
    }

    fn finding_for(subject: &str) -> Finding {
        Finding {
            subject: subject.to_string(),
            severity: "major".to_string(),
            evidence: "evidence".to_string(),
            suggested_fix: String::new(),
            class: String::new(),
            rule: None,
            command_outcome: None,
        }
    }

    #[test]
    fn same_failure_after_fix_true_when_digest_finding_and_fixfeature_all_line_up() {
        let mut result = base_result("a-1");
        result.failure_digest = Some("sha256:same".to_string());
        let events = vec![
            event(
                1,
                "m",
                EventKind::ContractCommandResult {
                    milestone_id: "ms-1".to_string(),
                    result,
                },
            ),
            event(
                2,
                "m",
                EventKind::ValidationFinding {
                    milestone_id: "ms-1".to_string(),
                    run_id: "r-1".to_string(),
                    finding: finding_for("a-1"),
                },
            ),
            event(
                3,
                "m",
                EventKind::FixFeatureCreated {
                    milestone_id: "ms-1".to_string(),
                    feature: feature_stub(),
                },
            ),
        ];
        assert!(same_failure_after_fix(
            &events,
            "ms-1",
            "a-1",
            "sha256:same"
        ));
    }

    #[test]
    fn unrelated_fix_does_not_escalate_a_repeated_command_failure() {
        let mut result = base_result("a-1");
        result.failure_digest = Some("digest".into());
        let events = [
            event(
                1,
                "m",
                EventKind::ContractCommandResult {
                    milestone_id: "ms".into(),
                    result,
                },
            ),
            event(
                2,
                "m",
                EventKind::ValidationFinding {
                    milestone_id: "ms".into(),
                    run_id: "r".into(),
                    finding: finding_for("a-1"),
                },
            ),
            event(
                3,
                "m",
                EventKind::ValidationFinding {
                    milestone_id: "ms".into(),
                    run_id: "r".into(),
                    finding: finding_for("a-2"),
                },
            ),
            event(
                4,
                "m",
                EventKind::FixFeatureCreated {
                    milestone_id: "ms".into(),
                    feature: Feature {
                        title: "Fix finding: a-2".into(),
                        ..feature_stub()
                    },
                },
            ),
        ];
        assert!(!same_failure_after_fix(&events, "ms", "a-1", "digest"));
    }

    #[test]
    fn same_failure_after_fix_false_on_different_digest_no_finding_or_no_fixfeature() {
        let mut result = base_result("a-1");
        result.failure_digest = Some("sha256:same".to_string());

        // Different digest this round.
        let events_different_digest = vec![
            event(
                1,
                "m",
                EventKind::ContractCommandResult {
                    milestone_id: "ms-1".to_string(),
                    result: result.clone(),
                },
            ),
            event(
                2,
                "m",
                EventKind::ValidationFinding {
                    milestone_id: "ms-1".to_string(),
                    run_id: "r-1".to_string(),
                    finding: finding_for("a-1"),
                },
            ),
            event(
                3,
                "m",
                EventKind::FixFeatureCreated {
                    milestone_id: "ms-1".to_string(),
                    feature: feature_stub(),
                },
            ),
        ];
        assert!(!same_failure_after_fix(
            &events_different_digest,
            "ms-1",
            "a-1",
            "sha256:different"
        ));

        // No finding after the result.
        let events_no_finding = vec![event(
            1,
            "m",
            EventKind::ContractCommandResult {
                milestone_id: "ms-1".to_string(),
                result: result.clone(),
            },
        )];
        assert!(!same_failure_after_fix(
            &events_no_finding,
            "ms-1",
            "a-1",
            "sha256:same"
        ));

        // Finding present but no fix feature after it.
        let events_no_fixfeature = vec![
            event(
                1,
                "m",
                EventKind::ContractCommandResult {
                    milestone_id: "ms-1".to_string(),
                    result: result.clone(),
                },
            ),
            event(
                2,
                "m",
                EventKind::ValidationFinding {
                    milestone_id: "ms-1".to_string(),
                    run_id: "r-1".to_string(),
                    finding: finding_for("a-1"),
                },
            ),
        ];
        assert!(!same_failure_after_fix(
            &events_no_fixfeature,
            "ms-1",
            "a-1",
            "sha256:same"
        ));

        // Everything lines up, but for a different milestone.
        let events_other_milestone = vec![
            event(
                1,
                "m",
                EventKind::ContractCommandResult {
                    milestone_id: "ms-1".to_string(),
                    result,
                },
            ),
            event(
                2,
                "m",
                EventKind::ValidationFinding {
                    milestone_id: "ms-1".to_string(),
                    run_id: "r-1".to_string(),
                    finding: finding_for("a-1"),
                },
            ),
            event(
                3,
                "m",
                EventKind::FixFeatureCreated {
                    milestone_id: "ms-1".to_string(),
                    feature: feature_stub(),
                },
            ),
        ];
        assert!(!same_failure_after_fix(
            &events_other_milestone,
            "ms-2",
            "a-1",
            "sha256:same"
        ));
    }

    // --- tag_command_assertion_findings ---

    #[test]
    fn tag_command_assertion_findings_tags_only_matching_empty_class_findings() {
        let mut command_ids = HashSet::new();
        command_ids.insert("a-1".to_string());

        let mut already_tagged = finding_for("a-2");
        already_tagged.class = "out-of-contract-write".to_string();

        let mut findings = vec![
            ("r-1".to_string(), finding_for(" a-1 ")),
            ("r-1".to_string(), already_tagged),
            ("r-1".to_string(), finding_for("a-3")),
        ];

        tag_command_assertion_findings(&mut findings, &command_ids);

        assert_eq!(findings[0].1.class, "command-assertion");
        assert_eq!(findings[1].1.class, "out-of-contract-write");
        assert_eq!(findings[2].1.class, "");
    }

    // --- harness_fault_block_reason / detail ---

    #[test]
    fn harness_fault_block_reason_contains_required_elements_and_cuts_tail_on_char_boundary() {
        let multibyte_prefix = "é".repeat(500); // 1000 bytes, straddles an 800-byte cut
        let mut result = base_result("a-1");
        result.exit_code = Some(2);
        result.stderr_tail = format!("{multibyte_prefix}END");

        let entries = vec![HarnessFaultEntry {
            assertion_id: "a-1",
            trigger: HarnessFaultTrigger::ShellRejected,
            result: Some(&result),
        }];

        let reason = harness_fault_block_reason("ms-1", &entries);

        assert!(reason.contains("ms-1"));
        assert!(reason.contains("a-1"));
        assert!(reason.contains("shell rejected the command before the program ran"));
        assert!(reason.contains("exit code 2"));
        assert!(reason.contains("evidence"));
        assert!(reason.contains("No fix feature was created"));
        assert!(reason.contains("kranz revise"));
        assert!(reason.contains("kranz abandon"));
        assert!(reason.ends_with(OPERATOR_OPTIONS));
        assert!(reason.contains("END"));

        let tail_line = reason.lines().find(|l| l.contains("output tail")).unwrap();
        let tail_start = tail_line.find("output tail: ").unwrap() + "output tail: ".len();
        assert!(tail_line[tail_start..].len() <= 800);

        let could_not_start_result = {
            let mut r = base_result("a-2");
            r.could_not_start = true;
            r.start_error = Some("spawn failed: no such file".to_string());
            r
        };
        let cns_entries = vec![HarnessFaultEntry {
            assertion_id: "a-2",
            trigger: HarnessFaultTrigger::CouldNotStart,
            result: Some(&could_not_start_result),
        }];
        let cns_reason = harness_fault_block_reason("ms-1", &cns_entries);
        assert!(cns_reason.contains("could not start: spawn failed: no such file"));

        let no_result_entries = vec![HarnessFaultEntry {
            assertion_id: "a-3",
            trigger: HarnessFaultTrigger::OrchestratorJudgement("author broke it".to_string()),
            result: None,
        }];
        let no_result_reason = harness_fault_block_reason("ms-1", &no_result_entries);
        assert!(no_result_reason.contains("no recorded command result"));
        assert!(no_result_reason.contains("orchestrator judged the command author-broken"));
    }

    // --- harness_fault_entries ---

    #[test]
    fn harness_fault_entries_includes_immediate_and_same_digest_excludes_ordinary_and_passed() {
        let mut could_not_start = base_result("a-1");
        could_not_start.could_not_start = true;
        could_not_start.start_error = Some("spawn failed".to_string());

        let mut ordinary = base_result("a-2");
        ordinary.exit_code = Some(1);
        ordinary.stderr_tail = "assertion failed: expected 2 got 3".to_string();

        let mut passed = base_result("a-3");
        passed.passed = true;
        passed.failure_digest = None;

        let mut same_digest = base_result("a-4");
        same_digest.failure_digest = Some("sha256:same".to_string());

        let prior_result = {
            let mut r = base_result("a-4");
            r.failure_digest = Some("sha256:same".to_string());
            r
        };
        let prior_events = vec![
            event(
                1,
                "m",
                EventKind::ContractCommandResult {
                    milestone_id: "ms-1".to_string(),
                    result: prior_result,
                },
            ),
            event(
                2,
                "m",
                EventKind::ValidationFinding {
                    milestone_id: "ms-1".to_string(),
                    run_id: "r-1".to_string(),
                    finding: finding_for("a-4"),
                },
            ),
            event(
                3,
                "m",
                EventKind::FixFeatureCreated {
                    milestone_id: "ms-1".to_string(),
                    feature: feature_stub(),
                },
            ),
        ];

        let records = vec![could_not_start, ordinary, passed, same_digest];
        let entries = harness_fault_entries(&records, &prior_events, "ms-1");

        let ids: Vec<&str> = entries.iter().map(|e| e.assertion_id).collect();
        assert_eq!(ids, vec!["a-1", "a-4"]);
        assert_eq!(entries[0].trigger, HarnessFaultTrigger::CouldNotStart);
        assert_eq!(entries[1].trigger, HarnessFaultTrigger::SameFailureAfterFix);
    }

    #[test]
    fn harness_fault_entries_empty_for_all_passing_or_ordinary_failures() {
        let mut passed = base_result("a-1");
        passed.passed = true;
        passed.failure_digest = None;

        let mut ordinary = base_result("a-2");
        ordinary.exit_code = Some(1);
        ordinary.stderr_tail = "assertion failed".to_string();

        let records = vec![passed, ordinary];
        let entries = harness_fault_entries(&records, &[], "ms-1");
        assert!(entries.is_empty());
    }

    #[test]
    fn harness_fault_block_detail_carries_full_tails_and_digest() {
        let mut result = base_result("a-1");
        result.stdout_tail = "full stdout".to_string();
        result.stderr_tail = "full stderr".to_string();
        result.failure_digest = Some("sha256:deadbeef".to_string());

        let entries = vec![HarnessFaultEntry {
            assertion_id: "a-1",
            trigger: HarnessFaultTrigger::CouldNotStart,
            result: Some(&result),
        }];

        let detail = harness_fault_block_detail(&entries);
        assert!(detail.contains("full stdout"));
        assert!(detail.contains("full stderr"));
        assert!(detail.contains("sha256:deadbeef"));

        let none_entries = vec![HarnessFaultEntry {
            assertion_id: "a-2",
            trigger: HarnessFaultTrigger::SameFailureAfterFix,
            result: None,
        }];
        let none_detail = harness_fault_block_detail(&none_entries);
        assert!(none_detail.contains("no recorded command result"));
    }
}
