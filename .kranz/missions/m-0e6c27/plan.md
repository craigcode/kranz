# Mission plan — m-0e6c27

**Goal:** Make the Claude backend's tool-result denial signal depend on the result being a refusal (structure: is_error, a refusal-shaped leading line, recorded prefixes) instead of on words appearing anywhere in a successful command's output, proven with fixtures recorded from past missions including m-373b57, and audit the other backends for the same substring pattern.

Branch `kranz/mission-m-0e6c27` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Commands** (5; each is a prefix, so `x` also allows `x <anything>`):
- `git diff`
- `git show`
- `git log`
- `cargo test -p kranz-engine --test backend_claude_test`
- `cargo test -p kranz-engine --test runner_test`

**Write paths** (6; glob patterns the mission may change):
- `crates/engine/src/backend_claude.rs`
- `crates/engine/src/backend_*.rs`
- `crates/engine/src/acp_worker/**`
- `crates/engine/tests/**`
- `docs/scoping/validator-denial-false-positive.md`
- `CHANGELOG.md`

## Cost estimate

Estimated **$5.21 – $34.08** (expected ~$15.45). Rough estimate — live usage is authoritative; based on 63 completed mission(s).

Context-fit check (corpus p90 over 75 plan(s): 5164 chars / 25 files):
- **f-1-1** (Record real refusal shapes and the m-373b57 result as committed fixtures) — spec is 5630 chars (corpus p90: 5164)

## Considered alternatives

**Chosen approach:** Evidence first, then a narrow structural rule: commit verbatim recorded fixtures (m-373b57 plus real refusal shapes), keep every is_error-gated clause, and for non-error results match the hook/redirection refusal only on the leading line with whole-word refusal verbs, recorded as a D-X decision; prove it at parse level and runner level, then audit other backends with failing-first tests.

Rejected shapes:
- **Require is_error for the hook and output-redirection clauses outright** — Simplest, but it breaks the existing test asserting an is_error:false "operation blocked by PreToolUse hook" is denied and weakens the signal on a guess about Claude's hook shape, which could reopen the silent-abort false negative.
- **Add a denylist of benign contexts (e.g. ignore text that looks like a diff or a file listing)** — Keeps the substring match and patches around observed outputs; every new kind of output is another false positive, so it does not make the signal depend on refusal structure.
- **Fix only downstream (runner/orchestrator never parks for a denial on a successful tool result)** — Leaves denied flags wrong in transcripts and metrics (deniedToolResults) and spreads classification across two layers; the ticket places the defect in parse_user.

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** A successful (is_error:false) Claude tool result whose multi-line text is ordinary command output containing "hook" and "block" (and file names like src/webhooks/block_actions.rs) is not marked as denied.
  `cargo test -p kranz-engine --test backend_claude_test tool_result_successful_output_with_hook_and_block_is_not_denied 2>&1 | grep -E 'test result: ok[.] [1-9][0-9]* passed'`
- **[a2]** The verbatim m-373b57 tool result (the successful git diff of crates/slack/src/inbound.rs, recorded in a committed fixture) parses to a ToolResult that is not denied.
  `cargo test -p kranz-engine --test backend_claude_test tool_result_m373b57_recorded_git_diff_is_not_denied 2>&1 | grep -E 'test result: ok[.] [1-9][0-9]* passed'`
- **[a3]** Every real refusal shape recorded verbatim from past mission transcripts in crates/engine/tests/fixtures/claude_refusal_shapes.jsonl is still marked as denied.
  `cargo test -p kranz-engine --test backend_claude_test tool_result_recorded_refusal_shapes_are_denied 2>&1 | grep -E 'test result: ok[.] [1-9][0-9]* passed'`
- **[a4]** Running the recorded m-373b57 tool_use + tool_result pair through the runner records no denied command and no stopping denied command, while a refusal result for the same tool call in the same harness is recorded as a denied command (non-vacuous control).
  `cargo test -p kranz-engine --test runner_test m373b57_recorded_git_diff_records_no_denied_command 2>&1 | grep -E 'test result: ok[.] [1-9][0-9]* passed'`
