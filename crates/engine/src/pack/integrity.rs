//! Integrity of a pack that is read from the working tree.
//!
//! A repo-relative pack tracked at the mission's pinned base loads from git
//! objects ([`super::load_for_config_at_ref`]), so nothing written during the
//! mission can change it. An absolute `packDir`, or a repo-relative one that
//! is not tracked at the base, has no such pin: every load reads whatever is
//! on disk at that moment. This module closes that gap without refusing
//! operator-owned packs. Run start records a digest of the pack's files as
//! an engine decision, and the final gate recomputes it. A different digest
//! parks the mission before any gate runs.
//!
//! The digest covers every file and symlink under the pack directory. When
//! the pack directory is the repository root the pack is only its manifest,
//! so only [`super::PACK_MANIFEST`] is covered there.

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
        return digest_dir(raw, false).map(Some);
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
    digest_dir(&repo_root.join(raw), prefix.is_empty()).map(Some)
}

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

fn digest_dir(dir: &Path, manifest_only: bool) -> Result<String, String> {
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    if manifest_only {
        entries.push((PACK_MANIFEST.to_string(), dir.join(PACK_MANIFEST)));
    } else {
        collect(dir, String::new(), &mut entries)?;
        entries.sort();
    }
    let mut hasher = Sha256::new();
    let mut total: u64 = 0;
    for (rel, path) in &entries {
        let meta = std::fs::symlink_metadata(path)
            .map_err(|e| format!("cannot read pack file {}: {e}", path.display()))?;
        let (tag, body) = if meta.file_type().is_symlink() {
            let target = std::fs::read_link(path)
                .map_err(|e| format!("cannot read pack link {}: {e}", path.display()))?;
            (b'l', target.to_string_lossy().into_owned().into_bytes())
        } else {
            total = total.saturating_add(meta.len());
            if total > MAX_BYTES {
                return Err(too_large(dir));
            }
            let body = std::fs::read(path)
                .map_err(|e| format!("cannot read pack file {}: {e}", path.display()))?;
            (b'f', body)
        };
        // Length-prefix each field so no two file sets share an encoding.
        hasher.update((rel.len() as u64).to_le_bytes());
        hasher.update(rel.as_bytes());
        hasher.update([tag]);
        hasher.update((body.len() as u64).to_le_bytes());
        hasher.update(&body);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn collect(dir: &Path, prefix: String, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let read = std::fs::read_dir(dir)
        .map_err(|e| format!("cannot list pack directory {}: {e}", dir.display()))?;
    for entry in read {
        let entry =
            entry.map_err(|e| format!("cannot list pack directory {}: {e}", dir.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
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
        let start = digest_dir(tmp.path(), false).unwrap();
        assert_eq!(start, digest_dir(tmp.path(), false).unwrap(), "stable");

        write(tmp.path(), "gates/check.sh", "exit 1\n");
        let edited = digest_dir(tmp.path(), false).unwrap();
        assert_ne!(start, edited, "an edited gate script changes the digest");

        write(tmp.path(), "gates/check.sh", "exit 0\n");
        assert_eq!(start, digest_dir(tmp.path(), false).unwrap(), "restored");

        write(tmp.path(), "gates/extra.sh", "");
        assert_ne!(
            start,
            digest_dir(tmp.path(), false).unwrap(),
            "an added file"
        );
        std::fs::remove_file(tmp.path().join("gates/extra.sh")).unwrap();
        assert_eq!(start, digest_dir(tmp.path(), false).unwrap());
    }

    #[test]
    fn repo_root_pack_covers_only_the_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), PACK_MANIFEST, "name = \"p\"\n");
        let start = digest_dir(tmp.path(), true).unwrap();
        write(tmp.path(), "src/lib.rs", "// the mission's own work\n");
        assert_eq!(start, digest_dir(tmp.path(), true).unwrap());
        write(tmp.path(), PACK_MANIFEST, "name = \"q\"\n");
        assert_ne!(start, digest_dir(tmp.path(), true).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_recorded_by_target_and_never_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        write(outside.path(), "secret", "one");
        write(tmp.path(), PACK_MANIFEST, "name = \"p\"\n");
        std::os::unix::fs::symlink(outside.path().join("secret"), tmp.path().join("link")).unwrap();
        let start = digest_dir(tmp.path(), false).unwrap();
        write(outside.path(), "secret", "two");
        assert_eq!(
            start,
            digest_dir(tmp.path(), false).unwrap(),
            "the target's contents are not read"
        );
        std::fs::remove_file(tmp.path().join("link")).unwrap();
        std::os::unix::fs::symlink(outside.path(), tmp.path().join("link")).unwrap();
        assert_ne!(
            start,
            digest_dir(tmp.path(), false).unwrap(),
            "a retargeted link"
        );
    }
}
