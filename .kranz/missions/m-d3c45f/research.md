# Research — m-d3c45f

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- crates/engine/src/sandbox.rs
- docs/knowledge/validation/child-containment.md
- docs/knowledge/validation/gates.md
- crates/engine/src/agent_env.rs
- crates/engine/src/paths.rs
- crates/engine/src/command_exec.rs
- crates/engine/src/knowledge.rs
- AGENTS.md
- .github/workflows/ci.yml
- CHANGELOG.md

## External sources

- .kranz/lessons/m-4a7065.md
- .kranz/lessons/m-7ecb5a.md
- .kranz/lessons/m-33dbc5.md
- .kranz/lessons/m-11fba3.md
- .kranz/lessons/m-0e6c27.md
- .kranz/lessons/m-3d0d9a.md
- .kranz/lessons/m-bb5321.md

## Facts

- After rebinding a private root under a mask, bubblewrap_args re-stacks every cache ro-bind beneath that root — `crates/engine/src/sandbox.rs:2653-2669 (restored_denies)`
- The Cargo home is always an authority mask root because its credentials files are read-denied; registry/git are re-exposed via --ro-bind-try then --remount-ro — `crates/engine/src/sandbox.rs:941-945, 1048-1153, 2604-2629`
- The existing test compares the first registry --ro-bind with the last --bind of any path and ignores --ro-bind-try — `crates/engine/src/sandbox.rs:3727-3739`
- global_kranz_dir is cached once per process; isolated_global_home_test re-runs a test in a fresh process to make HOME-based masks deterministic — `crates/engine/src/paths.rs:678-695; crates/engine/src/agent_env.rs:730-752`
- Linux CI installs bubblewrap and enables unprivileged user namespaces — `.github/workflows/ci.yml:167-180`
- Contract gates set HOME/TMPDIR/CARGO_HOME to the mission's runs/contract-home — `crates/engine/src/command_exec.rs:1044-1046`
- child-containment.md and inviolable-invariants.md list sandbox.rs in verified_against — `docs/knowledge/validation/child-containment.md:15; docs/knowledge/decisions/inviolable-invariants.md:43`

## Ambiguities & stale docs

- The Linux live test cannot be compiled or run in this macOS contract environment; it is proven only on Linux CI after a human push
- Apparent functional gap (out of scope): an operator extraWrite under HOME is not rebound read-write after the HOME authority mask, so it appears read-only under bubblewrap (sandbox.rs:2632, only session_cwd and tmpdir are rebound)

## Candidate knowledge updates

- child-containment.md: note that the bwrap Cargo-cache write deny is guaranteed by the Cargo-home authority mask and the private-root restore loop, not by the position of the explicit cache ro-bind
