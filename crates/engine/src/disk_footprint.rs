//! Time-bounded tree-size walk and floor decision (ticket `mission-build-footprint`).
//!
//! `disk_preflight` answers one question up front: is there enough space to
//! *start*. This module answers the question across the rest of a mission's
//! life: how big has the integration worktree's build output grown, and has
//! free space on its volume fallen below an operator floor. It reuses
//! `disk_preflight`'s no-follow cap_std technique but adds a wall-clock
//! deadline to the walk, since a milestone boundary cannot block forever on a
//! pathological tree.

use cap_fs_ext::DirExt as _;
use cap_std::ambient_authority;
use cap_std::fs::Dir;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

/// The result of a size walk. `complete == false` means `bytes` is a lower
/// bound: either the walk hit a deadline or entry-count limit, or it could
/// not open or list some directory it found (or the root exists but could
/// not be opened).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TreeSize {
    pub bytes: u64,
    pub complete: bool,
}

/// Bounds on a size walk: a wall-clock deadline and a cap on directory
/// entries visited, so a pathological tree cannot turn the check itself into
/// an unbounded operation.
#[derive(Debug, Clone, Copy)]
pub struct WalkLimits {
    pub deadline: Duration,
    pub max_entries: usize,
}

/// Limits for a walk run at a milestone boundary, in the critical path of
/// advancing a mission: bounded tightly enough not to stall progress.
pub const MILESTONE_WALK_LIMITS: WalkLimits = WalkLimits {
    deadline: Duration::from_secs(20),
    max_entries: 2_000_000,
};

/// Limits for a walk run during `kranz abandon` / `kranz clean`: an operator
/// is waiting synchronously, but cleanup can afford a little more time than a
/// milestone gate.
pub const CLEANUP_WALK_LIMITS: WalkLimits = WalkLimits {
    deadline: Duration::from_secs(30),
    max_entries: 2_000_000,
};

/// Sum the apparent size of regular files under `path`, never following
/// symlinks. Returns a lower bound with `complete == false` when the walk
/// hit the deadline or entry cap, or could not open or list some directory
/// it found along the way (or the root exists but could not be opened). A
/// missing root is `{ bytes: 0, complete: true }`: there is nothing to size,
/// and nothing was cut short.
pub fn measure_tree(path: &Path, limits: WalkLimits) -> TreeSize {
    measure_tree_counting(path, limits).0
}

/// Same as [`measure_tree`], but also reports the maximum number of open
/// directory handles held at once during the walk. Exists so tests can
/// assert handles are bounded by tree depth, not width.
fn measure_tree_counting(path: &Path, limits: WalkLimits) -> (TreeSize, usize) {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) => {
            return (
                TreeSize {
                    bytes: 0,
                    complete: err.kind() == io::ErrorKind::NotFound,
                },
                0,
            );
        }
    };
    if meta.is_file() {
        return (
            TreeSize {
                bytes: meta.len(),
                complete: true,
            },
            0,
        );
    }
    if !meta.is_dir() {
        // A symlink or special file at the root: counts as zero, same as any
        // symlink encountered during the walk.
        return (
            TreeSize {
                bytes: 0,
                complete: true,
            },
            0,
        );
    }
    count_walk_dir(path, limits)
}

/// One pending frame in the walk: an open directory capability plus the
/// names of its not-yet-visited child directories. A frame is pushed only
/// once its directory has been fully read (and its `ReadDir` dropped), and
/// popped (closing its handle) only once its pending list is empty, so the
/// number of frames alive at once is bounded by the current depth, not by
/// how many siblings any directory has.
struct Frame {
    dir: Dir,
    pending: Vec<OsString>,
}

/// Mutable state threaded through a walk: the running byte total, the
/// deadline/entry-cap bookkeeping, and whether anything has been skipped or
/// cut short so far.
struct WalkState {
    start: Instant,
    limits: WalkLimits,
    total: u64,
    visited: usize,
    complete: bool,
}

