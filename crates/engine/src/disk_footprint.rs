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
use std::path::Path;
use std::time::{Duration, Instant};

/// The result of a size walk. `complete == false` means the walk stopped at
/// a limit before finishing, so `bytes` is a lower bound, not an exact size.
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
/// symlinks. Returns a lower bound with `complete == false` when the
/// deadline or entry cap is hit before the walk finishes.
pub fn measure_tree(path: &Path, limits: WalkLimits) -> TreeSize {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return TreeSize {
            bytes: 0,
            complete: true,
        };
    };
    if meta.is_file() {
        return TreeSize {
            bytes: meta.len(),
            complete: true,
        };
    }
    if !meta.is_dir() {
        // A symlink or special file at the root: counts as zero, same as any
        // symlink encountered during the walk.
        return TreeSize {
            bytes: 0,
            complete: true,
        };
    }
    walk_dir(path, limits)
}

fn walk_dir(path: &Path, limits: WalkLimits) -> TreeSize {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return TreeSize {
            bytes: 0,
            complete: true,
        };
    };
    // Pin the parent and open the target leaf no-follow, then open every
    // descendant relative to retained directory capabilities, so a symlink
    // anywhere in the tree is never traversed or priced as its target.
    let Ok(parent_dir) = Dir::open_ambient_dir(parent, ambient_authority()) else {
        return TreeSize {
            bytes: 0,
            complete: true,
        };
    };
    let Ok(root) = parent_dir.open_dir_nofollow(name) else {
        return TreeSize {
            bytes: 0,
            complete: true,
        };
    };

    let start = Instant::now();
    let mut total = 0u64;
    let mut visited = 0usize;
    let mut stack = vec![root];
    while let Some(d) = stack.pop() {
        if start.elapsed() >= limits.deadline {
            return TreeSize {
                bytes: total,
                complete: false,
            };
        }
        let Ok(entries) = d.entries() else {
            // Unreadable subdirectory: skipped, not an incomplete walk.
            continue;
        };
        for entry in entries.flatten() {
            visited = visited.saturating_add(1);
            if visited > limits.max_entries {
                return TreeSize {
                    bytes: total,
                    complete: false,
                };
            }
            if visited.is_multiple_of(1024) && start.elapsed() >= limits.deadline {
                return TreeSize {
                    bytes: total,
                    complete: false,
                };
            }
            let name = entry.file_name();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                if let Ok(child) = d.open_dir_nofollow(&name) {
                    stack.push(child);
                }
            } else if file_type.is_file() {
                // Re-check the entry no-follow before using its size, so an
                // entry swapped after `file_type` is skipped, not followed.
                if let Ok(meta) = d.symlink_metadata(&name) {
                    if meta.file_type().is_file() {
                        total = total.saturating_add(meta.len());
                    }
                }
            }
        }
    }
    TreeSize {
        bytes: total,
        complete: true,
    }
}

/// Default operator floor: 5 GiB of free space on the worktree's volume.
pub const DEFAULT_DISK_FLOOR_BYTES: u64 = 5 * 1024 * 1024 * 1024;

/// The floor that actually applies: the operator's configured value, or the
/// default when none was configured. `Some(0)` means "disabled" and is
/// returned as-is.
pub fn effective_floor(configured: Option<u64>) -> u64 {
    configured.unwrap_or(DEFAULT_DISK_FLOOR_BYTES)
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

        assert_eq!(effective_floor(None), DEFAULT_DISK_FLOOR_BYTES);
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
}
