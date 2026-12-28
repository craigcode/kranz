//! Append-only repo-level signal ledger and scrubbed raw payload store
//! (`docs/scoping/signal-intake.md` §D-A, ticket `signal-intake-2-ledger`).
//!
//! Layout under `<repo>/.kranz/signals/` (gitignored runtime, mode `0700`):
//! - `ledger.jsonl` (mode `0600`): hash-chained, authority-key-MACed JSONL
//!   records with domain separation prefix `kranz.signal-ledger.v1\n`.
//! - `ledger.lock` (mode `0600`): cross-process + in-process writer lock.
//! - `raw/<sha256>` (dir mode `0700`, files mode `0600`): scrubbed raw payload
//!   bodies, written once and verified against their SHA-256 on ledger read.

use crate::error::{EngineError, Result};
use crate::timestamp::Timestamp;
use cap_fs_ext::OpenOptionsFollowExt as _;
use cap_primitives::fs::FollowSymlinks;
use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;
use subtle::ConstantTimeEq as _;

/// Hard cap on one incoming signal HTTP body before buffering or persistence.
pub const MAX_RAW_SIGNAL_BYTES: usize = 256 * 1024;

/// Maximum number of raw payload files retained under `.kranz/signals/raw/`.
pub const MAX_RAW_FILES: usize = 1_000;

/// Maximum aggregate bytes across `.kranz/signals/raw/`.
pub const MAX_RAW_TOTAL_BYTES: u64 = 64 * 1024 * 1024;

/// Maximum bytes read from `.kranz/signals/ledger.jsonl` per read/append.
const MAX_LEDGER_BYTES: u64 = 16 * 1024 * 1024;

/// Default per-source intake rate limit within a 60-second rolling window.
pub const DEFAULT_SOURCE_RATE_LIMIT_PER_MIN: usize = 120;

const LEDGER_DOMAIN_PREFIX: &str = "kranz.signal-ledger.v1\n";
const LEDGER_SEAL_ID: &str = crate::paths::SIGNAL_LEDGER_SEAL_ID;
const LOCK_WAIT: Duration = Duration::from_secs(10);

/// High-level triage outcome recorded in the ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionOutcome {
    Proposed,
    Parked,
    NotACodeChange,
}

impl DecisionOutcome {
    pub fn as_str(&self) -> &'static str {
        match self {
            DecisionOutcome::Proposed => "proposed",
            DecisionOutcome::Parked => "parked",
            DecisionOutcome::NotACodeChange => "not_a_code_change",
        }
    }
}

/// Every lifecycle record kind persisted in `.kranz/signals/ledger.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SignalRecordKind {
    /// Verified signal payload accepted and stored under `.kranz/signals/raw/<raw_sha256>`.
    Received {
        signal_id: String,
        source: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        delivery_id: Option<String>,
        raw_sha256: String,
        raw_len: usize,
    },
    /// Unverified, replayed, or malformed request dropped before buffering/triage.
    /// Carries neither secret nor payload body.
    Dropped {
        source: String,
        reason: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        delivery_id: Option<String>,
    },
    /// Deterministic triage result for a verified signal.
    Triaged {
        signal_id: String,
        source: String,
        fingerprint: String,
        outcome: DecisionOutcome,
        rule: String,
        dedupe_count: u64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        candidate_missions: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        severity: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        environment: Option<String>,
    },
    /// Undrafted proposal ticket created or updated in `.kranz/tickets/`.
    Proposed {
        signal_id: String,
        ticket_slug: String,
        fingerprint: String,
        dedupe_count: u64,
    },
    /// Explicit human consent recorded for a signal proposal.
    Consented {
        signal_id: String,
        ticket_slug: String,
        actor: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mission_id: Option<String>,
    },
    /// Human-confirmed `traced-from-mission` defect linkage recorded at draft/consent time.
    Linked {
        signal_id: String,
        ticket_slug: String,
        traced_from_mission: String,
        actor: String,
    },
    /// Write-back initiated (recorded before outbound HTTP request for kill -9 idempotency).
    WriteBackPending {
        signal_id: String,
        ticket_slug: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mission_id: Option<String>,
        status: String,
        idempotency_key: String,
        target_url: String,
        external_id: String,
    },
    /// Outbound status write-back confirmed by the vendor endpoint.
    WriteBackConfirmed {
        signal_id: String,
        ticket_slug: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mission_id: Option<String>,
        status: String,
        idempotency_key: String,
        external_id: String,
    },
    /// Outbound write-back attempt failed (mission is never blocked; retryable on resume).
    WriteBackFailed {
        signal_id: String,
        ticket_slug: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mission_id: Option<String>,
        status: String,
        idempotency_key: String,
        external_id: String,
        error: String,
    },
}

