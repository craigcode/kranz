//! Mission catalog + mission hygiene — extracted from `orchestrator.rs` in
//! the monolith split (pure code motion, no behavior change). The catalog
//! helpers edit `.kranz/missions/index.md` lines (prune, list ids, attach a
//! report link); the hygiene family (roadmap M2) retires missions
//! ([`abandon_mission`]) and classifies mission directories for `kranz clean`
//! ([`cleanable_class`]) — lifecycle helpers kept deliberately OUTSIDE the
//! run loop, touching neither orchestrator sessions nor worker turns.

use crate::disk_footprint::{render_size, TreeSize};
use crate::error::{EngineError, Result};
use crate::event_log::{EventLog, LockForce};
use crate::events::EventKind;
use crate::git_ops::IgnoredPolicy;
use crate::orchestrator::{canonical_root, MissionWorktreeCleanup};
use crate::paths::MissionPaths;
use crate::reducer;
use crate::types::MissionStatus;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Remove a single mission's line from the missions catalog (deletion
/// counterpart to [`crate::planning::upsert_mission_index`]), matched by
/// the same `[<id>](` marker. Every other line and the header stay
/// byte-for-byte; pruning an id with no line is a no-op (modulo
/// trailing-newline normalization, same as [`mark_mission_index_report`]).
pub fn prune_mission_index(existing: &str, mission_id: &str) -> String {
    if existing.trim().is_empty() {
        return existing.to_string();
    }
    let marker = format!("[{mission_id}](");
    let mut out = String::new();
    for l in existing.lines() {
        if l.contains(&marker) {
            continue;
        }
        out.push_str(l);
        out.push('\n');
    }
    out
}

/// Every mission id appearing as `[<id>](` in the catalog body, in file
/// order, de-duplicated. Tolerant of the trailing ` · [report](<id>/report.md)`
/// link: the FIRST bracket on a line (the plan.md link) is taken as the id.
///
/// The catalog is repo-controlled data that every consumer joins into
/// filesystem paths, so an id that is not path-safe (separators, `..`, drive
/// designators — see [`MissionPaths::is_safe_id`]) is rejected here, before
/// any filesystem access (P1 mission-path-no-follow).
pub fn mission_index_ids(existing: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for l in existing.lines() {
        if !l.contains("](") {
            continue;
        }
        let Some(start) = l.find('[') else {
            continue;
        };
        let rest = &l[start + 1..];
        let Some(end) = rest.find("](") else {
            continue;
        };
        let id = &rest[..end];
        if !MissionPaths::is_safe_id(id) {
            continue;
        }
        if !ids.iter().any(|existing_id: &String| existing_id == id) {
            ids.push(id.to_string());
        }
    }
    ids
}

/// Prune one mission's line from `<repo>/.kranz/missions/index.md` and
/// write the result back. A missing index file is a no-op — it is never
/// created here.
pub fn prune_mission_index_file(repo_root: &std::path::Path, mission_id: &str) {
    let index = MissionPaths::new(repo_root, "_")
        .missions_dir()
        .join("index.md");
    let Ok(existing) = std::fs::read_to_string(&index) else {
        return;
    };
    let updated = prune_mission_index(&existing, mission_id);
    let _ = std::fs::write(&index, updated);
}

/// Add a completion-report link to one mission's line in the missions
/// catalog, turning
/// `- <date> · [<id>](<id>/plan.md) — <goal>` into
/// `- <date> · [<id>](<id>/plan.md) — <goal> · [report](<id>/report.md)`.
///
/// Idempotent; every other line — and the line format itself — stays
/// untouched. When the mission has no line, the index comes back unchanged.
pub fn mark_mission_index_report(existing: &str, mission_id: &str) -> String {
    let marker = format!("[{mission_id}](");
    let link = format!("[report]({mission_id}/report.md)");
    let mut out = String::new();
    for l in existing.lines() {
        out.push_str(l);
        if l.contains(&marker) && !l.contains(&link) {
            out.push_str(" · ");
            out.push_str(&link);
        }
        out.push('\n');
    }
    out
}

// ---------------------------------------------------------------------------
// Mission hygiene (roadmap M2): abandon + clean classification
//
// These are lifecycle helpers kept deliberately OUTSIDE the run loop — they
// never touch the orchestrator session and only ever append the terminal
// `mission.abandoned` event or classify a directory for removal.
// ---------------------------------------------------------------------------

