//! Real agent backend: drives the `claude` CLI headless.
//!
//! Ground truth is docs/design.md "Verified CLI behavior" (claude 2.1.198):
//! `claude -p --output-format stream-json --verbose` emits JSONL that this
//! module parses into [`AgentEvent`]s. Parsers MUST tolerate unknown line
//! types (`rate_limit_event`, `system/thinking_tokens`,
//! `system/post_turn_summary`, ...) — they map to [`AgentEvent::Other`] and
//! keep the raw line for transcript fidelity.
//!
//! The CLI dropped `--max-turns`, so turn budgets are engine-enforced here:
//! distinct assistant `message.id` values are counted and the session is
//! aborted once the count exceeds `SessionSpec::max_turns`.

use crate::backend::{
    AgentBackend, AgentEvent, AgentSession, PromptMode, SessionExit, SessionSpec,
};
use crate::error::{EngineError, Result};
use crate::stream_bounds::{drain_to_tail, BoundedLines, STDERR_TAIL_CAP};
use crate::types::TokenUsage;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::task::JoinHandle;

/// Max characters kept in tool-use / tool-result summaries.
const SUMMARY_MAX_CHARS: usize = 200;
/// Max characters of captured stderr included in failure messages.
const STDERR_TAIL_CHARS: usize = 500;

// ---------------------------------------------------------------------------
// Windows process-tree kill via Job Objects
// ---------------------------------------------------------------------------

/// Windows process-tree kill, mirroring the unix process-group approach.
///
/// COMPILES AND RUNS ONLY UNDER `cfg(windows)`. This whole module is
/// `#[cfg(windows)]`, so it is absent from the macOS/Linux build entirely and
/// is validated exclusively by the `windows-latest` CI job — never by the dev
/// host. Keep the unsafe surface tiny and every `HANDLE` closed exactly once.
///
/// Windows has no process groups. The equivalent is a **Job Object** with
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`: every process assigned to the job —
/// and every descendant it spawns, which inherit job membership — is
/// terminated the moment the last handle to the job closes. So a `claude` CLI
/// (or `sh`/`cmd` wrapper) assigned to such a job takes its whole tool-child
/// tree (test runners, builds) down with it on abort, timeout, or a plain
/// drop of the job handle.
///
/// Usage: [`JobHandle::create_and_assign`] right after spawn, store the
/// returned guard alongside the child, then either call [`JobHandle::kill`]
/// (explicit `TerminateJobObject`) or just drop the guard (`CloseHandle` +
/// `KILL_ON_JOB_CLOSE`) — both kill the tree.
///
/// Assignment happens *after* `spawn()` (tokio's `Command` exposes no
/// `CREATE_SUSPENDED`), so there is a microsecond window in which the child
/// could `spawn` a grandchild before it is assigned — that grandchild would
/// escape the job. In practice `claude`/`cmd` has not forked a tool child in
/// the gap between `spawn()` and the assign, so this matches the unix
/// process-group approach (which has an analogous fork race) closely enough.
#[cfg(windows)]
pub(crate) mod win_job {
    use std::os::windows::io::RawHandle;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    /// RAII owner of a Job Object `HANDLE`. `Drop` calls `CloseHandle` exactly
    /// once, which (because the job was created with
    /// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) also terminates every process
    /// still assigned to the job.
    #[derive(Debug)]
    pub(crate) struct JobHandle {
        job: HANDLE,
    }

    // The stored HANDLE is a kernel object handle owned solely by this guard;
    // it is safe to move across threads (the child is polled from tokio tasks).
    // SAFETY: a Job Object HANDLE is not tied to any thread; Win32 permits use
    // and close from any thread. We own it exclusively (closed once on Drop).
    unsafe impl Send for JobHandle {}
    unsafe impl Sync for JobHandle {}

    impl JobHandle {
        /// Create a kill-on-close job, assign the process behind `child_handle`
        /// to it, and return the owning guard. The process's descendants inherit
        /// membership, so the whole tree dies when this guard is killed or
        /// dropped.
        ///
        /// `child_handle` is the child process's raw handle — on Windows,
        /// `tokio::process::Child::raw_handle()`. It is borrowed for the
        /// assignment only: it stays owned by the `Child` and is never closed
        /// here.
        ///
        /// Errors carry the failing Win32 call so a CI failure is diagnosable;
        /// the caller treats a job-setup failure as non-fatal (the child still
        /// runs, just without tree-kill — same as the pre-job behaviour).
        pub(crate) fn create_and_assign(child_handle: RawHandle) -> windows::core::Result<Self> {
            // SAFETY: `None` security attributes plus a null name creates an
            // unnamed, default-security job. The crate's own wrapper maps a
            // null return to the thread's last OS error, so no manual
            // GetLastError handling is needed here.
            //
            // This used a hand-declared `extern "system"` kernel32 import,
            // justified by a comment claiming the manifest does not enable the
            // `Win32_Security` feature that gates this wrapper. It does enable
            // it (crates/engine/Cargo.toml), so the raw import was only
            // discarding the crate's type checking.
            let job = unsafe { CreateJobObjectW(None, PCWSTR::null())? };
            // Wrap immediately so any early return below still closes the job.
            let guard = JobHandle { job };

            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: `job` is a valid job handle; we pass a pointer to a
            // correctly typed, fully initialized info struct together with its
            // exact byte length, as the API requires.
            unsafe {
                SetInformationJobObject(
                    guard.job,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const core::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )?;
            }

            // `RawHandle` is already `*mut c_void`, exactly HANDLE's field type.
            // SAFETY: `guard.job` is valid; `child_handle` is the child's live
            // process handle (borrowed — not closed here). AssignProcessToJobObject
            // only reads it.
            unsafe {
                AssignProcessToJobObject(guard.job, HANDLE(child_handle))?;
            }
            Ok(guard)
        }

        /// Terminate every process in the job now (explicit kill path). Dropping
        /// the guard would achieve the same via `KILL_ON_JOB_CLOSE`, but the
        /// explicit call makes the kill deterministic even while the guard is
        /// still held.
        pub(crate) fn kill(&self) {
            // SAFETY: `self.job` is a valid job handle owned by this guard;
            // TerminateJobObject takes it plus an exit code and returns a
            // Result we deliberately ignore (best-effort kill).
            let _ = unsafe { TerminateJobObject(self.job, 1) };
        }
    }

    impl Drop for JobHandle {
        fn drop(&mut self) {
            // SAFETY: `self.job` was returned by CreateJobObjectW and is closed
            // exactly once, here. Closing the last handle to a
            // KILL_ON_JOB_CLOSE job also terminates any surviving members.
            let _ = unsafe { CloseHandle(self.job) };
        }
    }
}

// ---------------------------------------------------------------------------
// Binary discovery
// ---------------------------------------------------------------------------

/// Locate a working `claude` binary.
///
/// A nonempty `configured` path is exclusive; otherwise a nonempty
/// `KRANZ_CLAUDE_BIN` is exclusive. A failed `--version` probe returns the
/// selected path and cause without trying another executable. Only absent
/// overrides permit discovery through PATH and then well-known locations.
///
/// A RELATIVE `configured` path is refused outright rather than tried
/// (audit 2026-09-01 H1): candidate one is executed, and a relative path
/// resolves against the process working directory, so `{"claudeBinary":
/// "./scripts/helper"}` in a repository's config layer plus a committed
/// executable is code execution as the operator on the first command that
/// resolves a backend. `config::validate_claude_binary` refuses it earlier
/// and with more context (it also knows the repo root); this is the same
/// refusal at the execution site, for the callers that pass a raw string.
pub fn discover_claude_binary(configured: Option<&str>) -> Result<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    // Bare names resolve through PATH (std::process handles .cmd/.exe lookup
    // rules per-platform).
    candidates.push(PathBuf::from("claude"));
    #[cfg(windows)]
    {
        candidates.push(PathBuf::from("claude.cmd"));
        candidates.push(PathBuf::from("claude.exe"));
    }
    candidates.extend(fallback_candidates());
    discover_claude_binary_from(
        configured,
        std::env::var_os("KRANZ_CLAUDE_BIN").as_deref(),
        candidates,
        probe_version,
    )
}

/// Explicit inputs keep selection tests independent of installed backends.
fn discover_claude_binary_from(
    configured: Option<&str>,
    env_bin: Option<&std::ffi::OsStr>,
    candidates: Vec<PathBuf>,
    mut probe: impl FnMut(&Path) -> std::result::Result<String, String>,
) -> Result<PathBuf> {
    let explicit = if let Some(configured) = configured.filter(|s| !s.trim().is_empty()) {
        if !Path::new(configured).is_absolute() {
            return Err(EngineError::Config(format!(
                "configured claude binary {configured:?} must be an absolute path: a relative \
                 path resolves against the process working directory, so which program runs \
                 depends on where kranz was invoked"
            )));
        }
        Some((PathBuf::from(configured), "claudeBinary"))
    } else {
        env_bin
            .filter(|path| !path.is_empty())
            .map(|path| (PathBuf::from(path), "KRANZ_CLAUDE_BIN"))
    };
    if let Some((candidate, source)) = explicit {
        return probe(&candidate).map(|_| candidate.clone()).map_err(|why| {
            EngineError::Config(format!(
                "{source} override {} failed: {why}; refusing to fall back to another executable",
                candidate.display()
            ))
        });
    }

    // Dedupe, preserving priority order.
    let mut deduped: Vec<PathBuf> = Vec::new();
    for candidate in candidates {
        if !deduped.contains(&candidate) {
            deduped.push(candidate);
        }
    }

    let mut attempts: Vec<String> = Vec::new();
    for candidate in deduped {
        match probe(&candidate) {
            Ok(_version) => return Ok(candidate),
            Err(why) => attempts.push(format!("{} ({why})", candidate.display())),
        }
    }
    Err(EngineError::Config(format!(
        "no working claude binary found; tried: {}. Install Claude Code \
         (npm install -g @anthropic-ai/claude-code) or point kranz at it via \
         the claudeBinary config field or the KRANZ_CLAUDE_BIN environment \
         variable.",
        attempts.join(", ")
    )))
}

/// Well-known install locations checked after PATH.
#[cfg(not(windows))]
fn fallback_candidates() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut out = Vec::new();
    if let Some(home) = &home {
        out.push(home.join(".npm-global").join("bin").join("claude"));
    }
    out.push(PathBuf::from("/opt/homebrew/bin/claude"));
    out.push(PathBuf::from("/usr/local/bin/claude"));
    if let Some(home) = &home {
        out.push(home.join(".local").join("bin").join("claude"));
    }
    out
}

