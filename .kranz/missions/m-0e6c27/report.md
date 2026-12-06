# Mission report — m-0e6c27

**Goal:** Make the Claude backend's tool-result denial signal depend on the result being a refusal (structure: is_error, a refusal-shaped leading line, recorded prefixes) instead of on words appearing anywhere in a successful command's output, proven with fixtures recorded from past missions including m-373b57, and audit the other backends for the same substring pattern.

Branch `kranz/mission-m-0e6c27` (from `main`). Plan of record: [plan.md](plan.md).

## The plan

2 milestones, 5 features, gated by 14 contract assertions (12 command, 2 judgement).

1. **Claude backend marks only refusals as denials**
   - Record real refusal shapes and the m-373b57 result as committed fixtures — Repo: Rust workspace (engine crate package name `kranz-engine`).
   - Narrow the Claude hook and output-redirection clauses to refusal shapes — Repo: Rust workspace (engine package `kranz-engine`).
   - Runner-level test: the m-373b57 result records no denied command — Repo: Rust workspace (engine package `kranz-engine`).
2. **Other backends audited for the substring pattern**
   - Audit non-Claude backend denial classifiers and fix only what a test demonstrates — Repo: Rust workspace (engine package `kranz-engine`).

**Chosen approach:** Evidence first, then a narrow structural rule: commit verbatim recorded fixtures (m-373b57 plus real refusal shapes), keep every is_error-g…
**Elapsed:** 3h 19m 52s
**Tokens:** 620 in / 198528 out / 20065718 cache read / 961454 cache write
**Cost:** $12.90 actual vs $5.21–$34.08 estimated (expected $15.45)
**Interventions:** 0 (0 steers, 0 grant decisions, 0 revision rulings, 0 operator unblocks)

## Workspace
- **Isolation:** `worktree`
- **Worker/validator cwd:** `/var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-wt-8fc3563e44c243a57868260c-m-0e6c27-_integration`
- **Sandbox:** worker `off`; scrutiny `off`; functional `off`
- **Provider:** local-worktree (source isolation) · template: worktree · no workspace contract
- **Workspace contract:** no workspace contract (source isolation only)
- **Preflight:** preflight: 1 issue(s): [warn] command assertion [a6] uses '!', which was not found on PATH

## What shipped

### Milestone 1 — Claude backend marks only refusals as denials ✅

- ✅ **Record real refusal shapes and the m-373b57 result as committed fixtures** — 1 run
  Repo: Rust workspace (engine crate package name `kranz-engine`).
  - `f811178` [f-1-1] record real refusal shapes and the m-373b57 result as fixtures
  - ✓ crates/engine/tests/fixtures/m-373b57-git-diff-tool-result.jsonl holds the verbatim recorded lines: it contains toolu_01V8R9v2T2wxaPdxZ8GBHNhX, "is_error":false, hooks.slack and block_actions
  - ✓ crates/engine/tests/fixtures/claude_refusal_shapes.jsonl exists with 1-12 verbatim recorded refusal lines, none of which is ordinary command output
  - ✓ claude_recorded_fixtures_parse_as_tool_results passes: the m-373b57 user line parses to exactly one ToolResult and every refusal-shapes line to at least one
  - ✓ docs/scoping/validator-denial-false-positive.md records each observed refusal shape with is_error value and source, answers whether any genuine hook/redirection block has is_error:false, and contains a D-X decision section with the classifier rule
  - ✓ no existing line in crates/engine/tests/backend_claude_test.rs is changed or removed
- ✅ **Narrow the Claude hook and output-redirection clauses to refusal shapes** — 2 runs, 1 respawn
  Repo: Rust workspace (engine package `kranz-engine`).
  - `a48eeeb` [f-1-2] narrow Claude hook/redirection denial clauses to refusal shapes
  - `1f4eb29` [f-1-2] fmt
  - `12751e4` [f-1-2] fix doc placement, restore is_error clause semantics, clean up note
  - ✓ tool_result_successful_output_with_hook_and_block_is_not_denied passes: realistic is_error=false command output containing hook/block words (including src/webhooks/block_actions.rs and a later-line refusal phrase) is not denied
  - ✓ tool_result_m373b57_recorded_git_diff_is_not_denied passes against the committed recorded fixture and asserts the fixture contains both words
  - ✓ tool_result_recorded_refusal_shapes_are_denied passes: every recorded real refusal shape is still denied, and at least one line is checked
  - ✓ all pre-existing backend_claude_test tests pass with no existing line of the test file changed (operation blocked by PreToolUse hook with is_error=false still denied)
  - ✓ is_error-gated clauses keep their previous behaviour; doc comment on parse_user describes the new rule and residual risk
  - ✓ CHANGELOG.md has a Fixed entry under Unreleased; fmt and clippy -D warnings are clean