/// Retire a mission as [`MissionStatus::Abandoned`] — a terminal, operator-
/// initiated end-of-life that is *not* a failure (§ roadmap M2 "mission
/// hygiene"; the contract already defines the event + reducer mapping).
///
/// Acquires the single-writer lock via [`EventLog::acquire`], so a live engine
/// holding it surfaces as [`EngineError::LockHeld`] (the CLI then tells the
/// operator to stop the running mission; `--force-lock` steals only a lock
/// whose holder is not provably alive, `--dangerously-steal-live-lock` steals
/// even a live one). A mission that
/// is already terminal (Complete/Failed/Abandoned) is rejected with
/// [`EngineError::InvalidState`] — abandoning is only meaningful for live work.
/// On success one `mission.abandoned` event is appended, the state snapshot is
/// refreshed, the throttle-buffered log is flushed (the reconcile below
/// re-folds from disk and must see the terminal event), and the linked ticket
/// is reconciled exactly as the run/drain paths do — Abandoned maps to ticket
/// `failed`, so a direct abandon cannot leave the ticket stuck in `running`.
/// The reconcile is best-effort: a reconcile error is logged, never fails the
/// abandon. Last, while the lock is still held, the mission's worktrees are
/// removed where they hold nothing but committed files (see
/// [`crate::orchestrator::remove_clean_mission_worktrees`]); any other is
/// kept and logged with its path. This step is skipped when the lock was
/// taken over from an engine that had not released it, by force or because
/// its holder was found dead: a worker that engine started may still be
/// running in one of the worktrees. The returned value says what was done.
/// The lock is released on drop.
pub fn abandon_mission(
    repo_root: impl Into<PathBuf>,
    mission_id: &str,
    reason: &str,
    force: LockForce,
) -> Result<MissionWorktreeCleanup> {
    abandon_mission_with(repo_root, mission_id, reason, force, IgnoredPolicy::Keep)
}

/// [`abandon_mission`] generalized with an [`IgnoredPolicy`]: under
/// [`IgnoredPolicy::Remove`] a worktree whose only uncommitted content is
/// ignored files (passed with `--remove-ignored`) is removed instead of
/// kept. Everything else — the terminal-status check, the lock handling,
/// the ticket reconcile, the lock-takeover rule that skips cleanup entirely
/// — is identical under either policy.
pub fn abandon_mission_with(
    repo_root: impl Into<PathBuf>,
    mission_id: &str,
    reason: &str,
    force: LockForce,
    policy: IgnoredPolicy,
) -> Result<MissionWorktreeCleanup> {
    let repo_root = canonical_root(repo_root.into());
    let paths = MissionPaths::new(&repo_root, mission_id);

    // Do not decide terminal status from a pre-lock snapshot.
    let state = reducer::fold(&crate::event_log::read_events_checked(&paths)?)?;
    // Acquire the lock (LockHeld ⇒ a live engine owns this mission).
    let mut log = EventLog::acquire(
        &paths,
        mission_id,
        Duration::from_millis(state.config.event_stream_throttle_ms),
        force,
    )?;
    let state = reducer::fold(&crate::event_log::read_events_checked(&paths)?)?;
    if is_terminal_status(state.mission.status) {
        return Err(EngineError::InvalidState(format!(
            "mission '{mission_id}' is already terminal ({:?}); nothing to abandon",
            state.mission.status
        )));
    }

    let (event, audits) = log.append_with_redaction_audits(EventKind::MissionAbandoned {
        reason: reason.to_string(),
    })?;
    // Fold the new event plus any redaction audits on top of the state we
    // already have and snapshot, so state.json matches the log without a full
    // re-fold.
    let mut state = state;
    reducer::apply(&mut state, &event)?;
    for audit in &audits {
        reducer::apply(&mut state, audit)?;
    }
    reducer::write_snapshot(&state, &paths.state_file())?;
    // Flush before reconciling: appends are throttle-buffered, and the
    // reconcile re-folds the log FROM DISK — it must see MissionAbandoned.
    log.flush()?;
    // Reconcile the linked ticket exactly as the run/drain paths do
    // (Abandoned maps to ticket Failed): a direct abandon must not leave
    // the ticket stuck in `running` (observed on m-a5a8fd). Best-effort —
    // the abandon itself has already succeeded.
    if let Err(e) = crate::work::reconcile_ticket_for_mission(&repo_root, mission_id) {
        tracing::warn!(
            error = %e,
            mission_id,
            "abandon: failed to reconcile the linked ticket"
        );
    }
    // The mission is terminal and its lock is held, so no engine will start
    // work in its worktrees again. That says nothing about work already
    // started: if the lock had to be taken over, the engine that held it
    // crashed or is still running, and a worker of its may be in a worktree
    // right now. Only a lock created afresh shows the last engine shut down
    // in order, which ends its workers first.
    let cleanup = if log.replaced_an_existing_lock() {
        MissionWorktreeCleanup {
            not_attempted: Some(
                "the mission lock was taken over from an engine that had not released it, \
                 so a worker it started may still be using a worktree"
                    .to_string(),
            ),
            ..Default::default()
        }
    } else {
        crate::orchestrator::remove_mission_worktrees(&repo_root, mission_id, policy)
    };
    log_worktree_cleanup("abandon", mission_id, &cleanup);
    // `log` drops here: buffer flushed, lock released.
    Ok(cleanup)
}