impl WalkState {
    /// Read `dir`'s entries to completion: sum regular file sizes into
    /// `total` and collect child directory names to return, checking the
    /// deadline per directory and every 1024 entries, and the entry cap on
    /// every entry. Returns `None` when the walk must stop now (deadline or
    /// entry cap), having already marked `complete = false`.
    ///
    /// `strict_open` governs whether a failed `dir.entries()` call marks the
    /// walk incomplete even on `NotFound`: true for the root (which the
    /// caller already confirmed exists), false for a child directory (which
    /// may have legitimately vanished mid-walk).
    fn read_entries(&mut self, dir: &Dir, strict_open: bool) -> Option<Vec<OsString>> {
        if self.start.elapsed() >= self.limits.deadline {
            self.complete = false;
            return None;
        }
        let entries = match dir.entries() {
            Ok(entries) => entries,
            Err(err) => {
                if strict_open || err.kind() != io::ErrorKind::NotFound {
                    self.complete = false;
                }
                return Some(Vec::new());
            }
        };
        let mut subdirs = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    self.complete = false;
                    continue;
                }
            };
            self.visited = self.visited.saturating_add(1);
            if self.visited > self.limits.max_entries {
                self.complete = false;
                return None;
            }
            if self.visited.is_multiple_of(1024) && self.start.elapsed() >= self.limits.deadline {
                self.complete = false;
                return None;
            }
            let name = entry.file_name();
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(err) => {
                    if err.kind() != io::ErrorKind::NotFound {
                        self.complete = false;
                    }
                    continue;
                }
            };
            if file_type.is_dir() {
                subdirs.push(name);
            } else if file_type.is_file() {
                // Re-check the entry no-follow before using its size, so an
                // entry swapped after `file_type` is skipped, not followed.
                match dir.symlink_metadata(&name) {
                    Ok(meta) => {
                        if meta.file_type().is_file() {
                            self.total = self.total.saturating_add(meta.len());
                        }
                    }
                    Err(err) => {
                        if err.kind() != io::ErrorKind::NotFound {
                            self.complete = false;
                        }
                    }
                }
            }
        }
        Some(subdirs)
    }
}

fn count_walk_dir(path: &Path, limits: WalkLimits) -> (TreeSize, usize) {
    let (Some(name), Some(parent)) = (path.file_name(), path.parent()) else {
        // A path with no file name (e.g. `..`) or no parent (e.g. `/`) can't
        // be opened relative to a retained parent capability; report it
        // incomplete rather than walking nothing and calling that complete.
        return (
            TreeSize {
                bytes: 0,
                complete: false,
            },
            0,
        );
    };
    // Pin the parent and open the target leaf no-follow, then open every
    // descendant relative to retained directory capabilities, so a symlink
    // anywhere in the tree is never traversed or priced as its target.
    let parent_for_open = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let parent_dir = match Dir::open_ambient_dir(parent_for_open, ambient_authority()) {
        Ok(dir) => dir,
        Err(err) => {
            return (
                TreeSize {
                    bytes: 0,
                    complete: err.kind() == io::ErrorKind::NotFound,
                },
                0,
            );
        }
    };
    let root = match parent_dir.open_dir_nofollow(name) {
        Ok(dir) => dir,
        Err(err) => {
            return (
                TreeSize {
                    bytes: 0,
                    complete: err.kind() == io::ErrorKind::NotFound,
                },
                0,
            );
        }
    };
    // Handles alive at once are bounded by depth, not width: the parent
    // capability is only needed to open the root, so drop it immediately
    // rather than holding it for the whole walk.
    drop(parent_dir);

    let mut state = WalkState {
        start: Instant::now(),
        limits,
        total: 0,
        visited: 0,
        complete: true,
    };

    let root_subdirs = match state.read_entries(&root, true) {
        Some(subdirs) => subdirs,
        None => {
            return (
                TreeSize {
                    bytes: state.total,
                    complete: false,
                },
                1,
            );
        }
    };

    let mut stack = vec![Frame {
        dir: root,
        pending: root_subdirs,
    }];
    let mut max_open = stack.len();

    while let Some(frame) = stack.last_mut() {
        let Some(name) = frame.pending.pop() else {
            stack.pop();
            continue;
        };
        let child = match frame.dir.open_dir_nofollow(&name) {
            Ok(dir) => dir,
            Err(err) => {
                if err.kind() != io::ErrorKind::NotFound {
                    state.complete = false;
                }
                continue;
            }
        };
        // `child` is open but not yet pushed onto `stack`, so it is an extra
        // handle beyond the current frames: count it here or the seam
        // undercounts the true peak.
        max_open = max_open.max(stack.len() + 1);
        match state.read_entries(&child, false) {
            Some(grandchildren) => {
                stack.push(Frame {
                    dir: child,
                    pending: grandchildren,
                });
                max_open = max_open.max(stack.len());
            }
            None => break,
        }
    }

    (
        TreeSize {
            bytes: state.total,
            complete: state.complete,
        },
        max_open,
    )
}

