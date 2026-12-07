# Mission plan — m-84568a

**Goal:** Find, state and fix the cause of the intermittent 500 from GET /api/missions/{id}/state on a healthy running mission, prove the fix with tests that fail without it, and keep the #267 rollback refusal intact.

Branch `kranz/mission-m-84568a` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Write paths** (5; glob patterns the mission may change):
- `crates/engine/src/**`
- `crates/server/src/**`
- `crates/server/tests/host_test.rs`
- `docs/notes/state-route-500.md`
- `CHANGELOG.md`

## Cost estimate

Estimated **$4.56 – $27.88** (expected ~$12.47). Rough estimate — live usage is authoritative; based on 67 completed mission(s).

Context-fit check (corpus p90 over 79 plan(s): 5425 chars / 25 files):
- **f-1-1** (Make the state assertion print its body, reproduce the 500 under load, and write the design note) — spec is 5527 chars (corpus p90: 5425)

## Considered alternatives

**Chosen approach:** Two milestones: first capture the 500 body and reproduce under load with no engine or server change, then fix the write order where the witness gets ahead of the durable log, proven by deterministic and bounded live-appender engine tests plus a route-level polling test, all under a unique live_read_ prefix.

Rejected shapes:
- **Fix straight away in one feature based on the code-reading hypothesis (snapshot written for a buffered delta)** — Faster, but violates the requirement to reproduce before changing engine code and risks shipping a guess if the 500 comes from #269 or a torn read.
- **Relax read_events_checked to ignore the snapshot witness, or to tolerate a small gap** — Removes the 500 but weakens the #267 rollback refusal, which must still refuse a log that really lost events.
- **Make the state route or the test retry a refused read** — Explicitly forbidden: it hides the race instead of fixing it and leaves resume (check_no_rollback) exposed to the same false refusal.

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** The final state-route status assertion in second_start_and_planning_turns_conflict_while_running prints the response status and body when it fails.
  `awk '/async fn second_start_and_planning_turns_conflict_while_running/,/^}/' crates/server/tests/host_test.rs | grep -F '"state route returned {status}: {state}"'`
- **[a2]** A design note for the state-route 500 exists and is non-empty.
  `test -s docs/notes/state-route-500.md`
- **[a3]** All new live_read_ tests in kranz-engine and kranz-server pass. They include a reader looping against a live appender for a bounded number of iterations with no refusal, and a hosted run whose state route is polled repeatedly with every response 200.
  `cargo test -p kranz-engine -p kranz-server live_read_`
- **[a4]** Anti-vacuity: no test name containing live_read_ existed at the base commit, and the live_read_ filter selects at least four tests across kranz-engine and kranz-server, so it matches only the new tests.
  `! git grep -q live_read_ $KRANZ_BASE_SHA -- crates && n=$(cargo test -q -p kranz-engine -p kranz-server live_read_ -- --list 2>/dev/null | grep -c ': test$') && test "$n" -ge 4`
- **[a5]** The #267 rolled-back-log refusal tests still pass: the checked reader, merge, server state/merge/list routes and CLI status all refuse a truncated log and accept a healthy one.
  `cargo test -p kranz-engine --test event_log_test -- rollback_read_checked truncation_is_refused_even_when_the_snapshot_is_gone a_snapshot_behind_the_log_is_not_a_rollback && cargo test -p kranz-engine --test merge_test rollback_read_merge && cargo test -p kranz-server --test server_test rollback_read && cargo test -p kranz --test cli_test rollback_read_cli`
- **[a6]** The test files holding the #267 refusal tests change additively only: the diff against the base commit removes or edits no existing line.
  `! git diff $KRANZ_BASE_SHA -- crates/engine/tests/event_log_test.rs crates/engine/tests/merge_test.rs crates/server/tests/server_test.rs crates/cli/tests/cli_test.rs | grep -qE '^-([^-]|$)'`
- **[a7]** second_start_and_planning_turns_conflict_while_running passes.
  `cargo test -p kranz-server --test host_test second_start_and_planning_turns_conflict_while_running`
- **[a8]** The mission adds no #[ignore] attribute to any test.
  `! git diff $KRANZ_BASE_SHA -- crates | grep -qE '^\+.*#\[ignore'`
- **[a9]** The workspace is rustfmt-clean.
  `cargo fmt --all -- --check`
- **[a10]** kranz-engine and kranz-server, including their tests, are clippy-clean with warnings denied.
  `cargo clippy -p kranz-engine -p kranz-server --all-targets -- -D warnings`