/// Remove the worktrees of a terminal mission whose directory is about to be
/// deleted (`kranz clean` and the server's delete route), keeping any that
/// hold a file that is in no commit.
///
/// The mission directory is the only record that ties these worktrees to the
/// mission, so they are dealt with before it goes. Nothing is attempted
/// while a lock file is present: the caller has already refused a live
/// holder, so a lock file here was left by an engine that crashed, and a
/// worker that engine started may still be running in a worktree.
pub fn remove_worktrees_of_terminal_mission(
    repo_root: &Path,
    mission_id: &str,
) -> MissionWorktreeCleanup {
    remove_worktrees_of_terminal_mission_with(repo_root, mission_id, IgnoredPolicy::Keep)
}

/// [`remove_worktrees_of_terminal_mission`] generalized with an
/// [`IgnoredPolicy`]: under [`IgnoredPolicy::Remove`] a worktree whose only
/// uncommitted content is ignored files is removed instead of kept. The
/// lock-file 'not attempted' rule applies unchanged under either policy.
pub fn remove_worktrees_of_terminal_mission_with(
    repo_root: &Path,
    mission_id: &str,
    policy: IgnoredPolicy,
) -> MissionWorktreeCleanup {
    let paths = MissionPaths::new(repo_root, mission_id);
    let cleanup = if std::fs::symlink_metadata(paths.lock_file()).is_ok() {
        MissionWorktreeCleanup {
            not_attempted: Some(
                "a lock file left by an engine that did not shut down is present, so a \
                 worker it started may still be using a worktree"
                    .to_string(),
            ),
            ..Default::default()
        }
    } else {
        crate::orchestrator::remove_mission_worktrees(repo_root, mission_id, policy)
    };
    log_worktree_cleanup("delete", mission_id, &cleanup);
    cleanup
}

fn log_worktree_cleanup(action: &str, mission_id: &str, cleanup: &MissionWorktreeCleanup) {
    let removed_ignored: HashMap<&PathBuf, &TreeSize> = cleanup
        .removed_ignored
        .iter()
        .map(|(path, size)| (path, size))
        .collect();
    let kept_ignored: HashMap<&PathBuf, &TreeSize> = cleanup
        .kept_ignored
        .iter()
        .map(|(path, size)| (path, size))
        .collect();
    for path in &cleanup.removed {
        match removed_ignored.get(path) {
            Some(size) => tracing::info!(
                mission_id,
                action,
                path = %path.display(),
                discarded_ignored = %render_size(**size),
                "removed a mission worktree that held only committed and ignored files"
            ),
            None => tracing::info!(
                mission_id,
                action,
                path = %path.display(),
                "removed a mission worktree that held only committed files"
            ),
        }
    }
    for (path, reason) in &cleanup.kept {
        match kept_ignored.get(path) {
            Some(size) => tracing::warn!(
                mission_id,
                action,
                path = %path.display(),
                reason = %reason.trim(),
                ignored = %render_size(**size),
                "kept a mission worktree"
            ),
            None => tracing::warn!(
                mission_id,
                action,
                path = %path.display(),
                reason = %reason.trim(),
                "kept a mission worktree"
            ),
        }
    }
    if let Some(reason) = &cleanup.not_attempted {
        tracing::warn!(
            mission_id,
            action,
            reason = %reason,
            "left the mission's worktrees alone"
        );
    }
}

/// Terminal mission statuses (no further work will ever run against them).
pub fn is_terminal_status(status: MissionStatus) -> bool {
    matches!(
        status,
        MissionStatus::Complete | MissionStatus::Failed | MissionStatus::Abandoned
    )
}

