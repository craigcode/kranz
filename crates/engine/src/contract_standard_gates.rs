//! The `uncovered-standard-gate` check (operator decision D-X1): at plan
//! approval, compares the contract's `check: command` assertions against an
//! operator-configured list of the repository's standard gates
//! (`MissionConfig::standard_gates`, config key `standardGates`) and records
//! which configured gates no command assertion covers.
//!
//! Advisory only (D-X1): approval is never refused over this report, exactly
//! like [`crate::contract_gates`]. Approval-only: unlike the gates in that
//! module, this one is never registered through [`crate::gate::GatePipeline`]
//! and never runs at the final gate or in pack surfaces — it exists purely to
//! surface the gap at the point a human reviews and approves the plan.
//!
//! Pure string comparison: this module never executes any command, the
//! contract's or the operator's. It only normalizes and compares text.

use crate::contract_gates::{outcome_from_findings, UNCOVERED_STANDARD_GATE};
use crate::gate::{GateKind, GateReport};
use crate::types::{Assertion, AssertionCheck};

/// Collapse a command string to a single line of single-spaced words, so
/// whitespace-only differences never affect coverage.
fn normalize(command: &str) -> String {
    command.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// True iff `gate` is covered by `contract_command`: either the same command
/// (after normalization), or `contract_command` is the documented
/// anti-vacuity wrapper (AGENTS.md rule 5) around an inner command that
/// matches `gate`.
pub(crate) fn covers(contract_command: &str, gate: &str) -> bool {
    let command = normalize(contract_command);
    let gate = normalize(gate);
    if command == gate {
        return true;
    }
    match wrapped_inner_command(&command) {
        Some(inner) => inner == gate,
        None => false,
    }
}

/// Recognize the exact anti-vacuity wrapper shape and return its inner
/// command when the input matches it letter-for-letter (modulo the variable
/// name, an optional `| tail -n <digits>` and the grep pattern), nothing
/// following the closing quote of the final `grep -qE '...'`.
fn wrapped_inner_command(command: &str) -> Option<String> {
    // `<V>=$(<INNER> 2>&1); rc=$?; printf '%s\n' "$<V>"<TAIL>; [ "$rc" -eq 0 ] && printf '%s\n' "$<V>" | grep -qE '<PATTERN>'`
    let (var, rest) = command.split_once("=$(")?;
    if var.is_empty() || !is_var_name(var) {
        return None;
    }
    let (inner, rest) = rest.split_once(" 2>&1); rc=$?; printf '%s\\n' \"$")?;
    let rest = rest.strip_prefix(var)?;
    let rest = rest.strip_prefix('"')?;

    // Optional `| tail -n <digits>` right after the first printf's argument.
    let rest = match rest.strip_prefix(" | tail -n ") {
        Some(after_tail) => {
            let digits_end = after_tail.find(|c: char| !c.is_ascii_digit())?;
            if digits_end == 0 {
                return None;
            }
            &after_tail[digits_end..]
        }
        None => rest,
    };

    let rest = rest.strip_prefix("; [ \"$rc\" -eq 0 ] && printf '%s\\n' \"$")?;
    let rest = rest.strip_prefix(var)?;
    let rest = rest.strip_prefix("\" | grep -qE '")?;

    // Nothing may follow the closing quote of the grep pattern, and the
    // pattern itself must contain no single quote.
    let closing = rest.rfind('\'')?;
    if closing != rest.len() - 1 {
        return None;
    }
    let pattern = &rest[..closing];
    if pattern.contains('\'') {
        return None;
    }

    Some(inner.to_string())
}

fn is_var_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Dedupe `standard_gates` by normalized text, keeping config order.
fn deduped_gates(standard_gates: &[String]) -> Vec<&String> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for gate in standard_gates {
        let key = normalize(gate);
        if !seen.contains(&key) {
            seen.push(key);
            out.push(gate);
        }
    }
    out
}

