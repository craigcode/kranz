//! WebSocket live view (docs/protocol.md "WebSocket" section).
//!
//! On connect: one `snapshot` frame (current fold + its seq) — unless a
//! `?since=` reconnect gap of ≤ 5000 events lets us replay `event` frames
//! from `since+1` instead (client keeps its state). Then a 250 ms poll tail
//! over `events.jsonl`, pushing `event` frames in seq order plus a `state`
//! frame after every non-`worker.message` (lifecycle) event. Client frames
//! are ignored except `{"type":"ping"}` → `{"type":"pong"}`.
//!
//! The fold for `state` frames is incremental: the session task holds the
//! [`MissionState`] and `reducer::apply`s each new event, falling back to a
//! full re-fold on error — cheap, and stays consistent with the log.

use crate::error::ApiError;
use crate::read_work::ReadWork;
use crate::rest::mission_paths;
use crate::ServerState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Extension;
use kranz_engine::event_log::read_events_checked;
use kranz_engine::events::{Event, EventKind};
use kranz_engine::paths::MissionPaths;
use kranz_engine::reducer;
use kranz_engine::types::MissionState;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use std::time::Instant;
use tokio::sync::Semaphore;

/// Largest `?since=` gap replayed as `event` frames; a larger gap (or `since`
/// ahead of head) gets a fresh snapshot instead.
const MAX_REPLAY_GAP: u64 = 5000;

/// Live-tail poll interval over events.jsonl.
const POLL_INTERVAL: Duration = Duration::from_millis(250);

const MAX_SESSIONS: usize = 32;
const MAX_CLIENT_BYTES: usize = 4096;

type CheckedTail = tokio::sync::Mutex<Option<(Instant, Arc<Vec<Event>>)>>;

#[derive(Clone)]
pub(crate) struct LiveWork {
    slots: Arc<Semaphore>,
    reads: ReadWork,
    tails: Arc<Mutex<HashMap<std::path::PathBuf, Weak<CheckedTail>>>>,
}

impl Default for LiveWork {
    fn default() -> Self {
        Self::with_reads(ReadWork::new(4))
    }
}

impl LiveWork {
    pub(crate) fn with_reads(reads: ReadWork) -> Self {
        Self {
            slots: Arc::new(Semaphore::new(MAX_SESSIONS)),
            reads,
            tails: Default::default(),
        }
    }

    fn subscribe(&self, paths: &MissionPaths) -> Arc<CheckedTail> {
        let mut tails = self.tails.lock().unwrap_or_else(|err| err.into_inner());
        tails.retain(|_, tail| tail.strong_count() > 0);
        let slot = tails.entry(paths.events_file()).or_default();
        if let Some(tail) = slot.upgrade() {
            return tail;
        }
        let tail = Arc::new(CheckedTail::new(None));
        *slot = Arc::downgrade(&tail);
        tail
    }
}

// Every refresh checks the authenticated prefix and rollback witnesses.
// Share one result for a poll period. New connections start with a fresh
// verification, including when another subscriber has a recent snapshot.
async fn checked_tail(
    reads: &ReadWork,
    paths: &MissionPaths,
    tail: &CheckedTail,
    initial: bool,
) -> Result<Arc<Vec<Event>>, ApiError> {
    let mut current = tail.lock().await;
    if !initial {
        if let Some((at, events)) = current.as_ref() {
            if at.elapsed() < POLL_INTERVAL {
                return Ok(events.clone());
            }
        }
    }
    let paths = paths.clone();
    *current = None;
    let events = reads
        .run(move || Ok(Arc::new(read_events_checked(&paths)?)))
        .await?;
    *current = Some((Instant::now(), events.clone()));
    Ok(events)
}

/// `GET /api/missions/:id/ws?since=<seq>`
pub(crate) async fn ws_handler(
    development: Option<Extension<crate::DevelopmentOrigins>>,
    Extension(live): Extension<LiveWork>,
    State(server): State<Arc<ServerState>>,
    UrlPath(id): UrlPath<String>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let mut origins = headers.get_all(header::ORIGIN).iter();
    let origin = match (origins.next(), origins.next()) {
        (None, _) => None,
        (Some(_), Some(_)) => return StatusCode::FORBIDDEN.into_response(),
        (Some(value), None) => match value.to_str() {
            Ok(s) => Some(s),
            Err(_) => return StatusCode::FORBIDDEN.into_response(),
        },
    };
    if !crate::ws_origin_allowed(
        origin,
        server.bind_addr,
        server.bind_is_loopback,
        development.is_some_and(|Extension(policy)| policy.0),
    ) {
        return StatusCode::FORBIDDEN.into_response();
    }

    // Align with REST `GET .../events?since=`: reject unparsable values
    // instead of silently falling back to a full snapshot.
    let since = match params.get("since") {
        None => None,
        Some(raw) => match raw.parse::<u64>() {
            Ok(n) => Some(n),
            Err(_) => {
                return ApiError::bad_request(format!("invalid 'since' value: '{raw}'"))
                    .into_response();
            }
        },
    };
    let Ok(permit) = live.slots.clone().try_acquire_owned() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let paths = match live
        .reads
        .run(move || {
            let paths = mission_paths(&server, &id)?;
            if !paths.events_file().is_file() {
                return Err(ApiError::not_found(format!("unknown mission '{id}'")));
            }
            Ok(paths)
        })
        .await
    {
        Ok(paths) => paths,
        Err(error) => return error.into_response(),
    };
    ws.max_message_size(MAX_CLIENT_BYTES)
        .max_frame_size(MAX_CLIENT_BYTES)
        .on_upgrade(move |socket| async move {
            let _permit = permit;
            let tail = live.subscribe(&paths);
            session(socket, paths, since, live.reads, tail).await
        })
}

