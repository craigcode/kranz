//! Integrity of a pack that is read from the working tree.
//!
//! A repo-relative pack tracked at the mission's pinned base loads from git
//! objects ([`crate::pack::load_for_config_at_ref`]), so nothing written
//! during the mission can change it. An absolute `packDir`, or a
//! repo-relative one that is not tracked at the base, has no such pin: every
//! load reads whatever is on disk at that moment. This module closes that gap
//! without refusing operator-owned packs. Run start records a digest of the
//! pack as an engine decision. Every later load (each worker and validator
//! spawn, and the final gate) recomputes it first, so a pack changed and then
//! put back between two loads is still caught at the load in between.
//!
//! The digest covers every file and link under the pack directory except
//! `.git` and `.DS_Store` entries, which the pack loader never reads and
//! which change on their own. A link is recorded by its target and never
//! followed, so the contents of a linked directory are not covered. When the
//! pack directory is the repository root the files around the manifest are
//! the mission's own work, so the digest covers [`crate::pack::PACK_MANIFEST`]
//! and the loaded pack (its gates and the prompt and standards text it read).

use super::{normalize_pack_rel, validate_pack_relative_path, PACK_MANIFEST};
use crate::events::{Event, EventKind};
use crate::types::MissionConfig;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Summary of the engine decision whose detail is the digest recorded at run
/// start. Readers match it only on an engine-written decision.
pub const DIGEST_DECISION: &str = "pack contract: working-tree pack digest recorded";

/// Most files a working-tree pack may hold. Over this the digest fails
/// closed, like any other unusable pack.
const MAX_FILES: usize = 10_000;
/// Most bytes a working-tree pack may hold.
const MAX_BYTES: u64 = 256 * 1024 * 1024;

/// The digest of the pack `cfg` points at, when that pack is read from the
/// working tree. `Ok(None)` when there is no `packDir` or the pack is
/// tracked at `base_ref` and so already pinned by git.
pub fn working_tree_digest(
    cfg: &MissionConfig,
    repo: &crate::git_ops::GitRepo,
    repo_root: &Path,
    base_ref: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(configured) = cfg.pack_dir.as_deref() else {
        return Ok(None);
    };
    let raw = Path::new(configured);
    if raw.is_absolute() {
        return digest_dir(raw).map(Some);
    }
    validate_pack_relative_path(configured, "mission config", "packDir")?;
    let prefix = normalize_pack_rel(configured);
    if let Some(base_ref) = base_ref {
        let manifest_rel = if prefix.is_empty() {
            PACK_MANIFEST.to_string()
        } else {
            format!("{prefix}/{PACK_MANIFEST}")
        };
        let oid = repo
            .rev_parse(base_ref)
            .map_err(|e| format!("cannot resolve ref `{base_ref}`: {e}"))?;
        let tracked_at_base = repo
            .show_file(&oid, &manifest_rel)
            .map_err(|e| {
                format!("cannot check whether {manifest_rel} is tracked at `{base_ref}`: {e}")
            })?
            .is_some();
        if tracked_at_base {
            return Ok(None);
        }
    }
    if prefix.is_empty() {
        return digest_root_pack(cfg, repo_root).map(Some);
    }
    digest_dir(&repo_root.join(raw)).map(Some)
}

/// Refuse when this mission recorded a working-tree pack digest and the pack
/// no longer matches it. `Ok` when nothing was recorded: a tracked pack, no
/// pack, or a mission started before digests were recorded.
pub fn ensure_unchanged(
    cfg: &MissionConfig,
    repo: &crate::git_ops::GitRepo,
    paths: &crate::paths::MissionPaths,
    base_ref: Option<&str>,
) -> Result<(), String> {
    if cfg.pack_dir.is_none() || !paths.events_file().exists() {
        return Ok(());
    }
    let events = crate::event_log::read_events_checked(paths)
        .map_err(|e| format!("cannot read the recorded pack digest: {e}"))?;
    let Some(recorded) = recorded_digest(&events) else {
        return Ok(());
    };
    match working_tree_digest(cfg, repo, &paths.repo_root, base_ref) {
        Ok(Some(current)) if current == recorded => Ok(()),
        Ok(_) => Err(CHANGED.to_string()),
        // An unreadable pack cannot be shown to be unchanged.
        Err(error) => Err(format!("cannot verify the working-tree pack: {error}")),
    }
}