- **[a5]** The whole Claude backend test binary passes, including the pre-existing denial tests (tool_result_denied_heuristic, tool_result_structured_refusals_are_denials, tool_result_hook_substring_alone_is_not_a_denial, tool_result_content_array_form_is_flattened).
  `cargo test -p kranz-engine --test backend_claude_test`
- **[a6]** No existing line of crates/engine/tests/backend_claude_test.rs is removed or altered: the existing real-denial-shape tests are unchanged and the mission only adds tests.
  `! git diff $KRANZ_BASE_SHA -- crates/engine/tests/backend_claude_test.rs | grep -E '^-([^-]|$)'`
- **[a7]** The m-373b57 fixture is the real recorded result: it carries the original tool_use_id, is_error:false, and the diff text containing hooks.slack and block.
  `f=crates/engine/tests/fixtures/m-373b57-git-diff-tool-result.jsonl; test -s $f && grep -q 'toolu_01V8R9v2T2wxaPdxZ8GBHNhX' $f && grep -q '"is_error":false' $f && grep -q 'hooks.slack' $f && grep -q 'block_actions' $f`
- **[a8]** A scoping note records the observed real refusal shapes and the classifier choice as a D-X decision.
  `test -s docs/scoping/validator-denial-false-positive.md && grep -q 'D-X' docs/scoping/validator-denial-false-positive.md && grep -qi 'is_error' docs/scoping/validator-denial-false-positive.md`
- **[a9]** The scoping note contains an Other backends section reporting the audit of the non-Claude classifiers.
  `grep -qiE '^## Other backends' docs/scoping/validator-denial-false-positive.md`
- **[a10]** The mission changes only engine source/tests, the scoping note, the changelog and Kranz mission bookkeeping; no contract or protocol file changes.
  `! git diff --name-only $KRANZ_BASE_SHA | grep -vE '^(crates/engine/(src|tests)/|docs/scoping/validator-denial-false-positive[.]md$|CHANGELOG[.]md$|[.]kranz/(missions|lessons)/)'`
- **[a11]** The workspace is rustfmt-clean.
  `cargo fmt --all -- --check`
- **[a12]** The engine crate is clippy-clean with warnings denied, including test targets.
  `cargo clippy -p kranz-engine --all-targets -- -D warnings`
