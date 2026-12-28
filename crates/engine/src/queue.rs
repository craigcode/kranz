//! Per-repo, priority-ordered execution queue (design: docs/backlog-and-slack.md §3).
//!
//! Approval enqueues a mission rather than starting it. Entries live as one
//! JSON file each under `.kranz/queue/`, named
//! `<priority>-<paddedSeq>-<missionId>.json` so plain lexicographic filename
//! order equals `(priority, insertion order)`. A monotonic counter file
//! (`.seq`) assigns the sequence number.
//!
//! Per-repo serialization is mandatory: missions share the working tree, so at
//! most one may run at a time in a repo. Queue dispatchers acquire a repo-wide
//! busy guard as part of claiming work, and [`is_repo_busy`] reports that guard
//! (falling back to legacy live `events.jsonl.lock` detection).

use crate::error::{EngineError, Result};
use crate::paths::{read_regular_file_under, MissionPaths};
use cap_std::fs::Dir;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

/// Width of the zero-padded sequence field in a queue filename. u64 max is 20
/// digits, so this keeps lexicographic order == numeric order for any seq.
const SEQ_WIDTH: usize = 20;

/// Durable producer binding written before an externally-owned queue entry
/// becomes visible. Unlike the queue entry itself, this survives any valid
/// dispatcher consuming the entry, so the producer can reconcile the
/// mission's terminal state afterward.
pub const ENQUEUE_SOURCE_FILE: &str = "enqueue-source.json";

/// Archived binding after the external producer has confirmed its return
/// transition. Kept beside the mission for audit, outside active scans.
pub const ENQUEUE_SOURCE_RETURNED_FILE: &str = "enqueue-source.returned.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueSource {
    pub schema_version: u8,
    pub mission_id: String,
    pub producer: String,
    pub external_ref: String,
    /// Receipt-local clock for recovering a crash between this atomic write
    /// and queue visibility. Never reuse an older external-system claim time
    /// for that decision: planning may legitimately take longer than its TTL.
    #[serde(default)]
    pub created_unix_secs: u64,
}

/// Persist an external producer binding atomically. Callers must do this
/// before [`enqueue`] so even a sibling dispatcher that claims immediately
/// cannot erase the only mission-to-producer join.
pub fn write_enqueue_source(
    repo_root: &Path,
    mission_id: &str,
    producer: &str,
    external_ref: &str,
) -> Result<EnqueueSource> {
    if !MissionPaths::is_safe_id(mission_id) {
        return Err(EngineError::Config(format!(
            "unsafe mission id for enqueue source: {mission_id:?}"
        )));
    }
    if producer.trim().is_empty() || external_ref.trim().is_empty() {
        return Err(EngineError::Config(
            "enqueue source producer and external ref must be non-empty".to_string(),
        ));
    }
    let source = EnqueueSource {
        schema_version: 1,
        mission_id: mission_id.to_string(),
        producer: producer.to_string(),
        external_ref: external_ref.to_string(),
        created_unix_secs: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    };
    let path = MissionPaths::new(repo_root, mission_id)
        .mission_dir()
        .join(ENQUEUE_SOURCE_FILE);
    crate::paths::write_mission_record(&path, serde_json::to_string_pretty(&source)?.as_bytes())?;
    Ok(source)
}

/// Read a live external producer binding. Malformed or absent files are not
/// ownership evidence and return `None`.
pub fn read_enqueue_source(repo_root: &Path, mission_id: &str) -> Option<EnqueueSource> {
    if !MissionPaths::is_safe_id(mission_id) {
        return None;
    }
    let path = MissionPaths::new(repo_root, mission_id)
        .mission_dir()
        .join(ENQUEUE_SOURCE_FILE);
    let file = crate::paths::open_read_nofollow(&path).ok()?;
    let text = crate::paths::read_regular_file_bounded(file, 64 * 1024).ok()?;
    serde_json::from_str::<EnqueueSource>(&text)
        .ok()
        .filter(|source| {
            source.schema_version == 1
                && source.mission_id == mission_id
                && !source.producer.trim().is_empty()
                && !source.external_ref.trim().is_empty()
        })
}

/// Roll back a source binding when the queue write itself fails. Once enqueue
/// succeeds, producer-owned code retires the binding only after its external
/// return is confirmed.
pub fn remove_enqueue_source(repo_root: &Path, mission_id: &str) {
    if !MissionPaths::is_safe_id(mission_id) {
        return;
    }
    if let Ok(dir) = MissionPaths::new(repo_root, mission_id).open_mission_dir_nofollow(false) {
        let _ = dir.remove_file(ENQUEUE_SOURCE_FILE);
    }
}

/// One queued mission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueEntry {
    pub mission_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ticket_slug: Option<String>,
    pub priority: u8,
    pub seq: u64,
}

impl QueueEntry {
    /// Filename encoding `(priority, seq)` into lexicographic order.
    fn file_name(&self) -> String {
        format!(
            "{:03}-{:0width$}-{}.json",
            self.priority,
            self.seq,
            self.mission_id,
            width = SEQ_WIDTH
        )
    }
}

/// The `.kranz/queue/` directory for a repo.
pub fn queue_dir(repo_root: &Path) -> PathBuf {
    repo_root.join(".kranz").join("queue")
}

const MAX_ENTRY_BYTES: u64 = 64 * 1024;
const MUTATION_LOCK: &str = ".mutate.lock";
const BUSY_LOCK: &str = ".repo.busy.lock";
const BUSY_MISSION: &str = ".repo.busy.mission";
const MERGE_LOCK: &str = ".repo.merge.lock";