- **[a11]** docs/notes/state-route-500.md names the cause of the 500 with evidence: the captured response body quoted verbatim, the reproduction commands and hit rate, and the file:line sequence of writes and reads that produces the refusal. It also includes test output showing a new deterministic live_read_ test failing on the pre-fix code and passing after the fix. *(agent judgement)*
- **[a12]** The fix lives in the write order or the reader, not in a retry. Neither the state route nor any test retries a failed read to hide a refusal, and the rollback refusal is no weaker: rollback_result, read_witnesses and check_no_rollback still refuse whenever a witness written for a durable event is ahead of the log on disk. *(agent judgement)*
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a3] cargo test -p kranz-engine -p kranz-server live_read_; [a5] cargo test -p kranz-engine --test event_log_test -- rollback_read_checked truncation_is_refused_even_when_the_snapshot_is_gone a_snapshot_behind_the_log_is_not_a_rollback && cargo test -p kranz-engine --test merge_test rollback_read_merge && cargo test -p kranz-server --test server_test rollback_read && cargo test -p kranz --test cli_test rollback_read_cli; [a6] ! git diff $KRANZ_BASE_SHA -- crates/engine/tests/event_log_test.rs crates/engine/tests/merge_test.rs crates/server/tests/server_test.rs crates/cli/tests/cli_test.rs | grep -qE '^-([^-]|$)'; [a7] cargo test -p kranz-server --test host_test second_start_and_planning_turns_conflict_while_running; [a8] ! git diff $KRANZ_BASE_SHA -- crates | grep -qE '^\+.*#\[ignore'; [a9] cargo fmt --all -- --check
base-expected-to-fail (benign): [a1] awk '/async fn second_start_and_planning_turns_conflict_while_running/,/^}/' crates/server/tests/host_test.rs | grep -F '"state route returned {status}: {state}"'; [a2] test -s docs/notes/state-route-500.md; [a4] ! git grep -q live_read_ $KRANZ_BASE_SHA -- crates && n=$(cargo test -q -p kranz-engine -p kranz-server live_read_ -- --list 2>/dev/null | grep -c ': test$') && test "$n" -ge 4
not linted (never run on the base): [a10] cargo clippy -p kranz-engine -p kranz-server --all-targets -- -D warnings

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: FAIL
  [a5] cargo test filter `rollback_read_checked` collides with an existing test at crates/engine/tests/event_log_test.rs:1797 (`fn rollback_read_checked_refuses_truncated_log`) — the gate can pass on pre-existing tests with zero implementation; the filter must match ONLY the not-yet-written tests: `cargo test -p kranz-engine --test event_log_test -- rollback_read_checked truncation_is_refused_even_when_the_snapshot_is_gone a_snapshot_behind_the_log_is_not_a_rollback && cargo test -p kranz-engine --test merge_test rollback_read_merge && cargo test -p kranz-server --test server_test rollback_read && cargo test -p kranz --test cli_test rollback_read_cli`
  [a5] cargo test filter `rollback_read_merge` collides with an existing test at crates/engine/tests/merge_test.rs:1746 (`fn rollback_read_merge_refuses_truncated_log`) — the gate can pass on pre-existing tests with zero implementation; the filter must match ONLY the not-yet-written tests: `cargo test -p kranz-engine --test event_log_test -- rollback_read_checked truncation_is_refused_even_when_the_snapshot_is_gone a_snapshot_behind_the_log_is_not_a_rollback && cargo test -p kranz-engine --test merge_test rollback_read_merge && cargo test -p kranz-server --test server_test rollback_read && cargo test -p kranz --test cli_test rollback_read_cli`
  [a5] cargo test filter `rollback_read` collides with an existing test at crates/cli/tests/cli_test.rs:3237 (`fn rollback_read_cli_status_refuses_truncated_log`) — the gate can pass on pre-existing tests with zero implementation; the filter must match ONLY the not-yet-written tests: `cargo test -p kranz-engine --test event_log_test -- rollback_read_checked truncation_is_refused_even_when_the_snapshot_is_gone a_snapshot_behind_the_log_is_not_a_rollback && cargo test -p kranz-engine --test merge_test rollback_read_merge && cargo test -p kranz-server --test server_test rollback_read && cargo test -p kranz --test cli_test rollback_read_cli`
  [a5] cargo test filter `rollback_read_cli` collides with an existing test at crates/cli/tests/cli_test.rs:3237 (`fn rollback_read_cli_status_refuses_truncated_log`) — the gate can pass on pre-existing tests with zero implementation; the filter must match ONLY the not-yet-written tests: `cargo test -p kranz-engine --test event_log_test -- rollback_read_checked truncation_is_refused_even_when_the_snapshot_is_gone a_snapshot_behind_the_log_is_not_a_rollback && cargo test -p kranz-engine --test merge_test rollback_read_merge && cargo test -p kranz-server --test server_test rollback_read && cargo test -p kranz --test cli_test rollback_read_cli`
  [a7] cargo test filter `second_start_and_planning_turns_conflict_while_running` collides with an existing test at crates/server/tests/host_test.rs:1777 (`fn second_start_and_planning_turns_conflict_while_running`) — the gate can pass on pre-existing tests with zero implementation; the filter must match ONLY the not-yet-written tests: `cargo test -p kranz-server --test host_test second_start_and_planning_turns_conflict_while_running`
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a3] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo test -p kranz-engine -p kranz-server live_read_`
  [a5] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo test -p kranz-engine --test event_log_test -- rollback_read_checked truncation_is_refused_even_when_the_snapshot_is_gone a_snapshot_behind_the_log_is_not_a_rollback && cargo test -p kranz-engine --test merge_test rollback_read_merge && cargo test -p kranz-server --test server_test rollback_read && cargo test -p kranz --test cli_test rollback_read_cli`
  [a6] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `! git diff $KRANZ_BASE_SHA -- crates/engine/tests/event_log_test.rs crates/engine/tests/merge_test.rs crates/server/tests/server_test.rs crates/cli/tests/cli_test.rs | grep -qE '^-([^-]|$)'`
  [a7] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo test -p kranz-server --test host_test second_start_and_planning_turns_conflict_while_running`
  [a8] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `! git diff $KRANZ_BASE_SHA -- crates | grep -qE '^\+.*#\[ignore'`
  [a9] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo fmt --all -- --check`