- ✅ **Runner-level test: the m-373b57 result records no denied command** — 1 run
  Repo: Rust workspace (engine package `kranz-engine`).
  - `df57aad` [f-1-3] add runner-level proof that m-373b57 git diff records no denied command
  - ✓ m373b57_recorded_git_diff_records_no_denied_command passes: the recorded m-373b57 tool_use + tool_result, classified by the real parse_stream_line, yields no denied command and no stopping denied command
  - ✓ the same test's control run, with an is_error refusal for the same tool call, records the git diff command as denied
  - ✓ no runner product code changes; fmt and clippy -D warnings are clean
- ✅ **Require a whole-word hook/hooks on the first line for non-error hook denials, and state the residual risk** *(fix)* — 1 run
  Repo: Rust workspace (engine package `kranz-engine`).
  - `46dd3be` [ms-1-fix-1-1] require whole-word hook/hooks in first-line hook-denial check
  - ✓ tool_result_hook_inside_another_word_on_first_line_is_not_denied passes: is_error=false first lines 'webhooks: delivery blocked by upstream rate limit' and 'src/githooks/pre-commit.sh: rejected 2 files' are not denied, while 'operation blocked by PreToolUse hook' and 'PreToolUse:Bash hook error: kranz hook gate (out-of-contract-write) blocked Bash' are denied
  - ✓ all pre-existing and earlier-added tool_result_* tests in backend_claude_test.rs pass, and no existing line of that file is changed or removed
  - ✓ only hook_block_on_first_line changes in product code; the is_error:true branch and all other parse_user clauses are byte-identical
  - ✓ the parse_user doc comment and the scoping note's D-X residual-risk text name the remaining exposure (a whole-word hook/hooks plus a whole-word refusal verb on the first line of a successful result) and keep the trade-off statement
  - ✓ cargo fmt --all -- --check and cargo clippy -p kranz-engine --all-targets -- -D warnings are clean

### Milestone 2 — Other backends audited for the substring pattern ✅

- ✅ **Audit non-Claude backend denial classifiers and fix only what a test demonstrates** — 1 run
  Repo: Rust workspace (engine package `kranz-engine`).
  - `5066aa5` [f-2-1] audit non-Claude backends for the denial-substring pattern
  - ✓ every backend whose classifier inspects output text has a <backend>_successful_output_with_refusal_words_is_not_denied test that passes and also asserts its genuine refusal shape is still denied
  - ✓ any product change to a non-Claude backend is preceded by a test that fails on the old behaviour; backends whose tests pass have no product change
  - ✓ the scoping note's Other backends section lists every backend with classifier file:line, the quoted expression, substring-pattern finding, test name, and fixed/not-fixed
  - ✓ all existing tests of touched backends pass unchanged; fmt and clippy -D warnings are clean

## Validation history

### ms-1 round 1 — Claude backend marks only refusals as denials

- [minor] a5 (whole backend_claude_test binary passes) — Running `cargo test -p kranz-engine --test backend_claude_test` in this worktree reports `FAILED. 42 passed; 2 failed` — the two failures are `fake_cli::abort_kills_the_whole_process_tree_not_just_the… [truncated]
- [minor] a13 / parse_user hook clause residual-risk completeness — `hook_block_on_first_line` (backend_claude.rs) checks `line.contains("hook")` as a plain substring (not whole-word), while only `blocked`/`denied`/`rejected` are whole-word-bounded via `contains_whole… [truncated]

Disposition: 1 fix feature(s) created.

### ms-1 round 2 — Claude backend marks only refusals as denials

No findings.

### ms-2 round 1 — Other backends audited for the substring pattern

No findings.

## Contract outcomes