fn create_lock(dir: &Dir, name: &str) -> std::io::Result<cap_std::fs::File> {
    let mut options = cap_std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    dir.open_with(name, &options)
}

/// Same-process serialization of queue mutations (Slack spawns concurrent
/// approval tasks in one process — review P1).
static LOCAL_MUTATION_LOCK: Mutex<()> = Mutex::new(());

/// Cross-process advisory lock: `.mutate.lock` created with `create_new`
/// (exclusive). Held across the read-seq/write-seq/write-entry critical
/// section so `kranz serve` and `kranz work` cannot interleave. A lock file
/// older than [`LOCK_STALE`] is treated as a crash leftover and stolen —
/// contention here is rare and short, so staleness is unambiguous at that
/// age. Dropped = deleted.
const LOCK_STALE: Duration = Duration::from_secs(10);

struct MutationLock<'a> {
    dir: &'a Dir,
    /// Written into the lock file at acquire; Drop deletes the file only if
    /// it still holds OUR token, so a holder whose lock was stale-stolen
    /// cannot delete the stealer's lock and cascade-break mutual exclusion.
    /// (The read-then-remove in Drop is itself a tiny TOCTOU window —
    /// microseconds against a 10s staleness horizon — accepted for an
    /// advisory lock on a low-contention queue.)
    token: String,
}

impl<'a> MutationLock<'a> {
    fn acquire(dir: &'a Dir) -> Result<Self> {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let token = format!(
                "{}.{}",
                std::process::id(),
                LOCK_TOKEN_SEQ.fetch_add(1, Ordering::Relaxed)
            );
            match create_lock(dir, MUTATION_LOCK) {
                Ok(mut f) => {
                    use std::io::Write as _;
                    let _ = f.write_all(token.as_bytes());
                    return Ok(MutationLock { dir, token });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let stale = dir
                        .symlink_metadata(MUTATION_LOCK)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.into_std().elapsed().ok())
                        .is_some_and(|age| age > LOCK_STALE);
                    if stale {
                        match dir.remove_file(MUTATION_LOCK) {
                            Ok(()) => {}
                            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                            Err(error) => return Err(error.into()),
                        }
                        continue;
                    }
                    if std::time::Instant::now() > deadline {
                        return Err(crate::error::EngineError::Io(std::io::Error::new(
                            std::io::ErrorKind::TimedOut,
                            "queue mutation lock busy",
                        )));
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
}

impl Drop for MutationLock<'_> {
    fn drop(&mut self) {
        let ours = read_regular_file_under(self.dir, Path::new(MUTATION_LOCK), 128)
            .map(|c| c == self.token)
            .unwrap_or(false);
        if ours {
            let _ = self.dir.remove_file(MUTATION_LOCK);
        }
    }
}

/// Uniquifies lock tokens within one process (pid alone is shared by all
/// tasks in the process).
static LOCK_TOKEN_SEQ: AtomicU64 = AtomicU64::new(0);

/// Reserve the next sequence number: read the counter file, increment, write
/// it back. Falls back to `max(existing entry seq) + 1` if the counter file is
/// missing or corrupt, so a wiped counter can never hand out a duplicate that
/// would reorder existing entries.
fn next_seq(dir: &Dir, entries: &[QueueEntry]) -> Result<u64> {
    let from_file = read_regular_file_under(dir, Path::new(".seq"), 128)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok());

    let next = match from_file {
        Some(current) => current.saturating_add(1),
        None => {
            let max_existing = entries.iter().map(|e| e.seq).max();
            max_existing.map(|m| m.saturating_add(1)).unwrap_or(0)
        }
    };

    crate::lessons::atomic_replace(dir, ".seq", next.to_string().as_bytes())?;
    Ok(next)
}

/// Enqueue a mission. The entry's `seq` is assigned here from the monotonic
/// counter (any incoming `seq` is overwritten). Write is atomic (temp + rename).
/// A no-op if the mission is already queued.
pub fn enqueue(repo_root: &Path, entry: QueueEntry) -> Result<QueueEntry> {
    if !MissionPaths::is_safe_id(&entry.mission_id) {
        return Err(EngineError::Config(format!(
            "unsafe mission id for queue entry: {:?}",
            entry.mission_id
        )));
    }
    let linked_slug = entry
        .ticket_slug
        .clone()
        .or_else(|| crate::ticket::Ticket::slug_for_mission(repo_root, &entry.mission_id));
    if let Some(slug) = linked_slug.as_deref() {
        crate::ticket::Ticket::check_linked_consent(repo_root, slug)?;
    }

    let dir = open_queue_dir(repo_root, true)?;

    // Serialize the dedupe-check + seq-reserve + entry-write critical section
    // against same-process tasks AND sibling processes (review P1).
    let _local = LOCAL_MUTATION_LOCK
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let _cross = MutationLock::acquire(&dir)?;
    let entries = list_in(&dir)?;
    if let Some(existing) = entries.iter().find(|e| e.mission_id == entry.mission_id) {
        return Ok(existing.clone());
    }

    let seq = next_seq(&dir, &entries)?;
    let entry = QueueEntry { seq, ..entry };
    let json = serde_json::to_string_pretty(&entry)?;
    crate::lessons::atomic_replace(&dir, &entry.file_name(), json.as_bytes())?;
    crate::queue_timing::record_enqueue(repo_root, &entry.mission_id);
    Ok(entry)
}

