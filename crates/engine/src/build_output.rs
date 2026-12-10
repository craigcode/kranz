//! Symlink-safe, worktree-confined removal of operator-configured build
//! output (ticket `mission-build-output-bound`).
//!
//! This is a pure removal step: given a worktree root and the configured
//! relative directories, it measures and removes each one that is safe to
//! remove, and reports what it did. Wired into the orchestrator at two
//! milestone boundaries — `MissionEngine::begin_milestone`'s milestone-start
//! call and `MissionEngine::validation_round`'s top — both via
//! `MissionEngine::reclaim_build_output`, which calls `remove_build_output`
//! when the disk floor plus the configured build-output margin is close.
//!
//! Reuses `disk_footprint`'s no-follow cap_std technique (open the parent
//! ambient, then `open_dir_nofollow` each child) so a symlinked entry or a
//! symlinked parent component is detected and refused rather than followed,
//! and reuses `disk_footprint::measure_tree` to record the pre-removal size.

use crate::config::validate_build_output_dirs;
use crate::disk_footprint::{self, MILESTONE_WALK_LIMITS};
use crate::error::Result;
use cap_fs_ext::DirExt as _;
use cap_std::ambient_authority;
use cap_std::fs::Dir;
use std::path::Path;

/// One configured directory's removal outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildOutputRemoval {
    pub dir: String,
    pub outcome: RemovalOutcome,
}

/// What happened to a single configured `buildOutputDirs` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemovalOutcome {
    /// Removed. `bytes`/`complete` are the pre-removal size from
    /// [`disk_footprint::measure_tree`].
    Removed { bytes: u64, complete: bool },
    /// Nothing exists at that path.
    Absent,
    /// The entry itself, or a parent path component, is a symlink.
    SkippedSymlink,
    /// The entry exists but is not a directory.
    SkippedNotDirectory,
    /// Git tracks files under it; removing could delete mission work.
    SkippedTracked { tracked_files: usize },
    /// The tracked-file check itself returned an error, so whether it is
    /// safe to remove could not be answered; nothing is removed, and the
    /// error's `to_string()` is carried here so the decision can record why.
    TrackedCheckFailed(String),
    /// A path component (parent or final) exists on disk under a different
    /// spelling than the configured entry (case, Unicode normalization, or
    /// an 8.3 short name). Nothing is removed; the reason names the
    /// mismatched component.
    SkippedNameMismatch(String),
    /// The entry fails `buildOutputDirs` config validation.
    SkippedInvalid(String),
    /// An IO error occurred while removing.
    Failed(String),
}

/// Remove each entry of `dirs` under `worktree_root`, in order, reporting
/// what happened to each. `is_tracked` returns the number of git-tracked
/// files under a relative dir; an `Err` means the check could not answer,
/// so nothing is removed and the error is recorded as
/// [`RemovalOutcome::TrackedCheckFailed`] (fail closed). An empty `dirs`
/// touches nothing and returns an empty `Vec`.
pub fn remove_build_output(
    worktree_root: &Path,
    dirs: &[String],
    is_tracked: &dyn Fn(&str) -> Result<usize>,
) -> Vec<BuildOutputRemoval> {
    dirs.iter()
        .map(|dir| BuildOutputRemoval {
            dir: dir.clone(),
            outcome: remove_one(worktree_root, dir, is_tracked),
        })
        .collect()
}

