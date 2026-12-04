# Mission plan — m-bb5321

**Goal:** When a contract command assertion fails, at a validation round or at the final gate, the engine keeps a scrubbed, size-bounded tail of the command's stdout and stderr. The tail is stored as an uncommitted artefact under the mission's runs/contract-output/ directory that worker and validator sandboxes cannot read. The engine-written finding records the exit status or signal, whether the time limit was hit, and the artefact path. A new advisory contract-lint gate steers authors away from assertion forms that swallow their own output.

Branch `kranz/mission-m-bb5321` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Commands** (2; each is a prefix, so `x` also allows `x <anything>`):
- `git diff $KRANZ_BASE_SHA`
- `git log $KRANZ_BASE_SHA`

**Write paths** (6; glob patterns the mission may change):
- `crates/engine/src/**`
- `crates/engine/tests/**`
- `crates/server/src/rest.rs`
- `crates/cli/src/output.rs`
- `docs/knowledge/**`
- `AGENTS.md`

## Cost estimate

Estimated **$10.36 – $68.28** (expected ~$31.45). Rough estimate — live usage is authoritative; based on 60 completed mission(s).

Context-fit check (corpus p90 over 72 plan(s): 5098 chars / 25 files):
- **f-3-2** (Document kept failed output, the visible anti-vacuity form, and recheck knowledge notes) — spec points at 34 files (corpus p90: 25)

## Considered alternatives

**Chosen approach:** Build on the contract.command.result event that m-59089f already added. A larger raw tail is captured only on the contract lane. A separate scrubbed artefact file under runs/contract-output/ is read-denied through the existing authority read-deny set. An engine-written commandOutcome is added to Finding, with the struct-literal sweep isolated in its own feature as lesson m-777557 advises. For D-X, the orchestrator's recommendation is D-X1: an advisory lint gate plus documentation of a visible form. The end-to-end tests are in their own feature, as lesson m-e7b464 advises.

Rejected shapes:
- **D-X2: the gate recovers the inner output of the swallowing shape itself, by shell xtrace (sh -x) or by re-running the command on failure** — Xtrace doesn't exist under cmd.exe, doubles the output and changes stderr for every contract command. Re-running costs another full run and may not reproduce the failure, which is the very thing the ticket wants to avoid.
- **D-X3: a new additive contract field such as requireOutput, so the engine runs the anti-vacuity check on the kept output** — Cleanest long term, but it changes the contract schema: approval, revision rules, the lint, and an Assertion literal sweep. It is better as a follow-up ticket than folded into this one.
- **Put the full 64 KiB tails in the contract.command.result event instead of a separate file** — events.jsonl is readable inside sandboxes, so the kept output would leak beyond what the finding text shows and bloat the hash-chained log.

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** The workspace is rustfmt-clean.
  `cargo fmt --all --check`
- **[a2]** The whole workspace, tests included, passes clippy with warnings denied.
  `cargo clippy --workspace --all-targets -- -D warnings`
- **[a3]** Two layers keep a failed contract command's output. The bounded runner keeps up to the last 64 KiB of each stream. The engine writes those tails, scrubbed before they are cut, to a file named from milestone, stage and assertion under runs/contract-output/, never overwriting an earlier file. A secret-shaped string in the output does not appear in the stored file.
  `out=$(cargo test -p kranz-engine --lib failed_output_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a4]** runs/contract-output/ cannot be read by sandboxed sessions. It is in every sandbox profile's authority read-deny set (Seatbelt profile text, bwrap args, container masks) for the current and sibling missions. The agent permission deny list carries a Read deny for .kranz/missions/**/runs/contract-output/**.
  `out=$(cargo test -p kranz-engine --lib output_artefact_deny_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a5]** Finding has an additive optional commandOutcome field. A finding JSON written before this change still deserializes with commandOutcome absent. A finding without it serializes byte-identically to before. A validator cannot supply commandOutcome; the engine drops any it sends.
  `out=$(cargo test -p kranz-engine --lib finding_outcome_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a6]** End to end, five cases hold. (1) A deliberately failing final-gate command assertion produces a finding whose commandOutcome carries its exit code and whose artefactRef resolves to a file under runs/contract-output/ containing the failing line. (2) A command that exceeds its timeoutSecs produces a finding with timedOut true and evidence saying it timed out. (3) A secret-shaped string the command printed is scrubbed in the stored file. (4) A validator finding naming a failing command assertion gets the engine-written commandOutcome for that assertion and not for another. (5) The contract.command.result event carries the same artefactRef.
  `out=$(cargo test -p kranz-engine --test mission_test contract_output_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a7]** The advisory swallowed-output named contract gate flags two kinds of assertion: one whose captured output is never printed (an out=$(...) form), and one whose last pipeline stage is a quiet grep with nothing printed. It passes the documented visible form, which prints the captured output and keeps the exit status. It never refuses approval or adds findings.
  `out=$(cargo test -p kranz-engine --lib swallowed_output_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a8]** Existing command-result, contract-gate, contract-lint, permission and findings unit tests still pass.
  `out=$(cargo test -p kranz-engine --lib -- command_result contract_gates contract_lint permissions findings 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a9]** docs/knowledge/validation/gates.md describes where failed contract command output is kept (runs/contract-output/) and names the swallowed-output gate.
  `grep -q 'runs/contract-output/' docs/knowledge/validation/gates.md && grep -q 'swallowed-output' docs/knowledge/validation/gates.md && grep -q 'commandOutcome' docs/knowledge/validation/gates.md`