/// Read a queue file (or a claim) under its retained directory. Neither the
/// JSON nor a claim suffix may select another entry's rename destination.
fn read_entry(dir: &Dir, name: &str, original: &str) -> Result<QueueEntry> {
    let text = read_regular_file_under(dir, Path::new(name), MAX_ENTRY_BYTES)?;
    let entry: QueueEntry = serde_json::from_str(&text)?;
    if !MissionPaths::is_safe_id(&entry.mission_id)
        || entry
            .ticket_slug
            .as_deref()
            .is_some_and(|s| !crate::ticket::Ticket::valid_slug(s))
        || entry.file_name() != original
    {
        return Err(EngineError::InvalidState(
            "unsafe or mismatched queue entry".into(),
        ));
    }
    Ok(entry)
}

fn list_in(dir: &Dir) -> Result<Vec<QueueEntry>> {
    let mut out = Vec::new();
    for entry in dir.entries()? {
        let name = entry?.file_name();
        let Some(name) = name.to_str().filter(|n| n.ends_with(".json")) else {
            continue;
        };
        match read_entry(dir, name, name) {
            Ok(qe) => out.push(qe),
            Err(_) => tracing::warn!(?name, "skipping invalid or unreadable queue entry"),
        }
    }
    out.sort_by_key(|e| (e.priority, e.seq));
    Ok(out)
}

/// All queued entries, sorted by (priority, seq) in filename order.
pub fn list(repo_root: &Path) -> Vec<QueueEntry> {
    open_queue_dir(repo_root, false)
        .and_then(|dir| list_in(&dir))
        .unwrap_or_default()
}

/// The front of the queue (highest priority, then earliest insertion), if any.
pub fn peek(repo_root: &Path) -> Option<QueueEntry> {
    list(repo_root).into_iter().next()
}

/// Remove the entry for `mission_id`. Returns true if something was removed.
pub fn remove(repo_root: &Path, mission_id: &str) -> bool {
    let Ok(dir) = open_queue_dir(repo_root, false) else {
        return false;
    };
    let Ok(entries) = list_in(&dir) else {
        return false;
    };
    let mut removed = false;
    for entry in entries {
        if entry.mission_id == mission_id && dir.remove_file(entry.file_name()).is_ok() {
            removed = true;
        }
    }
    removed
}

