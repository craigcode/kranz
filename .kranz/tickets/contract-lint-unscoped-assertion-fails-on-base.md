---
title: Warn at approval when an unscoped work assertion cannot pass at the first milestone
priority: 2
schedule: once
---

## Goal

Contract lint names, at approval time, a command assertion that is due at every milestone but depends on work a later milestone delivers. The operator sees it before the mission spends anything.

## Context

Mission m-a3eef5 (2026-12-07) was abandoned after milestone 1 at $9.03. Its contract had an anti-vacuity assertion with no milestone scope. One clause required a test function that the plan placed in milestone 2. An assertion with no scope is due at every milestone (`is_due` in `crates/engine/src/contract_scope.rs`), so it failed at milestone 1 validation and could never pass there. The orchestrator judged it author-broken and blocked. An approved contract is frozen, so the only way out was to abandon and re-plan.

Contract lint (`crates/engine/src/contract_lint.rs`) already runs each command assertion once on the base tree. It did not flag this assertion: failing on base is what a work assertion is expected to do. The lint has no check that joins that result with the assertion's scope and the number of milestones.

`contract-assertion-repair` would let an operator correct such an assertion mid-flight. This ticket is the cheaper guard in front of it.

## Scoping answers

- Add a named lint gate. It fires for a command assertion that has no milestone scope and fails on base, in a plan with more than one milestone. The message says the assertion is due at every milestone, so milestone 1 alone must satisfy it, and that the fix is to scope it to the milestone that delivers the work.
- Advisory, like the other lint gates: it is shown in the plan and never blocks approval. The lint cannot prove that milestone 1 does not satisfy the assertion, so a false positive is possible and the operator decides.
- Deterministic. It reads the lint outcome, the scope and the milestone count. No model judgement.
- An assertion that passes on base is not flagged by this gate. An assertion scoped to an unknown milestone title is treated as unscoped, as `is_due` treats it.
- Do not change the planner prompt: `prompts.rs` is frozen.
- Document the gate in the knowledge note that lists the named lint gates.

## Acceptance hints

- A test: a two-milestone plan with an unscoped command assertion that fails on base produces the finding, and the finding names the assertion.
- A test: the same assertion scoped to the last milestone produces no finding.
- A test: a one-milestone plan produces no finding.
- A test: an unscoped assertion that passes on base produces no finding from this gate.
- Anti-vacuity: the test filter matches only the new tests.