- **[a13]** In parse_user, every is_error-gated clause keeps its previous semantics; for a non-error result the hook and output-redirection clauses no longer match words anywhere in the text but only a refusal-shaped leading line (or a fixed refusal prefix recorded in the scoping note); the doc comment states the new rule, the residual risk, and that the false-positive/false-negative trade-off still holds. *(agent judgement)*
- **[a14]** The scoping note's Other backends section names every non-Claude backend classifier with file:line and states whether it matches bare output substrings; any classifier change in a non-Claude backend is accompanied by a test that fails on the base commit's behaviour and passes after the change, and no backend is changed without such a test. *(agent judgement)*
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a5] cargo test -p kranz-engine --test backend_claude_test; [a6] ! git diff $KRANZ_BASE_SHA -- crates/engine/tests/backend_claude_test.rs | grep -E '^-([^-]|$)'; [a10] ! git diff --name-only $KRANZ_BASE_SHA | grep -vE '^(crates/engine/(src|tests)/|docs/scoping/validator-denial-false-positive[.]md$|CHANGELOG[.]md$|[.]kranz/(missions|lessons)/)'; [a11] cargo fmt --all -- --check; [a12] cargo clippy -p kranz-engine --all-targets -- -D warnings
base-expected-to-fail (benign): [a1] cargo test -p kranz-engine --test backend_claude_test tool_result_successful_output_with_hook_and_block_is_not_denied 2>&1 | grep -E 'test result: ok[.] [1-9][0-9]* passed'; [a2] cargo test -p kranz-engine --test backend_claude_test tool_result_m373b57_recorded_git_diff_is_not_denied 2>&1 | grep -E 'test result: ok[.] [1-9][0-9]* passed'; [a3] cargo test -p kranz-engine --test backend_claude_test tool_result_recorded_refusal_shapes_are_denied 2>&1 | grep -E 'test result: ok[.] [1-9][0-9]* passed'; [a4] cargo test -p kranz-engine --test runner_test m373b57_recorded_git_diff_records_no_denied_command 2>&1 | grep -E 'test result: ok[.] [1-9][0-9]* passed'; [a7] f=crates/engine/tests/fixtures/m-373b57-git-diff-tool-result.jsonl; test -s $f && grep -q 'toolu_01V8R9v2T2wxaPdxZ8GBHNhX' $f && grep -q '"is_error":false' $f && grep -q 'hooks.slack' $f && grep -q 'block_actions' $f; [a8] test -s docs/scoping/validator-denial-false-positive.md && grep -q 'D-X' docs/scoping/validator-denial-false-positive.md && grep -qi 'is_error' docs/scoping/validator-denial-false-positive.md; [a9] grep -qiE '^## Other backends' docs/scoping/validator-denial-false-positive.md

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: PASS
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a5] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo test -p kranz-engine --test backend_claude_test`
  [a6] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `! git diff $KRANZ_BASE_SHA -- crates/engine/tests/backend_claude_test.rs | grep -E '^-([^-]|$)'`
  [a10] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `! git diff --name-only $KRANZ_BASE_SHA | grep -vE '^(crates/engine/(src|tests)/|docs/scoping/validator-denial-false-positive[.]md$|CHANGELOG[.]md$|[.]kranz/(missions|lessons)/)'`
  [a11] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo fmt --all -- --check`
  [a12] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo clippy -p kranz-engine --all-targets -- -D warnings`
- env-sensitive: PASS
- swallowed-output: PASS


## Milestone 1 — Claude backend marks only refusals as denials

### 1.1 Record real refusal shapes and the m-373b57 result as committed fixtures

Repo: Rust workspace (engine crate package name `kranz-engine`). Background: `parse_user` in `crates/engine/src/backend_claude.rs` (~line 678-724) turns Claude Code stream-json `type:"user"` lines into `AgentEvent::ToolResult { denied, .. }`. Two of its clauses ignore `is_error` and match substrings anywhere in the text: (a) contains "hook" AND one of "block"/"denied"/"reject"; (b) contains "output redirection" AND "blocked". In mission m-373b57 a validator's successful `git diff` of `crates/slack/src/inbound.rs` (output contains `https://hooks.slack/g` and `block_actions`) was marked denied, recorded as a denied command, and parked the milestone for a grant that timed out. This feature does NOT change the classifier. It gathers evidence and commits fixtures that later features test against.

Recorded transcripts live OUTSIDE your worktree (gitignored runtime data) at absolute paths `/Users/craigmartin/Data/kranz/.kranz/missions/*/runs/*.jsonl` (raw stream-json, one JSON object per line, very long lines; `type:"user"` lines carry `message.content[]` blocks `{"type":"tool_result","content":<string or [{type:text,text}]>,"is_error":bool,"tool_use_id":...}`). Python may be unavailable: use `grep -n`, `grep -oE '.{0,160}PATTERN.{0,160}'`, `sed -n 'Np'`, `wc -c`.

