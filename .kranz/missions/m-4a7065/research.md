# Research — m-4a7065

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- crates/engine/src/build_output.rs
- crates/engine/src/disk_footprint.rs
- crates/engine/src/orchestrator.rs
- crates/engine/src/contract_scope.rs
- crates/engine/src/contract_standard_gates.rs
- crates/engine/src/contract_gates.rs
- crates/engine/src/types.rs
- crates/engine/src/backend_mock.rs
- crates/engine/tests/mission_test.rs
- docs/notes/build-output-growth.md
- docs/config-composition.md
- docs/knowledge/validation/gates.md
- docs/knowledge/decisions/inviolable-invariants.md
- CHANGELOG.md
- AGENTS.md
- .kranz/missions/m-a3eef5/plan.md

## External sources

- .kranz/lessons/m-7ecb5a.md
- .kranz/lessons/m-33dbc5.md
- .kranz/lessons/m-bb5321.md
- .kranz/lessons/m-0e6c27.md
- .kranz/lessons/m-3d0d9a.md
- .kranz/lessons/m-4ad3ae.md
- .kranz/lessons/m-e7b464.md

## Facts

- The removal step exists with tests but has no caller — `crates/engine/src/build_output.rs module doc: 'It is not wired into the orchestrator'`
- The two boundary measurement points call record_disk_footprint right after MilestoneStarted and MilestoneValidating — `crates/engine/src/orchestrator.rs:3320 and :6439`
- Free space is read with disk_preflight::available_bytes in exactly two engine places, and it returns None on non-Unix hosts — `orchestrator.rs:982, :3555; disk_preflight.rs:41/:55`
- setup_mission_worktree may reuse a legacy integration path kranz-wt-<id>-_integration — `orchestrator.rs:5370-5403, legacy_mission_worktree_path at :9353`
- Assertion.milestone matches a milestone title, and an unscoped assertion is due at every round — `crates/engine/src/contract_scope.rs due_index/is_due`
- The vacuous-filter lint reads the word after a bare --skip as a test filter, but treats --skip=value as a flag — `crates/engine/src/contract_gates.rs cargo_test_filter; m-a3eef5 plan.md lint flagged '--skip process_tree'`
- The new test prefixes build_output_boundary_ and build_output_cleanup_ do not exist on main — `Grep 'build_output_boundary_|build_output_cleanup_' over crates/ returned no matches`
- docs/config-composition.md does not yet document buildOutputDirs or buildOutputMarginBytes — `Grep over docs/ found buildOutputDirs only in docs/notes/build-output-growth.md`
- Mock workers can write files into the session cwd, and tests can observe session starts — `crates/engine/src/backend_mock.rs MockScript::writes_file (:171), MockBackend::observe_start (:462)`

## Ambiguities & stale docs

- Resume path: a milestone already blocked on the disk floor is re-measured but not reclaimed on resume (scoping limits removal to the two boundaries). Documented as a known limit.
- With diskFloorBytes 0 the trigger is free space below the margin alone, taken literally from 'below floor plus margin'.
- The legacy integration-worktree path is treated as the mission's own worktree, because setup_mission_worktree verifies it is registered and on the mission branch before reusing it.

## Candidate knowledge updates

- docs/knowledge/decisions/inviolable-invariants.md: the engine may delete operator-configured build output without per-action consent, within stated limits
- docs/knowledge/architecture/mission-pipeline.md: build output reclaim step at milestone start and the validation-round top
- docs/knowledge/validation/gates.md: the floor check runs after any reclaim; no gate changed
- docs/knowledge/glossary.md: possibly a 'build output reclaim' term