/// Build the `uncovered-standard-gate` report. Returns an empty vec when
/// `standard_gates` is empty — absence over invention: no configured list
/// means no report and no `gate.result`.
pub(crate) fn standard_gate_reports(
    contract: &[Assertion],
    standard_gates: &[String],
) -> Vec<GateReport> {
    if standard_gates.is_empty() {
        return Vec::new();
    }

    let commands: Vec<&str> = contract
        .iter()
        .filter(|a| a.check == AssertionCheck::Command)
        .filter_map(|a| a.command.as_deref())
        .collect();

    let findings: Vec<String> = deduped_gates(standard_gates)
        .into_iter()
        .filter(|gate| !commands.iter().any(|command| covers(command, gate)))
        .map(|gate| {
            format!(
                "standard gate `{gate}` is not covered by any command assertion — run it bare \
                 or in the anti-vacuity form"
            )
        })
        .collect();

    vec![GateReport {
        name: UNCOVERED_STANDARD_GATE.to_string(),
        kind: GateKind::Deterministic,
        outcome: outcome_from_findings(UNCOVERED_STANDARD_GATE, findings),
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::GateVerdict;

    fn command_assertion(id: &str, command: &str) -> Assertion {
        Assertion {
            id: id.to_string(),
            statement: format!("statement for {id}"),
            check: AssertionCheck::Command,
            command: Some(command.to_string()),
            milestone: None,
            negative_control: None,
            timeout_secs: None,
            pty_script: None,
        }
    }

    fn agent_judgement_assertion(id: &str) -> Assertion {
        Assertion {
            id: id.to_string(),
            statement: format!("statement for {id}"),
            check: AssertionCheck::AgentJudgement,
            command: None,
            milestone: None,
            negative_control: None,
            timeout_secs: None,
            pty_script: None,
        }
    }

    #[test]
    fn standard_gates_match_bare_and_whitespace_normalised_command_covers() {
        assert!(covers(
            "cargo test --workspace",
            "cargo   test \t--workspace"
        ));
        assert!(covers(
            "  cargo test --workspace  ",
            "cargo test --workspace"
        ));
        assert!(!covers(
            "cargo test -p kranz-engine",
            "cargo test --workspace"
        ));
    }

    #[test]
    fn standard_gates_match_anti_vacuity_wrapper_covers() {
        let plain = "out=$(cargo test --workspace 2>&1); rc=$?; printf '%s\\n' \"$out\"; \
                     [ \"$rc\" -eq 0 ] && printf '%s\\n' \"$out\" | grep -qE 'test result: ok\\. [1-9]'";
        assert!(covers(plain, "cargo test --workspace"));

        let tailed = "out=$(cargo test --workspace 2>&1); rc=$?; printf '%s\\n' \"$out\" | tail -n 60; \
                      [ \"$rc\" -eq 0 ] && printf '%s\\n' \"$out\" | grep -qE 'test result: ok\\. [1-9]'";
        assert!(covers(tailed, "cargo test --workspace"));
    }

    #[test]
    fn standard_gates_match_filtered_test_command_does_not_cover_workspace_gate() {
        let gate = "cargo test --workspace";
        assert!(!covers("cargo test -p kranz-engine --lib foo_", gate));

        let wrapped_filtered = "out=$(cargo test -p kranz-engine --lib foo_ 2>&1); rc=$?; \
                                 printf '%s\\n' \"$out\"; [ \"$rc\" -eq 0 ] && printf '%s\\n' \"$out\" \
                                 | grep -qE 'test result: ok\\. [1-9]'";
        assert!(!covers(wrapped_filtered, gate));

        let wrapped_workspace_filtered = "out=$(cargo test --workspace foo_ 2>&1); rc=$?; \
                                           printf '%s\\n' \"$out\"; [ \"$rc\" -eq 0 ] && printf '%s\\n' \"$out\" \
                                           | grep -qE 'test result: ok\\. [1-9]'";
        assert!(!covers(wrapped_workspace_filtered, gate));
    }

    #[test]
    fn standard_gates_match_old_pipe_chain_and_extra_flags_do_not_cover() {
        let gate = "cargo test --workspace";
        assert!(!covers(
            "cargo test --workspace 2>&1 | grep -qE 'test result: ok'",
            gate
        ));
        assert!(!covers(
            "cargo fmt --all --check && cargo test --workspace",
            gate
        ));
        assert!(!covers("cargo test --workspace --no-fail-fast", gate));
        assert!(!covers("RUST_BACKTRACE=1 cargo test --workspace", gate));

        let trailing_after_grep = "out=$(cargo test --workspace 2>&1); rc=$?; printf '%s\\n' \"$out\"; \
                                    [ \"$rc\" -eq 0 ] && printf '%s\\n' \"$out\" | grep -qE 'ok' && echo done";
        assert!(!covers(trailing_after_grep, gate));
    }

    #[test]
    fn standard_gates_report_absent_list_produces_no_report() {
        let contract = vec![command_assertion("a1", "cargo test --workspace")];
        assert!(standard_gate_reports(&contract, &[]).is_empty());
    }

    #[test]
    fn standard_gates_report_uncovered_gate_fails_and_names_it() {
        let contract = vec![command_assertion(
            "a1",
            "out=$(cargo test --workspace foo_ 2>&1); rc=$?; printf '%s\\n' \"$out\"; \
             [ \"$rc\" -eq 0 ] && printf '%s\\n' \"$out\" | grep -qE 'test result: ok\\. [1-9]'",
        )];
        let gates = vec!["cargo test --workspace".to_string()];
        let reports = standard_gate_reports(&contract, &gates);
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].outcome.verdict, GateVerdict::Fail);
        let detail = reports[0]
            .outcome
            .artefact
            .detail
            .clone()
            .unwrap_or_default();
        assert!(detail.contains("cargo test --workspace"), "{detail}");
    }

    #[test]
    fn standard_gates_report_covered_gates_pass() {
        let wrapped = "out=$(cargo clippy --workspace --all-targets -- -D warnings 2>&1); rc=$?; \
                        printf '%s\\n' \"$out\"; [ \"$rc\" -eq 0 ] && printf '%s\\n' \"$out\" \
                        | grep -qE 'ok'";
        let contract = vec![
            command_assertion("a1", "cargo test --workspace"),
            command_assertion("a2", wrapped),
        ];
        let gates = vec![
            "cargo test --workspace".to_string(),
            "cargo clippy --workspace --all-targets -- -D warnings".to_string(),
        ];
        let reports = standard_gate_reports(&contract, &gates);
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].outcome.verdict, GateVerdict::Pass);
    }

    #[test]
    fn standard_gates_report_contract_without_command_assertions_fails_for_every_gate() {
        let contract = vec![
            agent_judgement_assertion("a1"),
            agent_judgement_assertion("a2"),
        ];
        let gates = vec![
            "cargo test --workspace".to_string(),
            "cargo clippy --workspace --all-targets -- -D warnings".to_string(),
        ];
        let reports = standard_gate_reports(&contract, &gates);
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].outcome.verdict, GateVerdict::Fail);
        let detail = reports[0]
            .outcome
            .artefact
            .detail
            .clone()
            .unwrap_or_default();
        assert!(detail.contains("cargo test --workspace"), "{detail}");
        assert!(
            detail.contains("cargo clippy --workspace --all-targets -- -D warnings"),
            "{detail}"
        );
    }
}