fn remove_one(
    worktree_root: &Path,
    dir: &str,
    is_tracked: &dyn Fn(&str) -> Result<usize>,
) -> RemovalOutcome {
    if let Err(err) = validate_build_output_dirs(std::slice::from_ref(&dir.to_string())) {
        return RemovalOutcome::SkippedInvalid(err.to_string());
    }

    let root = match Dir::open_ambient_dir(worktree_root, ambient_authority()) {
        Ok(d) => d,
        Err(err) => return RemovalOutcome::Failed(err.to_string()),
    };

    let components: Vec<&str> = dir.split('/').collect();
    let (parents, &[final_name]) = components.split_at(components.len() - 1) else {
        return RemovalOutcome::SkippedInvalid(format!("{dir:?} has no final component"));
    };

    let mut current = root;
    for component in parents {
        match step_into(&current, component) {
            Ok(Some(next)) => current = next,
            Ok(None) => return RemovalOutcome::Absent,
            Err(outcome) => return outcome,
        }
    }

    let final_meta = match current.symlink_metadata(final_name) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return RemovalOutcome::Absent,
        Err(err) => return RemovalOutcome::Failed(err.to_string()),
    };
    if let Err(outcome) = check_exact_name(&current, final_name) {
        return outcome;
    }
    if final_meta.file_type().is_symlink() {
        return RemovalOutcome::SkippedSymlink;
    }
    if !final_meta.is_dir() {
        return RemovalOutcome::SkippedNotDirectory;
    }

    match is_tracked(dir) {
        Ok(0) => {}
        Ok(tracked_files) => return RemovalOutcome::SkippedTracked { tracked_files },
        Err(err) => return RemovalOutcome::TrackedCheckFailed(err.to_string()),
    }

    let size = disk_footprint::measure_tree(&worktree_root.join(dir), MILESTONE_WALK_LIMITS);
    match current.remove_dir_all(final_name) {
        Ok(()) => RemovalOutcome::Removed {
            bytes: size.bytes,
            complete: size.complete,
        },
        Err(err) => RemovalOutcome::Failed(err.to_string()),
    }
}

