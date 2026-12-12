//! Optional GitHub PR handoff for COMPLETE-but-unmerged missions.
//!
//! Local invariant: kranz **never pushes**. This module may:
//! - probe remotes / `ls-remote` (read-only git),
//! - run `gh pr create` when the mission branch already exists on the remote,
//! - or surface a copyable human push command for the operator.
//!
//! It must never invoke a mutating git push or the engine cloud-push helper.

use crate::error::{EngineError, Result};
use crate::git_ops::GitRepo;
use crate::scrub;
use crate::types::{Mission, MissionStatus};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

const TITLE_MAX: usize = 120;
const BODY_MAX: usize = 8_000;
const DEFAULT_REMOTE: &str = "origin";

/// What the operator should do next for a completed mission branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum PrHandoff {
    /// Branch is not on the remote yet — show a copyable push; never run it.
    NeedsPush {
        command: String,
        remote: String,
        branch: String,
    },
    /// Remote branch exists — ready for `gh pr create` (or the prefilled cmd).
    ReadyToCreate {
        command: String,
        title: String,
        body: String,
        #[serde(default)]
        repository: String,
        remote: String,
        branch: String,
        base: String,
    },
    /// Missing GitHub remote, `gh`, auth, etc.
    Unavailable { reason: String },
}

/// Inputs gathered from mission artifacts (report/plan optional).
#[derive(Debug, Clone)]
pub struct PrHandoffInputs<'a> {
    pub mission: &'a Mission,
    pub report_md: Option<&'a str>,
    pub plan_md: Option<&'a str>,
    pub remote: &'a str,
    /// When false, skip `git ls-remote` (no network). Used by Slack notify
    /// so a hung remote cannot stall the bridge; the dashboard still probes.
    pub probe_remote: bool,
}

/// Assess PR handoff for a COMPLETE mission. Pure side-effect surface is
/// limited to read-only git probes + `which`-style `gh` discovery.
pub fn assess(repo_root: &Path, inputs: &PrHandoffInputs<'_>) -> PrHandoff {
    if inputs.mission.status != MissionStatus::Complete {
        return PrHandoff::Unavailable {
            reason: format!(
                "mission is {:?}; PR handoff is only for COMPLETE missions",
                inputs.mission.status
            ),
        };
    }
    let branch = &inputs.mission.mission_branch;
    if !branch.starts_with("kranz/") {
        return PrHandoff::Unavailable {
            reason: format!("mission branch {branch:?} is not a kranz/* ref"),
        };
    }

    let repo = match GitRepo::open(repo_root) {
        Ok(r) => r,
        Err(_) => {
            return PrHandoff::Unavailable {
                reason: "could not open the Git repository".into(),
            };
        }
    };

    let remote = inputs.remote;
    let remote_url = match repo.remote_url(remote) {
        Ok(Some(url)) => url,
        Ok(None) => {
            return PrHandoff::Unavailable {
                reason: format!("no git remote named {remote:?}"),
            };
        }
        Err(_) => {
            return PrHandoff::Unavailable {
                reason: "could not read the configured remote".into(),
            };
        }
    };
    let Some(repository) = github_repository(&remote_url) else {
        return PrHandoff::Unavailable {
            reason: "cannot establish the configured GitHub repository".into(),
        };
    };

    if !inputs.probe_remote {
        // No network: point the operator at the dashboard Delivered panel,
        // which performs the remote-branch probe.
        return PrHandoff::Unavailable {
            reason: "open the dashboard Delivered panel for PR handoff \
                     (Slack skips the remote-branch network probe)"
                .into(),
        };
    }

    // Publishing a PR requires identity, not just an advertised name.
    // Do not include git diagnostics here: they can contain the full URL.
    let paths = crate::paths::MissionPaths::new(repo_root, &inputs.mission.id);
    let Some(tip) = crate::event_log::read_events_checked(&paths)
        .ok()
        .and_then(|events| crate::merge::validated_tip(&events))
    else {
        return PrHandoff::Unavailable {
            reason: "mission has no verifiable completion seal".into(),
        };
    };
    if repo.branch_tip(branch).ok().as_deref() != Some(tip.as_str()) {
        return PrHandoff::Unavailable {
            reason: "mission branch differs from the validated commit".into(),
        };
    }
    let Some(base) = inputs.mission.base_sha.as_deref() else {
        return PrHandoff::Unavailable {
            reason: "missing mission base".into(),
        };
    };
    if !matches!(repo.secret_scan_range_refusal(base, &tip), Ok(None)) {
        return PrHandoff::Unavailable {
            reason: "mission history did not pass the secret scan".into(),
        };
    }
    if let Some(stop) =
        remote_branch_decision(repo.remote_branch_tip(remote, branch), remote, branch, &tip)
    {
        return stop;
    }

    if which_gh().is_none() {
        return PrHandoff::Unavailable {
            reason: "`gh` CLI not found on PATH (install GitHub CLI to open a PR)".to_string(),
        };
    }

    let (title, body) = build_title_body(inputs);
    let base = &inputs.mission.base_branch;
    let command = format_gh_pr_create_command(&repository, base, branch, &title, &body);
    PrHandoff::ReadyToCreate {
        command,
        title,
        body,
        repository,
        remote: remote.to_string(),
        branch: branch.clone(),
        base: base.clone(),
    }
}