/// Default operator floor: 5 GiB of free space on the worktree's volume.
/// `config::load` applies it when no config layer set the key.
pub const DEFAULT_DISK_FLOOR_BYTES: u64 = 5 * 1024 * 1024 * 1024;

/// The floor that actually applies: the configured value, or 0 (disabled)
/// when none was configured. The default is not applied here, so a config
/// built in code, as most tests build theirs, never blocks on how full the
/// host's disk happens to be.
pub fn effective_floor(configured: Option<u64>) -> u64 {
    configured.unwrap_or(0)
}

/// Default margin above the disk floor at which the engine removes
/// configured build output: 15 GiB.
pub const DEFAULT_BUILD_OUTPUT_MARGIN_BYTES: u64 = 15 * 1024 * 1024 * 1024;

/// The margin that actually applies: the configured value, or
/// [`DEFAULT_BUILD_OUTPUT_MARGIN_BYTES`] when none was configured. The
/// feature itself is off unless `buildOutputDirs` is non-empty, so this
/// default never causes a removal on its own.
pub fn effective_build_output_margin(configured: Option<u64>) -> u64 {
    configured.unwrap_or(DEFAULT_BUILD_OUTPUT_MARGIN_BYTES)
}

/// The decision a floor check reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloorCheck {
    Clear,
    Below { free_bytes: u64, floor_bytes: u64 },
}

/// Compare measured free space against the floor. Only a positive floor with
/// measured (`Some`) free space strictly below it blocks; unmeasurable free
/// space is `Clear`, mirroring `disk_preflight`'s rule that a failed
/// measurement never fabricates a block.
pub fn check_floor(free: Option<u64>, floor_bytes: u64) -> FloorCheck {
    match free {
        Some(free_bytes) if floor_bytes > 0 && free_bytes < floor_bytes => FloorCheck::Below {
            free_bytes,
            floor_bytes,
        },
        _ => FloorCheck::Clear,
    }
}

/// Render a byte count with an adaptive binary unit plus the exact count,
/// e.g. `512.0 KiB (524288 bytes)`, `0 B (0 bytes)`.
pub fn render_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["KiB", "MiB", "GiB", "TiB", "PiB"];
    if bytes < 1024 {
        return format!("{bytes} B ({bytes} bytes)");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = UNITS[0];
    for candidate in &UNITS[1..] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = candidate;
    }
    format!("{value:.1} {unit} ({bytes} bytes)")
}

/// Render a [`TreeSize`], prefixed with `at least ` when the walk that
/// produced it did not complete.
pub fn render_size(size: TreeSize) -> String {
    let rendered = render_bytes(size.bytes);
    if size.complete {
        rendered
    } else {
        format!("at least {rendered}")
    }
}

/// The exact, existing operator surface named in [`floor_block_reason`]'s
/// remedy: the REST control route, which accepts an arbitrary
/// `config-change` patch (unlike the Slack/CLI `config role` surfaces, which
/// only reshape a role's model). Kept as one constant so the reason and its
/// test agree on the wording.
pub const DISK_FLOOR_OPERATOR_COMMAND: &str =
    "POST /api/missions/<id>/control with body {\"kind\":\"config-change\",\"patch\":\
     {\"diskFloorBytes\":<bytes>}}";

/// Build the `MilestoneBlocked` reason for a disk-floor block, shared by
/// both the milestone-start and validation-round call sites. Names the free
/// space, the floor, the worktree path and its exact byte size, a working
/// remedy (free space, or an operator command that lowers `diskFloorBytes`
/// on THIS running mission), and that editing the config file only affects
/// future missions.
pub fn floor_block_reason(
    milestone_id: &str,
    boundary: &str,
    path: &str,
    size: TreeSize,
    free_bytes: u64,
    floor_bytes: u64,
) -> String {
    format!(
        "disk floor reached at {milestone_id} {boundary}: {} free on the volume of {path}, \
         below the {} floor; the mission worktree {path} takes {}. Free disk space (for \
         example the build output under {path}), or have the operator lower this mission's \
         diskFloorBytes (0 disables) with `{DISK_FLOOR_OPERATOR_COMMAND}`, then resume. \
         Editing the config file only affects new missions, not this running one.",
        render_bytes(free_bytes),
        render_bytes(floor_bytes),
        render_size(size),
    )
}

