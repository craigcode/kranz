---
title: Child containment (children are hostile by default)
owner: human
freshness: check-on-touch
last_verified: 2027-01-01
verified_against:
  - AGENTS.md
  - crates/engine/src/agent_env.rs
  - crates/engine/src/launch_env.rs
  - crates/engine/src/process_tree.rs
  - crates/engine/src/orchestrator/finalization.rs
  - crates/engine/src/command_exec.rs
  - crates/engine/src/contract_shell.rs
  - crates/engine/src/workspace_gate.rs
  - crates/engine/src/workspace_data.rs
  - crates/engine/src/workspace_provider.rs
  - crates/engine/src/workspace_container.rs
  - crates/engine/src/sandbox.rs
  - crates/engine/src/validator_snapshot.rs
  - docs/acp-containment.md
---

Rechecked 2027-01-01 (UTC) against the working-tree pack digest check added to `finalization.rs`: it reads the event log and the pack directory before the gate sandbox is created and runs no child, so the containment described here is unchanged.

Rechecked 2026-12-28 (UTC) for 0.7.1. The Windows launcher now consumes the bounded plan reader before deleting the file. The suspended-child fixture checks command-line construction. The containment requirements and gate signal policy are unchanged.

# Child containment

Treat every child that sees untrusted content as hostile. Start it with
`env_clear` (`agent_env.rs`). Pass operator environment credentials only
through `contractEnvPassthrough` for contract commands and the workspace
contract's `secrets` for bootstrap and data hooks. Treat access to files,
sockets and other processes as separate decisions. A selected authentication
file or a mounted directory can still expose secrets. Keep sensitive files
and service sockets out of granted roots.

## Native process boundaries

The macOS CLI and desktop replace their process image before starting
work. A private anonymous socket restores the operator environment after
exec, keeping values out of the replacement host's initial environment.
This cannot protect the original launch window, arguments, unrelated
same-user processes or third-party hosts embedding the engine. Seatbelt
masks standard credential locations and Kranz authority filenames across
checkouts. Other readable files may still hold secrets.

Linux bubblewrap starts with a private root and private temporary
directories. It imports selected system paths and tools, mission inputs,
required Git data, selected caches and granted paths. A pathname socket
inside an imported path may be reachable. The `fs` tier retains IP access
and on Linux shares the host's abstract socket namespace. Use an appropriate
network boundary where isolation is required.

