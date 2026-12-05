# Research — m-8b9251

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- crates/engine/src/disk_preflight.rs
- crates/engine/src/work.rs
- crates/engine/src/mission_catalog.rs
- crates/engine/src/orchestrator.rs
- crates/engine/src/git_ops.rs
- crates/engine/src/events.rs
- crates/engine/src/types.rs
- crates/engine/src/contract_health.rs
- crates/engine/src/outcomes/reasons.rs
- crates/engine/src/config.rs
- crates/engine/src/contract_shell.rs
- crates/engine/src/backend_mock.rs
- crates/cli/src/cli.rs
- crates/cli/src/commands.rs
- crates/cli/tests/cli_test.rs
- crates/engine/tests/worktree_isolation.rs
- crates/engine/tests/mission_test.rs
- apps/dashboard/src/lib/types.ts
- docs/config-composition.md
- .kranz/tickets/mission-build-footprint-growth.md
- .kranz/tickets/kept-worktree-survives-restart.md

## External sources

- .kranz/tickets/mission-build-footprint-growth.md (D-X decisions dated 2026-12-03)
- docs/config-composition.md
- Lessons m-777557, m-bb5321, m-dd7d22, m-6112e3, m-4ad3ae, m-ec06f2, m-c22294

## Facts

- The only disk check is a pre-drain refusal; nothing re-checks during a mission. — `crates/engine/src/disk_preflight.rs:1-11; only caller crates/engine/src/work.rs:405`
- The existing size walk never follows symlinks and caps bytes and entries but has no time limit. — `crates/engine/src/disk_preflight.rs:84-145`
- Any `git status --porcelain --ignored` line keeps a worktree; removal uses `git worktree remove` without --force. — `crates/engine/src/git_ops.rs:2293-2322`
- The CLI prints kept worktrees without any size. — `crates/cli/src/commands.rs:2399-2419`
- The operator decided: block the milestone below the floor, and remove ignored output only with an explicit flag. — `.kranz/tickets/mission-build-footprint-growth.md 'D-X operator decisions (DECIDED 2026-12-03)'`
- BlockCause is additive-safe: unknown values deserialize to Unknown; contract_health matches it exhaustively. — `crates/engine/src/types.rs:35-52; crates/engine/src/contract_health.rs:72-88`
- The dashboard types blockContext.cause as a plain string, so a new cause needs no dashboard change. — `apps/dashboard/src/lib/types.ts:866`
- milestone.started has ~67 multi-line constructions across 22 files, which makes a typed field costly. — `rg 'EventKind::MilestoneStarted \{\s*$' count`
- Milestone start is emitted once per milestone inside the Pending branch. — `crates/engine/src/orchestrator.rs:3204-3211`
- Operator-only config keys are declared in CONFIG_TRUST_RULES. — `crates/engine/src/config.rs:563-567`
- Contract commands run under `sh -c` on Unix. — `crates/engine/src/contract_shell.rs:1-10`
- No existing test name contains disk_footprint. — `rg 'fn [a-z_]*(disk_footprint|disk_floor|ignored_size)' crates returned nothing`
- This machine had ~21 GiB free at planning time. — `df -h . at planning time`

## Ambiguities & stale docs

- Q1–Q3 from planning were not answered before the plan was requested, so this plan uses the recommendations: a 5 GiB default floor with 0 disabling it, decision records rather than a typed event field, and the flag named --remove-ignored, which applies to any ignored file, not only build output.
- The per-feature parallel and pool worktrees are transient and are not measured; only the integration worktree (the one that outlives a Blocked mission) is recorded.
- Size is apparent size (sum of file lengths), not allocated blocks; for build output the two are close.
- The server delete route and Slack /kranz abandon keep the Keep policy and gain the size only in tracing logs.

## Candidate knowledge updates

- docs/knowledge/validation/gates.md or architecture/mission-pipeline.md: note the milestone-boundary disk footprint record and the `disk` block cause with the diskFloorBytes operator key.
- docs/knowledge/operations/tracked-vs-runtime.md: a kept mission worktree's ignored build output is reported with its size, and is removed only with --remove-ignored.
