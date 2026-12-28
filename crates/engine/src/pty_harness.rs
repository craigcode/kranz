//! Pty-driven functional validation (ticket `.kranz/tickets/pty-functional-validation.md`):
//! terminal-interactive deliverables — REPLs, TUIs, interactive CLIs — are
//! driven by the engine through a scripted pty session, and the functional
//! validator judges the per-step verdicts as authoritative evidence, exactly
//! like it judges engine-run contract-command output (validator repair 3/5).
//!
//! This is VALIDATOR tooling, not an execution feature: the script judges
//! what the delivered software DOES on a terminal and never feeds work back
//! into the mission (the positioning ADR's retained list — same carve-out
//! the M5 browser/computer-use lane already occupies). Nothing here spawns
//! an agent.
//!
//! ## Mechanism decision (minimal-dependency posture)
//!
//! No pty crate is in the tree (`portable-pty` was the candidate — it would
//! add `anyhow`/`filedescriptor`/`shared_library`/`winapi`-adjacent deps to
//! buy Windows ConPTY this ticket does not need). The harness therefore
//! lives on `std::process` plus the platform's own pty facility through
//! POSIX PTY calls — `libc` is ALREADY the engine's unix dependency, so the
//! whole mechanism is one contained module with no new dependency. The cost
//! is platform coverage: the session core is `#[cfg(unix)]`, and non-unix
//! hosts degrade LOUDLY — every pty-script assertion renders a SKIP line
//! naming the platform gap (the same posture uncontainable
//! platforms/backends take for validator containment), never a silent pass.
//!
//! ## Sandbox composition
//!
//! A pty session runs under the SAME policy as the contract commands in the
//! same evidence pass: the orchestrator hands the harness the argv that
//! `GateSandbox::wrap_shell` produces for the script's command (plus the
//! offline-adjusted gate env via [`crate::command_exec::prepare_gate_command`]), so `enforce: off`
//! reproduces the pre-wrap `sh -c` byte-for-byte and an enforced posture
//! puts the target inside the same seatbelt/bwrap/container wrap its
//! sibling commands get. The pty ALLOCATION lives in the engine process;
//! only the target tree is wrapped, and the harness never widens what the
//! wrap allows. The wrapped child leads a new session (`setsid` +
//! `TIOCSCTTY`), so the end-of-script SIGKILL reaches the whole group, and
//! the same ownership guard as the bounded runner checks guest removal
//! even if the runtime client exited independently.
//!
//! ## Script format
//!
//! Declared inline on the contract assertion ([`crate::types::PtyScript`]):
//! `send` steps write bytes verbatim, `expect` steps assert the accumulated
//! session output contains a literal substring (or matches a regex) within
//! a per-step timeout. The transcript is the pty's raw output stream —
//! terminal echo means sent input appears naturally for canonical-mode
//! targets — bounded at [`MAX_TRANSCRIPT_BYTES`], written under the
//! mission's gitignored `runs/pty-transcripts/`, and referenced from a
//! `validation.pty.transcript` event with the `file:`-scheme ArtefactRef
//! idiom ([`crate::gate_results`]). The transcript FILE is raw target
//! output (runs/ is gitignored scratch, same posture as session transcript
//! .jsonl files); the per-step verdict text handed to the validator and the
//! event detail carries no target output beyond the scrubbed failure tail.
//!
//! ## Skip discipline
//!
//! A contract with no pty-script assertions takes today's path byte-for-byte
//! (no harness, no artifacts, no events) — "targets with no declared run
//! harness skip cleanly" is the absence case, mirroring browser QA. A
//! declared target that fails to spawn is NOT a skip: the deliverable
//! declared runnable does not run, which FAILS the assertion honestly.
//!
//! A DECLARED pty-script whose session SKIPs (a host that cannot drive a
//! pty) is not a soft skip either (ticket `pty-script-skip-vacuous-green`):
//! the declared functional validation never ran, so the evidence line FAILS
//! naming the skip reason, the skip is recorded for the round's loud
//! decision, and no transcript artifact/event exists for it — the absence
//! of a `validation.pty.transcript` verdict is what the final gate's
//! vacuous-green backstop keys on (it re-runs only command assertions, so
//! without that check a declared pty-script that skipped every round would
//! green the mission without its declared validation ever executing).

use crate::command_exec::GateSandbox;
use crate::types::{Assertion, AssertionCheck, PtyScript};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

/// Default wall-clock cap for one whole scripted session.
pub const DEFAULT_SESSION_TIMEOUT_SECS: u64 = 60;
/// Default per-`expect` timeout.
pub const DEFAULT_EXPECT_TIMEOUT_MS: u64 = 10_000;
/// Transcript bound: output past this is discarded (the `truncated` flag
/// records it), so a runaway target cannot fill the mission dir or the
/// evidence record. 256 KiB holds hours of REPL interaction and minutes of
/// full-screen redraw.
pub const MAX_TRANSCRIPT_BYTES: usize = 256 * 1024;
/// The scrubbed transcript tail attached to a FAILED assertion's evidence —
/// enough to judge the mismatch, bounded so the rendered block stays small.
const FAIL_TAIL_BYTES: usize = 2048;
/// Poll cadence of the drive loop: fine enough to catch prompt output
/// promptly, coarse enough to never busy-spin.
#[cfg_attr(not(unix), allow(dead_code))]
const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// Return to the deadline checks even when a target keeps the pty readable.
#[cfg(unix)]
const MAX_DRAIN_BYTES: usize = 64 * 1024;

/// The session-level verdict of one pty-script assertion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PtyVerdict {
    /// Every `expect` step matched within its timeout.
    Pass,
    /// An `expect` step missed (timeout, target exit, invalid pattern), a
    /// `send` could not be delivered, or the target failed to spawn.
    Fail,
    /// The harness could not run at all on this host (non-unix platform).
    /// For a DECLARED assertion this is FAIL evidence naming the skip
    /// reason (ticket `pty-script-skip-vacuous-green`) — never a soft pass.
    Skipped,
}

/// The per-step verdict record. One entry per EXECUTED step (the run stops
/// at the first failed `expect`, so a failing run's last entry is the
/// failure; `send` steps are recorded too so the validator sees how far the
/// script drove).
#[derive(Debug, Clone)]
pub struct PtyStepOutcome {
    /// Zero-based index into the script's `steps`.
    pub step: usize,
    pub ok: bool,
    /// What happened, naming the step — e.g. `expect `> ` matched (812ms)`
    /// or `expect `echo:hello` timed out after 500ms`.
    pub detail: String,
}

/// What one scripted pty session produced: the verdict, per-step verdicts,
/// and the bounded transcript.
#[derive(Debug)]
pub struct PtyRunOutcome {
    pub verdict: PtyVerdict,
    pub steps: Vec<PtyStepOutcome>,
    /// Raw pty output bytes, capped at [`MAX_TRANSCRIPT_BYTES`].
    pub transcript: Vec<u8>,
    /// True when output past the cap was discarded.
    pub truncated: bool,
    /// Session-level context: spawn failure reason, target exit status,
    /// harness termination note.
    pub note: Option<String>,
}

/// One transcript artifact ready for event emission: the assertion, the
/// verdict, and the mission-relative path the transcript was written to
/// (the `file:` scheme is glued on at emit via
/// [`crate::gate_results::file_artefact_ref`]).
#[derive(Debug)]
pub(crate) struct PtyAssertionArtifact {
    pub assertion_id: String,
    pub pass: bool,
    /// Mission-relative transcript path (`runs/pty-transcripts/<…>.log`).
    pub transcript_rel: String,
    /// Per-step summary (contract-authored patterns and timings only — no
    /// raw target output), carried as the event's `detail`.
    pub detail: String,
}