Tasks:
1. Create `crates/engine/tests/fixtures/m-373b57-git-diff-tool-result.jsonl` by copying lines 72 and 73 VERBATIM from `/Users/craigmartin/Data/kranz/.kranz/missions/m-373b57/runs/efb31d44-ec0d-486e-824e-16ed0f4630b5.jsonl` (`sed -n '72,73p' <src> > <fixture>`). Line 72 is the assistant `tool_use` (id `toolu_01V8R9v2T2wxaPdxZ8GBHNhX`, Bash command `git diff f6770281ee0a401df661976814617a5a087b3b01 HEAD -- crates/slack/src/inbound.rs 2>&1 | grep -v "cache file"`); line 73 is the user `tool_result` for it, `is_error:false`, ~27 KB. Never edit the `message.content` tool_result block. If the engine's secret scan refuses the commit because of this fixture, you may drop only the top-level `tool_use_result` field of line 73 (a duplicate of the content) and say so in your report; if it is still refused, stop and report the scan finding verbatim. If the source file is unreadable from your session, stop and report the exact error (do not reconstruct or invent the content).
2. Survey the transcripts for GENUINE refusals: hook blocks (search case-insensitively for `hook`, `PreToolUse`, `blocked by`), output-redirection blocks (`redirection`), permission refusals (`permission`, `requires approval`, `Contains expansion`, `was blocked`, `denied`). For each distinct shape record: the verbatim first ~200 chars of the tool_result text, `is_error`, string vs array content, whether there is a fixed prefix, count, and one source (mission/run file/line). Answer explicitly: does ANY genuine hook block or output-redirection block appear with `is_error:false`? Also look at how kranz's own hook reports a block (`crates/cli/src/hook_guard.rs`, `crates/engine/src/hook_gates.rs`, `crates/engine/src/permissions.rs`) and quote its block message literal(s) with file:line. Also count is_error:false results the current clause (a) would flag that are plainly command output (false positives), with 2-3 examples.
3. Create `crates/engine/tests/fixtures/claude_refusal_shapes.jsonl`: one VERBATIM `type:"user"` line (copied with `sed -n 'Np'`) per distinct genuine refusal shape found in step 2, at most 12 lines, each under 20 KB, preferring lines with a single tool_result block. Include every hook-block and output-redirection-block shape you found. Never include a line whose tool_result text is ordinary command output.
4. Write `docs/scoping/validator-denial-false-positive.md` (new; model its style on `docs/scoping/validator-park-only-when-denial-stopped-it.md`): sections `## Problem` (the m-373b57 incident), `## Observed refusal shapes` (the step-2 table with sources and the explicit is_error:false answer), `## False positives observed`, and `## Decision D-X: classifier rule` stating the rule the next feature implements: is_error-gated clauses unchanged; the hook and redirection clauses keep their current anywhere-in-text match when `is_error` is true; when `is_error` is false they match only on the FIRST non-empty line of the text, the hook clause requiring "hook" plus a whole word "blocked", "denied" or "rejected" (so `block_actions`/`hooks.slack` in output never qualify), plus any fixed refusal prefix you observed (quote it). State plainly whether a real hook block can be told apart from command output by structure alone, and the residual risk (e.g. an is_error:false output whose first line reads like a refusal; an erroring command whose output contains the words). Leave a placeholder heading `## Other backends` with the line `Pending: audited in a later feature.`
5. Add test `claude_recorded_fixtures_parse_as_tool_results` to `crates/engine/tests/backend_claude_test.rs` (APPEND only; do not modify or remove any existing line in that file): for each line of both fixture files, `parse_stream_line` yields events; assert the m-373b57 user line yields exactly one `ToolResult` and each refusal-shapes line yields at least one `ToolResult`. Load fixtures the way the existing `fixture_path()` helper in that file does (CARGO_MANIFEST_DIR + tests/fixtures).

Verification commands, in priority order (run only these filtered ones; never `cargo test --workspace`): `cargo test -p kranz-engine --test backend_claude_test claude_recorded_fixtures_parse_as_tool_results`, then `cargo fmt --all -- --check`. Commit as soon as the fixtures, note and test are in place and the test passes. Do not touch `crates/engine/src/`.

Done when:
- crates/engine/tests/fixtures/m-373b57-git-diff-tool-result.jsonl holds the verbatim recorded lines: it contains toolu_01V8R9v2T2wxaPdxZ8GBHNhX, "is_error":false, hooks.slack and block_actions
- crates/engine/tests/fixtures/claude_refusal_shapes.jsonl exists with 1-12 verbatim recorded refusal lines, none of which is ordinary command output
- claude_recorded_fixtures_parse_as_tool_results passes: the m-373b57 user line parses to exactly one ToolResult and every refusal-shapes line to at least one
- docs/scoping/validator-denial-false-positive.md records each observed refusal shape with is_error value and source, answers whether any genuine hook/redirection block has is_error:false, and contains a D-X decision section with the classifier rule
- no existing line in crates/engine/tests/backend_claude_test.rs is changed or removed