/// What a changed pack is told, with the two ways out.
const CHANGED: &str = "the pack this mission reads from the working tree is not the pack \
    recorded at run start; restore the pack directory to its state at run start (remove \
    any files generated since, such as caches) and resume or unblock the mission, or \
    abandon it and start a new one against the changed pack";

/// The digest run start recorded for this mission, if it recorded one. The
/// first record wins, so a resume cannot replace it.
pub fn recorded_digest(events: &[Event]) -> Option<String> {
    events.iter().find_map(|event| match &event.kind {
        EventKind::OrchestratorDecision {
            summary,
            detail: Some(digest),
            consumed_user_messages: Some(0),
        } if summary == DIGEST_DECISION => Some(digest.clone()),
        _ => None,
    })
}

/// A pack at the repository root: the manifest bytes plus everything the
/// loader resolved from it.
fn digest_root_pack(cfg: &MissionConfig, repo_root: &Path) -> Result<String, String> {
    let manifest = std::fs::read(repo_root.join(PACK_MANIFEST))
        .map_err(|e| format!("cannot read {PACK_MANIFEST}: {e}"))?;
    let pack = super::load_for_config(cfg, repo_root)?;
    let mut hasher = Sha256::new();
    field(&mut hasher, &manifest);
    field(&mut hasher, format!("{pack:?}").as_bytes());
    Ok(hex(hasher))
}

fn digest_dir(dir: &Path) -> Result<String, String> {
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    collect(dir, String::new(), &mut entries)?;
    entries.sort();
    let mut hasher = Sha256::new();
    let mut total: u64 = 0;
    for (rel, path) in &entries {
        let meta = std::fs::symlink_metadata(path)
            .map_err(|e| format!("cannot read pack file {}: {e}", path.display()))?;
        let file_type = meta.file_type();
        let (tag, body) = if file_type.is_symlink() {
            let target = std::fs::read_link(path)
                .map_err(|e| format!("cannot read pack link {}: {e}", path.display()))?;
            (b'l', target.to_string_lossy().into_owned().into_bytes())
        } else if file_type.is_file() {
            // Read one byte past the budget so a file that grew after the
            // listing cannot be read without bound.
            use std::io::Read;
            let budget = MAX_BYTES - total;
            let mut body = Vec::new();
            std::fs::File::open(path)
                .and_then(|file| file.take(budget + 1).read_to_end(&mut body))
                .map_err(|e| format!("cannot read pack file {}: {e}", path.display()))?;
            total += body.len() as u64;
            if total > MAX_BYTES {
                return Err(too_large(dir));
            }
            (b'f', body)
        } else {
            // A FIFO, socket or device is never opened: reading one could
            // block the gate. Its presence alone is part of the digest.
            (b'o', Vec::new())
        };
        field(&mut hasher, rel.as_bytes());
        hasher.update([tag]);
        field(&mut hasher, &body);
    }
    Ok(hex(hasher))
}