/// A DECLARED pty-script assertion whose session never ran (the harness
/// reported [`PtyVerdict::Skipped`] — this host cannot drive a pty). The
/// orchestrator surfaces each as a loud per-round decision; the final gate
/// independently refuses to green a declared pty assertion with no
/// `validation.pty.transcript` verdict in the log (ticket
/// `pty-script-skip-vacuous-green`).
#[derive(Debug)]
pub(crate) struct PtySkippedAssertion {
    pub assertion_id: String,
    /// Why the harness could not run (the session core's skip note).
    pub note: String,
}

/// The result of running every pty-script assertion of a validation
/// contract: rendered evidence lines for the functional validator's task
/// (same block the command-assertion results feed) plus the transcript
/// artifacts for event emission. `rendered` is `None` when the contract
/// declares no pty scripts — today's behavior byte-for-byte. `skipped`
/// names every declared assertion whose session never ran.
#[derive(Debug)]
pub(crate) struct PtyAssertionRun {
    pub rendered: Option<String>,
    pub artifacts: Vec<PtyAssertionArtifact>,
    pub skipped: Vec<PtySkippedAssertion>,
}

/// Dropping the mission future must finish the blocking driver's cleanup
/// before its caller can release the mission lock or remove the worktree.
struct CancelPtyOnDrop {
    cancelled: Arc<AtomicBool>,
    completed: mpsc::Receiver<()>,
}

impl Drop for CancelPtyOnDrop {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        // The driver owns the only sender and drops it after cleanup, even
        // on panic or when a queued blocking task never starts. It never
        // needs this async executor to make progress.
        let _ = self.completed.recv();
    }
}

/// Run every pty-script assertion in `contract` as part of the validation
/// round's engine-run evidence pass. Called exactly where the bounded
/// contract commands run, with the same `root`, cleared contract `env`, and
/// resolved `sandbox` — a pty session is posture-identical to a contract
/// command, only interactive. Assertions are driven sequentially (the round
/// is sequential today; parallel ptys would interleave transcript writes
/// and muddy the evidence order).
///
/// Never fails the ROUND: every failure mode lands as a rendered FAIL line
/// against the named assertion (evidence for the validator), the same
/// fail-closed-as-evidence posture the bounded command path takes. A SKIP
/// verdict (this host cannot drive a pty) is FAIL evidence too — a declared
/// pty-script that did not execute must never read as a soft pass (ticket
/// `pty-script-skip-vacuous-green`).
pub(crate) async fn run_pty_assertions(
    contract: &[Assertion],
    root: &Path,
    env: &HashMap<String, String>,
    sandbox: &GateSandbox,
    runs_dir: &Path,
) -> PtyAssertionRun {
    let pty_assertions: Vec<&Assertion> = contract
        .iter()
        .filter(|a| a.check == AssertionCheck::PtyScript)
        .collect();
    if pty_assertions.is_empty() {
        return PtyAssertionRun {
            rendered: None,
            artifacts: Vec::new(),
            skipped: Vec::new(),
        };
    }
    let mut rendered = String::new();
    let mut artifacts = Vec::new();
    let mut skipped = Vec::new();
    for assertion in pty_assertions {
        if sandbox.check_cleanup().is_err() {
            break;
        }
        let Some(script) = assertion.pty_script.clone() else {
            // Mirrors the `(check=command but no command — cannot run)` arm:
            // a malformed contract entry is rendered, never silently dropped.
            // No session runs and no transcript event exists for it, so the
            // final gate's unexecuted-assertion backstop flags it too.
            rendered.push_str(&format!(
                "- [{}] (check=pty-script but no pty script — cannot run)\n",
                assertion.id
            ));
            continue;
        };
        let Some(session_deadline) = std::time::Instant::now().checked_add(Duration::from_secs(
            script.timeout_secs.unwrap_or(DEFAULT_SESSION_TIMEOUT_SECS),
        )) else {
            rendered.push_str(&format!(
                "- [{}] pty-script → FAIL (invalid session timeout)\n",
                assertion.id
            ));
            continue;
        };
        // The same final env + wrap the bounded runner computes per command;
        // a wrap failure fails CLOSED as evidence (the session did not run).
        let (mut wrapped, mut env) =
            match crate::command_exec::prepare_gate_command(&script.command, env, sandbox) {
                Ok(prepared) => prepared,
                Err(error) => {
                    rendered.push_str(&format!(
                        "- [{}] pty-script `{}` → FAIL\n\
                     gate sandbox wrap failed closed (the pty session did not run): {error}\n",
                        assertion.id, script.command
                    ));
                    continue;
                }
            };
        // This guard outlives the blocking client's cancellation guard.
        // Container setup and the blocking driver spend one wall-clock
        // budget. Cleanup still runs to completion on timeout.
        let lease = match tokio::time::timeout_at(
            session_deadline.into(),
            crate::command_exec::GateLease::prepare(&mut wrapped, &mut env, sandbox),
        )
        .await
        {
            Ok(Ok(lease)) => lease,
            failure => {
                let mut note = match failure {
                    Ok(Err(error)) => format!("container setup failed: {error}"),
                    _ => "session timed out during container setup".to_owned(),
                };
                if let Err(error) = sandbox.check_cleanup() {
                    note.push_str(&format!(" ({error})"));
                }
                rendered.push_str(&format!(
                    "- [{}] pty-script → FAIL ({note})\n",
                    assertion.id
                ));
                skipped.push(PtySkippedAssertion {
                    assertion_id: assertion.id.clone(),
                    note,
                });
                continue;
            }
        };
        let root = root.to_path_buf();
        let command = script.command.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let (completed, completion) = mpsc::channel();
        let cancel_on_drop = CancelPtyOnDrop {
            cancelled: Arc::clone(&cancelled),
            completed: completion,
        };
        let mut outcome = tokio::task::spawn_blocking(move || {
            let _completed = completed;
            imp::run_session(&script, &wrapped, &root, &env, cancelled, session_deadline)
        })
        .await
        .unwrap_or_else(|join_error| PtyRunOutcome {
            // A panicking driver must not take the round down — surface it
            // as an honest FAIL against the assertion instead.
            verdict: PtyVerdict::Fail,
            steps: Vec::new(),
            transcript: Vec::new(),
            truncated: false,
            note: Some(format!("pty driver task failed: {join_error}")),
        });
        drop(cancel_on_drop);
        if let Err(error) = lease.finish().await {
            outcome.verdict = PtyVerdict::Fail;
            let note = outcome.note.get_or_insert_with(String::new);
            if !note.is_empty() {
                note.push_str(". ");
            }
            note.push_str(&format!("gate container cleanup unconfirmed: {error}"));
        }
        let (line, artifact, skip) = fold_outcome(assertion, &command, &outcome, runs_dir);
        rendered.push_str(&line);
        if let Some(artifact) = artifact {
            artifacts.push(artifact);
        }
        if let Some(skip) = skip {
            skipped.push(skip);
        }
    }
    PtyAssertionRun {
        rendered: Some(rendered),
        artifacts,
        skipped,
    }
}