impl SignalRecordKind {
    pub(crate) fn consent_actor(&self, signal: &str, slug: &str) -> Option<&str> {
        match self {
            Self::Consented {
                signal_id,
                ticket_slug,
                actor,
                ..
            } if signal_id == signal && ticket_slug == slug && !actor.trim().is_empty() => {
                Some(actor)
            }
            _ => None,
        }
    }
}

/// One sealed entry in `.kranz/signals/ledger.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalLedgerEntry {
    pub seq: u64,
    pub timestamp: Timestamp,
    #[serde(flatten)]
    pub record: SignalRecordKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SealedLedgerLine {
    #[serde(flatten)]
    entry: SignalLedgerEntry,
    v: u64,
    h: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    m: Option<String>,
}

/// Scrub sensitive headers, cookies, DSNs, and secret tokens from raw payload
/// bytes before persistence under `.kranz/signals/raw/<sha256>`.
/// Omit anything other than a single bounded JSON object or array.
pub fn scrub_raw_signal_payload(raw: &[u8]) -> Vec<u8> {
    const OMITTED: &[u8] = br#"{"omitted":"invalid JSON"}"#;
    if raw.len() > MAX_RAW_SIGNAL_BYTES {
        return OMITTED.to_vec();
    }
    // Parse only inert JSON with the default recursion limit. A second
    // document or a bare scalar has no trustworthy signal field boundaries.
    let mut input = serde_json::Deserializer::from_slice(raw);
    let Ok(mut payload) = serde_json::Value::deserialize(&mut input) else {
        return OMITTED.to_vec();
    };
    if input.end().is_err() || !(payload.is_object() || payload.is_array()) {
        return OMITTED.to_vec();
    }
    scrub_sensitive_fields(&mut payload);
    // Preserve the general scrubber's token and contextual assignment checks.
    crate::scrub::scrub(&payload.to_string()).into_bytes()
}

fn sensitive_field(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "cookie"
            | "cookies"
            | "set-cookie"
            | "authorization"
            | "proxy-authorization"
            | "x-sentry-auth"
            | "x-api-key"
            | "api-key"
            | "dsn"
    )
}

fn scrub_sensitive_fields(value: &mut serde_json::Value) {
    use serde_json::Value;
    const REDACTED: &str = "[REDACTED]";
    match value {
        Value::Object(map) => {
            // Some SDKs represent headers as {name, value} or {key, value}.
            if map.iter().any(|(k, v)| {
                (k.eq_ignore_ascii_case("name") || k.eq_ignore_ascii_case("key"))
                    && v.as_str().is_some_and(sensitive_field)
            }) {
                *value = Value::from(REDACTED);
                return;
            }
            for (key, field) in map {
                if sensitive_field(key) {
                    *field = Value::from(REDACTED);
                } else {
                    scrub_sensitive_fields(field);
                }
            }
        }
        Value::Array(items) => {
            // Header pairs may carry a list of values.
            if items
                .first()
                .and_then(Value::as_str)
                .is_some_and(sensitive_field)
            {
                *value = Value::from(REDACTED);
            } else {
                for item in items {
                    scrub_sensitive_fields(item);
                }
            }
        }
        Value::String(text) => {
            if text.lines().any(|line| {
                line.split_once(':')
                    .is_some_and(|(name, _)| sensitive_field(name))
            }) {
                *text = REDACTED.into();
            } else {
                *text = scrub_dsn_credentials(text);
            }
        }
        _ => {}
    }
}

fn scrub_dsn_credentials(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(scheme_idx) = rest
        .find("https://")
        .into_iter()
        .chain(rest.find("http://"))
        .min()
    {
        let scheme_len = if rest[scheme_idx..].starts_with("https://") {
            8
        } else {
            7
        };
        out.push_str(&rest[..scheme_idx + scheme_len]);
        let after_scheme = &rest[scheme_idx + scheme_len..];
        let authority_end = after_scheme
            .find(['/', '"', '\'', ' ', '\t', '\r', '\n', ')', '>'])
            .unwrap_or(after_scheme.len());
        let authority = &after_scheme[..authority_end];
        if let Some((_userinfo, host)) = authority.rsplit_once('@') {
            out.push_str("[REDACTED]@");
            out.push_str(host);
        } else {
            out.push_str(authority);
        }
        rest = &after_scheme[authority_end..];
    }
    out.push_str(rest);
    out
}

/// Repo-level signal ledger handle (`<repo>/.kranz/signals/`).
pub struct SignalLedger;

impl SignalLedger {
    pub fn signals_dir(repo_root: &Path) -> PathBuf {
        repo_root.join(".kranz").join("signals")
    }

    pub fn ledger_path(repo_root: &Path) -> PathBuf {
        Self::signals_dir(repo_root).join("ledger.jsonl")
    }

    pub fn raw_dir(repo_root: &Path) -> PathBuf {
        Self::signals_dir(repo_root).join("raw")
    }

    pub fn raw_path(repo_root: &Path, sha256: &str) -> PathBuf {
        Self::raw_dir(repo_root).join(sha256)
    }