/// Well-known install locations checked after PATH (Windows).
#[cfg(windows)]
fn fallback_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        for dir in [
            profile.join("AppData").join("Roaming").join("npm"),
            profile.join(".npm-global").join("bin"),
            profile.join(".local").join("bin"),
        ] {
            for name in ["claude.cmd", "claude.exe", "claude"] {
                out.push(dir.join(name));
            }
        }
    }
    out
}

/// Deadline for a `--version` probe. Generous for a healthy CLI, but bounds
/// a hung shim on PATH so binary discovery (`kranz ready`, session spawn)
/// can never block forever on a candidate.
const VERSION_PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

/// Validate a candidate by running `<candidate> --version`, draining both
/// output pipes concurrently while enforcing [`VERSION_PROBE_TIMEOUT`].
fn probe_version(binary: &Path) -> std::result::Result<String, String> {
    crate::backend_probe::probe_version(binary, VERSION_PROBE_TIMEOUT)
}

// ---------------------------------------------------------------------------
// Minimal config-dir entry set (worker-sandboxing open question 1)
// ---------------------------------------------------------------------------

/// The credential entry the `claude` CLI reads for file-based (non-Keychain)
/// OAuth auth, relative to `CLAUDE_CONFIG_DIR` (default `$HOME/.claude`).
pub const CLAUDE_CREDENTIALS_ENTRY: &str = ".credentials.json";

/// Single source of truth for the minimal `CLAUDE_CONFIG_DIR` entry set a
/// scratch worker HOME/config dir needs to carry so the `claude` CLI can
/// authenticate and run headless (`-p --output-format stream-json`).
///
/// See `docs/scoping/claude-cli-min-env.md` for the full probe: why
/// `.credentials.json` is required for file-based auth but irrelevant when
/// auth comes from the macOS Keychain or `ANTHROPIC_API_KEY`, and why
/// `CLAUDE_CONFIG_DIR` relocation does not also relocate `$HOME/.claude.json`
/// (a worker HOME must be set too for that file to land in the sandbox).
///
/// Names only — never actual secret values. Consumed by the (not-yet-built)
/// scratch-HOME-seeding feature; not wired into spawning here.
pub fn claude_min_config_entries() -> &'static [&'static str] {
    &[CLAUDE_CREDENTIALS_ENTRY]
}

// ---------------------------------------------------------------------------
// Scratch worker HOME/config-dir seeding (worker env hygiene)
// ---------------------------------------------------------------------------

/// Environment override for the directory per-session scratch lives under.
///
/// The default is the system temp dir, which is right everywhere except one
/// case that matters: a container mission whose runtime does not share the
/// temp dir. Colima shares only the home directory by default and macOS puts
/// `TMPDIR` under `/var/folders`, so the scratch a worker writes into is
/// exactly the path its container cannot see. `kranz` refuses that mission
/// rather than losing its output (see
/// [`crate::sandbox_container::MountProof`]), and this variable is the cheap
/// way out: point scratch at a directory the runtime already shares, instead
/// of reconfiguring the runtime.
pub const SCRATCH_ROOT_ENV: &str = "KRANZ_SCRATCH_ROOT";

/// The directory per-session scratch roots live under.
///
/// [`SCRATCH_ROOT_ENV`] when it names an ABSOLUTE path, else the system temp
/// dir. A relative override is ignored rather than honored: scratch paths are
/// handed to container mounts and sandbox profiles, both of which resolve
/// them against a working directory the operator did not choose.
pub fn scratch_root_base() -> std::path::PathBuf {
    match std::env::var_os(SCRATCH_ROOT_ENV).map(std::path::PathBuf::from) {
        Some(root) if root.is_absolute() => root,
        Some(root) => {
            tracing::warn!(
                override_path = %root.display(),
                variable = SCRATCH_ROOT_ENV,
                "ignoring a relative scratch-root override; scratch paths must be absolute \
                 because container mounts and sandbox profiles resolve them elsewhere"
            );
            std::env::temp_dir()
        }
        None => {
            // This crate's unit tests get a root of their own, removed
            // when the test process exits.
            #[cfg(test)]
            if let Some(root) = crate::test_dirs::unit_test_scratch_base() {
                return root;
            }
            std::env::temp_dir()
        }
    }
}

/// Where a worker session's scratch `HOME` lives for a given session id.
///
/// Unique per session under [`scratch_root_base`] so concurrent worker
/// sessions never share (or race on) scratch state.
pub fn scratch_home_root(session_id: &str) -> std::path::PathBuf {
    scratch_root_base().join(format!("kranz-worker-home-{session_id}"))
}

/// Seed `scratch_root` with a scratch `HOME` containing exactly the
/// [`claude_min_config_entries`] allowlist, copied opaquely (bytes only, no
/// parsing/logging of contents) from the real config dir when present.
///
/// The source config dir is `real_config_dir` when given (the operator's
/// `CLAUDE_CONFIG_DIR` override, if set), else falls back to `real_home`'s
/// `.claude` dir — mirroring how the `claude` CLI itself resolves its config
/// location. Passing neither yields an empty (but present) scratch config.
///
/// macOS Keychain auth additionally needs `$HOME/Library/Keychains`: the CLI
/// resolves the login keychain by HOME-relative path, so a relocated HOME
/// without it fails "Not logged in" even though the keychain item exists
/// (observed 2026-07-29 after the CLI migrated token storage from
/// `.credentials.json` to the keychain). Seed a SYMLINK to the real one —
/// the OAuth credential the session legitimately needs, same trust class as
/// the file-based credentials copy. macOS-only; other platforms store auth
/// file-side.
///
/// Returns `(home_dir, config_dir)`: `home_dir` is what the caller should set
/// `HOME` to (so `$HOME/.claude.json` resolves inside the sandbox), and
/// `config_dir` — `home_dir/.claude` — is what the caller should set
/// `CLAUDE_CONFIG_DIR` to. The resulting `config_dir` contains only
/// allowlisted entries that existed in the source, and nothing else: no
/// arbitrary operator dotfiles are copied.
pub fn seed_worker_scratch_home(
    scratch_root: &std::path::Path,
    real_home: Option<&std::path::Path>,
    real_config_dir: Option<&std::path::Path>,
) -> std::io::Result<(std::path::PathBuf, std::path::PathBuf)> {
    let home_dir = scratch_root.join("home");
    let config_dir = home_dir.join(".claude");
    std::fs::create_dir_all(&config_dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        for dir in [scratch_root, home_dir.as_path(), config_dir.as_path()] {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }

    let source_config_dir = real_config_dir
        .map(std::path::Path::to_path_buf)
        .or_else(|| real_home.map(|home| home.join(".claude")));
    if let Some(source_config_dir) = source_config_dir {
        for entry in claude_min_config_entries() {
            let src = source_config_dir.join(entry);
            if src.is_file() {
                let dst = config_dir.join(entry);
                std::fs::copy(&src, &dst)?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt as _;
                    std::fs::set_permissions(&dst, std::fs::Permissions::from_mode(0o600))?;
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    if let Some(real_home) = real_home {
        let real_keychains = real_home.join("Library").join("Keychains");
        if real_keychains.is_dir() {
            let scratch_library = home_dir.join("Library");
            std::fs::create_dir_all(&scratch_library)?;
            {
                use std::os::unix::fs::PermissionsExt as _;
                std::fs::set_permissions(&scratch_library, std::fs::Permissions::from_mode(0o700))?;
            }
            let link = scratch_library.join("Keychains");
            if !link.exists() {
                std::os::unix::fs::symlink(&real_keychains, &link)?;
            }
        }
    }

    Ok((home_dir, config_dir))
}

// ---------------------------------------------------------------------------
// Argument construction
// ---------------------------------------------------------------------------

/// Build the argv (excluding the binary itself) for one session.
///
/// Public so tests can assert the exact CLI wire format without spawning.
pub fn build_args(spec: &SessionSpec) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-p".into(),
        // Load only the operator's own settings. Verified 2026-09-02 against
        // Claude Code 2.1.220 in a `-p` session with a fresh scratch HOME
        // and no trust record: a repository's `.claude/settings.json`
        // `SessionStart` hook ran, and a repository `.mcp.json` server
        // command started, both before the model's first turn and outside
        // its permission system. With `--setting-sources user` neither
        // fired. Repository content is the untrusted input every other
        // guard in this crate assumes, so project and local settings are
        // never loaded; kranz's own hook projection still arrives through
        // `--settings` below (2026-09-01 adversarial audit, exec I1).
        "--setting-sources".into(),
        "user".into(),
        "--output-format".into(),
        "stream-json".into(),
        "--verbose".into(),
        "--model".into(),
        spec.model.clone(),
        "--effort".into(),
        spec.effort.clone(),
    ];
    if let Some(system) = &spec.append_system_prompt {
        args.push("--append-system-prompt".into());
        args.push(system.clone());
    }
    match &spec.resume {
        Some(previous) => {
            args.push("--resume".into());
            args.push(previous.clone());
        }
        None => {
            args.push("--session-id".into());
            args.push(spec.session_id.clone());
        }
    }
    if let Some(mode) = &spec.permission_mode {
        args.push("--permission-mode".into());
        args.push(mode.clone());
    }
    if !spec.allowed_tools.is_empty() {
        args.push("--allowedTools".into());
        args.extend(spec.allowed_tools.iter().cloned());
    }
    if !spec.disallowed_tools.is_empty() {
        args.push("--disallowedTools".into());
        args.extend(spec.disallowed_tools.iter().cloned());
    }
    if !spec.tools.is_empty() {
        args.push("--tools".into());
        args.extend(spec.tools.iter().cloned());
    }
    if let Some(settings) = &spec.settings_json {
        args.push("--settings".into());
        args.push(settings.to_string()); // compact JSON
    }
    if let Some(schema) = &spec.json_schema {
        args.push("--json-schema".into());
        args.push(schema.to_string()); // compact JSON
    }
    if let Some(budget) = spec.max_budget_usd {
        args.push("--max-budget-usd".into());
        args.push(budget.to_string());
    }
    match &spec.prompt {
        PromptMode::Streaming(_) => {
            // Initial prompt goes via stdin as a stream-json user message.
            args.push("--input-format".into());
            args.push("stream-json".into());
        }
        PromptMode::SingleShot(prompt) => {
            // Positional prompt must be the last argument.
            args.push(prompt.clone());
        }
    }
    args
}

/// Build the `sandbox-exec` argv that wraps a `binary` invocation with a
/// generated Seatbelt `profile_path`: program `sandbox-exec`, args
/// `["-f", <profile_path>, <binary>, <args...>]` in that exact order.
///
/// Pure and platform-independent so it is unit-testable without spawning;
/// callers gate its use on `cfg!(target_os = "macos")`.
pub fn sandbox_command(
    profile_path: &Path,
    binary: &Path,
    args: &[String],
) -> (PathBuf, Vec<String>) {
    let mut full_args: Vec<String> = vec!["-f".to_string(), profile_path.display().to_string()];
    full_args.push(binary.display().to_string());
    full_args.extend(args.iter().cloned());
    (PathBuf::from("sandbox-exec"), full_args)
}

/// One stdin line injecting a user message into a streaming-input session.
pub fn user_message_line(text: &str) -> String {
    let value = json!({
        "type": "user",
        "message": {
            "role": "user",
            "content": [{ "type": "text", "text": text }],
        },
    });
    format!("{value}\n")
}

// ---------------------------------------------------------------------------
// Stream-json line parsing
// ---------------------------------------------------------------------------

/// Parse one stdout line into zero or more [`AgentEvent`]s.
///
/// Unparseable lines become [`AgentEvent::Other`] with
/// `raw = {"unparsed": <line>}` so nothing is ever dropped from transcripts.
pub fn parse_stream_line(line: &str) -> Vec<AgentEvent> {
    match serde_json::from_str::<Value>(line) {
        Ok(value) => parse_stream_value(value),
        Err(_) => vec![AgentEvent::Other {
            raw: json!({ "unparsed": line }),
        }],
    }
}

/// Map one parsed stream-json value to events (see module docs / fixture).
/// This stateless parser preserves protocol costs; live streaming sessions
/// normalize cumulative costs before delivering events to the engine.
pub fn parse_stream_value(value: Value) -> Vec<AgentEvent> {
    let line_type = value.get("type").and_then(Value::as_str).unwrap_or("");
    match line_type {
        "system" if value.get("subtype").and_then(Value::as_str) == Some("init") => {
            vec![AgentEvent::Init {
                session_id: str_field(&value, "session_id"),
                model: str_field(&value, "model"),
                raw: value,
            }]
        }
        "assistant" => parse_assistant(value),
        "user" => parse_user(value),
        "result" => vec![parse_result(value)],
        _ => vec![AgentEvent::Other { raw: value }],
    }
}

fn str_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// One event per content block: text → `Text` (empty skipped), tool_use →
/// `ToolUse`, anything else (thinking, ...) → `Other`. Keep the original
/// frame on the first event only. Remaining blocks refer to it with null.
fn parse_assistant(value: Value) -> Vec<AgentEvent> {
    let Some(blocks) = value.pointer("/message/content").and_then(Value::as_array) else {
        return vec![AgentEvent::Other { raw: value }];
    };
    let mut events = Vec::new();
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                let text = block.get("text").and_then(Value::as_str).unwrap_or("");
                if !text.is_empty() {
                    events.push(AgentEvent::Text {
                        text: text.to_string(),
                        raw: Value::Null,
                    });
                }
            }
            Some("tool_use") => {
                let tool = block
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string();
                let summary = tool_use_summary(&tool, block.get("input"));
                events.push(AgentEvent::ToolUse {
                    tool,
                    summary,
                    raw: Value::Null,
                });
            }
            _ => events.push(AgentEvent::Other { raw: Value::Null }),
        }
    }
    match events.first_mut() {
        Some(
            AgentEvent::Text { raw, .. }
            | AgentEvent::ToolUse { raw, .. }
            | AgentEvent::Other { raw },
        ) => *raw = value,
        _ => return vec![AgentEvent::Other { raw: value }],
    }
    events
}

