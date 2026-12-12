//! Historical timestamp compatibility across a date-library migration.
//! Expected bytes stay independent of the implementation under test.

use kranz_engine::error::EngineError;
use kranz_engine::event_log::{seal_events, EventLog};
use kranz_engine::signals::source::parse_timestamp_header;
use kranz_engine::ticket::Ticket;
use kranz_engine::ticket_notes::{draft_context, TicketNote};
use kranz_engine::types::{Mission, TokenUsage, WorkerRun, WorkspaceLifecycle};
use serde_json::json;
use std::fs;

// Synthetic v2 archive using the pre-migration UTC representation. The fixed
// links cover the sorted event body, including the waiver's nested expiry.
// MACs were computed independently with a 32-byte all-zero test key.
const ARCHIVE: &str = r#"{"h":"c6e94d45b7967d23fe11e5aa611dbc8035e0027d10d393ab86bfeb44c7a825ed","m":"357d40025bbc296c03e22e0f4a62b7569e9f2fb6737f52c8e7450d0ba17c2acc","missionId":"m-time","payload":{"interrupt":false,"text":"sample"},"seq":1,"ts":"2024-02-29T23:59:59Z","type":"user.message","v":2}
{"h":"463103adb9fd0a2e223d1ca8c72ff46c59ce680390ad6fed3a0faaa41fd3a312","m":"498cf4275e3f15861b96456a63583524930cd1a9d1018c27ce4ff905cbc942aa","missionId":"m-time","payload":{"interrupt":false,"text":"sample"},"seq":2,"ts":"2024-03-01T00:00:00.120Z","type":"user.message","v":2}
{"h":"e35eebb5bd1834afbbf54cd9592b80dc3885c987d69802f4fea199dcf8fed206","m":"8d373088f830ef59b4cfe9a425436fbfa7383786a05d9217a0af6fdb2e85f9a3","missionId":"m-time","payload":{"interrupt":false,"text":"sample"},"seq":3,"ts":"2024-03-01T00:00:00.123400Z","type":"user.message","v":2}
{"h":"bf9b00aa2ba27b88ad85f5e41767ad41d1b7ccd295cf3e312368fc187541e4fe","m":"5c39617488c8f57bafa4e13dbc1b822064ca143efe57c52ba1ccfa76c1c5a362","missionId":"m-time","payload":{"approvalSeq":1,"approver":"local-operator","diffDigest":"fixture","expiresAt":"2024-03-02T00:00:00.001Z","findingFingerprint":"fixture","manifestDigest":"fixture","reason":"sample","ruleId":"test","ruleRevision":1,"surface":"cli"},"seq":4,"ts":"2024-03-01T00:00:00.123456700Z","type":"standards.waiver.approved","v":2}
"#;

#[test]
fn timestamp_compat_replays_and_reseals_historical_v2_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.jsonl");
    fs::write(&path, ARCHIVE).unwrap();

    // An archive reader verifies the chain without an operator home. Re-seal
    // with the synthetic key to independently check every recorded MAC too.
    let (events, bytes) = EventLog::read_events_and_log_bytes(&path).unwrap();
    assert_eq!(events.len(), 4);
    assert_eq!(bytes, ARCHIVE.as_bytes());
    let sealed = seal_events(&events, Some(&[0; 32])).unwrap();
    assert_eq!(sealed, ARCHIVE);
}

#[test]
fn timestamp_compat_rejects_a_one_nanosecond_edit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.jsonl");
    let altered = ARCHIVE.replacen(".123456700Z", ".123456701Z", 1);
    assert_ne!(altered, ARCHIVE);
    fs::write(&path, altered).unwrap();
    assert!(matches!(
        EventLog::read_events(&path),
        Err(EngineError::LogCorruption(reason)) if reason.contains("integrity chain broken")
    ));
}

