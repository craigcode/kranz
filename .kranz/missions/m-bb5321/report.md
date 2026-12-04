# Mission report — m-bb5321

**Goal:** When a contract command assertion fails, at a validation round or at the final gate, the engine keeps a scrubbed, size-bounded tail of the command's stdout and stderr. The tail is stored as an uncommitted artefact under the mission's runs/contract-output/ directory that worker and validator sandboxes cannot read. The engine-written finding records the exit status or signal, whether the time limit was hit, and the artefact path. A new advisory contract-lint gate steers authors away from assertion forms that swallow their own output.

Branch `kranz/mission-m-bb5321` (from `main`). Plan of record: [plan.md](plan.md).

## The plan

3 milestones, 10 features, gated by 12 contract assertions (11 command, 1 judgement).

1. **Failed contract command output is kept as a scrubbed artefact that sandboxes cannot read**
   - Keep a 64 KiB tail per stream for contract commands — Context: Kranz is a Rust workspace.
   - Write failed command output to runs/contract-output/ — Context: Kranz engine (Rust, crates/engine).
   - Deny sandbox reads of runs/contract-output/ — Context: Kranz engine (Rust).
2. **Findings carry the command outcome and point at the kept output**
   - Add commandOutcome to Finding and artefactRef to the command result, sweeping every literal — Context: Kranz engine (Rust).
   - Wire kept output and command outcome into the final gate — Context: Kranz engine (Rust).
   - Wire kept output and command outcome into validation rounds — Context: Kranz engine (Rust).
   - End-to-end mission tests for kept failed command output — Context: Kranz engine (Rust).
3. **Contract lint steers authors to visible output, and the docs describe where failed output is kept**
   - Advisory swallowed-output named contract gate — Context: Kranz engine (Rust).
   - Document kept failed output, the visible anti-vacuity form, and recheck knowledge notes — Context: Kranz repo docs.

**Chosen approach:** Build on the contract.command.result event that m-59089f already added.
**Elapsed:** 147h 50m 22s
**Tokens:** 1196 in / 331328 out / 49306853 cache read / 1721387 cache write
**Cost:** $23.13 actual vs $10.36–$68.28 estimated (expected $31.45)
**Interventions:** 0 (0 steers, 0 grant decisions, 0 revision rulings, 0 operator unblocks)

## Workspace
- **Isolation:** `worktree`
- **Worker/validator cwd:** `/var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-wt-8fc3563e44c243a57868260c-m-bb5321-_integration`
- **Sandbox:** worker `off`; scrutiny `off`; functional `off`
- **Provider:** local-worktree (source isolation) · template: worktree · no workspace contract
- **Workspace contract:** no workspace contract (source isolation only)
- **Preflight:** preflight: clear — no advisory issues recorded

## What shipped

### Milestone 1 — Failed contract command output is kept as a scrubbed artefact that sandboxes cannot read ✅

- ✅ **Keep a 64 KiB tail per stream for contract commands** — 2 runs, 1 respawn
  Context: Kranz is a Rust workspace.
  - `8b89a03` [f-1-1] keep a 64 KiB raw tail per stream for contract commands
  - `8dd3c4f` [f-1-1] fmt fix and silence dead_code for long-tail fields
  - ✓ A contract command that prints more than 64 KiB has stdout_long_tail ending with its last printed line and no longer than 64 KiB
  - ✓ stderr_long_tail holds stderr separately from stdout
  - ✓ Existing output, stdout_tail and stderr_tail are unchanged (still bounded at 1500 chars)
  - ✓ Merge-gate and other non-contract callers of the bounded runner keep their existing bound