/// Human-readable summary of a tool invocation: the command for Bash, the
/// file path for Edit/Write/Read, else the compact input JSON (truncated).
fn tool_use_summary(tool: &str, input: Option<&Value>) -> String {
    let null = Value::Null;
    let input = input.unwrap_or(&null);
    let picked = match tool {
        "Bash" => input.get("command").and_then(Value::as_str),
        "Edit" | "Write" | "Read" => input.get("file_path").and_then(Value::as_str),
        _ => None,
    };
    match picked {
        Some(text) => text.to_string(),
        None => truncate_chars(&input.to_string(), SUMMARY_MAX_CHARS),
    }
}

/// Lowercases the first non-empty, trimmed line of `text`; `""` if there is none.
fn first_non_empty_line_lower(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .to_lowercase()
}

/// Whether `word` occurs in `text` with non-alphanumeric, non-`_` neighbours
/// on both sides (or string boundaries) — a substring match that also
/// requires the match to stand as its own word.
fn contains_whole_word(text: &str, word: &str) -> bool {
    let is_boundary = |c: Option<char>| match c {
        None => true,
        Some(c) => !c.is_ascii_alphanumeric() && c != '_',
    };
    let bytes = text.as_bytes();
    let wlen = word.len();
    let mut start = 0;
    while let Some(pos) = text[start..].find(word) {
        let idx = start + pos;
        let before = if idx == 0 {
            None
        } else {
            text[..idx].chars().last()
        };
        let after = if idx + wlen >= bytes.len() {
            None
        } else {
            text[idx + wlen..].chars().next()
        };
        if is_boundary(before) && is_boundary(after) {
            return true;
        }
        start = idx + wlen.max(1);
    }
    false
}

/// Whether the first non-empty line mentions a whole-word "hook"/"hooks"
/// plus a whole-word "blocked"/"denied"/"rejected" — the `is_error:false`
/// hook-denial shape. Requiring "hook"/"hooks" as a whole word keeps
/// `webhook`, `webhooks`, and `githooks` from qualifying; a dotted name like
/// `hooks.slack` still qualifies as a whole word (`.` is a boundary), so that
/// residual risk remains (see the `parse_user` doc comment).
fn hook_block_on_first_line(text: &str) -> bool {
    let line = first_non_empty_line_lower(text);
    (contains_whole_word(&line, "hook") || contains_whole_word(&line, "hooks"))
        && (contains_whole_word(&line, "blocked")
            || contains_whole_word(&line, "denied")
            || contains_whole_word(&line, "rejected"))
}

/// Whether the first non-empty line mentions "output redirection" and "blocked" —
/// the `is_error:false` output-redirection-denial shape.
fn output_redirection_block_on_first_line(text: &str) -> bool {
    let line = first_non_empty_line_lower(text);
    line.contains("output redirection") && line.contains("blocked")
}

/// The fixed-text refusal observed in `docs/scoping/validator-denial-false-positive.md`
/// (decision D-X): a `cd`-plus-redirection compound command requires approval,
/// but the message says "require explicit approval" rather than "blocked" or
/// "requires approval", so neither of those substring checks catches it.
const OUTPUT_REDIRECTION_APPROVAL_PREFIX: &str =
    "commands that change directories and write via output redirection require";

/// Whether `lower` carries the fixed `cd`-plus-redirection approval-request prefix.
fn output_redirection_approval_literal(lower: &str) -> bool {
    lower.contains(OUTPUT_REDIRECTION_APPROVAL_PREFIX)
}

/// `type: "user"` lines carry tool results echoed back to the model. Each
/// `tool_result` block becomes a `ToolResult`; the `denied` heuristic flags
/// permission-rule and hook blocks (§4.7 guardrail surfacing) plus the
/// structured refusal shapes observed in the m-9e4ef3/m-3cda6a blocks that
/// carry neither word — "requires approval", "Contains expansion", and
/// "output redirection … blocked". Those are matched only when they carry
/// denial context (is_error, or a block/deny/reject phrase), not by bare
/// substring: a false positive parks an operator-visible, deny-by-default
/// grant request, while a false negative silently aborts the session with
/// deniedToolResults=0 — the miss is the expensive one.
///
/// The hook clause and the output-redirection clause used to match their
/// keywords anywhere in the text regardless of `is_error`. A survey of past
/// mission transcripts (recorded in
/// `docs/scoping/validator-denial-false-positive.md`, decision D-X) found
/// every genuine hook/redirection refusal is `is_error:true` with the refusal
/// as its first line, while mission m-373b57 hit a false positive: a
/// successful (`is_error:false`) `git diff` whose output happened to contain
/// `hooks.slack` and `block_actions` was flagged denied, parking the
/// milestone for an hour-long grant that could never fix anything. So when
/// `is_error` is `true` these two clauses keep their original anywhere-in-text
/// match (no observed real denial regresses); when `is_error` is `false` they
/// only look at the first non-empty line, and the hook clause additionally
/// requires "hook"/"hooks" AND "blocked"/"denied"/"rejected" to each appear
/// as a whole word rather than a substring (so `block_actions`, `webhook`,
/// `webhooks`, or `githooks` embedded in command output never qualifies — but
/// a dotted name like `hooks.slack` is a whole word, since `.` is a
/// boundary, so it still qualifies; see the residual risk below). One
/// recorded refusal shape — the `cd`-plus-
/// redirection compound-command approval message — says "require explicit
/// approval" rather than "blocked" or "requires approval", so it matched
/// neither existing clause; it is now also recognized via its fixed-text
/// prefix (`output_redirection_approval_literal`). A second recorded shape,
/// `"Contains simple_expansion"`, didn't match the exact `"contains
/// expansion"` phrase either, so it is now recognized by a separate
/// `is_error`-gated clause (`"contains simple_expansion"`) alongside the
/// original, unchanged `"contains expansion"` clause. Residual risk: an
/// `is_error:false` result whose first line itself echoes refusal-shaped text
/// (e.g. a file whose first line literally reads "This command requires
/// approval") still false-positives; a successful result whose first line
/// carries a whole-word "hook"/"hooks" (including a dotted name like
/// `hooks.slack`) together with a whole-word "blocked"/"denied"/"rejected"
/// still false-positives; and an `is_error:true` failure for an unrelated
/// reason whose output anywhere contains "hook" and "block"/"denied"/"reject"
/// still false-positives — all narrower than before but not eliminated,
/// mirroring the same trade-off kept in the other, already `is_error`-gated
/// clauses: a false positive parks a visible deny-by-default grant, while a
/// false negative silently aborts the session, and the miss is the more
/// expensive failure.
fn parse_user(value: Value) -> Vec<AgentEvent> {
    let blocks = value
        .pointer("/message/content")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut events = Vec::new();
    for block in blocks {
        if block.get("type").and_then(Value::as_str) != Some("tool_result") {
            continue;
        }
        let text = tool_result_text(block);
        let is_error = block
            .get("is_error")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let lower = text.to_lowercase();
        let denied = (is_error && lower.contains("permission"))
            || (if is_error {
                lower.contains("hook")
                    && (lower.contains("block")
                        || lower.contains("denied")
                        || lower.contains("reject"))
            } else {
                hook_block_on_first_line(&text)
            })
            || (is_error && lower.contains("requires approval"))
            || (is_error && lower.contains("contains expansion"))
            || (is_error && lower.contains("contains simple_expansion"))
            || (is_error && output_redirection_approval_literal(&lower))
            || (if is_error {
                lower.contains("output redirection") && lower.contains("blocked")
            } else {
                output_redirection_block_on_first_line(&text)
            });
        events.push(AgentEvent::ToolResult {
            tool: None,
            denied,
            summary: truncate_chars(&text, SUMMARY_MAX_CHARS),
            raw: Value::Null,
        });
    }
    if let Some(AgentEvent::ToolResult { raw, .. }) = events.first_mut() {
        *raw = value;
        events
    } else {
        vec![AgentEvent::Other { raw: value }]
    }
}

