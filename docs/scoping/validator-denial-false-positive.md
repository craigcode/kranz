# The Claude backend's denial heuristic flags successful command output

Design note for ticket `validator-denial-false-positive`. Records the
m-373b57 incident, the real refusal shapes and false positives found by
surveying recorded mission transcripts, and the classifier rule the next
feature implements. This feature does not change the classifier; it
records the evidence as committed fixtures
(`crates/engine/tests/fixtures/m-373b57-git-diff-tool-result.jsonl`,
`crates/engine/tests/fixtures/claude_refusal_shapes.jsonl`).

## Problem

`parse_user` in `crates/engine/src/backend_claude.rs` turns a Claude Code
stream-json `type:"user"` line into `AgentEvent::ToolResult { denied, .. }`.
Two of its clauses ignore `is_error` and match substrings anywhere in the
tool_result text:

- clause (a): text contains `"hook"` AND one of `"block"` / `"denied"` /
  `"reject"` (case-insensitive).
- clause (b): text contains `"output redirection"` AND `"blocked"`.

In mission m-373b57, a validator ran `git diff f6770281ee0a401df661976814617a5a087b3b01 HEAD -- crates/slack/src/inbound.rs`
(`tool_use_id` `toolu_01V8R9v2T2wxaPdxZ8GBHNhX`, source line 72 of
`.kranz/missions/m-373b57/runs/efb31d44-ec0d-486e-824e-16ed0f4630b5.jsonl`).
The command succeeded (`is_error:false`) and its ~27 KB diff of
`crates/slack/src/inbound.rs` contains the literal strings
`https://hooks.slack/g` and `block_actions` (line 73 of the same file,
recorded verbatim as
`crates/engine/tests/fixtures/m-373b57-git-diff-tool-result.jsonl`). Clause
(a) matched: `"hook"` (from `hooks.slack`) plus `"block"` (from
`block_actions`), both present anywhere in the diff text, with no
`is_error` check. The tool result was marked `denied` even though nothing
was denied. The false denial was recorded as a denied command and later
drove `maybe_park_for_grant` ([[validator-park-only-when-denial-stopped-it]])
to park the milestone for an operator grant that was never going to fix
anything, and that grant request timed out after an hour.

## Observed refusal shapes

Surveyed every `.jsonl` run transcript under
`/Users/craigmartin/Data/kranz/.kranz/missions/*/runs/` (1081 files, 29,178
`tool_result` blocks) for `type:"user"` tool_result blocks whose text
contains any of: `hook`, `pretooluse`, `blocked by`, `output redirection`,
`permission`, `requires approval`, `contains expansion`, `was blocked`,
`denied`, `reject`. For each distinct genuine refusal (not command output
that happens to contain these words — see below), the shape, `is_error`,
content type, and one source are:

| Shape (first ~60 chars) | `is_error` | content | fixed prefix | count (samples seen) | source |
|---|---|---|---|---|---|
| `PreToolUse:Edit hook error: [...] kranz hook gate (out-of-contract-write) blocked Edit: ...` | `true` | string | `PreToolUse:<Tool> hook error: ['<kranz binary>' hook-guard --config '<path>']: kranz hook gate (<rule>) blocked <Tool>: ...` | 12+ (also reproduced live in this session, see below) | `m-7886d9/runs/d8247e09-0a5c-40f5-b126-d3bd4c3d085f.jsonl:161` |
| `Output redirection to '<path>' was blocked. For security, Claude Code may only write to files in the allowed working directories for this session: '<dir>'.` | `true` | string | `Output redirection to '<path>' was blocked. For security, Claude Code may only write to files in the allowed working directories for this session: ` | 17+ distinct paths | `m-a11f17/runs/orch-2.jsonl:72` |
| `Commands that change directories and write via output redirection require explicit approval to ensure paths are evaluated correctly. ...` | `true` | string | exact literal (no variable prefix needed — this whole shape is one fixed message) | 1+ (distinct from the "was blocked" shape — no literal "blocked") | `m-a11f17/runs/9276e1fe-09f0-4985-84fd-18a1b732c34a.jsonl:66` |
| `Contains simple_expansion` | `true` | string | exact literal, whole text | 66+ | `m-373b57/runs/orch-1.jsonl:20` |
| `Contains expansion` | `true` | string | exact literal, whole text | 18+ | `m-c5cd5f/runs/orch-5.jsonl:175` |
| `This command requires approval` | `true` | string | exact literal, whole text | 255+ | `m-373b57/runs/orch-3.jsonl:65` |
| `This Bash command contains multiple operations. The following part requires approval: <command>` | `true` | string | `This Bash command contains multiple operations. The following part requires approval: ` | 617+ | `m-373b57/runs/orch-1.jsonl:245` |