    fn open_signals_dirs(repo_root: &Path, create: bool) -> Result<(Dir, Dir)> {
        let root_dir = Dir::open_ambient_dir(repo_root, ambient_authority())?;
        let kranz_path = repo_root.join(".kranz");
        let kranz_dir = crate::paths::open_real_subdir(&root_dir, ".kranz", &kranz_path, create)?;
        let signals_path = kranz_path.join("signals");
        let signals_dir =
            crate::paths::open_real_subdir(&kranz_dir, "signals", &signals_path, create)?;
        let raw_path = signals_path.join("raw");
        let raw_dir = crate::paths::open_real_subdir(&signals_dir, "raw", &raw_path, create)?;
        #[cfg(unix)]
        if create {
            use std::os::fd::AsRawFd as _;
            // Descriptor-based chmod so a concurrent rename/symlink swap on
            // the checkout path can never redirect permission changes.
            // SAFETY: descriptors belong to the live capabilities above.
            let _ = unsafe { libc::fchmod(signals_dir.as_raw_fd(), 0o700) };
            let _ = unsafe { libc::fchmod(raw_dir.as_raw_fd(), 0o700) };
        }
        Ok((signals_dir, raw_dir))
    }

    /// Serialize the verified intake sequence across threads and hosts serving
    /// this checkout. Individual ledger operations still take their own lock.
    pub(super) fn lock_intake(repo_root: &Path) -> Result<std::fs::File> {
        let (signals_dir, _) = Self::open_signals_dirs(repo_root, true)?;
        crate::paths::acquire_runtime_lock(&signals_dir, "intake.lock", LOCK_WAIT)
    }

    /// Record a verified raw signal payload and append a `Received` ledger
    /// entry atomically under `.kranz/signals/ledger.lock`.
    pub fn record_received(
        repo_root: &Path,
        source: &str,
        delivery_id: Option<&str>,
        raw_payload: &[u8],
        rate_limit_per_min: Option<usize>,
    ) -> Result<(SignalLedgerEntry, String)> {
        if raw_payload.len() > MAX_RAW_SIGNAL_BYTES {
            return Err(EngineError::InvalidState(format!(
                "signal payload from '{source}' exceeds 256 KiB cap ({} > {})",
                raw_payload.len(),
                MAX_RAW_SIGNAL_BYTES
            )));
        }
        let (signals_dir, raw_dir) = Self::open_signals_dirs(repo_root, true)?;
        let _lock = crate::paths::acquire_runtime_lock(&signals_dir, "ledger.lock", LOCK_WAIT)?;

        let existing = Self::read_entries_unlocked(repo_root, &signals_dir, &raw_dir)?;
        let now = Timestamp::now();
        let limit = rate_limit_per_min.unwrap_or(DEFAULT_SOURCE_RATE_LIMIT_PER_MIN);
        let recent_from_source = existing
            .iter()
            .filter(|e| {
                (now - e.timestamp).whole_seconds() < 60
                    && matches!(
                        &e.record,
                        SignalRecordKind::Received { source: s, .. } if s == source
                    )
            })
            .count();
        if recent_from_source >= limit {
            return Err(EngineError::InvalidState(format!(
                "signal source '{source}' rate limit exceeded ({recent_from_source}/{limit} per minute)"
            )));
        }

        let scrubbed = scrub_raw_signal_payload(raw_payload);
        // Replacing short values with a marker can expand the document.
        // Never append a reference our own bounded raw reader would reject.
        if scrubbed.len() > MAX_RAW_SIGNAL_BYTES {
            return Err(EngineError::InvalidState(
                "scrubbed signal exceeds 256 KiB cap".into(),
            ));
        }
        let raw_sha256 = crate::standards_waiver::sha256_hex(&scrubbed);

        let signal_id = format!("sig-{}", &raw_sha256[..12]);
        let kind = SignalRecordKind::Received {
            signal_id,
            source: source.to_string(),
            delivery_id: delivery_id.map(str::to_string),
            raw_sha256: raw_sha256.clone(),
            raw_len: scrubbed.len(),
        };
        let entry = Self::append_unlocked(
            repo_root,
            &signals_dir,
            &existing,
            kind,
            Some((&raw_dir, &raw_sha256, &scrubbed)),
        )?;
        Ok((entry, raw_sha256))
    }

    /// Record a dropped (unverified/replayed/malformed) request with no secret
    /// and no payload body.
    pub fn record_dropped(
        repo_root: &Path,
        source: &str,
        reason: &str,
        delivery_id: Option<&str>,
    ) -> Result<SignalLedgerEntry> {
        let clean_reason = crate::scrub::scrub(reason)
            .lines()
            .next()
            .unwrap_or("dropped")
            .chars()
            .take(200)
            .collect::<String>();
        Self::append(
            repo_root,
            SignalRecordKind::Dropped {
                source: source.to_string(),
                reason: clean_reason,
                delivery_id: delivery_id.map(str::to_string),
            },
        )
    }

