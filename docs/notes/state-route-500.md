# Intermittent 500 on `GET /api/missions/{id}/state`

## Symptom

`GET /api/missions/{id}/state` on a healthy, running mission intermittently
returns `500`. Observed in `second_start_and_planning_turns_conflict_while_running`
(`crates/server/tests/host_test.rs`), only during full parallel
`cargo test --workspace` runs — never in isolation. It started after PR #267
moved the state, status and merge routes onto `read_events_checked`.

## Captured error (engine level)

Captured verbatim from the scratch reproduction described below
(`event_stream_throttle_ms: 5000`, one `WorkerMessage` delta emitted via
`MissionEngine::emit`, then `read_events_checked`):

```
Err(LogCorruption("refusing to read mission 'm-ad776c': /.../.kranz/missions/m-ad776c/events.jsonl ends at seq 2 but the last snapshot recorded seq 3. The log has lost 1 event(s) since it was written; serving it would report the rolled-back state as current. Restore the log from the mission branch or abandon the mission."))
```

This is **captured**, not derived — it is the real `Result` printed by the
scratch test in this session.

The route-level HTTP body was not captured live (see "Route mapping" below);
the body the route *would* return for this engine error is derived from the
mapping at `crates/server/src/error.rs:127` (`ApiError::internal`), which
`crates/server/src/error.rs:102-108` (`impl IntoResponse for ApiError`) turns
into:

```
HTTP 500
{"error":"refusing to read mission '<id>': <events-path> ends at seq <N> but the last snapshot recorded seq <N+k>. The log has lost <k> event(s) since it was written; serving it would report the rolled-back state as current. Restore the log from the mission branch or abandon the mission."}
```

— derived from the server's error mapping at `crates/server/src/error.rs:127`,
not captured live.

## How it was reproduced

### Route-level attempts (no repro)

All of the following used the existing scenario in
`second_start_and_planning_turns_conflict_while_running` (create → approve →
start → poll `/state`), as scratch additions to
`crates/server/tests/host_test.rs`, never committed:

1. A scratch `#[tokio::test]` that polled `GET /api/missions/{id}/state`
   2000 times in a tight loop from immediately after `start`, with one
   `/control` message injected at iteration 50. Run 6 times (12,000 total
   polls): **0 non-200 responses**.
2. The same scratch test run under synthetic CPU load — 8 concurrent `yes`
   busy-loops — via `cargo test -p kranz-server --test host_test --
   --test-threads=16`, 3 runs, then a further 3-run round (6 runs total,
   12,000 more polls): **0 non-200 responses**.
3. One full `cargo test --workspace` run under the same 8x `yes` load:
   **no failure**.

Total: 12 runs of the 2000-iteration poll loop (24,000 polls) plus one full
workspace run, all under normal and CPU-loaded conditions, with zero
reproductions at the route/HTTP level. The race window is evidently far
narrower than a per-request poll can reliably hit (see "Cause" below for why).

### Engine-level reproduction (succeeded, deterministic)

Added a scratch `#[test]` to the `#[cfg(test)]` module of
`crates/engine/src/orchestrator.rs` (removed before commit), modeled on the
existing `paused_idle_loop_age_flushes_buffered_delta` test:

- `MissionEngine::create` in a throwaway git repo, `event_stream_throttle_ms: 5000`.
- `engine.emit(EventKind::WorkerSpawned { run_id: "test-run", .. })` to
  register the run (required by the reducer's fold-validity check).
- `engine.emit(EventKind::WorkerMessage { run_id: "test-run", .. })` — one
  stream delta, deliberately left buffered (throttle is 5s).
- Immediately call `kranz_engine::event_log::read_events_checked(&engine.paths)`.
- Then `engine.emit(EventKind::OrchestratorDecision { .. })` (non-delta) to
  drain the buffer, and call `read_events_checked` again.

Command: `cargo test -p kranz-engine --lib scratch_witness_outruns_buffered_delta -- --nocapture`

Result: **100% reproduction on every run** (deterministic, no retry needed) —
`state.json last_seq = 3` while `events.jsonl` only has `seq = 2` on disk;
`read_events_checked` returns the `LogCorruption` error quoted above. After
the following non-delta `OrchestratorDecision` drains the buffer, the second
`read_events_checked` call returns `Ok`.

## Cause

Line numbers in this section refer to the pre-fix code as it stood at commit
`60a9e555`; the upcoming engine fix will move them.

Sequence of writes, both inside `MissionEngine::emit_event`
(`crates/engine/src/orchestrator.rs:889-915`):

1. `crates/engine/src/orchestrator.rs:900` — `self.log.append_with_redaction_audits(kind)`
   is called. For a stream delta (`EventKind::WorkerMessage`,
   `is_stream_delta() == true`), `EventLog::append_redacting`
   (`crates/engine/src/event_log.rs:850-858`) pushes the sealed line into
   `self.buffer` and returns **without** writing it to `events.jsonl` unless
   the buffer has already aged past the throttle, checked in the same block.
   With the default 250ms throttle (`crates/engine/src/types.rs:1941`) — or
   the 5000ms used in the repro to make the window observable — the bytes
   stay in memory only.
2. `crates/engine/src/orchestrator.rs:902` — `reducer::apply(&mut self.state, &event)`
   folds the event into in-memory `MissionState`, advancing `self.state.last_seq`
   to the new seq regardless of whether step 1 actually reached disk.
3. `crates/engine/src/orchestrator.rs:906` — `reducer::write_snapshot(&self.state, &self.paths.state_file())`
   is called **unconditionally** (not gated on whether the delta was
   buffered or drained). For a stream delta its `Err` is merely logged at
   `crates/engine/src/orchestrator.rs:907-910`, but the call itself always
   runs first and, on `Ok`, `state.json` now claims `last_seq` for an event
   whose bytes are still sitting in `EventLog::buffer`, not in
   `events.jsonl`.

Then, on the reader side:

4. `crates/engine/src/event_log.rs:284` — `read_witnesses` reads
   `state.json`'s `last_seq` (and the out-of-repo high-water mark, which is
   *not* advanced for stream deltas — see `crates/engine/src/event_log.rs:861-867`,
   only reached in the non-delta `else` branch) and takes the higher of the
   two.
5. `crates/engine/src/event_log.rs:285` — `EventLog::read_events` reads the
   actual bytes of `events.jsonl`, which do not yet contain the buffered line.
6. `crates/engine/src/event_log.rs:287-294` — `rollback_result` compares the
   two and finds `witness_seq > log_last_seq`, returning `LogCorruption`.

The module doc comment at `crates/engine/src/event_log.rs:270-282` states the
invariant the reader relies on: "the engine writes the log first, then the
high-water mark, then `state.json`" — and that reading witnesses before the
log means they can only ever be *behind* it. That invariant holds for every
*non-delta* append (the `else` branch of `append_redacting`,
`crates/engine/src/event_log.rs:859-871`, drains the buffer and
`fsync`s before `state.json` is touched). It does **not** hold for a
*buffered* stream delta: `write_snapshot` at
`crates/engine/src/orchestrator.rs:906` runs on every `emit_event` call,
delta or not, so `state.json` is written ahead of the log precisely in the
case the invariant assumes can't happen. The witness is not merely *read*
early — relative to the actual on-disk log bytes, it is *written* early.
`read_events_checked`'s witness-first ordering defends against a concurrent
writer racing the reader; it does nothing against the writer that raced
itself between its own buffer and its own snapshot.

### Why the route-level loop missed it

The window is open only between step 3 above (`write_snapshot` returns) and
whichever append next drains the buffer — in the mock-backed test scenario,
the very next non-delta event (e.g. the orchestrator's completion/decision
event), typically emitted on the next line of the same synchronous engine
turn. In `backend_mock.rs`, a scripted session like
`MockScript::streaming(vec![mock_init(..), mock_result_text(..)])` yields at
most one or two `WorkerMessage`-shaped deltas before its terminal `Result`
event, which is a lifecycle (non-delta) append that drains the buffer
immediately afterward. That makes the vulnerable window, in the mock
scenario, a handful of statements inside one engine turn — not the 250ms (or
5000ms) throttle duration itself. An HTTP poll loop hits it only if the test
server's async task happens to be scheduled by the OS/tokio runtime in that
narrow gap, which 24,000 polls across 12 runs (with and without 8x `yes` CPU
load) never managed to do. The engine-level test above reproduces it
deterministically because it inspects `state.json` and `events.jsonl`
directly between the two `emit` calls, instead of hoping an HTTP request
lands in the gap.

## Other suspects examined (ruled out by code reading)

- **(a) Torn final line.** `parse_log_bytes`
  (`crates/engine/src/event_log.rs:983-1021`) reads the high-water mark
  (`crates/engine/src/event_log.rs:999-1000`) *after* the log bytes have
  already been read into memory by the caller, and uses it only to decide
  whether a torn trailing line (no terminating `\n`) may be silently dropped
  (`can_drop_torn_final`, same block). This logic only engages when the
  final line is physically incomplete on disk. In the reproduced case every
  written line is complete — the problem is a line that was never written
  to the file at all (still in `EventLog::buffer`), not a torn one. Verdict:
  unrelated; not attempted as a repro target per the instructions.
