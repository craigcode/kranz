# Mission report — m-33dbc5

**Goal:** When a contract command assertion fails in a milestone validation round for a reason no worker can fix (it could not start, the shell rejected it, or it fails with the same failure digest after a fix cycle meant to address it), the milestone blocks for the operator with the evidence attached and no fix feature is created; the orchestrator's commandBroken judgement also works in milestone rounds for command assertions only; product findings still become fix features.

Branch `kranz/mission-m-33dbc5` (from `main`). Plan of record: [plan.md](plan.md).

## The plan

2 milestones, 7 features, gated by 13 contract assertions (11 command, 2 judgement).

1. **Deterministic harness-fault triggers block milestone rounds with evidence**
   - Pure harness-fault trigger module — Context: kranz is a Rust workspace; the engine crate is crates/engine (package kranz-engine).
   - Wire harness-fault triggers into the milestone validation round — Context: crates/engine/src/orchestrator.rs, `MissionEngine` milestone validation round.
   - End-to-end mission tests for the deterministic triggers — Context: crates/engine/tests/mission_test.rs holds the engine's end-to-end mission tests, built on a MockBackend with scripted replies.
2. **Judgement and product-finding routes proven end to end and documented**
   - End-to-end tests for commandBroken in milestone rounds and product findings — Context: crates/engine/tests/mission_test.rs holds the engine's end-to-end mission tests, built on a MockBackend with scripted replies.
   - Document the milestone-round harness-fault rule and file the contract-repair follow-up — Context: the engine now blocks milestone validation rounds on harness faults.

**Chosen approach:** Extend the one existing escalation.
**Elapsed:** 2h 11m 11s
**Tokens:** 806 in / 247877 out / 31118471 cache read / 1383611 cache write
**Cost:** $15.91 actual vs $6.06–$39.78 estimated (expected $18.10)
**Interventions:** 0 (0 steers, 0 grant decisions, 0 revision rulings, 0 operator unblocks)

## Workspace
- **Isolation:** `worktree`
- **Worker/validator cwd:** `/var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-wt-8fc3563e44c243a57868260c-m-33dbc5-_integration`
- **Sandbox:** worker `off`; scrutiny `off`; functional `off`
- **Provider:** local-worktree (source isolation) · template: worktree · no workspace contract
- **Workspace contract:** no workspace contract (source isolation only)
- **Preflight:** preflight: 2 issue(s): [warn] command assertion [a8] runs `cargo test` without anti-vacuity (`ok. [1-9]`); a zero-test filter would pass vacuously; [warn] command assertion [a11] uses '!', which was n… [truncated]

## What shipped

### Milestone 1 — Deterministic harness-fault triggers block milestone rounds with evidence ✅

