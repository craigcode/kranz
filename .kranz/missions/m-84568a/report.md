# Mission report — m-84568a

**Goal:** Find, state and fix the cause of the intermittent 500 from GET /api/missions/{id}/state on a healthy running mission, prove the fix with tests that fail without it, and keep the #267 rollback refusal intact.

Branch `kranz/mission-m-84568a` (from `main`). Plan of record: [plan.md](plan.md).

## The plan

2 milestones, 5 features, gated by 12 contract assertions (10 command, 2 judgement).

1. **Capture and reproduce the 500**
   - Make the state assertion print its body, reproduce the 500 under load, and write the design note — CONTEXT: In the Rust workspace at the repo root, the test `second_start_and_planning_turns_conflict_while_running` in `crates/server/tests/…
2. **Fix the race where it lives**
   - Stop the engine writing a rollback witness ahead of the durable log, with live_read_ engine tests — CONTEXT: In the Rust workspace at the repo root, `GET /api/missions/{id}/state` intermittently returns 500 on a healthy running mission.
   - Route-level live_read_ test polling the state route during a hosted run — CONTEXT: In the Rust workspace at the repo root, `GET /api/missions/{id}/state` intermittently returned 500 on a healthy running mission.

**Chosen approach:** Two milestones: first capture the 500 body and reproduce under load with no engine or server change, then fix the write order where the wit…
**Elapsed:** 1h 29m 02s
**Tokens:** 522 in / 183324 out / 16520759 cache read / 818434 cache write
**Cost:** $9.78 actual vs $4.56–$27.88 estimated (expected $12.47)
**Interventions:** 0 (0 steers, 0 grant decisions, 0 revision rulings, 0 operator unblocks)

## Workspace
- **Isolation:** `worktree`
- **Worker/validator cwd:** `/var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-wt-8fc3563e44c243a57868260c-m-84568a-_integration`
- **Sandbox:** worker `off`; scrutiny `off`; functional `off`
- **Provider:** local-worktree (source isolation) · template: worktree · no workspace contract
- **Workspace contract:** no workspace contract (source isolation only)
- **Preflight:** preflight: 3 issue(s): [warn] command assertion [a3] runs `cargo test` without anti-vacuity (`ok. [1-9]`); a zero-test filter would pass vacuously; [warn] command assertion [a4] uses '!', which was no… [truncated]

## What shipped

### Milestone 1 — Capture and reproduce the 500 ✅

- ❌ **Make the state assertion print its body, reproduce the 500 under load, and write the design note** — 1 run
  CONTEXT: In the Rust workspace at the repo root, the test `second_start_and_planning_turns_conflict_while_running` in `crates/server/tests/…
  - `60b1cd6` [f-1-1] print state body on assertion failure, stop swallowing non-JSON bodies
- ✅ **Reproduce the state-route refusal deterministically and write docs/notes/state-route-500.md** *(fix)* — 1 run
  CONTEXT: Rust workspace at the repo root.
  - `60a9e55` [ms-1-fix-1-1] document the state-route 500: witness written ahead of undrained stream-delta buffer
  - ✓ `test -s docs/notes/state-route-500.md` succeeds
  - ✓ The note quotes verbatim the error text captured from the scratch engine-level check (WorkerMessage emitted with event_stream_throttle_ms 5000, then read_events_checked), or states under a 'Not reproduced' heading that the check returned Ok
  - ✓ The note gives exact reproduction commands with iteration counts and hit rate, including the previously tried 6x2000-poll route loop and the CPU-load host_test runs
  - ✓ The note names the cause as a file:line write/read sequence (or plainly says not reproduced), gives a code-reading verdict with file:line for the torn-final-line and PR #269 suspects, and labels any route body that was not captured live as derived
  - ✓ The only file this feature commits is docs/notes/state-route-500.md, and no scratch test remains in the tree
  - ✓ second_start_and_planning_turns_conflict_while_running passes, and `cargo fmt --all -- --check` and `cargo clippy -p kranz-server --all-targets -- -D warnings` are clean
- ✅ **Correct the Cause-section file:line citations in docs/notes/state-route-500.md** *(fix)* — 1 run
  CONTEXT: Rust workspace at the repo root.
  - `6012817` [ms-1-fix-2-1] fix Cause-section file:line citations in state-route-500.md
  - ✓ Every orchestrator.rs and event_log.rs file:line citation in the note's Cause section points at the line actually holding the cited code in the current tree (append_with_redaction_audits call at orchestrator.rs:900, state apply at :902, write_snapshot at :906, delta error logging at :907-910, buffer push/throttle at event_log.rs:850-858), with sed output for each in the report
  - ✓ The note states that its line numbers refer to the pre-fix code at commit 60a9e555
  - ✓ The 'Proposed fix location' audit list includes merge/external.rs:99 and orchestrator.rs:1336 plus any other write_snapshot call sites under crates/engine/src
  - ✓ The commit changes only docs/notes/state-route-500.md

### Milestone 2 — Fix the race where it lives ✅

- ✅ **Stop the engine writing a rollback witness ahead of the durable log, with live_read_ engine tests** — 1 run
  CONTEXT: In the Rust workspace at the repo root, `GET /api/missions/{id}/state` intermittently returns 500 on a healthy running mission.
  - `50612ed` [f-2-1] stop snapshot writes from outrunning the buffered event log
  - `7f99ddc` [f-2-1] document the emit_event snapshot-ordering fix
  - ✓ live_read_delta_snapshot_never_ahead_of_log fails on the pre-fix code with the rollback refusal and passes after the fix (both outputs recorded in the design note)
  - ✓ live_read_reader_loop_against_live_appender runs a bounded number of iterations with a reader looping read_events_checked against a live emitting engine and observes no refusal
  - ✓ live_read_truncated_log_still_refused shows a log truncated below its last durable event is still refused by read_events_checked
  - ✓ The existing #267 refusal tests in event_log_test and merge_test pass unchanged
  - ✓ No retry is added and rollback_result/read_witnesses/check_no_rollback still refuse a genuinely truncated log
