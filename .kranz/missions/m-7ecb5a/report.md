# Mission report — m-7ecb5a

**Goal:** At plan approval, compare the contract's command assertions with an operator-configured list of the repository's standard gates (config key `standardGates`) and record which configured gates the contract leaves uncovered as an advisory `uncovered-standard-gate` gate.result, with a stated matching rule and a design note.

Branch `kranz/mission-m-7ecb5a` (from `main`). Plan of record: [plan.md](plan.md).

## The plan

1 milestone, 4 features, gated by 15 contract assertions (14 command, 1 judgement).

1. **Approval reports configured standard gates the contract leaves uncovered**
   - standardGates config key, matching rule and the uncovered-standard-gate report — You are working in the kranz Rust workspace (engine crate `kranz-engine` at crates/engine).
   - Approval decision, plan.md and mission tests for the uncovered-standard-gate verdict — You are working in the kranz Rust workspace (engine crate `kranz-engine` at crates/engine).
   - Final-gate test: the standard-gate comparison is approval-only — You are working in the kranz Rust workspace (engine crate `kranz-engine`).
   - Design note, operator docs and knowledge-note freshness — You are working in the kranz Rust workspace.

**Chosen approach:** One milestone, four sequential features: a pure string-comparison module with the config key and a one-line approval wiring, then decision/…
**Elapsed:** 1h 24m 18s
**Tokens:** 390 in / 135555 out / 14207911 cache read / 680152 cache write
**Cost:** $8.61 actual vs $4.50–$27.74 estimated (expected $12.39)
**Interventions:** 0 (0 steers, 0 grant decisions, 0 revision rulings, 0 operator unblocks)

## Workspace
- **Isolation:** `worktree`
- **Worker/validator cwd:** `/var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-wt-8fc3563e44c243a57868260c-m-7ecb5a-_integration`
- **Sandbox:** worker `off`; scrutiny `off`; functional `off`
- **Provider:** local-worktree (source isolation) · template: worktree · no workspace contract
- **Workspace contract:** no workspace contract (source isolation only)
- **Preflight:** preflight: 3 issue(s): [warn] command assertion [a13] uses '-d)', which was not found on PATH; [warn] command assertion [a13] runs `cargo test` without anti-vacuity (`ok. [1-9]`); a zero-test filter w… [truncated]

## What shipped

### Milestone 1 — Approval reports configured standard gates the contract leaves uncovered ✅

- ✅ **standardGates config key, matching rule and the uncovered-standard-gate report** — 1 run
  You are working in the kranz Rust workspace (engine crate `kranz-engine` at crates/engine).
  - `f94408a` [f-1-1] add standardGates config, matching rule, and uncovered-standard-gate report
  - ✓ covers() returns true for the gate bare, whitespace-varied, and inside the exact anti-vacuity wrapper (plain print and `| tail -n N` print).
  - ✓ covers() returns false for filtered test commands against `cargo test --workspace`, the old `2>&1 | grep -q` pipe form, `&&` chains, extra flags, env prefixes, and a wrapper with trailing text.
  - ✓ standard_gate_reports returns an empty vec for an empty list, one FAIL naming each uncovered gate, one PASS when all are covered, and FAIL naming every gate when the contract has no command assertions.
  - ✓ standardGates loads from the global layer, a project layer replaces it, absent is empty, a blank entry is refused naming standardGates, and a runtime patch setting it is refused.
  - ✓ A pack gate named `uncovered-standard-gate` is refused at load.
  - ✓ approve_plan appends the report after the floor gates and before control reports; types.rs/events.rs gain lines only.