/// Draft recovery needs positive evidence of absence. Include in-flight
/// claims, and fail if an entry cannot be inspected (including a concurrent
/// rename). The ordinary best-effort queue listing intentionally skips both.
pub(crate) fn has_queued_or_claimed_draft(
    repo_root: &Path,
    mission_id: &str,
    slug: &str,
) -> Result<bool> {
    let dir = match open_queue_dir(repo_root, false) {
        Ok(dir) => dir,
        Err(EngineError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(false);
        }
        Err(error) => return Err(error),
    };
    for entry in dir.entries()? {
        let name = entry?.file_name();
        let text = name.to_string_lossy();
        if !text.ends_with(".json") && !text.contains(".json.claimed.") {
            continue;
        }
        let entry: QueueEntry = serde_json::from_str(&read_regular_file_under(
            &dir,
            Path::new(&name),
            MAX_ENTRY_BYTES,
        )?)?;
        if entry.mission_id == mission_id || entry.ticket_slug.as_deref() == Some(slug) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether `mission_id` is currently queued.
pub fn contains(repo_root: &Path, mission_id: &str) -> bool {
    list(repo_root).iter().any(|e| e.mission_id == mission_id)
}

// ---------------------------------------------------------------------------
// Repo busy guard: one RUNNING mission per working tree
//
// This is the RUN lock. Merges take their own lock ([`acquire_repo_merge`])
// and exclude a run only when that run works in the primary checkout.
// ---------------------------------------------------------------------------

fn repo_busy_mission(dir: &Dir) -> Option<String> {
    read_regular_file_under(dir, Path::new(BUSY_MISSION), 1024)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| MissionPaths::is_safe_id(s))
}

fn lock_held_for_repo(repo_root: &Path) -> EngineError {
    let holder = is_repo_busy(repo_root).unwrap_or_else(|| "unknown".to_string());
    EngineError::LockHeld(format!("repo is busy with mission {holder}"))
}

#[derive(Debug)]
struct RepoBusyGuard {
    dir: Dir,
}

impl RepoBusyGuard {
    fn acquire(repo_root: &Path, mission_id: &str) -> Result<Self> {
        Self::acquire_allowing_own_legacy(repo_root, mission_id, false)
    }

    /// Acquire the repo-wide busy lock. When `allow_own_legacy` is true, a
    /// live `events.jsonl.lock` for *this* `mission_id` is ignored (hosted
    /// start already holds the single-writer lock); any other mission's
    /// legacy lock still conflicts. Queue claims keep `allow_own_legacy =
    /// false` so a live engine for the claimed id cannot be double-run.
    fn acquire_allowing_own_legacy(
        repo_root: &Path,
        mission_id: &str,
        allow_own_legacy: bool,
    ) -> Result<Self> {
        let dir = open_queue_dir(repo_root, true)?;
        let lock_path = queue_dir(repo_root).join(BUSY_LOCK);

        for _ in 0..16 {
            if let Some(holder) = legacy_mission_lock_busy(repo_root) {
                if !(allow_own_legacy && holder == mission_id) {
                    return Err(lock_held_for_repo(repo_root));
                }
            }

            match create_lock(&dir, BUSY_LOCK) {
                Ok(mut file) => {
                    use std::io::Write as _;
                    write!(file, "{}", crate::event_log::current_lock_holder_record())?;
                    file.sync_data()?;
                    if let Err(e) =
                        crate::lessons::atomic_replace(&dir, BUSY_MISSION, mission_id.as_bytes())
                    {
                        let _ = dir.remove_file(BUSY_LOCK);
                        return Err(e);
                    }
                    let guard = Self { dir };
                    // A merge advances the base branch in the primary
                    // checkout. A mission whose workers write in that same
                    // checkout must not start under it; one that works in
                    // its own worktree may. The run lock is taken BEFORE
                    // this look and the merge takes its lock before looking
                    // for a run, so at least one side always sees the other.
                    // Dropping `guard` on refusal releases the run lock.
                    if merge_in_progress(repo_root) && !works_in_own_worktree(repo_root, mission_id)
                    {
                        return Err(EngineError::LockHeld(
                            "a merge is in progress in this repository and this mission \
                             works in the primary checkout"
                                .to_string(),
                        ));
                    }
                    return Ok(guard);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if lock_pid_is_alive(&lock_path) {
                        return Err(lock_held_for_repo(repo_root));
                    }
                    let _ = dir.remove_file(BUSY_MISSION);
                    let _ = dir.remove_file(BUSY_LOCK);
                }
                Err(e) => return Err(e.into()),
            }
        }

        Err(EngineError::LockHeld(
            "repo busy lock changed too often to acquire safely".to_string(),
        ))
    }
}

impl Drop for RepoBusyGuard {
    fn drop(&mut self) {
        let _ = self.dir.remove_file(BUSY_MISSION);
        let _ = self.dir.remove_file(BUSY_LOCK);
    }
}

/// Public RAII hold on the repo-wide busy lock — same underlying guard the
/// queue claim path uses. Drop (or end of scope) releases the lock so a
/// sibling dispatcher or hosted start can proceed.
#[derive(Debug)]
pub struct RepoBusyHold {
    _inner: RepoBusyGuard,
}

/// Acquire the repo-wide busy lock for `mission_id`. Returns
/// [`EngineError::LockHeld`] when another live holder already owns it.
///
/// Unlike the queue claim path, this allows the caller to already hold
/// `events.jsonl.lock` for `mission_id` (hosted start: the planning engine
/// is about to become the run).
pub fn acquire_repo_busy(repo_root: &Path, mission_id: &str) -> Result<RepoBusyHold> {
    Ok(RepoBusyHold {
        _inner: RepoBusyGuard::acquire_allowing_own_legacy(repo_root, mission_id, true)?,
    })
}

// ---------------------------------------------------------------------------
// Merge lock: one merge at a time, independent of the run lock
// ---------------------------------------------------------------------------

fn merge_in_progress(repo_root: &Path) -> bool {
    let lock = queue_dir(repo_root).join(MERGE_LOCK);
    lock.exists() && lock_pid_is_alive(&lock)
}

/// Whether `mission_id`'s recorded config isolates its workers in a worktree,
/// read from its own event log. Unknown (no log, unreadable, unfoldable)
/// counts as "no": the caller then keeps runs and merges apart.
fn works_in_own_worktree(repo_root: &Path, mission_id: &str) -> bool {
    if !MissionPaths::is_safe_id(mission_id) {
        return false;
    }
    let paths = MissionPaths::new(repo_root, mission_id);
    crate::event_log::read_events_checked(&paths)
        .ok()
        .and_then(|events| crate::reducer::fold(&events).ok())
        .is_some_and(|state| state.config.isolation() == crate::types::WorkerIsolation::Worktree)
}

/// RAII hold on the repository's merge lock.
#[derive(Debug)]
pub struct RepoMergeHold {
    dir: Dir,
}

impl Drop for RepoMergeHold {
    fn drop(&mut self) {
        let _ = self.dir.remove_file(MERGE_LOCK);
    }
}

/// Take the merge lock for merging `mission_id`.
///
/// Merges serialize against each other always. They no longer serialize
/// against every run: a merge works in a detached scratch worktree on pinned
/// base and tip commits, so a mission running in its OWN worktree is not
/// disturbed by it and does not disturb it. Refused with
/// [`EngineError::LockHeld`] when another merge is live, or when a mission
/// is running that works in the primary checkout (`workerIsolation:
/// "checkout"`) or whose isolation cannot be read. A live log lock held for
/// `mission_id` itself is not a conflict, as with [`acquire_repo_busy`].
pub fn acquire_repo_merge(repo_root: &Path, mission_id: &str) -> Result<RepoMergeHold> {
    let dir = open_queue_dir(repo_root, true)?;
    let lock_path = queue_dir(repo_root).join(MERGE_LOCK);
    let mut hold = None;
    for _ in 0..16 {
        match create_lock(&dir, MERGE_LOCK) {
            Ok(mut file) => {
                use std::io::Write as _;
                write!(file, "{}", crate::event_log::current_lock_holder_record())?;
                file.sync_data()?;
                hold = Some(RepoMergeHold { dir });
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if lock_pid_is_alive(&lock_path) {
                    return Err(EngineError::LockHeld(
                        "another merge is in progress in this repository".to_string(),
                    ));
                }
                let _ = dir.remove_file(MERGE_LOCK);
            }
            Err(e) => return Err(e.into()),
        }
    }
    let Some(hold) = hold else {
        return Err(EngineError::LockHeld(
            "repo merge lock changed too often to acquire safely".to_string(),
        ));
    };
    // Looked at only once the merge lock is held (see the run side).
    if let Some(running) = is_repo_busy(repo_root) {
        if running != mission_id && !works_in_own_worktree(repo_root, &running) {
            return Err(EngineError::LockHeld(format!(
                "repo is busy with mission {running}, which works in the primary checkout"
            )));
        }
    }
    Ok(hold)
}

// ---------------------------------------------------------------------------
// Claims: crash-safe hand-off from queue to dispatcher (review P1)
// ---------------------------------------------------------------------------

/// A claimed queue entry: the entry file was atomically RENAMED to
/// `<name>.json.claimed.<pid>`, so no sibling dispatcher can double-run it,
/// and a crash before completion leaves a recoverable file instead of
/// dropped work. Call [`finish_claim`] when the mission reached a terminal
/// state (any outcome), or [`release_claim`] to put the entry back.
#[derive(Debug)]
pub struct Claim {
    pub entry: QueueEntry,
    dir: Dir,
    claimed_path: PathBuf,
    original_path: PathBuf,
    _repo_guard: Option<RepoBusyGuard>,
}

/// Result of atomically taking work with the repo-wide busy guard.
#[derive(Debug)]
pub enum ClaimFront {
    Empty,
    LostRace,
    Busy { mission_id: String },
    Claimed(Claim),
}

/// Atomically claim the front entry, if any. A lost rename race (a sibling
/// claimed first) retries with the next front.
pub fn claim_front(repo_root: &Path) -> Option<Claim> {
    let dir = open_queue_dir(repo_root, false).ok()?;
    // Bounded: a lost race retries, but a PERSISTENT rename failure
    // (read-only fs, permissions) must not spin forever.
    for _ in 0..16 {
        let entry = list_in(&dir).ok()?.into_iter().next()?;
        let original = entry.file_name();
        // The claim name carries the claimant's process IDENTITY TOKEN (the
        // event-log lock idiom) when the platform can compute one: after a
        // crash, a recycled pid then proves itself different from the
        // recorded claimant and the age backstop can fire (4th-pass review —
        // "alive pid stands the claim" alone stranded claims forever behind
        // unrelated long-lived processes). No token available: the legacy
        // pid-only name, which forgoes reuse detection exactly like the
        // legacy lock-file formats.
        let claimed = format!(
            "{original}.claimed.{}{}",
            std::process::id(),
            claim_identity_suffix()
        );
        match dir.rename(&original, &dir, &claimed) {
            Ok(()) => {
                // Re-read under the claimed name. If the entry changed during
                // the rename, do not dispatch a stale ticket/mission binding.
                if read_entry(&dir, &claimed, &original).ok().as_ref() != Some(&entry) {
                    tracing::warn!("queue entry changed during claim; leaving it for review");
                    continue;
                }
                return Some(Claim {
                    entry,
                    dir,
                    claimed_path: claimed.into(),
                    original_path: original.into(),
                    _repo_guard: None,
                });
            }
            Err(_) => {
                // Raced: the front changed under us. Re-peek; a missing queue
                // means nothing left to claim.
                continue;
            }
        }
    }
    tracing::warn!("claim_front: 16 consecutive claim failures; treating queue as unclaimable");
    None
}

/// Claim the front queue entry only if this repo is not already running a
/// mission. The queue claim and repo busy guard travel together in [`Claim`],
/// so the guard stays held until [`finish_claim`] or [`release_claim`] consumes
/// it after the injected mission runner returns.
pub fn claim_front_when_repo_free(repo_root: &Path) -> Result<ClaimFront> {
    let had_front = peek(repo_root).is_some();
    let Some(mut claim) = claim_front(repo_root) else {
        return Ok(if had_front {
            ClaimFront::LostRace
        } else {
            ClaimFront::Empty
        });
    };

    match RepoBusyGuard::acquire(repo_root, &claim.entry.mission_id) {
        Ok(guard) => {
            claim._repo_guard = Some(guard);
            Ok(ClaimFront::Claimed(claim))
        }
        Err(EngineError::LockHeld(_)) => {
            let mission_id = is_repo_busy(repo_root).unwrap_or_else(|| "unknown".to_string());
            release_claim(claim);
            Ok(ClaimFront::Busy { mission_id })
        }
        Err(e) => {
            release_claim(claim);
            Err(e)
        }
    }
}

/// The mission ran to a terminal state (any outcome): retire the claim.
pub fn finish_claim(mut claim: Claim) {
    let _ = claim.dir.remove_file(&claim.claimed_path);
    claim.disarm();
}

/// The mission could NOT be run (start failure, lock held, config error):
/// put the entry back so the work is not lost.
pub fn release_claim(mut claim: Claim) {
    if claim
        .dir
        .rename(&claim.claimed_path, &claim.dir, &claim.original_path)
        .is_err()
    {
        tracing::warn!(
            path = %claim.claimed_path.display(),
            "failed to release queue claim; entry remains claimed on disk"
        );
    }
    claim.disarm();
}

impl Claim {
    /// Mark the claim as consumed so [`Drop`] does not re-release it.
    /// The embedded [`RepoBusyGuard`] still drops normally.
    fn disarm(&mut self) {
        self.claimed_path = PathBuf::new();
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        // RAII safety net: an early `?` in drain_queue used to leak the
        // `.claimed.<pid>` rename + RepoBusyGuard. If the claimed file is
        // still present when Claim goes out of scope, put the entry back.
        if self.claimed_path.as_os_str().is_empty() {
            return;
        }
        if self.dir.symlink_metadata(&self.claimed_path).is_ok()
            && self
                .dir
                .rename(&self.claimed_path, &self.dir, &self.original_path)
                .is_err()
        {
            tracing::warn!(
                path = %self.claimed_path.display(),
                "Claim::drop failed to release queue claim"
            );
        }
    }
}

/// Liveness verdict for the pid recorded in a claim filename.
///
/// Same INVARIANT as the event-log lock probe: anything uncertain must never
/// report [`ClaimPidLiveness::Dead`] — a false "dead" requeues a mission a
/// live dispatcher is still running, executing it twice (review P2).
// Alive/Dead are constructed only by the unix probe arm; silence dead_code
// off-unix without masking it on unix (windows-latest clippy gates -D warnings).
#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClaimPidLiveness {
    /// `kill(pid, 0)` succeeded: the claiming process exists.
    Alive,
    /// `kill(pid, 0)` failed with ESRCH: no such process — positive proof.
    Dead,
    /// The probe cannot settle it on this platform/errno: the caller's age
    /// backstop breaks the tie.
    Unknown,
}

