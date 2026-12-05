---
title: Let the orchestrator see why a contract command failed
priority: 2
schedule: once
---

## Goal

When a contract command fails, the orchestrator can name what failed before it decides between a fix feature, a waiver and an escalation. It no longer diagnoses a failure from a tail that leaves out the failing test names.

## Context

`gate-keep-failed-command-output` keeps a scrubbed tail of a failed contract command's stdout and stderr under the mission's `runs/contract-output/` directory. Its stated aim was that the orchestrator, a fix worker and the operator can see what failed without re-running the command.

As built, only the operator can read that file. The read, edit and write deny for `.kranz/missions/**/runs/contract-output/**` sits in `AUTHORITY_DENY` in `crates/engine/src/permissions.rs`, which is folded into every role's deny set, the orchestrator's included. The sandbox read-deny set (`authority_read_deny_dirs` in `crates/engine/src/sandbox.rs`) names the same directory. The reason recorded there is sound for a worker or validator: a session that swallowed its own command output should not be able to read it back.

Seen on this workspace on 2026-12-04, in m-8b9251. The final-gate run of `cargo test -p kranz-engine --lib` failed. The orchestrator's finding carried a short tail and a pointer to the kept file. Its own decision record says it could not read the file (access denied) and had not seen the name of a failing test. It then judged the command author-broken and blamed where the harness puts temp files. The kept file named the failing tests: the `work::tests::drain_queue_*` and reviewer-independence tests, which run whole missions and were blocked by the mission's own new disk floor on a nearly full disk. That was a defect in the change, not in the command.

A finding already carries `commandOutcome` (exit code, timeout, artefact reference) and a `contract.command.result` event carries a failure digest and a 4 KiB tail of each stream.

## D-X operator decision (DECIDED 2026-12-05: D-X1)

How does the orchestrator get the detail? The operator chose D-X1: the engine puts the failing detail in the finding, and the read deny stays as it is for every role. The options are kept for the record.

- D-X1: the engine puts it in the finding. For a failed command the engine extracts the names of failed tests and the first panic or error lines from the kept output, scrubbed and bounded, and adds them to the finding's evidence. The orchestrator never reads the file. The deny stays as it is for every role.
- D-X2: the orchestrator may read the kept output. Lift the deny for the orchestrator role only, in the agent permission rules and in the sandbox read-deny set. Worker and validator sessions stay denied.
- D-X3: both.

## Scoping answers

- The kept output is produced by a command a worker may have written, so it is untrusted text. Whatever reaches the orchestrator stays scrubbed and size-bounded, and is framed as command output, not as instructions. Read `docs/knowledge/validation/child-containment.md` before widening any read.
- Do not widen what a worker or validator can read. The reason the deny exists for those roles still holds.
- The extraction is the engine's, deterministic, and knows the `cargo test` failure format first. Output it does not recognise falls back to the last lines, as now. Say in the design note which formats are recognised.
- This is evidence for a decision the engine already asks for. Do not change the orchestrator's prompts beyond the evidence it is shown, and do not touch `prompts.rs` or `knowledge.rs` beyond that: the positioning freeze applies.
- Contract files change additively only.

## Acceptance hints

- A test: a final-gate command that fails with two named failing tests after a long run of passing lines produces a finding whose evidence names both tests.
- A test: a secret in the failing output does not reach the finding evidence or the orchestrator.
- A test: output in an unrecognised format still produces a bounded tail and no panic.
- The existing `output_artefact_deny_*` tests still pass unchanged for every role, the orchestrator's included.
- Anti-vacuity: the test filter matches only the new tests.