- **[a10]** No knowledge note is stale or unverifiable after the mission's changes.
  `cargo run --locked --package kranz -- knowledge-refresh`
- **[a11]** No mission runtime file under a runs/ directory is committed by the mission.
  `test -z "$(git diff --name-only $KRANZ_BASE_SHA HEAD -- .kranz/missions | grep '/runs/')"`
- **[a12]** The anti-vacuity form documented in AGENTS.md rule 5 and gates.md meets four conditions: it keeps the tested command's exit status, it prints the command's output so the gate can capture it, it still requires at least one passing test, and the docs say why the old `... | grep -qE` form was replaced. *(agent judgement)*
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a1] cargo fmt --all --check; [a2] cargo clippy --workspace --all-targets -- -D warnings; [a8] out=$(cargo test -p kranz-engine --lib -- command_result contract_gates contract_lint permissions findings 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a10] cargo run --locked --package kranz -- knowledge-refresh
base-expected-to-fail (benign): [a3] out=$(cargo test -p kranz-engine --lib failed_output_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a4] out=$(cargo test -p kranz-engine --lib output_artefact_deny_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a5] out=$(cargo test -p kranz-engine --lib finding_outcome_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a6] out=$(cargo test -p kranz-engine --test mission_test contract_output_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a7] out=$(cargo test -p kranz-engine --lib swallowed_output_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a9] grep -q 'runs/contract-output/' docs/knowledge/validation/gates.md && grep -q 'swallowed-output' docs/knowledge/validation/gates.md && grep -q 'commandOutcome' docs/knowledge/validation/gates.md
not linted (never run on the base): [a11] test -z "$(git diff --name-only $KRANZ_BASE_SHA HEAD -- .kranz/missions | grep '/runs/')"

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: PASS
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a1] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo fmt --all --check`
  [a2] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo clippy --workspace --all-targets -- -D warnings`
  [a8] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `out=$(cargo test -p kranz-engine --lib -- command_result contract_gates contract_lint permissions findings 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
  [a10] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo run --locked --package kranz -- knowledge-refresh`
- env-sensitive: PASS


## Milestone 1 — Failed contract command output is kept as a scrubbed artefact that sandboxes cannot read

### 1.1 Keep a 64 KiB tail per stream for contract commands

Context: Kranz is a Rust workspace. Contract command assertions run through `run_contract_command_timed` in crates/engine/src/command_exec.rs. It calls `run_bounded_argv_core`, whose stream reader (`read_tail`, about line 2125) keeps only `COMMAND_OUTPUT_TAIL * 4` bytes and returns `tail_chars(.., COMMAND_OUTPUT_TAIL)`, where COMMAND_OUTPUT_TAIL is 1500 chars. The result is a `ContractCommandRun` (about line 1527) with fields code, output, timed_out, signal, could_not_start, stdout_tail, stderr_tail and duration. Those 1500-char tails feed the existing `contract.command.result` event (crates/engine/src/command_result.rs) and the validator and finding evidence. They are too short to show a failing test's panic.

Task: make the contract lane also retain a longer RAW tail per stream, without changing any existing output. Add `pub(crate) const ARTEFACT_TAIL_BYTES: usize = 64 * 1024;`. Add two fields to ContractCommandRun, `stdout_long_tail: String` and `stderr_long_tail: String`. Each holds the last ARTEFACT_TAIL_BYTES bytes of that stream as lossy UTF-8, cut on a char boundary and NOT scrubbed (scrubbing happens when the file is written). Implement this as a bounded ring or sliding buffer so memory stays bounded however much the child prints. Keep `output`, `stdout_tail` and `stderr_tail` byte-identical to today. Merge gates and every other caller of run_bounded_argv / run_bounded_argv_core must keep their current behaviour and memory bound; thread the larger bound only through the contract path, for example with a parameter or a separate core variant. A timed-out run may still leave the long tails empty if that is how the core reports a timeout today. If the timeout arm can cheaply return what was read so far, do so and say so in your report. Update every ContractCommandRun struct literal (in command_exec.rs, command_result.rs tests and anywhere else grep finds them) with empty strings.

