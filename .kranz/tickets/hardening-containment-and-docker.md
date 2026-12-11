---
title: Harden macOS gate TTY denies, Compose workspace containers, Cargo home denies and Docker ledger recovery
priority: 1
schedule: once
---

## Goal

Close five containment gaps across macOS Seatbelt gate profiles, `LocalContainerProvider` Compose services, Cargo cache/credential denies, `.git` container mount error handling, and dead-owner Docker ledger recovery.

## Context

Found during the 2026-12-09 audit of `main` at v0.6.0:

1. **macOS gate Seatbelt PTY allowlist (`crates/engine/src/command_exec.rs`, `crates/engine/src/sandbox.rs`):**
   - `gate_profile_extras()` allows `file-read*`, `file-write*`, and `file-ioctl` on `(regex #"^/dev/tty[p-t][0-9a-f]+$")` and denies only `operator_tty_paths()` (the engine's own fds 0/1/2 — empty under `kranz serve`). All other operator `/dev/ttys*` tabs/panes remain reachable from wrapped gates.
2. **`LocalContainerProvider` Compose hardening (`crates/engine/src/workspace_container.rs`):**
   - `render_compose_file()` emits `workspace` and `services[]` without `user`, `cap_drop: ["ALL"]`, `security_opt: ["no-new-privileges:true"]`, or `pids_limit`; publishes ports on `0.0.0.0` (`0:8080` / `{port}:{port}`) instead of `127.0.0.1`; and applies no `.kranz` authority tmpfs masks or `.git` `:ro` mounts in checkout mode.
3. **Unvalidated `DOCKER_HOST` from dead-owner ledgers (`crates/engine/src/acp_container.rs`, `crates/engine/src/gate_evaluation/subprocess.rs`):**
   - `recover_dead_owner_ledgers` passes untrusted `container.json` `endpoint` strings straight to `DockerEvaluator::pin_local_endpoint`, which inserts them verbatim into `DOCKER_HOST` (accepting `ssh://` or `tcp://`).
4. **`sandbox::operator_cargo_home()` drift (`crates/engine/src/sandbox.rs`, `crates/engine/src/sandbox_container.rs`):**
   - `operator_cargo_home()` reads only `CARGO_HOME`/`HOME`, drifting from `agent_env::operator_home()` (`getpwuid_r` / `USERPROFILE` / `HOME`) and leaving `~/.cargo/credentials*` and linked caches unprotected when `HOME` is unset or relocated.
5. **Swallowed `.git` subdir error (`crates/engine/src/sandbox_container.rs`):**
   - `try_push_authority_masks()` does `let _ = crate::sandbox::ensure_writable_git_metadata_subdirs(inputs);`, silently omitting `:ro` mounts if `.git/{hooks,info,modules}` is a symlink or cannot be created.

## Scoping answers

- For macOS gate profiles, enumerate all existing `/dev/tty[p-t][0-9a-f]+` nodes at profile-build time and add them to the deny block so only newly allocated PTYs are reachable.
- For Compose workspace files, set `user: "<uid>:<gid>"`, `cap_drop: ["ALL"]`, `security_opt: ["no-new-privileges:true"]`, `pids_limit`, bind published ports to `127.0.0.1:`, and mirror `sandbox_container`'s `.kranz` authority and `.git` read-only masks.
- Change `DockerEvaluator::pin_local_endpoint` to return `Result<(), String>` requiring a local `unix:///` absolute path with no control chars, whitespace, or `..` components, and mark non-conforming ledgers `unconfirmed`.
- Share `agent_env::operator_home()` / `contract_cargo_cache_source()` in `sandbox.rs` and `sandbox_container.rs`, and propagate `ensure_writable_git_metadata_subdirs` errors in `try_push_authority_masks`.

## Acceptance hints

- Unit tests verifying `gate_profile_extras` denies pre-existing `/dev/tty*` nodes beyond fds 0/1/2.
- Unit tests verifying `render_compose_file` sets `cap_drop`, `security_opt`, `pids_limit`, `user`, `127.0.0.1:` port bindings, and `.kranz`/`.git` masks.
- Unit tests verifying `pin_local_endpoint` and `recover_dead_owner_ledgers` reject `ssh://`, `tcp://`, and traversal `unix://` endpoints.
- Unit tests verifying `operator_cargo_home` matches `agent_env::operator_home` when `HOME` is unset, and `try_push_authority_masks` fails closed when `.git/hooks` is a symlink.
- Anti-vacuity: test filters match only newly added tests.
