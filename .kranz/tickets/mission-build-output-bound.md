---
state: done
state-note: "Delivered in two parts on 2026-12-08: the design note, config keys and removal step by mission m-a3eef5 in craigcode/kranz#278 (that mission was abandoned after milestone 1 over an unscoped contract assertion), and the boundary wiring, tests and docs by mission m-4a7065 in craigcode/kranz#281 under ticket build-output-reclaim-at-boundary. Off until the operator sets buildOutputDirs."
title: Bound a running mission's build output so it does not reach the disk floor
priority: 2
schedule: once
---

## Goal

A mission of ordinary size on this repository finishes without its build output taking the volume to the disk floor. When the build output is the reason free space is low, the engine deals with it at a milestone boundary before it blocks.

## Context

Ticket `mission-build-footprint-growth` added the footprint record at each milestone boundary and the disk floor. Those report the growth and stop the mission. They do not limit the growth.

Seen on this workspace on 2026-12-06:

- m-3d0d9a (three milestones, eight features): the worktree measured 13.5 GiB at ms-1 validation, 27.5 GiB at ms-2 validation and 40.9 GiB at ms-3 validation, where it blocked on the floor with 4.4 GiB free. Of that, 31 GiB was the worktree's `target/` directory.
- m-5d208e (two milestones): free space fell from 28 GiB to 11 GiB by the first milestone's validation.

The space is regenerable build output. Deleting `target/` by hand let m-3d0d9a finish.

## D-X operator decision (DECIDED 2026-12-06: D-X1)

The operator chose D-X1: the engine removes the mission worktree's configured build output at a milestone boundary only when free space is within a configured margin of the floor, and records the bytes recovered. The options are kept for the record.

What does the engine do about build output at a milestone boundary?

- D-X1: when free space is within a configured margin of the floor, the engine removes the mission worktree's build output before the boundary's commands run, and records a decision with the bytes recovered. The next build is slower.
- D-X2: the engine removes build output at every milestone boundary regardless of free space. Predictable, but every milestone pays a full rebuild.
- D-X3: the engine never deletes. It warns at a configured margin above the floor so the operator can act before the block.

## Scoping answers

- First find where the growth comes from and write it in the design note: several build profiles, per-feature worktrees, the contract home's own target directory, or incremental artefacts. The fix follows the finding.
- Which directories count as build output is operator configuration, with `target` as this repository's value. The engine does not guess.
- Only paths inside the mission's own worktree are removed. Nothing in the primary checkout, another mission's worktree or a shared cache is touched.
- Removal happens only at a milestone boundary, never while a worker or validator session is running.
- No change to worker prompts or to how workers build: the positioning freeze applies.
- Related: `disk-floor-block-resumes-when-space-returns`, `footprint-records-outside-decision-window`.

## Acceptance hints

- A mission test for the D-X outcome chosen: a worktree with a large configured build directory and low free space (through the test seam) reaches the next boundary without a floor block, and the event log records what was removed.
- A test: a path outside the mission worktree is never removed, including through a symlink.
- A test: with no configured build directories nothing is removed.
- Anti-vacuity: the test filter matches only the new tests.
