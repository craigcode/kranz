# Research — m-33dbc5

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- .kranz/tickets/harness-fault-findings-block-milestone.md
- .kranz/tickets/contract-check-results-recorded.md
- docs/knowledge/decisions/positioning-governance-evidence-layer.md
- docs/knowledge/validation/gates.md
- crates/engine/src/findings.rs
- crates/engine/src/command_result.rs
- crates/engine/src/command_exec.rs
- crates/engine/src/contract_shell.rs
- crates/engine/src/orchestrator.rs
- crates/engine/src/orchestrator/finalization.rs
- crates/engine/src/reducer.rs
- crates/engine/tests/mission_test.rs
- crates/cli/src/cli.rs

## External sources

- repository read-only inspection at main 36175a98

## Facts

- commandBroken is honoured only for findings with class command-assertion — `crates/engine/src/findings.rs:181-191`
- Only the final gate sets class command-assertion; the milestone-round Escalate arm is documented as practically unreachable — `crates/engine/src/orchestrator/finalization.rs:359,377; crates/engine/src/orchestrator.rs:7095-7113`
- Milestone rounds emit one contract.command.result per due command with could_not_start, exit code, tails and failure_digest — `crates/engine/src/orchestrator.rs:6458-6469; crates/engine/src/command_result.rs:167-215`
- A check=command assertion with no command records a could-not-start result in milestone rounds — `crates/engine/src/orchestrator.rs:6189-6196; command_result.rs:219`
- could_not_start covers only sandbox-wrap or spawn failure; shell parse errors are an exit code plus stderr — `crates/engine/src/command_exec.rs:1585-1652`
- Contract shells are sh everywhere except Windows contained/no-Git paths, which use cmd — `crates/engine/src/contract_shell.rs:103-117`
- plan.revised cannot change an approved assertion's command — `crates/engine/src/reducer.rs:1096-1118 ensure_contract_extends`
- Contract-bug blocks already use BlockCause::ContractBug — `crates/engine/src/types.rs:41; finalization.rs:982`

## Ambiguities & stale docs

- The ticket says the operator can fix the contract through a revision, but ensure_contract_extends forbids changing an approved assertion; the plan states this truthfully in the block message and files contract-assertion-repair as a follow-up (my recommendation (a); the human did not answer, so planner defaults were applied)
- 'Shell rejected it' is interpreted as shell parse errors only; command-not-found 127/9009 is excluded because the missing program may be the mission's own deliverable, and is still caught by the same-digest trigger after one cycle (planner default)
- A triggered round blocks whole even when it also has product findings, matching how Escalate already supersedes fix/waive (planner default)
- Triggers act on the recorded result even if the validator filed the failure under another subject, but only in rounds that produced findings (planner default)
- Deterministic triggers are scoped to milestone rounds; final-gate commandBroken is unchanged (planner default)

## Candidate knowledge updates

- docs/knowledge/validation/gates.md: milestone-round harness-fault blocks (delivered by the docs feature)
- docs/knowledge/glossary.md: 'harness fault' — a contract command failure no worker can fix (could not start, shell rejected, same digest after fix)