On macOS and Linux, native session and gate cleanup stops remaining
process-group members. A detached process that loses its parent links can
survive. See [ACP containment](../../acp-containment.md#scope-of-native-process-containment)
for differences between native and supervised container execution.

## Credentials and authority

The native Claude backend and qualified ACP worker profiles honor
enforced sandboxes. ACP profiles pin the image, startup and selected
file credentials. The `-v2` profiles also verify and pin the admitted
local Docker host before session mount proofs or `env_clear` container
egress provisioning. Refuse generic ACP commands and unsupported
backend and profile combinations. Do not widen access without proof.

`serve.token` authorizes mutations, `serve.read.token` permits reads and
`serve.grant.key` signs Sgian execution grants. All three must remain
unreadable inside sandboxes (`authority_read_deny_paths`).

## Gates and validators

Run contract command checks in a fresh detached checkout of the reviewed
commit with a private home. Prepare dependencies within the approved
checks. Commands in a stage can share generated output, but the stage
does not inherit the worker's ignored files or build directory. Check
the candidate revision, index and tracked files again after execution.
A separate checkout alone cannot contain arbitrary code.

On macOS, a disposable gate can create synthetic repository fixtures under
its own `TMPDIR`. Only the gate's new, empty `tmp` directory is outside
the cross-checkout filename rule. Explicit credential and mission denies
still apply. Normal sessions, reused gate homes and sibling repositories
remain covered. Never place real credentials in a gate's temporary files.

Validation rounds, final gates and merge gates execute worker-authored
code. When `sandbox.enforce != off`, wrap commands in the resolved worker
sandbox (`command_exec::GateSandbox` and `run_bounded_gate_command_sandboxed`).
With enforcement off, keep the environment restrictions. Approval-time
contract lint runs planner-authored commands before human review. It
always runs contained at `fs` or stronger, or skips execution, and never
receives `contractEnvPassthrough` credentials.

The macOS gate-only rule `(allow signal (target same-sandbox))` in
`gate_profile_extras` lets a wrapped gate supervise its own descendants.
It grants no authority to signal host processes. The session profile
does not receive that rule. The `rust-macos-wrapped-suite` CI job runs
`cargo test --workspace` inside the wrap and checks `SKIP-UNDER-WRAP`
markers for operations the sandbox cannot host, such as setuid `/bin/ps`
execution and nested `sandbox_apply`.

Validator sessions have separate snapshot rules (`validator_snapshot.rs`).
A throwaway snapshot can include a warmed `target/` copy. Only the verdict
crosses back. Require validator containment regardless of `sandbox.enforce`
(`sandbox::resolve_validator_containment`). Only the snapshot is writable.
Deny reads of the real source tree and writes to the shared `.git`.
Fail closed on unsupported platforms or backends by default. Setting
`validatorAllowUncontainedDegrade` in `.kranz/config.json` explicitly opts
a repository into a reported per-round downgrade. This can allow a
validator to modify, use and restore files. A changed `validator.tamper`
fingerprint on the real checkout signals an isolation failure.

## Verification history

The operator-approved update on 2026-12-14 (UTC) supersedes the socket
guidance from 2026-11-11. Earlier entries describe the behavior at the
time of each check.

Rechecked 2026-12-27 (UTC) by an agent under the human-note rule in `CONVENTIONS.md`, against the Beta 7 security audit remediation (`sandbox.rs` denies `/dev/tty[p-t][0-9a-f]+` and `/dev/tty` in session profiles, adds `serve.addr` to `KRANZ_AUTHORITY_FILES`, masks sibling `control/` and future-sibling reads, remounts bwrap `--tmpfs` overlays read-only, and makes `escape_sbpl_regex` fallible; `command_exec.rs` bounds Windows child wait inside the timeout; `validator_snapshot.rs` bounds size walks and copies; `workspace_container.rs` checks bidirectional `$KRANZ_HOME` overlap and pins `compose.json`; `process_tree.rs` waits briefly after `SIGSTOP`). The containment rules in this note are unchanged.

Rechecked 2026-12-27 (UTC) by an agent under the human-note rule against a test-only change in `crates/engine/src/launch_env.rs`: the launch channel test waits for the writer to close before reading. No product code changed, and the statements in this note still hold.

Rechecked 2026-12-26 (UTC) against the security audit fixes in this release: macOS gates lose Keychain, Mach registration, IOKit and default pseudo-terminal access (`gatePty` or a `pty-script` contract grants it), every profile denies the clipboard, `runs/pty-transcripts` is session-denied, planning prompts fence repository knowledge and lessons, `workspace.provider` is operator-only, the Slack bridge no longer falls back to a sole healthy repository, and event log appends check the lock holder's token. The statements in this note still hold.

Rechecked 2026-12-26 (UTC) against `crates/engine/src/sandbox.rs`. The
validator read-deny set now classifies top-level checkout entries without
following links and skips the links themselves. The containment rules
described here are unchanged.

Rechecked 2026-12-24 (UTC) by an agent under the human-note rule in
`CONVENTIONS.md`, against `crates/engine/src/sandbox.rs` and
`docs/acp-containment.md`. The Seatbelt profile now denies every
process-information operation that names a process outside the sandbox,
and the test also queries an open-file path. The rules in this note are
unchanged.

Rechecked 2026-12-20 (UTC) by an agent under the human-note rule in
`CONVENTIONS.md`, against `crates/engine/src/sandbox.rs` and
`docs/acp-containment.md`. The Seatbelt profile now denies per-process
information for processes outside the sandbox, and a test reads another
process's arguments and environment to check it. Listing process IDs and
other process interfaces are not restricted. The rules in this note are
unchanged.

Rechecked 2026-12-13 (UTC) under the human-note rule. Tests in
`agent_env.rs` and `command_exec.rs` still check every prohibited variable
and now use static failure messages. The child environment policy and
containment rules in this note are unchanged.

Rechecked 2026-12-12 (UTC) under the human-note rule. Gate profiles
exclude existing macOS terminals, Compose limits container privileges and
protects mission metadata, and a failed container cleanup stops the batch.
The child containment requirements and gate signal policy here are unchanged.

Rechecked 2026-12-12 (UTC) by an agent under the human-note rule in
`CONVENTIONS.md`. In `sandbox.rs`, mandatory validator read restrictions
now fail closed on enumeration errors, and Seatbelt limits `fs+net` TCP
to the assigned proxy port. Gates without a proxy stay offline. In
`command_exec.rs`, container gates supervise cleanup by verified ID and
scrub captured records before taking output tails. The containment rules
and gate signal policy in this note are unchanged.

Rechecked 2026-12-10 (UTC) by an agent under the human-note rule in `CONVENTIONS.md`, against new comments and test-only additions in `crates/engine/src/sandbox.rs`: `bubblewrap_args` now carries a comment explaining why a read-write rebind of a writable root that is an ancestor of the operator's Cargo cache cannot leave that cache writable, backed by new tests (including a Linux live-bubblewrap test and a HOME/TMPDIR contract-home variant) that settle this by proof rather than code reading. Nothing this note states changed.

Rechecked 2026-12-10 (UTC) by an agent under the human-note rule in `CONVENTIONS.md`, against a test-only change in `crates/engine/src/sandbox.rs`: the Linux bubblewrap tests now report whether a probe saw the path or bubblewrap failed to start. Everything above the test module is byte-identical, so nothing this note says changed.

Rechecked 2026-12-06 (UTC) by an agent under the human-note rule in `CONVENTIONS.md`, against `AGENTS.md`'s rule 8 change: the delivery gate now also fails a mission whose net diff against `base_sha` is empty once mission records are excluded. Nothing in this note changed.

Rechecked 2026-12-04 (UTC) by an agent under the human-note rule in
`CONVENTIONS.md`: the commit landing the changes below recorded at
2026-12-04 UTC (past midnight); nothing further changed.

Rechecked 2026-12-03 (UTC) by an agent under the human-note rule in
`CONVENTIONS.md`: `command_exec.rs` now keeps a 64 KiB raw (unscrubbed)
per-stream tail of a contract command's output for a non-pass run, consumed
by a new artefact writer (`command_output.rs`, not yet in this note's
citation list) that scrubs it and writes it to an uncommitted
`runs/contract-output/` file; `sandbox.rs` now read-denies that directory in
every sandbox profile, created before any session spawns. The joined
output string, child spawn, the armed process-group kill, the fail-closed
gate sandbox wrap and the shell wrap are unchanged, and the deny-by-default
posture this note describes is reinforced, not altered. Nothing this note
states changed.

Rechecked 2026-11-27 (UTC) by an agent under the human-note rule in
`CONVENTIONS.md`: `command_exec.rs` now reports each contract command's signal,
a could-not-start message, the duration and separate stdout and stderr tails
on `ContractCommandRun`, and `BoundedOutcome` gains `CouldNotStart` and
`Failed` so a spawn failure is told apart from a completed run. The joined
output string, child spawn, the armed process-group kill, the fail-closed
gate sandbox wrap and the shell wrap are unchanged. No containment rule,
sandbox profile or gate signal policy changed, and nothing this note states
changed.

Rechecked 2026-11-23 (UTC) by an agent under the human-note rule in
`CONVENTIONS.md`: `command_exec.rs` splits its bounded-execution core into a
typed `BoundedOutcome` (`Completed`/`TimedOut`) and adds
`run_contract_command_timed`/`run_contract_command_timed_blocking`, so a
contract `command` assertion's timeout is reported as a timeout instead of an
ordinary failure, with the wall-clock limit now configurable per assertion
(`timeoutSecs`) or operator config (`contractCommandTimeoutSecs`). Child
spawn, the armed process-group kill on timeout and teardown, and the
sandbox/shell wrap are unchanged. No containment rule, sandbox profile or
gate signal policy changed, and nothing this note states changed.

Rechecked 2026-11-18 (UTC) by an agent under the human-note rule in `CONVENTIONS.md`: `AGENTS.md`'s Even G2 command line now runs `scripts/check-npm-audit.py` in place of `npm audit --audit-level=high`, and the macOS test `sandbox_fs_tier_reaches_only_its_own_unix_sockets` in `sandbox.rs` now measures the canonical temp path before its socket-length check, so a short symlink to a long directory no longer makes the bind fail. Test code only. No containment rule, sandbox profile or gate signal policy changed, and nothing this note states changed.

Rechecked 2026-11-17 (UTC) against a test move in `command_exec.rs`, `appcontainer_windows.rs` and `.github/workflows/ci.yml`: the contained contract-shell checks (the `cmd.exe` quoting check and the Git `sh` attempt that prints `KRANZ_WINDOWS_SH_CONTAINED=`) now run inside the CLI's AppContainer normal-gate self test, because the AppContainer launcher is the `kranz` binary itself. No shell selection, containment rule or gate behaviour changed.

Rechecked 2026-11-16 (UTC) against the Windows contract-shell change in `command_exec.rs`, `contract_shell.rs` and `appcontainer_windows.rs`: on Windows an uncontained contract command now runs under Git for Windows' `usr\bin\sh.exe`, found from the engine's own Git installation, canonicalized, and refused if it lies inside any worker-writable root. It is never resolved by bare name from a child's `PATH` or working directory. The AppContainer contract path stays on `cmd.exe` until the CLI normal-gate self test that Windows CI runs prints `KRANZ_WINDOWS_SH_CONTAINED=pass`; no root, ACL grant, capability or profile rule was added to try it. `cmd.exe` receives the command as `/S /C "<command>"` with no escaping added. Containment rules and the gate signal policy are unchanged, and a wrap or resolution failure still fails closed. The shell table is in [gates.md](gates.md).

Rechecked 2026-11-15 (UTC) against a test-only change in `command_exec.rs`: one gate test waits longer for its stub runtime to record its launch on a loaded host. No product code changed, and the containment rules here are unchanged.

Rechecked 2026-11-13 (UTC) against a test-only change in `agent_env.rs`, `command_exec.rs`, `comparison_metrics.rs`, `knowledge.rs` and `sandbox.rs`: five engine tests no longer depend on where the contract scratch directory lives. No product code changed. The unix socket reach test now prints `SKIP-UNDER-WRAP` when it has no short writable temp root for a socket path. Containment rules are unchanged.

Rechecked 2026-11-11 (UTC) against the Linux socket mask: the bubblewrap wrap shadows the known host control sockets that exist (Docker, containerd, Podman, CRI-O, snapd, the system bus, the systemd private socket, the per-user runtime directory, and the Docker Desktop, Colima, Lima and Rancher directories under the operator's home), on both tiers, unless the location is inside a path the operator made writable. It is a list of known places: a control socket elsewhere and abstract-namespace sockets under `fs` stay reachable.

Rechecked 2026-11-11 (UTC) against the containment fixes: workspace bootstrap, readiness and data commands receive `SSH_AUTH_SOCK` and the operator's global git config only when the contract's `secrets[]` declares the name and `contractEnvPassthrough` lists it, and otherwise commit as a neutral identity; cleanup kills a child's descendant tree by parent links, so a descendant in its own session dies with it (a double-forked process whose parent already exited is still not found); the validator snapshot opens each untracked file once with no link followed at any component.

Rechecked 2026-11-11 (UTC) against the sandbox fixes. The Seatbelt `fs` tier keeps IP networking but denies unix-socket connections except the system resolver, syslog and sockets under the session's own writable roots, so a contained child cannot drive the Docker socket or the ssh-agent; another socket needs its directory in the operator-only `sandbox.extraWrite`. Bubblewrap pathname sockets are not yet restricted. Seatbelt profile files (`runs/kranz-sandbox-*.sb`) are write-denied to the code they confine. One exception to "`off` keeps the env-only posture" below: the approval-time contract lint runs planner-authored commands before human review, so it always runs contained (raised to `fs`) or is skipped, and receives no `contractEnvPassthrough` credentials.

Workspace bootstrap, readiness and data hooks now use the resolved worker gate sandbox as well as the cleared environment. Resolution or launch failures refuse execution. Between-round resets refresh the current worker policy after runtime changes. Container `disk.prune` host commands are refused before provisioning; owned Compose teardown remains available.