/// Fold one finished session outcome into its evidence-block line, the
/// optional transcript artifact, and — for a SKIP — the skip record.
/// Factored out of the drive loop so the skip arm, which only the non-unix
/// session core produces in production, is testable on every host with a
/// synthetic outcome (ticket `pty-script-skip-vacuous-green`).
fn fold_outcome(
    assertion: &Assertion,
    command: &str,
    outcome: &PtyRunOutcome,
    runs_dir: &Path,
) -> (
    String,
    Option<PtyAssertionArtifact>,
    Option<PtySkippedAssertion>,
) {
    if outcome.verdict == PtyVerdict::Skipped {
        // A DECLARED pty-script that did not execute is not a skip: the
        // declared functional validation never ran, so the evidence FAILS
        // and names the skip reason. No transcript artifact is emitted (no
        // session ran, so no transcript exists) — the absence of a
        // validation.pty.transcript verdict for the assertion is exactly
        // what the final gate's vacuous-green backstop keys on.
        let note = outcome.note.as_deref().unwrap_or("unsupported host");
        return (
            format!(
                "- [{}] pty-script → FAIL (declared pty-script did not execute: SKIP — {note})\n",
                assertion.id
            ),
            None,
            Some(PtySkippedAssertion {
                assertion_id: assertion.id.clone(),
                note: note.to_string(),
            }),
        );
    }
    // The transcript lands as a validation artifact regardless of verdict —
    // a FAILING session's transcript is the most valuable evidence of all.
    // A write failure drops the reference (never emit a file: ref whose
    // bytes are absent). Without evidence a session cannot count as passing.
    let transcript_rel = write_transcript(runs_dir, &assertion.id, outcome);
    let pass = outcome.verdict == PtyVerdict::Pass && transcript_rel.is_some();
    let detail = step_summary(outcome);
    let verdict = if pass { "PASS" } else { "FAIL" };
    let reference = transcript_rel
        .as_deref()
        .map(crate::gate_results::file_artefact_ref)
        .unwrap_or_else(|| "(transcript write failed)".to_string());
    let mut line = format!(
        "- [{}] pty-script `{}` → {verdict} ({detail}; transcript {reference})\n",
        assertion.id, command
    );
    if !pass {
        // Scrub the whole (size-bounded) transcript before cutting: a tail
        // taken first can start inside a secret and drop the prefix the
        // scrubber recognises it by.
        let scrubbed = crate::scrub::scrub(&String::from_utf8_lossy(&outcome.transcript));
        let tail = tail_text(scrubbed.as_bytes(), FAIL_TAIL_BYTES);
        if !tail.is_empty() {
            line.push_str(&crate::presentation::fence_command_output(&tail));
        }
    }
    let artifact = transcript_rel.map(|rel| PtyAssertionArtifact {
        assertion_id: assertion.id.clone(),
        pass,
        transcript_rel: rel,
        detail,
    });
    (line, artifact, None)
}

/// The one-line per-step summary carried in the evidence line and the
/// event detail: step kinds, patterns (contract-authored — no target
/// output), and outcomes, joined compactly.
fn step_summary(outcome: &PtyRunOutcome) -> String {
    let mut parts: Vec<String> = outcome
        .steps
        .iter()
        .map(|s| format!("step {} {}", s.step + 1, if s.ok { "ok" } else { "FAILED" }))
        .collect();
    if let Some(failed) = outcome.steps.iter().find(|s| !s.ok) {
        parts.push(format!("({})", failed.detail));
    }
    if let Some(note) = &outcome.note {
        parts.push(format!("({note})"));
    }
    if parts.is_empty() {
        "no steps executed".to_string()
    } else {
        parts.join(" ")
    }
}

/// Write the bounded transcript under `runs/pty-transcripts/` and return
/// the mission-relative path (no scheme). `None` on any io failure — the
/// caller then renders the verdict WITHOUT a file reference rather than
/// emitting one whose bytes are missing (resolve_artefact's unresolved
/// case is for pruned missions, not for bytes we never wrote).
fn write_transcript(
    runs_dir: &Path,
    assertion_id: &str,
    outcome: &PtyRunOutcome,
) -> Option<String> {
    let dir = runs_dir.join("pty-transcripts");
    std::fs::create_dir_all(&dir).ok()?;
    // Assertion ids are plan-authored (`a-1`, `fix-3`); keep the filename
    // charset boring anyway, and suffix a uuid so re-run rounds never
    // overwrite an earlier round's evidence.
    let safe_id: String = assertion_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let name = format!(
        "{}-{}.log",
        safe_id,
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    );
    let mut bytes = outcome.transcript.clone();
    if outcome.truncated {
        bytes.extend_from_slice(
            format!("\n[kranz: transcript truncated at {MAX_TRANSCRIPT_BYTES} bytes]\n").as_bytes(),
        );
    }
    std::fs::write(dir.join(&name), &bytes).ok()?;
    Some(format!("runs/pty-transcripts/{name}"))
}

/// The last `max` bytes of the already scrubbed transcript as lossy text,
/// for the failure tail in the rendered evidence.
fn tail_text(transcript: &[u8], max: usize) -> String {
    let start = transcript.len().saturating_sub(max);
    String::from_utf8_lossy(&transcript[start..]).into_owned()
}

// ---------------------------------------------------------------------------
// Platform cores
// ---------------------------------------------------------------------------

/// The unix session core: allocate a pty pair, spawn the (already wrapped)
/// target with the slave as its controlling terminal, and drive the script
/// against the master. Blocking by design — the caller parks it on
/// `spawn_blocking`; the drive loop is sleep-polled at [`POLL_INTERVAL`].
#[cfg(unix)]
mod imp {
    use super::*;
    use crate::command_exec::WrappedCommand;
    use crate::types::PtyStep;
    use std::io::{Read, Write};
    use std::os::unix::io::FromRawFd;
    use std::os::unix::process::CommandExt;
    use std::time::Instant;