/// Length-prefix each field so no two inputs share an encoding.
fn field(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn hex(hasher: Sha256) -> String {
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Entries the pack loader never reads and that change without anyone
/// editing the pack: a git checkout's own state and Finder metadata.
fn ignored(name: &str) -> bool {
    name == ".git" || name == ".DS_Store"
}

fn collect(dir: &Path, prefix: String, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let read = std::fs::read_dir(dir)
        .map_err(|e| format!("cannot list pack directory {}: {e}", dir.display()))?;
    for entry in read {
        let entry =
            entry.map_err(|e| format!("cannot list pack directory {}: {e}", dir.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if ignored(&name) {
            continue;
        }
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let path = entry.path();
        // Never follow a link: its target is recorded, not its contents.
        let file_type = entry
            .file_type()
            .map_err(|e| format!("cannot read pack file {}: {e}", path.display()))?;
        if file_type.is_dir() {
            collect(&path, rel, out)?;
        } else {
            if out.len() >= MAX_FILES {
                return Err(too_large(dir));
            }
            out.push((rel, path));
        }
    }
    Ok(())
}

fn too_large(dir: &Path) -> String {
    format!(
        "the pack at {} is read from the working tree and is too large to pin \
         (over {MAX_FILES} files or {} MiB); commit the pack so it loads from the \
         mission's base, or trim it",
        dir.display(),
        MAX_BYTES / (1024 * 1024)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, rel: &str, body: &str) {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    #[test]
    fn digest_changes_with_any_file_edit_or_addition() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), PACK_MANIFEST, "name = \"p\"\n");
        write(tmp.path(), "gates/check.sh", "exit 0\n");
        let start = digest_dir(tmp.path()).unwrap();
        assert_eq!(start, digest_dir(tmp.path()).unwrap(), "stable");

        write(tmp.path(), "gates/check.sh", "exit 1\n");
        let edited = digest_dir(tmp.path()).unwrap();
        assert_ne!(start, edited, "an edited gate script changes the digest");

        write(tmp.path(), "gates/check.sh", "exit 0\n");
        assert_eq!(start, digest_dir(tmp.path()).unwrap(), "restored");

        write(tmp.path(), "gates/extra.sh", "");
        assert_ne!(start, digest_dir(tmp.path()).unwrap(), "an added file");
        std::fs::remove_file(tmp.path().join("gates/extra.sh")).unwrap();
        assert_eq!(start, digest_dir(tmp.path()).unwrap());
    }

    #[test]
    fn git_state_and_finder_metadata_are_not_part_of_the_pack() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), PACK_MANIFEST, "name = \"p\"\n");
        let start = digest_dir(tmp.path()).unwrap();
        write(tmp.path(), ".git/index", "refreshed");
        write(tmp.path(), ".DS_Store", "finder");
        write(tmp.path(), "gates/.DS_Store", "finder");
        assert_eq!(start, digest_dir(tmp.path()).unwrap());
        write(tmp.path(), "gates/.gitignore", "x");
        assert_ne!(start, digest_dir(tmp.path()).unwrap(), "only exact names");
    }

    /// A FIFO planted in the pack is never opened (reading it would block
    /// the gate forever) and still changes the digest.
    #[cfg(unix)]
    #[test]
    fn a_fifo_changes_the_digest_without_being_read() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), PACK_MANIFEST, "name = \"p\"\n");
        let start = digest_dir(tmp.path()).unwrap();
        let fifo = tmp.path().join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&fifo).status();
        if !matches!(made, Ok(status) if status.success()) {
            return;
        }
        assert_ne!(start, digest_dir(tmp.path()).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_recorded_by_target_and_never_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        write(outside.path(), "secret", "one");
        write(tmp.path(), PACK_MANIFEST, "name = \"p\"\n");
        std::os::unix::fs::symlink(outside.path().join("secret"), tmp.path().join("link")).unwrap();
        let start = digest_dir(tmp.path()).unwrap();
        write(outside.path(), "secret", "two");
        assert_eq!(
            start,
            digest_dir(tmp.path()).unwrap(),
            "the target's contents are not read"
        );
        std::fs::remove_file(tmp.path().join("link")).unwrap();
        std::os::unix::fs::symlink(outside.path(), tmp.path().join("link")).unwrap();
        assert_ne!(start, digest_dir(tmp.path()).unwrap(), "a retargeted link");
    }
}