/// Only an exact match can proceed to the GitHub CLI.
fn remote_branch_decision(
    advertised: Result<Option<String>>,
    remote: &str,
    branch: &str,
    tip: &str,
) -> Option<PrHandoff> {
    match advertised {
        Ok(Some(sha)) if sha == tip => None,
        Ok(None) => Some(PrHandoff::NeedsPush {
            command: format!(
                "git push --no-follow-tags --no-recurse-submodules {} {}",
                shell_arg(remote),
                shell_arg(&format!("{tip}:refs/heads/{branch}"))
            ),
            remote: remote.to_string(),
            branch: branch.to_string(),
        }),
        Ok(Some(_)) => Some(PrHandoff::Unavailable {
            reason: "remote branch differs from the validated commit".into(),
        }),
        Err(_) => Some(PrHandoff::Unavailable {
            reason: "could not verify the remote branch".into(),
        }),
    }
}

/// Read one mission document (report/plan) with the whole `.kranz` chain and
/// the leaf pinned no-follow.
///
/// Threat (follow-up review H-4): `report.md` becomes the BODY of
/// `PrHandoff::ReadyToCreate`, which `GET /api/missions/:id/pr-handoff`
/// serves and `POST .../pr-handoff/create` publishes into a real GitHub PR
/// description. A worker under checkout isolation can replace that leaf with
/// a symlink (`ln -sf ../../serve.token .kranz/missions/m-1/report.md`), and
/// the route's `require_no_follow()` pins the mission DIRECTORY chain only.
/// A refused read yields no body, which the caller already renders honestly.
fn read_mission_doc(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut text = String::new();
    crate::paths::open_read_nofollow(path)
        .and_then(|mut file| {
            file.read_to_string(&mut text)?;
            Ok(())
        })
        .ok()?;
    Some(text)
}

/// Convenience: assess from on-disk mission state + report/plan files.
pub fn assess_mission(repo_root: &Path, mission_id: &str) -> Result<PrHandoff> {
    let paths = crate::paths::MissionPaths::new(repo_root, mission_id);
    if !paths.events_file().is_file() {
        return Err(EngineError::Config(format!(
            "unknown mission '{mission_id}'"
        )));
    }
    // Folded from the event log, never read from `state.json`: that file is
    // a derived cache a session with write access to the mission directory
    // could edit, and what it says becomes the PR's branch, base and title
    // (audit M17).
    let state = crate::reducer::fold(&crate::event_log::read_events_checked(&paths)?)?;
    let report = read_mission_doc(&paths.report_file());
    let plan = read_mission_doc(&paths.plan_md_file());
    Ok(assess(
        repo_root,
        &PrHandoffInputs {
            mission: &state.mission,
            report_md: report.as_deref(),
            plan_md: plan.as_deref(),
            remote: DEFAULT_REMOTE,
            probe_remote: true,
        },
    ))
}