- ✅ **Approval decision, plan.md and mission tests for the uncovered-standard-gate verdict** — 1 run
  You are working in the kranz Rust workspace (engine crate `kranz-engine` at crates/engine).
  - `003baef` [f-1-2] surface uncovered-standard-gate in approval decision and plan.md
  - `24dd073` [f-1-2] fix clippy clone-on-copy in new standard_gates_approval_ tests
  - ✓ approve_plan succeeds with an uncovered configured gate and records a failing uncovered-standard-gate gate.result (index 6, after plan.approved and after swallowed-output) whose detail names `cargo test --workspace`.
  - ✓ An approval decision and plan.md name uncovered-standard-gate, including for a contract with no command assertions.
  - ✓ A contract running the gate bare or in the anti-vacuity form records a PASS.
  - ✓ With no standardGates configured no uncovered-standard-gate gate.result is recorded, and the two existing ladder tests pass with unchanged assertions.
  - ✓ The existing lint-path decision headline text is unchanged.
- ✅ **Final-gate test: the standard-gate comparison is approval-only** — 1 run
  You are working in the kranz Rust workspace (engine crate `kranz-engine`).
  - `5ff2d3c` [f-1-3] add mission test proving uncovered-standard-gate is approval-only
  - ✓ With standardGates configured, the mission completes (status Complete).
  - ✓ The approval surface records a failing uncovered-standard-gate gate.result.
  - ✓ The final-gate ladder is exactly the five floor gates in the original order and verdicts, with no uncovered-standard-gate entry.
- ✅ **Design note, operator docs and knowledge-note freshness** — 2 runs, 1 respawn
  You are working in the kranz Rust workspace.
  - `a18f2af` [f-1-4] document the standardGates key and uncovered-standard-gate gate
  - `02d3694` [f-1-4] checkpoint (engine commit)
  - `e27295a` [f-1-4] recheck lessons.md against the standardGates invariants recheck
  - ✓ docs/notes/contract-standard-gates.md states the key and layering, the exact matching rule, the explicit does-not-match list, filtered vs unfiltered, D-X1 posture, host-unrunnable gates out of scope, and the flagged final-gate decision citing ensure_contract_extends.
  - ✓ gates.md lists uncovered-standard-gate and its front matter cites the new files with a current last_verified and a Rechecked paragraph.
  - ✓ config-composition.md, pack-contract.md and CHANGELOG.md name standardGates / uncovered-standard-gate.
  - ✓ `cargo run --locked --package kranz -- knowledge-refresh` exits 0.

## Validation history

### ms-1 round 1 — Approval reports configured standard gates the contract leaves uncovered

No findings.

## Contract outcomes