- ✅ **[a1]** A successful (is_error:false) Claude tool result whose multi-line text is ordinary command output containing "hook" and "block" (and file names like src/webhooks/block_actions.rs) is not marked as denied. *(command: `cargo test -p kranz-engine --test backend_claude_test tool_result_successful_output_with_hook_and_block_is_not_denied 2>&1 | grep -E 'test result: ok[.] [1-9][0-9]* passed'`)*
- ✅ **[a2]** The verbatim m-373b57 tool result (the successful git diff of crates/slack/src/inbound.rs, recorded in a committed fixture) parses to a ToolResult that is not denied. *(command: `cargo test -p kranz-engine --test backend_claude_test tool_result_m373b57_recorded_git_diff_is_not_denied 2>&1 | grep -E 'test result: ok[.] [1-9][0-9]* passed'`)*
- ✅ **[a3]** Every real refusal shape recorded verbatim from past mission transcripts in crates/engine/tests/fixtures/claude_refusal_shapes.jsonl is still marked as denied. *(command: `cargo test -p kranz-engine --test backend_claude_test tool_result_recorded_refusal_shapes_are_denied 2>&1 | grep -E 'test result: ok[.] [1-9][0-9]* passed'`)*
- ✅ **[a4]** Running the recorded m-373b57 tool_use + tool_result pair through the runner records no denied command and no stopping denied command, while a refusal result for the same tool call in the same harness is recorded as a denied command (non-vacuous control). *(command: `cargo test -p kranz-engine --test runner_test m373b57_recorded_git_diff_records_no_denied_command 2>&1 | grep -E 'test result: ok[.] [1-9][0-9]* passed'`)*
- ✅ **[a5]** The whole Claude backend test binary passes, including the pre-existing denial tests (tool_result_denied_heuristic, tool_result_structured_refusals_are_denials, tool_result_hook_substring_alone_is_not_a_denial, tool_result_content_array_form_is_flattened). *(command: `cargo test -p kranz-engine --test backend_claude_test`)*
- ✅ **[a6]** No existing line of crates/engine/tests/backend_claude_test.rs is removed or altered: the existing real-denial-shape tests are unchanged and the mission only adds tests. *(command: `! git diff $KRANZ_BASE_SHA -- crates/engine/tests/backend_claude_test.rs | grep -E '^-([^-]|$)'`)*
- ✅ **[a7]** The m-373b57 fixture is the real recorded result: it carries the original tool_use_id, is_error:false, and the diff text containing hooks.slack and block. *(command: `f=crates/engine/tests/fixtures/m-373b57-git-diff-tool-result.jsonl; test -s $f && grep -q 'toolu_01V8R9v2T2wxaPdxZ8GBHNhX' $f && grep -q '"is_error":false' $f && grep -q 'hooks.slack' $f && grep -q 'block_actions' $f`)*
- ✅ **[a8]** A scoping note records the observed real refusal shapes and the classifier choice as a D-X decision. *(command: `test -s docs/scoping/validator-denial-false-positive.md && grep -q 'D-X' docs/scoping/validator-denial-false-positive.md && grep -qi 'is_error' docs/scoping/validator-denial-false-positive.md`)*
- ✅ **[a9]** The scoping note contains an Other backends section reporting the audit of the non-Claude classifiers. *(command: `grep -qiE '^## Other backends' docs/scoping/validator-denial-false-positive.md`)*
- ✅ **[a10]** The mission changes only engine source/tests, the scoping note, the changelog and Kranz mission bookkeeping; no contract or protocol file changes. *(command: `! git diff --name-only $KRANZ_BASE_SHA | grep -vE '^(crates/engine/(src|tests)/|docs/scoping/validator-denial-false-positive[.]md$|CHANGELOG[.]md$|[.]kranz/(missions|lessons)/)'`)*
- ✅ **[a11]** The workspace is rustfmt-clean. *(command: `cargo fmt --all -- --check`)*
- ✅ **[a12]** The engine crate is clippy-clean with warnings denied, including test targets. *(command: `cargo clippy -p kranz-engine --all-targets -- -D warnings`)*
- ✅ **[a13]** In parse_user, every is_error-gated clause keeps its previous semantics; for a non-error result the hook and output-redirection clauses no longer match words anywhere in the text but only a refusal-shaped leading line (or a fixed refusal prefix recorded in the scoping note); the doc comment states the new rule, the residual risk, and that the false-positive/false-negative trade-off still holds. *(agent judgement)*
- ✅ **[a14]** The scoping note's Other backends section names every non-Claude backend classifier with file:line and states whether it matches bare output substrings; any classifier change in a non-Claude backend is accompanied by a test that fails on the base commit's behaviour and passes after the change, and no backend is changed without such a test. *(agent judgement)*

All assertions passed at the final contract gate (waivers, if any, appear in the validation history).