- ✅ **Write failed command output to runs/contract-output/** — 1 run
  Context: Kranz engine (Rust, crates/engine).
  - `6cdd771` [f-1-2] write failed contract command output to runs/contract-output/
  - ✓ write_failed_output creates runs/contract-output/<milestone>-<stage>-<assertion>-<n>.log and returns that mission-relative path
  - ✓ The stored file contains the failing line and the exit status
  - ✓ A secret-shaped string straddling the cut is absent from the stored file (scrub before bound)
  - ✓ Each stream body is at most 64 KiB and keeps the end
  - ✓ A repeated write never overwrites an earlier file
  - ✓ Hostile assertion ids cannot escape the directory
- ❌ **Deny sandbox reads of runs/contract-output/** — 3 runs, 2 respawns
  Context: Kranz engine (Rust).
  - `ec74fd5` [f-1-3] checkpoint (engine commit)
  - `fa7183f` [f-1-3] mask runs/contract-output itself, not its parent runs/
  - `121435f` [f-1-3] cargo fmt

### Milestone 2 — Findings carry the command outcome and point at the kept output ✅

- ✅ **Add commandOutcome to Finding and artefactRef to the command result, sweeping every literal** — 1 run
  Context: Kranz engine (Rust).
  - `687dfef` [f-2-1] add commandOutcome to Finding and artefactRef to ContractCommandResult
  - ✓ Finding has an optional camelCase commandOutcome field that is omitted from JSON when None
  - ✓ Old finding JSON deserializes unchanged
  - ✓ Validator-supplied commandOutcome is discarded
  - ✓ ContractCommandResult has an optional artefactRef that is omitted when None
  - ✓ The whole workspace builds with all targets
- ❌ **Wire kept output and command outcome into the final gate** — 3 runs, 2 respawns
  Context: Kranz engine (Rust).
  - `4764d9f` [f-2-2] checkpoint (engine commit)
  - `40daaf2` [f-2-2] fix final-gate kept-output tests and add fix-spec artefact coverage
- ✅ **Wire kept output and command outcome into validation rounds** — 2 runs, 1 respawn
  Context: Kranz engine (Rust).
  - `2f15378` [f-2-3] checkpoint (engine commit)
  - `a15b163` [f-2-3] add validation-round coverage for kept output and command outcome
  - ✓ A failing due validation-round command writes a contract-output artefact referenced from its contract.command.result event
  - ✓ A validator finding naming that assertion is emitted with the engine-written commandOutcome for it
  - ✓ A finding naming a different or passing assertion has no commandOutcome
  - ✓ Not-due failures record artefactRef on the event only
  - ✓ run_contract_commands_for_validation stays an associated fn with no self receiver
- ✅ **End-to-end mission tests for kept failed command output** — 2 runs, 1 respawn
  Context: Kranz engine (Rust).
  - `c0f2545` [f-2-4] checkpoint (engine commit)
  - `cbf5386` [f-2-4] fix orchestrator script sync in contract_output_validator_finding_gets_outcome
  - ✓ A deliberately failing final-gate assertion produces a finding with exit status and an artefactRef to a stored tail containing the failing line
  - ✓ A command exceeding its time limit produces a finding with timedOut true and 'timed out' in evidence
  - ✓ A secret-shaped string is scrubbed in the stored artefact
  - ✓ Only the validator finding naming the failing assertion gets commandOutcome
  - ✓ No runs/ file is tracked by git

### Milestone 3 — Contract lint steers authors to visible output, and the docs describe where failed output is kept ✅

- ✅ **Advisory swallowed-output named contract gate** — 1 run
  Context: Kranz engine (Rust).
  - `8526aeb` [f-3-1] add advisory swallowed-output contract gate
  - ✓ swallowed-output flags the captured-but-unprinted form and the trailing quiet-grep form
  - ✓ swallowed-output passes the documented visible form and plain commands
  - ✓ The gate is advisory: it never refuses approval or adds a finding
  - ✓ Its verdict is recorded at approval (plan.md lint section) and at the final gate like the other named gates
- ✅ **Document kept failed output, the visible anti-vacuity form, and recheck knowledge notes** — 3 runs, 2 respawns
  Context: Kranz repo docs.
  - `a483944` [f-3-2] checkpoint (engine commit)
  - `ebc1909` [f-3-2] bump knowledge-vault last_verified for UTC day rollover
  - `d84f6af` [f-3-2] fix commandOutcome attribution claim in gates.md
  - ✓ gates.md describes where failed command output is kept, its bound, scrubbing, sandbox unreadability and the commandOutcome fields
  - ✓ gates.md and AGENTS.md rule 5 give the visible anti-vacuity form that keeps exit status and prints output, with the reason
  - ✓ gates.md lists swallowed-output among the named contract gates
  - ✓ knowledge-refresh exits 0
- ✅ **Reserve swallowed-output (and host-shell-syntax) as engine floor gate names for packs** *(fix)* — 1 run
  Context: Kranz engine (Rust).
  - `7029cca` [ms-3-fix-1-1] reserve swallowed-output and host-shell-syntax as engine floor gate names
  - ✓ A pack declaring a [[gate]] named swallowed-output fails to load with the reserved-name error
  - ✓ A pack declaring a [[gate]] named host-shell-syntax fails to load with the reserved-name error
  - ✓ A test asserts that every gate name contract_gates registers is in RESERVED_GATE_NAMES, so a future floor gate cannot be left out silently
  - ✓ Existing pack and contract_gates tests still pass

## Validation history

### ms-1 round 1 — Failed contract command output is kept as a scrubbed artefact that sandboxes cannot read

- [critical] a12 (anti-vacuity form in AGENTS.md rule 5 and gates.md) — a12 was included in the validation-contract subset I was asked to check for ms-1, but AGENTS.md rule 5 (around line 66) and docs/knowledge/validation/gates.md's 'Anti-vacuity test contract' section (l… [truncated]
- [major] a12 — AGENTS.md rule 5 (lines 66-74) still prescribes: `cargo test --workspace <filter> 2>&1 | grep -qE 'test result: ok\. [1-9]'`. docs/knowledge/validation/gates.md's 'Anti-vacuity test contract' section … [truncated]

Disposition: waived.
- a12 (anti-vacuity form in AGENTS.md rule 5 and gates.md): Out of scope for this checkpoint. a12 is a mission-wide agent-judgement assertion that is not tied to any milestone, and the approved plan gives this rewrite to feature f-3-2 in milestone 3, which is still pending. A fix-feature now would duplicate f-3-2. The final gate will judge a12 against the full mission diff anyway, so this waiver does not exempt it.
- a12: Same issue as the other a12 finding. The old pipe form is still in AGENTS.md rule 5 and gates.md because the rewrite is f-3-2's job in milestone 3, and f-3-2's spec covers exactly the suggested fix: the visible form, why it was replaced, and the m-7886d9 incident. The final gate will judge a12 against the full mission diff.

### ms-2 round 1 — Findings carry the command outcome and point at the kept output

- [major] a12 — AGENTS.md rule 5 still reads: "write test-gate checks as `cargo test --workspace <filter> 2>&1 | grep -qE 'test result: ok\. [1-9]'`" and docs/knowledge/validation/gates.md's "Anti-vacuity test contra… [truncated]

Disposition: waived.
- a12: Same as the a12 findings waived at ms-1. a12 is a mission-wide documentation assertion, and the approved plan gives the AGENTS.md rule 5 and gates.md rewrite to feature f-3-2 in milestone 3. f-3-2's spec covers exactly the suggested fix: the visible form, why the piped form was replaced, and the m-7886d9 incident. No milestone-2 feature touches docs, so a fix-feature now would duplicate f-3-2. The final gate still judges a12 against the full mission diff, so this waiver does not exempt it.

### ms-3 round 1 — Contract lint steers authors to visible output, and the docs describe where failed output is kept

- [major] f-3-1 / pack.rs RESERVED_GATE_NAMES collision guard — crates/engine/src/pack.rs:112-118 defines RESERVED_GATE_NAMES (used both at pack gate load, pack.rs:766, and at evaluator load, crates/engine/src/pack/evaluator.rs:110) to stop a standards pack from d… [truncated]

Disposition: 1 fix feature(s) created.

### ms-3 round 2 — Contract lint steers authors to visible output, and the docs describe where failed output is kept

- [minor] ms-3-fix-1-1: "Existing pack and contract_gates tests still pass" — The mission's validation contract [a8] runs `cargo test -p kranz-engine --lib -- command_result contract_gates contract_lint permissions findings`. Rust's multi-filter `cargo test` ORs these substring… [truncated]

Disposition: waived.
- ms-3-fix-1-1: "Existing pack and contract_gates tests still pass": This is about contract coverage, not a defect in the product. The contract was frozen at approval and cannot gain a pack filter now. The finding is also partly wrong: pack::tests::swallowed_output_name_is_reserved_for_packs does run under a7's `swallowed_output_` filter, so a contract assertion does check that the new reservation fails closed. The other two pack tests are not run by any assertion. They passed in the worker's evidence (pack 86/86), and the repo's merge gate runs `cargo test --workspace`, as the validator itself notes. A fix-feature cannot change what the frozen contract runs.

## Contract outcomes

- ✅ **[a1]** The workspace is rustfmt-clean. *(command: `cargo fmt --all --check`)*
- ✅ **[a2]** The whole workspace, tests included, passes clippy with warnings denied. *(command: `cargo clippy --workspace --all-targets -- -D warnings`)*
- ✅ **[a3]** Two layers keep a failed contract command's output. The bounded runner keeps up to the last 64 KiB of each stream. The engine writes those tails, scrubbed before they are cut, to a file named from milestone, stage and assertion under runs/contract-output/, never overwriting an earlier file. A secret-shaped string in the output does not appear in the stored file. *(command: `out=$(cargo test -p kranz-engine --lib failed_output_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a4]** runs/contract-output/ cannot be read by sandboxed sessions. It is in every sandbox profile's authority read-deny set (Seatbelt profile text, bwrap args, container masks) for the current and sibling missions. The agent permission deny list carries a Read deny for .kranz/missions/**/runs/contract-output/**. *(command: `out=$(cargo test -p kranz-engine --lib output_artefact_deny_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a5]** Finding has an additive optional commandOutcome field. A finding JSON written before this change still deserializes with commandOutcome absent. A finding without it serializes byte-identically to before. A validator cannot supply commandOutcome; the engine drops any it sends. *(command: `out=$(cargo test -p kranz-engine --lib finding_outcome_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a6]** End to end, five cases hold. (1) A deliberately failing final-gate command assertion produces a finding whose commandOutcome carries its exit code and whose artefactRef resolves to a file under runs/contract-output/ containing the failing line. (2) A command that exceeds its timeoutSecs produces a finding with timedOut true and evidence saying it timed out. (3) A secret-shaped string the command printed is scrubbed in the stored file. (4) A validator finding naming a failing command assertion gets the engine-written commandOutcome for that assertion and not for another. (5) The contract.command.result event carries the same artefactRef. *(command: `out=$(cargo test -p kranz-engine --test mission_test contract_output_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a7]** The advisory swallowed-output named contract gate flags two kinds of assertion: one whose captured output is never printed (an out=$(...) form), and one whose last pipeline stage is a quiet grep with nothing printed. It passes the documented visible form, which prints the captured output and keeps the exit status. It never refuses approval or adds findings. *(command: `out=$(cargo test -p kranz-engine --lib swallowed_output_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a8]** Existing command-result, contract-gate, contract-lint, permission and findings unit tests still pass. *(command: `out=$(cargo test -p kranz-engine --lib -- command_result contract_gates contract_lint permissions findings 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a9]** docs/knowledge/validation/gates.md describes where failed contract command output is kept (runs/contract-output/) and names the swallowed-output gate. *(command: `grep -q 'runs/contract-output/' docs/knowledge/validation/gates.md && grep -q 'swallowed-output' docs/knowledge/validation/gates.md && grep -q 'commandOutcome' docs/knowledge/validation/gates.md`)*
- ✅ **[a10]** No knowledge note is stale or unverifiable after the mission's changes. *(command: `cargo run --locked --package kranz -- knowledge-refresh`)*
- ✅ **[a11]** No mission runtime file under a runs/ directory is committed by the mission. *(command: `test -z "$(git diff --name-only $KRANZ_BASE_SHA HEAD -- .kranz/missions | grep '/runs/')"`)*
- ✅ **[a12]** The anti-vacuity form documented in AGENTS.md rule 5 and gates.md meets four conditions: it keeps the tested command's exit status, it prints the command's output so the gate can capture it, it still requires at least one passing test, and the docs say why the old `... | grep -qE` form was replaced. *(agent judgement)*

All assertions passed at the final contract gate (waivers, if any, appear in the validation history).