- env-sensitive: PASS
- swallowed-output: FAIL
  [a4] captures `$n` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `! git grep -q live_read_ $KRANZ_BASE_SHA -- crates && n=$(cargo test -q -p kranz-engine -p kranz-server live_read_ -- --list 2>/dev/null | grep -c ': test$') && test "$n" -ge 4`
  [a6] the final pipeline ends in a quiet grep with no earlier `tee` and no printed capture of the command's output — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `! git diff $KRANZ_BASE_SHA -- crates/engine/tests/event_log_test.rs crates/engine/tests/merge_test.rs crates/server/tests/server_test.rs crates/cli/tests/cli_test.rs | grep -qE '^-([^-]|$)'`
  [a8] the final pipeline ends in a quiet grep with no earlier `tee` and no printed capture of the command's output — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `! git diff $KRANZ_BASE_SHA -- crates | grep -qE '^\+.*#\[ignore'`


## Milestone 1 — Capture and reproduce the 500

### 1.1 Make the state assertion print its body, reproduce the 500 under load, and write the design note

CONTEXT: In the Rust workspace at the repo root, the test `second_start_and_planning_turns_conflict_while_running` in `crates/server/tests/host_test.rs` (around line 1777) fails intermittently at its LAST request: `GET /api/missions/{id}/state` returns 500 where 200 is expected. The failure was seen only inside full parallel `cargo test --workspace` runs (locally and in CI on ubuntu), never when the test or its binary runs alone (60/60 and 6/6 passes). The 500 body was never captured, because the assertion is a bare `assert_eq!(status, StatusCode::OK);`. It started after PR #267 moved the state, status and merge routes to `read_events_checked` (`crates/engine/src/event_log.rs:283`). That function reads two rollback witnesses, the out-of-repo high-water mark and `state.json`'s `last_seq`, BEFORE reading the log, and refuses (EngineError::LogCorruption, 'refusing to read mission ... The log has lost N event(s)') when a witness is ahead of the log's last seq.

YOUR JOB HAS TWO PARTS. You MUST NOT change any file under `crates/engine/src/` or `crates/server/src/` in this feature: reproduction comes before any engine or server change.