#[test]
fn timestamp_compat_preserves_fraction_groups_and_utc_suffixes() {
    let dir = tempfile::tempdir().unwrap();
    let tickets = Ticket::tickets_dir(dir.path());
    fs::create_dir_all(&tickets).unwrap();
    // Trailing zeros matter. Trimming every trailing zero instead of using
    // 0/3/6/9 digits changes the stored bytes even at the same instant.
    for (source, utc) in [
        ("-1", "1969-12-31T23:59:59"),
        ("2016-12-31T23:59:60Z", "2016-12-31T23:59:60"),
        ("2024-03-01 00:00:00Z", "2024-03-01T00:00:00"),
        (
            "2024-03-01T00:00:00.1234567899Z",
            "2024-03-01T00:00:00.123456789",
        ),
        ("2024-03-01T01:00:00.12+01:00", "2024-03-01T00:00:00.120"),
        (
            "2024-02-29T19:00:00.1234-05:00",
            "2024-03-01T00:00:00.123400",
        ),
        (
            "2024-03-01T00:00:00.1234567Z",
            "2024-03-01T00:00:00.123456700",
        ),
        (
            "2024-03-01T00:00:00.000000001Z",
            "2024-03-01T00:00:00.000000001",
        ),
    ] {
        let note = TicketNote {
            ts: parse_timestamp_header(source).unwrap(),
            author: "tester".into(),
            text: "sample".into(),
        };
        let line = serde_json::to_string(&note).unwrap();
        assert_eq!(
            line,
            format!(r#"{{"ts":"{utc}Z","author":"tester","text":"sample"}}"#)
        );

        fs::write(tickets.join("compat.notes.jsonl"), format!("{line}\n")).unwrap();
        let rendered = draft_context(dir.path(), "compat").unwrap().unwrap();
        assert_eq!(
            rendered,
            format!("\n\n## Ticket notes\n- [{utc}+00:00] tester: sample\n")
        );
    }
}

#[test]
fn timestamp_compat_preserves_state_and_optional_run_end() {
    let created = "2024-02-29T23:59:59.120Z";
    let started = "2024-03-01T00:00:00.123400Z";
    let ended = "2024-03-01T00:00:00.123456700Z";
    let mission: Mission = serde_json::from_value(json!({
        "id": "m-time", "goal": "sample", "validationContract": [], "milestones": [],
        "status": "running", "createdAt": created, "baseBranch": "main",
        "missionBranch": "kranz/mission-m-time"
    }))
    .unwrap();
    assert_eq!(serde_json::to_value(mission).unwrap()["createdAt"], created);

    let lifecycle: WorkspaceLifecycle =
        serde_json::from_value(json!({"state":"stopped","ts":ended})).unwrap();
    assert_eq!(serde_json::to_value(lifecycle).unwrap()["ts"], ended);

    let mut input = json!({
        "id": "r-1", "role": "worker", "sdkSessionId": "s-engine", "model": "fixture",
        "startedAt": started, "tokens": TokenUsage::default(),
        "transcriptPath": "runs/r-1.jsonl", "promptHash": "fixture"
    });
    let running: WorkerRun = serde_json::from_value(input.clone()).unwrap();
    let encoded = serde_json::to_value(running).unwrap();
    assert_eq!(encoded["startedAt"], started);
    assert!(encoded.get("endedAt").is_none());

    input["endedAt"] = json!(ended);
    let stopped: WorkerRun = serde_json::from_value(input).unwrap();
    assert_eq!(serde_json::to_value(stopped).unwrap()["endedAt"], ended);
}

#[test]
fn timestamp_compat_preserves_elapsed_time_at_a_leap_second() {
    let before = parse_timestamp_header("2016-12-31T23:59:59Z").unwrap();
    let leap = parse_timestamp_header("2016-12-31T23:59:60Z").unwrap();
    let midnight = parse_timestamp_header("2017-01-01T00:00:00Z").unwrap();
    assert!(before < leap && leap < midnight);
    assert_eq!((leap - before).whole_seconds(), 1);
    // Legacy elapsed time uses whole calendar days plus time-of-day.
    // Ordering still distinguishes :60 from midnight.
    assert_eq!((midnight - leap).whole_nanoseconds(), 0);
    assert_eq!((leap - midnight).whole_nanoseconds(), 0);
    assert_eq!(leap + time::SignedDuration::SECOND, midnight);
    assert_eq!(leap - time::SignedDuration::SECOND, before);
}

#[test]
fn timestamp_compat_rejects_out_of_range_dates_before_and_after_utc_conversion() {
    for invalid in [
        "-262144-12-31T08:00:59-23:59",
        "+262143-01-01T08:00:59+23:59",
        "-262143-01-01T00:00:00+01:00",
        "+262142-12-31T23:59:59-01:00",
    ] {
        assert!(parse_timestamp_header(invalid).is_err());
    }
}