    /// Append any [`SignalRecordKind`] to `.kranz/signals/ledger.jsonl` under
    /// `.kranz/signals/ledger.lock`.
    pub fn append(repo_root: &Path, record: SignalRecordKind) -> Result<SignalLedgerEntry> {
        let (signals_dir, raw_dir) = Self::open_signals_dirs(repo_root, true)?;
        let _lock = crate::paths::acquire_runtime_lock(&signals_dir, "ledger.lock", LOCK_WAIT)?;
        let existing = Self::read_entries_unlocked(repo_root, &signals_dir, &raw_dir)?;
        // Consent is a single durable decision per signal and ticket. A
        // retry after a projection failure must reuse the original actor.
        let prior = match &record {
            SignalRecordKind::Consented {
                signal_id,
                ticket_slug,
                ..
            } => existing
                .iter()
                .find(|entry| entry.record.consent_actor(signal_id, ticket_slug).is_some()),
            SignalRecordKind::Linked { .. } => existing.iter().find(|entry| entry.record == record),
            _ => None,
        };
        if let Some(receipt) = prior {
            return Ok(receipt.clone());
        }
        Self::append_unlocked(repo_root, &signals_dir, &existing, record, None)
    }

    /// Read and cryptographically verify all ledger entries and their raw payloads.
    pub fn read_entries(repo_root: &Path) -> Result<Vec<SignalLedgerEntry>> {
        let (signals_dir, raw_dir) = match Self::open_signals_dirs(repo_root, false) {
            Ok(dirs) => dirs,
            Err(EngineError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                if let Some(hwm) = crate::paths::read_high_water(repo_root, LEDGER_SEAL_ID) {
                    if hwm > 0 {
                        return Err(EngineError::LogCorruption(format!(
                            "signal ledger missing but high-water mark is {hwm}"
                        )));
                    }
                }
                return Ok(Vec::new());
            }
            Err(e) => return Err(e),
        };
        let _lock = crate::paths::acquire_runtime_lock(&signals_dir, "ledger.lock", LOCK_WAIT)?;
        Self::read_entries_unlocked(repo_root, &signals_dir, &raw_dir)
    }

    /// Read a verified raw payload by its SHA-256 hex digest.
    pub fn read_raw(repo_root: &Path, sha256: &str) -> Result<Vec<u8>> {
        if !is_valid_sha256_hex(sha256) {
            return Err(EngineError::Config(format!(
                "invalid raw signal sha256 '{sha256}'"
            )));
        }
        let (_signals_dir, raw_dir) = Self::open_signals_dirs(repo_root, false)?;
        Self::read_and_verify_raw_unlocked(&raw_dir, sha256)
    }

    fn store_raw_unlocked(
        repo_root: &Path,
        raw_dir: &Dir,
        sha256: &str,
        bytes: &[u8],
    ) -> Result<()> {
        if raw_dir.symlink_metadata(sha256).is_ok() {
            let existing = Self::read_and_verify_raw_unlocked(raw_dir, sha256)?;
            if existing == bytes {
                return Ok(());
            }
            return Err(EngineError::LogCorruption(format!(
                "raw signal payload collision/tamper for {sha256}"
            )));
        }

        // Enforce raw store retention quota before writing a new file.
        let mut count = 0usize;
        let mut total_bytes = 0u64;
        for entry in raw_dir.entries()? {
            let entry = entry?;
            let meta = entry.metadata()?;
            if meta.is_file() {
                count += 1;
                total_bytes = total_bytes.saturating_add(meta.len());
            }
        }
        if count >= MAX_RAW_FILES
            || total_bytes.saturating_add(bytes.len() as u64) > MAX_RAW_TOTAL_BYTES
        {
            return Err(EngineError::InvalidState(format!(
                "signal raw store quota exceeded in {} (files: {count}/{MAX_RAW_FILES}, bytes: {total_bytes}/{MAX_RAW_TOTAL_BYTES})",
                Self::raw_dir(repo_root).display()
            )));
        }

        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true).follow(FollowSymlinks::No);
        #[cfg(unix)]
        {
            use cap_fs_ext::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let mut file = raw_dir.open_with(sha256, &opts)?;
        file.write_all(bytes)?;
        file.sync_data()?;
        Ok(())
    }

