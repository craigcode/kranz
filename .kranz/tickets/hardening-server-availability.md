---
title: Bound WebSocket sessions/frames, narrow Sentry replay lock and offload blocking POST I/O in kranz serve
priority: 2
schedule: once
---

## Goal

Prevent `kranz serve` from being starved by WebSocket clients, unauthenticated Sentry webhook bursts, or synchronous filesystem/git/`gh` I/O on Tokio async worker threads.

## Context

Found during the 2026-12-09 audit of `main` at v0.6.0:

1. **WebSocket DoS & `ReadWork` starvation (`crates/server/src/ws.rs`, `crates/server/src/read_work.rs`):**
   - `ws_handler` leaves tungstenite's 64 MiB message / 16 MiB frame defaults and parses every `Message::Text` into a `serde_json::Value` DOM on Tokio workers (`is_ping`), even though only `{"type":"ping"}` is valid.
   - Concurrent WebSocket connections are unbounded; each polls every 250 ms and re-reads/validates `events.jsonl` from byte 0 while holding one of the 8 per-repo `ReadWork` permits, starving REST reads into `503`.
2. **Global `SENTRY_REPLAY_CACHE` mutex held across disk I/O (`crates/server/src/hooks.rs`):**
   - `POST /api/hooks/sentry` acquires the process-wide `SENTRY_REPLAY_CACHE` mutex before `ingest_verified_signal` and holds it across HMAC verification, ledger verification + fsync, triage, and proposal writes inside unbounded `spawn_blocking` tasks. Sharing one cache keyed by payload SHA-256 across repos also causes multi-repo replay collisions.
3. **Blocking I/O on async workers in `POST` handlers (`crates/server/src/rest.rs`, `crates/server/src/host.rs`):**
   - `mission_pr_create` (blocking network `gh pr create`), `post_standards_waiver`, `post_hook_status`, `post_control`/grant/permission/question handlers (which also fold `events.jsonl` twice per request), and `MissionHost` mutations run synchronous disk/git/subprocess I/O directly on Tokio worker threads.

## Scoping answers

- Configure `ws.max_message_size(4096).max_frame_size(4096)`, short-circuit `is_ping` when `text.len() > 128`, cap concurrent WS sessions with a semaphore, and avoid full-log re-reads when `events.jsonl` size/mtime is unchanged (or fan out from a shared tailer).
- In `hooks.rs`, verify HMAC/timestamp before locking, hold the replay-cache lock only for check/insert, key by `(repo_root, delivery_id)` (or per-repo cache), and bound webhook `spawn_blocking` concurrency with a semaphore.
- Offload blocking disk/git/`gh` work in `POST` handlers to `tokio::task::spawn_blocking`, and return `(MissionPaths, MissionState)` from `require_revisable_mission` to remove double-folds.

## Acceptance hints

- Server tests verifying oversized WS frames (>4 KiB) are rejected, excess concurrent WS connections fail cleanly, and `is_ping` rejects oversized text without DOM parsing.
- Server tests verifying multi-repo Sentry deliveries with the same payload do not collide and webhook concurrency is bounded.
- Server test verifying `POST` handlers offload blocking work without starving concurrent `/api/health` responses.
- Anti-vacuity: test filters match only newly added tests.