### 1.2 Narrow the Claude hook and output-redirection clauses to refusal shapes

Repo: Rust workspace (engine package `kranz-engine`). `parse_user` in `crates/engine/src/backend_claude.rs` (~line 678-724) computes `denied` for each Claude Code `tool_result` block:
```
let denied = (is_error && lower.contains("permission"))
    || (lower.contains("hook") && (lower.contains("block") || lower.contains("denied") || lower.contains("reject")))
    || (is_error && lower.contains("requires approval"))
    || (is_error && lower.contains("contains expansion"))
    || (lower.contains("output redirection") && lower.contains("blocked"));
```
The hook and redirection clauses ignore `is_error`, so a successful command whose output merely contains the words is marked denied (mission m-373b57: a successful `git diff` containing `hooks.slack` and `block_actions` parked a milestone for an hour-long grant and blocked the mission). The trade-off in the doc comment still holds: a false positive parks a visible deny-by-default grant; a false negative silently aborts a session. Narrow the false positive without reopening the false negative.

FIRST read `docs/scoping/validator-denial-false-positive.md` (written by the previous feature): it lists the real refusal shapes recorded from past missions and section `Decision D-X: classifier rule`. Implement that rule. If the note is absent, implement this default rule and add the D-X section yourself: (1) the three is_error-gated clauses stay exactly as they are; (2) when `is_error` is true the hook and redirection clauses keep their current anywhere-in-text match; (3) when `is_error` is false they look only at the first non-empty line of the text (trimmed, lowercased): the hook clause requires "hook" AND a whole word `blocked`, `denied` or `rejected` (word boundary: the neighbouring chars are not ASCII alphanumeric or `_`), and the redirection clause requires "output redirection" and "blocked" on that line; (4) also match any fixed refusal prefix the note records. Keep it simple: small private helper fns are fine, no new dependencies (no regex crate unless it is already a dependency of kranz-engine). Update the doc comment above `parse_user` to state the new rule, why, the residual risk, and that the trade-off still holds.

Tests, APPENDED to `crates/engine/tests/backend_claude_test.rs` (do not modify or remove ANY existing line in that file; the existing tests `tool_result_denied_heuristic`, `tool_result_structured_refusals_are_denials`, `tool_result_hook_substring_alone_is_not_a_denial`, `tool_result_content_array_form_is_flattened` must pass unchanged, including that `"operation blocked by PreToolUse hook"` with is_error=false is still denied). Use the existing helper `tool_result_line(text, is_error)` and the existing `fixture_path()` style for fixture loading:
- `tool_result_successful_output_with_hook_and_block_is_not_denied`: is_error=false inputs that are realistic command output, each asserting `!denied`: a multi-line git diff snippet containing `response_url: Some("https://hooks.slack/g")` and `/// Deny a parked capability grant from a button (block the milestone).`; a single line `src/webhooks/block_actions.rs`; a `git log --oneline` style listing like `a1b2c3d fix: webhook retries\ne4f5a6b feat: block kit cards`; a grep hit line whose FIRST line is ordinary output and a later line says `operation blocked by PreToolUse hook`.
- `tool_result_m373b57_recorded_git_diff_is_not_denied`: read `crates/engine/tests/fixtures/m-373b57-git-diff-tool-result.jsonl`, parse line 2 (the user line) with `parse_stream_line`, assert exactly one `ToolResult` with `denied == false`; also assert the fixture text contains "hook" and "block" (lowercased) so the test is not vacuous.
- `tool_result_recorded_refusal_shapes_are_denied`: parse every line of `crates/engine/tests/fixtures/claude_refusal_shapes.jsonl`; assert every `ToolResult` produced is `denied == true` and that at least one line was checked.
If a recorded refusal shape is not denied by the rule, fix the rule (not the fixture) and record the adjustment in the D-X section of the scoping note.

