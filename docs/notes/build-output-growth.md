# `mission-build-footprint-growth` — where mission build output grows and the D-X1 fix

Design note for the ticket `mission-build-footprint-growth`.

## Problem

The ticket added a footprint record at each milestone boundary
(`record_disk_footprint` in `crates/engine/src/orchestrator.rs`, called at
milestone start and at the top of each validation round) and the disk floor
(`diskFloorBytes`, default 5 GiB, `crates/engine/src/disk_footprint.rs`).
Both of these *report* growth and *block* a mission that gets too close to
the floor. Neither *limits* growth.

On 2026-12-06, m-3d0d9a (3 milestones, 8 features) measured its integration
worktree at:

| boundary            | worktree size |
|----------------------|---------------|
| ms-1 start            | 25 MiB        |
| ms-1 validation       | 13.5 GiB      |
| ms-2 start             | 24.4 GiB      |
| ms-2 validation       | 27.5 GiB      |
| ms-3 start             | 34.5 GiB      |
| ms-3 validation       | 40.9 GiB (4.4 GiB free, blocked on the 5 GiB floor) |

31 GiB of that was the worktree's `target/`. After the operator deleted
`target/` by hand, the next measurement was 25.4 MiB with 35.5 GiB free, and
the mission finished.

m-5d208e (2 milestones) showed the same shape on a smaller scale: free space
fell from 28 GiB to 11 GiB by ms-1 validation.

## Finding: where the growth comes from

The ticket named five candidate sources. Each is addressed below.

- **Contract commands / several build configurations (the main source).**
  Between the ms-1 validation record (13.5 GiB) and ms-2 start (24.4 GiB) no
  feature worker built anything — milestone 2 had not started yet. In that
  window the engine ran 15 contract commands in the integration worktree,
  among them `cargo test -p kranz-engine --lib ...`, `cargo test -p kranz
  --test cli_test ...`, `cargo test -p kranz-server --test server_test ...`,
  `cargo test -p kranz-engine --test event_log_test ...`, `cargo clippy
  --workspace --all-targets -- -D warnings` and `cargo test --workspace`
  (the latter took 397 s). Each distinct package/target selection resolves
  its own feature set and compiles its own artefact set into the same
  `target/`; `cargo clippy` additionally produces check-mode metadata that is
  not reused by `cargo test`. Each command therefore adds its own slice to
  the same directory rather than sharing one build. Workers' own builds
  during feature runs account for the rest of the growth (25 MiB to 13.5 GiB
  across ms-1).
- **Incremental artefacts.** These live under `target/debug/incremental`,
  inside the same directory as the rest of the build output, so whatever fix
  targets `target/` covers them too. No per-subdirectory breakdown was
  recorded for m-3d0d9a — that is a real gap in the evidence, not an
  oversight to paper over.
- **Validator snapshots.** Created under the primary checkout's
  `.kranz/missions/<id>/runs/validator-snapshot-*`
  (`crates/engine/src/validator_snapshot.rs`). Once `target/` exceeds the
  2 GiB plain-copy cap and no clonefile/reflink is available, the snapshot
  starts with an empty `target/` and rebuilds cold — m-3d0d9a's seq 651/691
  `validation.snapshot` events record `targetTier: fresh` and note
  `'target/ is 24 GiB'`. Snapshots are discarded after each validation
  round, so this space is transient. It is not part of the persistent
  growth this note is about.
- **Per-feature worktrees.** `parallel_worktree_path` creates
  `kranz-wt-<ns>-<mission>-<feature>` directories under the temp dir — these
  are separate from the integration worktree and are not part of the
  measured 31 GiB.
- **Contract home.** `.kranz/missions/<id>/runs/contract-home` holds
  `HOME`/`TMPDIR` and the cargo cache used by contract commands. Nothing in
  the mission path points `CARGO_TARGET_DIR` at it, so it has no `target/`
  of its own there.

**Conclusion:** the persistent growth is the integration worktree's own
`target/`. The fix targets that one directory.

## Decision D-X1 (operator, 2026-12-06)

Two new operator-only config keys:

- `buildOutputDirs` — worktree-relative directories that count as build
  output. Default empty, which means the feature is off. This repository's
  value is `["target"]`, set by the operator in the global config layer
  (`~/.kranz/config.json`) — like `diskFloorBytes`, the project layer may
  not set it.
- `buildOutputMarginBytes` — default 15 GiB.

Choose both settings in the operator file before creating a mission. The
control inbox cannot change the deletion list, disk floor or margin.

**Trigger and boundaries.** At milestone start and at the top of each
validation round, before the existing floor check: if the active repo is the
mission's own integration worktree (`workerIsolation = worktree`),
`buildOutputDirs` is non-empty, and measured free space is below
`floor + margin`, the engine removes each configured directory and records
an `orchestrator.decision` listing every removed path with its size in
bytes, plus free space before and after the removal. It then measures free
space again and runs the floor check as before, unchanged.

## Safety rules

- Entries in `buildOutputDirs` must be relative, with no `..`, `.`, empty,
  or absolute parts, and no backslash — `/` is the only accepted separator.
- Removal never follows symlinks: a symlinked entry, or a symlinked
  component of its parent path, is skipped.
- A directory containing any git-tracked file is skipped and reported, so a
  misconfigured entry (e.g. `src`) cannot delete work a later worker might
  still need to commit. The tracked-file check counts the entry's exact path
  literally and case-insensitively; a check that fails to answer removes
  nothing and records the reason.
- An entry is removed only when every path component matches the on-disk
  name exactly, byte for byte — an entry spelled `SRC` for a directory named
  `src` is skipped as `skipped-name-mismatch`, not removed.
- Nothing outside the mission's own integration worktree is ever touched —
  not the primary checkout, not other missions' worktrees, not validator
  snapshots, not the cargo cache.
- Removal never runs while a worker or validator session is running.

## Cost and limits

The build after a removal is cold and much slower than an incremental one.
Transient validator-snapshot growth is out of scope for this fix. Worker
prompts and how workers build are unchanged — this is a disk-management
change, not a build-process change (a deliberate positioning freeze).

## Rejected alternatives

- **D-X2 — remove at every boundary.** Simpler trigger, but every milestone
  pays a cold rebuild instead of only the milestones where free space is
  actually tight.
- **D-X3 — warn only.** Matches the existing footprint-reporting behavior,
  but does not limit growth — the problem this ticket exists to solve.
