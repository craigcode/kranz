//! Native agent and gate containers are created stopped. Publish one private,
//! locked receipt per confirmed ID before returning the start command. A host
//! crash releases the kernel lock even when Drop cannot run. The next launch
//! for this runtime reaps only those unlocked IDs, using its trusted client.
use super::{full_id, remove_owned_gate_container, DockerEvaluator};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

fn uid() -> u32 {
    // SAFETY: geteuid has no arguments and cannot fail.
    unsafe { libc::geteuid() }
}

pub(super) fn directory(
    scratch: &Path,
    writable: &[PathBuf],
    client: &DockerEvaluator,
    endpoint: Option<&str>,
) -> io::Result<PathBuf> {
    // Never take an executable, endpoint or arguments from a receipt. Bind
    // discovery to the selected client and daemon, without storing credentials.
    let mut scope = client.program.as_os_str().as_encoded_bytes().to_vec();
    scope.push(0);
    scope.extend_from_slice(endpoint.unwrap_or_default().as_bytes());
    for name in [
        "CONTAINER_HOST",
        "CONTAINER_CONNECTION",
        "CONTAINERD_ADDRESS",
        "CONTAINERD_NAMESPACE",
        "NERDCTL_TOML",
    ] {
        scope.push(0);
        if let Some(value) = client.env.get(name) {
            scope.extend_from_slice(value.as_bytes());
        }
    }
    let scope = crate::standards_waiver::sha256_hex(&scope);
    let scratch = scratch.canonicalize()?;
    let parent = scratch.metadata()?;
    let dir = scratch.join(format!("kranz-native-v1-{}-{}", uid(), scope));
    // The system temp directory may be shared if the sticky bit prevents
    // replacement of our directory. Never expose receipts via a writable bind.
    if (parent.uid() != 0 && parent.uid() != uid())
        || (parent.mode() & 0o022 != 0 && parent.mode() & 0o1000 == 0)
        || writable
            .iter()
            .any(|root| dir.starts_with(root) || root.starts_with(&dir))
    {
        return Err(io::Error::other(
            "native container ledger needs a protected scratch root outside writable mounts",
        ));
    }
    match fs::DirBuilder::new().mode(0o700).create(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let meta = dir.symlink_metadata()?;
    if !meta.is_dir() || meta.uid() != uid() || meta.mode() & 0o077 != 0 {
        return Err(io::Error::other("unsafe native container ledger directory"));
    }
    Ok(dir)
}

fn lock(file: &File) -> io::Result<bool> {
    // SAFETY: file owns the descriptor throughout this nonblocking call.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(true);
    }
    let error = io::Error::last_os_error();
    if error.kind() == io::ErrorKind::WouldBlock {
        return Ok(false);
    }
    Err(error)
}

pub(super) struct Lease {
    path: PathBuf,
    file: File,
}

impl Drop for Lease {
    fn drop(&mut self) {
        // A concurrent fork can retain a duplicate until exec closes it.
        // Release explicitly on normal teardown. The kernel also releases
        // the lock on last close if the owner crashes before reaching Drop.
        // SAFETY: self owns the live descriptor.
        unsafe { libc::flock(self.file.as_raw_fd(), libc::LOCK_UN) };
    }
}

impl Lease {
    pub(super) fn publish(dir: &Path, owner: &str, id: &str) -> io::Result<Self> {
        let mut record = tempfile::NamedTempFile::new_in(dir)?;
        if !lock(record.as_file())? {
            return Err(io::Error::other("cannot lock new native container receipt"));
        }
        record.write_all(id.as_bytes())?;
        record.as_file().sync_all()?;
        let path = dir.join(owner);
        let file = record.persist_noclobber(&path)?;
        Ok(Self { path, file })
    }

    // No unlink on Drop. An interrupted removal still needs a receipt.
    pub(super) fn clear(self) -> io::Result<()> {
        fs::remove_file(&self.path)
    }