async fn session(
    mut socket: WebSocket,
    paths: MissionPaths,
    since: Option<u64>,
    read_work: ReadWork,
    tail: Arc<CheckedTail>,
) {
    // Initial fold. On a corrupt/unreadable (or rolled-back) log: close
    // cleanly, never panic.
    let Ok(events) = checked_tail(&read_work, &paths, &tail, true).await else {
        close(&mut socket).await;
        return;
    };
    let snapshot = events.clone();
    let Ok(mut state) = read_work.run(move || Ok(reducer::fold(&snapshot)?)).await else {
        close(&mut socket).await;
        return;
    };
    let head = state.last_seq;

    match since {
        // Reconnect with a small gap: replay `event` frames from since+1 and
        // send no snapshot — the client keeps its state.
        Some(s) if s <= head && head - s <= MAX_REPLAY_GAP => {
            for event in events.iter().filter(|e| e.seq > s) {
                if send_json(&mut socket, &event_frame(event)).await.is_err() {
                    return;
                }
            }
        }
        // No `since`, gap too large, or `since` ahead of head: fresh snapshot.
        _ => {
            let frame = json!({ "type": "snapshot", "seq": head, "state": &state });
            if send_json(&mut socket, &frame).await.is_err() {
                return;
            }
        }
    }

    drop(events);
    let mut last_seq = head;
    let mut ticker = tokio::time::interval(POLL_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                let history = match checked_tail(&read_work, &paths, &tail, false).await {
                    Ok(events) => events,
                    // A busy reader pool is temporary. Keep the validated state
                    // and retry next tick without advancing the sequence.
                    Err(error) if error.status == StatusCode::SERVICE_UNAVAILABLE => continue,
                    // Mission dir disappeared or the log became unreadable.
                    Err(_) => {
                        close(&mut socket).await;
                        return;
                    }
                };
                if history.last().map_or(0, |e| e.seq) < last_seq {
                    close(&mut socket).await;
                    return;
                }
                let start = history.partition_point(|event| event.seq <= last_seq);
                for event in &history[start..] {
                    if send_json(&mut socket, &event_frame(event)).await.is_err() {
                        return;
                    }
                    // Incremental fold; full re-fold (up to this seq) on error.
                    if reducer::apply(&mut state, event).is_err() {
                        let refold_paths = paths.clone();
                        let seq = event.seq;
                        match read_work.run(move || {
                            Ok(refold_at(&refold_paths, seq)?)
                        }).await {
                            Ok(rebuilt) => state = rebuilt,
                            Err(_) => {
                                close(&mut socket).await;
                                return;
                            }
                        }
                    }
                    last_seq = event.seq;
                    if !matches!(event.kind, EventKind::WorkerMessage { .. }) {
                        let frame =
                            json!({ "type": "state", "seq": state.last_seq, "state": &state });
                        if send_json(&mut socket, &frame).await.is_err() {
                            return;
                        }
                    }
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if is_ping(&text)
                            && send_json(&mut socket, &json!({ "type": "pong" })).await.is_err()
                        {
                            return;
                        }
                    }
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                    Some(Ok(_)) => {} // binary / protocol ping-pong: ignored
                }
            }
        }
    }
}

fn event_frame(event: &Event) -> Value {
    json!({ "type": "event", "seq": event.seq, "event": event })
}

fn is_ping(text: &str) -> bool {
    if text.len() > 128 {
        return false;
    }
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|v| v.get("type").map(|t| t == "ping"))
        .unwrap_or(false)
}

/// Rebuild state from the log prefix ending at `seq` (the log is validated
/// contiguous from 1, so that prefix is `events[..seq]`).
fn refold_at(paths: &MissionPaths, seq: u64) -> kranz_engine::error::Result<MissionState> {
    let events = read_events_checked(paths)?;
    let upto = usize::try_from(seq).unwrap_or(usize::MAX).min(events.len());
    reducer::fold(&events[..upto])
}

async fn send_json(socket: &mut WebSocket, value: &Value) -> Result<(), axum::Error> {
    socket.send(Message::Text(value.to_string().into())).await
}

/// Close cleanly: best-effort Close frame, then drop the socket.
async fn close(socket: &mut WebSocket) {
    let _ = socket.send(Message::Close(None)).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_limit_is_shared_and_ping_is_small() {
        let live = LiveWork::default();
        let permits = live
            .slots
            .clone()
            .try_acquire_many_owned(MAX_SESSIONS as u32)
            .unwrap();
        assert!(live.clone().slots.try_acquire_owned().is_err());
        drop(permits);
        assert!(live.slots.try_acquire_owned().is_ok());
        assert!(is_ping(r#"{"type":"ping"}"#));
        assert!(!is_ping(&(" ".repeat(128) + r#"{"type":"ping"}"#)));
    }

    #[tokio::test]
    async fn concurrent_subscribers_share_only_the_current_checked_history() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = MissionPaths::new(tmp.path(), "m-live");
        std::fs::create_dir_all(paths.mission_dir()).unwrap();
        std::fs::write(paths.events_file(), "").unwrap();
        let live = LiveWork::default();
        let one = live.subscribe(&paths);
        let two = live.subscribe(&paths);
        assert!(Arc::ptr_eq(&one, &two));
        let a = checked_tail(&live.reads, &paths, &one, false)
            .await
            .unwrap();
        let b = checked_tail(&live.reads, &paths, &two, false)
            .await
            .unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        std::fs::write(paths.events_file(), "invalid\ninvalid\n").unwrap();
        assert!(checked_tail(&live.reads, &paths, &one, true).await.is_err());
        drop((one, two));
        assert!(live.subscribe(&paths).lock().await.is_none());
    }
}
