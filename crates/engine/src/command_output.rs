//! Scrubbed, size-bounded artefacts for failed contract command output.
//!
//! [`crate::command_result::bound_tail`] keeps a short (4 KiB) scrubbed tail
//! inline in the event log so every run is diffable without touching disk.
//! That's too little to debug a real failure from. This module writes the
//! fuller [`crate::command_exec::ARTEFACT_TAIL_BYTES`]-bounded raw tail
//! (`stdout_long_tail` / `stderr_long_tail` on
//! [`ContractCommandRun`](crate::command_exec::ContractCommandRun)) to an
//! uncommitted file under `<runs_dir>/contract-output/`, scrubbed the same
//! way (scrub-then-bound, so a secret can never straddle the cut and leak
//! half of itself) — worker and validator sandboxes don't get `runs/`, so
//! this is where the lint-resistant debugging detail lives.

use crate::command_exec::{ContractCommandRun, ARTEFACT_TAIL_BYTES};
use crate::command_result::CommandStage;
use crate::types::CommandOutcome;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The exit-status label used in command-outcome evidence lines: the exit
/// code, or `signal N` when the process was killed by a signal, or `none`
/// when neither is known (e.g. a timeout with no code).
pub(crate) fn exit_status_label(run: &ContractCommandRun) -> String {
    if let Some(code) = run.code {
        code.to_string()
    } else if let Some(signal) = run.signal {
        format!("signal {signal}")
    } else {
        "none".to_string()
    }
}

/// Builds the engine-written [`CommandOutcome`] for a completed contract
/// command run: exit status/signal, whether it timed out or could not
/// start, the resolved timeout, and (when the run failed) the kept-output
/// artefact path.
pub(crate) fn command_outcome(
    run: &ContractCommandRun,
    limit_secs: u64,
    limit_source: &str,
    artefact_ref: Option<String>,
) -> CommandOutcome {
    let printed_nothing = run.stdout_long_tail.is_empty()
        && run.stderr_long_tail.is_empty()
        && !run.timed_out
        && run.could_not_start.is_none();
    CommandOutcome {
        exit_code: run.code,
        signal: run.signal,
        timed_out: run.timed_out,
        could_not_start: run.could_not_start.is_some(),
        limit_secs: Some(limit_secs),
        limit_source: Some(limit_source.to_string()),
        artefact_ref,
        printed_nothing,
    }
}

/// The `exit status: ...; timed out: ...[; full output tail kept at ...]`
/// line appended to a final-gate command-assertion finding's evidence.
pub(crate) fn command_outcome_evidence_line(
    run: &ContractCommandRun,
    artefact_rel: Option<&str>,
) -> String {
    let exit_status = exit_status_label(run);
    let timed_out = if run.timed_out { "yes" } else { "no" };
    match artefact_rel {
        Some(rel) => format!(
            "exit status: {exit_status}; timed out: {timed_out}; full output tail kept at {rel}"
        ),
        None => format!("exit status: {exit_status}; timed out: {timed_out}"),
    }
}

/// The `exit status: ...; output kept at ...` suffix appended to a
/// validation-round evidence line for a failing command assertion: the
/// functional validator cannot read the kept-output artefact, but the line
/// tells it which assertion the tail belongs to.
pub(crate) fn validation_outcome_suffix(run: &ContractCommandRun, artefact_rel: &str) -> String {
    format!(
        "exit status: {}; output kept at {artefact_rel}",
        exit_status_label(run)
    )
}

/// The directory under `runs_dir` that holds contract-command output
/// artefacts.
pub(crate) fn contract_output_dir(runs_dir: &Path) -> PathBuf {
    runs_dir.join("contract-output")
}

/// Creates [`contract_output_dir`] (and any missing parents) if absent.
pub(crate) fn ensure_contract_output_dir(runs_dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(contract_output_dir(runs_dir))
}

/// The kebab wire value for a [`CommandStage`], matching its serde rename.
fn stage_wire_value(stage: CommandStage) -> &'static str {
    match stage {
        CommandStage::Validation => "validation",
        CommandStage::ValidationNotdue => "validation-notdue",
        CommandStage::FinalGate => "final-gate",
    }
}