    fn open_regular_read_nonblock(dir: &Dir, name: &str) -> std::io::Result<std::fs::File> {
        let mut opts = OpenOptions::new();
        opts.read(true).follow(FollowSymlinks::No);
        #[cfg(unix)]
        {
            use cap_fs_ext::OpenOptionsSyncExt as _;
            opts.nonblock(true);
        }
        let file = dir.open_with(name, &opts)?.into_std();
        if !file.metadata()?.is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("signal runtime path '{name}' is not a regular file"),
            ));
        }
        Ok(file)
    }

    fn read_bounded_bytes(file: std::fs::File, limit: u64, label: &str) -> Result<Vec<u8>> {
        let meta = file.metadata()?;
        if meta.len() > limit {
            return Err(EngineError::LogCorruption(format!(
                "{label} exceeds max size ({} > {limit} bytes)",
                meta.len()
            )));
        }
        let mut buf = Vec::with_capacity(meta.len().min(limit) as usize);
        file.take(limit.saturating_add(1)).read_to_end(&mut buf)?;
        if buf.len() as u64 > limit {
            return Err(EngineError::LogCorruption(format!(
                "{label} exceeds max size ({} > {limit} bytes)",
                buf.len()
            )));
        }
        Ok(buf)
    }

    fn read_and_verify_raw_unlocked(raw_dir: &Dir, sha256: &str) -> Result<Vec<u8>> {
        let file = Self::open_regular_read_nonblock(raw_dir, sha256).map_err(|e| {
            EngineError::LogCorruption(format!("cannot open raw signal payload {sha256}: {e}"))
        })?;
        let buf = Self::read_bounded_bytes(
            file,
            MAX_RAW_SIGNAL_BYTES as u64,
            &format!("raw signal payload {sha256}"),
        )?;
        let actual = crate::standards_waiver::sha256_hex(&buf);
        if actual != sha256 {
            return Err(EngineError::LogCorruption(format!(
                "raw signal payload {sha256} hash mismatch (got {actual})"
            )));
        }
        Ok(buf)
    }

    fn append_unlocked(
        repo_root: &Path,
        signals_dir: &Dir,
        existing: &[SignalLedgerEntry],
        record: SignalRecordKind,
        raw: Option<(&Dir, &str, &[u8])>,
    ) -> Result<SignalLedgerEntry> {
        let key = crate::paths::load_or_create_authority_key(repo_root)?;
        let next_seq = existing.last().map_or(1, |last| last.seq + 1);
        let prev_hash = Self::last_chain_hash(signals_dir)?;

        let entry = SignalLedgerEntry {
            seq: next_seq,
            timestamp: Timestamp::now(),
            record,
        };
        let (line, _hash) = seal_ledger_entry(&entry, &prev_hash, Some(key.as_slice()))?;

        let mut opts = OpenOptions::new();
        opts.create(true)
            .append(true)
            .write(true)
            .follow(FollowSymlinks::No);
        #[cfg(unix)]
        {
            use cap_fs_ext::{OpenOptionsExt as _, OpenOptionsSyncExt as _};
            opts.mode(0o600).nonblock(true);
        }
        let mut file = signals_dir.open_with("ledger.jsonl", &opts)?.into_std();
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(EngineError::InvalidState(
                "signal ledger is not a regular file".into(),
            ));
        }
        // A successful append must still fit through the bounded reader.
        // Check the actual write handle before persisting any payload or seal.
        let mut payload = line.into_bytes();
        payload.push(b'\n');
        if meta.len().saturating_add(payload.len() as u64) > MAX_LEDGER_BYTES {
            return Err(EngineError::InvalidState(format!(
                "signal ledger append would exceed {MAX_LEDGER_BYTES} bytes"
            )));
        }
        if let Some((raw_dir, sha256, bytes)) = raw {
            Self::store_raw_unlocked(repo_root, raw_dir, sha256, bytes)?;
        }
        // Always establish the seal floor on the first sealed append, even if
        // an unsealed prefix already occupied seq 1..next_seq-1 (`create_new`
        // keeps subsequent calls idempotent).
        crate::paths::record_seal_floor(repo_root, LEDGER_SEAL_ID, next_seq)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
        }
        file.write_all(&payload)?;
        file.sync_data()?;

        crate::paths::record_high_water(repo_root, LEDGER_SEAL_ID, next_seq)?;
        Ok(entry)
    }

    fn last_chain_hash(signals_dir: &Dir) -> Result<String> {
        let file = match Self::open_regular_read_nonblock(signals_dir, "ledger.jsonl") {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
            Err(e) => return Err(e.into()),
        };
        let bytes = Self::read_bounded_bytes(file, MAX_LEDGER_BYTES, "signal ledger")?;
        let text = String::from_utf8(bytes)
            .map_err(|e| EngineError::LogCorruption(format!("non-utf8 signal ledger: {e}")))?;
        let Some(last_line) = text.lines().rev().find(|l| !l.trim().is_empty()) else {
            return Ok(String::new());
        };
        let val: serde_json::Value = serde_json::from_str(last_line)
            .map_err(|e| EngineError::LogCorruption(format!("corrupt signal ledger tail: {e}")))?;
        Ok(val
            .get("h")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string())
    }

    fn read_entries_unlocked(
        repo_root: &Path,
        signals_dir: &Dir,
        raw_dir: &Dir,
    ) -> Result<Vec<SignalLedgerEntry>> {
        let file = match Self::open_regular_read_nonblock(signals_dir, "ledger.jsonl") {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if let Some(hwm) = crate::paths::read_high_water(repo_root, LEDGER_SEAL_ID) {
                    if hwm > 0 {
                        return Err(EngineError::LogCorruption(format!(
                            "signal ledger missing but high-water mark is {hwm}"
                        )));
                    }
                }
                return Ok(Vec::new());
            }
            Err(e) => return Err(e.into()),
        };
        let bytes = Self::read_bounded_bytes(file, MAX_LEDGER_BYTES, "signal ledger")?;
        let text = String::from_utf8(bytes)
            .map_err(|e| EngineError::LogCorruption(format!("non-utf8 signal ledger: {e}")))?;

        let key = crate::paths::load_authority_key(repo_root);
        let floor = crate::paths::read_seal_floor(repo_root, LEDGER_SEAL_ID);
        let hwm = crate::paths::read_high_water(repo_root, LEDGER_SEAL_ID);

        let mut prev_hash = String::new();
        let mut saw_mac = false;
        let mut out = Vec::new();

        for (idx, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                return Err(EngineError::LogCorruption(format!(
                    "blank line in signal ledger at line {}",
                    idx + 1
                )));
            }
            let sealed: SealedLedgerLine = serde_json::from_str(line).map_err(|e| {
                EngineError::LogCorruption(format!(
                    "malformed signal ledger JSON at line {}: {e}",
                    idx + 1
                ))
            })?;
            let expected_seq = (idx as u64) + 1;
            if sealed.entry.seq != expected_seq {
                return Err(EngineError::LogCorruption(format!(
                    "signal ledger seq gap at line {}: expected {expected_seq}, got {}",
                    idx + 1,
                    sealed.entry.seq
                )));
            }
            if sealed.v != 1 {
                return Err(EngineError::LogCorruption(format!(
                    "unsupported signal ledger version {} at line {}",
                    sealed.v,
                    idx + 1
                )));
            }
            let body = canonical_entry_bytes(&sealed.entry)?;
            let expected_hash = compute_chain_hash(&prev_hash, &body);
            if sealed.h != expected_hash {
                return Err(EngineError::LogCorruption(format!(
                    "signal ledger hash chain mismatch at seq {}",
                    sealed.entry.seq
                )));
            }
            if sealed.m.is_none()
                && (saw_mac
                    || floor.is_some_and(|f| sealed.entry.seq >= f)
                    // Both receipts and the delivery-to-ticket mappings
                    // consulted at consent time require signed provenance.
                    || matches!(
                        sealed.entry.record,
                        SignalRecordKind::Consented { .. } | SignalRecordKind::Proposed { .. }
                    ))
            {
                return Err(EngineError::LogCorruption(format!(
                    "signal ledger missing MAC at seq {} (seal floor {:?}, saw_mac={saw_mac})",
                    sealed.entry.seq, floor
                )));
            }
            if let Some(mac) = &sealed.m {
                let Some(key_bytes) = key.as_deref() else {
                    return Err(EngineError::LogCorruption(format!(
                        "signal ledger carries MAC at seq {} but repository authority key is missing",
                        sealed.entry.seq
                    )));
                };
                let expected_mac = compute_entry_mac(key_bytes, &sealed.h);
                if mac.as_bytes().ct_eq(expected_mac.as_bytes()).unwrap_u8() != 1 {
                    return Err(EngineError::LogCorruption(format!(
                        "signal ledger MAC verification failed at seq {}",
                        sealed.entry.seq
                    )));
                }
                saw_mac = true;
            }
            if let SignalRecordKind::Received { raw_sha256, .. } = &sealed.entry.record {
                Self::read_and_verify_raw_unlocked(raw_dir, raw_sha256)?;
            }
            prev_hash = sealed.h;
            out.push(sealed.entry);
        }

        if let Some(hwm) = hwm {
            let last_seq = out.last().map_or(0, |e| e.seq);
            if last_seq < hwm {
                return Err(EngineError::LogCorruption(format!(
                    "signal ledger truncated: last seq {last_seq} < high-water mark {hwm}"
                )));
            }
        }

        Ok(out)
    }
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn canonical_entry_bytes(entry: &SignalLedgerEntry) -> Result<String> {
    let mut val = serde_json::to_value(entry)?;
    sort_json_objects(&mut val);
    Ok(serde_json::to_string(&val)?)
}