- **(b) PR #269's change to queued-message consumption.** The
  `consumed_user_messages` field and `emit_consult_decision`
  (`crates/engine/src/orchestrator.rs:935-947`) record how many queued
  operator messages a turn's prompt contained before the turn ran. This
  path still calls the ordinary `self.emit` →
  `MissionEngine::emit_event` (`crates/engine/src/orchestrator.rs:889`), and
  `OrchestratorDecision` is not a stream delta, so it drains the buffer and
  writes a mandatory snapshot like any other lifecycle event
  (`crates/engine/src/event_log.rs:859-871`). It changes *what* gets
  recorded, not the append/snapshot ordering that produces the race.
  Verdict: unrelated; not attempted as a repro target per the instructions.

## Proposed fix location

In `MissionEngine::emit_event` (`crates/engine/src/orchestrator.rs:889-915`),
never write a snapshot whose `last_seq` exceeds what is durably on disk: skip
(or defer) the `reducer::write_snapshot` call at
`crates/engine/src/orchestrator.rs:906` while `self.log.buffer_age()` is
`Some` (i.e. while the just-applied event, or an earlier one, is still
sitting in `EventLog::buffer`). The snapshot should instead be written once
the buffer has actually drained (on the eventual non-delta append, or the
idle-loop `flush_if_due` path already exercised by
`paused_idle_loop_age_flushes_buffered_delta`). This keeps the module's
stated invariant ("log, then high-water mark, then `state.json`") true for
stream deltas as well as lifecycle events, rather than only documenting it
for the latter.

Other snapshot writers to audit for the same ordering hazard before closing
this out:

- `crates/engine/src/mission_catalog.rs:184`
- `crates/engine/src/standards_waiver.rs:392`

(Both construct a `Duration::from_millis(state.config.event_stream_throttle_ms)`
alongside snapshot/log access in the same pattern as
`crates/engine/src/orchestrator.rs:553` and `:661`; each should be checked
for whether it, too, can write `state.json` ahead of an undrained buffer.)

A `grep -rn write_snapshot crates/engine/src` turns up the remaining call
sites of `reducer::write_snapshot` (excluding its definition in
`reducer.rs` and the `orchestrator.rs:906` call already covered above),
which should be audited the same way:

- `crates/engine/src/mission_catalog.rs:198`
- `crates/engine/src/standards_attestation.rs:221`
- `crates/engine/src/standards_waiver.rs:560`
- `crates/engine/src/orchestrator.rs:567`
- `crates/engine/src/orchestrator.rs:713`
- `crates/engine/src/orchestrator.rs:1336`
- `crates/engine/src/merge/external.rs:99`

No retry and no weakening of `rollback_result` is proposed — the refusal
itself is correct given a witness that is genuinely ahead of the log; the
fix is to stop the witness from getting ahead in the first place.

## Fix

`MissionEngine::emit_event` (`crates/engine/src/orchestrator.rs:889-920`)
now guards the `reducer::write_snapshot` call on `self.log.buffer_age()`:
the snapshot is written only when `buffer_age()` is `None`, i.e. only when
every appended line — the one just emitted and any still-buffered
predecessor — has actually been drained to `events.jsonl` by
`EventLog::append_redacting`. While a stream delta sits in
`EventLog::buffer`, `state.json` is left untouched; `reducer::write_snapshot`
runs on the next call to `emit_event` once the buffer has drained (the next
non-delta append, or the idle-loop `flush_if_due` path), or is skipped
indefinitely while the mission stays idle with a buffered delta — in which
case `state.json` merely lags `events.jsonl`, which
`a_snapshot_behind_the_log_is_not_a_rollback` already establishes as
healthy, not a rollback.

This does not weaken the refusal: `rollback_result`, `read_witnesses`, and
`check_no_rollback` are unchanged. A witness that is genuinely ahead of a
truncated log — the case those functions exist to catch — is still refused;
see `live_read_truncated_log_still_refused` and the unchanged `#267`
refusal tests in `event_log_test.rs` and `merge_test.rs`. The only thing
that changes is that the engine's own writer no longer manufactures a false
witness-ahead-of-log state against itself.

Other `write_snapshot` call sites were audited for the same hazard and
found safe without changes, because in every other case the write happens
only after the event that advanced `last_seq` is already durably on disk:

- `crates/engine/src/orchestrator.rs:567` and `:713` (mission create/resume)
  snapshot a freshly created/re-read state against a log that was just
  acquired with an empty buffer.
- `crates/engine/src/orchestrator.rs:1336` (`catch_up`) calls
  `self.log.flush()` — which drains the buffer — before writing the
  snapshot.
- `crates/engine/src/mission_catalog.rs:198`,
  `crates/engine/src/standards_attestation.rs:221`,
  `crates/engine/src/standards_waiver.rs:560`, and
  `crates/engine/src/merge/external.rs:99` only ever append non-delta event
  kinds (`MissionAbandoned`, `StandardsAttestationApproved`,
  `StandardsWaiverApproved`, `OrchestratorDecision`/`GateEvaluationClosed`),
  and `EventLog::append_redacting`'s non-delta branch
  (`crates/engine/src/event_log.rs:859-871`) drains the buffer, writes,
  flushes and `fsync`s the new line *before returning* — so by the time any
  of these call `write_snapshot`, the event is already durable.

The torn-final-line suspect (`parse_log_bytes`,
`crates/engine/src/event_log.rs:983-1021`) was ruled out in "Other suspects
examined" above and is untouched by this fix.

### Test (1) before the fix

With the `buffer_age()` guard reverted (temporarily, to capture this output)
and `cargo test -p kranz-engine --lib live_read_delta_snapshot_never_ahead_of_log -- --nocapture` run:

```
thread 'orchestrator::tests::live_read_delta_snapshot_never_ahead_of_log' panicked at crates/engine/src/orchestrator.rs:11827:9:
a snapshot write must never run ahead of the durable log, even for a still-buffered stream delta; got Err(LogCorruption("refusing to read mission 'm-6be81e': /private/var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-worker-home-87abb07f-db80-40f6-8ff2-c69e00aebb68/home/tmp/.tmpP2Df1c/.kranz/missions/m-6be81e/events.jsonl ends at seq 2 but the last snapshot recorded seq 3. The log has lost 1 event(s) since it was written; serving it would report the rolled-back state as current. Restore the log from the mission branch or abandon the mission."))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test orchestrator::tests::live_read_delta_snapshot_never_ahead_of_log ... FAILED

failures:

failures:
    orchestrator::tests::live_read_delta_snapshot_never_ahead_of_log

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1749 filtered out; finished in 0.24s
```

### Test (1) after the fix

With the guard restored, `cargo test -p kranz-engine --lib live_read_ -- --nocapture`:

```
running 3 tests
test orchestrator::tests::live_read_delta_snapshot_never_ahead_of_log ... ok
test orchestrator::tests::live_read_truncated_log_still_refused ... ok
test orchestrator::tests::live_read_reader_loop_against_live_appender ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 1747 filtered out; finished in 0.81s
```

### Route-level regression test: `live_read_state_route_never_500s_while_run_streams`

Unlike the route-level poll loops described in "How it was reproduced"
above (which never reproduced the 500 after 24,000 polls), a new test
`live_read_state_route_never_500s_while_run_streams`
(`crates/server/tests/host_test.rs`) now reliably reproduces it at the
HTTP route level. It widens the vulnerable window by making the worker
AND the orchestrator session each emit 40 `Text` events (buffered
`worker.message` deltas) instead of the one or two the earlier attempts
used, then polls `GET /api/missions/{id}/state` 400 times with a
`/control` message injected part-way, asserting every response is `200`
with no retry.

With `MissionEngine::emit_event`'s `buffer_age()` guard reverted
(`git show 50612edc -- crates/engine/src | git apply -R`, restored
afterwards with `git checkout -- crates/engine/src`), running
`cargo test -p kranz-server --test host_test live_read_state_route_never_500s_while_run_streams -- --nocapture`
**10 times failed all 10 times** (every run hit the 500 somewhere between
poll 285 and poll 339). One representative panic body:

```
thread 'live_read_state_route_never_500s_while_run_streams' panicked at crates/server/tests/host_test.rs:1996:9:
assertion `left == right` failed: state route returned 500 Internal Server Error on poll 335: {"error":"event log corruption: refusing to read mission 'm-f6f617': /.../.kranz/missions/m-f6f617/events.jsonl ends at seq 11 but the last snapshot recorded seq 12. The log has lost 1 event(s) since it was written; serving it would report the rolled-back state as current. Restore the log from the mission branch or abandon the mission."}
  left: 500
 right: 200
```

With the guard restored, the same test passes consistently (verified
across 4 consecutive runs, ~1.1-1.5s each).