Every genuine refusal found across the whole survey had `is_error:true`,
a short, fixed-prefix (often fixed-whole) leading line, and plain string
`content` (never the `[{type:text,...}]` array form — the only array-content
matches found for these keywords were agent subagent hand-back reports,
which are not refusals; see "False positives observed").

This session's own earlier `grep`/python survey commands (while compiling
this report) also, as a live reproduction, hit the exact same
`PreToolUse:Write hook error: [...] kranz hook gate (out-of-contract-write)
blocked Write: ...` shape when a `Write` call landed outside this mission's
touch-set (recorded at `m-0e6c27/runs/4757756b-8262-462e-934e-247cfb88b650.jsonl:71`,
`is_error:true`) — confirming the shape is still current, not an artifact of
an old CLI version.

**Does any genuine hook block or output-redirection block appear with
`is_error:false`?** No. Across all 1081 transcripts, every tool_result
whose text matched a genuine hook-block or output-redirection-block pattern
had `is_error:true`. The only `is_error:false` occurrences of these
keyword patterns were ordinary command output (see below) — including, in
this very session's own transcript, grep/python output literally printing
the words `is_error=False` next to quoted refusal text while compiling this
survey, which is not a refusal at all, just a report about refusals.

### Kranz's own hook block message

Kranz's own `PreToolUse` guard, which is what produced the `hook error`
shape above, is built from these literals:

- `crates/engine/src/hook_gates.rs:323`: `"kranz hook gate ({}) blocked
  {tool_name}: the tool call carried no file ..."` (no path on the call).
- `crates/engine/src/hook_gates.rs:342`: `"kranz hook gate ({}) blocked
  {tool_name}: {raw} is outside the mission ..."` (path outside the
  checkout).
- `crates/engine/src/hook_gates.rs:357`: `"kranz hook gate ({}) blocked
  {tool_name}: {rel_str} matches none of the mission's declared touch-set
  globs — relocate the write under a declared path, or stop and surface
  the need for a touch-path grant"` (out-of-contract path) — this is the
  literal rendered in the observed `claude_refusal_shapes.jsonl` line 1.
- `crates/cli/src/hook_guard.rs:101` / `:448`/`:464`: the guard records this
  as a `HookGateRecord::blocked(...)` with `verdict: "blocked"`, and the
  CLI wraps it so Claude Code reports it back as `PreToolUse:<Tool> hook
  error: [...]: <the message above>` with `is_error:true`.

## False positives observed

Clause (a) (`hook` + block/denied/reject) matched 565 distinct
`is_error:false` shapes across the survey — all ordinary successful
command output, never a refusal. Examples:

1. `m-373b57/runs/efb31d44-ec0d-486e-824e-16ed0f4630b5.jsonl:73` — the
   m-373b57 `git diff` itself: `hooks.slack` + `block_actions` inside a
   successful diff of `crates/slack/src/inbound.rs`.
2. `m-caf631/runs/orch-1.jsonl:10` — a successful `cat`/`Read` of
   `docs/knowledge/decisions/child-containment.md`, whose prose discusses
   hook-gate rejection rules (the word "blocked"/"reject" appears in
   documentation text describing the gate, not a gate firing).
3. `m-6112e3/runs/orch-1.jsonl:10` — a successful read of
   `docs/scoping/positioning...md`, whose frontmatter lists
   `crates/acp/src/lib.rs` etc. and whose prose discusses deny rules,
   again matched by `hook`+`reject`/`block` with no denial having
   occurred.

