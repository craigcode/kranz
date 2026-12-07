# Research — m-a3eef5

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- crates/engine/src/disk_footprint.rs
- crates/engine/src/disk_preflight.rs
- crates/engine/src/orchestrator.rs
- crates/engine/src/config.rs
- crates/engine/src/types.rs
- crates/engine/src/validator_snapshot.rs
- crates/engine/src/contract_controls/pair.rs
- .kranz/tickets/mission-build-output-bound.md
- .kranz/tickets/footprint-records-outside-decision-window.md
- .kranz/missions/m-3d0d9a/events.jsonl
- .kranz/missions/m-3d0d9a/plan.json
- .kranz/merge-gates.json
- docs/knowledge/decisions/inviolable-invariants.md
- docs/knowledge/operations/tracked-vs-runtime.md
- AGENTS.md

## External sources

- m-3d0d9a event log footprint decisions (lines 301-2166)
- m-3d0d9a validation.snapshot events seq 651 and 691
- .kranz/lessons/m-3d0d9a.md, m-e7b464.md, m-4ad3ae.md, m-7ecb5a.md, m-33dbc5.md, m-bb5321.md, m-0e6c27.md

## Facts

- The integration worktree grew 13.5 GiB to 24.4 GiB across the ms-1 validation round, during which only 15 contract commands ran (no feature work) — `.kranz/missions/m-3d0d9a/events.jsonl lines 626-700: footprint decisions plus 15 contract.command.result events`
- Validator snapshots live under the primary checkout's .kranz/missions/<id>/runs/ and started with an empty target because target/ (24 GiB) exceeded the 2 GiB plain-copy cap; they are discarded after each round — `validation.snapshot targetTier fresh in m-3d0d9a; crates/engine/src/validator_snapshot.rs PLAIN_COPY_MAX_BYTES`
- The footprint record measures active_repo().root(), which is the integration worktree only in worktree isolation mode — `crates/engine/src/orchestrator.rs record_disk_footprint ~line 975; mission_worktree_path ~line 9129`
- diskFloorBytes is operator-only, refused from the project layer, runtime-patchable — `crates/engine/src/config.rs CONFIG_TRUST_RULES ~line 568`
- There is no free-space test seam today; tests force a block with disk_floor_bytes = u64::MAX — `crates/engine/tests/mission_test.rs ~line 15640; orchestrator.rs ~line 12237`
- .kranz/config.json is gitignored runtime config, so the mission cannot commit the repository's buildOutputDirs value — `docs/knowledge/operations/tracked-vs-runtime.md`
- The volume had 33 GiB free at planning time, below the ~45 GiB the m-3d0d9a lesson recommends for workspace-wide gates — `df -h on /Users/craigmartin/Data/kranz`

## Ambiguities & stale docs

- The operator did not answer the planning questions. The plan uses the proposed defaults: operator-only keys (global layer and runtime patch only), a 15 GiB default margin, and a tracked-file guard.
- This mission runs on the pre-change engine and may itself hit the disk floor (33 GiB free); the operator can free the integration worktree target/ and the existing disk-floor resume continues it.
- No per-subdirectory breakdown of the 31 GiB target/ was recorded, so incremental artefacts versus per-configuration artefacts cannot be separated; both live under target/ and the fix covers both.
- Removal records go to orchestrator.decision and so enter recent_decisions; the open ticket footprint-records-outside-decision-window may later move them to a dedicated event kind.

## Candidate knowledge updates

- docs/knowledge/architecture/mission-pipeline.md: build-output reclaim at milestone boundaries
- docs/knowledge/decisions/inviolable-invariants.md: operator-configured deletion inside the mission's own worktree
- docs/knowledge/validation/gates.md: floor check runs after reclaim
