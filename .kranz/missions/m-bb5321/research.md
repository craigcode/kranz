# Research — m-bb5321

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- .kranz/tickets/gate-keep-failed-command-output.md
- docs/knowledge/validation/gates.md
- docs/knowledge/validation/child-containment.md
- docs/knowledge/operations/tracked-vs-runtime.md
- crates/engine/src/command_result.rs
- crates/engine/src/command_exec.rs
- crates/engine/src/orchestrator.rs
- crates/engine/src/orchestrator/finalization.rs
- crates/engine/src/types.rs
- crates/engine/src/findings.rs
- crates/engine/src/sandbox.rs
- crates/engine/src/permissions.rs
- crates/engine/src/pty_harness.rs
- crates/engine/src/gate_results.rs
- crates/engine/src/contract_gates.rs
- AGENTS.md

## External sources

- git log --oneline -15 (m-59089f merged as PR #247)

## Facts

- Since m-59089f, contract command runs emit contract.command.result with exit code, signal, timedOut and scrubbed 4096-byte tails — `crates/engine/src/command_result.rs; docs/knowledge/validation/gates.md 'Recorded contract command results'`
- The bounded runner keeps only 1500 chars per stream — `crates/engine/src/command_exec.rs:146 COMMAND_OUTPUT_TAIL and read_tail at about line 2125`
- Finding has no structured outcome field; there are about 44 Finding-named struct literals across 23 files — `crates/engine/src/types.rs:768; grep 'Finding {' count`
- Final-gate command findings embed run.output in prose only — `crates/engine/src/orchestrator/finalization.rs:286-319`
- runs/ is readable inside sandboxes; only runs/*.jsonl writes are denied, and validators keep a .kranz read carve-out — `crates/engine/src/sandbox.rs mission_write_denies and authority_read_deny_dirs; child-containment.md`
- The pty harness already writes runs/ artefacts referenced via file: refs — `crates/engine/src/pty_harness.rs write_transcript; gate_results::file_artefact_ref`
- Findings reach the orchestrator as JSON, so a new structured field is visible to it — `crates/engine/src/findings.rs:146`
- The documented anti-vacuity form prints nothing and ignores cargo's exit status — `AGENTS.md:66-67; gates.md 'Anti-vacuity test contract'`

## Ambiguities & stale docs

- The operator did not answer the D-X question before the formal plan request. The plan implements the orchestrator's recommendation, D-X1 (advisory lint plus documented visible form), and D-X3 is proposed as a follow-up ticket. The operator should confirm or redirect at approval.
- Unconfirmed: whether the 64 KiB-per-stream bound is acceptable, and whether 'named from the finding' is satisfied by <milestone>-<stage>-<assertion>-<n> naming.
- Under enforce: off with dangerouslyAllowAll, nothing prevents a session reading the artefact; this is accepted as the existing authority-file limit, pending operator confirmation.
- Whether a timed-out run can return the partial output read before the kill is left to the worker to report.

## Candidate knowledge updates

- gates.md: new section 'Kept output of failed contract commands' and the visible anti-vacuity form
- gates.md: swallowed-output as the sixth named contract gate
- child-containment.md: runs/contract-output joins the authority read-deny set
