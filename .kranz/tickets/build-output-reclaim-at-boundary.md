---
state: done
state-note: "Delivered by mission m-4a7065 in craigcode/kranz#281 on 2026-12-08. Merged with one fix made by hand on top: the new test helpers were gated to unix so the Windows build compiles. Known limit: a disk-floor resume re-measures but does not reclaim; the reclaim runs at the next boundary."
title: Reclaim configured build output at a milestone boundary before the disk floor blocks
priority: 1
schedule: once
---

## Goal

When free space is within the configured margin of the disk floor at a milestone boundary, the engine removes the mission worktree's configured build output before the floor check and records what it removed. This is the second half of `mission-build-output-bound`.

## Context

Mission m-a3eef5 delivered the first half of `mission-build-output-bound` and was then abandoned, because one contract assertion could not pass before the second half existed. The first half is on main:

- the design note `docs/notes/build-output-growth.md`, which states the finding and the D-X1 design;
- the operator-only config keys `buildOutputDirs` and `buildOutputMarginBytes`, with `disk_footprint::effective_build_output_margin` and `config::validate_build_output_dirs`;
- `crates/engine/src/build_output.rs`: `remove_build_output`, `git_tracked_file_count` and `render_removals`, with tests. Nothing calls them yet.

Nothing is removed today, whatever the config says. This ticket wires the removal step in.

The operator decision is already made (D-X1 on `mission-build-output-bound`, 2026-12-06): remove only when free space is below floor plus margin, at a milestone boundary, and record the bytes recovered.

## Scoping answers

- Call the removal step at the two existing boundary measurement points, milestone start and the top of a validation round, before the footprint record and the floor check. No session is running at either point.
- Remove nothing unless all of these hold: `buildOutputDirs` is non-empty, the active repo resolves to this mission's own integration worktree, and measured free space is below floor plus margin. If free space cannot be measured, remove nothing.
- Record one `orchestrator.decision` per reclaim with each directory's outcome and bytes, and free space before and after. Record it even when every entry was skipped, so the operator sees why nothing was recovered.
- Use the removal step as it is. Do not loosen its rules: no following symlinks, no directory holding git-tracked files, nothing outside the worktree.
- Add a free-space test seam on the engine so tests do not depend on the real volume.
- Document the feature: `docs/config-composition.md`, the changelog, and the knowledge notes for the mission pipeline, the inviolable invariants and the gates. The invariants note says plainly that the engine may now delete files without per-action consent, and within which limits.
- No change to worker prompts, the agent build environment or the event schema: the positioning freeze applies.
- Scope every contract assertion to the milestone whose work it checks, or keep the mission to one milestone. An unscoped assertion is due at every milestone, which is what blocked m-a3eef5.

## Acceptance hints

- Engine tests at both boundaries: removal when free space is within the margin; none at or above floor plus margin; none with no configured directories; none when the active repo is not the mission's own worktree.
- A mission test: a worktree-mode mission with a large ignored `target/` and low free space (through the seam) passes the next boundary without a disk-floor block, and the event log records the removal with its bytes.
- A mission test: a file outside the worktree, reachable through a symlink inside `target/` or through a configured entry that is a symlink, survives.
- A mission test: with no configured directories nothing is removed and the milestone blocks on the floor as before.
- The existing disk footprint, disk floor and disk-floor resume tests pass unchanged.
- Anti-vacuity: the test filters match only the new tests. `build_output_config_` and `build_output_removal_` already exist on main, so do not reuse those prefixes.