/// Open one non-final path component under `current`, no-follow. `Ok(None)`
/// means the component does not exist (the whole entry is `Absent`); the
/// `Err` variant carries the terminal outcome for a symlink or non-directory
/// component.
fn step_into(current: &Dir, component: &str) -> std::result::Result<Option<Dir>, RemovalOutcome> {
    match current.symlink_metadata(component) {
        Ok(meta) => {
            check_exact_name(current, component)?;
            if meta.file_type().is_symlink() {
                return Err(RemovalOutcome::SkippedSymlink);
            }
            if !meta.is_dir() {
                return Err(RemovalOutcome::SkippedNotDirectory);
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(RemovalOutcome::Failed(err.to_string())),
    }
    match current.open_dir_nofollow(component) {
        Ok(next) => Ok(Some(next)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(RemovalOutcome::SkippedSymlink),
    }
}

/// After `symlink_metadata` on `component` has already succeeded, refuse it
/// unless it is spelled exactly that way on disk.
fn check_exact_name(current: &Dir, component: &str) -> std::result::Result<(), RemovalOutcome> {
    match exact_name_present(current, component) {
        Ok(true) => Ok(()),
        Ok(false) => Err(RemovalOutcome::SkippedNameMismatch(format!(
            "entry component {component:?} is not spelled that way on disk"
        ))),
        Err(err) => Err(RemovalOutcome::Failed(err.to_string())),
    }
}

/// Whether `dir` contains an entry whose name matches `name` exactly, byte
/// for byte.
///
/// We refuse an entry whose on-disk spelling differs from the configured
/// entry rather than comparing case-insensitively only when the filesystem
/// happens to be case-insensitive. Case sensitivity is not a fixed property
/// we could detect once: it varies per volume (APFS can be configured either
/// way), and even per directory on some filesystems (NTFS supports
/// per-directory case sensitivity; ext4 has per-directory casefold). An exact
/// byte comparison needs none of that detection, and it also catches
/// mismatches a case-insensitive comparison would miss entirely, such as
/// differing Unicode normalization forms (APFS folds these) and Windows 8.3
/// short names (e.g. `TARGET~1`). The tracked-file guard's case-insensitive
/// literal count ([`git_tracked_file_count`]) separately covers the case
/// where the git index disagrees with the disk in case only.
fn exact_name_present(dir: &Dir, name: &str) -> std::io::Result<bool> {
    let target = std::ffi::OsStr::new(name);
    for entry in dir.entries()? {
        let entry = entry?;
        if entry.file_name() == target {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Count of git-tracked files under `rel_dir`, via [`crate::git_ops::GitRepo`].
pub fn git_tracked_file_count(repo: &crate::git_ops::GitRepo, rel_dir: &str) -> Result<usize> {
    repo.ls_files_tracked_count(rel_dir)
}

/// Render a decision-summary line per entry, e.g.
/// `target: removed 1.2 GiB (1288490188 bytes); build: skipped (tracked files)`.
pub fn render_removals(removals: &[BuildOutputRemoval]) -> String {
    removals
        .iter()
        .map(|r| {
            let detail = match &r.outcome {
                RemovalOutcome::Removed { bytes, complete } => {
                    let size = disk_footprint::render_size(disk_footprint::TreeSize {
                        bytes: *bytes,
                        complete: *complete,
                    });
                    format!("removed {size}")
                }
                RemovalOutcome::Absent => "skipped (absent)".to_string(),
                RemovalOutcome::SkippedSymlink => "skipped (symlink)".to_string(),
                RemovalOutcome::SkippedNotDirectory => "skipped (not a directory)".to_string(),
                RemovalOutcome::SkippedTracked { tracked_files } => {
                    format!("skipped (tracked files: {tracked_files})")
                }
                RemovalOutcome::TrackedCheckFailed(reason) => {
                    format!("skipped (tracked-file check failed: {reason})")
                }
                RemovalOutcome::SkippedNameMismatch(reason) => {
                    format!("skipped (name mismatch: {reason})")
                }
                RemovalOutcome::SkippedInvalid(reason) => format!("skipped (invalid: {reason})"),
                RemovalOutcome::Failed(reason) => format!("failed ({reason})"),
            };
            format!("{}: {detail}", r.dir)
        })
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Output};

    fn never_tracked(_: &str) -> Result<usize> {
        Ok(0)
    }

    #[test]
    fn build_output_removal_removes_a_configured_directory_and_reports_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let worktree = dir.path();
        std::fs::create_dir_all(worktree.join("target").join("nested")).unwrap();
        std::fs::write(worktree.join("target").join("top"), [0_u8; 10]).unwrap();
        std::fs::write(
            worktree.join("target").join("nested").join("leaf"),
            [0_u8; 20],
        )
        .unwrap();
        std::fs::create_dir_all(worktree.join("src")).unwrap();
        std::fs::write(worktree.join("src").join("main.rs"), b"fn main() {}").unwrap();

        let dirs = vec!["target".to_string()];
        let removals = remove_build_output(worktree, &dirs, &never_tracked);

        assert_eq!(removals.len(), 1);
        assert_eq!(removals[0].dir, "target");
        assert_eq!(
            removals[0].outcome,
            RemovalOutcome::Removed {
                bytes: 30,
                complete: true
            }
        );
        assert!(!worktree.join("target").exists());
        assert!(worktree.join("src").join("main.rs").exists());
    }

    #[test]
    fn build_output_removal_with_no_configured_dirs_removes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let worktree = dir.path();
        std::fs::create_dir_all(worktree.join("target")).unwrap();
        std::fs::write(worktree.join("target").join("x"), b"data").unwrap();
        std::fs::create_dir_all(worktree.join("src")).unwrap();
        std::fs::write(worktree.join("src").join("main.rs"), b"fn main() {}").unwrap();

        let removals = remove_build_output(worktree, &[], &never_tracked);

        assert!(removals.is_empty());
        assert!(worktree.join("target").join("x").exists());
        assert!(worktree.join("src").join("main.rs").exists());
    }

    #[cfg(unix)]
    #[test]
    fn build_output_removal_never_follows_a_symlinked_entry() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let worktree = dir.path();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("file"), b"secret").unwrap();
        symlink(outside.path(), worktree.join("target")).unwrap();

        let dirs = vec!["target".to_string()];
        let removals = remove_build_output(worktree, &dirs, &never_tracked);

        assert_eq!(removals[0].outcome, RemovalOutcome::SkippedSymlink);
        assert!(outside.path().join("file").exists());
        assert!(worktree.join("target").exists());
        assert!(std::fs::symlink_metadata(worktree.join("target"))
            .unwrap()
            .file_type()
            .is_symlink());
    }

    #[cfg(unix)]
    #[test]
    fn build_output_removal_never_follows_a_symlinked_parent() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let worktree = dir.path();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(outside.path().join("out")).unwrap();
        std::fs::write(outside.path().join("out").join("file"), b"secret").unwrap();
        symlink(outside.path(), worktree.join("build")).unwrap();

        let dirs = vec!["build/out".to_string()];
        let removals = remove_build_output(worktree, &dirs, &never_tracked);

        assert_eq!(removals[0].outcome, RemovalOutcome::SkippedSymlink);
        assert!(outside.path().join("out").join("file").exists());
    }

    #[cfg(unix)]
    #[test]
    fn build_output_removal_symlink_inside_does_not_reach_outside() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let worktree = dir.path();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("file"), b"secret").unwrap();
        std::fs::create_dir_all(worktree.join("target")).unwrap();
        std::fs::write(worktree.join("target").join("real"), [0_u8; 5]).unwrap();
        symlink(outside.path(), worktree.join("target").join("escape")).unwrap();

        let dirs = vec!["target".to_string()];
        let removals = remove_build_output(worktree, &dirs, &never_tracked);

        assert!(matches!(
            removals[0].outcome,
            RemovalOutcome::Removed { .. }
        ));
        assert!(!worktree.join("target").exists());
        assert!(outside.path().exists());
        assert!(outside.path().join("file").exists());
    }

    #[test]
    fn build_output_removal_skips_a_directory_with_tracked_files() {
        let dir = tempfile::tempdir().unwrap();
        let worktree = dir.path();
        std::fs::create_dir_all(worktree.join("target")).unwrap();
        std::fs::write(worktree.join("target").join("x"), b"data").unwrap();

        let dirs = vec!["target".to_string()];
        let removals = remove_build_output(worktree, &dirs, &|_| Ok(2));
        assert_eq!(
            removals[0].outcome,
            RemovalOutcome::SkippedTracked { tracked_files: 2 }
        );
        assert!(worktree.join("target").join("x").exists());

        let removals = remove_build_output(worktree, &dirs, &|_| {
            Err(crate::error::EngineError::Git("boom".to_string()))
        });
        assert!(matches!(
            removals[0].outcome,
            RemovalOutcome::TrackedCheckFailed(_)
        ));
        assert!(worktree.join("target").join("x").exists());
    }

    #[test]
    fn build_output_removal_refuses_invalid_entries() {
        let dir = tempfile::tempdir().unwrap();
        let worktree = dir.path();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("important"), b"keep").unwrap();

        let dirs = vec!["../outside".to_string(), "/abs".to_string()];
        let removals = remove_build_output(worktree, &dirs, &never_tracked);

        assert_eq!(removals.len(), 2);
        assert!(matches!(
            removals[0].outcome,
            RemovalOutcome::SkippedInvalid(_)
        ));
        assert!(matches!(
            removals[1].outcome,
            RemovalOutcome::SkippedInvalid(_)
        ));
        assert!(outside.path().join("important").exists());
    }

    #[test]
    fn build_output_entry_backslash_is_skipped_invalid_by_removal() {
        let dir = tempfile::tempdir().unwrap();
        let worktree = dir.path();
        std::fs::create_dir_all(worktree.join("a").join("b")).unwrap();
        std::fs::write(worktree.join("a").join("b").join("file"), b"data").unwrap();

        let dirs = vec!["a\\b".to_string()];
        let removals = remove_build_output(worktree, &dirs, &never_tracked);

        assert_eq!(removals.len(), 1);
        assert!(matches!(
            removals[0].outcome,
            RemovalOutcome::SkippedInvalid(_)
        ));
        assert!(worktree.join("a").join("b").join("file").exists());
    }

    fn test_git(root: &Path, args: &[&str]) -> Output {
        Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .expect("spawn git")
    }

    fn init_test_repo(root: &Path) {
        if !test_git(root, &["init", "-b", "main"]).status.success() {
            assert!(test_git(root, &["init"]).status.success());
        }
        assert!(test_git(root, &["config", "user.name", "kranz-test"])
            .status
            .success());
        assert!(
            test_git(root, &["config", "user.email", "test@kranz.local"])
                .status
                .success()
        );
    }

    #[test]
    fn build_output_removal_counts_git_tracked_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        init_test_repo(root);
        std::fs::create_dir_all(root.join("keep")).unwrap();
        std::fs::write(root.join("keep").join("a.txt"), b"hello").unwrap();
        std::fs::create_dir_all(root.join("target")).unwrap();
        std::fs::write(root.join("target").join("x"), b"ignored").unwrap();
        std::fs::write(root.join(".gitignore"), b"target/\n").unwrap();
        assert!(test_git(root, &["add", "-A"]).status.success());
        let commit = Command::new("git")
            .args(["-c", "commit.gpgsign=false", "commit", "-m", "seed"])
            .current_dir(root)
            .output()
            .expect("spawn git commit");
        assert!(commit.status.success(), "git commit failed: {commit:?}");

        let repo = crate::git_ops::GitRepo::open(root).unwrap();
        assert_eq!(git_tracked_file_count(&repo, "keep").unwrap(), 1);
        assert_eq!(git_tracked_file_count(&repo, "target").unwrap(), 0);
    }

    fn commit_all(root: &Path, message: &str) {
        assert!(test_git(root, &["add", "-A"]).status.success());
        let commit = Command::new("git")
            .args(["-c", "commit.gpgsign=false", "commit", "-m", message])
            .current_dir(root)
            .output()
            .expect("spawn git commit");
        assert!(commit.status.success(), "git commit failed: {commit:?}");
    }

    #[test]
    fn build_output_entry_tracked_count_ignores_case() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        init_test_repo(root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src").join("main.rs"), b"fn main() {}").unwrap();
        commit_all(root, "seed");

        let repo = crate::git_ops::GitRepo::open(root).unwrap();
        assert_eq!(git_tracked_file_count(&repo, "src").unwrap(), 1);
        assert_eq!(git_tracked_file_count(&repo, "SRC").unwrap(), 1);
    }

    #[test]
    fn build_output_entry_pathspec_magic_prefix_is_literal() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        init_test_repo(root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src").join("main.rs"), b"fn main() {}").unwrap();
        std::fs::create_dir_all(root.join("keep")).unwrap();
        std::fs::write(root.join("keep").join("a.txt"), b"hello").unwrap();
        commit_all(root, "seed");

        let repo = crate::git_ops::GitRepo::open(root).unwrap();
        assert_eq!(git_tracked_file_count(&repo, ":(exclude)zzz").unwrap(), 0);
        assert_eq!(git_tracked_file_count(&repo, ":/").unwrap(), 0);
    }

    #[test]
    fn build_output_entry_glob_matching_tracked_dir_removes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        init_test_repo(root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src").join("main.rs"), b"fn main() {}").unwrap();
        commit_all(root, "seed");

        let repo = crate::git_ops::GitRepo::open(root).unwrap();
        assert_eq!(git_tracked_file_count(&repo, "s[r]c").unwrap(), 0);
        assert_eq!(git_tracked_file_count(&repo, "s[a-z]c").unwrap(), 0);

        let dirs = vec!["s[r]c".to_string()];
        let removals = remove_build_output(root, &dirs, &|d| git_tracked_file_count(&repo, d));
        assert!(!matches!(
            removals[0].outcome,
            RemovalOutcome::Removed { .. }
        ));
        assert!(root.join("src").join("main.rs").exists());
    }

    #[test]
    fn build_output_entry_tracked_dir_with_glob_name_is_counted_literally() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        init_test_repo(root);
        std::fs::create_dir_all(root.join("b[1]")).unwrap();
        std::fs::write(root.join("b[1]").join("f.txt"), b"hello").unwrap();
        std::fs::create_dir_all(root.join("c1")).unwrap();
        std::fs::write(root.join("c1").join("f.txt"), b"hello").unwrap();
        commit_all(root, "seed");
        std::fs::create_dir_all(root.join("c[1]")).unwrap();
        std::fs::write(root.join("c[1]").join("x"), b"untracked").unwrap();

        let repo = crate::git_ops::GitRepo::open(root).unwrap();
        assert_eq!(git_tracked_file_count(&repo, "b[1]").unwrap(), 1);
        assert_eq!(git_tracked_file_count(&repo, "c[1]").unwrap(), 0);

        let dirs = vec!["b[1]".to_string(), "c[1]".to_string()];
        let removals = remove_build_output(root, &dirs, &|d| git_tracked_file_count(&repo, d));

        assert_eq!(
            removals[0].outcome,
            RemovalOutcome::SkippedTracked { tracked_files: 1 }
        );
        assert!(root.join("b[1]").join("f.txt").exists());

        assert_eq!(
            removals[1].outcome,
            RemovalOutcome::Removed {
                bytes: 9,
                complete: true
            }
        );
        assert!(!root.join("c[1]").exists());
        assert!(root.join("c1").join("f.txt").exists());
    }

    #[test]
    fn build_output_entry_guard_failure_reason_is_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let worktree = dir.path();
        std::fs::create_dir_all(worktree.join("target")).unwrap();
        std::fs::write(worktree.join("target").join("x"), b"data").unwrap();

        let dirs = vec!["target".to_string()];
        let removals = remove_build_output(worktree, &dirs, &|_| {
            Err(crate::error::EngineError::Git("boom-guard".to_string()))
        });

        match &removals[0].outcome {
            RemovalOutcome::TrackedCheckFailed(reason) => {
                assert!(reason.contains("boom-guard"), "reason was {reason:?}");
            }
            other => panic!("expected TrackedCheckFailed, got {other:?}"),
        }
        assert!(render_removals(&removals).contains("boom-guard"));
        assert!(worktree.join("target").join("x").exists());
    }

    /// Probes whether `dir` sits on a case-sensitive filesystem by creating
    /// `caseprobe` and checking for `CASEPROBE`. Returns `true` when case
    /// matters (i.e. the uppercase name is absent).
    fn is_case_sensitive(dir: &Path) -> bool {
        std::fs::write(dir.join("caseprobe"), b"x").unwrap();
        !dir.join("CASEPROBE").exists()
    }

    #[test]
    fn build_output_entry_case_variant_of_tracked_dir_is_not_removed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        if is_case_sensitive(root) {
            println!(
                "SKIP build_output_entry_case_variant: case-sensitive filesystem at {}",
                root.display()
            );
            return;
        }

        init_test_repo(root);
        std::fs::create_dir_all(root.join("src").join("sub")).unwrap();
        std::fs::write(root.join("src").join("main.rs"), b"fn main() {}").unwrap();
        std::fs::write(root.join("src").join("sub").join("y"), b"data").unwrap();
        commit_all(root, "seed");

        let repo = crate::git_ops::GitRepo::open(root).unwrap();
        let dirs = vec!["SRC".to_string(), "SRC/sub".to_string()];
        let removals = remove_build_output(root, &dirs, &|d| git_tracked_file_count(&repo, d));

        assert!(
            matches!(removals[0].outcome, RemovalOutcome::SkippedNameMismatch(_)),
            "got {:?}",
            removals[0].outcome
        );
        assert!(
            matches!(removals[1].outcome, RemovalOutcome::SkippedNameMismatch(_)),
            "got {:?}",
            removals[1].outcome
        );
        assert!(root.join("src").join("main.rs").exists());
        assert!(root.join("src").join("sub").join("y").exists());
    }

    #[test]
    fn build_output_entry_case_variant_of_untracked_dir_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        if is_case_sensitive(root) {
            println!(
                "SKIP build_output_entry_case_variant: case-sensitive filesystem at {}",
                root.display()
            );
            return;
        }

        std::fs::create_dir_all(root.join("target")).unwrap();
        std::fs::write(root.join("target").join("x"), b"data").unwrap();
        std::fs::create_dir_all(root.join("build").join("out")).unwrap();
        std::fs::write(root.join("build").join("out").join("y"), b"data").unwrap();

        let dirs = vec!["TARGET".to_string(), "BUILD/out".to_string()];
        let removals = remove_build_output(root, &dirs, &never_tracked);

        assert!(
            matches!(removals[0].outcome, RemovalOutcome::SkippedNameMismatch(_)),
            "got {:?}",
            removals[0].outcome
        );
        assert!(
            matches!(removals[1].outcome, RemovalOutcome::SkippedNameMismatch(_)),
            "got {:?}",
            removals[1].outcome
        );
        assert!(root.join("target").join("x").exists());
        assert!(root.join("build").join("out").join("y").exists());
    }

    #[test]
    fn build_output_entry_untracked_target_is_still_removed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        init_test_repo(root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src").join("main.rs"), b"fn main() {}").unwrap();
        std::fs::write(root.join(".gitignore"), b"target/\n").unwrap();
        commit_all(root, "seed");
        std::fs::create_dir_all(root.join("target").join("nested")).unwrap();
        std::fs::write(root.join("target").join("nested").join("leaf"), b"data").unwrap();

        let repo = crate::git_ops::GitRepo::open(root).unwrap();
        let dirs = vec!["target".to_string()];
        let removals = remove_build_output(root, &dirs, &|d| git_tracked_file_count(&repo, d));

        assert!(
            matches!(removals[0].outcome, RemovalOutcome::Removed { .. }),
            "got {:?}",
            removals[0].outcome
        );
        assert!(!root.join("target").exists());
        assert!(root.join("src").join("main.rs").exists());
    }
}