Also add one `- Fixed:` entry under `## Unreleased` in `CHANGELOG.md`: a successful command whose output contains words like "hook" and "block" is no longer treated as a permission denial and no longer parks the milestone for a grant.

Verification commands in priority order (run only these filtered ones; never `cargo test --workspace`): `cargo test -p kranz-engine --test backend_claude_test tool_result_`, `cargo test -p kranz-engine --test backend_claude_test`, `cargo fmt --all -- --check`, `cargo clippy -p kranz-engine --all-targets -- -D warnings`. Commit as soon as the criteria-encoding tests pass, then run the slower checks.

Done when:
- tool_result_successful_output_with_hook_and_block_is_not_denied passes: realistic is_error=false command output containing hook/block words (including src/webhooks/block_actions.rs and a later-line refusal phrase) is not denied
- tool_result_m373b57_recorded_git_diff_is_not_denied passes against the committed recorded fixture and asserts the fixture contains both words
- tool_result_recorded_refusal_shapes_are_denied passes: every recorded real refusal shape is still denied, and at least one line is checked
- all pre-existing backend_claude_test tests pass with no existing line of the test file changed (operation blocked by PreToolUse hook with is_error=false still denied)
- is_error-gated clauses keep their previous behaviour; doc comment on parse_user describes the new rule and residual risk
- CHANGELOG.md has a Fixed entry under Unreleased; fmt and clippy -D warnings are clean

### 1.3 Runner-level test: the m-373b57 result records no denied command

Repo: Rust workspace (engine package `kranz-engine`). The Claude backend's `parse_user` (crates/engine/src/backend_claude.rs) now marks a tool result denied only for refusal shapes; a successful `git diff` from mission m-373b57 whose output contains `hooks.slack` and `block_actions` is no longer denied at parse level. The ticket's acceptance asks for proof one level up: that no DENIED COMMAND is recorded for that result. Denied commands are collected in `crates/engine/src/runner.rs` (look for `denied_commands` and `stopping_denied_command` on the run outcome; they pair a `ToolUse` summary — the Bash command — with a following `ToolResult { denied: true }`). Find how existing tests in `crates/engine/tests/runner_test.rs` drive a run with scripted events and assert on denied commands (grep `denied` in that file; `crates/engine/src/backend_mock.rs` scripts `AgentEvent`s).

Add test `m373b57_recorded_git_diff_records_no_denied_command` to `crates/engine/tests/runner_test.rs`:
1. Read `crates/engine/tests/fixtures/m-373b57-git-diff-tool-result.jsonl` (committed; line 1 = assistant tool_use id `toolu_01V8R9v2T2wxaPdxZ8GBHNhX` running `git diff f6770281ee0a401df661976814617a5a087b3b01 HEAD -- crates/slack/src/inbound.rs 2>&1 | grep -v "cache file"`; line 2 = the user tool_result, is_error:false). Turn each line into events with `kranz_engine::backend_claude::parse_stream_line` (check the public path) so the real classifier decides `denied`.
2. Feed those events, followed by whatever terminal event the existing harness needs (e.g. a successful `Result`), through the same runner harness the existing denied-command tests use. Assert the outcome records no denied commands and no stopping denied command.
3. Non-vacuous control in the same test: run the same harness with the same tool_use line but a refusal tool_result for the same tool_use_id — build it as a `type:"user"` JSON line with `is_error: true` and the text of a recorded refusal from `crates/engine/tests/fixtures/claude_refusal_shapes.jsonl` (prefer a permission/approval refusal) — and assert the git diff command IS recorded as a denied command.
If the runner cannot be driven with parsed Claude events without changing product code, a small `#[cfg(test)]`-free public test seam is NOT allowed; instead use the existing harness exactly as other runner tests do and convert parsed events into whatever the mock backend accepts. Do not change runner product behaviour.