/// How a mission directory classifies for `kranz clean`. The decision is a
/// pure function of the folded status and whether a `plan.json` exists, so it
/// is trivially testable in isolation from the filesystem walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanClass {
    /// Retire by default (`kranz clean`): the mission failed, was abandoned, or
    /// is an abandoned-in-planning husk (still Planning with no plan.json).
    Stale,
    /// Only removed with `--all`: a Complete mission whose branch/report may
    /// still be under review.
    CompleteKeepByDefault,
    /// Never cleaned: the mission is live (Planning-with-plan, Running, Paused,
    /// Blocked, Validating).
    Keep,
}

impl CleanClass {
    /// Whether this class is removed given the `--all` opt-in.
    pub fn is_cleaned(self, all: bool) -> bool {
        match self {
            CleanClass::Stale => true,
            CleanClass::CompleteKeepByDefault => all,
            CleanClass::Keep => false,
        }
    }
}

/// Classify a mission for cleaning from its folded `status` and whether a
/// `plan.json` is present. Liveness (a held lock) is handled separately by the
/// caller — a running mission is *never* cleaned regardless of this class.
pub fn cleanable_class(status: MissionStatus, has_plan: bool) -> CleanClass {
    match status {
        MissionStatus::Failed | MissionStatus::Abandoned => CleanClass::Stale,
        // An abandoned-in-planning husk: never approved a plan, so nothing on a
        // branch to lose.
        MissionStatus::Planning if !has_plan => CleanClass::Stale,
        MissionStatus::Complete => CleanClass::CompleteKeepByDefault,
        // Planning-with-plan, Running, Paused, Blocked, Validating: live work.
        _ => CleanClass::Keep,
    }
}

/// True when a mission's lock file records a holder that is still alive (a
/// running engine). Delegates to the event-log module's canonical probe
/// ([`crate::event_log::lock_holder_is_alive`]) — ONE source of truth for
/// lock-file format and liveness semantics. A missing lock is not live; a
/// present-but-unreadable/unparseable one is treated as live (conservative —
/// a false "alive" only spares a directory from cleaning, while a false
/// "dead" could delete a mission out from under a running engine); a
/// provably-dead holder (ESRCH, or a token-proven pid reuse) is not live.
/// Non-unix platforms cannot probe, so an existing lock reads as live.
pub fn mission_lock_is_live(paths: &MissionPaths) -> bool {
    crate::event_log::lock_holder_is_alive(&paths.lock_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mission_index_ids_rejects_ids_that_are_not_path_safe() {
        let index = "\
# Kranz missions

Approved plans, newest last.

- 2026-07-28 · [m-real](m-real/plan.md) — real
- 2026-07-28 · [../../../tmp/evil](../../../tmp/evil/plan.md) — traversal
- 2026-07-28 · [a/b](a/b/plan.md) — separator
- 2026-07-28 · [C:evil](C:evil/plan.md) — drive designator
- 2026-07-28 · [m-..](m-../plan.md) — dot-dot substring
";
        assert_eq!(mission_index_ids(index), vec!["m-real".to_string()]);
    }

    /// A direct `kranz abandon` must reconcile the linked ticket exactly as
    /// the run/drain paths do (Abandoned → ticket Failed) — a mission
    /// abandoned outside those paths must not leave the ticket stuck in
    /// `running` (observed live on m-a5a8fd).
    #[test]
    fn abandon_reconcile_marks_the_linked_ticket_failed() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path();
        crate::ticket::Ticket::scaffold(repo, "my-ticket", "fixture ticket", None, None).unwrap();
        crate::ticket::Ticket::record_mission(repo, "my-ticket", "m-ab").unwrap();
        crate::ticket::Ticket::write_state(
            repo,
            "my-ticket",
            crate::ticket::TicketState::Running,
            None,
        )
        .unwrap();
        let dir = repo.join(".kranz").join("missions").join("m-ab");
        std::fs::create_dir_all(&dir).unwrap();
        let event = crate::events::Event {
            seq: 1,
            ts: crate::timestamp::Timestamp::now(),
            mission_id: "m-ab".to_string(),
            kind: EventKind::MissionCreated {
                goal: "fixture mission".to_string(),
                base_branch: "main".to_string(),
                mission_branch: "kranz/mission-fixture".to_string(),
                config: crate::types::MissionConfig::default(),
            },
        };
        let mut lines = serde_json::to_string(&event).unwrap();
        lines.push('\n');
        std::fs::write(dir.join("events.jsonl"), lines).unwrap();

        abandon_mission(repo, "m-ab", "test abandon", LockForce::No).unwrap();

        assert_eq!(
            crate::ticket::Ticket::read_state(repo, "my-ticket"),
            crate::ticket::TicketState::Failed
        );
    }
}
