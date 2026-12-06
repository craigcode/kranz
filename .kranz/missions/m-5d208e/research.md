# Research — m-5d208e

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- crates/engine/src/orchestrator/finalization.rs
- crates/engine/src/contract_sweep.rs
- crates/engine/src/orchestrator.rs
- crates/engine/src/events.rs
- crates/engine/src/reducer.rs
- crates/engine/src/pack.rs
- crates/engine/src/pack/resolution.rs
- crates/engine/src/gate_evaluation/authority.rs
- crates/engine/src/runner.rs
- crates/engine/tests/mission_test.rs
- AGENTS.md
- docs/knowledge/decisions/inviolable-invariants.md
- .kranz/tickets/hardening-orchestrator-trust-sources.md
- .kranz/lessons/*.md

## External sources

- code review of 2026-11-10 as restated in .kranz/tickets/hardening-orchestrator-trust-sources.md
- read-only exploration of crates/engine at main 85de1c98

## Facts

- The delivery gate counts non-meta commits only; a revert pair or an --allow-empty commit passes. — `crates/engine/src/orchestrator/finalization.rs:96-136 (commits_between + per-commit is_meta_commit_with_paths, fail only when count == 0)`
- Any orchestrator.decision, including engine-written ones, clears all queued operator messages. — `crates/engine/src/reducer.rs:791-798 unconditional pending_user_messages.clear(); engine decisions via emit_decision at orchestrator.rs:916 and judgement.rs:80-86`
- plan_json() prefers plan.json on disk over the sealed log and feeds the re-seed and report.md; gates already use the log-folded plan. — `crates/engine/src/orchestrator.rs:8576-8614; callers at 7811, 8276, 8301; PlanApproved carries the full plan at events.rs:105-111`
- Standards rules and external evaluators are already pinned at base_sha; pack prompts and advisory pack gates for packs without standards are still read live from paths.repo_root. — `pack.rs:387 load_for_config called at orchestrator.rs:3009, runner.rs:1649, runner.rs:2024, finalization.rs:515; pinned path in pack/resolution.rs approval_pin and gate_evaluation/authority.rs:41`
- Default isolation is Worktree, where paths.repo_root is the operator's primary checkout. In Checkout mode it is the mission branch, so a worker can edit the validator prompts that judge it. — `types.rs:1557-1561 WorkerIsolation default; orchestrator.rs:776-781 active_root`
- About 29 GiB is free on the worktree volume, below the roughly 45 GiB lesson m-3d0d9a asks for before workspace-wide cargo test or clippy runs. — `df -h /Users/craigmartin/Data/kranz → 29Gi available`

## Ambiguities & stale docs

- The scoping answer says moving where packs are read from 'may be a contract change request'. This plan avoids any schema change and limits the move to tracked repo-relative packs. Absolute and untracked packs keep loading from disk. The visible behaviour change: uncommitted edits to a tracked in-repo pack in the primary checkout no longer reach missions already approved. Please confirm this at approval; if it is unacceptable, drop milestone 2.
- GET /api/missions/:id/plan in crates/server/src/rest.rs still serves plan.json from disk. It is a display surface, not a decision, so it is left out of scope.
- The Flight Rules envelope check's actual_paths stays the per-commit union rather than the net diff. That is a superset, so it is stricter and left unchanged.
- Pinned pack gate commands still execute in the active tree, so a script a gate calls can be edited in the mission tree. This is pre-existing (docs/pack-contract.md:231-236) and out of scope.
- With about 29 GiB free, the contract uses scoped engine test filters plus workspace clippy (no test binaries), but the merge gate still runs cargo test --workspace at merge time. The operator may need to free space before merging.

## Candidate knowledge updates

- docs/knowledge/decisions/inviolable-invariants.md: the delivery gate needs both a non-zero non-meta commit count and a non-empty net diff (done by feature 'Document the four trust-source changes')
- docs/knowledge/architecture/mission-pipeline.md: only consult and blocked-milestone turns consume queued operator messages; engine decisions are record-only
- docs/pack-contract.md: tracked repo-relative packs are read at base_sha