Tests, all named with the prefix `failed_output_` and placed in command_exec.rs's test module, unix-gated where they spawn sh:
(1) A command printing 200 KiB to stdout and then the line FAIL-MARKER-END yields stdout_long_tail ending with FAIL-MARKER-END and at most ARTEFACT_TAIL_BYTES long.
(2) Stderr is retained separately in stderr_long_tail.
(3) stdout_tail and output still respect COMMAND_OUTPUT_TAIL.

Verification, in priority order: `cargo test -p kranz-engine --lib failed_output_`, then `cargo test -p kranz-engine --lib command_exec`. Commit as soon as the failed_output_ tests pass. Then run `cargo fmt --all` and `cargo clippy -p kranz-engine --all-targets -- -D warnings` and commit any fixes. Do not run `cargo test --workspace`.

Done when:
- A contract command that prints more than 64 KiB has stdout_long_tail ending with its last printed line and no longer than 64 KiB
- stderr_long_tail holds stderr separately from stdout
- Existing output, stdout_tail and stderr_tail are unchanged (still bounded at 1500 chars)
- Merge-gate and other non-contract callers of the bounded runner keep their existing bound

### 1.2 Write failed command output to runs/contract-output/

Context: Kranz engine (Rust, crates/engine). A failed contract command's ContractCommandRun (crates/engine/src/command_exec.rs) now carries `stdout_long_tail` and `stderr_long_tail`: raw, unscrubbed tails of up to 64 KiB per stream, with the constant `ARTEFACT_TAIL_BYTES`. Prior art is crates/engine/src/pty_harness.rs `write_transcript`. It writes under `<runs_dir>/pty-transcripts/`, returns a mission-relative path (`runs/pty-transcripts/<name>`), and the path is wrapped with `crate::gate_results::file_artefact_ref`. Scrubbing is `crate::scrub::scrub`, and crates/engine/src/command_result.rs `bound_tail` shows the scrub-THEN-bound order: bounding first could leave part of a secret straddling the cut.

Task: create a new module crates/engine/src/command_output.rs and register it in crates/engine/src/lib.rs. Provide:
`pub(crate) fn write_failed_output(runs_dir: &Path, milestone_id: &str, stage: crate::command_result::CommandStage, assertion_id: &str, run: &ContractCommandRun, limit_secs: u64) -> Option<String>`.
It writes `<runs_dir>/contract-output/<milestone>-<stage>-<assertion>-<n>.log`.
- <stage> is the kebab wire value (validation, validation-notdue, final-gate).
- Each id component is sanitised to [A-Za-z0-9._-]; replace anything else with '_'.
- <n> is the smallest integer from 1 that does not already exist. Use create_new so a re-run never overwrites earlier evidence.
Return the mission-relative path `runs/contract-output/<file>`, or None on any io failure.
File content:
- A header: assertion id, stage, milestone, exit code or `none`, signal or `none`, timed out yes/no with the limit in seconds, could-not-start text if any, and duration in ms.
- A `--- stdout (last <n> bytes kept; truncated: yes/no) ---` section, then the same for stderr. Each body is `scrub::scrub` of the long tail, then bounded to ARTEFACT_TAIL_BYTES keeping the END on a char boundary.
- If both streams are empty and the command neither timed out nor failed to start, a line saying the command printed nothing and may have captured its own output in a variable or a quiet grep.
Also provide `pub(crate) fn contract_output_dir(runs_dir: &Path) -> PathBuf` and `pub(crate) fn ensure_contract_output_dir(runs_dir: &Path) -> std::io::Result<()>` (create_dir_all) for later callers. Do not wire it into the orchestrator; a later feature does that.

Tests in the module, all named with the prefix `failed_output_`:
(1) A failing run whose stderr long tail contains `FAILED-TEST-LINE` produces a file at the returned path containing that line and the exit code.
(2) A secret built at runtime, e.g. ["sk-ant-api03-", &"A".repeat(40)].concat(), placed so it straddles the raw 64 KiB cut, does not appear in the file. Include a control assertion that the raw window contains part of it, as the existing command_result test does.
(3) A second write for the same ids yields -2 and leaves -1 untouched.
(4) An assertion id containing '/' and '..' cannot escape the contract-output directory.
(5) The printed-nothing note appears only when both tails are empty.
(6) A timed-out run's header says timed out with the limit.

Verification, in priority order: `cargo test -p kranz-engine --lib failed_output_`. Commit as soon as it passes. Then `cargo fmt --all` and `cargo clippy -p kranz-engine --all-targets -- -D warnings`. Do not run `cargo test --workspace`.

Done when:
- write_failed_output creates runs/contract-output/<milestone>-<stage>-<assertion>-<n>.log and returns that mission-relative path
- The stored file contains the failing line and the exit status
- A secret-shaped string straddling the cut is absent from the stored file (scrub before bound)
- Each stream body is at most 64 KiB and keeps the end
- A repeated write never overwrites an earlier file
- Hostile assertion ids cannot escape the directory

### 1.3 Deny sandbox reads of runs/contract-output/