fn sort_json_objects(val: &mut serde_json::Value) {
    match val {
        serde_json::Value::Array(items) => {
            for item in items {
                sort_json_objects(item);
            }
        }
        serde_json::Value::Object(map) => {
            let mut sorted = BTreeMap::new();
            for (k, mut v) in std::mem::take(map) {
                sort_json_objects(&mut v);
                sorted.insert(k, v);
            }
            for (k, v) in sorted {
                map.insert(k, v);
            }
        }
        _ => {}
    }
}

fn compute_chain_hash(prev_hash: &str, canonical_body: &str) -> String {
    let mut input =
        String::with_capacity(LEDGER_DOMAIN_PREFIX.len() + prev_hash.len() + canonical_body.len());
    input.push_str(LEDGER_DOMAIN_PREFIX);
    input.push_str(prev_hash);
    input.push_str(canonical_body);
    crate::standards_waiver::sha256_hex(input.as_bytes())
}

fn compute_entry_mac(key: &[u8], hash: &str) -> String {
    let mut msg = String::with_capacity(LEDGER_DOMAIN_PREFIX.len() + hash.len());
    msg.push_str(LEDGER_DOMAIN_PREFIX);
    msg.push_str(hash);
    crate::hooks::hmac_sha256_hex(key, msg.as_bytes())
}