- ✅ **[a1]** The matching rule holds: a configured gate is covered by a contract command that equals it after whitespace normalisation, or that wraps it in the documented anti-vacuity form; a filtered test command, the old `| grep -q` pipe form, `&&`/`;` chains, extra flags and env prefixes do not cover it. *(command: `out=$(cargo test -p kranz-engine --lib standard_gates_match_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a2]** The uncovered-standard-gate report: an absent or empty list yields no report at all; an uncovered configured gate yields a FAIL whose detail names that gate; fully covered gates yield a PASS; a contract with no command assertions fails for every configured gate. *(command: `out=$(cargo test -p kranz-engine --lib standard_gates_report_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a3]** The `standardGates` config key is read from the global layer, a per-repository layer replaces the global list, an absent key means an empty list, a blank entry is refused with an error naming `standardGates`, and a runtime config patch setting it is refused. *(command: `out=$(cargo test -p kranz-engine --lib standard_gates_config_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a4]** A pack that declares a gate named `uncovered-standard-gate` is refused at load as a reserved engine gate name. *(command: `out=$(cargo test -p kranz-engine --lib standard_gates_reserved_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a5]** D-X1 end to end at approval: with `cargo test --workspace` configured, a plan whose contract has only filtered test commands is still approved, and a failing `uncovered-standard-gate` gate.result naming the missing gate is recorded after plan.approved, named in an approval decision and in plan.md (also when the contract has no command assertions); a contract running the gate bare or in the anti-vacuity form records a PASS; with no configured list no `uncovered-standard-gate` gate.result is recorded. *(command: `out=$(cargo test -p kranz-engine --test mission_test standard_gates_approval_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a6]** The comparison is approval-only: with standard gates configured, a mission still completes and its final-gate gate.result ladder contains exactly the five floor gates, with no `uncovered-standard-gate` entry. *(command: `out=$(cargo test -p kranz-engine --test mission_test standard_gates_final_gate_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a7]** The design note exists and the operator docs name the new key and gate: the gates knowledge note, the config composition audit, the pack contract's reserved names and the changelog. *(command: `test -f docs/notes/contract-standard-gates.md && grep -q 'uncovered-standard-gate' docs/knowledge/validation/gates.md && grep -q 'standardGates' docs/config-composition.md && grep -q 'uncovered-standard-gate' docs/pack-contract.md && grep -q 'standardGates' CHANGELOG.md`)*
- ✅ **[a8]** docs/notes/contract-standard-gates.md accurately describes the shipped behaviour and states plainly: the `standardGates` key and its global/per-repository replace semantics (empty or absent reports nothing); the matching rule (whitespace-normalised equality, plus the exact anti-vacuity wrapper accepted); an explicit list of what does NOT match (filtered test commands such as `cargo test -p kranz-engine --lib foo_` versus `cargo test --workspace`, the old `| grep -q` pipe form, `&&`/`;` chains, extra or reordered flags, env-variable prefixes, `-- --skip`); the D-X1 advisory posture (approval is never refused; the result is recorded as gate.result, approval decision and plan.md after plan.approved); that gates the mission host cannot run (e.g. Windows-only jobs) are out of scope; and a flagged recommendation on re-running the comparison at the final gate, citing that `ensure_contract_extends` in reducer.rs refuses any revision that removes or changes an approved assertion. *(agent judgement)*
- ✅ **[a9]** Contract files change additively only: the diff of crates/engine/src/events.rs and crates/engine/src/types.rs against the pinned base removes no line. *(command: `d=$(git diff $KRANZ_BASE_SHA -- crates/engine/src/events.rs crates/engine/src/types.rs); rc=$?; printf '%s\n' "$d"; [ "$rc" -eq 0 ] && ! printf '%s\n' "$d" | grep -qE '^-[^-]'`)*
- ✅ **[a10]** Plan drafting and the positioning-frozen modules are untouched: prompts.rs, knowledge.rs, planning.rs and draft.rs are byte-identical to the pinned base. *(command: `git diff --stat $KRANZ_BASE_SHA -- crates/engine/src/prompts.rs crates/engine/src/knowledge.rs crates/engine/src/planning.rs crates/engine/src/draft.rs && git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/prompts.rs crates/engine/src/knowledge.rs crates/engine/src/planning.rs crates/engine/src/draft.rs`)*
- ✅ **[a11]** The workspace is rustfmt-clean. *(command: `cargo fmt --all --check`)*
- ✅ **[a12]** The workspace is clippy-clean with warnings denied. *(command: `cargo clippy --workspace --all-targets -- -D warnings`)*
- ✅ **[a13]** The whole workspace test suite passes with a private temp directory and leaves nothing behind in it (the CI temp-leftover check). *(command: `t=$(mktemp -d) || exit 1; TMPDIR="$t" cargo test --workspace; rc=$?; python3 scripts/check-test-temp-leftovers.py "$t"; lrc=$?; [ "$rc" -eq 0 ] && [ "$lrc" -eq 0 ]`)*
- ✅ **[a14]** The strict public documentation build passes with rustdoc warnings denied, as CI runs it. *(command: `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps`)*
- ✅ **[a15]** The knowledge vault freshness check CI runs on every change passes: no note citing a file this mission changed is left stale. *(command: `cargo run --locked --package kranz -- knowledge-refresh`)*

All assertions passed at the final contract gate (waivers, if any, appear in the validation history).