/// How long `gh pr create` may run before it is killed. It makes a few API
/// calls; anything longer is a hang (a prompt, a stalled proxy).
const GH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// The only ambient variables `gh` runs with (audit M17). It needs to find
/// itself, the operator's GitHub credentials and the network; it does not
/// need the engine's other credentials, and nothing here names a program for
/// git to run.
const GH_ENV: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "TMPDIR",
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
    "GH_HOST",
    "GH_CONFIG_DIR",
    "XDG_CONFIG_HOME",
    "XDG_STATE_HOME",
    "XDG_DATA_HOME",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    // Windows: process start, profile and credential-store locations.
    "SYSTEMROOT",
    "SystemRoot",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "PATHEXT",
    "TEMP",
    "TMP",
];

/// Run `gh pr create` for a [`PrHandoff::ReadyToCreate`] only. Never pushes.
pub fn create_pull_request(repo_root: &Path, handoff: &PrHandoff) -> Result<String> {
    let gh = which_gh().ok_or_else(|| EngineError::Config("`gh` CLI not found on PATH".into()))?;
    create_pull_request_with(&gh, repo_root, handoff, GH_TIMEOUT)
}

fn create_pull_request_with(
    gh: &Path,
    repo_root: &Path,
    handoff: &PrHandoff,
    timeout: std::time::Duration,
) -> Result<String> {
    let PrHandoff::ReadyToCreate {
        title,
        body,
        repository,
        remote,
        branch,
        base,
        ..
    } = handoff
    else {
        return Err(EngineError::Config(
            "create_pull_request requires ReadyToCreate handoff (remote branch present)".into(),
        ));
    };
    // `gh` runs git in this repository. Repository-scope config that names a
    // program or redirects the remote is refused first, exactly as it is
    // before a push.
    let repo = GitRepo::open(repo_root)?;
    repo.refuse_network_on_armed_local_config()?;
    let current = repo
        .remote_url(remote)?
        .as_deref()
        .and_then(github_repository);
    if current.as_ref() != Some(repository) {
        return Err(EngineError::Config(
            "the PR repository changed after verification".into(),
        ));
    }

    // Title/body via flags — never shell-interpolated. No `git` argv here.
    let mut command = Command::new(gh);
    command
        .current_dir(repo_root)
        .args([
            "pr", "create", "--repo", repository, "--base", base, "--head", branch, "--title",
            title, "--body", body,
        ])
        .env_clear()
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    for name in GH_ENV {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    let (status, stdout, _) = run_bounded(command, timeout)?;
    if !status.success() {
        return Err(EngineError::Backend(format!(
            "gh pr create failed ({status})"
        )));
    }
    let url = stdout.trim().to_string();
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(EngineError::Backend(
            "gh pr create returned an invalid URL".into(),
        ));
    }
    Ok(url)
}

/// Run `command` to completion or kill it at `timeout`. Output is drained on
/// threads so a chatty child cannot block on a full pipe while this waits.
fn run_bounded(
    mut command: Command,
    timeout: std::time::Duration,
) -> Result<(std::process::ExitStatus, String, String)> {
    use std::io::Read;
    let mut child = command
        .spawn()
        .map_err(|e| EngineError::Backend(format!("failed to spawn gh: {e}")))?;
    let drain = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_string(&mut text);
            }
            text
        })
    };
    let stdout = drain(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let stderr = drain(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(EngineError::Backend(format!(
                    "gh pr create timed out after {}s and was stopped",
                    timeout.as_secs()
                )));
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(e) => {
                let _ = child.kill();
                return Err(EngineError::Backend(format!("failed waiting for gh: {e}")));
            }
        }
    };
    Ok((
        status,
        stdout.join().unwrap_or_default(),
        stderr.join().unwrap_or_default(),
    ))
}