fn seal_ledger_entry(
    entry: &SignalLedgerEntry,
    prev_hash: &str,
    key: Option<&[u8]>,
) -> Result<(String, String)> {
    let body = canonical_entry_bytes(entry)?;
    let hash = compute_chain_hash(prev_hash, &body);
    let mac = key.map(|k| compute_entry_mac(k, &hash));
    let sealed = SealedLedgerLine {
        entry: entry.clone(),
        v: 1,
        h: hash.clone(),
        m: mac,
    };
    Ok((serde_json::to_string(&sealed)?, hash))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stalled_ledger_writer_keeps_lock_until_close() {
        const CHILD: &str = "KRANZ_LEDGER_LOCK_TEST_DIR";
        let acquire = |dir: &Dir| {
            crate::paths::acquire_runtime_lock(dir, "ledger.lock", Duration::from_millis(50))
        };
        if let Some(path) = std::env::var_os(CHILD) {
            let dir = Dir::open_ambient_dir(path, ambient_authority()).unwrap();
            assert!(matches!(acquire(&dir), Err(EngineError::LockHeld(_))));
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let dir = Dir::open_ambient_dir(temp.path(), ambient_authority()).unwrap();
        let held = acquire(&dir).unwrap();
        held.set_modified(std::time::SystemTime::now() - Duration::from_secs(60))
            .unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "signals::ledger::tests::stalled_ledger_writer_keeps_lock_until_close",
            ])
            .env(CHILD, temp.path())
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        assert!(String::from_utf8_lossy(&result.stdout).contains("1 passed"));
        drop(held);
        acquire(&dir).unwrap();
    }

    #[test]
    fn signal_scrubber_requires_one_bounded_document() {
        let omitted = br#"{"omitted":"invalid JSON"}"#;
        let mut at_limit = br#"[{"ok":true}]"#.to_vec();
        at_limit.resize(MAX_RAW_SIGNAL_BYTES, b' ');
        assert_eq!(scrub_raw_signal_payload(&at_limit), br#"[{"ok":true}]"#);
        at_limit.push(b' ');
        assert_eq!(scrub_raw_signal_payload(&at_limit), omitted);
        let deep = format!("{}0{}", "[".repeat(256), "]".repeat(256));
        for raw in [
            deep.as_bytes(),
            br#"{"ok":true} {"extra":"private"}"#,
            br#""private""#,
            b"{\"text\":\"\xff\"}",
        ] {
            assert_eq!(scrub_raw_signal_payload(raw), omitted);
        }
    }

    #[test]
    fn nested_cookie_values_and_headers_do_not_reach_raw_store() {
        let payload = br#"{
            "request":{"Coo\u006bies":{"sid":"private-map"}, "headers":[
                ["Set-Cookie",["private-array"]], {"name":"AUTHORIZATION","value":"private-pair"},
                {"key":"x-api-key","value":"private-key"},["Content-Type","text/plain"]
            ]},
            "cookie":"x=\"private-escaped\"", "nested":[{"dsn":"private-dsn"}],
            "text":"Cookie: private-text"
        }"#;
        let clean = String::from_utf8(scrub_raw_signal_payload(payload)).unwrap();
        serde_json::from_str::<serde_json::Value>(&clean).unwrap();
        assert!(clean.contains("text/plain"));
        assert!(!clean.contains("private-"), "{clean}");
        let invalid = scrub_raw_signal_payload(br#"{"cookies":{"sid":"private-truncated"#);
        assert!(!String::from_utf8(invalid).unwrap().contains("private-"));
    }

    #[test]
    fn ledger_cap_refuses_append_without_invalidating_prior_entries() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        let first = SignalLedger::record_dropped(repo, "sentry", "ignored", None).unwrap();
        // JSON whitespace preserves the signed entry and leaves one byte free.
        let path = SignalLedger::ledger_path(repo);
        let line = std::fs::read(&path).unwrap();
        let mut padded = vec![b'{'];
        padded.resize(MAX_LEDGER_BYTES as usize - line.len(), b' ');
        padded.extend_from_slice(&line[1..]);
        std::fs::write(&path, &padded).unwrap();

        let err = SignalLedger::record_received(repo, "sentry", None, b"{}", None).unwrap_err();
        assert!(matches!(err, EngineError::InvalidState(_)), "{err:?}");
        assert!(err.to_string().contains("ledger append would exceed"));
        assert!(std::fs::read(&path).unwrap() == padded);
        assert_eq!(crate::paths::read_seal_floor(repo, LEDGER_SEAL_ID), Some(1));
        assert_eq!(crate::paths::read_high_water(repo, LEDGER_SEAL_ID), Some(1));
        assert_eq!(SignalLedger::read_entries(repo).unwrap(), [first]);
        assert_eq!(
            std::fs::read_dir(SignalLedger::raw_dir(repo))
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn seal_floor_records_after_unsealed_prefix_and_enforces_monotonic_mac() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        std::fs::create_dir_all(SignalLedger::raw_dir(repo)).unwrap();
        // Plant an unsealed legacy seq=1 entry before the engine's first append.
        let legacy = SignalLedgerEntry {
            seq: 1,
            timestamp: Timestamp::now(),
            record: SignalRecordKind::Dropped {
                source: "sentry".into(),
                reason: "legacy".into(),
                delivery_id: None,
            },
        };
        let (line1, h1) = seal_ledger_entry(&legacy, "", None).unwrap();
        std::fs::write(SignalLedger::ledger_path(repo), format!("{line1}\n")).unwrap();

        // First engine append starts at seq 2 and MUST still record seal floor=2.
        let appended = SignalLedger::append(
            repo,
            SignalRecordKind::Dropped {
                source: "sentry".into(),
                reason: "sealed".into(),
                delivery_id: None,
            },
        )
        .unwrap();
        assert_eq!(appended.seq, 2);
        assert_eq!(
            crate::paths::read_seal_floor(repo, LEDGER_SEAL_ID),
            Some(2),
            "seal floor must be recorded even when next_seq > 1"
        );

        // Stripping MAC off seq 2 (recomputing h) must be rejected by the seal floor.
        let (forged_line2, h2) = seal_ledger_entry(&appended, &h1, None).unwrap();
        std::fs::write(
            SignalLedger::ledger_path(repo),
            format!("{line1}\n{forged_line2}\n"),
        )
        .unwrap();
        let err = SignalLedger::read_entries(repo).unwrap_err();
        assert!(matches!(err, EngineError::LogCorruption(_)), "{err:?}");

        // Even with a fresh sealed line 2 and an unsigned line 3, saw_mac rejects line 3.
        let key = crate::paths::load_authority_key(repo).unwrap();
        let (signed_line2, signed_h2) =
            seal_ledger_entry(&appended, &h1, Some(key.as_slice())).unwrap();
        let unsigned_entry3 = SignalLedgerEntry {
            seq: 3,
            timestamp: Timestamp::now(),
            record: SignalRecordKind::Dropped {
                source: "sentry".into(),
                reason: "downgraded".into(),
                delivery_id: None,
            },
        };
        let (unsigned_line3, _) = seal_ledger_entry(&unsigned_entry3, &signed_h2, None).unwrap();
        let _ = h2;
        std::fs::write(
            SignalLedger::ledger_path(repo),
            format!("{line1}\n{signed_line2}\n{unsigned_line3}\n"),
        )
        .unwrap();
        let err = SignalLedger::read_entries(repo).unwrap_err();
        assert!(
            matches!(err, EngineError::LogCorruption(_))
                && err.to_string().contains("saw_mac=true"),
            "{err:?}"
        );

        // The floor already rejects that line, so prove the monotonic rule on
        // its own: a ledger with no floor file, a signed first entry written
        // by hand and an unsigned second one.
        let other = tempfile::tempdir().unwrap();
        let repo = other.path();
        std::fs::create_dir_all(SignalLedger::raw_dir(repo)).unwrap();
        let key = crate::paths::load_or_create_authority_key(repo).unwrap();
        let first = SignalLedgerEntry {
            seq: 1,
            ..legacy.clone()
        };
        let (signed_line1, signed_h1) =
            seal_ledger_entry(&first, "", Some(key.as_slice())).unwrap();
        let second = SignalLedgerEntry {
            seq: 2,
            ..unsigned_entry3.clone()
        };
        let (unsigned_line2, _) = seal_ledger_entry(&second, &signed_h1, None).unwrap();
        std::fs::write(
            SignalLedger::ledger_path(repo),
            format!("{signed_line1}\n{unsigned_line2}\n"),
        )
        .unwrap();
        assert_eq!(crate::paths::read_seal_floor(repo, LEDGER_SEAL_ID), None);
        let err = SignalLedger::read_entries(repo).unwrap_err();
        assert!(
            matches!(err, EngineError::LogCorruption(_))
                && err.to_string().contains("seal floor None, saw_mac=true"),
            "{err:?}"
        );
    }
}
