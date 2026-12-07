---
state: done
state-note: "Delivered by mission m-7ecb5a in craigcode/kranz#271 on 2026-12-06 with no changes on top. The check reports nothing until the operator sets standardGates in the config."
title: Flag a plan whose contract leaves out the repository's standard gates
priority: 2
schedule: once
---

## Goal

A mission cannot end COMPLETE while failing a check the repository runs on every change. At plan approval the engine compares the contract's command assertions with a configured list of the repository's standard gates and says which ones the contract does not cover.

## Context

A mission's verdict is only as wide as its contract. The contract is drafted per ticket, and nothing checks it against what the repository's own CI requires.

Seen on this workspace on 2026-12-03, in two missions in a row. Each ended COMPLETE with every assertion passing, and each carried a defect that a standard check caught afterwards:

- m-e031f3 (13 of 13 assertions, full workspace suite included): a doc comment that fails `cargo doc` with warnings denied, a test helper that is dead code on Windows, and a test that left a directory behind in the temp folder. CI rejected all three.
- m-bb5321 (12 of 12 assertions): its contract ran `cargo fmt`, `cargo clippy` and filtered tests, never the whole workspace suite. It added a contract gate and left two existing tests that assert the exact gate ladder failing. It also failed the strict doc build.

`AGENTS.md` names the full-gate suite for this repository. CI adds more: the strict documentation build, a temp-directory leftover check, and platform jobs. None of that is visible to the engine at approval.

The approval-time contract lint already runs named gates over the contract (`vacuous-filter`, `wrong-polarity`, `host-shell-syntax`, `passes-on-base`, `env-sensitive`, `swallowed-output`) and records a `gate.result` for each.

## D-X operator decision (DECIDED 2026-12-06: D-X1)

The operator chose D-X1: advisory. A new named contract gate records which configured gates are missing and shows them at approval, and the operator can approve anyway. The options are kept for the record.

What happens when a plan's contract does not cover a configured standard gate?

- D-X1: advisory. A new named contract gate records which configured gates are missing and shows them at approval. The operator can approve anyway.
- D-X2: blocking unless waived. Approval is refused until the contract covers each configured gate, or the operator waives a named gate for this plan with a recorded reason.
- D-X3: the engine appends the configured gates to every contract as final-gate command assertions, so they always run. Simplest for the operator, but it changes an approved contract's content and adds cost to every mission, including documentation-only ones.

## Scoping answers

- The list of standard gates is operator configuration, not something the engine guesses. Add a config key that holds the commands, global or per repository. An empty or absent list means the check reports nothing.
- This is an approval-time evidence check. Do not change how plans are drafted, and do not touch `prompts.rs` or `knowledge.rs`: the positioning freeze applies.
- Matching a contract command to a configured gate needs a stated rule. Start with normalised command equality, and allow the contract command to wrap the gate in the documented anti-vacuity form. Say plainly in the design note what does not match.
- A filtered test command does not cover an unfiltered one. `cargo test -p kranz-engine --lib foo_` does not satisfy `cargo test --workspace`.
- Record the result as a `gate.result` like the other named contract gates. Contract files change additively only.
- A gate that cannot run on the mission's host (a Windows-only job) is out of scope. The check covers commands the contract could run.
- Flag in the design note whether the same comparison should run again at the final gate, in case a revision removed an assertion.

## Acceptance hints

- A test: with `cargo test --workspace` configured as a standard gate, a plan whose contract has only filtered test commands gets a finding that names the missing gate.
- A test: a plan whose contract includes the configured command, bare or in the anti-vacuity form, gets no finding.
- A test: no configured list produces no finding and no new `gate.result` failure.
- The D-X outcome has its own test: approve-anyway for D-X1, refusal and a recorded waiver for D-X2, or the appended assertions for D-X3.
- Anti-vacuity: the test filter matches only the new tests.
- The existing ladder tests in `mission_test.rs` are updated for the new gate in the same change.