Verification commands in priority order (filtered only; never `cargo test --workspace`): `cargo test -p kranz-engine --test runner_test m373b57_recorded_git_diff_records_no_denied_command`, `cargo fmt --all -- --check`, `cargo clippy -p kranz-engine --all-targets -- -D warnings`. Commit as soon as the test passes.

Done when:
- m373b57_recorded_git_diff_records_no_denied_command passes: the recorded m-373b57 tool_use + tool_result, classified by the real parse_stream_line, yields no denied command and no stopping denied command
- the same test's control run, with an is_error refusal for the same tool call, records the git diff command as denied
- no runner product code changes; fmt and clippy -D warnings are clean


## Milestone 2 — Other backends audited for the substring pattern

### 2.1 Audit non-Claude backend denial classifiers and fix only what a test demonstrates

Repo: Rust workspace (engine package `kranz-engine`). Background: the Claude backend's `parse_user` (crates/engine/src/backend_claude.rs) used to mark a tool result denied when words like "hook" and "block" appeared anywhere in a successful command's output (mission m-373b57: a successful git diff parked a milestone for a grant). That was fixed earlier in this mission; see `docs/scoping/validator-denial-false-positive.md`. The other agent backends have their own classifiers that set `denied` (or equivalent) on tool results. Task: check each for the same bug pattern, report, and fix only what a test demonstrates.

1. Enumerate every non-Claude backend: `ls crates/engine/src/backend_*.rs` and `crates/engine/src/acp_worker/` (plus any other module constructing `AgentEvent::ToolResult`; `grep -rn 'ToolResult {' crates/engine/src`). For each, find the code deciding `denied` (file:line, quote it) and the structured signal its protocol offers (exit code, status, decline/refusal event type, is_error). Existing fixtures are in `crates/engine/tests/fixtures/` (codex_exec_*.jsonl, droid_exec_*.json, kimi_exec_*.jsonl, ...); tests in `crates/engine/tests/*_test.rs` and in-module tests.
2. For each backend whose classifier inspects output text, write a characterization test (in that backend's existing test file or in-module test module, following its conventions) feeding a SUCCESSFUL tool result whose output contains `hook`, `block`, `permission denied`, `rejected` and `output redirection is blocked` as plain command output, asserting it is NOT denied, and keep a sibling assertion that the backend's genuine refusal shape (taken from its existing fixture/test) IS denied. Name each test `<backend>_successful_output_with_refusal_words_is_not_denied`.
3. If a characterization test fails against the current code, that demonstrates the bug: fix that backend minimally so its denial depends on the protocol's refusal structure, keeping every existing test of that backend passing unchanged. If a test passes, keep it as a regression guard and change no product code for that backend. Never change a backend without a failing-first test, and do not alter any existing test line.
4. In `docs/scoping/validator-denial-false-positive.md`, replace the placeholder under `## Other backends` with one entry per backend: file:line of its classifier, quoted expression, whether it matched bare output substrings, the test added, and whether it was fixed. If a backend has no denial classification at all, say so. If you fixed any backend, add a `- Fixed:` line to `## Unreleased` in `CHANGELOG.md`.

Do not touch `crates/engine/src/backend_claude.rs`. Verification commands in priority order (filtered only; never `cargo test --workspace`): each new test by name, e.g. `cargo test -p kranz-engine --test <file> <test_name>` or `cargo test -p kranz-engine --lib <test_name>`; then the touched backends' whole test files; then `cargo fmt --all -- --check` and `cargo clippy -p kranz-engine --all-targets -- -D warnings`. Commit as soon as the criteria-encoding tests pass.

Done when:
- every backend whose classifier inspects output text has a <backend>_successful_output_with_refusal_words_is_not_denied test that passes and also asserts its genuine refusal shape is still denied
- any product change to a non-Claude backend is preceded by a test that fails on the old behaviour; backends whose tests pass have no product change
- the scoping note's Other backends section lists every backend with classifier file:line, the quoted expression, substring-pattern finding, test name, and fixed/not-fixed
- all existing tests of touched backends pass unchanged; fmt and clippy -D warnings are clean