/// Build the `orchestrator.decision` summary recorded at a milestone
/// boundary. The free-space and floor figures come BEFORE the (potentially
/// long) worktree path, so they survive `DECISION_SUMMARY_MAX` truncation.
/// The `disk footprint at {milestone_id} {boundary}:` prefix is matched by
/// existing mission tests and must not change.
pub fn footprint_summary(
    milestone_id: &str,
    boundary: &str,
    path: &str,
    size: TreeSize,
    free: Option<u64>,
    floor_bytes: u64,
) -> String {
    let free_display = free
        .map(render_bytes)
        .unwrap_or_else(|| "unknown".to_string());
    format!(
        "disk footprint at {milestone_id} {boundary}: worktree {}, {free_display} free on its \
         volume (floor {}); path {path}",
        render_size(size),
        render_bytes(floor_bytes),
    )
}

/// Decide, from the flushed event log, whether the latest block/unblock of
/// `milestone_id` is a still-standing disk-floor block. Mirrors
/// `workspace_gate::latest_block_is_gate_owned`'s reverse walk: the first
/// `MilestoneBlocked`/`MilestoneUnblocked` for this milestone decides,
/// earlier events are irrelevant. A block only counts when its typed
/// `block_context` is exactly `engine/Disk` — a `None` context (legacy) or
/// any other context is never matched by reason text, since the free-text
/// reason is unstable and this must never misclassify an old or differently
/// caused block as a disk-floor one.
pub(crate) fn latest_block_is_disk_floor(
    events: &[crate::events::Event],
    milestone_id: &str,
) -> bool {
    events.iter().rev().find_map(|event| match &event.kind {
        crate::events::EventKind::MilestoneBlocked {
            milestone_id: id,
            block_context,
            ..
        } if id == milestone_id => Some(
            *block_context
                == Some(crate::types::BlockContext::engine(
                    crate::types::BlockCause::Disk,
                )),
        ),
        crate::events::EventKind::MilestoneUnblocked {
            milestone_id: id, ..
        } if id == milestone_id => Some(false),
        _ => None,
    }) == Some(true)
}

/// Decision summary recorded when a disk-floor block clears on resume:
/// free space, re-measured, is now at or above the floor.
pub(crate) fn floor_cleared_summary(
    milestone_id: &str,
    free_bytes: Option<u64>,
    floor_bytes: u64,
) -> String {
    let free_display = free_bytes
        .map(render_bytes)
        .unwrap_or_else(|| "unknown".to_string());
    format!(
        "disk floor cleared at {milestone_id}: {free_display} free, at or above the {} floor; \
         resuming",
        render_bytes(floor_bytes),
    )
}