Context: Kranz engine (Rust). crates/engine/src/sandbox.rs `authority_read_deny_dirs(inputs)` (about line 974) lists directories that sandboxed sessions must never read. Today it covers <mission_dir>/control, .kranz/hook-status, .kranz/signals and the global kranz dir, in raw and absolutized forms. Consumers include the Seatbelt profile generator in sandbox.rs, the bwrap wrap in sandbox.rs, crates/engine/src/sandbox_container.rs (about line 1062) and crates/engine/src/appcontainer_windows.rs (about lines 2461 and 2638). Today `<mission_dir>/runs/` is readable by workers and by validators (validators keep a `.kranz` carve-out in `validator_read_deny_entries`). `mission_write_denies` (about line 825) shows how sibling missions under `.kranz/missions/` are enumerated. crates/engine/src/permissions.rs `AUTHORITY_DENY` (about line 61) is the agent-CLI permission deny list applied to every role, which is the barrier when `sandbox.enforce` is off.

Task: make failed-command artefacts unreadable inside every sandbox.
(1) Add `<mission_dir>/runs/contract-output` for the current mission AND every sibling mission directory under the same `missions/` parent, raw and absolutized, to authority_read_deny_dirs.
(2) Add `Read(.kranz/missions/**/runs/contract-output/**)`, plus the matching Edit and Write rules, to AUTHORITY_DENY.
(3) Some masks need the directory to exist at spawn time (bwrap tmpfs shadow, AppContainer ACEs). Make the engine create `<mission_dir>/runs/contract-output/` before any session or gate is spawned, at the point where the mission's runs dir is first created. If the crate::command_output module exists, call `crate::command_output::ensure_contract_output_dir`; otherwise use create_dir_all. Check that each consumer of authority_read_deny_dirs tolerates a sibling mission whose contract-output dir does not exist, as it does today for control/; skip non-existent siblings where a consumer requires existence.
(4) Confirm by reading the code that the contract-command gate sandbox (`GateSandbox` built in orchestrator `gate_sandbox`) receives the same authority denies. If it does not, note it in your report; do not widen scope.
Any existing test that asserts the exact authority dir list must be updated, not deleted.