    fn acquire(path: &Path) -> io::Result<Option<(Self, String)>> {
        let mut file = match File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
        {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        if !lock(&file)? {
            return Ok(None);
        }
        let meta = file.metadata()?;
        if meta.nlink() == 0 {
            return Ok(None); // The owner finished cleanup while we opened it.
        }
        if !meta.is_file()
            || meta.uid() != uid()
            || meta.mode() & 0o077 != 0
            || meta.nlink() != 1
            || meta.len() != 64
        {
            return Err(io::Error::other("unsafe native container receipt"));
        }
        let mut id = String::new();
        (&mut file).take(65).read_to_string(&mut id)?;
        if !full_id(&id) {
            return Err(io::Error::other("invalid native container ID"));
        }
        Ok(Some((
            Self {
                path: path.to_owned(),
                file,
            },
            id,
        )))
    }
}

pub(super) async fn recover(dir: &Path, client: &DockerEvaluator) -> Result<(), String> {
    let error = |e| {
        format!(
            "cannot recover native container ledger {}: {e}",
            dir.display()
        )
    };
    for entry in fs::read_dir(dir).map_err(error)? {
        let path = entry.map_err(error)?.path();
        let Some(owner) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if owner.len() != 32
            || !owner
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        {
            continue; // Includes unpublished temporary files.
        }
        let Some((lease, id)) = Lease::acquire(&path).map_err(error)? else {
            continue;
        };
        remove_owned_gate_container(client, owner, Some(&id), true)
            .await
            .map_err(|e| {
                format!(
                    "native container recovery unconfirmed, retained {}: {e}",
                    path.display()
                )
            })?;
        lease.clear().map_err(error)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[tokio::test]
    async fn native_ledger_skips_live_and_unrelated_owners_and_reaps_only_the_recorded_id() {
        let root = tempfile::tempdir().unwrap();
        let script = root.path().join("runtime");
        let owned = root.path().join("owned");
        let log = root.path().join("calls");
        let owner = "a".repeat(32);
        let id = "b".repeat(64);
        fs::write(
            &script,
            format!(
                r#"#!/bin/sh
printf '%s\n' "$*" >> '{log}'
case "$1" in
    container)
        case "$*" in *"label=com.kranz.gate-owner={owner}"*) ;; *) exit 1;; esac
        test ! -e '{blocked}' || exit 1
        if test -e '{owned}'; then /bin/cat '{owned}'; fi ;;
    rm)
        test "$2" = --force && test "$3" = '{id}' || exit 1
        /bin/mv '{owned}' '{removed}' ;;
    *) exit 1 ;;
esac
"#,
                log = log.display(),
                owned = owned.display(),
                blocked = root.path().join("blocked").display(),
                removed = root.path().join("removed").display()
            ),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        let client = DockerEvaluator::new(&script).unwrap();
        let dir = directory(root.path(), &[], &client, Some("unix:///one.sock")).unwrap();
        let other = directory(root.path(), &[], &client, Some("unix:///two.sock")).unwrap();
        let receipt = dir.join(&owner);
        fs::write(&owned, &id).unwrap();
        let live = Lease::publish(&dir, &owner, &id).unwrap();
        recover(&dir, &client).await.unwrap();
        assert!(receipt.exists());
        // Model an owner disappearing without verified teardown while a
        // sibling briefly holds a duplicate across fork/exec.
        let inherited = live.file.try_clone().unwrap();
        drop(live);
        recover(&other, &client).await.unwrap();
        assert!(!log.exists());

        // A failed inventory is not an absence receipt.
        let blocked = root.path().join("blocked");
        fs::write(&blocked, []).unwrap();
        assert!(recover(&dir, &client).await.is_err());
        assert!(receipt.exists());
        drop(inherited);
        fs::remove_file(blocked).unwrap();

        // A label alone must never authorize deleting a replacement ID.
        fs::write(&owned, "c".repeat(64)).unwrap();
        assert!(recover(&dir, &client).await.is_err());
        assert!(!fs::read_to_string(&log).unwrap().contains("rm --force"));
        assert!(receipt.exists());
        fs::write(&owned, &id).unwrap();
        recover(&dir, &client).await.unwrap();
        assert!(fs::read_to_string(&log)
            .unwrap()
            .contains(&format!("rm --force {id}")));
        assert!(!owned.exists());
        assert!(!receipt.exists());
        // A host can also die after removal but before unlinking the receipt.
        drop(Lease::publish(&dir, &owner, &id).unwrap());
        recover(&dir, &client).await.unwrap();
        assert!(!receipt.exists());
        assert_eq!(
            fs::read_to_string(&log)
                .unwrap()
                .matches("rm --force")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn native_ledger_requires_private_receipts_outside_worker_mounts() {
        let root = tempfile::tempdir().unwrap();
        let client = DockerEvaluator::new(&std::env::current_exe().unwrap()).unwrap();
        let scratch = root.path().canonicalize().unwrap();
        assert!(directory(&scratch, std::slice::from_ref(&scratch), &client, None).is_err());
        let dir = directory(&scratch, &[], &client, None).unwrap();
        let target = scratch.join("target");
        fs::write(&target, "e".repeat(64)).unwrap();
        let path = dir.join("f".repeat(32));
        symlink(&target, &path).unwrap();
        assert!(recover(&dir, &client).await.is_err());
        assert!(path.is_symlink());
        assert!(target.exists());
        fs::remove_file(&path).unwrap();
        fs::write(&path, "short").unwrap();
        assert!(recover(&dir, &client).await.is_err());
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(directory(&scratch, &[], &client, None).is_err());
    }
}
