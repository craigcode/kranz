---
state: done
state-note: "Delivered by mission m-84568a in craigcode/kranz#273 on 2026-12-07. Cause: the state snapshot was written while stream deltas were still buffered, so it ran ahead of the durable log. One test fix was made by hand on top (the new engine test helper leaked its temp repository)."
title: Find and fix the intermittent 500 from the mission state route while a mission runs
priority: 1
schedule: once
---

## Goal

`GET /api/missions/{id}/state` on a healthy running mission never returns 500. The cause of the intermittent failure is found and stated, fixed where it lives, and covered by a test that fails without the fix.

## Context

`second_start_and_planning_turns_conflict_while_running` in `crates/server/tests/host_test.rs` fails intermittently at its last request: the state route returns 500 where the test expects 200, straight after a control message is accepted on a running mission.

Seen on 2026-12-06, twice:

- locally, in a full `cargo test --workspace` run on a branch that does not touch `crates/server`;
- in CI, in the `rust (ubuntu-latest)` job of a pull request that changes only ticket files.

It was not seen before that day's merges. Two of them changed code on this path:

- craigcode/kranz#267 moved the state, status and merge routes to `read_events_checked` in `crates/engine/src/event_log.rs`, which refuses a log that ends below its recorded high-water mark or last snapshot.
- craigcode/kranz#269 changed how `orchestrator.decision` events consume queued operator messages.

Neither is shown to be the cause. `read_events_checked` reads the rollback witnesses before the log so that a concurrent writer cannot make them appear ahead, and that ordering looks right on reading.

What is known about reproducing it: running the one test 60 times on its own passed 60 times, and running its test binary six times passed six times. Both failures happened inside a full parallel workspace run, so it appears to depend on load or timing. The response body of the 500 has not been captured.

Each occurrence fails a required CI job and costs a full re-run.

## Scoping answers

- Capture the 500's error body first. Make the test print it on failure, and keep that change: a status assertion that hides the body is why the cause is still unknown.
- Reproduce under load before changing engine or server code. If it cannot be reproduced, say so in the design note with what was tried, and stop at the diagnostic change. Do not ship a guess.
- If the cause is a reader racing the live engine's writes, fix the reader or the write order so that a healthy log is never refused. Do not weaken the rollback refusal: a log that has really lost events must still be refused by every route #267 covered.
- Do not fix it by retrying inside the route or the test, and do not mark the test ignored.
- If the cause is in the test and the route is correct, fix the test and say why the route's behaviour is right.
- Contract files change additively only.

## Acceptance hints

- A test that fails without the fix and exercises the real cause: for a read and write race, a reader looping against a live appender for a bounded number of iterations with no refusal.
- The existing rolled-back log refusal tests from #267 still pass unchanged.
- `second_start_and_planning_turns_conflict_while_running` reports the response body when its status assertion fails.
- The design note names the cause, or states plainly that it was not found.
- Anti-vacuity: the test filter matches only the new tests.