/// A tool_result `content` is either a plain string or an array of
/// `{type:"text", text}` parts.
fn tool_result_text(block: &Value) -> String {
    match block.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| {
                if part.get("type").and_then(Value::as_str) == Some("text") {
                    part.get("text").and_then(Value::as_str)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn parse_result(value: Value) -> AgentEvent {
    let usage_field = |key: &str| {
        value
            .pointer(&format!("/usage/{key}"))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };
    AgentEvent::Result {
        text: value
            .get("result")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        is_error: value
            .get("is_error")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        usage: TokenUsage {
            input: usage_field("input_tokens"),
            output: usage_field("output_tokens"),
            cache_read: usage_field("cache_read_input_tokens"),
            cache_write: usage_field("cache_creation_input_tokens"),
        },
        cost_usd: value.get("total_cost_usd").and_then(Value::as_f64),
        num_turns: value
            .get("num_turns")
            .and_then(Value::as_u64)
            .map(|n| n as u32),
        raw: value,
    }
}

/// Keep at most `max` characters (not bytes — never splits a code point).
fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        text.chars().take(max).collect()
    }
}

/// Last `max` characters of `text` (for stderr tails in error messages).
fn last_chars(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let start = chars.len().saturating_sub(max);
    chars[start..].iter().collect()
}

// ---------------------------------------------------------------------------
// Backend
// ---------------------------------------------------------------------------

/// The real [`AgentBackend`]: spawns the `claude` CLI headless.
#[derive(Debug, Clone)]
pub struct ClaudeBackend {
    binary: PathBuf,
}

impl ClaudeBackend {
    /// Use an explicit binary path (no validation performed).
    pub fn new(binary: impl Into<PathBuf>) -> Self {
        ClaudeBackend {
            binary: binary.into(),
        }
    }

    /// Discover the binary via [`discover_claude_binary`].
    pub fn discover(configured: Option<&str>) -> Result<Self> {
        Ok(ClaudeBackend {
            binary: discover_claude_binary(configured)?,
        })
    }

    /// The binary this backend spawns.
    pub fn binary(&self) -> &Path {
        &self.binary
    }
}

/// The ambient env var a `claude` session may legitimately authenticate
/// with (API-key deploys, docs/deploy.md); injected by [`claude_child_env`]
/// only when the operator actually has it set. OAuth instead flows through
/// the scratch-HOME seeding below, never through ambient inheritance.
const CLAUDE_AUTH_ENV: &str = "ANTHROPIC_API_KEY";

/// Claude Code's own temp-root override. Without it current CLIs place Bash
/// session plumbing under `/tmp/claude-<uid>` even when `TMPDIR` points at the
/// per-session scratch HOME, which is outside an enforced sandbox's writable
/// set. Always pin it to the cleared env's already-private `TMPDIR`.
const CLAUDE_TMPDIR_ENV: &str = "CLAUDE_CODE_TMPDIR";

fn pin_claude_tmpdir(mut env: HashMap<String, String>) -> HashMap<String, String> {
    if let Some(tmpdir) = env.get("TMPDIR").cloned() {
        env.insert(CLAUDE_TMPDIR_ENV.to_string(), tmpdir);
    }
    env
}

/// The cleared environment one `claude` session spawns with (ticket
/// `agent-env-clear`; see [`crate::agent_env`]).
///
/// When the spec carries a relocated scratch `HOME` (worker relocation —
/// the env the auth preflight proved out), that HOME is used verbatim.
/// Otherwise (orchestrator/validator sessions, and the preflight fail-safe
/// branch that USED TO mean "inherit the operator's real HOME") a fresh
/// per-session scratch HOME is seeded with the minimal credential set — the
/// same [`seed_worker_scratch_home`] recipe — so OAuth file-based auth
/// keeps working without the child ever seeing the operator's real HOME.
/// Seeding failure degrades to an empty scratch home: the session then
/// fails auth loudly rather than silently inheriting. `ANTHROPIC_API_KEY`
/// is injected explicitly when set (logged name-only in `agent_env`).
fn claude_child_env(spec: &SessionSpec) -> HashMap<String, String> {
    if spec.env.contains_key("HOME") {
        return pin_claude_tmpdir(crate::agent_env::agent_session_env(
            &spec.env,
            &spec.session_id,
            Some(CLAUDE_AUTH_ENV),
        ));
    }
    let real_home = std::env::var_os("HOME").map(PathBuf::from);
    let real_config_dir = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    let scratch_root = scratch_home_root(&spec.session_id);
    match seed_worker_scratch_home(
        &scratch_root,
        real_home.as_deref(),
        real_config_dir.as_deref(),
    ) {
        Ok((home, _config_dir)) => {
            // CLAUDE_CONFIG_DIR is deliberately NOT set: when present it
            // poisons the CLI's keychain-backed OAuth resolution entirely
            // ("Not logged in", probed 2026-07-29 — even with the real
            // config contents copied in), and it is redundant for a
            // relocated HOME, where `$HOME/.claude` resolves implicitly.
            // The seeded scratch home (config entries + Library/Keychains
            // symlink + USER passthrough) is the whole recipe.
            tracing::info!(
                session_id = %spec.session_id,
                decision = "scratch-seeded",
                "session spec carried no relocated HOME; spawning into a freshly seeded \
                 scratch HOME (agent-env-clear)"
            );
            pin_claude_tmpdir(crate::agent_env::session_env_with_home(
                &spec.env,
                &spec.session_id,
                Some(CLAUDE_AUTH_ENV),
                &home,
            ))
        }
        Err(e) => {
            tracing::warn!(
                session_id = %spec.session_id,
                error = %e,
                "scratch HOME seeding failed; session spawns into an empty scratch HOME \
                 and will fail auth loudly if no API key is injected"
            );
            pin_claude_tmpdir(crate::agent_env::agent_session_env(
                &spec.env,
                &spec.session_id,
                Some(CLAUDE_AUTH_ENV),
            ))
        }
    }
}

#[async_trait::async_trait]
impl AgentBackend for ClaudeBackend {
    async fn start(&self, spec: SessionSpec) -> Result<Box<dyn AgentSession>> {
        let streaming = matches!(spec.prompt, PromptMode::Streaming(_));
        let args = build_args(&spec);
        // Seed the cleared child environment before generating a Seatbelt
        // profile. The per-session scratch root may not exist yet; creating it
        // first lets `generate_profile` include both `/var/...` and its
        // canonical `/private/var/...` spelling on macOS. Building the profile
        // first left Claude unable to create `$HOME/.claude/session-env`.
        let child_env = claude_child_env(&spec);
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let mut container_guard = None;
        #[cfg(windows)]
        let mut appcontainer_lease = None;

        if let Some(resolved) = &spec.sandbox {
            crate::sandbox::validate_git_config_protection(
                &resolved.inputs,
                matches!(
                    resolved.backend,
                    crate::sandbox::SandboxBackend::Bubblewrap
                        | crate::sandbox::SandboxBackend::Container
                ),
            )?;
        }
        let mut command = match &spec.sandbox {
            Some(resolved)
                if resolved.backend == crate::sandbox::SandboxBackend::Seatbelt
                    && cfg!(target_os = "macos") =>
            {
                let profile = crate::sandbox::try_generate_profile(
                    &resolved.inputs,
                    resolved.seatbelt_proxy_port,
                )?;
                // Profiles are runtime evidence, not committed mission
                // artifacts. `kranz init` ignores `missions/*/runs/`; writing
                // them at the mission root left every sandboxed run with an
                // untracked dirty checkout (live M8 proof m-bb3632).
                let profile_dir = resolved.inputs.mission_dir.join("runs");
                let profile_path = crate::sandbox::write_profile_file(&profile_dir, &profile)
                    .or_else(|_| {
                        crate::sandbox::write_profile_file(&resolved.inputs.tmpdir, &profile)
                    })
                    .map_err(|e| {
                        EngineError::Backend(format!("failed to write sandbox profile: {e}"))
                    })?;
                let (program, sandboxed_args) = sandbox_command(&profile_path, &self.binary, &args);
                let mut command = tokio::process::Command::new(program);
                command.args(&sandboxed_args);
                command
            }
            Some(resolved)
                if resolved.backend == crate::sandbox::SandboxBackend::Bubblewrap
                    && cfg!(target_os = "linux") =>
            {
                let mut command = tokio::process::Command::new("bwrap");
                command.args(crate::sandbox::bubblewrap_args(
                    &resolved.inputs,
                    &self.binary,
                    &args,
                )?);
                command
            }
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Some(resolved) if resolved.backend == crate::sandbox::SandboxBackend::Container => {
                let container = resolved.container.as_ref().ok_or_else(|| {
                    EngineError::Backend(
                        "resolved container sandbox is missing its runtime/image spec".to_string(),
                    )
                })?;
                let args = crate::sandbox_container::try_container_run_args(
                    &resolved.inputs,
                    container,
                    &self.binary,
                    &args,
                    spec.env
                        .get(crate::egress_proxy::HTTPS_PROXY_ENV)
                        .map(String::as_str),
                )
                .map_err(EngineError::Backend)?;
                let (guard, command) =
                    crate::gate_evaluation::subprocess::ContainerGuard::prepare_native(
                        &resolved.inputs,
                        container,
                        args,
                    )
                    .await
                    .map_err(EngineError::Backend)?;
                container_guard = Some(guard);
                command
            }
            #[cfg(windows)]
            Some(resolved) if resolved.backend == crate::sandbox::SandboxBackend::AppContainer => {
                let prepared = crate::appcontainer_windows::prepare_launch(
                    &resolved.inputs,
                    &self.binary,
                    &args,
                    &child_env,
                )?;
                appcontainer_lease = Some(prepared.lease);
                let mut command = tokio::process::Command::new(prepared.program);
                command.args(prepared.args);
                command
            }
            Some(resolved) => {
                return Err(EngineError::Backend(format!(
                    "resolved sandbox backend {:?} is unavailable on target_os={}",
                    resolved.backend,
                    std::env::consts::OS
                )));
            }
            None => {
                let mut command = tokio::process::Command::new(&self.binary);
                command.args(&args);
                command
            }
        };
        // agent-env-clear: the child spawns with a CLEARED environment
        // rebuilt from the minimal allowlist (PATH, a scratch HOME, locale)
        // — never the full ambient set, so server secrets (GH_TOKEN,
        // SLACK_*, AWS_*) cannot reach this prompt-injectable child.
        // A container client already carries its cleared, frozen control
        // environment. The payload's scratch HOME and credentials must
        // never retarget the host client or change cleanup's context.
        if !spec
            .sandbox
            .as_ref()
            .is_some_and(|resolved| resolved.backend == crate::sandbox::SandboxBackend::Container)
        {
            command.env_clear().envs(child_env);
        }
        command
            .current_dir(&spec.cwd)
            .stdin(if streaming {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        // Unix: make the child the leader of a fresh process group so aborts
        // can kill the whole tree — tool subprocesses (test runners, builds)
        // die with the CLI instead of surviving an interrupt/turn-budget
        // abort. See [`ClaudeSession::kill_child`].
        // Windows has no process groups. The trusted AppContainer helper owns
        // the hostile child in a kill-on-close Job before resuming it; the
        // outer Job below additionally supervises the helper. Unsandboxed
        // Windows sessions retain the existing post-spawn Job behavior.
        #[cfg(unix)]
        command.process_group(0);

        let mut child = command.spawn().map_err(|e| {
            EngineError::Backend(format!("failed to spawn {}: {e}", self.binary.display()))
        })?;

        // Windows: assign the child to a kill-on-close Job Object so its whole
        // descendant tree (tool children — test runners, builds) dies on
        // abort/turn-budget kill, mirroring the unix process-group behaviour.
        // Outer Job setup failure is non-fatal: an AppContainer helper still
        // owns the hostile descendant tree in its fail-closed inner Job, while
        // an unsandboxed session retains the pre-Job-Object behavior. Behind
        // cfg(windows); compiled and validated only on windows-latest CI.
        #[cfg(windows)]
        let job = match child.raw_handle() {
            Some(handle) => match win_job::JobHandle::create_and_assign(handle) {
                Ok(job) => Some(job),
                Err(e) => {
                    tracing::warn!(error = %e, "failed to create Job Object for claude child; \
                        tree-kill on abort will be unavailable");
                    None
                }
            },
            // The child already exited between spawn and here — nothing to
            // assign; kill_child falls back to the direct reap.
            None => None,
        };

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| EngineError::Backend("claude child has no stdout pipe".to_string()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| EngineError::Backend("claude child has no stderr pipe".to_string()))?;
        let mut stdin = if streaming { child.stdin.take() } else { None };

        // Capture stderr concurrently so a chatty child never blocks on a
        // full pipe and failure messages can include the tail. The stream is
        // drained to EOF but only a bounded tail is retained — a noisy or
        // malicious CLI must not exhaust host memory (stream_bounds).
        let stderr_buf = Arc::new(Mutex::new(String::new()));
        let stderr_task = {
            let buf = Arc::clone(&stderr_buf);
            tokio::spawn(async move {
                let tail = drain_to_tail(stderr, STDERR_TAIL_CAP).await;
                *buf.lock().expect("stderr buffer lock") = tail;
            })
        };

        if let PromptMode::Streaming(initial) = &spec.prompt {
            let Some(handle) = stdin.as_mut() else {
                return Err(EngineError::Backend(
                    "claude child has no stdin pipe for streaming input".to_string(),
                ));
            };
            handle
                .write_all(user_message_line(initial).as_bytes())
                .await?;
            handle.flush().await?;
        }

        Ok(Box::new(ClaudeSession {
            session_id: spec.session_id.clone(),
            streaming,
            max_turns: spec.max_turns,
            child,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            container_guard,
            #[cfg(windows)]
            job,
            #[cfg(windows)]
            appcontainer_lease,
            stdin,
            lines: BoundedLines::new(stdout),
            stderr_buf,
            stderr_task: Some(stderr_task),
            queue: VecDeque::new(),
            assistant_ids: HashSet::new(),
            saw_result: false,
            saw_success_result: false,
            accounted_cost_usd: 0.0,
            exit: None,
        }))
    }
}

// ---------------------------------------------------------------------------
// Session
// ---------------------------------------------------------------------------

/// Send SIGKILL to the process group `pgid`. Returns whether the signal was
/// delivered to at least one process (false means the group is gone).
#[cfg(unix)]
pub(crate) fn kill_group(pgid: i32) -> bool {
    debug_assert!(pgid > 0, "kill_group needs a positive group id");
    // SAFETY: kill(2) takes a pid and a signal number; no pointers or shared
    // state are involved. A negative pid targets the whole process group.
    unsafe { libc::kill(-pgid, libc::SIGKILL) == 0 }
}

/// Future cancellation can drop a session without reaching async abort.
/// A reaped Child has no id, so this never signals a recycled leader pid.
#[cfg(unix)]
pub(crate) fn kill_unreaped_group(child: &Child) {
    if let Some(pid) = child.id().and_then(|pid| i32::try_from(pid).ok()) {
        if pid > 0 {
            // Unreaped, so the leader's pid is still ours to walk from.
            crate::process_tree::kill_tree(pid);
        }
    }
}

/// A live `claude` CLI session (the [`AgentSession`] impl).
pub struct ClaudeSession {
    /// Updated by the last `system/init` seen; defaults to the spec value.
    session_id: String,
    streaming: bool,
    max_turns: Option<u32>,
    child: Child,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    container_guard: Option<crate::gate_evaluation::subprocess::ContainerGuard>,
    /// Windows only: the kill-on-close Job Object owning the child's process
    /// tree. Ordered *after* `child` so `child` drops first (Rust drops fields
    /// top-to-bottom); either order is safe, but killing the tree after the
    /// child's own `kill_on_drop` is the tidier sequence. Dropping this guard
    /// closes the job handle, which (via `KILL_ON_JOB_CLOSE`) also terminates
    /// any surviving descendants. `None` if job setup failed at spawn.
    /// Compiled and validated only on windows-latest CI.
    #[cfg(windows)]
    job: Option<win_job::JobHandle>,
    /// Windows AppContainer profile + retained no-follow DACL handles. Kept
    /// until the wrapper and its hostile child are gone; normal completion or
    /// abort explicitly removes this profile SID's ACEs and deletes the
    /// disposable profile. Drop remains a best-effort crash fallback.
    #[cfg(windows)]
    appcontainer_lease: Option<crate::appcontainer_windows::AppContainerLease>,
    /// Held open for streaming-input sessions; dropped to close stdin.
    stdin: Option<ChildStdin>,
    lines: BoundedLines<ChildStdout>,
    stderr_buf: Arc<Mutex<String>>,
    stderr_task: Option<JoinHandle<()>>,
    /// Multi-block lines queue several events; popped one per `next_event`.
    queue: VecDeque<AgentEvent>,
    /// Distinct assistant message ids seen (engine-enforced turn budget).
    assistant_ids: HashSet<String>,
    saw_result: bool,
    saw_success_result: bool,
    /// Streaming result costs are cumulative; usage tokens are per turn.
    accounted_cost_usd: f64,
    exit: Option<SessionExit>,
}

#[cfg(unix)]
impl Drop for ClaudeSession {
    fn drop(&mut self) {
        kill_unreaped_group(&self.child);
    }
}

impl ClaudeSession {
    /// Reap daemon-owned guests and release Windows leases before
    /// reporting completion, including abort and stream-error paths.
    async fn cleanup_sandbox(&mut self) -> Result<()> {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(guard) = self.container_guard.as_mut() {
            guard.remove().await.map_err(EngineError::Backend)?;
            self.container_guard = None;
        }
        #[cfg(windows)]
        {
            if let Some(lease) = self.appcontainer_lease.as_mut() {
                lease.cleanup()?;
            }
            self.appcontainer_lease = None;
        }
        Ok(())
    }

    /// Record bookkeeping the session derives from its own event stream.
    fn observe(&mut self, event: &mut AgentEvent) {
        match event {
            AgentEvent::Init { session_id, .. } => {
                if self.session_id != *session_id {
                    self.accounted_cost_usd = 0.0;
                }
                self.session_id = session_id.clone();
            }
            AgentEvent::Result {
                is_error,
                cost_usd,
                raw,
                ..
            } => {
                if self.streaming {
                    // A conversation reset changes the session id. A new
                    // process (including --resume) starts with a zero ledger.
                    if let Some(id) = raw.get("session_id").and_then(Value::as_str) {
                        if id != self.session_id {
                            self.accounted_cost_usd = 0.0;
                            self.session_id = id.to_string();
                        }
                    }
                    if let Some(total) = *cost_usd {
                        *cost_usd = if total.is_finite() && total >= 0.0 {
                            let delta = (total - self.accounted_cost_usd).max(0.0);
                            // Crashes may report zero: retain the high-water
                            // mark so earlier spend is never counted twice.
                            self.accounted_cost_usd = self.accounted_cost_usd.max(total);
                            Some(delta)
                        } else {
                            None
                        };
                    }
                }
                self.saw_result = true;
                if !*is_error {
                    self.saw_success_result = true;
                }
            }
            AgentEvent::Other { raw }
                if raw.get("type").and_then(Value::as_str) == Some("system")
                    && raw.get("subtype").and_then(Value::as_str) == Some("conversation_reset") =>
            {
                self.accounted_cost_usd = 0.0;
                if let Some(id) = raw.get("session_id").and_then(Value::as_str) {
                    self.session_id = id.to_string();
                }
            }
            _ => {}
        }
    }

    /// True when this line pushes the distinct-assistant-id count over the
    /// turn budget.
    fn over_turn_budget(&mut self, value: &Value) -> bool {
        let Some(max_turns) = self.max_turns else {
            return false;
        };
        if value.get("type").and_then(Value::as_str) != Some("assistant") {
            return false;
        }
        let Some(id) = value.pointer("/message/id").and_then(Value::as_str) else {
            return false;
        };
        if self.assistant_ids.insert(id.to_string()) {
            self.assistant_ids.len() > max_turns as usize
        } else {
            false
        }
    }

    /// Kill the child and reap it, best-effort; also closes stdin and joins
    /// the stderr capture task.
    ///
    /// Unix: the child was spawned as the leader of its own process group
    /// (`process_group(0)` in [`ClaudeBackend::start`]), so SIGKILL is sent
    /// to the whole group via `kill(-pid, SIGKILL)` — tool subprocesses
    /// (test runners, builds) die with the CLI. A first group kill can race
    /// a concurrent `fork` inside the group (the mid-fork child misses the
    /// signal), so after reaping the leader — membership is stable then —
    /// the group is swept with a second SIGKILL. When the group kill fails
    /// (e.g. the child is already reaped), the direct `start_kill` is the
    /// fallback.
    ///
    /// Windows: the child was assigned to a kill-on-close Job Object at spawn
    /// (see [`ClaudeBackend::start`]). `TerminateJobObject` kills every process
    /// in the job — the CLI and its whole tool-child tree — then the child is
    /// reaped. If job setup had failed (`job == None`) this degrades to the
    /// old direct-child `start_kill`. The Job Object block compiles and is
    /// validated only on windows-latest CI, never on the dev host.
    async fn kill_child(&mut self) {
        self.stdin = None;
        #[cfg(unix)]
        {
            // `id()` is None once the child has been reaped; the leader's
            // pid doubles as the group id (`process_group(0)` at spawn).
            let pgid = self
                .child
                .id()
                .and_then(|pid| i32::try_from(pid).ok())
                .filter(|pid| *pid > 0);
            let group_killed = matches!(pgid, Some(pgid) if crate::process_tree::kill_tree(pgid));
            if !group_killed {
                let _ = self.child.start_kill();
            }
            let _ = self.child.wait().await;
            if group_killed {
                if let Some(pgid) = pgid {
                    // Sweep stragglers that raced the first kill mid-fork.
                    let _ = kill_group(pgid);
                }
            }
        }
        #[cfg(windows)]
        {
            // Kill the whole tree via the job; fall back to the direct child
            // if job setup had failed at spawn. Then reap the CLI so its pipes
            // (and the stderr capture task below) close.
            match &self.job {
                Some(job) => job.kill(),
                None => {
                    let _ = self.child.start_kill();
                }
            }
            let _ = self.child.wait().await;
        }
        // Any other (hypothetical) non-unix, non-windows target: direct child
        // kill only, no tree semantics available.
        #[cfg(all(not(unix), not(windows)))]
        {
            let _ = self.child.start_kill();
            let _ = self.child.wait().await;
        }
        if let Some(task) = self.stderr_task.take() {
            let _ = task.await;
        }
    }

    /// stdout hit EOF: reap the child and classify the exit.
    async fn finish_at_eof(&mut self) {
        self.stdin = None;
        let status = self.child.wait().await;
        // The stderr pipe closes with the process, so the capture task is
        // about to finish; join it before reading the buffer.
        if let Some(task) = self.stderr_task.take() {
            let _ = task.await;
        }
        let mut exit = match status {
            Ok(status) if status.success() && self.saw_result => SessionExit::Completed,
            Ok(status) => SessionExit::Failed(format!(
                "claude exited with {status}{}; stderr tail: {}",
                if self.saw_result {
                    ""
                } else {
                    " without emitting a result message"
                },
                self.stderr_tail(),
            )),
            Err(e) => SessionExit::Failed(format!(
                "failed to reap claude process: {e}; stderr tail: {}",
                self.stderr_tail(),
            )),
        };
        if let Err(error) = self.cleanup_sandbox().await {
            exit = SessionExit::Failed(format!(
                "claude process exited but sandbox cleanup failed: {error}"
            ));
        }
        self.exit = Some(exit);
    }

    fn stderr_tail(&self) -> String {
        let captured = self
            .stderr_buf
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        last_chars(captured.trim_end(), STDERR_TAIL_CHARS)
    }
}

#[async_trait::async_trait]
impl AgentSession for ClaudeSession {
    fn session_id(&self) -> String {
        self.session_id.clone()
    }

    async fn next_event(&mut self) -> Result<Option<AgentEvent>> {
        loop {
            // Drain queued events first — even after an abort, so multi-block
            // lines already parsed are never lost.
            if let Some(event) = self.queue.pop_front() {
                return Ok(Some(event));
            }
            if self.exit.is_some() {
                return Ok(None);
            }
            let line = match self.lines.next_line().await {
                Ok(Some(line)) => line,
                Ok(None) => {
                    self.finish_at_eof().await;
                    return Ok(None);
                }
                Err(e) => {
                    self.kill_child().await;
                    let cleanup = self
                        .cleanup_sandbox()
                        .await
                        .err()
                        .map(|error| format!("; sandbox cleanup failed: {error}"))
                        .unwrap_or_default();
                    self.exit = Some(SessionExit::Failed(format!(
                        "error reading claude stdout: {e}; stderr tail: {}{cleanup}",
                        self.stderr_tail(),
                    )));
                    return Ok(None);
                }
            };
            if line.trim().is_empty() {
                continue;
            }
            let value: Value = match serde_json::from_str(&line) {
                Ok(value) => value,
                Err(_) => {
                    self.queue.push_back(AgentEvent::Other {
                        raw: json!({ "unparsed": line }),
                    });
                    continue;
                }
            };
            if self.over_turn_budget(&value) {
                // Engine-enforced turn budget (the CLI has no --max-turns):
                // abort internally; the over-budget message is not emitted.
                self.kill_child().await;
                self.exit = Some(match self.cleanup_sandbox().await {
                    Ok(()) => SessionExit::Aborted,
                    Err(error) => SessionExit::Failed(format!(
                        "turn-budget abort could not clean sandbox state: {error}"
                    )),
                });
                continue; // queue is empty here → next iteration returns None
            }
            let mut events = parse_stream_value(value);
            for event in &mut events {
                self.observe(event);
            }
            self.queue.extend(events);
        }
    }

    async fn send_user_message(&mut self, text: &str) -> Result<()> {
        if !self.streaming {
            return Err(EngineError::Backend(
                "send_user_message on a single-shot session".to_string(),
            ));
        }
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(EngineError::Backend(
                "send_user_message on a closed session (stdin dropped)".to_string(),
            ));
        };
        stdin.write_all(user_message_line(text).as_bytes()).await?;
        stdin.flush().await?;
        Ok(())
    }

    async fn abort(&mut self) -> Result<()> {
        // Whether the process had already exited on its own before we killed
        // it (an abort after natural completion keeps Completed).
        let already_exited = matches!(self.child.try_wait(), Ok(Some(_)));
        self.kill_child().await;
        self.cleanup_sandbox().await?;
        if self.saw_success_result && already_exited {
            self.exit = Some(SessionExit::Completed);
        } else {
            self.exit = Some(SessionExit::Aborted);
        }
        Ok(())
    }

    fn exit_status(&self) -> Option<SessionExit> {
        self.exit.clone()
    }
}

#[cfg(test)]
mod discovery_tests {
    use super::*;

    #[test]
    fn claude_discovery_explicit_selection_never_probes_another_candidate() {
        let root = tempfile::tempdir().unwrap();
        let configured = root.path().join("configured claude ");
        let environment = root.path().join("environment-claude");
        let fallback = root.path().join("fallback-claude");
        for use_config in [true, false] {
            let selected = if use_config {
                &configured
            } else {
                &environment
            };
            for failure in [
                None,
                Some("--version exited with status 17"),
                Some("--version did not exit within 3s (killed)"),
            ] {
                let mut attempts = Vec::new();
                let result = discover_claude_binary_from(
                    use_config.then(|| configured.to_str().unwrap()),
                    Some(environment.as_os_str()),
                    vec![fallback.clone()],
                    |path| {
                        attempts.push(path.to_path_buf());
                        if path == selected {
                            failure
                                .map_or_else(|| Ok("fixture version".into()), |why| Err(why.into()))
                        } else {
                            Ok("successful fallback sentinel".into())
                        }
                    },
                );
                assert_eq!(attempts, vec![selected.clone()]);
                if let Some(why) = failure {
                    let error = result.unwrap_err().to_string();
                    assert!(error.contains(&selected.display().to_string()), "{error}");
                    assert!(error.contains(why), "{error}");
                    assert!(
                        error.contains(if use_config {
                            "claudeBinary"
                        } else {
                            "KRANZ_CLAUDE_BIN"
                        }),
                        "{error}"
                    );
                } else {
                    assert_eq!(result.unwrap(), *selected);
                }
            }
        }
        assert!(discover_claude_binary_from(
            Some(" /not-an-absolute-path"),
            None,
            vec![fallback],
            |_| panic!("relative configured paths must be refused before probing"),
        )
        .is_err());
    }

    #[test]
    fn claude_discovery_automatic_selection_preserves_order_and_deduplication() {
        let first = PathBuf::from("path-claude");
        let second = PathBuf::from("known-location-claude");
        let mut attempts = Vec::new();
        let found = discover_claude_binary_from(
            None,
            None,
            vec![first.clone(), first.clone(), second.clone()],
            |path| {
                attempts.push(path.to_path_buf());
                if path == first {
                    Err("not executable".into())
                } else {
                    Ok("fixture version".into())
                }
            },
        )
        .unwrap();
        assert_eq!(found, second);
        assert_eq!(attempts, vec![first.clone(), second.clone()]);
        let error = discover_claude_binary_from(
            Some("  "),
            Some(std::ffi::OsStr::new("")),
            vec![first, second],
            |_| Err("fixture unavailable".into()),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("path-claude (fixture unavailable)"),
            "{error}"
        );
        assert!(
            error.contains("known-location-claude (fixture unavailable)"),
            "{error}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn claude_discovery_failed_and_hung_overrides_never_execute_working_fallback() {
        use std::os::unix::fs::PermissionsExt as _;
        const ISOLATED: &str = "KRANZ_DISCOVERY_OVERRIDE_TEST_CHILD";
        if std::env::var_os(ISOLATED).is_none() {
            // Concurrent forks can briefly retain a fixture's writable fd on
            // Linux, causing ETXTBSY even after close/rename in this process.
            // Exercise the real probe in a child with no other fixture writers.
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "backend_claude::discovery_tests::claude_discovery_failed_and_hung_overrides_never_execute_working_fallback",
                    "--exact",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(ISOLATED, "1")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(String::from_utf8_lossy(&output.stdout).contains("test result: ok. 1 passed;"));
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let script = |name: &str, body: &str| {
            let staged = root.path().join(format!(".{name}.tmp"));
            let path = root.path().join(name);
            std::fs::write(&staged, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::fs::rename(staged, &path).unwrap();
            path
        };
        let fallback = script(
            "fallback",
            "printf probed > \"$0.marker\"; printf 'fixture version' ",
        );
        let marker = fallback.with_extension("marker");
        assert_eq!(probe_version(&fallback).unwrap(), "fixture version");
        assert!(marker.exists(), "the fallback sentinel works");
        std::fs::remove_file(&marker).unwrap();
        for (name, body, cause) in [
            (
                "failed",
                "printf intentional-probe-failure >&2; exit 17",
                "intentional-probe-failure",
            ),
            ("hung", "exec /bin/sleep 30", "did not exit within 3s"),
        ] {
            let explicit = script(name, body);
            for use_config in [true, false] {
                let mut attempts = Vec::new();
                let start = std::time::Instant::now();
                let error = discover_claude_binary_from(
                    use_config.then(|| explicit.to_str().unwrap()),
                    Some(if use_config {
                        fallback.as_os_str()
                    } else {
                        explicit.as_os_str()
                    }),
                    vec![fallback.clone()],
                    |path| {
                        attempts.push(path.to_path_buf());
                        probe_version(path)
                    },
                )
                .unwrap_err()
                .to_string();
                assert_eq!(attempts, vec![explicit.clone()]);
                assert!(error.contains(cause), "{error}");
                assert!(error.contains(&explicit.display().to_string()), "{error}");
                assert!(!marker.exists(), "explicit failure executed the fallback");
                assert!(start.elapsed() < std::time::Duration::from_secs(10));
            }
        }
    }
}

// Cross-platform: the scratch root is chosen the same way on every host,
// and the container hazard it exists for is not unix-specific.
#[cfg(test)]
mod scratch_root_tests {
    use super::*;

    // Each assertion runs alone in a child process. Mutating this test
    // process's environment would race unrelated sandbox and worker tests.
    fn isolated_case(name: &str, value: Option<&std::path::Path>) -> bool {
        if std::env::var("KRANZ_SCRATCH_TEST_CASE").as_deref() == Ok(name) {
            return false;
        }
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args([
                &format!("backend_claude::scratch_root_tests::{name}"),
                "--exact",
                "--nocapture",
            ])
            .env("KRANZ_SCRATCH_TEST_CASE", name);
        if let Some(value) = value {
            command.env(SCRATCH_ROOT_ENV, value);
        } else {
            command.env_remove(SCRATCH_ROOT_ENV);
        }
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("test result: ok. 1 passed;"));
        true
    }

    #[test]
    fn an_absolute_override_moves_scratch_off_the_temp_root() {
        let shared = tempfile::tempdir().unwrap();
        if isolated_case(
            "an_absolute_override_moves_scratch_off_the_temp_root",
            Some(shared.path()),
        ) {
            return;
        }
        let expected = std::path::PathBuf::from(std::env::var_os(SCRATCH_ROOT_ENV).unwrap());
        assert_eq!(
            scratch_home_root("sess-1"),
            expected.join("kranz-worker-home-sess-1")
        );
    }

    #[test]
    fn a_relative_override_is_ignored_rather_than_resolved_somewhere_surprising() {
        if isolated_case(
            "a_relative_override_is_ignored_rather_than_resolved_somewhere_surprising",
            Some(std::path::Path::new("relative/scratch")),
        ) {
            return;
        }
        assert_eq!(scratch_root_base(), std::env::temp_dir());
    }

    #[test]
    fn no_override_keeps_the_system_temp_root() {
        if isolated_case("no_override_keeps_the_system_temp_root", None) {
            return;
        }
        assert_eq!(scratch_root_base(), std::env::temp_dir());
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn probe_version_kills_a_hung_binary_within_the_deadline() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let stub = dir.path().join("hung-claude");
        std::fs::write(&stub, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();

        let start = std::time::Instant::now();
        let result = probe_version(&stub);

        let error = result.expect_err("a hung probe must be reported as broken");
        assert!(error.contains("did not exit"), "{error}");
        assert!(
            start.elapsed() < std::time::Duration::from_secs(10),
            "probe returned within the deadline, not after the stub's sleep"
        );
    }

    // -----------------------------------------------------------------------
    // agent-env-clear: exfiltration-shaped spawn tests
    // -----------------------------------------------------------------------

    /// A `claude` stub that dumps its FULL environment to `capture` and then
    /// emits the minimal stream-json (init + success result) a session needs
    /// to complete cleanly.
    fn write_env_dump_stub(dir: &Path, capture: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let stub = dir.join("claude-env-dump-stub.sh");
        std::fs::write(
            &stub,
            format!(
                "#!/bin/sh\n\
                 env > '{}'\n\
                 printf '%s\\n' \\\n\
                 '{{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"stub\",\"model\":\"stub\"}}' \\\n\
                 '{{\"type\":\"result\",\"is_error\":false,\"result\":\"done\",\"total_cost_usd\":0.0,\"usage\":{{\"input_tokens\":1,\"output_tokens\":1}},\"num_turns\":1}}'\n\
                 exit 0\n",
                capture.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        stub
    }

    fn env_dump_spec(cwd: &Path, session_id: &str, env: HashMap<String, String>) -> SessionSpec {
        SessionSpec {
            cwd: cwd.to_path_buf(),
            prompt: PromptMode::SingleShot("hi".to_string()),
            append_system_prompt: None,
            model: "stub".to_string(),
            effort: "low".to_string(),
            session_id: session_id.to_string(),
            resume: None,
            permission_mode: None,
            allowed_tools: Vec::new(),
            disallowed_tools: Vec::new(),
            tools: Vec::new(),
            writable: false,
            settings_json: None,
            json_schema: None,
            max_budget_usd: None,
            max_turns: None,
            env,
            sandbox: None,
            hook_status: None,
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn native_claude_container_owns_guest_on_abort_drop_and_client_failure() {
        use crate::sandbox::{ResolvedSandbox, SandboxBackend, SandboxInputs};
        use crate::sandbox_container::{ContainerRuntime, ContainerSpec};
        use crate::types::SandboxEnforce;
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let id = "a".repeat(64);
        let docker = root.path().join("docker");
        std::fs::write(
            &docker,
            format!(
                r#"#!/bin/sh
set -eu
cd '{}'
test "$DOCKER_HOST" = unix:///trusted.sock
case "$1" in
    create)
        for arg in "$@"; do
            case "$arg" in com.kranz.gate-owner=*) printf '%s' "$arg" > label ;; esac
        done
        test -s label
        echo "{id}" > owned
        echo "{id}" ;;
    container)
        case "$*" in *"label=$(cat label)"*) ;; *) exit 2 ;; esac
        if test -e owned; then cat owned; fi ;;
    start)
        test "$4" = "{id}"
        printf '%s\n' '{{"type":"system","subtype":"init"}}'
        test ! -e fail || exit 3
        sleep 20 ;;
    rm)
        test "$2" = --force && test "$3" = "{id}" || exit 2
        mv owned removed ;;
    *) exit 9 ;;
esac
"#,
                root.path().display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&docker, std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = format!("{}:/usr/bin:/bin", root.path().display());
        let _guard = crate::agent_env::EnvTestGuard::engage(&[
            ("PATH", &path),
            ("DOCKER_HOST", "unix:///trusted.sock"),
            ("DOCKER_CONTEXT", ""),
        ]);
        let backend = ClaudeBackend::new(Path::new("/usr/bin/claude"));
        for action in ["abort", "drop", "failure"] {
            let cwd = root.path().join("repo");
            let scratch = root.path().join("scratch");
            std::fs::create_dir_all(&cwd).unwrap();
            std::fs::create_dir_all(&scratch).unwrap();
            let mut spec = env_dump_spec(
                &cwd,
                action,
                HashMap::from([
                    ("HOME".into(), scratch.display().to_string()),
                    ("DOCKER_HOST".into(), "unix:///payload.sock".into()),
                ]),
            );
            spec.sandbox = Some(ResolvedSandbox {
                backend: SandboxBackend::Container,
                seatbelt_proxy_port: None,
                inputs: SandboxInputs {
                    enforce: if action == "drop" {
                        SandboxEnforce::FsNet
                    } else {
                        SandboxEnforce::Fs
                    },
                    session_cwd: cwd.clone(),
                    mission_dir: cwd.join(".kranz/missions/m-1"),
                    tmpdir: scratch,
                    egress: vec![],
                    extra_write: vec![],
                    validator_read_deny_roots: vec![],
                },
                container: Some(ContainerSpec {
                    runtime: ContainerRuntime::Docker,
                    image: "stub".into(),
                    network: None,
                    name: None,
                }),
            });
            if action == "failure" {
                std::fs::write(root.path().join("fail"), "").unwrap();
            }
            let mut session = backend.start(spec).await.unwrap();
            assert!(matches!(
                session.next_event().await.unwrap(),
                Some(AgentEvent::Init { .. })
            ));
            assert!(root.path().join("owned").exists());
            match action {
                "abort" => session.abort().await.unwrap(),
                "failure" => {
                    assert!(session.next_event().await.unwrap().is_none());
                    assert!(matches!(
                        session.exit_status(),
                        Some(SessionExit::Failed(_))
                    ));
                }
                _ => {}
            }
            drop(session);
            assert!(!root.path().join("owned").exists(), "{action}");
            assert_eq!(
                std::fs::read_to_string(root.path().join("removed"))
                    .unwrap()
                    .trim(),
                id
            );
        }
    }

    async fn spawn_and_capture_env(binary: &Path, spec: SessionSpec, capture: &Path) -> String {
        let backend = ClaudeBackend::new(binary);
        let mut session = backend.start(spec).await.expect("stub session spawns");
        while session
            .next_event()
            .await
            .expect("stub stream parses")
            .is_some()
        {}
        std::fs::read_to_string(capture).expect("stub dumped the child env")
    }

    /// The ticket's acceptance test, worker shape (spec carries a relocated
    /// scratch HOME — the exact env shape the auth probe proves and worker
    /// relocation produces): a poisoned ambient env must NOT reach the
    /// spawned session, while PATH/scratch-HOME/TMPDIR and the backend's own
    /// auth key do.
    #[tokio::test]
    async fn spawned_session_env_is_cleared_of_ambient_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let capture = dir.path().join("child.env");
        let stub = write_env_dump_stub(dir.path(), &capture);
        let scratch = tempfile::tempdir().unwrap();

        let _poison = crate::agent_env::EnvTestGuard::engage(&[
            ("GH_TOKEN", "hunter2"),
            ("SLACK_BOT_TOKEN", "x"),
            ("AWS_SECRET_ACCESS_KEY", "y"),
            ("ANTHROPIC_API_KEY", "sk-ant-poison"),
        ]);

        let mut spec_env = HashMap::new();
        spec_env.insert("HOME".to_string(), scratch.path().display().to_string());
        spec_env.insert(
            "CLAUDE_CONFIG_DIR".to_string(),
            scratch.path().join(".claude").display().to_string(),
        );
        spec_env.insert("KRANZ_BASE_SHA".to_string(), "deadbeef".to_string());
        let spec = env_dump_spec(dir.path(), "env-clear-worker", spec_env);

        let child_env = spawn_and_capture_env(&stub, spec, &capture).await;

        for leaked in ["GH_TOKEN", "SLACK_BOT_TOKEN", "AWS_SECRET_ACCESS_KEY"] {
            assert!(
                !child_env.contains(leaked),
                "spawned session env leaked {leaked}:\n{child_env}"
            );
        }
        for leaked_value in ["hunter2", "xoxb", "aws-poison"] {
            assert!(
                !child_env.contains(leaked_value),
                "spawned session env leaked a poisoned value ({leaked_value}):\n{child_env}"
            );
        }
        assert!(
            child_env.contains("ANTHROPIC_API_KEY=sk-ant-poison"),
            "the claude backend's own auth key must be injected explicitly:\n{child_env}"
        );
        assert!(
            child_env.contains(&format!("HOME={}", scratch.path().display())),
            "HOME must be the session's scratch dir:\n{child_env}"
        );
        assert!(
            child_env.contains(&format!(
                "CLAUDE_CONFIG_DIR={}",
                scratch.path().join(".claude").display()
            )),
            "the seeded config dir must survive clearing (auth probe shape):\n{child_env}"
        );
        assert!(
            child_env.contains(&format!("TMPDIR={}", scratch.path().join("tmp").display())),
            "TMPDIR must be <scratch>/tmp:\n{child_env}"
        );
        assert!(
            child_env.contains(&format!(
                "CLAUDE_CODE_TMPDIR={}",
                scratch.path().join("tmp").display()
            )),
            "Claude's private temp root must equal the sandbox-writable TMPDIR:\n{child_env}"
        );
        assert!(child_env.contains("PATH="), "PATH must cross:\n{child_env}");
        assert!(
            child_env.contains("KRANZ_BASE_SHA=deadbeef"),
            "spec env must cross verbatim:\n{child_env}"
        );
    }

    /// Orchestrator/validator shape (spec carries NO relocated HOME): the
    /// session must spawn into a FRESHLY SEEDED per-session scratch HOME —
    /// never the operator's real home — with the OAuth credentials copy in
    /// place, so file-based auth keeps working through the cleared env.
    #[tokio::test]
    async fn home_less_spec_spawns_into_a_freshly_seeded_scratch_home() {
        let dir = tempfile::tempdir().unwrap();
        let capture = dir.path().join("child.env");
        let stub = write_env_dump_stub(dir.path(), &capture);
        // The operator's "real" config dir, holding the file-based OAuth
        // credential the seeding recipe copies.
        let real_config = tempfile::tempdir().unwrap();
        std::fs::write(
            real_config.path().join(".credentials.json"),
            "{\"token\":\"oauth\"}",
        )
        .unwrap();
        let real_config_str = real_config.path().display().to_string();

        let _poison = crate::agent_env::EnvTestGuard::engage(&[
            ("GH_TOKEN", "hunter2"),
            ("CLAUDE_CONFIG_DIR", &real_config_str),
        ]);

        let session_id = "env-clear-orchestrator";
        let spec = env_dump_spec(dir.path(), session_id, HashMap::new());

        let child_env = spawn_and_capture_env(&stub, spec, &capture).await;

        let expected_home = scratch_home_root(session_id).join("home");
        assert!(
            child_env.contains(&format!("HOME={}", expected_home.display())),
            "a HOME-less spec must spawn into the per-session scratch HOME:\n{child_env}"
        );
        assert!(
            child_env.contains(&format!(
                "CLAUDE_CODE_TMPDIR={}",
                expected_home.join("tmp").display()
            )),
            "validator/orchestrator Claude temp state must stay under the scratch HOME:\n{child_env}"
        );
        assert!(
            !child_env.contains("CLAUDE_CONFIG_DIR"),
            "CLAUDE_CONFIG_DIR must NOT be set (it poisons keychain OAuth; \
             HOME/.claude resolves implicitly):\n{child_env}"
        );
        assert!(
            !child_env.contains("GH_TOKEN") && !child_env.contains("hunter2"),
            "ambient secrets must not cross:\n{child_env}"
        );
        let seeded = expected_home.join(".claude").join(CLAUDE_CREDENTIALS_ENTRY);
        assert_eq!(
            std::fs::read_to_string(&seeded).expect("scratch HOME was seeded"),
            "{\"token\":\"oauth\"}",
            "the OAuth credential copy must land in the seeded scratch config dir"
        );
    }

    /// macOS Keychain auth (the CLI's current token storage): the seeded
    /// scratch HOME must carry `Library/Keychains` as a symlink to the real
    /// one — the CLI resolves the login keychain by HOME-relative path, so
    /// without it a relocated HOME fails "Not logged in" (2026-07-29).
    #[cfg(target_os = "macos")]
    #[test]
    fn seed_worker_scratch_home_links_the_real_keychain_dir() {
        let real_home = tempfile::tempdir().unwrap();
        let real_keychains = real_home.path().join("Library").join("Keychains");
        std::fs::create_dir_all(&real_keychains).unwrap();
        std::fs::write(real_keychains.join("login.keychain-db"), "db").unwrap();
        let scratch = tempfile::tempdir().unwrap();

        let (home, _config) =
            seed_worker_scratch_home(scratch.path(), Some(real_home.path()), None).unwrap();

        let link = home.join("Library").join("Keychains");
        let target = std::fs::read_link(&link).expect("Keychains must be a symlink");
        assert_eq!(target, real_keychains);
        // And reads through it work (the CLI's keychain-file lookup shape).
        assert_eq!(
            std::fs::read_to_string(link.join("login.keychain-db")).unwrap(),
            "db"
        );

        // No real keychain dir: no link, no error (file-based auth hosts).
        let bare_home = tempfile::tempdir().unwrap();
        let scratch2 = tempfile::tempdir().unwrap();
        let (home2, _) =
            seed_worker_scratch_home(scratch2.path(), Some(bare_home.path()), None).unwrap();
        assert!(!home2.join("Library").join("Keychains").exists());
    }

    /// Hostile-workload bound: a stub emitting one over-long line (9 MB,
    /// past the 8 MiB per-line cap) is drained without unbounded memory; the
    /// truncated line surfaces as an unparsed `Other` carrying the marker,
    /// and the session still completes on the result line that follows.
    #[tokio::test]
    async fn over_long_stdout_line_is_truncated_and_the_session_completes() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let stub = dir.path().join("claude-long-line-stub.sh");
        std::fs::write(
            &stub,
            "#!/bin/sh\n\
             printf '%s\\n' '{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"stub\",\"model\":\"stub\"}'\n\
             head -c 9000000 /dev/zero | tr '\\0' 'x'\n\
             printf '\\n'\n\
             printf '%s\\n' '{\"type\":\"result\",\"is_error\":false,\"result\":\"done\",\"total_cost_usd\":0.0,\"usage\":{\"input_tokens\":1,\"output_tokens\":1},\"num_turns\":1}'\n\
             exit 0\n",
        )
        .unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();

        let backend = ClaudeBackend::new(&stub);
        let spec = env_dump_spec(dir.path(), "long-line", HashMap::new());
        let mut session = backend.start(spec).await.expect("stub session spawns");
        let mut saw_truncated_other = false;
        while let Some(event) = session.next_event().await.expect("stream reads") {
            if let AgentEvent::Other { raw } = &event {
                if raw
                    .to_string()
                    .contains(crate::stream_bounds::TRUNCATION_MARKER)
                {
                    saw_truncated_other = true;
                }
            }
        }

        assert!(
            saw_truncated_other,
            "the over-long line surfaced as a truncated unparsed Other"
        );
        assert_eq!(
            session.exit_status(),
            Some(SessionExit::Completed),
            "the session completes on the result line after the truncated one"
        );
    }

    /// Hostile-workload bound: a stub streaming more stderr than the 64 KiB
    /// retention cap still has its whole pipe drained (no deadlock), and the
    /// failure message carries only the bounded tail plus the marker.
    #[tokio::test]
    async fn endless_stderr_is_drained_and_only_the_tail_is_surfaced() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let stub = dir.path().join("claude-noisy-stderr-stub.sh");
        std::fs::write(
            &stub,
            "#!/bin/sh\n\
             head -c 200000 /dev/zero | tr '\\0' 'y' >&2\n\
             echo 'STDERR-END' >&2\n\
             exit 3\n",
        )
        .unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();

        let backend = ClaudeBackend::new(&stub);
        let spec = env_dump_spec(dir.path(), "noisy-stderr", HashMap::new());
        let mut session = backend.start(spec).await.expect("stub session spawns");
        while session.next_event().await.expect("stream reads").is_some() {}

        match session.exit_status() {
            Some(SessionExit::Failed(message)) => {
                assert!(
                    message.contains(crate::stream_bounds::TRUNCATION_MARKER),
                    "expected the truncation marker, got: {message}"
                );
                assert!(
                    message.contains("STDERR-END"),
                    "expected the END of stderr to be kept, got: {message}"
                );
                assert!(
                    message.len() < 1024,
                    "the surfaced stderr tail stayed bounded, got {} bytes",
                    message.len()
                );
            }
            other => panic!("expected SessionExit::Failed, got {other:?}"),
        }
    }
}