Clause (b) found no genuine `is_error:false` false positive in a past
mission transcript (all 16 non-`true` matches traced back to this
session's own meta-survey output, not a distinct past run) — but clause
(a) alone is reason enough to gate on structure, and the risk is
symmetric: any successful command whose output happens to contain the
words "hook" and "block"/"denied"/"reject" (a code review of a Slack
webhook handler, a search through this very document, a `cat` of this
design note) is a latent clause-(a) false positive today.

## Decision D-X: classifier rule

The next feature implementing this will:

- Leave every `is_error`-gated clause unchanged (the `permission`,
  `requires approval`, and `Contains expansion` clauses already require
  `is_error`).
- Keep the hook clause and the output-redirection clause's current
  anywhere-in-text substring match when `is_error` is `true` — every
  genuine occurrence found above is `is_error:true`, so no observed
  real denial is at risk from tightening the `is_error:false` path.
- When `is_error` is `false`, match the hook and output-redirection
  clauses only against the **first non-empty line** of the text, not the
  whole text:
  - the hook clause requires a **whole word** `"hook"` or `"hooks"` plus a
    **whole word** `"blocked"`, `"denied"`, or `"rejected"` on that first
    line (so a substring like `block_actions`, `webhook`, `webhooks`, or
    `githooks` embedded in output text never qualifies — both "hook"/"hooks"
    and the refusal verb must each be their own word; a dotted name like
    `hooks.slack` is still a whole word, since `.` is a boundary, so that
    case still qualifies — see residual risk below);
  - the output-redirection clause keeps requiring `"output redirection"`
    plus `"blocked"` on that first line. The fixed-prefix literal
    (`"commands that change directories and write via output redirection
    require"`) is matched separately and only when `is_error` is `true`,
    since every real occurrence of that shape observed was `is_error:true`;
    it is not part of the `is_error:false` first-line check.

**Can a real hook block be told apart from command output by structure
alone?** Yes, with high confidence from the evidence above: every genuine
hook or redirection block observed is `is_error:true`, has its refusal
text as the entire tool_result (or its first line), and uses one of a
small number of fixed-prefix sentences. No genuine `is_error:false`
hook/redirection block was found in 29,178 surveyed tool_result blocks.

**Residual risk**, named plainly:

- An `is_error:false` tool result whose first line happens to start with
  text that reads like a refusal (e.g. a file whose first line of content
  is literally `"This command requires approval"`, echoed back by `cat`)
  would still false-positive under the first-line rule. This is narrower
  than today's anywhere-in-text match but not eliminated.
- An `is_error:false` tool result whose first line carries a whole-word
  `"hook"`/`"hooks"` (including a dotted name like `hooks.slack`, since `.`
  is a boundary) together with a whole-word `"blocked"`/`"denied"`/
  `"rejected"` on that same first line would still false-positive. This is
  narrower than the old plain-substring `"hook"` check (which also matched
  `webhook`, `webhooks`, and `githooks`) but not eliminated.
- An actually-erroring command (`is_error:true` for an unrelated reason,
  e.g. a nonzero exit from a lint failure) whose output anywhere contains
  "hook" and "block"/"denied"/"reject" would still false-positive, since
  the `is_error:true` path is intentionally left at the current
  anywhere-in-text match (no genuine denial should regress). This mirrors
  the already-accepted tradeoff in the existing `is_error`-gated clauses.

### Adjustment made during implementation

The `"Commands that change directories and write via output redirection
require explicit approval ..."` shape (row above, `is_error:true`) does not
actually contain `"blocked"` or the exact phrase `"requires approval"` — it
says `"require explicit approval"` — so it matched neither the
`is_error`-gated `requires approval` clause nor the redirection clause's
`"output redirection" && "blocked"` substring check, under both the old
anywhere-in-text rule and the new first-line rule. This was a pre-existing
false negative, not something introduced by narrowing. The implementing
feature added a third, `is_error:true`-only match: the fixed-text prefix
`"commands that change directories and write via output redirection
require"` (`output_redirection_approval_literal` in `backend_claude.rs`),
checked anywhere in the lowercased text. This keeps the rule intact for
every other shape while closing this one miss.

Similarly, the `"Contains simple_expansion"` shape (table row 4,
`is_error:true`) does not contain the literal phrase `"contains
expansion"` — the word `simple_` sits in between — so the `is_error &&
contains("contains expansion")` clause also missed it, both before and
after narrowing. Rather than widen that clause (which would also match an
unrelated failure mentioning "contains" and "expansion" separately), the
original `"contains expansion"` clause is left byte-for-byte unchanged and a
separate, equally `is_error`-gated clause `is_error &&
contains("contains simple_expansion")` was added alongside it. The residual
risk is the same already-accepted trade-off as the other `is_error`-gated
clauses.

## Other backends

`f-2-1` audit of every non-Claude construction of `AgentEvent::ToolResult`
(`grep -rn 'ToolResult {' crates/engine/src`, enumerated against
`ls crates/engine/src/backend_*.rs` and `crates/engine/src/acp_worker/`).
None of them had the m-373b57 bug pattern (a substring match over
successful-command output text): each either derives `denied` from a
structured protocol signal, or never sets `denied` from text at all.

- **codex** (`crates/engine/src/backend_codex.rs:422`) —
  `let denied = exit_code_is_null && status == "failed";` — derives solely
  from the `item.completed` event's structured `exit_code`/`status`
  fields; `aggregated_output` text is never inspected. Not a substring
  match. Test added: `codex_successful_output_with_refusal_words_is_not_denied`
  (`backend_codex.rs`) — feeds a successful command (`exit_code: 0`,
  `status: "completed"`) whose `aggregated_output` contains `hook`,
  `block`, `permission denied`, `rejected`, and `output redirection is
  blocked` and asserts `!denied`, with a sibling assertion that the
  genuine structural refusal shape (`exit_code: null`, `status: "failed"`,
  from the pre-existing `command_execution_denied_derives_from_structured_
  fields_not_output_text` test) is still `denied`. Not fixed — no bug was
  found; the test passed against the current code unchanged (characterization
  only, no product change).

- **cursor** (`crates/engine/src/backend_cursor.rs:1115`) — `denied: false`
  — hardcoded unconditionally for every `tool_call/completed` result
  (`parse_tool_result`); the doc comment at `backend_cursor.rs:1073-1079`
  records this as deliberate: cursor's wire carries no in-band permission-
  denial frame, so kranz's no-push invariant for cursor is enforced
  externally (read-only turn modes, scoped credentials) rather than
  guessed from text. Not a substring match — the field is never derived
  from output text at all, and there is no genuine-refusal shape that
  this backend ever marks `denied` (so no `<backend>_successful_output_
  with_refusal_words_is_not_denied` test applies: there is nothing for the
  "is still denied" sibling assertion to exercise). The pre-existing test
  `tool_result_failure_is_a_normal_failure_not_a_denial`
  (`backend_cursor.rs:2313`) already proves a failure whose `stderr` is the
  literal text `"denied by policy"` still yields `denied: false`. Not
  fixed — no text-driven denial classifier exists to fix.

- **acp** (`crates/engine/src/backend_acp.rs:1502-1508`,
  `UpdateKind::ToolCallUpdate` for `status` `"completed"`/`"failed"`) —
  `denied: false` — hardcoded unconditionally, documented at
  `backend_acp.rs:1494-1499` as mirroring `backend_codex`: a `failed`
  status is a normal failure, never a denial; "denials are synthesized at
  the permission seam" instead. That seam
  (`handle_permission_request`/`answer_permission`/`answer_terminal` in
  `backend_acp.rs:1528-1690` and `backend_acp/terminals.rs:677-702`) never
  constructs an `AgentEvent::ToolResult`: it decides via the structured
  `decide_permission` policy call and emits `AgentEvent::PermissionRequested`
  or a JSON-RPC `receipt: json!({"denied": ...})` response to the peer, not
  a text-text match over any tool output. Not a substring match, and (like
  cursor) there is no text-driven path from output content to `denied` for
  this backend at all, so the characterization test does not apply here
  either. Not fixed — no text-driven denial classifier exists to fix.

- **droid** (`crates/engine/src/backend_droid.rs`) and **kimi**
  (`crates/engine/src/backend_kimi.rs`) — no denial classification at all:
  neither module constructs `AgentEvent::ToolResult` anywhere (confirmed by
  `grep -n 'ToolResult\|denied'` returning no matches in either file); both
  modules' doc comments note tool-call/tool-result wire shapes are
  unobserved for these backends. Nothing to test or fix.

- **backend_local.rs**, **backend_probe.rs**, **backend_readiness.rs**,
  **backend_mock.rs** — none construct a text-derived `AgentEvent::ToolResult`
  denial classifier. `backend_mock.rs` only exposes `mock_denied`/the
  success helper for other tests to call explicitly with a hardcoded
  `denied` value; it classifies nothing from text. Nothing to test or fix.