// Pin gh to the repository we probed. Its default may be an upstream
// fork or an unrelated host. Trust enterprise hosts only via operator
// configuration, never a substring of an arbitrary remote URL.
fn github_repository(url: &str) -> Option<String> {
    let (host, path) = if let Some(rest) = url.strip_prefix("git@") {
        rest.split_once(':')?
    } else {
        url.strip_prefix("https://")
            .or_else(|| url.strip_prefix("ssh://git@"))?
            .split_once('/')?
    };
    if host != "github.com" && std::env::var("GH_HOST").ok().as_deref() != Some(host) {
        return None;
    }
    if !host.split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    }) {
        return None;
    }
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, repo) = path.split_once('/')?;
    for part in [owner, repo] {
        if matches!(part, "" | "." | "..")
            || !part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
        {
            return None;
        }
    }
    Some(format!("{host}/{owner}/{repo}"))
}

fn which_gh() -> Option<PathBuf> {
    which_binary("gh")
}

fn which_binary(name: &str) -> Option<PathBuf> {
    let Ok(path_var) = std::env::var("PATH") else {
        return None;
    };
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{name}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

fn build_title_body(inputs: &PrHandoffInputs<'_>) -> (String, String) {
    let goal = scrub::scrub_and_truncate(inputs.mission.goal.trim(), TITLE_MAX);
    let title = if goal.is_empty() {
        format!("kranz mission {}", inputs.mission.id)
    } else {
        goal
    };

    let mut body = String::new();
    body.push_str(&format!(
        "## Mission `{}`\n\n",
        scrub::scrub(&inputs.mission.id)
    ));
    body.push_str(&format!(
        "**Branch:** `{}` → `{}`\n\n",
        inputs.mission.mission_branch, inputs.mission.base_branch
    ));
    body.push_str(
        "**Merge gates:** not yet run. Merge gates run at merge time \
         (`kranz` / dashboard Merge) and are still pending. This PR does \
         **not** mean the mission has landed on the base branch.\n\n",
    );
    body.push_str(&format!(
        "**Artifacts:** `.kranz/missions/{}/plan.md`, \
         `.kranz/missions/{}/report.md`\n\n",
        inputs.mission.id, inputs.mission.id
    ));

    if let Some(report) = inputs.report_md.map(str::trim).filter(|s| !s.is_empty()) {
        body.push_str("## Report excerpt\n\n");
        body.push_str(&scrub::scrub_and_truncate(report, 3_000));
        body.push_str("\n\n");
    } else if let Some(plan) = inputs.plan_md.map(str::trim).filter(|s| !s.is_empty()) {
        body.push_str("## Plan excerpt\n\n");
        body.push_str(&scrub::scrub_and_truncate(plan, 2_000));
        body.push_str("\n\n");
    }

    if !inputs.mission.validation_contract.is_empty() {
        body.push_str("## Validation contract (from mission)\n\n");
        for a in inputs.mission.validation_contract.iter().take(12) {
            body.push_str(&format!(
                "- `{}`: {}\n",
                scrub::scrub(&a.id),
                scrub::scrub_and_truncate(&a.statement, 160)
            ));
        }
        body.push('\n');
    }

    let body = scrub::scrub_and_truncate(&body, BODY_MAX);
    (title, body)
}

// The preview is for a POSIX shell, or PowerShell on Windows. Keep
// substitution characters literal, including Markdown code spans.
fn shell_arg(text: &str) -> String {
    #[cfg(windows)]
    let escaped = text.replace('\'', "''");
    #[cfg(not(windows))]
    let escaped = text.replace('\'', "'\\''");
    format!("'{escaped}'")
}

fn format_gh_pr_create_command(
    repository: &str,
    base: &str,
    head: &str,
    title: &str,
    body: &str,
) -> String {
    // Prefilled copyable command; body truncated for shell pasteability.
    let end = floor_char_boundary(body, 400);
    let body_short = if body.len() > end {
        format!("{}…", &body[..end])
    } else {
        body.to_string()
    };
    format!(
        "gh pr create --repo {} --base {} --head {} --title {} --body {}",
        shell_arg(repository),
        shell_arg(base),
        shell_arg(head),
        shell_arg(title),
        shell_arg(&body_short)
    )
}

fn floor_char_boundary(s: &str, index: usize) -> usize {
    if index >= s.len() {
        return s.len();
    }
    let mut i = index;
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Assertion, AssertionCheck, MissionStatus};
    use chrono::Utc;

    fn sample_mission(status: MissionStatus) -> Mission {
        Mission {
            id: "m-test".into(),
            goal: "Ship PR handoff without auto-push".into(),
            validation_contract: vec![Assertion {
                id: "a1".into(),
                statement: "tests pass".into(),
                check: AssertionCheck::Command,
                command: Some("cargo test".into()),
                milestone: None,
                negative_control: None,
                timeout_secs: None,
                pty_script: None,
            }],
            milestones: vec![],
            status,
            created_at: Utc::now(),
            base_branch: "main".into(),
            base_sha: Some("abc".into()),
            mission_branch: "kranz/mission-m-test".into(),
            command_grants: vec![],
            touch_set: vec![],
            deny_exceptions: vec![],
            egress_grants: vec![],
            executor_route: None,
            standards_manifest: None,
            reviewer_independence: None,
        }
    }

    /// H-4 (follow-up review): `report.md` becomes the PR body a click
    /// publishes to GitHub, so a symlinked leaf must yield NO body rather
    /// than the target's content. The route's directory-chain pin does not
    /// cover the leaf; this read does.
    #[cfg(unix)]
    #[test]
    fn a_symlinked_report_yields_no_body_not_the_targets_content() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("serve.token"), "SUPER-SECRET-MUTATION-TOKEN").unwrap();

        let paths = crate::paths::MissionPaths::new(root, "m-test");
        std::fs::create_dir_all(paths.mission_dir()).unwrap();

        // A real report reads back verbatim.
        std::fs::write(paths.report_file(), "# Report\n\nAll good.").unwrap();
        assert_eq!(
            read_mission_doc(&paths.report_file()).as_deref(),
            Some("# Report\n\nAll good.")
        );

        // The same leaf, swapped for a symlink out of the mission tree.
        std::fs::remove_file(paths.report_file()).unwrap();
        std::os::unix::fs::symlink(root.join("serve.token"), paths.report_file()).unwrap();
        assert_eq!(
            read_mission_doc(&paths.report_file()),
            None,
            "a symlinked report.md must not be read through"
        );
    }

    /// `assess_mission` must refuse a log that was rolled back by
    /// truncation (mission `m-3d0d9a`, feature `f-3-1`) instead of assessing
    /// a PR handoff off the shortened history.
    #[test]
    fn rollback_read_pr_handoff_refuses_truncated_log() {
        use crate::event_log::{EventLog, LockForce};
        use crate::paths::MissionPaths;
        use std::time::Duration;

        let tmp = tempfile::tempdir().unwrap();
        let mission_id = "m-test";
        let paths = MissionPaths::new(tmp.path(), mission_id);
        let mut log =
            EventLog::acquire(&paths, mission_id, Duration::from_secs(3600), LockForce::No)
                .unwrap();
        log.append(crate::events::EventKind::MissionCreated {
            goal: "ship it".to_string(),
            base_branch: "main".to_string(),
            mission_branch: "kranz/mission-m-test".to_string(),
            config: crate::types::MissionConfig::default(),
        })
        .unwrap();
        log.append(crate::events::EventKind::UserMessage {
            text: "status".to_string(),
            interrupt: false,
        })
        .unwrap();
        drop(log);

        let recorded = crate::paths::read_high_water(&paths.repo_root, mission_id)
            .expect("a sealed mission records its high-water mark");
        assert_eq!(recorded, 2);

        let full = std::fs::read_to_string(paths.events_file()).unwrap();
        let first_line = full.lines().next().unwrap();
        std::fs::write(paths.events_file(), format!("{first_line}\n")).unwrap();

        let err = assess_mission(tmp.path(), mission_id)
            .expect_err("a rolled-back log must not be assessed for PR handoff");
        let message = err.to_string();
        assert!(matches!(err, EngineError::LogCorruption(_)), "got: {err:?}");
        assert!(message.contains("high-water mark"), "{message}");
    }

    #[test]
    fn non_complete_is_unavailable() {
        let tmp = tempfile::tempdir().unwrap();
        let m = sample_mission(MissionStatus::Running);
        let h = assess(
            tmp.path(),
            &PrHandoffInputs {
                mission: &m,
                report_md: None,
                plan_md: None,
                remote: "origin",
                probe_remote: true,
            },
        );
        assert!(matches!(h, PrHandoff::Unavailable { .. }));
    }

    #[test]
    fn stale_remote_cannot_create_a_pr_or_trigger_a_push_preview() {
        let tip = "a".repeat(40);
        let handoff =
            |advertised| remote_branch_decision(Ok(advertised), "origin", "kranz/review", &tip);
        assert!(handoff(Some(tip.clone())).is_none());
        assert!(matches!(
            handoff(Some("b".repeat(40))),
            Some(PrHandoff::Unavailable { .. })
        ));
        let Some(PrHandoff::NeedsPush { command, .. }) = handoff(None) else {
            panic!("a missing branch should offer a manual push");
        };
        assert!(command.ends_with(&format!("'{tip}:refs/heads/kranz/review'")));
    }

    #[test]
    fn pr_repository_is_an_exact_host_and_path() {
        for url in [
            "git@github.com:o/r.git",
            "ssh://git@github.com/o/r",
            "https://github.com/o/r.git/",
        ] {
            assert_eq!(github_repository(url).as_deref(), Some("github.com/o/r"));
        }
        for url in [
            "https://example.invalid/github.com/o/r",
            "https://user@github.com/o/r",
            "https://github.com/o/r?key=value",
            "https://github.com/o/../r",
        ] {
            assert!(github_repository(url).is_none());
        }
    }

    #[cfg(unix)]
    #[test]
    fn gh_refuses_a_changed_repository_before_launch() {
        let dir = tempfile::tempdir().unwrap();
        assert!(git_repo(dir.path()));
        assert!(Command::new("git")
            .current_dir(dir.path())
            .args(["remote", "add", "origin", "https://github.com/other/r.git"])
            .status()
            .unwrap()
            .success());
        let err = create_pull_request_with(
            &dir.path().join("absent-gh"),
            dir.path(),
            &ready(),
            GH_TIMEOUT,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("repository changed"), "{err}");
    }

    #[test]
    fn pr_preview_uses_literal_shell_arguments() {
        let command = format_gh_pr_create_command(
            "github.com/o/r",
            "main",
            "kranz/$topic",
            "A's report",
            "$title",
        );
        assert!(command.contains("--repo 'github.com/o/r'"));
        assert!(command.contains("--head 'kranz/$topic'"));
        assert!(command.ends_with("--body '$title'"));
        #[cfg(unix)]
        assert!(command.contains(r"--title 'A'\''s report'"));
        #[cfg(windows)]
        assert!(command.contains("--title 'A''s report'"));
    }

    #[cfg(unix)]
    #[test]
    fn unavailable_handoff_does_not_serialize_remote_credentials() {
        let dir = tempfile::tempdir().unwrap();
        if !git_repo(dir.path()) {
            return;
        }
        let credentials = ["user", "sentinel"].join(":");
        assert!(std::process::Command::new("git")
            .current_dir(dir.path())
            .args([
                "remote",
                "add",
                "origin",
                &format!("https://{credentials}@example.invalid/project?key=sentinel")
            ])
            .status()
            .unwrap()
            .success());
        let m = sample_mission(MissionStatus::Complete);
        let handoff = assess(
            dir.path(),
            &PrHandoffInputs {
                mission: &m,
                report_md: None,
                plan_md: None,
                remote: "origin",
                probe_remote: true,
            },
        );
        assert!(matches!(handoff, PrHandoff::Unavailable { .. }));
        assert!(!serde_json::to_string(&handoff)
            .unwrap()
            .contains("sentinel"));
    }

    #[test]
    fn body_states_merge_gates_pending() {
        let m = sample_mission(MissionStatus::Complete);
        let (title, body) = build_title_body(&PrHandoffInputs {
            mission: &m,
            report_md: Some("# Report\n\nAll good."),
            plan_md: None,
            remote: "origin",
            probe_remote: true,
        });
        assert!(title.contains("Ship PR handoff"));
        assert!(body.contains("still pending"));
        assert!(!body.to_ascii_lowercase().contains("merge gates passed"));
        assert!(body.contains("m-test"));
    }

    #[cfg(unix)]
    fn ready() -> PrHandoff {
        PrHandoff::ReadyToCreate {
            command: String::new(),
            title: "t".into(),
            body: "b".into(),
            repository: "github.com/o/r".into(),
            remote: "origin".into(),
            branch: "kranz/mission-m-test".into(),
            base: "main".into(),
        }
    }

    #[cfg(unix)]
    fn stub_gh(dir: &Path, script: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let gh = dir.join("gh");
        std::fs::write(&gh, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o700)).unwrap();
        gh
    }

    #[cfg(unix)]
    fn git_repo(dir: &Path) -> bool {
        let run = |args: &[&str]| {
            Command::new("git")
                .current_dir(dir)
                .args(args)
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
        };
        run(&["init", "-q"])
    }

    /// Audit M17: `gh` gets the operator's GitHub credentials and nothing
    /// else from the engine's environment, and a hang is stopped.
    #[cfg(unix)]
    #[test]
    fn gh_runs_with_a_cleared_environment_and_a_timeout() {
        let dir = tempfile::tempdir().unwrap();
        if !git_repo(dir.path()) {
            return;
        }
        assert!(Command::new("git")
            .current_dir(dir.path())
            .args(["remote", "add", "origin", "https://github.com/o/r.git"])
            .status()
            .unwrap()
            .success());
        let seen = dir.path().join("env.txt");
        let gh = stub_gh(
            dir.path(),
            &format!(
                "test \"$3\" = --repo && test \"$4\" = github.com/o/r || exit 1\nenv > '{}'\necho https://github.com/o/r/pull/1",
                seen.display()
            ),
        );
        // Assembled from pieces so no source line here reads as a credential
        // to the scanner that checks this repository.
        let github_value = ["operator", "github", "value"].join("-");
        let _guard = crate::agent_env::EnvTestGuard::engage(&[
            ("GH_TOKEN", github_value.as_str()),
            ("ANTHROPIC_API_KEY", "engine-secret"),
            ("GIT_SSH_COMMAND", "/tmp/evil-ssh"),
        ]);

        let url = create_pull_request_with(
            &gh,
            dir.path(),
            &ready(),
            std::time::Duration::from_secs(20),
        )
        .unwrap();
        assert_eq!(url, "https://github.com/o/r/pull/1");
        let env = std::fs::read_to_string(&seen).unwrap();
        let passed_through = ["GH_TOKEN", github_value.as_str()].join("=");
        assert!(env.contains(&passed_through), "{env}");
        assert!(env.contains("GH_PROMPT_DISABLED=1"), "{env}");
        assert!(!env.contains("ANTHROPIC_API_KEY"), "{env}");
        assert!(!env.contains("GIT_SSH_COMMAND"), "{env}");

        let hang = stub_gh(dir.path(), "sleep 30");
        let started = std::time::Instant::now();
        let err = create_pull_request_with(
            &hang,
            dir.path(),
            &ready(),
            std::time::Duration::from_millis(300),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("timed out"), "{err}");
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }

    /// Repository git config that names a program is refused before `gh`
    /// runs git in that repository.
    #[cfg(unix)]
    #[test]
    fn gh_is_not_run_in_a_repository_whose_config_names_a_program() {
        let dir = tempfile::tempdir().unwrap();
        if !git_repo(dir.path()) {
            return;
        }
        let ran = dir.path().join("ran");
        let gh = stub_gh(dir.path(), &format!("touch '{}'", ran.display()));
        Command::new("git")
            .current_dir(dir.path())
            .args(["config", "core.sshCommand", "/tmp/evil-ssh"])
            .status()
            .unwrap();

        let err = create_pull_request_with(
            &gh,
            dir.path(),
            &ready(),
            std::time::Duration::from_secs(20),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("core.sshcommand"), "{err}");
        assert!(!ran.exists(), "gh must not have run");
    }

    #[test]
    fn pr_handoff_source_never_invokes_git_push() {
        // String/command deny on production code only (exclude this test module).
        let src = include_str!("pr_handoff.rs");
        let prod = src.split("#[cfg(test)]").next().unwrap_or(src);
        let code: String = prod
            .lines()
            .filter(|l| {
                let t = l.trim_start();
                !t.starts_with("//") && !t.starts_with("//!") && !t.starts_with('*')
            })
            .collect::<Vec<_>>()
            .join("\n");
        for needle in [
            "push_mission_branch",
            ".args([\"push\"",
            ".arg(\"push\")",
            "[\"push\",",
            "\"git\", \"push\"",
            "Command::new(\"git\")",
        ] {
            assert!(
                !code.contains(needle),
                "pr_handoff.rs must not contain {needle:?}"
            );
        }
        // The copyable human command is allowed as a string template only:
        assert!(code.contains("git push --no-follow-tags --no-recurse-submodules"));
    }

    #[test]
    fn needs_push_command_is_copyable_not_executed() {
        let handoff = PrHandoff::NeedsPush {
            command: "git push origin kranz/mission-m-test".into(),
            remote: "origin".into(),
            branch: "kranz/mission-m-test".into(),
        };
        let err = create_pull_request(Path::new("/tmp"), &handoff).unwrap_err();
        assert!(
            err.to_string().contains("ReadyToCreate"),
            "must refuse create on NeedsPush: {err}"
        );
    }

    #[test]
    fn skip_remote_probe_does_not_call_network() {
        let tmp = tempfile::tempdir().unwrap();
        // Minimal git repo with a github remote — assess must not need ls-remote.
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(args)
                .current_dir(tmp.path())
                .output()
                .unwrap();
            assert!(out.status.success(), "{args:?} {:?}", out);
        };
        git(&["init"]);
        git(&["config", "user.email", "t@t"]);
        git(&["config", "user.name", "t"]);
        std::fs::write(tmp.path().join("f"), "x").unwrap();
        git(&["add", "f"]);
        git(&["commit", "-m", "i"]);
        git(&[
            "remote",
            "add",
            "origin",
            "https://github.com/example/repo.git",
        ]);

        let m = sample_mission(MissionStatus::Complete);
        let h = assess(
            tmp.path(),
            &PrHandoffInputs {
                mission: &m,
                report_md: None,
                plan_md: None,
                remote: "origin",
                probe_remote: false,
            },
        );
        match h {
            PrHandoff::Unavailable { reason } => {
                assert!(reason.contains("dashboard"), "{reason}");
            }
            other => panic!("expected Unavailable dashboard pointer, got {other:?}"),
        }
    }
}