PART 1, diagnostics (commit this first):
1. In `second_start_and_planning_turns_conflict_while_running`, change the final `assert_eq!(status, StatusCode::OK);` after `get_json(&app, &format!("/api/missions/{id}/state"))` to exactly `assert_eq!(status, StatusCode::OK, "state route returned {status}: {state}");`. Keep that literal message text: a contract check greps for `"state route returned {status}: {state}"` inside that function.
2. `get_json` and `post_json` in the same file call `serde_json::from_slice(&bytes).unwrap()`, which panics on a non-JSON body and would hide it. Change both to fall back to `Value::String(String::from_utf8_lossy(&bytes).into_owned())` when the body is not valid JSON.
3. Do not add retries, do not add `#[ignore]`, and do not change `wait_for_status`'s semantics.
Do not edit `crates/engine/tests/event_log_test.rs`, `crates/engine/tests/merge_test.rs`, `crates/server/tests/server_test.rs` or `crates/cli/tests/cli_test.rs`.

PART 2, reproduce and diagnose. Use scratch code you do NOT commit. Leading hypothesis, to confirm or refute: `Orchestrator::emit` in `crates/engine/src/orchestrator.rs` (~lines 886-913) appends each event and then calls `reducer::write_snapshot`, so `state.json.last_seq` becomes the new seq. But for stream deltas (`EventKind::WorkerMessage`, see `is_stream_delta` in `crates/engine/src/events.rs:1357`), `EventLog::append_redacting` (`crates/engine/src/event_log.rs:850-858`) only buffers the line for up to `event_stream_throttle_ms` (default 250). So for that window the snapshot is ahead of the on-disk log, and a concurrent `read_events_checked` refuses a healthy log. Both the mock worker run and the orchestrator's streamed turn (`mirror_orch_event`, orchestrator.rs ~8595) emit WorkerMessage deltas. Secondary suspect: `parse_log_bytes` (event_log.rs ~983-1021) reads the high-water mark AFTER the log bytes were read, so a torn final line read mid-write, followed by the writer recording that seq, cannot be dropped and is reported as corruption. Third suspect: PR #269's change to how `orchestrator.decision` consumes queued operator messages making the reducer fold fail on the route.
Suggested reproduction, in priority order:
(a) A scratch test in host_test.rs, copying the setup of `second_start_and_planning_turns_conflict_while_running` (MockBackend scripts: `MockScript::single_shot("ack")`, `worker_pass()`, then an orchestrator `MockScript::streaming` that parks). It polls `GET /api/missions/{id}/state` in a tight loop (no sleep or 1ms, bounded e.g. 2000 requests) from `start` onward, posting a control message part-way, and records the first non-200 status and body. Run it with `cargo test -p kranz-server --test host_test <scratch_name> -- --nocapture`, several times.
(b) Under CPU load: start background busy loops (e.g. `for i in 1 2 3 4 5 6 7 8; do (yes > /dev/null &); done`) and run `cargo test -p kranz-server --test host_test -- --test-threads=16` repeatedly. Kill the loops afterwards (`pkill yes`).
(c) A scratch engine-level check that emits a WorkerMessage through the engine and immediately calls `read_events_checked`.
Remove all scratch code before finishing (`git status` must show only the intended changes).

PART 3, write `docs/notes/state-route-500.md` (plain markdown, no front matter needed) with these sections:
- Symptom.
- Captured response body, quoted verbatim.
- How it was reproduced: exact commands, iteration counts, hit rate.
- Cause: file:line sequence of the write(s) and read(s) that produce the refusal, and why reading witnesses first does not prevent it.
- Other suspects examined, and the evidence for or against each.
- Proposed fix location.
If you could NOT reproduce it, say so plainly in the note under a 'Not reproduced' heading, list everything tried with counts, and do not propose a guess as the cause. If the cause turns out to be in the test with the route behaving correctly, say why the route's behaviour is right.

VERIFY in this order, and commit as soon as the first passes: (1) `cargo test -p kranz-server --test host_test second_start_and_planning_turns_conflict_while_running`, (2) `cargo fmt --all -- --check`, (3) `cargo clippy -p kranz-server --all-targets -- -D warnings`. Commit the diagnostic change, then the note. In your report, state clearly whether the 500 was reproduced, quote the captured body, and name the cause.

Done when:
- The final state assertion in second_start_and_planning_turns_conflict_while_running reads assert_eq!(status, StatusCode::OK, "state route returned {status}: {state}"); and the test passes
- get_json and post_json in host_test.rs return the body as a JSON string Value instead of panicking when the body is not valid JSON
- docs/notes/state-route-500.md exists and either quotes a captured 500 body verbatim and names the cause with file:line evidence, or states plainly under 'Not reproduced' what was tried
- No file under crates/engine/src or crates/server/src is changed, and no scratch reproduction code remains committed


