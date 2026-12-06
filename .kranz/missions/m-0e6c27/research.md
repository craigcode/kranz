# Research — m-0e6c27

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- crates/engine/src/backend_claude.rs
- crates/engine/tests/backend_claude_test.rs
- docs/knowledge/validation/child-containment.md
- docs/knowledge/validation/gates.md
- .kranz/tickets/validator-denial-false-positive.md
- .kranz/tickets/validator-park-only-when-denial-stopped-it.md
- docs/scoping/validator-park-only-when-denial-stopped-it.md
- .kranz/missions/m-373b57/events.jsonl
- .kranz/missions/m-373b57/runs/efb31d44-ec0d-486e-824e-16ed0f4630b5.jsonl
- .gitignore
- CHANGELOG.md

## External sources

- git log -S on crates/engine/src/backend_claude.rs
- git cat-file -t b914bbae / 2b79b05f

## Facts

- The hook and output-redirection clauses in parse_user ignore is_error; the other three require it. — `crates/engine/src/backend_claude.rs:705-712`
- The m-373b57 false positive is a successful git diff tool result, is_error:false, ~27 KB, containing hooks.slack and block_actions. — `.kranz/missions/m-373b57/runs/efb31d44-ec0d-486e-824e-16ed0f4630b5.jsonl lines 72-73; events.jsonl seq 2072 grant.requested, 2075 milestone.blocked`
- Mission run transcripts are gitignored, so fixtures must be copied into crates/engine/tests/fixtures. — `.gitignore: .kranz/missions/*/runs/`
- An existing test asserts that is_error:false "operation blocked by PreToolUse hook" is denied, so a pure is_error gate would break an existing test. — `crates/engine/tests/backend_claude_test.rs:347-355 and 431-439`
- Both substring clauses date from the initial commit; no recorded rationale ties them to an observed is_error:false shape. — `git log -S'output redirection' and -S'lower.contains("hook")' -> 05778aee Initial commit`
- Ticket decisions are recorded in docs/scoping/<slug>.md with D-A/D-X labels. — `docs/scoping/validator-park-only-when-denial-stopped-it.md:107,115`

## Ambiguities & stale docs

- Whether any genuine Claude hook block arrives with is_error:false is not yet established; feature 1 surveys the transcripts and records the answer and the D-X rule.
- Whether the existing test string "operation blocked by PreToolUse hook" is verbatim from a transcript or invented; it is kept passing either way.
- Self-reference risk: this mission runs on the installed (pre-fix) engine, so a validator's git diff of backend_claude.rs or its tests can itself be falsely marked denied; since m-e36de6 only a denial that stops the session parks for a grant, which limits but does not remove the risk.
- Residual after the fix: an is_error:true command whose output contains the words is still treated as a denial (kept deliberately to avoid reopening the false negative).

## Candidate knowledge updates

- Add a short note under docs/knowledge/validation/ (or a section in gates.md) on how agent tool results are classified as denials per backend and why classification must use refusal structure, not output substrings, linking docs/scoping/validator-denial-false-positive.md.