/// Probe the pid from a claim filename. unix: `kill(pid, 0)` == 0 → Alive;
/// ESRCH → Dead; EPERM → Unknown (a process exists but is owned by another
/// user — it cannot be our same-user dispatcher, yet its presence also means
/// the pid was recycled, so let the age backstop decide); any other errno →
/// Unknown. Non-positive pids → Unknown (never probe a process GROUP, and
/// `kill(0, 0)` would match our own). Non-unix: no probe is wired up for
/// claims (the event-log lock has its own windows probe), so every pid is
/// Unknown and recovery keeps the conservative age-only rule there.
fn probe_claim_pid(pid: i32) -> ClaimPidLiveness {
    if pid <= 0 {
        return ClaimPidLiveness::Unknown;
    }
    #[cfg(unix)]
    {
        if unsafe { libc::kill(pid, 0) } == 0 {
            return ClaimPidLiveness::Alive;
        }
        match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::ESRCH) => ClaimPidLiveness::Dead,
            _ => ClaimPidLiveness::Unknown,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        ClaimPidLiveness::Unknown
    }
}

/// The `.TOKENHASH` claim-name suffix for the current process (empty when
/// the platform cannot compute an identity token — the legacy pid-only
/// claim name, which forgoes reuse detection like the legacy lock formats).
fn claim_identity_suffix() -> String {
    crate::event_log::process_identity_token(std::process::id() as i32)
        .map(|token| format!(".{}", identity_token_hash(&token)))
        .unwrap_or_default()
}

