---
state: done
state-note: "REST and Slack share bounded lifecycle workers. Single-worker tests cover blocked creation, cancellation, recovery and writer ownership. Socket tests cover the frame and fragmented message boundaries, 32 simultaneous sessions and admission after disconnect."
title: Bound blocking mission lifecycle work and verify server responsiveness
priority: 2
schedule: once
---

## Goal

Keep health checks and unrelated requests responsive when mission creation, resume, approval, merge preflight, abandonment or cleanup waits on disk or Git.

## Remaining scope

The December 9 audit predates the request limits and worker isolation in #302.
`crates/server/src/ws.rs` now bounds sessions and frame sizes and shares tails.
Sentry verification uses bounded work and repository-scoped replay state.
The handoff and control handlers already offload blocking operations.

Review the remaining synchronous I/O in `crates/server/src/host.rs` and route prechecks in `rest.rs`.
Cover configuration loading, backend discovery, engine creation and resume,
direct and parked approval, merge preflight, catalog abandonment and
terminal mission cleanup. Move blocking work off the
async executor with bounded admission. Keep permits until the blocking work
returns, even if the client disconnects. Preserve single-writer checks,
registry state, approval requirements and the existing deletion rules.
Do not hold registry locks across awaits.

## Acceptance

- On a single-worker runtime, hold a lifecycle operation at a deterministic
  filesystem or Git barrier and verify that an unrelated health request completes
  before the barrier is released. Verify bounded saturation and recovery.
- Verify that cancellation or failure leaves no leaked permits, registry entries
  or writer locks and cannot delete a running mission. Cover shared Slack callers.
- Exercise the existing WebSocket limits over a real test connection. Reject a
  4,097-byte frame and a fragmented 4,097-byte message separately. After 32 live
  sessions receive a snapshot, require HTTP 503 on a 33rd handshake for that
  repository and verify capacity recovers when a session disconnects.
- Keep the existing Sentry, handoff, control and WebSocket tests green.
