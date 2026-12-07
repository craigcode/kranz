# Research — m-7ecb5a

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- .kranz/tickets/contract-covers-repo-gates.md
- AGENTS.md
- crates/engine/src/contract_gates.rs
- crates/engine/src/orchestrator.rs
- crates/engine/src/orchestrator/finalization.rs
- crates/engine/src/report_render.rs
- crates/engine/src/gate_results.rs
- crates/engine/src/config.rs
- crates/engine/src/types.rs
- crates/engine/src/pack.rs
- crates/engine/src/reducer.rs
- crates/engine/src/planning.rs
- crates/engine/tests/mission_test.rs
- docs/knowledge/validation/gates.md
- docs/knowledge/CONVENTIONS.md
- docs/config-composition.md
- .github/workflows/ci.yml
- .kranz/missions/m-e031f3/plan.json

## External sources

- .kranz/lessons/m-0e6c27.md
- .kranz/lessons/m-3d0d9a.md
- .kranz/lessons/m-6112e3.md
- .kranz/lessons/m-4ad3ae.md
- .kranz/lessons/m-e7b464.md
- .kranz/lessons/m-33dbc5.md
- .kranz/lessons/m-bb5321.md

## Facts

- Named contract gates run inside approve_plan and are recorded after plan.approved; they are advisory and never refuse approval. — `crates/engine/src/orchestrator.rs:1674-1696, 1869-1880; contract_gates.rs module doc lines 84-89`
- The approval decision and the plan.md gate block are emitted only when the contract has command assertions. — `crates/engine/src/orchestrator.rs:1891; crates/engine/src/report_render.rs:217`
- The final gate reuses register_contract_gates with lint=None, so a gate kept out of it never runs at the final gate. — `crates/engine/src/orchestrator/finalization.rs:645-666`
- A plan revision cannot remove or change an approved assertion. — `crates/engine/src/reducer.rs:1108-1130 ensure_contract_extends`
- Pack gate names are checked against RESERVED_GATE_NAMES, which lists the six floor gates explicitly. — `crates/engine/src/pack.rs:112-120`
- Config arrays replace wholesale across global and project layers; operator-only keys are declared in CONFIG_TRUST_RULES; unclassified runtime keys fail closed. — `docs/config-composition.md rule 1; crates/engine/src/config.rs:377-574, 917-950`
- gate.result indices count within a gate kind in pipeline order. — `crates/engine/src/gate_results.rs:125-157`
- CI runs a strict rustdoc build, a temp-directory leftover check around the workspace suite, and knowledge-refresh. — `.github/workflows/ci.yml:89-92, 386-389, knowledge-refresh job; docs/knowledge/validation/gates.md:379-382`
- Bare `cargo test --workspace` passed as a contract command in m-e031f3 with timeoutSecs 3600. — `.kranz/missions/m-e031f3/plan.json a9`

## Ambiguities & stale docs

- 'Shows them at approval' read as the post-approval decision/plan.md/gate.result surface used by the other named gates, not the pre-approval preview.
- Acceptance hint 'existing ladder tests are updated' read as: they keep pinning the unconfigured ladder (doc comments updated), while new tests pin the configured ladder, because the gate registers nothing when unconfigured.
- Lesson m-0e6c27 (whole backend_claude_test binary fails in the sandbox) set aside for the bare workspace suite on the evidence of m-e031f3's passing a9.

## Candidate knowledge updates

- docs/knowledge/validation/gates.md: add uncovered-standard-gate to the named-gate list (delivered by feature 4).
- docs/knowledge/glossary.md: consider a 'standard gate' entry pointing at docs/notes/contract-standard-gates.md.