/// A STABLE digest of the identity token (5th-pass review): the claim name
/// is persisted on disk and compared by a later — possibly upgraded —
/// binary, so the hash must be a stable format across rustc versions.
/// DefaultHasher's algorithm is explicitly not one. SHA-256 truncated to
/// 16 hex chars is (sha2 is already a dependency), and equality is all
/// that matters, matching the lock idiom's raw-equality compare.
fn identity_token_hash(token: &str) -> String {
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(token.as_bytes());
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// Recover claims left by dead dispatchers. A `*.claimed.<pid>[.<token>]`
/// file is renamed back to its entry name when its claimant is provably
/// gone — or, when liveness cannot be determined, when the file is over an
/// hour old (the pid-REUSE backstop).
///
/// A pid probed ALIVE keeps its claim only while it is provably the SAME
/// process that claimed: the claim name carries the claimant's identity
/// token (the event-log lock idiom), so a recycled pid — alive but a
/// different token — is NOT the claimant and the age backstop decides
/// (4th-pass review: "alive stands the claim" alone stranded claims forever
/// behind unrelated long-lived processes). Legacy tokenless claims keep the
/// pre-token rule (alive stands at any age): a false stand delays work, a
/// false requeue runs a mission twice.
pub fn recover_dead_claims(repo_root: &Path) -> usize {
    let Ok(dir) = open_queue_dir(repo_root, false) else {
        return 0;
    };
    let Ok(rd) = dir.entries() else {
        return 0;
    };
    let mut recovered = 0;
    for f in rd.flatten() {
        let name = f.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some((entry_name, claim_suffix)) = name.rsplit_once(".claimed.") else {
            continue;
        };
        if !entry_name.ends_with(".json") || read_entry(&dir, name, entry_name).is_err() {
            continue;
        }
        // Suffix shape: `<pid>` (legacy) or `<pid>.<token-hash>`.
        let (pid_str, recorded_token) = match claim_suffix.split_once('.') {
            Some((pid, token)) => (pid, Some(token.to_string())),
            None => (claim_suffix, None),
        };
        let aged_out = dir
            .symlink_metadata(name)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.into_std().elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(3600));
        let dead = match pid_str.parse::<i32>() {
            Ok(pid) => match probe_claim_pid(pid) {
                ClaimPidLiveness::Alive => match recorded_token {
                    // Alive AND provably the claimant: stands regardless of
                    // age (the reorder: age must never requeue a mission a
                    // live dispatcher is still running).
                    None => false,
                    Some(recorded) => match crate::event_log::process_identity_token(pid) {
                        // Alive but a DIFFERENT process than the claimant:
                        // the pid was recycled after a crash — the age
                        // backstop decides, or the claim strands forever
                        // behind an unrelated long-lived process.
                        Some(current) if identity_token_hash(&current) != recorded => aged_out,
                        // Token matches (provably the claimant), or the
                        // token is unprobeable right now: alive stands.
                        _ => false,
                    },
                },
                ClaimPidLiveness::Dead => true,
                // Ambiguous (unprobeable platform, EPERM, bad errno): age
                // breaks the tie, as the pid-reuse backstop.
                ClaimPidLiveness::Unknown => aged_out,
            },
            // A pid suffix that can't be parsed belongs to no probe-able
            // dispatcher: recover immediately rather than strand the entry
            // behind an unanswerable probe (existing rule, unchanged).
            Err(_) => true,
        };
        if dead && dir.rename(name, &dir, entry_name).is_ok() {
            recovered += 1;
        }
    }
    recovered
}