- ✅ **Pure harness-fault trigger module** — 3 runs, 2 respawns
  Context: kranz is a Rust workspace; the engine crate is crates/engine (package kranz-engine).
  - `a2b5aed` [f-1-1] add pure harness-fault trigger module for contract command assertions
  - `0d613b2` [f-1-1] fix clippy dead-code warnings and apply cargo fmt
  - `cebfa73` [f-1-1] rename test var to avoid secret-scan false positive
  - `ace469e` [f-1-1] rename test var to fully drop flagged "token" substring
  - ✓ shell_rejected is true for dash and bash-as-sh syntax-error stderr with exit 2 and for cmd 'was unexpected at this time.', and false for exit 127 not found, exit 9009 not recognized, program exit 2 output, and unprefixed 'syntax error' text
  - ✓ immediate_trigger returns CouldNotStart for could_not_start results, ShellRejected for shell rejections, None for passed, timed-out and ordinary failures
  - ✓ same_failure_after_fix is true only with a prior equal-digest validation result for the same milestone and assertion, followed by a finding naming the assertion, followed by fixfeature.created for that milestone; false for different digest, no finding, no fix feature, or another milestone
  - ✓ tag_command_assertion_findings tags only empty-class findings whose trimmed subject is a command assertion id
  - ✓ harness_fault_block_reason names every assertion id, its trigger, exit code or could-not-start marker, an output tail cut to at most 800 bytes on a char boundary, the word evidence, that no fix feature was created, and the operator options (re-plan with corrected contract because kranz revise cannot change an approved assertion's command, or kranz abandon)
  - ✓ cargo test -p kranz-engine --lib contract_command_triggers:: reports at least 8 passing tests
- ✅ **Wire harness-fault triggers into the milestone validation round** — 1 run
  Context: crates/engine/src/orchestrator.rs, `MissionEngine` milestone validation round.
  - `03df113` [f-1-2] wire harness-fault triggers into the milestone validation round
  - `a28d7c6` [f-1-2] apply cargo fmt
  - ✓ milestone-round findings whose trimmed subject is a due command assertion id carry class command-assertion in their validation.finding events; other findings keep their class
  - ✓ a round with a failing due command result that is could-not-start, shell-rejected, or same-digest-after-fix blocks the milestone with BlockCause::ContractBug and the harness_fault_block_reason text, without a convert_findings turn and without fixfeature.created
  - ✓ a triggered round with additional product findings still blocks whole with zero fix features
  - ✓ the milestone-round Escalate arm blocks with BlockCause::ContractBug and an evidence-bearing reason naming the escalated assertion
  - ✓ the convert_findings prompt string, runner.rs and permissions.rs are unchanged
  - ✓ existing tests filtered by findings::, command_broken and validation_round still pass
- ✅ **End-to-end mission tests for the deterministic triggers** — 1 run
  Context: crates/engine/tests/mission_test.rs holds the engine's end-to-end mission tests, built on a MockBackend with scripted replies.
  - `9f3d2ce` [f-1-3] add e2e tests for deterministic harness-fault triggers
  - ✓ harness_fault_trigger1_cannot_start_blocks_milestone_without_fix_features passes: Blocked, ContractBug, reason names a-1 and contains evidence, zero fixfeature.created, fix_cycles 0
  - ✓ harness_fault_trigger1_shell_rejected_blocks_milestone_without_fix_features passes with the reason containing exit code 2
  - ✓ harness_fault_trigger2_same_digest_after_fix_blocks_after_one_cycle passes: blocked after exactly one fix cycle with cap 3, equal digests across the two rounds, reason names a-1
- ✅ **End-to-end test: a triggered round with an extra product finding blocks whole** *(fix)* — 1 run
  Context: crates/engine/tests/mission_test.rs holds the engine's end-to-end mission tests, built on a MockBackend with scripted replies.
  - `0f88bcb` [ms-1-fix-1-1] add e2e test for mixed harness-fault + product finding round
  - ✓ harness_fault_trigger1_mixed_round_with_product_finding_blocks_whole passes: one round with a could-not-start a-1 finding plus a product finding ends Blocked with the ContractBug cause, the reason names a-1 and contains evidence, there are zero fixfeature.created events, and fix_cycles is 0
  - ✓ both findings appear as validation.finding events, the a-1 finding with class command-assertion and the product finding with an empty class
  - ✓ cargo test -p kranz-engine --test mission_test harness_fault_trigger1_ reports at least 3 passing tests

### Milestone 2 — Judgement and product-finding routes proven end to end and documented ✅

- ✅ **End-to-end tests for commandBroken in milestone rounds and product findings** — 1 run
  Context: crates/engine/tests/mission_test.rs holds the engine's end-to-end mission tests, built on a MockBackend with scripted replies.
  - `c975225` [f-2-1] add e2e tests for commandBroken judgement in milestone validation rounds
  - ✓ harness_fault_judgement_command_broken_escalates_in_milestone_round passes: Blocked, ContractBug, reason names a-1 with evidence, zero fix features, finding class command-assertion
  - ✓ harness_fault_judgement_command_broken_refused_for_product_finding passes: no block, one fix cycle, mission completes
  - ✓ harness_fault_product_finding_beside_passing_command_creates_fix_feature passes: fix feature created and mission completes
  - ✓ all tests matching harness_fault_ and command_broken pass together
- ✅ **Document the milestone-round harness-fault rule and file the contract-repair follow-up** — 1 run
  Context: the engine now blocks milestone validation rounds on harness faults.
  - `2b0ab58` [f-2-2] document milestone-round harness-fault rule and file contract-repair ticket
  - ✓ gates.md describes command-assertion tagging of milestone findings, both deterministic triggers grounded in contract.command.result (with command-not-found excluded and why), whole-round blocking, the evidence in the block, unchanged product-finding accounting, and the revision limitation
  - ✓ the description matches the implemented behaviour in contract_command_triggers.rs and orchestrator.rs
  - ✓ a ticket .kranz/tickets/contract-assertion-repair.md exists with front matter matching existing tickets and describes the follow-up
  - ✓ no Rust source file changes in this feature
- ✅ **Register contract_command_triggers.rs in gates.md freshness front matter** *(fix)* — 1 run
  Context: docs/knowledge/validation/gates.md is a knowledge-vault note with YAML front matter (lines 1-71).
  - `85e911a` [ms-2-fix-1-1] register contract_command_triggers.rs in gates.md freshness front matter
  - ✓ gates.md front matter lists crates/engine/src/contract_command_triggers.rs under verified_against, along with findings.rs and reducer.rs if they were missing, and orchestrator.rs is still listed
  - ✓ last_verified equals the UTC date of the change, and a matching 'Rechecked <date> (UTC)' paragraph names contract_command_triggers.rs, orchestrator.rs, findings.rs and reducer.rs
  - ✓ cargo test -p kranz-engine --lib knowledge:: passes and the front matter still parses
  - ✓ only docs/knowledge/validation/gates.md changes in this feature

## Validation history

### ms-1 round 1 — Deterministic harness-fault triggers block milestone rounds with evidence

- [minor] f-1-2: a triggered round with additional product findings still blocks whole with zero fix features — No test in the diff exercises a validation round where a harness-fault-triggering command assertion and a distinct product (non-command) finding appear together. The new e2e tests (harness_fault_trigg… [truncated]

Disposition: 1 fix feature(s) created.

### ms-1 round 2 — Deterministic harness-fault triggers block milestone rounds with evidence

No findings.

### ms-2 round 1 — Judgement and product-finding routes proven end to end and documented

- [minor] f-2-2 / docs/knowledge/validation/gates.md freshness tracking — The new 'Harness-fault blocks in milestone rounds' section (gates.md:693-739) cites crates/engine/src/contract_command_triggers.rs by path three times (tag_command_assertion_findings, immediate_trigge… [truncated]

Disposition: 1 fix feature(s) created.

### ms-2 round 2 — Judgement and product-finding routes proven end to end and documented

No findings.

## Contract outcomes

- ✅ **[a1]** The pure harness-fault trigger logic passes its unit tests: could-not-start and shell-syntax rejections (sh and cmd forms) are triggers, while ordinary non-zero exits, command-not-found 127/9009 and timeouts are not; same-digest-after-fix is detected only when a prior round for the same milestone and assertion recorded an equal digest, a finding naming that assertion and a later fixfeature.created; the class-tagging helper tags only findings whose trimmed subject is a command assertion id and never overwrites a non-empty class; the block reason names each assertion, its exit code or could-not-start marker, an output tail, and the operator's options. *(command: `out=$(cargo test -p kranz-engine --lib contract_command_triggers:: 2>&1); s=$?; printf '%s\n' "$out" | tail -n 60; [ $s -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([6-9]|[1-9][0-9]+) passed'`)*
- ✅ **[a2]** A mission whose command assertion cannot start, and a mission whose command assertion the shell rejects with a syntax error, each end with the milestone blocked (contract-bug cause) in the first validation round, the block reason naming the assertion and carrying its evidence, zero fixfeature.created events, and fix_cycles 0. *(command: `out=$(cargo test -p kranz-engine --test mission_test harness_fault_trigger1_ 2>&1); s=$?; printf '%s\n' "$out" | tail -n 60; [ $s -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'`)*
- ✅ **[a3]** A mission whose command assertion fails with an ordinary exit, gets exactly one fix cycle, and then fails again with an equal failure digest ends blocked after that one cycle (fix_cycles 1 with a cap of 3), with exactly one cycle of fix features created and the block reason naming the assertion. *(command: `out=$(cargo test -p kranz-engine --test mission_test harness_fault_trigger2_ 2>&1); s=$?; printf '%s\n' "$out" | tail -n 60; [ $s -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9][0-9]* passed'`)*
- ✅ **[a4]** In a milestone round whose command assertions all pass, an ordinary product finding still becomes a fix feature and the mission completes after the fix; the milestone never blocks. *(command: `out=$(cargo test -p kranz-engine --test mission_test harness_fault_product_ 2>&1); s=$?; printf '%s\n' "$out" | tail -n 60; [ $s -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9][0-9]* passed'`)*
- ✅ **[a5]** In a milestone round, the orchestrator's commandBroken answer escalates a failing command assertion to the operator (milestone blocked, contract-bug cause, assertion named, zero fix features), and the same answer naming a product finding is refused and routed to a fix feature. *(command: `out=$(cargo test -p kranz-engine --test mission_test harness_fault_judgement_ 2>&1); s=$?; printf '%s\n' "$out" | tail -n 60; [ $s -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'`)*
- ✅ **[a6]** The pre-existing commandBroken behaviour still holds: the final-gate escalation blocks without a fix cycle, and a non-command finding marked commandBroken is refused and becomes a fix feature. *(command: `out=$(cargo test -p kranz-engine --test mission_test command_broken 2>&1); s=$?; printf '%s\n' "$out" | tail -n 60; [ $s -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'`)*
- ✅ **[a7]** The findings-conversion unit tests still pass (partial waivers, partial fix features, full waivers, fix-id cycles). *(command: `out=$(cargo test -p kranz-engine --lib findings:: 2>&1); s=$?; printf '%s\n' "$out" | tail -n 40; [ $s -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9][0-9]* passed'`)*
- ✅ **[a8]** The whole engine mission test suite passes, so fix-cycle accounting, caps, tier escalation and final-gate flows for product findings are unchanged. *(command: `cargo test -p kranz-engine --test mission_test`)*
- ✅ **[a9]** The engine crate is clippy-clean with warnings denied, across all targets. *(command: `cargo clippy -p kranz-engine --all-targets -- -D warnings`)*
- ✅ **[a10]** The workspace is rustfmt-clean. *(command: `cargo fmt --all -- --check`)*
- ✅ **[a11]** The change adds no worker capability and no prompt routing: the conversion-turn prompt text in findings.rs is unchanged, and permissions.rs and runner.rs are untouched. *(command: `! git diff $KRANZ_BASE_SHA -- crates/engine/src/findings.rs | grep -E '^[-+][^-+].*(For each finding decide|ONLY for a finding|commandBroken escalates the finding)' && git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/permissions.rs crates/engine/src/runner.rs`)*
- ✅ **[a12]** A harness-fault milestone block gives an operator enough to act without reading the event log: for every assertion it names the assertion id, the trigger (could not start / shell rejected / same failure after a fix / orchestrator judgement), the exit code or start error, a bounded output tail, and it states the options truthfully. Those options are to correct the contract (and that `kranz revise` cannot yet change an approved assertion's command, so this means re-planning with a corrected contract) or to abandon. It also states that no fix feature was created. *(agent judgement)*
- ✅ **[a13]** docs/knowledge/validation/gates.md accurately describes the milestone-round harness-fault rule: both deterministic triggers grounded in contract.command.result, the command-assertion class tagging that admits commandBroken in milestone rounds, mixed rounds blocking whole, the evidence in the block, and the revision limitation; a follow-up ticket for contract assertion repair exists. *(agent judgement)*

All assertions passed at the final contract gate (waivers, if any, appear in the validation history).