/// Replaces every byte outside `[A-Za-z0-9._-]` with `_`, so a hostile
/// assertion id (`../../etc`, `a/b`) can never escape
/// [`contract_output_dir`] or inject path separators into the filename.
fn sanitise_component(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Scrubs `text`, then keeps at most [`ARTEFACT_TAIL_BYTES`] bytes from the
/// end, cutting on a UTF-8 char boundary. Mirrors
/// [`crate::command_result::bound_tail`] at the larger artefact size.
fn scrub_and_bound(text: &str) -> (String, bool) {
    let scrubbed = crate::scrub::scrub(text);
    if scrubbed.len() <= ARTEFACT_TAIL_BYTES {
        return (scrubbed, false);
    }
    let mut start = scrubbed.len() - ARTEFACT_TAIL_BYTES;
    while start < scrubbed.len() && !scrubbed.is_char_boundary(start) {
        start += 1;
    }
    (scrubbed[start..].to_string(), true)
}

/// Writes the scrubbed, size-bounded stdout/stderr tails of a failed
/// contract command run to `<runs_dir>/contract-output/`, returning the
/// mission-relative path (`runs/contract-output/<file>`) on success, or
/// `None` on any io failure.
///
/// Each write targets a fresh `-<n>.log` suffix, `create_new` starting from
/// n = 1, so a re-run of the same assertion at the same stage never
/// overwrites an earlier round's evidence.
pub(crate) fn write_failed_output(
    runs_dir: &Path,
    milestone_id: &str,
    stage: CommandStage,
    assertion_id: &str,
    run: &ContractCommandRun,
    limit_secs: u64,
) -> Option<String> {
    ensure_contract_output_dir(runs_dir).ok()?;
    let dir = contract_output_dir(runs_dir);

    let milestone = sanitise_component(milestone_id);
    let stage_name = stage_wire_value(stage);
    let assertion = sanitise_component(assertion_id);

    let mut n: u64 = 1;
    let (path, mut file) = loop {
        let name = format!("{milestone}-{stage_name}-{assertion}-{n}.log");
        let path = dir.join(&name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => break (path, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                n += 1;
                continue;
            }
            Err(_) => return None,
        }
    };

    let content = render_content(assertion_id, stage, milestone_id, run, limit_secs);
    file.write_all(content.as_bytes()).ok()?;

    let file_name = path.file_name()?.to_str()?;
    Some(format!("runs/contract-output/{file_name}"))
}

fn render_content(
    assertion_id: &str,
    stage: CommandStage,
    milestone_id: &str,
    run: &ContractCommandRun,
    limit_secs: u64,
) -> String {
    let mut out = String::new();

    out.push_str(&format!("assertion: {assertion_id}\n"));
    out.push_str(&format!("stage: {}\n", stage_wire_value(stage)));
    out.push_str(&format!("milestone: {milestone_id}\n"));
    out.push_str(&format!(
        "exit code: {}\n",
        run.code
            .map_or_else(|| "none".to_string(), |c| c.to_string())
    ));
    out.push_str(&format!(
        "signal: {}\n",
        run.signal
            .map_or_else(|| "none".to_string(), |s| s.to_string())
    ));
    out.push_str(&format!(
        "timed out: {} (limit {limit_secs}s)\n",
        if run.timed_out { "yes" } else { "no" }
    ));
    if let Some(start_error) = &run.could_not_start {
        out.push_str(&format!("could not start: {start_error}\n"));
    }
    out.push_str(&format!("duration: {}ms\n", run.duration.as_millis()));

    let (stdout, stdout_truncated) = scrub_and_bound(&run.stdout_long_tail);
    let (stderr, stderr_truncated) = scrub_and_bound(&run.stderr_long_tail);

    out.push_str(&format!(
        "\n--- stdout (last {} bytes kept; truncated: {}) ---\n",
        stdout.len(),
        if stdout_truncated { "yes" } else { "no" }
    ));
    out.push_str(&stdout);
    out.push_str(&format!(
        "\n\n--- stderr (last {} bytes kept; truncated: {}) ---\n",
        stderr.len(),
        if stderr_truncated { "yes" } else { "no" }
    ));
    out.push_str(&stderr);
    out.push('\n');

    if stdout.is_empty() && stderr.is_empty() && !run.timed_out && run.could_not_start.is_none() {
        out.push_str(
            "\nnote: the command printed nothing on stdout or stderr; it may have captured \
             its own output in a variable or run a quiet grep.\n",
        );
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn base_run() -> ContractCommandRun {
        ContractCommandRun {
            code: Some(1),
            output: String::new(),
            timed_out: false,
            signal: None,
            could_not_start: None,
            stdout_tail: String::new(),
            stderr_tail: String::new(),
            stdout_long_tail: String::new(),
            stderr_long_tail: String::new(),
            duration: Duration::from_millis(250),
        }
    }

    #[test]
    fn failed_output_contains_line_and_exit_code() {
        let tmp = tempfile::TempDir::new().unwrap();
        let mut run = base_run();
        run.code = Some(7);
        run.stderr_long_tail = "boom\nFAILED-TEST-LINE\n".to_string();

        let path =
            write_failed_output(tmp.path(), "m-1", CommandStage::Validation, "a-1", &run, 60)
                .expect("write succeeds");

        assert_eq!(path, "runs/contract-output/m-1-validation-a-1-1.log");
        let contents = std::fs::read_to_string(tmp.path().join(&path["runs/".len()..])).unwrap();
        assert!(contents.contains("FAILED-TEST-LINE"));
        assert!(contents.contains("exit code: 7"));
    }

    #[test]
    fn failed_output_scrubs_secret_straddling_the_raw_cut() {
        let tmp = tempfile::TempDir::new().unwrap();
        let secret = ["sk-ant-api03-", &"A".repeat(40)].concat();
        let filler = "x ".repeat((ARTEFACT_TAIL_BYTES - 20) / 2);
        let text = format!("{secret}{filler} tail-end");

        // Control: the secret straddles the raw ARTEFACT_TAIL_BYTES cut, so
        // bounding before scrubbing would leak the back half of it.
        let raw_window = &text[text.len() - ARTEFACT_TAIL_BYTES..];
        assert!(raw_window.contains("AAAAAAAAAA"));
        assert!(!raw_window.contains("sk-ant-"));

        let mut run = base_run();
        run.stderr_long_tail = text;

        let path =
            write_failed_output(tmp.path(), "m-1", CommandStage::Validation, "a-1", &run, 60)
                .expect("write succeeds");
        let contents = std::fs::read_to_string(tmp.path().join(&path["runs/".len()..])).unwrap();

        assert!(!contents.contains("AAAAAAAAAA"));
    }

    #[test]
    fn failed_output_repeated_write_never_overwrites_earlier_file() {
        let tmp = tempfile::TempDir::new().unwrap();
        let mut run = base_run();
        run.stderr_long_tail = "first".to_string();

        let first =
            write_failed_output(tmp.path(), "m-1", CommandStage::Validation, "a-1", &run, 60)
                .unwrap();

        run.stderr_long_tail = "second".to_string();
        let second =
            write_failed_output(tmp.path(), "m-1", CommandStage::Validation, "a-1", &run, 60)
                .unwrap();

        assert_eq!(first, "runs/contract-output/m-1-validation-a-1-1.log");
        assert_eq!(second, "runs/contract-output/m-1-validation-a-1-2.log");

        let first_contents =
            std::fs::read_to_string(tmp.path().join(&first["runs/".len()..])).unwrap();
        assert!(first_contents.contains("first"));
        assert!(!first_contents.contains("second"));
    }

    #[test]
    fn failed_output_hostile_assertion_id_cannot_escape_directory() {
        let tmp = tempfile::TempDir::new().unwrap();
        let run = base_run();

        let path = write_failed_output(
            tmp.path(),
            "../../m",
            CommandStage::Validation,
            "../../etc/passwd",
            &run,
            60,
        )
        .expect("write succeeds");

        assert!(path.starts_with("runs/contract-output/"));
        // The '/'s are only the two path separators of the mission-relative
        // prefix ("runs/" and "contract-output/") — none came from the
        // hostile ids, so the file sits inside contract-output/ as a single
        // component, not nested via a smuggled directory separator.
        assert_eq!(path.matches('/').count(), 2);

        let dir_entries: Vec<_> = std::fs::read_dir(tmp.path().join("contract-output"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(dir_entries.len(), 1);
        // Nothing escaped: only the sanitised file sits inside contract-output/.
        assert!(!tmp.path().join("etc").exists());
    }

    #[test]
    fn failed_output_printed_nothing_note_only_when_both_tails_empty() {
        let tmp = tempfile::TempDir::new().unwrap();
        let run = base_run();

        let path =
            write_failed_output(tmp.path(), "m-1", CommandStage::Validation, "a-1", &run, 60)
                .unwrap();
        let contents = std::fs::read_to_string(tmp.path().join(&path["runs/".len()..])).unwrap();
        assert!(contents.contains("printed nothing"));

        let mut run_with_output = base_run();
        run_with_output.stdout_long_tail = "some output".to_string();
        let path2 = write_failed_output(
            tmp.path(),
            "m-1",
            CommandStage::Validation,
            "a-2",
            &run_with_output,
            60,
        )
        .unwrap();
        let contents2 = std::fs::read_to_string(tmp.path().join(&path2["runs/".len()..])).unwrap();
        assert!(!contents2.contains("printed nothing"));
    }

    #[test]
    fn failed_output_timed_out_header_mentions_limit() {
        let tmp = tempfile::TempDir::new().unwrap();
        let mut run = base_run();
        run.timed_out = true;
        run.code = None;

        let path =
            write_failed_output(tmp.path(), "m-1", CommandStage::FinalGate, "a-1", &run, 120)
                .unwrap();
        let contents = std::fs::read_to_string(tmp.path().join(&path["runs/".len()..])).unwrap();
        assert!(contents.contains("timed out: yes (limit 120s)"));
        // A timed-out run with empty tails is not "printed nothing" territory.
        assert!(!contents.contains("printed nothing"));
    }
}