/// The mission id currently RUNNING in this repo, if any: detected by any
/// repo-wide busy guard, falling back to any legacy
/// `.kranz/missions/*/events.jsonl.lock` whose recorded pid is still alive.
pub fn is_repo_busy(repo_root: &Path) -> Option<String> {
    if let Ok(dir) = open_queue_dir(repo_root, false) {
        if dir.symlink_metadata(BUSY_LOCK).is_ok() {
            if lock_pid_is_alive(&queue_dir(repo_root).join(BUSY_LOCK)) {
                return repo_busy_mission(&dir).or_else(|| Some("unknown".to_string()));
            }
            let _ = dir.remove_file(BUSY_MISSION);
            let _ = dir.remove_file(BUSY_LOCK);
        }
    }
    legacy_mission_lock_busy(repo_root)
}

fn legacy_mission_lock_busy(repo_root: &Path) -> Option<String> {
    let missions = repo_root.join(".kranz").join("missions");
    let rd = std::fs::read_dir(&missions).ok()?;
    for entry in rd.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let lock = dir.join("events.jsonl.lock");
        if !lock.exists() {
            continue;
        }
        if lock_pid_is_alive(&lock) {
            if let Some(id) = dir.file_name().and_then(|n| n.to_str()) {
                return Some(id.to_string());
            }
        }
    }
    None
}

/// True when a lock file records a holder that is still alive.
///
/// Delegates to the event-log module's canonical probe
/// ([`crate::event_log::lock_holder_is_alive`]) — ONE source of truth for
/// lock-file format and liveness semantics, so the queue can never diverge
/// from what `EventLog::acquire` itself would decide. (A divergent local
/// parser once read the entire file as a single integer, so any multi-line
/// lock was "unparseable ⇒ busy" — a SIGKILL'd engine livelocked `kranz
/// work` forever.) Genuinely unparseable-but-present locks still read as
/// busy, conservatively: a false "busy" only delays a queued mission, while
/// a false "free" could run two missions on one working tree.
fn lock_pid_is_alive(lock_path: &Path) -> bool {
    crate::event_log::lock_holder_is_alive(lock_path)
}