## Milestone 2 — Fix the race where it lives

### 2.1 Stop the engine writing a rollback witness ahead of the durable log, with live_read_ engine tests

CONTEXT: In the Rust workspace at the repo root, `GET /api/missions/{id}/state` intermittently returns 500 on a healthy running mission. FIRST read `docs/notes/state-route-500.md`, written by the previous feature: it records the captured 500 body and the diagnosed cause. If that note says the 500 was NOT reproduced, or names a cause other than a rollback witness (`state.json` snapshot or high-water mark) being ahead of the on-disk log while a live engine writes, STOP: change nothing and report result 'fail' quoting the note's cause. Otherwise implement the fix below.

BACKGROUND: `read_events_checked` (`crates/engine/src/event_log.rs:283`) reads the rollback witnesses (`read_witnesses`, ~line 233: high-water mark and `state.json`'s `last_seq`) before the log and refuses when a witness is ahead of the log's last seq. Expected cause: `Orchestrator::emit` (`crates/engine/src/orchestrator.rs` ~886-913) appends via `self.log.append_with_redaction_audits`, applies the event to `self.state`, and then ALWAYS calls `reducer::write_snapshot(&self.state, ...)`. For stream deltas (`EventKind::WorkerMessage`, `is_stream_delta()`), `EventLog::append_redacting` (event_log.rs ~850-858) only buffers the line (written later by `drain_buffer` on the next lifecycle append, or by `flush_if_due`/`flush`). So `state.json.last_seq` runs ahead of the bytes on disk for up to `event_stream_throttle_ms`, and a concurrent reader is refused.

FIX (write order, in the engine): never write a snapshot whose `last_seq` is beyond what is on disk in `events.jsonl`. Preferred: in `Orchestrator::emit`, skip the snapshot write while the log still holds buffered lines (`EventLog::buffer_age()` returns `Some` when the buffer is non-empty), or otherwise only after the buffer is drained. A snapshot that is BEHIND the log is accepted as healthy (`a_snapshot_behind_the_log_is_not_a_rollback`), so flushing deltas without rewriting the snapshot is fine. Audit the other snapshot writers for the same hazard and fix any that can run ahead: orchestrator.rs ~567, ~713, ~1336, `mission_catalog.rs:198`, `standards_attestation.rs:221`, `standards_waiver.rs:560`, `merge/external.rs:99`. Do NOT change `rollback_result`, `read_witnesses` or `check_no_rollback` in any way that would accept a log that really lost durable events. Do NOT add retries anywhere. If the note ALSO confirms the torn-final-line race (`parse_log_bytes` ~983-1021 reads the high-water mark after the bytes), fix it by reading the mark before the bytes, so a torn final line above the pre-read mark can be dropped. Only do this if the note confirms it.

TESTS: every new test name MUST start with `live_read_`. No existing test anywhere has that prefix, and a contract check counts them. Put them where the engine's real emit path is reachable, e.g. the `#[cfg(test)]` module in `crates/engine/src/orchestrator.rs`, which already builds engines via `MissionEngine::create(backend, &root, "goal", cfg)` in a temp git repo (see the test around lines 11640-11719 that buffers a delta with `event_stream_throttle_ms: 10`). Required:
(1) `live_read_delta_snapshot_never_ahead_of_log` (deterministic): engine with a large throttle (e.g. 5000ms), emit a WorkerMessage through the SAME function the run loop uses (`emit`), then `crate::event_log::read_events_checked(&engine.paths)` must be Ok. Run it BEFORE applying the fix and confirm it fails with the rollback refusal. Save that output.
(2) `live_read_reader_loop_against_live_appender`: one thread owns the engine and emits a fixed, bounded mix (e.g. 300 iterations) of WorkerMessage deltas and lifecycle events through `emit`. Another thread loops `read_events_checked` on a cloned `MissionPaths` until the writer finishes. Any Err fails the test with the error text. Bounded: fixed iteration counts, finishes in under 30s, no sleeps relied on for correctness.
(3) `live_read_truncated_log_still_refused`: after a live run with deltas, truncate events.jsonl below the last durable event and assert `read_events_checked` still returns the rollback refusal.
Do not edit `crates/engine/tests/event_log_test.rs`, `merge_test.rs`, `crates/server/tests/server_test.rs` or `crates/cli/tests/cli_test.rs`. Do not add `#[ignore]`.

DESIGN NOTE: append a 'Fix' section to `docs/notes/state-route-500.md`: what changed and where (file:line), why it does not weaken the refusal, and the verbatim output of test (1) failing before the fix and passing after. If `CHANGELOG.md` has an Unreleased section, add one 'Fixed' line.

VERIFY in this order, and commit as soon as (1) passes: (1) `cargo test -p kranz-engine --lib live_read_`, (2) `cargo test -p kranz-engine --test event_log_test -- rollback_read_checked truncation_is_refused_even_when_the_snapshot_is_gone a_snapshot_behind_the_log_is_not_a_rollback`, (3) `cargo test -p kranz-engine --test merge_test rollback_read_merge`, (4) `cargo fmt --all -- --check`, (5) `cargo clippy -p kranz-engine --all-targets -- -D warnings`.

Done when:
- live_read_delta_snapshot_never_ahead_of_log fails on the pre-fix code with the rollback refusal and passes after the fix (both outputs recorded in the design note)
- live_read_reader_loop_against_live_appender runs a bounded number of iterations with a reader looping read_events_checked against a live emitting engine and observes no refusal
- live_read_truncated_log_still_refused shows a log truncated below its last durable event is still refused by read_events_checked
- The existing #267 refusal tests in event_log_test and merge_test pass unchanged
- No retry is added and rollback_result/read_witnesses/check_no_rollback still refuse a genuinely truncated log

### 2.2 Route-level live_read_ test polling the state route during a hosted run

CONTEXT: In the Rust workspace at the repo root, `GET /api/missions/{id}/state` intermittently returned 500 on a healthy running mission. The cause and the engine fix are recorded in `docs/notes/state-route-500.md`. Read it first. The previous feature fixed the engine so a rollback witness (`state.json`'s `last_seq`, or the high-water mark) is never written ahead of the on-disk event log while deltas are buffered. Your job is a SERVER-LEVEL regression test that exercises the real route against a live hosted run.

Add to `crates/server/tests/host_test.rs` ONE new test named `live_read_state_route_never_500s_while_run_streams`. The name must start with `live_read_`; no existing test has that prefix and a contract check counts them. Model it on `second_start_and_planning_turns_conflict_while_running` in the same file (~line 1777): same `setup()` early-return guard, `init_repo()`, `LiveRunCleanup`, and a `MockBackend::with_scripts` of `MockScript::single_shot("ack")` (auth probe), a worker script, and an orchestrator `MockScript::streaming(...)` that parks. To widen the streaming window, give the worker and/or orchestrator script several text events so many `worker.message` deltas are emitted. Inspect `crates/engine/src/backend_mock.rs` for the MockScript constructors. Create the mission, approve with `plan_json()`, start it, then poll `GET /api/missions/{id}/state` via `get_json` a FIXED number of times (e.g. 400, no sleep or at most 1ms between), posting one `/control` message (`{"kind":"msg","text":"focus","interrupt":false}`) part-way. Assert EVERY response with `assert_eq!(status, StatusCode::OK, "state route returned {status} on poll {i}: {state}");`. No retry: a single non-200 fails the test. Keep the test under ~30s. Use `#[tokio::test(flavor = "multi_thread")]`.

Show it detects the bug: temporarily reverse the engine fix in your working tree, e.g. `git log --oneline -5 -- crates/engine/src` to find the fix commit, then `git show <sha> -- crates/engine/src | git apply -R`. Run the new test several times, record how often it fails and the body it prints, then restore with `git checkout -- crates/engine/src`. Never commit the reverted state. Append that evidence (runs, failures, a quoted body) to the 'Fix' section of `docs/notes/state-route-500.md`. Do not edit `crates/server/tests/server_test.rs`, any file under `crates/engine/`, or `crates/server/src/`. Do not add `#[ignore]` or retries.

VERIFY in this order, and commit as soon as (1) passes: (1) `cargo test -p kranz-server --test host_test live_read_`, (2) `cargo test -p kranz-server --test host_test second_start_and_planning_turns_conflict_while_running`, (3) `cargo test -p kranz-server --test server_test rollback_read`, (4) `cargo fmt --all -- --check`, (5) `cargo clippy -p kranz-server --all-targets -- -D warnings`.

Done when:
- live_read_state_route_never_500s_while_run_streams polls the state route a fixed number of times during a live hosted run with a control message part-way and passes with every response 200
- Each poll's assertion prints the status and response body on failure, and there is no retry
- The design note records how often the test failed with the engine fix reverted, with a quoted response body
- second_start_and_planning_turns_conflict_while_running and the server_test rollback_read tests pass
