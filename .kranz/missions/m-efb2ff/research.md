# Research — m-efb2ff

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- crates/engine/src/disk_footprint.rs
- crates/engine/src/orchestrator.rs
- crates/engine/src/types.rs
- crates/engine/src/events.rs
- crates/engine/src/reducer.rs
- crates/engine/src/workspace_gate.rs
- crates/engine/src/escalation_metrics.rs
- crates/engine/src/outcomes.rs
- crates/engine/src/outcomes/reasons.rs
- crates/engine/src/config.rs
- crates/engine/src/disk_preflight.rs
- crates/engine/src/backend_mock.rs
- crates/engine/tests/mission_test.rs
- crates/cli/src/commands.rs
- crates/cli/src/tail.rs
- docs/knowledge/architecture/mission-pipeline.md
- .github/workflows/ci.yml
- .kranz/tickets/disk-floor-block-resumes-when-space-returns.md

## External sources

- .kranz/lessons/m-e7b464.md
- .kranz/lessons/m-3d0d9a.md
- .kranz/lessons/m-4ad3ae.md
- .kranz/lessons/m-7ecb5a.md
- .kranz/lessons/m-33dbc5.md
- .kranz/lessons/m-0e6c27.md
- .kranz/lessons/m-bb5321.md

## Facts

- Disk-floor blocks already carry the typed context engine/Disk at both boundaries. — `crates/engine/src/orchestrator.rs:3336 and :6424 BlockContext::engine(BlockCause::Disk)`
- handle_blocked returns Blocked whenever no user message is queued, regardless of cause. — `crates/engine/src/orchestrator.rs:3549-3552`
- The workspace gate already lifts its own blocks by reading the latest typed block context from the flushed log. — `crates/engine/src/workspace_gate.rs:168-190, 546-561`
- is_engine_lift recognises only workspace-gate lifts and is shared by escalation metrics, corpus export and provenance. — `crates/engine/src/escalation_metrics.rs:230; corpus_export.rs:452; provenance.rs:421`
- diskFloorBytes is runtime-patchable from the control inbox, which is drained at the top of every loop iteration before handle_blocked. — `crates/engine/src/config.rs:569 and test at :3119; orchestrator.rs:3225`
- The unblock reducer sets the milestone Active and replaces validator guidance; fix cycles only increment on fix features created while Validating. — `crates/engine/src/reducer.rs:754-765, 604-619`
- kranz run prints every orchestrator.decision live, so a decision carrying the figures is shown to the operator. — `crates/cli/src/tail.rs:698`
- knowledge-refresh is a report-only CI gate; notes citing orchestrator.rs go stale when it changes. — `.github/workflows/ci.yml:19-29; crates/cli/src/commands.rs:1792`

## Ambiguities & stale docs

- Unmeasurable free space with a positive floor: plan keeps the milestone blocked (decision records free as unknown) rather than treating it as clear.
- Queued user messages alongside a cleared disk block: plan unblocks first, then the messages are consulted normally; still below falls through to today's consult path.
- The CLI 'MILESTONE BLOCKED … kranz msg' banner and floor_block_reason wording are left unchanged (out of scope).

## Candidate knowledge updates

- docs/knowledge/architecture/mission-pipeline.md: run-loop text 'A Blocked milestone waits for guidance' must describe the disk-floor auto-resume exception.