fn open_queue_dir(repo_root: &Path, create: bool) -> Result<Dir> {
    let repo_root = if repo_root.as_os_str().is_empty() {
        Path::new(".")
    } else {
        repo_root
    };
    let repo = Dir::open_ambient_dir(repo_root, cap_std::ambient_authority())?;
    let kranz = crate::paths::open_real_subdir(&repo, ".kranz", &repo_root.join(".kranz"), create)?;
    crate::paths::open_real_subdir(&kranz, "queue", &queue_dir(repo_root), create)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(mission_id: &str) -> QueueEntry {
        QueueEntry {
            mission_id: mission_id.to_string(),
            ticket_slug: None,
            priority: 2,
            seq: 0,
        }
    }

    #[test]
    fn queue_skips_unsafe_mismatched_and_oversized_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path();
        let dir = queue_dir(repo);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, contents) in [
            ("m-unsafe", entry("../other")),
            ("m-wrong", entry("m-mismatch")),
            ("m..bad", entry("m..bad")),
            (
                "m-slug",
                QueueEntry {
                    ticket_slug: Some("../other".into()),
                    ..entry("m-slug")
                },
            ),
        ] {
            std::fs::write(
                dir.join(entry(name).file_name()),
                serde_json::to_vec(&contents).unwrap(),
            )
            .unwrap();
        }
        let large = entry("m-large");
        let mut body = serde_json::to_vec(&large).unwrap();
        body.resize(MAX_ENTRY_BYTES as usize + 1, b' ');
        std::fs::write(dir.join(large.file_name()), body).unwrap();
        // Neither an invalid entry nor its claimed form can hide a real job.
        std::fs::write(
            dir.join(format!(
                "{}.claimed.invalid",
                entry("m-claimed").file_name()
            )),
            serde_json::to_vec(&entry("m-wrong")).unwrap(),
        )
        .unwrap();
        assert_eq!(recover_dead_claims(repo), 0);
        assert!(!remove(repo, "m-mismatch"));
        let good = enqueue(repo, entry("m-good")).unwrap();
        assert_eq!(list(repo), std::slice::from_ref(&good));
        let claimed = claim_front(repo).unwrap();
        assert_eq!(claimed.entry, good);
        finish_claim(claimed);
        assert!(list(repo).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn queue_ignores_linked_entries_and_counter() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path();
        let dir = queue_dir(repo);
        let first = enqueue(repo, entry("m-first")).unwrap();
        let linked = entry("m-link");
        let outside = repo.join("elsewhere.json");
        std::fs::write(&outside, serde_json::to_vec(&linked).unwrap()).unwrap();
        symlink(&outside, dir.join(linked.file_name())).unwrap();
        std::fs::write(repo.join("counter"), b"55").unwrap();
        std::fs::remove_file(dir.join(".seq")).unwrap();
        symlink(repo.join("counter"), dir.join(".seq")).unwrap();
        assert!(!remove(repo, "m-link"));
        let second = enqueue(repo, entry("m-next")).unwrap();
        assert_eq!(second.seq, first.seq + 1);
        assert_eq!(std::fs::read(repo.join("counter")).unwrap(), b"55");
        assert_eq!(list(repo), [first, second]);
    }

    #[cfg(unix)]
    #[test]
    fn queue_claim_stays_in_its_pinned_directory_after_swap() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path();
        let queued = enqueue(repo, entry("m-pinned")).unwrap();
        let claim = claim_front(repo).unwrap();
        let original = repo.join("original");
        let replacement = repo.join("replacement");
        std::fs::create_dir(&replacement).unwrap();
        std::fs::rename(queue_dir(repo), &original).unwrap();
        symlink(&replacement, queue_dir(repo)).unwrap();
        let foreign = replacement.join(&claim.claimed_path);
        std::fs::write(&foreign, b"untouched").unwrap();
        release_claim(claim);
        assert_eq!(std::fs::read(&foreign).unwrap(), b"untouched");
        assert!(original.join(queued.file_name()).is_file());
        std::fs::write(
            replacement.join(queued.file_name()),
            serde_json::to_vec(&queued).unwrap(),
        )
        .unwrap();
        assert!(list(repo).is_empty());
        assert!(claim_front(repo).is_none());
        assert!(!remove(repo, &queued.mission_id));
        assert!(acquire_repo_busy(repo, "m-test").is_err());
        assert!(acquire_repo_merge(repo, "m-test").is_err());
        assert!(replacement.join(queued.file_name()).is_file());
    }

    #[test]
    fn enqueue_source_round_trips_and_rejects_mismatched_identity() {
        let tmp = tempfile::tempdir().unwrap();
        let source = write_enqueue_source(tmp.path(), "m-source", "gascity", "rig-1").unwrap();
        assert!(source.created_unix_secs > 0);
        assert_eq!(read_enqueue_source(tmp.path(), "m-source"), Some(source));

        let path = MissionPaths::new(tmp.path(), "m-source")
            .mission_dir()
            .join(ENQUEUE_SOURCE_FILE);
        std::fs::write(
            &path,
            r#"{"schemaVersion":1,"missionId":"m-other","producer":"gascity","externalRef":"rig-1"}"#,
        )
        .unwrap();
        assert!(read_enqueue_source(tmp.path(), "m-source").is_none());

        remove_enqueue_source(tmp.path(), "m-source");
        assert!(!path.exists());
    }

    #[test]
    fn claim_front_when_repo_free_holds_repo_busy_until_claim_finishes() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path();
        enqueue(repo, entry("m-1")).unwrap();
        enqueue(repo, entry("m-2")).unwrap();

        let first = match claim_front_when_repo_free(repo).unwrap() {
            ClaimFront::Claimed(claim) => claim,
            other => panic!("expected first claim, got {other:?}"),
        };
        assert_eq!(first.entry.mission_id, "m-1");
        assert_eq!(is_repo_busy(repo).as_deref(), Some("m-1"));

        match claim_front_when_repo_free(repo).unwrap() {
            ClaimFront::Busy { mission_id } => assert_eq!(mission_id, "m-1"),
            other => panic!("expected repo-busy result, got {other:?}"),
        }
        assert!(
            contains(repo, "m-2"),
            "busy loser releases the queue claim instead of dropping work"
        );

        finish_claim(first);
        assert_eq!(is_repo_busy(repo), None);

        let second = match claim_front_when_repo_free(repo).unwrap() {
            ClaimFront::Claimed(claim) => claim,
            other => panic!("expected second claim after guard drop, got {other:?}"),
        };
        assert_eq!(second.entry.mission_id, "m-2");
        finish_claim(second);
        assert!(list(repo).is_empty());
        assert_eq!(is_repo_busy(repo), None);
    }

    #[test]
    fn acquire_repo_busy_holds_until_drop_and_conflicts_with_second() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path();

        let hold = acquire_repo_busy(repo, "m-hosted").expect("first acquire");
        assert_eq!(is_repo_busy(repo).as_deref(), Some("m-hosted"));

        let err = acquire_repo_busy(repo, "m-other").expect_err("second must conflict");
        assert!(
            matches!(err, EngineError::LockHeld(_)),
            "expected LockHeld, got {err:?}"
        );

        drop(hold);
        assert_eq!(is_repo_busy(repo), None);
        let again = acquire_repo_busy(repo, "m-hosted").expect("re-acquire after drop");
        drop(again);
        assert_eq!(is_repo_busy(repo), None);
    }

    #[test]
    fn acquire_repo_busy_ignores_own_mission_events_lock() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path();
        let paths = crate::paths::MissionPaths::new(repo, "m-self");
        // Hold the single-writer lock the way a hosted planning engine would.
        let _log = crate::event_log::EventLog::acquire(
            &paths,
            "m-self",
            Duration::ZERO,
            crate::event_log::LockForce::No,
        )
        .expect("mission lock");

        let hold = acquire_repo_busy(repo, "m-self").expect("self legacy lock must not block");
        assert_eq!(is_repo_busy(repo).as_deref(), Some("m-self"));

        let err = acquire_repo_busy(repo, "m-other").expect_err("other must still conflict");
        assert!(matches!(err, EngineError::LockHeld(_)));
        drop(hold);
    }
}