/// Decision summary recorded when a disk-floor block is re-measured on
/// resume but free space is still below the floor.
pub(crate) fn floor_still_below_summary(
    milestone_id: &str,
    free_bytes: Option<u64>,
    floor_bytes: u64,
) -> String {
    let free_display = free_bytes
        .map(render_bytes)
        .unwrap_or_else(|| "unknown".to_string());
    format!(
        "disk floor still reached at {milestone_id}: {free_display} free, below the {} floor; \
         staying blocked",
        render_bytes(floor_bytes),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_footprint_measure_sums_file_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("a").join("b");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(dir.path().join("top"), [0_u8; 10]).unwrap();
        std::fs::write(dir.path().join("a").join("mid"), [0_u8; 20]).unwrap();
        std::fs::write(nested.join("leaf"), [0_u8; 30]).unwrap();

        let size = measure_tree(dir.path(), MILESTONE_WALK_LIMITS);
        assert_eq!(
            size,
            TreeSize {
                bytes: 60,
                complete: true
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn disk_footprint_measure_never_follows_symlinks() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("real"), [0_u8; 5]).unwrap();
        std::fs::write(outside.path().join("large"), vec![0_u8; 1024 * 1024]).unwrap();
        symlink(outside.path(), dir.path().join("outside-link")).unwrap();

        let size = measure_tree(dir.path(), MILESTONE_WALK_LIMITS);
        assert_eq!(
            size,
            TreeSize {
                bytes: 5,
                complete: true
            }
        );
    }

    #[test]
    fn disk_footprint_measure_stops_at_the_entry_cap() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..10 {
            std::fs::write(dir.path().join(format!("f{i}")), [0_u8; 100]).unwrap();
        }
        let limits = WalkLimits {
            deadline: Duration::from_secs(20),
            max_entries: 3,
        };
        let size = measure_tree(dir.path(), limits);
        assert!(!size.complete);
        assert!(size.bytes <= 1000);
    }

    #[test]
    fn disk_footprint_measure_stops_at_the_deadline() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("f"), [0_u8; 100]).unwrap();
        let limits = WalkLimits {
            deadline: Duration::ZERO,
            max_entries: 2_000_000,
        };
        let size = measure_tree(dir.path(), limits);
        assert!(!size.complete);
    }

    #[test]
    fn disk_footprint_measure_a_single_file_and_a_missing_path() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("f");
        std::fs::write(&file, [0_u8; 42]).unwrap();
        assert_eq!(
            measure_tree(&file, MILESTONE_WALK_LIMITS),
            TreeSize {
                bytes: 42,
                complete: true
            }
        );

        let missing = dir.path().join("does-not-exist");
        assert_eq!(
            measure_tree(&missing, MILESTONE_WALK_LIMITS),
            TreeSize {
                bytes: 0,
                complete: true
            }
        );
    }

    #[test]
    fn disk_footprint_floor_blocks_only_below_a_positive_floor() {
        assert_eq!(
            check_floor(Some(100), 200),
            FloorCheck::Below {
                free_bytes: 100,
                floor_bytes: 200
            }
        );
        assert_eq!(check_floor(Some(200), 200), FloorCheck::Clear);
        assert_eq!(check_floor(Some(300), 200), FloorCheck::Clear);
        assert_eq!(check_floor(None, 200), FloorCheck::Clear);
        assert_eq!(check_floor(Some(0), 0), FloorCheck::Clear);

        assert_eq!(effective_floor(None), 0);
        assert_eq!(effective_floor(Some(123)), 123);
    }

    #[test]
    fn disk_footprint_render_size_names_exact_bytes_and_marks_partial() {
        assert_eq!(render_bytes(0), "0 B (0 bytes)");
        assert_eq!(render_bytes(524_288), "512.0 KiB (524288 bytes)");
        assert_eq!(render_bytes(49_606_787_072), "46.2 GiB (49606787072 bytes)");

        assert_eq!(
            render_size(TreeSize {
                bytes: 524_288,
                complete: true
            }),
            "512.0 KiB (524288 bytes)"
        );
        assert_eq!(
            render_size(TreeSize {
                bytes: 524_288,
                complete: false
            }),
            "at least 512.0 KiB (524288 bytes)"
        );
    }

    #[test]
    fn disk_footprint_block_reason_names_figures_path_and_remedy() {
        let path = format!("/tmp/{}", "a".repeat(120));
        let size = TreeSize {
            bytes: 12_345,
            complete: true,
        };
        let reason = floor_block_reason("ms-1", "start", &path, size, 1_000, 5_000_000_000);

        assert!(reason.contains(&path), "{reason}");
        assert!(reason.contains("(12345 bytes)"), "{reason}");
        assert!(reason.contains("(1000 bytes)"), "{reason}");
        assert!(reason.contains("(5000000000 bytes)"), "{reason}");
        assert!(reason.contains("floor"), "{reason}");
        assert!(reason.contains("diskFloorBytes"), "{reason}");
        assert!(reason.contains(DISK_FLOOR_OPERATOR_COMMAND), "{reason}");
        assert!(reason.contains("resume"), "{reason}");
    }

    #[test]
    fn disk_footprint_summary_keeps_figures_before_a_long_path() {
        let path = format!("/tmp/{}", "b".repeat(120));
        let size = TreeSize {
            bytes: 1_048_576,
            complete: true,
        };
        let summary =
            footprint_summary("ms-1", "start", &path, size, Some(2_000_000), 5_000_000_000);

        let head: String = summary.chars().take(200).collect();
        assert!(head.contains("(2000000 bytes)"), "{head}");
        assert!(head.contains("(5000000000 bytes)"), "{head}");
        assert!(
            summary.starts_with("disk footprint at ms-1 start:"),
            "{summary}"
        );
    }

    fn ev(seq: u64, kind: crate::events::EventKind) -> crate::events::Event {
        crate::events::Event {
            seq,
            ts: chrono::Utc::now(),
            mission_id: "m-test".to_string(),
            kind,
        }
    }

    fn blocked(
        seq: u64,
        milestone_id: &str,
        reason: &str,
        block_context: Option<crate::types::BlockContext>,
    ) -> crate::events::Event {
        ev(
            seq,
            crate::events::EventKind::MilestoneBlocked {
                block_context,
                milestone_id: milestone_id.to_string(),
                reason: reason.to_string(),
            },
        )
    }

    fn unblocked(seq: u64, milestone_id: &str) -> crate::events::Event {
        ev(
            seq,
            crate::events::EventKind::MilestoneUnblocked {
                block_context: Some(crate::types::BlockContext::engine(
                    crate::types::BlockCause::Disk,
                )),
                milestone_id: milestone_id.to_string(),
                reason: "disk floor cleared".to_string(),
                validator_guidance: None,
            },
        )
    }

    #[test]
    fn disk_floor_resume_latest_block_reads_the_typed_cause() {
        let disk_reason = "disk floor reached at ms-1 validation: fake";

        let events = vec![blocked(
            1,
            "ms-1",
            disk_reason,
            Some(crate::types::BlockContext::engine(
                crate::types::BlockCause::Disk,
            )),
        )];
        assert!(latest_block_is_disk_floor(&events, "ms-1"));

        let events = vec![blocked(1, "ms-1", disk_reason, None)];
        assert!(!latest_block_is_disk_floor(&events, "ms-1"));

        let events = vec![blocked(
            1,
            "ms-1",
            disk_reason,
            Some(crate::types::BlockContext::engine(
                crate::types::BlockCause::FixCycleCap,
            )),
        )];
        assert!(!latest_block_is_disk_floor(&events, "ms-1"));

        let events = vec![
            blocked(
                1,
                "ms-1",
                disk_reason,
                Some(crate::types::BlockContext::engine(
                    crate::types::BlockCause::Disk,
                )),
            ),
            unblocked(2, "ms-1"),
        ];
        assert!(!latest_block_is_disk_floor(&events, "ms-1"));

        let events = vec![blocked(
            1,
            "ms-2",
            disk_reason,
            Some(crate::types::BlockContext::engine(
                crate::types::BlockCause::Disk,
            )),
        )];
        assert!(!latest_block_is_disk_floor(&events, "ms-1"));
    }

    #[test]
    fn disk_walk_wide_tree_holds_handles_by_depth() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..300 {
            let child = dir.path().join(format!("d{i}")).join("leaf");
            std::fs::create_dir_all(&child).unwrap();
            std::fs::write(child.join("f"), [0_u8; 10]).unwrap();
        }

        let (size, max_open) = measure_tree_counting(dir.path(), MILESTONE_WALK_LIMITS);
        assert_eq!(
            size,
            TreeSize {
                bytes: 3000,
                complete: true,
            }
        );
        assert!(max_open <= 3, "max_open was {max_open}");
    }

    #[cfg(unix)]
    #[test]
    fn disk_walk_wide_tree_is_sized_in_full_under_a_low_fd_limit() {
        const ENV_VAR: &str = "KRANZ_DISK_WALK_FD_CHILD";

        if let Some(tree_path) = std::env::var_os(ENV_VAR) {
            // SAFETY: lower only the soft RLIMIT_NOFILE, keeping the hard
            // limit, in a re-exec'd single-threaded child process so this
            // never affects the shared, parallel test binary.
            unsafe {
                let mut limits = libc::rlimit {
                    rlim_cur: 0,
                    rlim_max: 0,
                };
                assert_eq!(libc::getrlimit(libc::RLIMIT_NOFILE, &mut limits), 0);
                limits.rlim_cur = 64;
                assert_eq!(libc::setrlimit(libc::RLIMIT_NOFILE, &limits), 0);
            }

            let size = measure_tree(Path::new(&tree_path), MILESTONE_WALK_LIMITS);
            assert_eq!(
                size,
                TreeSize {
                    bytes: 2000,
                    complete: true,
                }
            );
            return;
        }

        let dir = tempfile::tempdir().unwrap();
        for i in 0..200 {
            let child = dir.path().join(format!("d{i}"));
            std::fs::create_dir_all(&child).unwrap();
            std::fs::write(child.join("f"), [0_u8; 10]).unwrap();
        }

        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .env(ENV_VAR, dir.path())
            .args([
                "disk_footprint::tests::disk_walk_wide_tree_is_sized_in_full_under_a_low_fd_limit",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .output()
            .unwrap();
        if !output.status.success() {
            eprintln!("stdout:\n{}", String::from_utf8_lossy(&output.stdout));
            eprintln!("stderr:\n{}", String::from_utf8_lossy(&output.stderr));
        }
        assert!(output.status.success());
    }

    #[cfg(unix)]
    #[test]
    fn disk_walk_unreadable_subdirectory_is_incomplete() {
        use std::os::unix::fs::PermissionsExt;

        if unsafe { libc::geteuid() } == 0 {
            eprintln!(
                "skipping disk_walk_unreadable_subdirectory_is_incomplete: running as root, \
                 which bypasses directory permissions"
            );
            return;
        }

        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("readable"), [0_u8; 10]).unwrap();
        let locked = dir.path().join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::write(locked.join("f"), [0_u8; 20]).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();

        struct RestorePerms(std::path::PathBuf);
        impl Drop for RestorePerms {
            fn drop(&mut self) {
                let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
            }
        }
        let _restore = RestorePerms(locked.clone());

        let size = measure_tree(dir.path(), MILESTONE_WALK_LIMITS);
        assert_eq!(
            size,
            TreeSize {
                bytes: 10,
                complete: false,
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn disk_walk_unreadable_existing_root_is_incomplete() {
        use std::os::unix::fs::PermissionsExt;

        if unsafe { libc::geteuid() } == 0 {
            eprintln!(
                "skipping disk_walk_unreadable_existing_root_is_incomplete: running as root, \
                 which bypasses directory permissions"
            );
            return;
        }

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        std::fs::create_dir(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o000)).unwrap();

        struct RestorePerms(std::path::PathBuf);
        impl Drop for RestorePerms {
            fn drop(&mut self) {
                let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
            }
        }
        let _restore = RestorePerms(root.clone());

        let size = measure_tree(&root, MILESTONE_WALK_LIMITS);
        assert_eq!(
            size,
            TreeSize {
                bytes: 0,
                complete: false,
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn disk_walk_unsearchable_parent_root_is_incomplete() {
        use std::os::unix::fs::PermissionsExt;

        if unsafe { libc::geteuid() } == 0 {
            eprintln!(
                "skipping disk_walk_unsearchable_parent_root_is_incomplete: running as root, \
                 which bypasses directory permissions"
            );
            return;
        }

        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("p");
        let root = p.join("root");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("f"), [0_u8; 10]).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o000)).unwrap();

        struct RestorePerms(std::path::PathBuf);
        impl Drop for RestorePerms {
            fn drop(&mut self) {
                let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
            }
        }
        let _restore = RestorePerms(p.clone());

        let size = measure_tree(&root, MILESTONE_WALK_LIMITS);
        assert_eq!(
            size,
            TreeSize {
                bytes: 0,
                complete: false,
            }
        );
    }

    #[test]
    fn disk_walk_filesystem_root_is_incomplete_without_walking() {
        let size = measure_tree(Path::new("/"), MILESTONE_WALK_LIMITS);
        assert_eq!(
            size,
            TreeSize {
                bytes: 0,
                complete: false,
            }
        );
    }

    #[test]
    fn disk_walk_missing_root_is_zero_and_complete() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("does-not-exist");
        assert_eq!(
            measure_tree(&missing, MILESTONE_WALK_LIMITS),
            TreeSize {
                bytes: 0,
                complete: true,
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn disk_walk_symlink_to_large_directory_is_not_followed() {
        use std::os::unix::fs::symlink;

        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("large"), vec![0_u8; 1024 * 1024]).unwrap();

        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("a").join("b");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("small"), [0_u8; 5]).unwrap();
        symlink(outside.path(), nested.join("outside-link")).unwrap();

        let size = measure_tree(dir.path(), MILESTONE_WALK_LIMITS);
        assert_eq!(
            size,
            TreeSize {
                bytes: 5,
                complete: true,
            }
        );

        let link = dir.path().join("root-link");
        symlink(outside.path(), &link).unwrap();
        let size = measure_tree(&link, MILESTONE_WALK_LIMITS);
        assert_eq!(
            size,
            TreeSize {
                bytes: 0,
                complete: true,
            }
        );
    }
}
