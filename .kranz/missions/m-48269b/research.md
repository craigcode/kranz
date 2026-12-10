# Research — m-48269b

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- crates/engine/src/disk_footprint.rs
- crates/engine/src/disk_preflight.rs
- crates/engine/src/git_ops.rs
- crates/engine/src/build_output.rs
- crates/engine/src/orchestrator.rs
- crates/engine/src/mission_catalog.rs
- crates/engine/tests/worktree_isolation.rs
- crates/engine/src/knowledge.rs
- docs/knowledge/validation/gates.md
- .kranz/lessons/m-0e6c27.md
- .kranz/lessons/m-3d0d9a.md
- .kranz/lessons/m-4a7065.md
- .kranz/lessons/m-7ecb5a.md
- .kranz/lessons/m-33dbc5.md
- .kranz/lessons/m-bb5321.md
- .kranz/lessons/m-11fba3.md

## External sources

- repository at main 8ea39df6

## Facts

- walk_dir pushes one open Dir per child directory and silently skips unreadable directories and failed root opens as complete. — `crates/engine/src/disk_footprint.rs:86-146`
- disk_preflight.rs keeps its own duplicate walk returning u64 with no complete flag; it does not call measure_tree. — `crates/engine/src/disk_preflight.rs:92-145`
- measure_tree callers only propagate or render complete; none branches on it. — `orchestrator.rs:1158, build_output.rs:129, git_ops.rs:3024-3049, mission_catalog.rs:279`
- Three knowledge notes cite disk_footprint.rs in verified_against; lessons.md cites inviolable-invariants.md. — `docs/knowledge/validation/gates.md:10, architecture/mission-pipeline.md:49, decisions/inviolable-invariants.md:9, lessons.md:11`
- The prefix disk_walk_ appears nowhere in crates/ at base; 20 lib tests are named disk_footprint_* or mission_build_footprint_*. — `git grep disk_walk / git grep 'fn disk_footprint_\|fn mission_build_footprint_' -- crates/engine/src`
- Workspace tests in the sandboxed validator fail process_tree tests unrelated to this change. — `.kranz/lessons/m-0e6c27.md`

## Ambiguities & stale docs

- disk_preflight.rs's duplicate walk has the same handle-per-sibling and silent-skip faults; left unchanged by default (operator did not choose otherwise) and should become a follow-up ticket.
- Entries vanishing mid-walk (NotFound) are treated as skipped-and-complete by default.
- gates.md lists crates/engine/src/git_ops.rs twice in verified_against (pre-existing); not touched by this mission.
- Whether knowledge-refresh is already green on main was not verified read-only; the recheck feature reports any staleness outside its four files rather than editing it.

## Candidate knowledge updates

- No new note; recheck paragraphs in validation/gates.md, architecture/mission-pipeline.md, decisions/inviolable-invariants.md and lessons.md.