Tests, all named with the prefix `output_artefact_deny_`:
- authority_read_deny_dirs includes the current and a sibling mission's runs/contract-output.
- On macOS (cfg target_os = "macos"), the generated Seatbelt profile text contains a read deny subpath for it.
- On Linux, the bwrap args shadow it.
- AUTHORITY_DENY contains the Read rule, and `permissions::for_role` output for worker and both validator roles includes it.
- Ordinary files in runs/ such as runs/*.jsonl are not newly read-denied, which keeps the deny precise.

Verification, in priority order: `cargo test -p kranz-engine --lib output_artefact_deny_`, then `cargo test -p kranz-engine --lib permissions`. Commit once the first passes. Then `cargo fmt --all` and `cargo clippy -p kranz-engine --all-targets -- -D warnings`. Do not run `cargo test --workspace`.

Done when:
- authority_read_deny_dirs contains runs/contract-output for the current and sibling missions, raw and canonical
- The Seatbelt profile (macOS) and bwrap args (Linux) deny reads of that directory
- AUTHORITY_DENY and every role's permission set deny Read of .kranz/missions/**/runs/contract-output/**
- The directory exists before sessions spawn
- Other runs/ files are not newly read-denied


## Milestone 2 — Findings carry the command outcome and point at the kept output

### 2.1 Add commandOutcome to Finding and artefactRef to the command result, sweeping every literal

Context: Kranz engine (Rust). `Finding` in crates/engine/src/types.rs (about line 768) has the fields subject, severity, evidence, suggested_fix, class and rule (serde camelCase). It is persisted in validation.finding events, and the orchestrator's conversion prompt shows it as JSON (crates/engine/src/findings.rs about line 146). There are about 40 `Finding { .. }` struct literals of THIS type across crates/engine/src/**, crates/engine/tests/**, crates/server/src/rest.rs and crates/cli/src/output.rs. Do NOT confuse it with `gate_evaluation::protocol::Finding`, which is a different type and must not change. `ContractCommandResult` in crates/engine/src/command_result.rs is the payload of the `contract.command.result` event.

Task, purely additive:
(1) Add to types.rs `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "camelCase")] pub struct CommandOutcome` with fields:
- exit_code: Option<i32>
- signal: Option<i32>
- timed_out: bool
- could_not_start: bool
- limit_secs: Option<u64>
- limit_source: Option<String>
- artefact_ref: Option<String>
- printed_nothing: bool
Option fields get `#[serde(default, skip_serializing_if = "Option::is_none")]`; bools get `#[serde(default)]`.
(2) Add to Finding `#[serde(default, skip_serializing_if = "Option::is_none")] pub command_outcome: Option<CommandOutcome>`, with a doc comment saying it is engine-written only.
(3) Sweep EVERY literal of types::Finding in the workspace, adding `command_outcome: None`. Use `cargo build --workspace --all-targets` (or `cargo clippy --workspace --all-targets`) to find them all.
(4) Find where validator reports are parsed into Finding values (search for how validation.finding findings are built from validator JSON). Make the engine set command_outcome to None on every validator-supplied finding, so a validator cannot forge it.
(5) Add `#[serde(default, skip_serializing_if = "Option::is_none")] pub artefact_ref: Option<String>` to ContractCommandResult. Set None in `from_run` and `missing_command` and in every literal, including the events.rs tests. A later feature fills it in.
Do not change behaviour otherwise.

Tests, all named with the prefix `finding_outcome_`:
- A pre-change finding JSON without commandOutcome deserializes with None.
- A finding with None serializes to exactly the same JSON as before (no commandOutcome key).
- A populated CommandOutcome round-trips with camelCase keys (exitCode, timedOut, artefactRef, printedNothing).
- A validator report JSON containing a commandOutcome key yields a Finding whose command_outcome is None.
- A ContractCommandResult JSON without artefactRef still deserializes.

Verification, in priority order: `cargo test -p kranz-engine --lib finding_outcome_`, then `cargo build --workspace --all-targets`. Commit as soon as both pass. Then `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings`. Do not run `cargo test --workspace`.

Done when:
- Finding has an optional camelCase commandOutcome field that is omitted from JSON when None
- Old finding JSON deserializes unchanged
- Validator-supplied commandOutcome is discarded
- ContractCommandResult has an optional artefactRef that is omitted when None
- The whole workspace builds with all targets

### 2.2 Wire kept output and command outcome into the final gate

Context: Kranz engine (Rust). crates/engine/src/orchestrator/finalization.rs `final_gate()` (lines about 240-320) runs each command assertion via `crate::command_exec::run_contract_command_timed`. It emits `EventKind::ContractCommandResult` built with `crate::command_result::from_run`, and on failure pushes a `Finding` with class `command-assertion`: timeout evidence at about line 287, `command_failed_evidence` at about line 306. Available pieces:
- `crate::command_output::write_failed_output(runs_dir, milestone_id, stage, assertion_id, &run, limit_secs) -> Option<String>`, which returns `runs/contract-output/<file>`.
- `crate::gate_results::file_artefact_ref(rel)`.
- `types::CommandOutcome` with exit_code, signal, timed_out, could_not_start, limit_secs, limit_source, artefact_ref and printed_nothing, set on `Finding.command_outcome`.
- `ContractCommandResult.artefact_ref`.
The runs dir is `self.paths.runs_dir()`. The resolved limit comes from `crate::contract_timeout::resolve`, which gives `limit.secs` and `limit.source.label()`.

Task:
(1) In final_gate, for every command assertion that did not pass (timed out, non-zero, signalled or could not start), call write_failed_output with stage FinalGate and the last milestone id, BEFORE emitting the event.
(2) Set the event result's artefact_ref to the `file:` ref when the write succeeded.
(3) Set the finding's command_outcome from the run and the limit. printed_nothing is true when both of the run's raw long tails are empty and it neither timed out nor failed to start.
(4) Append to the finding's evidence, after the existing text, a line `exit status: <code|signal N|none>; timed out: <yes|no>; full output tail kept at <mission-relative path>`. When printed_nothing is set, add a line saying the command printed nothing, its output may have been captured by the command itself (for example out=$(...) or grep -q), and that a visible form is documented in gates.md. Keep the existing evidence prefix `command failed (shell: ...)` and the timeout wording unchanged, because tests rely on them.
(5) The missing-command branch gets a command_outcome with could_not_start true and no artefact.
(6) In crates/engine/src/findings.rs `synthesize_fix_specs`, when a finding has command_outcome, add the exit status, timeout flag and artefact path to the spec text.
Not-yet-due and validation-round paths are out of scope here; a separate feature handles them.

Tests in the orchestrator or finalization test modules, all named with the prefix `failed_output_final_`, using the existing final-gate test harness (search the orchestrator tests for an existing final-gate command failure test and copy its setup), unix-gated where they need sh:
- A command `printf 'FAILED-TEST-LINE\n' >&2; exit 3` yields a finding with command_outcome.exit_code == Some(3), timed_out false, an artefact_ref whose file exists under the mission's runs/contract-output/ and contains FAILED-TEST-LINE, and an event artefactRef equal to it.
- A command with timeoutSecs 1 running `sleep 5` yields timed_out true.
- A command `out=$(echo hidden); false` yields printed_nothing true and the note in evidence.
- synthesize_fix_specs includes the artefact path.

Verification, in priority order: `cargo test -p kranz-engine --lib failed_output_final_`, then `cargo test -p kranz-engine --lib findings`. Commit once both pass. Then `cargo fmt --all` and `cargo clippy -p kranz-engine --all-targets -- -D warnings`. Do not run `cargo test --workspace`.

Done when:
- A failing final-gate command assertion writes a contract-output artefact and its finding carries commandOutcome with the exit code and artefactRef
- A timed-out final-gate command finding has commandOutcome.timedOut true
- A command that printed nothing gets printedNothing true and an explanatory evidence line
- The contract.command.result event carries the same artefactRef
- Synthesized fix specs include exit status, timeout and artefact path

### 2.3 Wire kept output and command outcome into validation rounds

Context: Kranz engine (Rust). In crates/engine/src/orchestrator.rs, `validation_round` (about line 6195) runs due contract commands via the associated fn `run_contract_commands_for_validation` (about line 6020). It has no self receiver on purpose: the future must stay Send. The fn returns rendered evidence for the functional validator plus `ContractCommandResult` records, which are then emitted as `contract.command.result` events. Not-yet-due commands run via `run_contract_commands_notdue` (about line 6097). Validators then report findings, which become validation.finding events and go to `convert_findings`. A validator's finding `subject` names an assertion id. Available pieces:
- `crate::command_output::write_failed_output(runs_dir, milestone_id, stage, assertion_id, &run, limit_secs) -> Option<String>`.
- `crate::gate_results::file_artefact_ref`.
- `types::CommandOutcome`, set on `Finding.command_outcome` (engine-only; validator-supplied values are already discarded at parse time).
- `ContractCommandResult.artefact_ref`.
Read finalization.rs final_gate first: it already does the same for the final gate. Mirror its CommandOutcome construction, and factor a shared helper (for example in command_output.rs) if that avoids duplicating code.

Task:
(1) Pass the runs dir (a PathBuf, not &self) and the milestone id into both associated fns. For each command that did not pass, write the artefact (stage Validation or ValidationNotdue) and set artefact_ref on its record.
(2) Have run_contract_commands_for_validation also return a map from assertion id to CommandOutcome for failing due assertions.
(3) In the rendered validator evidence line for a failing assertion, append `exit status: ...; output kept at <mission-relative path>` after the verdict. The validator cannot read that file and does not need to; the line tells it which assertion the tail belongs to. Leave the fenced tail unchanged.
(4) After validator findings are collected, and BEFORE they are emitted as validation.finding events, set command_outcome from the map on every finding whose trimmed subject equals a failing due assertion id. Any other finding keeps None, including one whose subject names a passing assertion or a different assertion.
(5) Not-due results get artefact refs on their events only, never on findings.

Tests in the orchestrator test module, all named with the prefix `failed_output_round_`, using the existing validation-round test harness (search for tests that assert on `ContractCommandResult` at about lines 17591-17641 and reuse their setup), unix-gated where needed:
- A failing due assertion writes an artefact and its contract.command.result event has artefactRef.
- A scripted validator finding with subject equal to the failing assertion id is emitted with command_outcome carrying the exit code and the same artefactRef.
- A finding naming another assertion id gets None.
- A failing not-due assertion's event carries artefactRef and no finding is created.

Verification, in priority order: `cargo test -p kranz-engine --lib failed_output_round_`, then `cargo test -p kranz-engine --lib contract_scope`. Commit once both pass. Then `cargo fmt --all` and `cargo clippy -p kranz-engine --all-targets -- -D warnings`. Do not run `cargo test --workspace`.

Done when:
- A failing due validation-round command writes a contract-output artefact referenced from its contract.command.result event
- A validator finding naming that assertion is emitted with the engine-written commandOutcome for it
- A finding naming a different or passing assertion has no commandOutcome
- Not-due failures record artefactRef on the event only
- run_contract_commands_for_validation stays an associated fn with no self receiver

### 2.4 End-to-end mission tests for kept failed command output

Context: Kranz engine (Rust). crates/engine/tests/mission_test.rs holds end-to-end mission tests that script orchestrator, worker and validator sessions and drive a full mission through validation and the final gate. Earlier features of this mission made the engine do four things on a failing contract command assertion:
- write a scrubbed tail file at `<mission_dir>/runs/contract-output/<milestone>-<stage>-<assertion>-<n>.log`;
- set `Finding.command_outcome` (JSON `commandOutcome`, fields exitCode, signal, timedOut, couldNotStart, limitSecs, limitSource, artefactRef, printedNothing) on final-gate findings and on validator findings naming the failing assertion;
- set `artefactRef` on the `contract.command.result` event;
- make runs/contract-output unreadable inside sandboxes.
artefactRef uses the `file:` scheme from crate::gate_results; resolve it the way existing tests resolve `validation.pty.transcript` artefact refs.

Task: add end-to-end tests to crates/engine/tests/mission_test.rs, each named with the prefix `contract_output_` and unix-gated (#[cfg(unix)]) since they use sh. Read existing mission_test.rs tests that script a final-gate command failure and copy their setup.
(1) `contract_output_final_gate_failure_keeps_tail`: a contract command assertion `printf 'ok line\n'; printf 'FAILED-TEST-LINE in foo::bar\n' >&2; exit 3`. Assert that the final-gate validation.finding for it has commandOutcome.exitCode 3 and timedOut false, and an artefactRef whose resolved file exists and contains `FAILED-TEST-LINE in foo::bar`, and that the final-gate contract.command.result event has the same artefactRef.
(2) `contract_output_timeout_says_so`: an assertion with timeoutSecs 1 running `sleep 10`. Assert commandOutcome.timedOut true, evidence containing `timed out`, and limitSecs 1.
(3) `contract_output_secret_scrubbed`: the command prints a secret-shaped string assembled at runtime in shell from pieces (for example `printf 'sk-ant-api03-%s\n' AAAA...` with 40 A's built so the literal never appears whole in the test source) and exits 1. Assert that the stored file does not contain the raw 40-A run and does contain the failure marker.
(4) `contract_output_validator_finding_gets_outcome`: in a validation round, the scripted functional validator reports a finding whose subject is the failing assertion id, plus one naming another assertion. Assert that only the first has commandOutcome.
(5) `contract_output_runs_not_tracked`: after the mission, `git ls-files` shows nothing under the mission's runs/.
If a scenario cannot be reached without scripting a reopen or second final gate, keep it minimal: one failing final gate followed by a blocked or failed mission is enough. Do not change production code. If a test exposes a production bug, report it precisely in knownGaps instead of fixing it.

Verification, in priority order: `cargo test -p kranz-engine --test mission_test contract_output_`. Commit as soon as it passes. Then `cargo fmt --all` and `cargo clippy -p kranz-engine --all-targets -- -D warnings`. Do not run `cargo test --workspace`.

Done when:
- A deliberately failing final-gate assertion produces a finding with exit status and an artefactRef to a stored tail containing the failing line
- A command exceeding its time limit produces a finding with timedOut true and 'timed out' in evidence
- A secret-shaped string is scrubbed in the stored artefact
- Only the validator finding naming the failing assertion gets commandOutcome
- No runs/ file is tracked by git


## Milestone 3 — Contract lint steers authors to visible output, and the docs describe where failed output is kept

### 3.1 Advisory swallowed-output named contract gate

Context: Kranz engine (Rust). crates/engine/src/contract_gates.rs registers advisory named contract gates in a pipeline: vacuous-filter, wrong-polarity, host-shell-syntax, passes-on-base (approval only) and env-sensitive, with name constants such as `ENV_SENSITIVE` at about line 84 and registration at about lines 158-182. They run at approval, are recorded in plan.md's contract-lint section (crates/engine/src/contract_lint.rs) and are re-checked at the final gate (finalization.rs). They never refuse approval or add findings. Background: in an assertion of the form `out=$(cmd 2>&1) && printf '%s' "$out" | grep -q ...`, or `cmd 2>&1 | grep -qE ...`, nothing reaches the gate's stdout or stderr, so a failure leaves no evidence. The recommended visible form is `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`. It prints the output and keeps cmd's exit status.

Task: add a sixth advisory gate `swallowed-output` (constant SWALLOWED_OUTPUT), registered at the approval and final-gate surfaces exactly like env-sensitive, and judged per command assertion. It FAILS, naming the assertion id, when either holds:
(a) the command assigns a variable from a command substitution (`NAME=$(` or a backtick form) and never prints that variable in a statement whose output is not piped onward; a top-level `printf ... "$NAME"` or `echo "$NAME"` that is not followed by `|` counts as printed;
(b) the last stage of the final top-level pipeline is a quiet grep (`grep -q`, `grep -qE`, `grep -Eq`, `grep --quiet`, `grep -s -q` and similar flag bundles containing q), with no earlier `tee` to stderr or a file and no top-level print of the captured output.
Otherwise it PASSES. Keep the parsing heuristic and simple, in the style of the existing gates. Document its known false positives and negatives in a doc comment. Its verdict text must name the visible form above. Make sure the gate's verdict appears in plan.md's lint section, as the other gates' verdicts do.

Tests, all named with the prefix `swallowed_output_`:
- Flags `out=$(cargo test 2>&1) && printf '%s' "$out" | grep -q x`.
- Flags `cargo test --workspace f 2>&1 | grep -qE 'test result: ok\. [1-9]'`.
- Passes the visible form above.
- Passes `cargo fmt --all --check`.
- Passes `cmd 2>&1 | tee /dev/stderr | grep -q x`.
- The gate is advisory: a plan whose only issue is a flagged assertion still approves, and no finding is added at the final gate.
- The gate name appears in the registered gate list.
Update any existing test that asserts the exact number or list of named gates.

Verification, in priority order: `cargo test -p kranz-engine --lib swallowed_output_`, then `cargo test -p kranz-engine --lib contract_gates`, then `cargo test -p kranz-engine --lib contract_lint`. Commit as soon as the first two pass. Then `cargo fmt --all` and `cargo clippy -p kranz-engine --all-targets -- -D warnings`. Do not run `cargo test --workspace`.

Done when:
- swallowed-output flags the captured-but-unprinted form and the trailing quiet-grep form
- swallowed-output passes the documented visible form and plain commands
- The gate is advisory: it never refuses approval or adds a finding
- Its verdict is recorded at approval (plan.md lint section) and at the final gate like the other named gates

### 3.2 Document kept failed output, the visible anti-vacuity form, and recheck knowledge notes

Context: Kranz repo docs. docs/knowledge/validation/gates.md has, among others, these sections: 'Anti-vacuity test contract' (about line 345), 'Which shell runs a contract command' (it lists the named contract gates around line 401), 'Recorded contract command results' (about line 421) and 'Final-gate judgement'. AGENTS.md rule 5 (about line 66) gives the anti-vacuity form `cargo test --workspace <filter> 2>&1 | grep -qE 'test result: ok\. [1-9]'`. Knowledge notes have YAML frontmatter with `last_verified` and `verified_against`. `cargo run --locked --package kranz -- knowledge-refresh` reports a note as stale when a cited path changed after its last_verified date. Notes carry dated 'Rechecked YYYY-MM-DD (UTC) against ...' lines at the top of the body; read docs/knowledge/CONVENTIONS.md for the rule, including the human-note rule for `owner: human` notes. This mission changed:
- crates/engine/src/command_exec.rs (contract runner keeps a 64 KiB raw tail per stream);
- a new crates/engine/src/command_output.rs (writes runs/contract-output/<milestone>-<stage>-<assertion>-<n>.log, scrubbed before bounding to 64 KiB per stream keeping the end, header with exit/signal/timeout/limit/duration, a printed-nothing note);
- crates/engine/src/sandbox.rs and crates/engine/src/permissions.rs (runs/contract-output read-denied in every sandbox profile and by an agent permission deny, created before sessions spawn; under enforce: off with dangerouslyAllowAll nothing prevents the read, the same limit as other authority files);
- crates/engine/src/types.rs (Finding.commandOutcome: exitCode, signal, timedOut, couldNotStart, limitSecs, limitSource, artefactRef, printedNothing; engine-written only, validator values discarded);
- crates/engine/src/command_result.rs (contract.command.result gains artefactRef);
- orchestrator.rs and orchestrator/finalization.rs (final-gate and validation-round wiring; a validator finding naming a failing assertion gets that assertion's outcome; failure evidence adds an exit-status/artefact-path line);
- findings.rs (synthesized fix specs carry it);
- contract_gates.rs (new advisory swallowed-output gate, the sixth named gate).
Use `git diff $KRANZ_BASE_SHA --stat` to confirm the real set.

Task:
(1) In gates.md, add a section 'Kept output of failed contract commands'. It must state: the path and naming (runs/contract-output/...); that it is written only for a non-pass, at validation, not-yet-due and final-gate stages; the 64 KiB-per-stream tail-keeping bound and the scrub-before-bound order; that it is runtime state (gitignored runs/, never committed); that it cannot be read inside sandboxes, and the enforce: off / dangerouslyAllowAll limit; that the finding text keeps its existing 1500-char tail, so the event log shows nothing beyond the finding; the commandOutcome fields; and the artefactRef on contract.command.result.
(2) Update 'Recorded contract command results' to mention artefactRef.
(3) Rewrite 'Anti-vacuity test contract' to give the visible form `out=$(cargo test --workspace <filter> 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`. Explain why: the old pipe form prints nothing, and ignores cargo's exit status, so an earlier binary's `ok. 1 passed` can mask a later failure. Mention the m-7886d9 incident in one sentence.
(4) Add swallowed-output to the named-gate list.
(5) Update AGENTS.md rule 5 to the same visible form, with a one-line reason.
(6) Run knowledge-refresh, and for EVERY note it reports stale or unverifiable because of this mission's changes, add a dated Rechecked line describing what changed (or that nothing the note states changed) and bump last_verified to today's UTC date, following CONVENTIONS.md. Expect at least gates.md, child-containment.md, mission-pipeline.md, inviolable-invariants.md, glossary.md, CONVENTIONS.md and tracked-vs-runtime.md (which cites AGENTS.md). If the new module command_output.rs is described, add it to gates.md's verified_against.
Do not change code.

Verification, in priority order: `grep -q 'runs/contract-output/' docs/knowledge/validation/gates.md && grep -q 'swallowed-output' docs/knowledge/validation/gates.md && grep -q 'commandOutcome' docs/knowledge/validation/gates.md`, then `cargo run --locked --package kranz -- knowledge-refresh`, which must exit 0. Commit as soon as both pass.

Done when:
- gates.md describes where failed command output is kept, its bound, scrubbing, sandbox unreadability and the commandOutcome fields
- gates.md and AGENTS.md rule 5 give the visible anti-vacuity form that keeps exit status and prints output, with the reason
- gates.md lists swallowed-output among the named contract gates
- knowledge-refresh exits 0
