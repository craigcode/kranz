# `uncovered-standard-gate` — comparing a contract against the repo's standard gates

Design note for the ticket behind feature f-1-4 (`.kranz/tickets/contract-covers-repo-gates.md`).

## Why

A mission's verdict is only as wide as its contract, and nothing checked the
contract against what the repository's own CI requires. Two missions on this
workspace ended `COMPLETE` with every contract assertion passing, and each
still carried a defect a standard check caught afterwards:

- **m-e031f3** (13 of 13 assertions, full workspace suite included): a doc
  comment that fails `cargo doc` with warnings denied, a test helper that is
  dead code on Windows, and a test that left a directory behind in the temp
  folder. CI rejected all three.
- **m-bb5321** (12 of 12 assertions): its contract ran `cargo fmt`,
  `cargo clippy` and filtered tests, never the whole workspace suite. It
  added a contract gate and left two existing tests asserting the exact gate
  ladder failing. It also failed the strict doc build.

Neither contract was dishonest about what it checked — both were just
narrower than the checks the repository actually runs on every change. The
`standardGates` config key and the `uncovered-standard-gate` report close
that visibility gap at the one point a human reviews the contract: plan
approval.

## The `standardGates` config key

`MissionConfig::standard_gates` (`crates/engine/src/types.rs`), config key
`standardGates`: an array of command strings naming the repository's
standard gates — the commands CI (or the operator) expects every change to
pass. Settable in `~/.kranz/config.json` (global layer) or
`<repo>/.kranz/config.json` (project layer).

Layering is ordinary: like every other config array in this engine, a
repository-layer `standardGates` **replaces** the global layer's list
wholesale rather than extending it (`config::deep_merge`, see
[config-composition.md](../config-composition.md)). A repository can
therefore narrow or clear the operator's global list. That is an accepted
exception to the "replace can defeat a safety floor" concern this repo
otherwise guards against: this check is advisory (see D-X1 below) and never
executes any of the configured commands, so a narrower or empty per-repo
list cannot let anything unsafe run — it only changes which gap is pointed
out to the approver.

Absent or empty `standardGates` means no gate and no `gate.result` at all —
absence over invention, the same posture as every other optional list in
this config. A blank entry (empty or whitespace-only after trimming) is
refused at config validation (`config::validate`), the same way other
command-shaped config lists refuse blanks. `standardGates` is not
runtime-patchable (`check_runtime_patch`): an operator or inbox message
cannot change the repository's standard-gate list mid-mission.

## The matching rule

`contract_standard_gates::covers(contract_command, gate)` decides whether one
contract command assertion covers one configured gate. A gate is covered iff:

1. **Whitespace-normalised equality** — both strings collapsed to
   single-spaced words (`split_whitespace().join(" ")`) are identical; or
2. the contract command is the documented anti-vacuity wrapper (AGENTS.md
   rule 5) around an inner command that matches the gate by rule 1. The
   exact accepted wrapper shape, quoted from `wrapped_inner_command` in
   `crates/engine/src/contract_standard_gates.rs`:

   ```
   <V>=$(<INNER> 2>&1); rc=$?; printf '%s\n' "$<V>"[ | tail -n <N>]; [ "$rc" -eq 0 ] && printf '%s\n' "$<V>" | grep -qE '<PATTERN>'
   ```

   where `<V>` is any shell-identifier-shaped variable name, `<INNER>` is the
   wrapped command, the `| tail -n <N>` segment right after the first
   `printf` is optional, and nothing may follow the closing quote of the
   final `grep -qE '...'`. `<INNER>` is matched against the gate by the same
   whitespace-normalised equality as rule 1.

Both rules are pure string comparison — this module never executes any
command, the contract's or the operator's.

### What does NOT match

- **A filtered test command does not cover an unfiltered one.**
  `cargo test -p kranz-engine --lib foo_` does not satisfy a configured
  `cargo test --workspace` gate, wrapped or bare.
- **The old `2>&1 | grep -q` pipe form.** `cmd 2>&1 | grep -qE 'pattern'`
  ignores the gate command's own exit status (the defect the
  `swallowed-output` gate separately flags) and is not recognized as a
  wrapper — only the anti-vacuity form above is.
- **`&&`/`;` chains.** `cargo fmt --all --check && cargo test --workspace`
  does not cover a `cargo test --workspace` gate; the comparison does not
  decompose compound commands.
- **Extra or reordered flags.** `cargo test --workspace --no-fail-fast` does
  not cover `cargo test --workspace`.
- **Env-variable prefixes.** `RUST_BACKTRACE=1 cargo test --workspace` does
  not cover `cargo test --workspace`.
- **`-- --skip ...` or any other trailing argument.** Anything appended
  after the gate's own text, inside or outside the wrapper, breaks the
  match — including text trailing the wrapper's closing `grep -qE '...'`.
- **Multi-step forms**, such as CI's temp-directory-leftover check (run the
  command, then diff a directory listing before/after) never match a single
  command string. Configure that exact multi-step text as its own
  `standardGates` entry if you want it tracked — the check only ever
  compares two strings, it does not understand what either one does.

## D-X1: advisory posture

The operator decision for this gap is **D-X1: advisory**
(`.kranz/tickets/contract-covers-repo-gates.md`). Approval is never refused
over an uncovered standard gate. The finding is recorded the same way the
other named contract gates are:

- as a `gate.result` in the approval decision (`orchestrator::approve_plan`);
- in `plan.md`'s `## Contract gates` section (`report_render.rs`).

Both only after `plan.approved` — like the other named gates, this is not
shown in the pre-approval plan preview. Unlike the gates in
`contract_gates.rs`, this one is **approval-only**: it is never registered
through the `GatePipeline`, so it never appears at the final gate or in pack
surfaces (`pack::RESERVED_GATE_NAMES` reserves its name anyway, so a pack
cannot claim it and make a future floor gate of the same name
indistinguishable from this one).

## Out of scope: gates the mission host cannot run

A gate the mission's host cannot execute — a Windows-only CI job, say — is
out of scope for this check. `standardGates` should list only commands the
contract could plausibly run on the mission's host; the comparison has no
way to know a configured gate is unrunnable, so listing one anyway only
produces a permanent, un-closeable finding.

## Decision: not re-run at the final gate

**Flagging this as a decision, per the ticket's scoping answers:** the
comparison is **not** re-run at the final gate, even though a plan revision
could in principle change the contract after approval. Two reasons:

1. `ensure_contract_extends` (`crates/engine/src/reducer.rs`) refuses any
   `plan.revised` that removes or changes an approved assertion's statement,
   check, command, negative control, milestone, or timeout. A revision may
   only *add* assertions. Since every configured-gate match is a property of
   the assertion set the approver already saw, and that set can only grow,
   the approved contract's standard-gate coverage cannot shrink after
   approval — re-checking at the final gate could only ever find the same
   gates covered, or more.
2. Re-reading the live `standardGates` config at the final gate would judge
   the contract against a list the approver never saw, if config changed
   between approval and the final gate. The report is meant to inform the
   human who approves the plan, not to retroactively re-judge it against
   drifted configuration.

The test `standard_gates_final_gate_ladder_omits_the_approval_only_gate`
(`crates/engine/tests/mission_test.rs`) pins that the final-gate ladder never
includes `uncovered-standard-gate`.

## Possible follow-up

If config drift between approval and the final gate ever matters in
practice, a follow-up could pin the `standardGates` list that was actually
evaluated into the approval record (or the plan itself), so a later reviewer
can tell whether the operator's configuration changed after the plan was
approved. Not done here: D-X1 only asks for an advisory, approval-time
report.
