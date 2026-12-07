---
state: done
state-note: "Delivered by mission m-efb2ff in craigcode/kranz#275 on 2026-12-07. A milestone blocked only on the disk floor now re-measures free space when the mission is resumed and unblocks when space is at or above the floor (D-X1). Merged as the mission wrote it."
title: Resume a disk-floor block when free space is back above the floor
priority: 2
schedule: once
---

## Goal

A milestone blocked only by the disk floor continues on the next `kranz run` when free space is back above the floor. The operator does not have to send a message first.

## Context

Seen on this workspace on 2026-12-06. Mission m-3d0d9a blocked at its last milestone's validation with "disk floor reached at ms-3 validation: 4.4 GiB free". All eight features were built and judged. The operator freed 31 GiB and ran `kranz run`. The run exited with the milestone still blocked and started no validation. It continued only after `kranz msg` told the orchestrator the disk was free, followed by a second `kranz run`.

The block reason from `floor_block_reason` in `crates/engine/src/disk_footprint.rs` says "Free disk space ... then resume". Following that instruction did not work.

The cause of this block is a measurement the engine can repeat. No judgement is needed to see that it has cleared.

## D-X operator decision (DECIDED 2026-12-06: D-X1)

The operator chose D-X1: on resume the engine re-measures free space, and above the floor it records the figures, unblocks the milestone and continues. The options are kept for the record.

How does a disk-floor block clear?

- D-X1: on resume the engine re-measures free space. Above the floor, it records a decision with the new figures, unblocks the milestone and continues from the boundary that blocked. Below the floor, it stays blocked and prints the current figures.
- D-X2: keep the manual step, and change the block reason to say that a message to the orchestrator is needed before `kranz run`.

## Scoping answers

- Only a block whose cause is the disk floor is affected. Every other blocked milestone keeps today's behaviour.
- Tell a disk-floor block apart by a recorded cause, not by matching the reason text. If that needs a new value or field in a contract file, it is additive only.
- The unblock is an engine-written decision in the event log with the measured free space and the floor.
- No fix cycle is consumed and no worker is respawned by the unblock.
- No change to the floor's default or to how the footprint is measured.

## Acceptance hints

- A mission test: block at validation on the floor, raise free space (or lower the measured floor through the test seam), run again, and the validation round starts with no operator message.
- A mission test: still below the floor on resume, the milestone stays blocked and no session starts.
- A mission test: a milestone blocked for another cause is not unblocked by this path.
- Anti-vacuity: the test filter matches only the new tests.