    pub fn run_session(
        script: &PtyScript,
        wrapped: &WrappedCommand,
        cwd: &Path,
        env: &HashMap<String, String>,
        cancelled: Arc<AtomicBool>,
        session_deadline: Instant,
    ) -> PtyRunOutcome {
        if Instant::now() >= session_deadline {
            return spawn_failure("pty session timed out before spawn".into());
        }
        if cancelled.load(Ordering::Acquire) {
            return spawn_failure("pty validation cancelled before spawn".to_string());
        }
        // Allocate with close-on-exec atomically: openpty followed by fcntl
        // races other threads spawning children between those two calls.
        let master = unsafe {
            libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC | libc::O_NONBLOCK)
        };
        if master == -1 {
            return spawn_failure(format!(
                "posix_openpt failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        if unsafe { libc::grantpt(master) } == -1 || unsafe { libc::unlockpt(master) } == -1 {
            let err = std::io::Error::last_os_error();
            unsafe { libc::close(master) };
            return spawn_failure(format!("preparing pty slave failed: {err}"));
        }
        let mut name = [0 as libc::c_char; 128];
        // macOS exposes this ptsname ioctl in sys/ttycom.h; its libc crate
        // has no ptsname_r binding. Both paths use a caller-owned buffer.
        #[cfg(target_os = "macos")]
        const TIOCPTYGNAME: libc::c_ulong = 0x4080_7453;
        #[cfg(target_os = "macos")]
        let name_result = unsafe { libc::ioctl(master, TIOCPTYGNAME, name.as_mut_ptr()) };
        #[cfg(not(target_os = "macos"))]
        let name_result = unsafe { libc::ptsname_r(master, name.as_mut_ptr(), name.len()) };
        if name_result != 0 || !name.contains(&0) {
            let err = if name_result > 0 {
                std::io::Error::from_raw_os_error(name_result)
            } else {
                std::io::Error::last_os_error()
            };
            unsafe { libc::close(master) };
            return spawn_failure(format!("resolving pty slave failed: {err}"));
        }
        let slave = unsafe {
            libc::open(
                name.as_ptr(),
                libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC,
            )
        };
        if slave == -1 {
            let err = std::io::Error::last_os_error();
            unsafe { libc::close(master) };
            return spawn_failure(format!("opening pty slave failed: {err}"));
        }
        // Match the fixed 80x24 terminal the harness has always provided.
        let winsize = libc::winsize {
            ws_row: 24,
            ws_col: 80,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        #[allow(clippy::unnecessary_cast)]
        let size_result =
            unsafe { libc::ioctl(slave, libc::TIOCSWINSZ as libc::c_ulong, &winsize) };
        if size_result == -1 {
            let err = std::io::Error::last_os_error();
            unsafe {
                libc::close(master);
                libc::close(slave);
            }
            return spawn_failure(format!("setting pty size failed: {err}"));
        }

        // The child gets the slave on stdin/stdout/stderr. dup it twice and
        // hand the original over as the third — each Stdio owns exactly one
        // fd.
        let (dup1, dup2) = unsafe {
            (
                libc::fcntl(slave, libc::F_DUPFD_CLOEXEC, 0),
                libc::fcntl(slave, libc::F_DUPFD_CLOEXEC, 0),
            )
        };
        if dup1 == -1 || dup2 == -1 {
            let err = std::io::Error::last_os_error();
            unsafe {
                libc::close(master);
                libc::close(slave);
                if dup1 != -1 {
                    libc::close(dup1);
                }
                if dup2 != -1 {
                    libc::close(dup2);
                }
            }
            return spawn_failure(format!("dup of pty slave failed: {err}"));
        }

        let mut cmd = std::process::Command::new(&wrapped.program);
        cmd.args(&wrapped.args)
            .current_dir(cwd)
            .env_clear()
            .envs(env)
            // SAFETY: from_raw_fd takes ownership of the dup'd fds exactly
            // once each; the originals are not used afterwards.
            .stdin(unsafe { std::process::Stdio::from_raw_fd(slave) })
            .stdout(unsafe { std::process::Stdio::from_raw_fd(dup1) })
            .stderr(unsafe { std::process::Stdio::from_raw_fd(dup2) });
        // New session + the pty slave as controlling terminal: full-screen
        // targets (vim/gdb-style) require a ctty, not merely isatty(stdin),
        // and the session-leader pid doubling as the process-group id is
        // what makes the end-of-script group SIGKILL reach the whole tree
        // (the configure_bounded_child discipline, interactive variant).
        // SAFETY: runs only in the forked child pre-exec; setsid/ioctl are
        // async-signal-safe, and `slave` still names the open pty there
        // (std's fd cleanup runs after pre_exec, right before exec).
        unsafe {
            cmd.pre_exec(move || {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                // The ioctl request parameter is c_ulong on both macOS and
                // linux-gnu, but the TIOCSCTTY constant's type varies (u32
                // on macOS, c_ulong on linux-gnu) — the cast is load-bearing
                // on macOS and an identity on linux, so allow the identity
                // case rather than cfg-split a one-liner.
                #[allow(clippy::unnecessary_cast)]
                let request = libc::TIOCSCTTY as libc::c_ulong;
                if libc::ioctl(slave, request, 0) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }

        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(error) => {
                unsafe { libc::close(master) };
                return spawn_failure(format!("target failed to spawn: {error}"));
            }
        };
        let pid = child.id() as i32;
        // Command owns the parent's slave descriptors even after spawn.
        // Close them now so the master can observe EOF when the child exits.
        drop(cmd);

        // The parent drives the master only; nonblocking so the poll loop
        // owns the timing (per-step and whole-session deadlines).
        let mut master = unsafe { std::fs::File::from_raw_fd(master) };

        let mut session = Session {
            transcript: Vec::new(),
            truncated: false,
            child_eof: false,
            reaped: None,
            cancelled,
        };
        let mut steps = Vec::new();
        let mut failed = false;
        for (index, step) in script.steps.iter().enumerate() {
            let outcome = match step {
                PtyStep::Send { text } => {
                    drive_send(&mut master, &mut session, text, session_deadline, index)
                }
                PtyStep::Expect {
                    pattern,
                    regex,
                    timeout_ms,
                } => drive_expect(
                    &mut master,
                    &mut session,
                    &mut child,
                    pattern,
                    *regex,
                    Duration::from_millis(timeout_ms.unwrap_or(DEFAULT_EXPECT_TIMEOUT_MS)),
                    session_deadline,
                    index,
                ),
            };
            let ok = outcome.ok;
            steps.push(outcome);
            if !ok {
                failed = true;
                break;
            }
        }

        // Termination: a target still running at script end gets the group
        // SIGKILL (session leader's pgid IS its pid); an already-exited
        // target has its group killed before it is reaped, so a process it
        // left in the background goes with it. The outer lease checks the
        // guest in both cases.
        let exited = reap_exited(&mut child, &mut session);
        let note = match exited {
            Some(status) => {
                if wrapped.container_name.is_some() && !status.success() {
                    failed = true;
                }
                Some(format!("target exited ({status})"))
            }
            None => {
                // The child is unreaped here, so its pid is ours to walk
                // from: the group and every descendant, whatever session it
                // moved to. ESRCH (already gone) is harmless.
                crate::process_tree::kill_tree(pid);
                let _ = child.kill();
                // Reap WITHOUT wedging: a SIGKILLed pty target can block in
                // kernel exit while its slave-side output queue stays
                // undrained (observed on macOS: the target lingers in
                // 'trying to exit' state and wait() never returns), so pump
                // the master while polling the reap. A target STILL
                // unreaped after the bound — never observed, defense only —
                // is dropped rather than allowed to hang the validation
                // round in an unbounded wait(). It may remain a zombie
                // until the engine exits.
                let reap_deadline = Instant::now() + Duration::from_secs(10);
                let reaped = loop {
                    drain(&mut master, &mut session);
                    if child.try_wait().ok().flatten().is_some() {
                        break true;
                    }
                    // Terminal EOF can precede a waitable process exit;
                    // it does not mean the target has been reaped.
                    if Instant::now() >= reap_deadline {
                        break false;
                    }
                    std::thread::sleep(POLL_INTERVAL);
                };
                if reaped || child.try_wait().ok().flatten().is_some() {
                    let _ = child.wait();
                } else {
                    tracing::warn!(
                        "pty target did not reap within 10s of SIGKILL despite a drained \
                         pty; dropping the handle (the killed target may remain \
                         unreaped until the engine exits)"
                    );
                }
                Some("target terminated by harness (script complete)".to_string())
            }
        };

        PtyRunOutcome {
            verdict: if failed {
                PtyVerdict::Fail
            } else {
                PtyVerdict::Pass
            },
            steps,
            transcript: session.transcript,
            truncated: session.truncated,
            note,
        }
    }

    /// The exit status of a target that has already exited, taken only
    /// after its tree is killed. The exit is observed without reaping, so
    /// the leader's pid still names its process group when the kill lands;
    /// reaping first would leave a backgrounded process (one ignoring
    /// SIGHUP) running past the round. `None` means still running.
    ///
    /// Once reaped, `session.reaped` short-circuits all future calls so
    /// `child.id()` (which `std::process::Child` keeps returning after reap)
    /// can never touch a recycled PID owned by another thread.
    fn reap_exited(
        child: &mut std::process::Child,
        session: &mut Session,
    ) -> Option<std::process::ExitStatus> {
        if let Some(status) = session.reaped {
            return Some(status);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        match crate::process_tree::leader_has_exited(child.id()) {
            Ok(true) => {
                crate::process_tree::kill_tree(child.id() as i32);
            }
            Ok(false) => return None,
            // Already reaped by an earlier call: the status is cached and
            // the pid is no longer ours to signal.
            Err(_) => {}
        }
        let status = child.try_wait().ok().flatten();
        if let Some(s) = status {
            session.reaped = Some(s);
        }
        status
    }

    fn spawn_failure(reason: String) -> PtyRunOutcome {
        PtyRunOutcome {
            verdict: PtyVerdict::Fail,
            steps: Vec::new(),
            transcript: Vec::new(),
            truncated: false,
            note: Some(reason),
        }
    }

    /// The mutable driver state threaded through every step.
    struct Session {
        transcript: Vec<u8>,
        truncated: bool,
        /// The master returned EOF/EIO — the target closed the pty, so
        /// later expects can never match and sends can never land.
        child_eof: bool,
        /// Cached exit status once the target has been reaped, preventing
        /// `leader_has_exited` / `kill_tree` from ever targeting a recycled PID.
        reaped: Option<std::process::ExitStatus>,
        cancelled: Arc<AtomicBool>,
    }

    /// Drain one bounded batch into the transcript, then yield to the caller's
    /// deadline checks. Returns bytes read, including discarded output (0
    /// also covers EOF, which flips `child_eof`).
    fn drain(master: &mut std::fs::File, session: &mut Session) -> usize {
        let mut fresh = 0usize;
        let mut buf = [0u8; 8192];
        while fresh < MAX_DRAIN_BYTES {
            match master.read(&mut buf) {
                Ok(0) => {
                    session.child_eof = true;
                    break;
                }
                Ok(n) => {
                    let remaining = MAX_TRANSCRIPT_BYTES.saturating_sub(session.transcript.len());
                    if n > remaining {
                        session.transcript.extend_from_slice(&buf[..remaining]);
                        session.truncated = true;
                    } else {
                        session.transcript.extend_from_slice(&buf[..n]);
                    }
                    fresh += n;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) if e.raw_os_error() == Some(libc::EIO) => {
                    // Linux/macOS pty master reads EIO once the slave side
                    // is fully closed — the target's EOF.
                    session.child_eof = true;
                    break;
                }
                Err(_) => break,
            }
        }
        fresh
    }

    #[test]
    fn pty_drain_yields_before_exhausting_continuously_ready_output() {
        use std::io::{Seek, SeekFrom};
        let mut input = tempfile::tempfile().unwrap();
        let payload = vec![b'x'; MAX_TRANSCRIPT_BYTES * 2];
        input.write_all(&payload).unwrap();
        input.seek(SeekFrom::Start(0)).unwrap();
        let mut session = Session {
            transcript: Vec::new(),
            truncated: false,
            child_eof: false,
            reaped: None,
            cancelled: Arc::new(AtomicBool::new(false)),
        };
        let first = drain(&mut input, &mut session);
        assert!(
            first > 0 && first < payload.len(),
            "ready output must yield before EOF so deadlines can be checked"
        );
        assert!(!session.child_eof);
        let mut total = first;
        while !session.child_eof {
            total += drain(&mut input, &mut session);
        }
        assert_eq!(total, payload.len(), "yielding must not lose input");
        assert_eq!(session.transcript, payload[..MAX_TRANSCRIPT_BYTES]);
        assert!(session.truncated);
    }

    fn drive_send(
        master: &mut std::fs::File,
        session: &mut Session,
        text: &str,
        session_deadline: Instant,
        index: usize,
    ) -> PtyStepOutcome {
        let mut written = 0usize;
        let bytes = text.as_bytes();
        while written < bytes.len() {
            if session.cancelled.load(Ordering::Acquire) {
                return PtyStepOutcome {
                    step: index,
                    ok: false,
                    detail: "pty validation cancelled".to_string(),
                };
            }
            if session.child_eof {
                return PtyStepOutcome {
                    step: index,
                    ok: false,
                    detail: format!("send step {} failed: target closed the pty", index + 1),
                };
            }
            if Instant::now() >= session_deadline {
                return PtyStepOutcome {
                    step: index,
                    ok: false,
                    detail: format!("send step {} failed: session timeout", index + 1),
                };
            }
            match master.write(&bytes[written..]) {
                Ok(n) => written += n,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    // The pty's input buffer is full (a target not reading);
                    // drain pending output and retry within the session
                    // deadline rather than failing outright.
                    drain(master, session);
                    std::thread::sleep(POLL_INTERVAL);
                }
                Err(e) => {
                    return PtyStepOutcome {
                        step: index,
                        ok: false,
                        detail: format!("send step {} failed: {e}", index + 1),
                    };
                }
            }
        }
        PtyStepOutcome {
            step: index,
            ok: true,
            detail: format!("send step {} wrote {} bytes", index + 1, bytes.len()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn drive_expect(
        master: &mut std::fs::File,
        session: &mut Session,
        child: &mut std::process::Child,
        pattern: &str,
        regex: bool,
        step_timeout: Duration,
        session_deadline: Instant,
        index: usize,
    ) -> PtyStepOutcome {
        let deadline = Instant::now()
            .checked_add(step_timeout)
            .map_or(session_deadline, |limit| limit.min(session_deadline));
        // Compile once per step; an invalid pattern is a contract-authoring
        // error and fails the assertion NAMED, exactly like a contract
        // command that cannot run.
        let compiled = if regex {
            match regex::Regex::new(pattern) {
                Ok(re) => Some(re),
                Err(error) => {
                    return PtyStepOutcome {
                        step: index,
                        ok: false,
                        detail: format!(
                            "expect step {} has an invalid regex `{pattern}`: {error}",
                            index + 1
                        ),
                    };
                }
            }
        } else {
            None
        };
        let matched = |transcript: &[u8]| {
            let text = String::from_utf8_lossy(transcript);
            match &compiled {
                Some(re) => re.is_match(&text),
                None => text.contains(pattern),
            }
        };
        let started = Instant::now();
        loop {
            if session.cancelled.load(Ordering::Acquire) {
                return PtyStepOutcome {
                    step: index,
                    ok: false,
                    detail: "pty validation cancelled".to_string(),
                };
            }
            let fresh = drain(master, session);
            if matched(&session.transcript) && Instant::now() < deadline {
                return PtyStepOutcome {
                    step: index,
                    ok: true,
                    detail: format!(
                        "expect `{pattern}` matched ({}ms)",
                        started.elapsed().as_millis()
                    ),
                };
            }
            if session.child_eof {
                let status = reap_exited(child, session);
                return PtyStepOutcome {
                    step: index,
                    ok: false,
                    detail: format!(
                        "expect `{pattern}` unmatched: target exited ({})",
                        status
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| "status unknown".to_string())
                    ),
                };
            }
            if Instant::now() >= deadline {
                return PtyStepOutcome {
                    step: index,
                    ok: false,
                    detail: format!(
                        "expect `{pattern}` timed out after {}ms",
                        step_timeout.as_millis()
                    ),
                };
            }
            // Sleep only when the poll produced nothing: a spewing target
            // (a TUI redrawing, a build log) is drained at full speed,
            // while an idle pty never busy-spins.
            if fresh == 0 {
                std::thread::sleep(POLL_INTERVAL);
            }
        }
    }
}

/// The non-unix core: no pty facility in the dependency set (see the module
/// docs' mechanism decision). Every assertion degrades to a LOUD skip —
/// rendered into the evidence block — never a silent pass or an
/// unsandboxed fallback.
#[cfg(not(unix))]
mod imp {
    use super::*;
    use crate::command_exec::WrappedCommand;

    pub fn run_session(
        _script: &PtyScript,
        _wrapped: &WrappedCommand,
        _cwd: &Path,
        _env: &HashMap<String, String>,
        _cancelled: Arc<AtomicBool>,
        _session_deadline: std::time::Instant,
    ) -> PtyRunOutcome {
        PtyRunOutcome {
            verdict: PtyVerdict::Skipped,
            steps: Vec::new(),
            transcript: Vec::new(),
            truncated: false,
            note: Some(
                "pty validation is implemented for unix hosts only (libc openpty); \
                 this platform cannot drive terminal-interactive targets"
                    .to_string(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::PtyScript;
    use crate::types::PtyStep;

    /// The fixture interactive target shipped in-test: a tiny sh REPL with
    /// a `> ` prompt that echoes input back as `echo:<line>` and says `bye`
    /// on `quit`. Driven through the harness exactly like a contract's
    /// pty-script command (GateSandbox::Disabled → `/bin/sh -c …`).
    #[cfg(unix)]
    const REPL_OK: &str = "printf '> '; while IFS= read -r line; do case \"$line\" in quit) \
         printf 'bye\\n'; exit 0;; *) printf 'echo:%s\\n> ' \"$line\";; esac; done";
    /// The seeded-defect variant: the same REPL, but the echo is wrong.
    #[cfg(unix)]
    const REPL_DEFECT: &str = "printf '> '; while IFS= read -r line; do case \"$line\" in quit) \
         printf 'bye\\n'; exit 0;; *) printf 'echo:WRONG:%s\\n> ' \"$line\";; esac; done";

    #[cfg(unix)]
    #[tokio::test]
    async fn pty_validation_cancellation_waits_for_target_cleanup() {
        use std::time::Instant;

        for send in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let command = "stty raw -echo || exit 1; trap '' HUP; sleep 30 & child=$!; \
                printf '%s %s' \"$$\" \"$child\" > pids; printf 'ready\\n'; wait";
            let step = if send {
                // Fill the terminal input queue; cancellation must also
                // interrupt a blocked send to a target that never reads.
                PtyStep::Send {
                    text: "x".repeat(1024 * 1024),
                }
            } else {
                PtyStep::Expect {
                    pattern: "never printed".into(),
                    regex: false,
                    timeout_ms: Some(30_000),
                }
            };
            let contract = vec![pty_assertion(
                "a-cancel",
                command,
                vec![
                    PtyStep::Expect {
                        pattern: "ready".into(),
                        regex: false,
                        timeout_ms: Some(5_000),
                    },
                    step,
                ],
            )];
            let env = HashMap::new();
            let runs = dir.path().join("runs");
            let mut run = Box::pin(run_pty_assertions(
                &contract,
                dir.path(),
                &env,
                &GateSandbox::Disabled,
                &runs,
            ));
            let pids = tokio::select! {
                result = &mut run => panic!("PTY finished before cancellation: {result:?}"),
                pids = async {
                    for _ in 0..1000 {
                        if let Ok(text) = std::fs::read_to_string(dir.path().join("pids")) {
                            let pids: Vec<i32> = text
                                .split_whitespace()
                                .filter_map(|pid| pid.parse().ok())
                                .collect();
                            if pids.len() == 2 {
                                tokio::time::sleep(Duration::from_millis(50)).await;
                                return pids;
                            }
                        }
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                    panic!("PTY target did not start");
                } => pids,
            };
            let start = Instant::now();
            drop(run);
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "cancellation waited for the script deadline"
            );
            assert!(
                unsafe { libc::kill(pids[0], 0) } != 0,
                "the PTY leader was not reaped before drop returned"
            );
            // Orphaned descendants can briefly remain zombies under init;
            // their process group must have received SIGKILL too.
            while unsafe { libc::kill(pids[1], 0) } == 0 {
                #[cfg(target_os = "linux")]
                if std::fs::read_to_string(format!("/proc/{}/stat", pids[1])).is_ok_and(|stat| {
                    stat.rsplit_once(") ")
                        .is_some_and(|(_, fields)| fields.starts_with("Z "))
                }) {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "PTY descendant survived cancellation"
                );
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert!(
                !runs.join("pty-transcripts").exists(),
                "a cancelled assertion recorded a completed verdict"
            );
        }
    }

    #[cfg(unix)]
    fn pty_assertion(id: &str, command: &str, steps: Vec<PtyStep>) -> Assertion {
        Assertion {
            id: id.to_string(),
            statement: "the REPL echoes input back".to_string(),
            check: AssertionCheck::PtyScript,
            command: None,
            milestone: None,
            negative_control: None,
            timeout_secs: None,
            pty_script: Some(PtyScript {
                command: command.to_string(),
                steps,
                timeout_secs: Some(20),
            }),
        }
    }

    #[cfg(unix)]
    fn repl_steps() -> Vec<PtyStep> {
        vec![
            PtyStep::Expect {
                pattern: "> ".to_string(),
                regex: false,
                timeout_ms: Some(10_000),
            },
            PtyStep::Send {
                text: "hello\n".to_string(),
            },
            PtyStep::Expect {
                pattern: "echo:hello".to_string(),
                regex: false,
                timeout_ms: Some(10_000),
            },
            PtyStep::Send {
                text: "quit\n".to_string(),
            },
            PtyStep::Expect {
                pattern: "bye".to_string(),
                regex: false,
                timeout_ms: Some(10_000),
            },
        ]
    }

    /// A correct interactive target driven through scripted input PASSES,
    /// with every expect step's verdict recorded and the session transcript
    /// capturing the exchange (prompt, echoed input, response).
    #[cfg(unix)]
    #[tokio::test]
    async fn pty_validation_correct_target_passes_and_names_assertion() {
        let dir = tempfile::tempdir().unwrap();
        let contract = vec![pty_assertion("a-pty", REPL_OK, repl_steps())];
        let run = run_pty_assertions(
            &contract,
            dir.path(),
            &HashMap::new(),
            &GateSandbox::Disabled,
            &dir.path().join("runs"),
        )
        .await;
        assert_eq!(run.artifacts.len(), 1, "one transcript artifact: {run:?}");
        assert!(run.artifacts[0].pass, "correct REPL passes: {run:?}");
        assert_eq!(run.artifacts[0].assertion_id, "a-pty");
        let rendered = run.rendered.expect("pty assertions render evidence");
        assert!(rendered.contains("[a-pty]"), "assertion named: {rendered}");
        assert!(rendered.contains("→ PASS"), "verdict rendered: {rendered}");
        let transcript = std::fs::read(dir.path().join(&run.artifacts[0].transcript_rel)).unwrap();
        let text = String::from_utf8_lossy(&transcript);
        assert!(text.contains("echo:hello"), "transcript captured: {text}");
        assert!(text.contains("bye"), "full session captured: {text}");
    }

    /// The seeded-defect variant FAILS, with the assertion id, the failed
    /// step, and the unmatched pattern all named — and the failing
    /// session's transcript still lands as the artifact.
    #[cfg(unix)]
    #[tokio::test]
    async fn pty_validation_seeded_defect_fails_and_names_assertion() {
        let dir = tempfile::tempdir().unwrap();
        let mut steps = repl_steps();
        // Bound the failing expect so the test stays fast.
        if let PtyStep::Expect { timeout_ms, .. } = &mut steps[2] {
            *timeout_ms = Some(1_000);
        }
        let contract = vec![pty_assertion("a-pty", REPL_DEFECT, steps)];
        let run = run_pty_assertions(
            &contract,
            dir.path(),
            &HashMap::new(),
            &GateSandbox::Disabled,
            &dir.path().join("runs"),
        )
        .await;
        assert_eq!(run.artifacts.len(), 1, "failing session still artifacts");
        assert!(!run.artifacts[0].pass, "defect must fail");
        let rendered = run.rendered.unwrap();
        assert!(rendered.contains("[a-pty]"), "assertion named: {rendered}");
        assert!(rendered.contains("→ FAIL"), "verdict rendered: {rendered}");
        assert!(
            rendered.contains("echo:hello"),
            "unmatched pattern named: {rendered}"
        );
        assert!(
            run.artifacts[0].detail.contains("FAILED"),
            "failed step named in the event detail: {}",
            run.artifacts[0].detail
        );
    }

    /// The transcript lands as a validation artifact referenced the way
    /// events carry file evidence: a mission-relative `file:`-schemed
    /// reference that resolve_artefact classifies Resolved against the
    /// mission dir (the gate_results ArtefactRef idiom).
    #[cfg(unix)]
    #[tokio::test]
    async fn pty_validation_transcript_is_event_resolvable_artifact() {
        let dir = tempfile::tempdir().unwrap();
        let mission_dir = dir.path();
        let runs_dir = mission_dir.join("runs");
        let contract = vec![pty_assertion("a-pty", REPL_OK, repl_steps())];
        let run = run_pty_assertions(
            &contract,
            mission_dir,
            &HashMap::new(),
            &GateSandbox::Disabled,
            &runs_dir,
        )
        .await;
        let artifact = &run.artifacts[0];
        assert!(
            artifact.transcript_rel.starts_with("runs/pty-transcripts/"),
            "mission-relative runs/ path: {}",
            artifact.transcript_rel
        );
        let reference = crate::gate_results::file_artefact_ref(&artifact.transcript_rel);
        assert!(
            reference.starts_with("file:runs/"),
            "file: scheme: {reference}"
        );
        match crate::gate_results::resolve_artefact(mission_dir, &reference) {
            crate::gate_results::ArtefactResolution::Resolved { .. } => {}
            other => panic!("transcript must resolve against the mission dir: {other:?}"),
        }
    }

    /// Skip discipline: a contract with no pty-script assertion takes
    /// today's path byte-for-byte — no rendered evidence, no artifacts (the
    /// "no declared run harness" case, mirroring browser QA).
    #[tokio::test]
    async fn pty_validation_contract_without_harness_skips() {
        let dir = tempfile::tempdir().unwrap();
        let contract = vec![
            Assertion {
                id: "a-1".to_string(),
                statement: "s".to_string(),
                check: AssertionCheck::Command,
                command: Some("true".to_string()),
                milestone: None,
                negative_control: None,
                timeout_secs: None,
                pty_script: None,
            },
            Assertion {
                id: "a-2".to_string(),
                statement: "s".to_string(),
                check: AssertionCheck::AgentJudgement,
                command: None,
                milestone: None,
                negative_control: None,
                timeout_secs: None,
                pty_script: None,
            },
        ];
        let run = run_pty_assertions(
            &contract,
            dir.path(),
            &HashMap::new(),
            &GateSandbox::Disabled,
            dir.path(),
        )
        .await;
        assert!(run.rendered.is_none(), "no pty assertions → no evidence");
        assert!(run.artifacts.is_empty(), "no pty assertions → no artifacts");
        assert!(run.skipped.is_empty(), "no pty assertions → no skips");

        // A declared pty-script check without a script is a malformed
        // contract entry — rendered as cannot-run, never silently dropped.
        let malformed = vec![Assertion {
            id: "a-3".to_string(),
            statement: "s".to_string(),
            check: AssertionCheck::PtyScript,
            command: None,
            milestone: None,
            negative_control: None,
            timeout_secs: None,
            pty_script: None,
        }];
        let run = run_pty_assertions(
            &malformed,
            dir.path(),
            &HashMap::new(),
            &GateSandbox::Disabled,
            dir.path(),
        )
        .await;
        let rendered = run.rendered.unwrap();
        assert!(
            rendered.contains("[a-3] (check=pty-script but no pty script — cannot run)"),
            "{rendered}"
        );
        assert!(run.artifacts.is_empty());
        // Not a harness SKIP (no session core was consulted) — the final
        // gate's unexecuted-assertion backstop flags it via the missing
        // transcript verdict instead.
        assert!(run.skipped.is_empty());
    }

    /// A target that backgrounds a process ignoring SIGHUP and then exits
    /// must not leave that process running: the harness kills the target's
    /// group before it reaps the leader.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[tokio::test]
    async fn pty_validation_kills_a_process_the_exited_target_backgrounded() {
        let dir = tempfile::tempdir().unwrap();
        let contract = vec![pty_assertion(
            "a-background",
            "trap '' HUP; sleep 300 >/dev/null 2>&1 & printf '%s' \"$!\" > pid; \
             printf 'ready\\n'; exit 0",
            vec![
                PtyStep::Expect {
                    pattern: "ready".into(),
                    regex: false,
                    timeout_ms: Some(10_000),
                },
                // Never printed: the step ends on the target's exit, so the
                // leader is known to be gone when cleanup runs.
                PtyStep::Expect {
                    pattern: "never printed".into(),
                    regex: false,
                    timeout_ms: Some(10_000),
                },
            ],
        )];
        let run = run_pty_assertions(
            &contract,
            dir.path(),
            &HashMap::new(),
            &GateSandbox::Disabled,
            &dir.path().join("runs"),
        )
        .await;
        assert!(
            run.artifacts[0].detail.contains("unmatched: target exited"),
            "{}",
            run.artifacts[0].detail
        );
        let sleeper: i32 = std::fs::read_to_string(dir.path().join("pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while unsafe { libc::kill(sleeper, 0) } == 0 {
            #[cfg(target_os = "linux")]
            if std::fs::read_to_string(format!("/proc/{sleeper}/stat")).is_ok_and(|stat| {
                stat.rsplit_once(") ")
                    .is_some_and(|(_, fields)| fields.starts_with("Z "))
            }) {
                break;
            }
            if std::time::Instant::now() >= deadline {
                unsafe { libc::kill(sleeper, libc::SIGKILL) };
                panic!("the backgrounded process outlived the pty round");
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// A secret that straddles the failure-tail cut is redacted: the
    /// transcript is scrubbed before the tail is taken, so the cut cannot
    /// strip the prefix the scrubber recognises.
    #[cfg(unix)]
    #[test]
    fn pty_failure_tail_scrubs_a_secret_straddling_the_cut() {
        let dir = tempfile::tempdir().unwrap();
        let assertion = pty_assertion("a-tail", "./repl", Vec::new());
        let body = "tailcutbody".repeat(4);
        let secret = format!("sk-ant-api03-{body}");
        // The cut lands inside the secret, after its recognisable prefix.
        let after = "\n".to_string() + &"plain output line\n".repeat(120);
        let after = &after[..FAIL_TAIL_BYTES - body.len() / 2];
        let outcome = PtyRunOutcome {
            verdict: PtyVerdict::Fail,
            steps: Vec::new(),
            transcript: format!("start {secret}{after}").into_bytes(),
            truncated: false,
            note: None,
        };
        let (line, _, _) = fold_outcome(&assertion, "./repl", &outcome, dir.path());
        assert!(line.contains("plain output line"), "{line}");
        assert!(
            !line.contains("tailcut") && !line.contains("cutbody"),
            "a fragment of the secret reached the evidence line: {line}"
        );
    }

    #[test]
    fn pty_pass_without_a_writable_transcript_is_failure_evidence() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let assertion = Assertion {
            id: "a-pty".into(),
            statement: "terminal check".into(),
            check: AssertionCheck::PtyScript,
            command: None,
            milestone: None,
            negative_control: None,
            timeout_secs: None,
            pty_script: None,
        };
        let outcome = PtyRunOutcome {
            verdict: PtyVerdict::Pass,
            steps: Vec::new(),
            transcript: Vec::new(),
            truncated: false,
            note: None,
        };
        let (line, artifact, _) = fold_outcome(&assertion, "./repl", &outcome, file.path());
        assert!(artifact.is_none());
        assert!(
            line.contains("→ FAIL") && line.contains("transcript write failed"),
            "{line}"
        );
    }

    /// Regression for ticket `pty-script-skip-vacuous-green`: a DECLARED
    /// pty-script whose session SKIPs (a non-unix host, or any wrap that
    /// cannot host a pty) never produced the declared functional validation,
    /// so the evidence line FAILS naming the skip reason and the skip is
    /// recorded for the round's loud decision — a soft SKIP line is
    /// reserved for contracts that never declared a pty script. No
    /// transcript artifact exists (no session ran): the missing
    /// `validation.pty.transcript` verdict is the final gate's signal.
    /// Synthetic outcome, so the skip arm is exercised on every host.
    #[test]
    fn pty_validation_declared_pty_skip_fails_and_names_reason() {
        let dir = tempfile::tempdir().unwrap();
        let assertion = Assertion {
            id: "a-pty".to_string(),
            statement: "the REPL echoes input back".to_string(),
            check: AssertionCheck::PtyScript,
            command: None,
            milestone: None,
            negative_control: None,
            timeout_secs: None,
            pty_script: Some(PtyScript {
                command: "./repl".to_string(),
                steps: Vec::new(),
                timeout_secs: None,
            }),
        };
        let outcome = PtyRunOutcome {
            verdict: PtyVerdict::Skipped,
            steps: Vec::new(),
            transcript: Vec::new(),
            truncated: false,
            note: Some(
                "pty validation is implemented for unix hosts only (libc openpty)".to_string(),
            ),
        };
        let (line, artifact, skip) = fold_outcome(&assertion, "./repl", &outcome, dir.path());
        assert!(line.contains("[a-pty]"), "assertion named: {line}");
        assert!(
            line.contains("→ FAIL"),
            "a declared skip is FAIL evidence, not a soft skip: {line}"
        );
        assert!(
            line.contains("did not execute"),
            "the skip is named as a non-execution: {line}"
        );
        assert!(
            line.contains("unix hosts only"),
            "the skip reason is named: {line}"
        );
        assert!(
            !line.contains("→ SKIP"),
            "no soft skip line for a declared assertion: {line}"
        );
        assert!(
            artifact.is_none(),
            "no session ran — no transcript artifact may exist"
        );
        let skip = skip.expect("the skip is recorded for the round decision");
        assert_eq!(skip.assertion_id, "a-pty");
        assert!(skip.note.contains("unix hosts only"), "{}", skip.note);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn pty_validation_child_inherits_only_standard_terminal_streams() {
        let dir = tempfile::tempdir().unwrap();
        let contract = vec![pty_assertion(
            "a-pty",
            "for fd in /dev/fd/*; do n=${fd##*/}; \
             if [ -t \"$n\" ]; then printf 'tty-fd:%s\\n' \"$n\"; fi; done; \
             printf 'probe-complete\\n'",
            vec![PtyStep::Expect {
                pattern: "probe-complete".to_string(),
                regex: false,
                timeout_ms: None,
            }],
        )];
        let run = run_pty_assertions(
            &contract,
            dir.path(),
            &HashMap::new(),
            &GateSandbox::Disabled,
            &dir.path().join("runs"),
        )
        .await;
        assert!(run.artifacts[0].pass, "{}", run.artifacts[0].detail);
        let transcript =
            std::fs::read_to_string(dir.path().join(&run.artifacts[0].transcript_rel)).unwrap();
        let terminals: Vec<_> = transcript
            .lines()
            .filter_map(|line| line.trim().strip_prefix("tty-fd:"))
            .collect();
        assert_eq!(terminals, ["0", "1", "2"], "{transcript}");
    }

    /// The transcript is bounded: a target spewing output past
    /// MAX_TRANSCRIPT_BYTES gets the cap enforced and the truncation
    /// recorded, so runaway output cannot fill the mission dir.
    #[cfg(unix)]
    #[tokio::test]
    async fn pty_validation_transcript_is_bounded() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("oversized.txt"),
            vec![b'x'; MAX_TRANSCRIPT_BYTES + 4096],
        )
        .unwrap();
        let contract = vec![pty_assertion(
            "a-pty",
            // A finite oversized payload reaches EOF after crossing the cap;
            // truncation must not depend on throughput before a short timer.
            "/bin/cat oversized.txt",
            vec![PtyStep::Expect {
                pattern: "this-pattern-never-appears".to_string(),
                regex: false,
                timeout_ms: None,
            }],
        )];
        let run = run_pty_assertions(
            &contract,
            dir.path(),
            &HashMap::new(),
            &GateSandbox::Disabled,
            &dir.path().join("runs"),
        )
        .await;
        assert!(!run.artifacts[0].pass, "never-matching expect fails");
        assert!(
            run.artifacts[0].detail.contains("unmatched: target exited"),
            "fixture must finish its output: {}",
            run.artifacts[0].detail
        );
        let transcript = std::fs::read(dir.path().join(&run.artifacts[0].transcript_rel)).unwrap();
        // File bytes = capped transcript + the truncation marker line.
        assert!(
            transcript.len() <= MAX_TRANSCRIPT_BYTES + 128,
            "bounded on disk: {} bytes",
            transcript.len()
        );
        assert_eq!(
            &transcript[..MAX_TRANSCRIPT_BYTES],
            vec![b'x'; MAX_TRANSCRIPT_BYTES]
        );
        let text = String::from_utf8_lossy(&transcript);
        assert!(text.contains("transcript truncated"), "truncation recorded");
    }

    /// The contract addition is serde-additive: a pre-field assertion
    /// (no ptyScript key) still parses, the new check decodes from its
    /// kebab-case wire name, and every field default fills in.
    #[test]
    fn pty_validation_contract_serde_is_additive() {
        let old: Assertion = serde_json::from_str(
            r#"{"id":"a-1","statement":"s","check":"command","command":"true"}"#,
        )
        .unwrap();
        assert!(old.pty_script.is_none(), "absent key decodes to None");
        let old: Assertion =
            serde_json::from_str(r#"{"id":"a-1","statement":"s","check":"agent-judgement"}"#)
                .unwrap();
        assert!(old.pty_script.is_none());

        let new: Assertion = serde_json::from_str(
            r#"{"id":"a-2","statement":"s","check":"pty-script",
                "ptyScript":{"command":"./repl","steps":[
                    {"op":"expect","pattern":"> "},
                    {"op":"send","text":"help\n"},
                    {"op":"expect","pattern":"usage","regex":true,"timeoutMs":500}
                ]}}"#,
        )
        .unwrap();
        assert_eq!(new.check, AssertionCheck::PtyScript);
        // The wire shape stays camelCase/tagged and omits defaulted Nones.
        let json = serde_json::to_value(&new).unwrap();
        assert_eq!(json["check"], "pty-script");
        assert!(json["ptyScript"].get("timeoutSecs").is_none());
        assert!(json["ptyScript"]["steps"][0].get("timeoutMs").is_none());
        assert_eq!(json["ptyScript"]["steps"][1]["op"], "send");
        let script = new.pty_script.unwrap();
        assert_eq!(script.command, "./repl");
        assert_eq!(script.timeout_secs, None, "session timeout defaults");
        assert_eq!(script.steps.len(), 3);
        match &script.steps[0] {
            PtyStep::Expect {
                pattern,
                regex,
                timeout_ms,
            } => {
                assert_eq!(pattern, "> ");
                assert!(!regex, "regex defaults to literal substring");
                assert_eq!(*timeout_ms, None, "step timeout defaults");
            }
            other => panic!("wrong step: {other:?}"),
        }
    }
}
