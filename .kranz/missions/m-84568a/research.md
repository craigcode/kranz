# Research — m-84568a

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- crates/engine/src/event_log.rs
- crates/engine/src/paths.rs
- crates/engine/src/orchestrator.rs
- crates/engine/src/reducer.rs
- crates/engine/src/events.rs
- crates/server/tests/host_test.rs
- .kranz/tickets/status-route-intermittent-500.md

## External sources

- git log -- crates/engine/src/event_log.rs crates/server/src/rest.rs
- .kranz/lessons/m-3d0d9a.md
- .kranz/lessons/m-0e6c27.md
- .kranz/lessons/m-4ad3ae.md
- .kranz/lessons/m-bb5321.md

## Facts

- Orchestrator::emit writes state.json after every append, including stream deltas — `crates/engine/src/orchestrator.rs:900-913`
- Stream deltas (WorkerMessage) are buffered, not written, until the throttle elapses or a lifecycle append drains them — `crates/engine/src/event_log.rs:850-858; events.rs:1357`
- Default event_stream_throttle_ms is 250 — `crates/engine/src/types.rs:1941`
- read_events_checked refuses when the snapshot's or the high-water mark's seq exceeds the log's last seq — `crates/engine/src/event_log.rs:233-296`
- parse_log_bytes reads the high-water mark after the log bytes were read, which affects torn-final-line handling — `crates/engine/src/event_log.rs:957-1021`
- wait_for_status silently retries non-200 responses, so earlier 500s in host tests are hidden — `crates/server/tests/host_test.rs:269-283`
- The final state assertion in the flaky test does not print the body — `crates/server/tests/host_test.rs:1870-1871`
- The #267 refusal tests are named rollback_read_* in event_log_test, merge_test, server_test and cli_test — `rg 'fn rollback_read' crates/*/tests`

## Ambiguities & stale docs

- 'Contract files change additively only' is taken to mean the test files holding the #267 refusal tests (event_log_test.rs, merge_test.rs, server_test.rs, cli_test.rs); the user did not confirm
- If milestone 1 cannot reproduce the 500, or finds a cause other than a witness-ahead race, the mission stops for an operator decision rather than proceeding to milestone 2
- The same snapshot-ahead hazard likely makes check_no_rollback refuse a healthy resume after a crash with buffered deltas; the write-order fix covers it, but no resume test is required

## Candidate knowledge updates

- docs/knowledge/validation: rollback witnesses (snapshot, high-water mark) must never be written ahead of the durable log; buffered stream deltas are not durable
