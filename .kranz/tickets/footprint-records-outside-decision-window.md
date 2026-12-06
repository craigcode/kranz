---
title: Keep disk footprint records out of the orchestrator's recent-decisions window
priority: 3
schedule: once
---

## Goal

A mission's disk footprint is still recorded at each milestone boundary, but the records no longer take places in the short list of recent decisions that the orchestrator is shown and that surfaces read.

## Context

`mission-build-footprint-growth` records the integration worktree's size and the free space on its volume at milestone start and at the top of each validation round. `record_disk_footprint` in `crates/engine/src/orchestrator.rs` writes each one as an `orchestrator.decision` event.

The reducer folds every `orchestrator.decision` into `MissionState::recent_decisions`, which keeps the last ten (`MAX_RECENT_DECISIONS` in `crates/engine/src/reducer.rs`). The digest in `crates/engine/src/digest.rs` shows that list to the orchestrator on each turn. Two footprint lines per milestone now sit in a ten-line window and push real decisions out sooner.

Seen on 2026-12-05: the container proof `gate_subprocess_v1_config_cannot_remove_approved_evaluators` asserted that a config refusal was still in `recent_decisions` at the end of a one-milestone mission. With the footprint records it no longer was. The test now reads the event log.

The same fold clears `pending_user_messages`. On the main loop the user-message consult runs before both recording points, so a queued operator message is read first. That ordering is the only thing protecting it, and nothing tests it.

## D-X operator decision (DECIDED 2026-12-05: D-X1)

Where does a footprint record go? The operator chose D-X1: a new additive event kind that the reducer keeps out of `recent_decisions` and that does not clear queued messages. The options are kept for the record.

- D-X1: its own event kind. A new additive event carries the figures. The reducer does not fold it into `recent_decisions` and does not clear queued messages. This is a schema addition, so it goes through a `contractChangeRequest`.
- D-X2: stay an `orchestrator.decision`, marked. The reducer recognises a footprint record and skips the window and the message clear for it. No new event kind, but the reducer branches on a decision's content.
- D-X3: leave the records where they are and record fewer of them, for example only when the size or free space has moved by a set amount since the last record.

## Scoping answers

- The figures recorded and the floor check do not change. This ticket is only about where the record lands.
- `events.rs` and `types.rs` change additively only.
- Old logs that hold footprint records as decisions must still replay.
- `kranz outcomes`, the tail and the dashboard keep showing the footprint wherever they show it now. Say in the plan which surfaces read it.
- Do not change what the orchestrator is asked or how its prompt is built beyond the list losing these lines. The positioning freeze applies to `prompts.rs`.

## Acceptance hints

- A test: a mission with three milestones and one early engine decision still has that decision in `recent_decisions` at the end.
- A test: an operator message queued immediately before a footprint record is still pending after the record is folded.
- A test: a log written before this change, with footprint records as decisions, replays without error.
- Anti-vacuity: the test filter matches only the new tests.
