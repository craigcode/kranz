---
title: Let an operator correct a harness-broken assertion's command through an audited revision
priority: 2
schedule: once
blocked-by: [harness-fault-findings-block-milestone]
---

## Goal

When a milestone blocks with `BlockCause::ContractBug` because a command
assertion is a harness fault (it could not start, the shell rejected it, or
it fails with the same failure digest after a fix cycle meant to address
it), let the operator correct that assertion's `command` through an
audited revision, instead of the only path being abandon-and-re-plan.

## Context

`ensure_contract_extends` in [reducer.rs](../../crates/engine/src/reducer.rs)
refuses any `plan.revised` that changes an approved assertion's `statement`,
`check`, `command`, `negative_control`, `milestone`, or `timeout_secs` —
the contract is frozen once approved, by design. The harness-fault block's
`harness_fault_block_reason`
([contract_command_triggers.rs](../../crates/engine/src/contract_command_triggers.rs))
tells the operator their only options are to correct the contract — which
today means abandoning the mission and re-planning with a corrected
contract — or abandon outright. A mission that is otherwise correct and
mid-flight loses all of its completed milestone state to fix one broken
assertion command.

See the `## Harness-fault blocks in milestone rounds` section of
[gates.md](../../docs/knowledge/validation/gates.md) for the rule this
ticket follows up on.

## Scoping answers

- The frozen-contract invariant (`ensure_contract_extends`) must stay
  operator-only and audited: no worker, validator, or orchestrator judgement
  may change an approved assertion's command. Any repair path added here is
  a second, narrower door for a human to walk through deliberately, not a
  relaxation of the invariant workers and the orchestrator are bound by.
  The event log already means "plan.revised" is audited; a mechanism here
  must be held to at least that bar.
- Scope is limited to the `command` field of an assertion that a milestone
  has already blocked for as a contract bug. It is not a general unlock for
  editing arbitrary approved-contract fields.

## Acceptance hints

- An operator-initiated repair of a blocked assertion's command is a
  distinct, explicitly-audited event in the log — not a side effect of an
  ordinary `plan.revised`.
- `ensure_contract_extends` continues to refuse command changes to any
  assertion that is not under an active harness-fault block.
- After a repair, the milestone round can be retried and the fix-cycle /
  harness-fault accounting for that assertion starts clean.