- ✅ **Route-level live_read_ test polling the state route during a hosted run** — 1 run
  CONTEXT: In the Rust workspace at the repo root, `GET /api/missions/{id}/state` intermittently returned 500 on a healthy running mission.
  - `5fb1d47` [f-2-2] add route-level regression test for the state-route 500
  - ✓ live_read_state_route_never_500s_while_run_streams polls the state route a fixed number of times during a live hosted run with a control message part-way and passes with every response 200
  - ✓ Each poll's assertion prints the status and response body on failure, and there is no retry
  - ✓ The design note records how often the test failed with the engine fix reverted, with a quoted response body
  - ✓ second_start_and_planning_turns_conflict_while_running and the server_test rollback_read tests pass

## Validation history

### ms-1 round 1 — Capture and reproduce the 500

- [critical] a2 — Contract command `test -s docs/notes/state-route-500.md` → FAIL, exit status 1. Confirmed independently: `ls docs/notes/` shows only contract-standard-gates.md, empty-deliverable-safety-net.md, failur… [truncated]

Disposition: 1 fix feature(s) created.

### ms-1 round 2 — Capture and reproduce the 500

- [major] ms-1-fix-1-1: note's 'Cause' section file:line citations for the core write/read sequence are wrong — docs/notes/state-route-500.md lines 88-109 cite orchestrator.rs:897 for `self.log.append_with_redaction_audits(kind)` (actual: that line is the closing `});` of the unrelated probe-event literal; the … [truncated]

Disposition: 1 fix feature(s) created.

### ms-1 round 3 — Capture and reproduce the 500

No findings.

### ms-2 round 1 — Fix the race where it lives

No findings.

## Contract outcomes

- ✅ **[a1]** The final state-route status assertion in second_start_and_planning_turns_conflict_while_running prints the response status and body when it fails. *(command: `awk '/async fn second_start_and_planning_turns_conflict_while_running/,/^}/' crates/server/tests/host_test.rs | grep -F '"state route returned {status}: {state}"'`)*
- ✅ **[a2]** A design note for the state-route 500 exists and is non-empty. *(command: `test -s docs/notes/state-route-500.md`)*
- ✅ **[a3]** All new live_read_ tests in kranz-engine and kranz-server pass. They include a reader looping against a live appender for a bounded number of iterations with no refusal, and a hosted run whose state route is polled repeatedly with every response 200. *(command: `cargo test -p kranz-engine -p kranz-server live_read_`)*
- ✅ **[a4]** Anti-vacuity: no test name containing live_read_ existed at the base commit, and the live_read_ filter selects at least four tests across kranz-engine and kranz-server, so it matches only the new tests. *(command: `! git grep -q live_read_ $KRANZ_BASE_SHA -- crates && n=$(cargo test -q -p kranz-engine -p kranz-server live_read_ -- --list 2>/dev/null | grep -c ': test$') && test "$n" -ge 4`)*
- ✅ **[a5]** The #267 rolled-back-log refusal tests still pass: the checked reader, merge, server state/merge/list routes and CLI status all refuse a truncated log and accept a healthy one. *(command: `cargo test -p kranz-engine --test event_log_test -- rollback_read_checked truncation_is_refused_even_when_the_snapshot_is_gone a_snapshot_behind_the_log_is_not_a_rollback && cargo test -p kranz-engine --test merge_test rollback_read_merge && cargo test -p kranz-server --test server_test rollback_read && cargo test -p kranz --test cli_test rollback_read_cli`)*
- ✅ **[a6]** The test files holding the #267 refusal tests change additively only: the diff against the base commit removes or edits no existing line. *(command: `! git diff $KRANZ_BASE_SHA -- crates/engine/tests/event_log_test.rs crates/engine/tests/merge_test.rs crates/server/tests/server_test.rs crates/cli/tests/cli_test.rs | grep -qE '^-([^-]|$)'`)*
- ✅ **[a7]** second_start_and_planning_turns_conflict_while_running passes. *(command: `cargo test -p kranz-server --test host_test second_start_and_planning_turns_conflict_while_running`)*
- ✅ **[a8]** The mission adds no #[ignore] attribute to any test. *(command: `! git diff $KRANZ_BASE_SHA -- crates | grep -qE '^\+.*#\[ignore'`)*
- ✅ **[a9]** The workspace is rustfmt-clean. *(command: `cargo fmt --all -- --check`)*
- ✅ **[a10]** kranz-engine and kranz-server, including their tests, are clippy-clean with warnings denied. *(command: `cargo clippy -p kranz-engine -p kranz-server --all-targets -- -D warnings`)*
- ✅ **[a11]** docs/notes/state-route-500.md names the cause of the 500 with evidence: the captured response body quoted verbatim, the reproduction commands and hit rate, and the file:line sequence of writes and reads that produces the refusal. It also includes test output showing a new deterministic live_read_ test failing on the pre-fix code and passing after the fix. *(agent judgement)*
- ✅ **[a12]** The fix lives in the write order or the reader, not in a retry. Neither the state route nor any test retries a failed read to hide a refusal, and the rollback refusal is no weaker: rollback_result, read_witnesses and check_no_rollback still refuse whenever a witness written for a durable event is ahead of the log on disk. *(agent judgement)*

All assertions passed at the final contract gate (waivers, if any, appear in the validation history).
