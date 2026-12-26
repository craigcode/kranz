//! Userspace filtering egress proxy for `fs+net` sandboxed sessions (ticket
//! `egress-grant-sandbox-instrumentation`, step 3.3a — enforcement + signal).
//!
//! One proxy per sandboxed run with `enforce: fs+net`, bound to an ephemeral
//! 127.0.0.1 port whose number is read back after bind. The run wires
//! `HTTPS_PROXY`/`HTTP_PROXY`/`NO_PROXY` into the session env; HTTPS egress
//! then flows through CONNECT only (a plain-HTTP forward is NOT v1 — the API
//! endpoints and registries missions need are TLS). The per-host allowlist is
//! enforced at CONNECT time: [`crate::sandbox::effective_egress`] (the
//! `DEFAULT_EGRESS` Anthropic endpoints + the role's configured `egress[]` +
//! the mission's operator-granted `egress_grants`, folded into the sandbox
//! inputs at spec build). A denied CONNECT gets a `403` plus a structured
//! `{"ts","host","port"}` record appended — and fsynced — to
//! `<mission_dir>/runs/egress-denials.jsonl` (gitignored runtime). The run
//! reads the records ITS proxy wrote into `RunOutcome.denied_egress`, so a
//! later grant flow (3.3b) has a trigger that names the destination. Before
//! `worker.completed`, the runner also persists a bounded, deduplicated batch
//! as a scrubbed, run-attributed `worker.egress.denied` audit event; that
//! durable copy can be projected into functional validation after disposable
//! runtime cleanup.
//!
//! Platform coverage:
//!
//! - macOS Seatbelt: the `fs+net` SBPL restricts outbound TCP to the bound listener, so
//!   the proxy is the ONLY way out — a hard boundary. (Seatbelt accepts only
//!   `*`/`localhost` network hosts, which is why per-host filtering lives
//!   here instead of in the profile.)
//! - Tier-3 Docker containers (`provider: container`, `fs+net` with a
//!   non-empty egress list): the worker has only a per-run internal network.
//!   A dual-homed trusted relay injects a run-secret authorization header and
//!   forwards CONNECT here; the worker has neither the token nor another
//!   route. See `crate::container_egress`. An EMPTY egress list keeps the
//!   simpler `--network none` boundary and runs no proxy.
//! - Linux bubblewrap: OUT OF SCOPE for v1 — bwrap's all-or-nothing netns
//!   cannot reach a host-side proxy without veth plumbing, so `fs+net` there
//!   stays `--unshare-net` with no proxy and no denial signal. The macOS
//!   unified-log tail (`Sandbox: … deny(1) network-outbound`) is likewise out
//!   of scope: the proxy makes it unnecessary.
//!
//! Failure posture: a proxy that cannot bind or open its denial file fails
//! the run CLOSED — the session never launches without its enforcement, the
//! same discipline as `resolve_sandbox_or_refuse`. Retain the first
//! MAX_DENIALS per run and count every subsequent denial in omittedCount.
//!
//! Denial correlation is mission-level: each run's proxy appends to the
//! shared mission file (one line per retained denial, fsynced), and
//! `RunOutcome.denied_egress` carries exactly the records this run's proxy
//! wrote (kept in memory alongside the file, so concurrent M3 runs never
//! cross-attribute). The authenticated container relay also prevents another
//! container from forging requests into this run's proxy.

use crate::backend::SessionSpec;
use crate::error::{EngineError, Result};
use crate::paths::MissionPaths;
use crate::sandbox::SandboxBackend;
use crate::types::SandboxEnforce;
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use subtle::ConstantTimeEq;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// `HTTPS_PROXY`/`HTTP_PROXY` value scheme is always `http://` (CONNECT).
pub const HTTPS_PROXY_ENV: &str = "HTTPS_PROXY";
pub const HTTP_PROXY_ENV: &str = "HTTP_PROXY";
pub const NO_PROXY_ENV: &str = "NO_PROXY";
/// Loopback must never route through the proxy (it would recurse).
pub const NO_PROXY_VALUE: &str = "localhost,127.0.0.1";

/// One denied CONNECT: the destination the allowlist refused. Carried on
/// [`crate::runner::RunOutcome::denied_egress`]; the JSONL record adds `ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EgressDenial {
    pub host: String,
    pub port: u16,
}

/// Per-session budgets for concurrent tunnels and per-denial audit I/O.
const MAX_TUNNELS: usize = 64;
const MAX_DENIALS: usize = 256;

/// Max bytes of CONNECT request head read before the connection is refused.
const MAX_HEAD_BYTES: usize = 8192;
/// Bound on a client dribbling headers, so idle connections cannot pin tasks.
const HEAD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

// ---------------------------------------------------------------------------
// Allowlist
// ---------------------------------------------------------------------------

/// One parsed `host:port` allowlist entry (`*.suffix` wildcards subdomains).
#[derive(Debug, Clone, PartialEq, Eq)]
struct AllowEntry {
    /// Lowercased host pattern; the suffix when `wildcard` is set.
    host: String,
    port: u16,
    wildcard: bool,
}

impl AllowEntry {
    /// Strict parse: `host` or `host:port` (port defaults to 443), optional
    /// `*.` wildcard prefix. A malformed entry is an ERROR, never silently
    /// dropped — the caller fails closed rather than run with a narrower
    /// allowlist than the operator configured. No catch-all (`*`) support.
    fn parse(raw: &str) -> Result<AllowEntry> {
        let raw = raw.trim();
        let (host, port) = match raw.rsplit_once(':') {
            Some((host, port)) => {
                let port = port.parse::<u16>().map_err(|_| {
                    EngineError::Config(format!(
                        "egress allowlist entry {raw:?} has an invalid port"
                    ))
                })?;
                (host, port)
            }
            None => (raw, 443),
        };
        let (host, wildcard) = match host.strip_prefix("*.") {
            Some(suffix) => (suffix, true),
            None => (host, false),
        };
        let host = host.to_ascii_lowercase();
        if port == 0 || !is_valid_host(&host) {
            return Err(EngineError::Config(format!(
                "egress allowlist entry {raw:?} is not a valid host[:port]"
            )));
        }
        Ok(AllowEntry {
            host,
            port,
            wildcard,
        })
    }

    /// Exact host:port match, or — for `*.suffix` entries — any subdomain of
    /// `suffix` (the apex itself is NOT matched; give it its own entry).
    /// Hosts compare case-insensitively (DNS is case-insensitive).
    fn matches(&self, host: &str, port: u16) -> bool {
        if self.port != port {
            return false;
        }
        let host = host.to_ascii_lowercase();
        if self.wildcard {
            host.len() > self.host.len() && host.ends_with(&format!(".{}", self.host))
        } else {
            host == self.host
        }
    }
}

/// Longest hostname DNS allows, in bytes.
const MAX_HOST_BYTES: usize = 253;

/// A hostname or IPv4 literal: at most [`MAX_HOST_BYTES`] bytes of
/// dot-separated, non-empty labels of ASCII letters, digits and hyphens.
/// Everything else (control characters, colons, brackets, spaces) is
/// refused, so a host that reaches the denial records is always printable
/// and bounded.
fn is_valid_host(host: &str) -> bool {
    host.len() <= MAX_HOST_BYTES
        && host.split('.').all(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

fn parse_allowlist(raw: &[String]) -> Result<Vec<AllowEntry>> {
    raw.iter().map(|entry| AllowEntry::parse(entry)).collect()
}

// ---------------------------------------------------------------------------
// CONNECT request parsing
// ---------------------------------------------------------------------------

/// A well-formed `CONNECT host:port HTTP/1.x` target (IPv4/hostname only —
/// IPv6 literals are refused, not mis-parsed).
#[derive(Debug, Clone, PartialEq, Eq)]
struct ConnectTarget {
    host: String,
    port: u16,
}

/// Parse the request head (request line + headers, CRLF-terminated). Only the
/// request line is interpreted; headers (including any Proxy-Authorization —
/// the documented per-run attribution hook) are ignored in v1. Returns `None`
/// for anything that is not exactly `CONNECT <authority> HTTP/1.x` — the
/// caller answers 400 and closes; a malformed request is never proxied.
fn parse_connect_request(head: &str) -> Option<ConnectTarget> {
    let request_line = head.lines().next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?;
    let authority = parts.next()?;
    let version = parts.next()?;
    if method != "CONNECT" || parts.next().is_some() || !matches!(version, "HTTP/1.0" | "HTTP/1.1")
    {
        return None;
    }
    let (host, port) = authority.rsplit_once(':')?;
    if !is_valid_host(host) {
        return None;
    }
    let port = port.parse::<u16>().ok().filter(|port| *port != 0)?;
    Some(ConnectTarget {
        host: host.to_string(),
        port,
    })
}

// ---------------------------------------------------------------------------
// Denial sink: shared mission JSONL (fsynced) + exact in-memory records
// ---------------------------------------------------------------------------

struct DenialSink(tokio::sync::Mutex<DenialAudit>);

struct DenialAudit {
    file: tokio::fs::File,
    records: Vec<EgressDenial>,
    omitted: u64,
}

impl DenialSink {
    /// Reserve before I/O so write failures cannot produce unbounded
    /// retries or erase policy signals from the run event. Host/port only.
    async fn record(&self, host: &str, port: u16) -> std::io::Result<()> {
        let mut audit = self.0.lock().await;
        if audit.records.len() >= MAX_DENIALS {
            audit.omitted = audit.omitted.saturating_add(1);
            return Ok(());
        }
        audit.records.push(EgressDenial {
            host: host.to_string(),
            port,
        });
        let line = serde_json::json!({
            "ts": crate::timestamp::Timestamp::now().to_rfc3339(),
            "host": host,
            "port": port,
        });
        let mut bytes = line.to_string().into_bytes();
        bytes.push(b'\n');
        audit.file.write_all(&bytes).await?;
        audit.file.sync_data().await
    }
}

// ---------------------------------------------------------------------------
// Proxy
// ---------------------------------------------------------------------------

/// A running egress proxy: accept loop + per-connection tunnel tasks, all
/// torn down by [`EgressProxy::shutdown`].
pub struct EgressProxy {
    addr: SocketAddr,
    sink: Arc<DenialSink>,
    accept_task: JoinHandle<()>,
    conn_tasks: Arc<Mutex<tokio::task::JoinSet<()>>>,
}

impl Drop for EgressProxy {
    fn drop(&mut self) {
        // Runner error paths can leave before explicit shutdown (backend
        // start failure, stream error, cancellation failure). Aborting both
        // task sets makes that path fail closed and leak-free.
        self.accept_task.abort();
        self.conn_tasks.lock().expect("conn tasks lock").abort_all();
    }
}

impl std::fmt::Debug for EgressProxy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EgressProxy")
            .field("addr", &self.addr)
            .finish_non_exhaustive()
    }
}

impl EgressProxy {
    /// Bind an ephemeral 127.0.0.1 port and start serving. `allowlist` is the
    /// raw `host:port` strings (strictly parsed — a bad entry fails closed);
    /// `denial_file` is created/appended, fsynced per record.
    pub async fn start(allowlist: Vec<String>, denial_file: PathBuf) -> Result<EgressProxy> {
        EgressProxy::start_bound(
            SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            allowlist,
            denial_file,
        )
        .await
    }

    /// [`EgressProxy::start`] on an explicit address — the seam tests use to
    /// force a bind conflict (fail-closed proof).
    pub async fn start_bound(
        addr: SocketAddr,
        allowlist: Vec<String>,
        denial_file: PathBuf,
    ) -> Result<EgressProxy> {
        Self::start_bound_with_auth(addr, allowlist, denial_file, None).await
    }

    /// Bind an explicit address and require `Proxy-Authorization: Bearer …`
    /// on every CONNECT. The Docker relay owns the token; the worker never
    /// sees it. Authentication failure returns 407 and never records a host
    /// denial, so an unauthenticated peer cannot forge grant requests.
    pub async fn start_authenticated_bound(
        addr: SocketAddr,
        allowlist: Vec<String>,
        denial_file: PathBuf,
        relay_authority: String,
    ) -> Result<EgressProxy> {
        Self::start_bound_with_auth(addr, allowlist, denial_file, Some(relay_authority)).await
    }

    async fn start_bound_with_auth(
        addr: SocketAddr,
        allowlist: Vec<String>,
        denial_file: PathBuf,
        relay_authority: Option<String>,
    ) -> Result<EgressProxy> {
        let entries: Arc<[AllowEntry]> = parse_allowlist(&allowlist)?.into();
        let listener = TcpListener::bind(addr).await.map_err(|e| {
            EngineError::Backend(format!("egress proxy failed to bind {addr}: {e}"))
        })?;
        let bound = listener.local_addr().map_err(EngineError::Io)?;
        if let Some(parent) = denial_file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                EngineError::Backend(format!(
                    "egress proxy failed to create denial file dir {}: {e}",
                    parent.display()
                ))
            })?;
        }
        let file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&denial_file)
            .await
            .map_err(|e| {
                EngineError::Backend(format!(
                    "egress proxy failed to open denial file {}: {e}",
                    denial_file.display()
                ))
            })?;
        let sink = Arc::new(DenialSink(tokio::sync::Mutex::new(DenialAudit {
            file,
            records: Vec::new(),
            omitted: 0,
        })));
        let conn_tasks = Arc::new(Mutex::new(tokio::task::JoinSet::new()));
        let accept_task = {
            let sink = Arc::clone(&sink);
            let conn_tasks = Arc::clone(&conn_tasks);
            tokio::spawn(async move {
                loop {
                    match listener.accept().await {
                        Ok((stream, _peer)) => {
                            let mut tasks = conn_tasks.lock().expect("conn tasks lock");
                            while tasks.try_join_next().is_some() {}
                            if tasks.len() >= MAX_TUNNELS {
                                continue;
                            }
                            tasks.spawn(handle_connection(
                                stream,
                                entries.clone(),
                                Arc::clone(&sink),
                                relay_authority.clone(),
                            ));
                        }
                        Err(e) => {
                            let transient = matches!(
                                e.kind(),
                                std::io::ErrorKind::ConnectionAborted
                                    | std::io::ErrorKind::ConnectionReset
                                    | std::io::ErrorKind::ConnectionRefused
                                    | std::io::ErrorKind::Interrupted
                                    | std::io::ErrorKind::WouldBlock
                            ) || matches!(e.raw_os_error(), Some(24 | 23));
                            if transient {
                                tracing::warn!(
                                    error = %e,
                                    "egress proxy transient accept error; backing off and continuing"
                                );
                                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                                continue;
                            }
                            tracing::warn!(error = %e, "egress proxy accept failed; stopping accept loop");
                            break;
                        }
                    }
                }
            })
        };
        tracing::info!(
            addr = %bound,
            denial_file = %denial_file.display(),
            "egress proxy listening"
        );
        Ok(EgressProxy {
            addr: bound,
            sink,
            accept_task,
            conn_tasks,
        })
    }

    /// The address the proxy actually bound (ephemeral port read back).
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    /// Stop accepting and abort any in-flight tunnels, then return the
    /// denials THIS proxy recorded (first-seen order). Called once the run's
    /// session stream has closed, so the returned vec is complete for the run.
    pub async fn shutdown(self) -> Vec<EgressDenial> {
        self.shutdown_with_counts().await.0
    }

    pub(crate) async fn shutdown_with_counts(mut self) -> (Vec<EgressDenial>, u64) {
        self.accept_task.abort();
        let _ = (&mut self.accept_task).await;
        let mut tasks = std::mem::take(&mut *self.conn_tasks.lock().expect("conn tasks lock"));
        tasks.shutdown().await;
        let mut audit = self.sink.0.lock().await;
        let omitted = audit.omitted;
        let records = std::mem::take(&mut audit.records);
        tracing::info!(
            addr = %self.addr,
            denials = records.len(),
            omitted,
            "egress proxy shut down"
        );
        (records, omitted)
    }
}

async fn handle_connection(
    stream: TcpStream,
    allowlist: Arc<[AllowEntry]>,
    sink: Arc<DenialSink>,
    relay_authority: Option<String>,
) {
    if let Err(e) = handle_connection_inner(
        stream,
        &allowlist,
        &sink,
        relay_authority.as_deref(),
        HEAD_TIMEOUT,
    )
    .await
    {
        tracing::debug!(error = %e, "egress proxy connection closed with an error");
    }
}

async fn handle_connection_inner(
    stream: TcpStream,
    allowlist: &[AllowEntry],
    sink: &DenialSink,
    relay_authority: Option<&str>,
    timeout: std::time::Duration,
) -> std::io::Result<()> {
    // The deadline includes DNS, upstream connection and handshake.
    // Established tunnels have the session lifetime, without this limit.
    let handshake = establish_tunnel(stream, allowlist, sink, relay_authority);
    let tunnel = tokio::time::timeout(timeout, handshake)
        .await
        .map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "egress proxy: CONNECT timed out",
            )
        })??;
    if let Some((mut client, mut upstream)) = tunnel {
        tokio::io::copy_bidirectional(&mut client, &mut upstream).await?;
    }
    Ok(())
}

async fn establish_tunnel(
    stream: TcpStream,
    allowlist: &[AllowEntry],
    sink: &DenialSink,
    relay_authority: Option<&str>,
) -> std::io::Result<Option<(TcpStream, TcpStream)>> {
    let mut reader = BufReader::new(stream);
    let head = read_request_head(&mut reader).await?;
    let Some(target) = parse_connect_request(&head) else {
        write_response(
            reader.get_mut(),
            "400 Bad Request",
            b"kranz egress proxy: expected 'CONNECT host:port HTTP/1.x'\r\n",
        )
        .await?;
        return Ok(None);
    };
    if let Some(authority) = relay_authority {
        let authorized = proxy_authorization(&head)
            .map(|candidate| candidate.as_bytes().ct_eq(authority.as_bytes()).into())
            .unwrap_or(false);
        if !authorized {
            write_response(
                reader.get_mut(),
                "407 Proxy Authentication Required",
                b"kranz egress proxy: relay authorization required\r\n",
            )
            .await?;
            return Ok(None);
        }
    }
    let matching_entries: Vec<&AllowEntry> = allowlist
        .iter()
        .filter(|entry| entry.matches(&target.host, target.port))
        .collect();
    if matching_entries.is_empty() {
        if let Err(e) = sink.record(&target.host, target.port).await {
            tracing::warn!(error = %e, host = %target.host, "egress denial record write failed (audit lost; denial stands)");
        }
        let body = format!(
            "kranz egress proxy: {}:{} is not in the mission egress allowlist\r\n",
            target.host, target.port
        );
        write_response(reader.get_mut(), "403 Forbidden", body.as_bytes()).await?;
        return Ok(None);
    }
    let resolved_addrs: Vec<SocketAddr> =
        match tokio::net::lookup_host((target.host.as_str(), target.port)).await {
            Ok(iter) => iter.collect(),
            Err(e) => {
                let lower = target.host.to_ascii_lowercase();
                let trimmed = lower.trim_end_matches('.');
                if trimmed == "localhost" || trimmed.ends_with(".localhost") {
                    vec![SocketAddr::from((Ipv4Addr::LOCALHOST, target.port))]
                } else {
                    let body = format!(
                        "kranz egress proxy: connect to {}:{} failed: {e}\r\n",
                        target.host, target.port
                    );
                    write_response(reader.get_mut(), "502 Bad Gateway", body.as_bytes()).await?;
                    return Ok(None);
                }
            }
        };
    let allowed_addrs: Vec<SocketAddr> = resolved_addrs
        .into_iter()
        .filter(|addr| is_resolved_ip_allowed_for_entries(addr.ip(), &matching_entries))
        .collect();
    if allowed_addrs.is_empty() {
        if let Err(e) = sink.record(&target.host, target.port).await {
            tracing::warn!(error = %e, host = %target.host, "egress denial record write failed (audit lost; denial stands)");
        }
        let body = format!(
            "kranz egress proxy: {}:{} resolved to a restricted address not explicitly in the mission egress allowlist\r\n",
            target.host, target.port
        );
        write_response(reader.get_mut(), "403 Forbidden", body.as_bytes()).await?;
        return Ok(None);
    }
    let mut upstream = match TcpStream::connect(&allowed_addrs[..]).await {
        Ok(upstream) => upstream,
        Err(e) => {
            let body = format!(
                "kranz egress proxy: connect to {}:{} failed: {e}\r\n",
                target.host, target.port
            );
            write_response(reader.get_mut(), "502 Bad Gateway", body.as_bytes()).await?;
            return Ok(None);
        }
    };
    reader
        .get_mut()
        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
        .await?;
    // Any bytes the client pipelined past the header block must reach the
    // target before the raw tunnel starts (into_inner discards the buffer).
    let leftover = reader.buffer().to_vec();
    let client = reader.into_inner();
    if !leftover.is_empty() {
        upstream.write_all(&leftover).await?;
    }
    Ok(Some((client, upstream)))
}

fn is_resolved_ip_allowed_for_entries(
    ip: std::net::IpAddr,
    matching_entries: &[&AllowEntry],
) -> bool {
    let canonical_ip = ip.to_canonical();
    // An explicit non-wildcard IP literal in the allowlist authorizes that IP.
    if matching_entries.iter().any(|entry| {
        !entry.wildcard
            && entry
                .host
                .parse::<std::net::IpAddr>()
                .is_ok_and(|literal| literal.to_canonical() == canonical_ip)
    }) {
        return true;
    }
    if canonical_ip.is_loopback() {
        return matching_entries
            .iter()
            .any(|entry| !entry.wildcard && entry.host == "localhost");
    }
    // Hostname approval must not turn into permission to reach private,
    // shared, transition, documentation or otherwise reserved addresses.
    match canonical_ip {
        std::net::IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            !(v4.is_private()
                || v4.is_link_local()
                || v4.is_documentation()
                || a == 0
                || a >= 224
                || (a == 100 && (64..=127).contains(&b))
                || (a == 192 && ((b == 0 && c == 0) || (b == 88 && c == 99)))
                || (a == 198 && (18..=19).contains(&b)))
        }
        std::net::IpAddr::V6(v6) => {
            let [a, b, ..] = v6.segments();
            (0x2000..=0x3fff).contains(&a)
                && !(a == 0x2001 && (b <= 0x01ff || b == 0x0db8))
                && a != 0x2002
                && !(a == 0x3fff && b <= 0x0fff)
        }
    }
}

fn proxy_authorization(head: &str) -> Option<&str> {
    head.lines().skip(1).find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if !name.eq_ignore_ascii_case("proxy-authorization") {
            return None;
        }
        value.trim().strip_prefix("Bearer ")
    })
}

/// Read lines until the CRLF terminator, bounded by [`MAX_HEAD_BYTES`].
/// The caller applies one [`HEAD_TIMEOUT`] to the entire handshake.
async fn read_request_head(reader: &mut BufReader<TcpStream>) -> std::io::Result<String> {
    let mut head = String::new();
    loop {
        let mut line = String::new();
        // `read_line` alone buffers until it sees a newline, so a client that
        // never sends one could grow this string without limit before the
        // size check below ever ran. Cap the read itself: one byte past the
        // budget is enough to trip that check.
        let budget = (MAX_HEAD_BYTES + 1).saturating_sub(head.len()) as u64;
        let mut limited = (&mut *reader).take(budget);
        let read = limited.read_line(&mut line).await?;
        if read == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "egress proxy: client closed before the CONNECT head completed",
            ));
        }
        head.push_str(&line);
        if head.len() > MAX_HEAD_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "egress proxy: CONNECT head exceeds 8 KiB",
            ));
        }
        if line == "\r\n" {
            return Ok(head);
        }
    }
}

/// One status line + a plain-text body, then close (Connection: close).
async fn write_response(stream: &mut TcpStream, status: &str, body: &[u8]) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await
}

// ---------------------------------------------------------------------------
// Runner seam: spawn the proxy for fs+net sessions and wire the session env
// ---------------------------------------------------------------------------

/// Spawn an egress proxy for `spec` when its resolved sandbox routes `fs+net`
/// through one, pointing `spec.env` at it. Returns `None` — no proxy, no env —
/// for unsandboxed runs, `fs`/`off`, bubblewrap (netns cannot reach a host
/// proxy; v1 out of scope), and container `fs+net` with an empty egress list
/// (`--network none`). A start failure is an Err: the run must fail closed
/// rather than launch the session without enforcement.
pub async fn maybe_start_for_session(
    spec: &mut SessionSpec,
    paths: &MissionPaths,
) -> Result<Option<SessionEgress>> {
    if matches!(
        spec.sandbox.as_ref(),
        Some(sandbox)
            if sandbox.backend == SandboxBackend::Container
                && sandbox.inputs.enforce == SandboxEnforce::FsNet
                && !sandbox.inputs.egress.is_empty()
    ) {
        return crate::container_egress::ContainerEgressBoundary::start(spec, paths)
            .await
            .map(|boundary| Some(SessionEgress::Container(boundary)));
    }
    maybe_start_for_session_with(spec, paths, |allowlist, denial_file| {
        Box::pin(EgressProxy::start(allowlist, denial_file))
    })
    .await
    .map(|proxy| proxy.map(SessionEgress::Proxy))
}

/// Enforcement resource tied to one session. Both variants expose the same
/// denial stream; the container variant additionally owns Docker resources
/// and verifies their teardown.
pub enum SessionEgress {
    Proxy(EgressProxy),
    Container(crate::container_egress::ContainerEgressBoundary),
}

impl SessionEgress {
    pub fn port(&self) -> u16 {
        match self {
            SessionEgress::Proxy(proxy) => proxy.port(),
            SessionEgress::Container(boundary) => boundary.proxy_port(),
        }
    }

    pub async fn shutdown(self) -> Result<Vec<EgressDenial>> {
        Ok(self.shutdown_with_counts().await?.0)
    }

    pub(crate) async fn shutdown_with_counts(self) -> Result<(Vec<EgressDenial>, u64)> {
        match self {
            SessionEgress::Proxy(proxy) => Ok(proxy.shutdown_with_counts().await),
            SessionEgress::Container(boundary) => boundary.shutdown_with_counts().await,
        }
    }
}

/// [`maybe_start_for_session`] with the proxy-start step injected, so tests
/// can force a start failure and prove the fail-closed posture.
async fn maybe_start_for_session_with(
    spec: &mut SessionSpec,
    paths: &MissionPaths,
    start: impl FnOnce(
        Vec<String>,
        PathBuf,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<EgressProxy>> + Send>,
    >,
) -> Result<Option<EgressProxy>> {
    let Some(sandbox) = &mut spec.sandbox else {
        return Ok(None);
    };
    if sandbox.inputs.enforce != SandboxEnforce::FsNet {
        return Ok(None);
    }
    // Seatbelt sessions reach their run proxy on host loopback. Container
    // sessions took the authenticated internal-network path above; the other
    // backends have no reachable host-proxy route.
    let route_host = match sandbox.backend {
        SandboxBackend::Seatbelt => "127.0.0.1",
        SandboxBackend::Bubblewrap | SandboxBackend::AppContainer | SandboxBackend::Container => {
            return Ok(None)
        }
    };
    let allowlist = crate::sandbox::effective_egress(&sandbox.inputs.egress);
    let denial_file = paths.egress_denials_file();
    let proxy = start(allowlist, denial_file).await.map_err(|e| {
        EngineError::Backend(format!(
            "egress proxy failed to start for an fs+net session; refusing to run without enforcement: {e}"
        ))
    })?;
    sandbox.seatbelt_proxy_port = Some(proxy.port());
    let url = format!("http://{}:{}", route_host, proxy.port());
    spec.env.insert(HTTPS_PROXY_ENV.to_string(), url.clone());
    spec.env.insert(HTTP_PROXY_ENV.to_string(), url);
    spec.env
        .insert(NO_PROXY_ENV.to_string(), NO_PROXY_VALUE.to_string());
    Ok(Some(proxy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn temp_paths(dir: &tempfile::TempDir) -> MissionPaths {
        MissionPaths::new(dir.path(), "m-test")
    }

    fn fs_net_spec(
        backend: SandboxBackend,
        egress: Vec<String>,
        dir: &std::path::Path,
    ) -> SessionSpec {
        SessionSpec {
            cwd: dir.to_path_buf(),
            prompt: crate::backend::PromptMode::SingleShot("task".to_string()),
            append_system_prompt: None,
            model: "mock".to_string(),
            effort: "medium".to_string(),
            session_id: "sess".to_string(),
            resume: None,
            permission_mode: None,
            allowed_tools: Vec::new(),
            disallowed_tools: Vec::new(),
            tools: Vec::new(),
            writable: true,
            settings_json: None,
            json_schema: None,
            max_budget_usd: None,
            max_turns: None,
            env: std::collections::HashMap::new(),
            sandbox: Some(crate::sandbox::ResolvedSandbox {
                seatbelt_proxy_port: None,
                backend,
                inputs: crate::sandbox::SandboxInputs {
                    enforce: SandboxEnforce::FsNet,
                    session_cwd: dir.to_path_buf(),
                    mission_dir: dir.to_path_buf(),
                    tmpdir: std::env::temp_dir(),
                    extra_write: Vec::new(),
                    egress,
                    validator_read_deny_roots: Vec::new(),
                },
                container: None,
            }),
            hook_status: None,
        }
    }

    /// Audit SBX-8: a client that sends bytes and never a newline is cut off
    /// at the head budget instead of being buffered without limit.
    #[tokio::test]
    async fn a_request_head_with_no_newline_is_refused_at_the_size_budget() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let client = tokio::spawn(async move {
            let mut stream = TcpStream::connect(addr).await.unwrap();
            // Far more than the budget, with no line terminator anywhere.
            let _ = stream.write_all(&vec![b'A'; MAX_HEAD_BYTES * 8]).await;
            let _ = stream.flush().await;
            // Hold the connection open: the refusal must not depend on EOF.
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        });
        let (stream, _) = listener.accept().await.unwrap();
        let mut reader = BufReader::new(stream);
        let error = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            read_request_head(&mut reader),
        )
        .await
        .expect("the read is bounded by size, not by the client closing")
        .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData, "{error}");
        client.abort();
    }

    // -- CONNECT parsing ----------------------------------------------------

    #[test]
    fn egress_proxy_connect_parsing_accepts_well_formed() {
        let target = parse_connect_request(
            "CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n",
        )
        .expect("well-formed CONNECT parses");
        assert_eq!(target.host, "api.anthropic.com");
        assert_eq!(target.port, 443);

        // HTTP/1.0 and extra inter-token whitespace are still well-formed.
        let target = parse_connect_request("CONNECT  example.com:8443  HTTP/1.0\r\n\r\n")
            .expect("HTTP/1.0 with wide spacing parses");
        assert_eq!(target.host, "example.com");
        assert_eq!(target.port, 8443);
    }

    #[test]
    fn egress_proxy_connect_parsing_refuses_malformed() {
        for head in [
            // Not CONNECT at all (plain-HTTP forward is NOT v1).
            "GET http://example.com/ HTTP/1.1\r\n\r\n",
            "GET / HTTP/1.1\r\nHost: example.com\r\n\r\n",
            // Missing / extra tokens.
            "CONNECT example.com:443\r\n\r\n",
            "CONNECT example.com:443 HTTP/1.1 EXTRA\r\n\r\n",
            "CONNECT\r\n\r\n",
            // Authority without a port, with a bad port, with port 0.
            "CONNECT example.com HTTP/1.1\r\n\r\n",
            "CONNECT example.com:notaport HTTP/1.1\r\n\r\n",
            "CONNECT example.com:0 HTTP/1.1\r\n\r\n",
            "CONNECT example.com:99999 HTTP/1.1\r\n\r\n",
            // Empty host / path-shaped authority / IPv6 literal.
            "CONNECT :443 HTTP/1.1\r\n\r\n",
            "CONNECT example.com/x:443 HTTP/1.1\r\n\r\n",
            "CONNECT [::1]:443 HTTP/1.1\r\n\r\n",
            // Not HTTP.
            "CONNECT example.com:443 FTP/2\r\n\r\n",
            "",
        ] {
            assert!(
                parse_connect_request(head).is_none(),
                "malformed CONNECT must be refused: {head:?}"
            );
        }
    }

    /// A CONNECT host lands in the denial records, so it must be a bounded
    /// hostname: control characters, colons, other punctuation, empty
    /// labels and oversized hosts are refused, as is any version other than
    /// HTTP/1.0 or HTTP/1.1.
    #[test]
    fn egress_proxy_connect_parsing_refuses_unprintable_and_oversized_hosts() {
        let long_label = "a".repeat(MAX_HOST_BYTES + 1);
        let long_host = format!("{}.example.com", "a.".repeat(4096));
        for authority in [
            "exa\u{1}mple.com:443",
            "exa\u{1b}[31mmple.com:443",
            "exa\u{7f}mple.com:443",
            "a:b:443",
            "::1:443",
            "ex\"ample.com:443",
            "ex{ample}.com:443",
            "ex_ample.com:443",
            "ex\u{e9}mple.com:443",
            ".example.com:443",
            "example..com:443",
            "example.com.:443",
            &format!("{long_label}:443"),
            &format!("{long_host}:443"),
        ] {
            let head = format!("CONNECT {authority} HTTP/1.1\r\n\r\n");
            assert!(
                parse_connect_request(&head).is_none(),
                "host must be refused: {authority:?}"
            );
        }
        for version in ["HTTP/1.", "HTTP/1.2", "HTTP/1.1x", "HTTP/1.10", "http/1.1"] {
            let head = format!("CONNECT example.com:443 {version}\r\n\r\n");
            assert!(
                parse_connect_request(&head).is_none(),
                "version must be refused: {version:?}"
            );
        }
        let widest = format!("{}.com", "a".repeat(MAX_HOST_BYTES - 4));
        for host in ["example.com", "xn--bcher-kva.example", "10.0.0.1", &widest] {
            let head = format!("CONNECT {host}:443 HTTP/1.0\r\n\r\n");
            assert_eq!(
                parse_connect_request(&head).map(|target| target.host),
                Some(host.to_string())
            );
        }
    }

    // -- Allowlist ----------------------------------------------------------

    #[test]
    fn egress_proxy_allowlist_matching() {
        let entries = parse_allowlist(&[
            "api.anthropic.com:443".to_string(),
            "*.anthropic.com:443".to_string(),
            "127.0.0.1:8080".to_string(),
        ])
        .unwrap();

        assert!(entries.iter().any(|e| e.matches("api.anthropic.com", 443)));
        // Case-insensitive host compare.
        assert!(entries.iter().any(|e| e.matches("API.Anthropic.COM", 443)));
        // Wildcard covers subdomains at any depth, but not the apex.
        assert!(entries.iter().any(|e| e.matches("x.anthropic.com", 443)));
        assert!(entries.iter().any(|e| e.matches("a.b.anthropic.com", 443)));
        assert!(!entries.iter().any(|e| e.matches("anthropic.com", 443)));
        assert!(!entries.iter().any(|e| e.matches("notanthropic.com", 443)));
        // Port must match.
        assert!(!entries.iter().any(|e| e.matches("api.anthropic.com", 8443)));
        // IP literal exact entry.
        assert!(entries.iter().any(|e| e.matches("127.0.0.1", 8080)));
        assert!(!entries.iter().any(|e| e.matches("127.0.0.1", 8081)));
    }

    #[test]
    fn egress_proxy_allowlist_defaults_port_443_and_rejects_bad_entries() {
        let entries = parse_allowlist(&["example.com".to_string()]).unwrap();
        assert!(entries.iter().any(|e| e.matches("example.com", 443)));
        assert!(!entries.iter().any(|e| e.matches("example.com", 80)));

        for bad in [
            "",
            ":443",
            "example.com:nope",
            "example.com:0",
            "ex ample.com:443",
            // An entry no CONNECT host can ever equal is an error too.
            "exa\u{1}mple.com:443",
            "example..com:443",
            "a:b:443",
            "*.:443",
        ] {
            assert!(
                parse_allowlist(&[bad.to_string()]).is_err(),
                "bad allowlist entry must fail closed: {bad:?}"
            );
        }
    }

    // -- Live proxy over loopback --------------------------------------------

    /// Read one response head from `stream` (through the CRLF terminator).
    async fn read_response_head(stream: &mut TcpStream) -> String {
        let mut reader = BufReader::new(stream);
        let mut head = String::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            let done = line == "\r\n";
            head.push_str(&line);
            if done {
                return head;
            }
        }
    }

    #[tokio::test]
    async fn egress_proxy_tunnels_allowed_host() {
        // Loopback echo server as the CONNECT target.
        let echo = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let echo_addr = echo.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut socket, _) = echo.accept().await.unwrap();
            let mut buf = [0u8; 64];
            let n = socket.read(&mut buf).await.unwrap();
            socket.write_all(&buf[..n]).await.unwrap();
        });

        let dir = tempfile::tempdir().unwrap();
        let denial_file = dir.path().join("denials.jsonl");
        let proxy =
            EgressProxy::start(vec![format!("127.0.0.1:{}", echo_addr.port())], denial_file)
                .await
                .unwrap();

        let mut client = TcpStream::connect(proxy.addr()).await.unwrap();
        client
            .write_all(
                format!("CONNECT 127.0.0.1:{} HTTP/1.1\r\n\r\n", echo_addr.port()).as_bytes(),
            )
            .await
            .unwrap();
        let (read_half, mut write_half) = client.into_split();
        let mut head_reader = BufReader::new(read_half);
        let mut status = String::new();
        head_reader.read_line(&mut status).await.unwrap();
        assert!(
            status.starts_with("HTTP/1.1 200"),
            "allowed CONNECT gets a 200: {status}"
        );
        // Drain the rest of the response head.
        loop {
            let mut line = String::new();
            head_reader.read_line(&mut line).await.unwrap();
            if line == "\r\n" {
                break;
            }
        }
        write_half.write_all(b"ping-through-proxy").await.unwrap();
        let mut buf = vec![0u8; b"ping-through-proxy".len()];
        head_reader.read_exact(&mut buf).await.unwrap();
        assert_eq!(buf, b"ping-through-proxy", "bytes tunnel both ways");

        let denials = proxy.shutdown().await;
        assert!(denials.is_empty(), "an allowed CONNECT records no denial");
    }

    #[tokio::test]
    async fn egress_proxy_denied_connect_gets_403_and_fsynced_record() {
        let dir = tempfile::tempdir().unwrap();
        let denial_file = dir.path().join("denials.jsonl");
        let proxy =
            EgressProxy::start(vec!["allowed.example:443".to_string()], denial_file.clone())
                .await
                .unwrap();

        // Denied host: 403, and the denial lands in the JSONL with ts+host+port.
        let mut client = TcpStream::connect(proxy.addr()).await.unwrap();
        client
            .write_all(b"CONNECT denied.example:443 HTTP/1.1\r\n\r\n")
            .await
            .unwrap();
        let head = read_response_head(&mut client).await;
        assert!(head.starts_with("HTTP/1.1 403"), "denied CONNECT: {head}");

        // A second denied CONNECT to a different host appends a second line.
        let mut client = TcpStream::connect(proxy.addr()).await.unwrap();
        client
            .write_all(b"CONNECT other.example:8443 HTTP/1.1\r\n\r\n")
            .await
            .unwrap();
        let head = read_response_head(&mut client).await;
        assert!(head.starts_with("HTTP/1.1 403"), "denied CONNECT: {head}");

        let denials = proxy.shutdown().await;
        assert_eq!(
            denials,
            vec![
                EgressDenial {
                    host: "denied.example".to_string(),
                    port: 443
                },
                EgressDenial {
                    host: "other.example".to_string(),
                    port: 8443
                },
            ]
        );

        // The fsynced JSONL carries the same records plus a timestamp.
        let content = std::fs::read_to_string(&denial_file).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 2, "one JSONL line per denial: {content}");
        for (line, denial) in lines.iter().zip(denials.iter()) {
            let record: serde_json::Value = serde_json::from_str(line).unwrap();
            assert_eq!(record["host"], denial.host);
            assert_eq!(record["port"], denial.port);
            assert!(record["ts"].is_string(), "record carries ts: {line}");
        }
    }

    #[tokio::test]
    async fn egress_proxy_authenticated_listener_rejects_forgery_without_denial_record() {
        let dir = tempfile::tempdir().unwrap();
        let denial_file = dir.path().join("denials.jsonl");
        let proxy = EgressProxy::start_authenticated_bound(
            SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            vec!["allowed.example:443".to_string()],
            denial_file.clone(),
            "run-secret".to_string(),
        )
        .await
        .unwrap();

        let mut unauthenticated = TcpStream::connect(proxy.addr()).await.unwrap();
        unauthenticated
            .write_all(b"CONNECT forged.example:443 HTTP/1.1\r\n\r\n")
            .await
            .unwrap();
        let response = read_response_head(&mut unauthenticated).await;
        assert!(
            response.starts_with("HTTP/1.1 407"),
            "missing relay credential must be rejected: {response}"
        );

        let mut authenticated = TcpStream::connect(proxy.addr()).await.unwrap();
        authenticated
            .write_all(
                b"CONNECT denied.example:443 HTTP/1.1\r\nProxy-Authorization: Bearer run-secret\r\n\r\n",
            )
            .await
            .unwrap();
        let response = read_response_head(&mut authenticated).await;
        assert!(
            response.starts_with("HTTP/1.1 403"),
            "authenticated disallowed host reaches policy: {response}"
        );

        let denials = proxy.shutdown().await;
        assert_eq!(
            denials,
            vec![EgressDenial {
                host: "denied.example".to_string(),
                port: 443,
            }],
            "the unauthenticated forged host must not become a grant signal"
        );
        let content = std::fs::read_to_string(denial_file).unwrap();
        assert_eq!(content.lines().count(), 1);
        assert!(!content.contains("forged.example"));
    }

    #[tokio::test]
    async fn egress_proxy_malformed_connect_gets_400_and_no_record() {
        let dir = tempfile::tempdir().unwrap();
        let denial_file = dir.path().join("denials.jsonl");
        let proxy =
            EgressProxy::start(vec!["allowed.example:443".to_string()], denial_file.clone())
                .await
                .unwrap();

        let mut client = TcpStream::connect(proxy.addr()).await.unwrap();
        client
            .write_all(b"GET http://example.com/ HTTP/1.1\r\n\r\n")
            .await
            .unwrap();
        let head = read_response_head(&mut client).await;
        assert!(
            head.starts_with("HTTP/1.1 400"),
            "malformed request: {head}"
        );

        let denials = proxy.shutdown().await;
        assert!(
            denials.is_empty(),
            "a malformed request is not a policy denial"
        );
        assert_eq!(
            std::fs::read_to_string(&denial_file).unwrap(),
            "",
            "no denial record for a malformed request"
        );
    }

    #[tokio::test]
    async fn egress_proxy_allowed_but_unreachable_gets_502_and_no_record() {
        // A closed loopback port that is ON the allowlist.
        let closed = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let closed_port = closed.local_addr().unwrap().port();
        drop(closed);

        let dir = tempfile::tempdir().unwrap();
        let denial_file = dir.path().join("denials.jsonl");
        let proxy = EgressProxy::start(
            vec![format!("127.0.0.1:{closed_port}")],
            denial_file.clone(),
        )
        .await
        .unwrap();

        let mut client = TcpStream::connect(proxy.addr()).await.unwrap();
        client
            .write_all(format!("CONNECT 127.0.0.1:{closed_port} HTTP/1.1\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let head = read_response_head(&mut client).await;
        assert!(
            head.starts_with("HTTP/1.1 502"),
            "unreachable target: {head}"
        );

        let denials = proxy.shutdown().await;
        assert!(
            denials.is_empty(),
            "an allowed-but-unreachable target is not a policy denial"
        );
        assert_eq!(std::fs::read_to_string(&denial_file).unwrap(), "");
    }

    #[tokio::test]
    async fn egress_proxy_bind_conflict_fails_closed() {
        // Occupy a loopback port; starting the proxy on it must error (the
        // runner turns this into a refused run, never an unenforced session).
        let blocker = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let occupied = blocker.local_addr().unwrap();

        let dir = tempfile::tempdir().unwrap();
        let err = EgressProxy::start_bound(
            occupied,
            vec!["example.com:443".to_string()],
            dir.path().join("denials.jsonl"),
        )
        .await
        .expect_err("a bind conflict must fail closed");
        assert!(
            err.to_string().contains("failed to bind"),
            "bind failure is named: {err}"
        );
    }

    #[tokio::test]
    async fn egress_proxy_header_lines_share_one_deadline() {
        use std::time::Duration;
        let dir = tempfile::tempdir().unwrap();
        let proxy = EgressProxy::start(vec![], dir.path().join("audit"))
            .await
            .unwrap();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (stream, _) = listener.accept().await.unwrap();
        let writer = tokio::spawn(async move {
            for _ in 0..20 {
                if client.write_all(b"X-Test: ok\r\n").await.is_err() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        });
        let result =
            handle_connection_inner(stream, &[], &proxy.sink, None, Duration::from_millis(100))
                .await;
        writer.abort();
        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
        assert!(proxy.shutdown().await.is_empty());
    }

    #[tokio::test]
    async fn egress_proxy_bounds_live_tunnels_and_denial_audit() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("denials.jsonl");
        let proxy = EgressProxy::start(vec![], file.clone()).await.unwrap();
        let mut held = Vec::new();
        for _ in 0..MAX_TUNNELS {
            held.push(TcpStream::connect(proxy.addr()).await.unwrap());
        }
        let mut extra = TcpStream::connect(proxy.addr()).await.unwrap();
        let closed = tokio::time::timeout(std::time::Duration::from_secs(3), extra.read_u8())
            .await
            .unwrap();
        assert!(closed.is_err());
        assert_eq!(proxy.conn_tasks.lock().unwrap().len(), MAX_TUNNELS);
        drop(held);
        for _ in 0..MAX_DENIALS + 3 {
            proxy.sink.record("denied.example", 443).await.unwrap();
        }
        let (records, omitted) = proxy.shutdown_with_counts().await;
        assert_eq!(records.len(), MAX_DENIALS);
        assert_eq!(omitted, 3);
        assert_eq!(
            std::fs::read_to_string(file).unwrap().lines().count(),
            MAX_DENIALS
        );
    }

    // -- Runner seam ---------------------------------------------------------

    #[tokio::test]
    async fn egress_proxy_maybe_start_wires_env_for_seatbelt_fs_net() {
        let dir = tempfile::tempdir().unwrap();
        let paths = temp_paths(&dir);
        let mut spec = fs_net_spec(SandboxBackend::Seatbelt, vec![], dir.path());

        let proxy = maybe_start_for_session(&mut spec, &paths)
            .await
            .unwrap()
            .expect("seatbelt fs+net spawns a proxy");
        assert_eq!(
            spec.sandbox.as_ref().unwrap().seatbelt_proxy_port,
            Some(proxy.port())
        );
        let expected = format!("http://127.0.0.1:{}", proxy.port());
        assert_eq!(
            spec.env.get(HTTPS_PROXY_ENV).map(String::as_str),
            Some(expected.as_str())
        );
        assert_eq!(
            spec.env.get(HTTP_PROXY_ENV).map(String::as_str),
            Some(expected.as_str())
        );
        assert_eq!(
            spec.env.get(NO_PROXY_ENV).map(String::as_str),
            Some(NO_PROXY_VALUE)
        );
        assert!(proxy.shutdown().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn egress_proxy_maybe_start_skips_non_proxy_backends() {
        let dir = tempfile::tempdir().unwrap();
        let paths = temp_paths(&dir);

        // No sandbox at all.
        let mut spec = fs_net_spec(SandboxBackend::Seatbelt, vec![], dir.path());
        spec.sandbox = None;
        assert!(maybe_start_for_session(&mut spec, &paths)
            .await
            .unwrap()
            .is_none());
        assert!(spec.env.is_empty());

        // fs (not fs+net): no proxy.
        let mut spec = fs_net_spec(SandboxBackend::Seatbelt, vec![], dir.path());
        spec.sandbox.as_mut().unwrap().inputs.enforce = SandboxEnforce::Fs;
        assert!(maybe_start_for_session(&mut spec, &paths)
            .await
            .unwrap()
            .is_none());
        assert!(spec.env.is_empty());

        // Bubblewrap fs+net: netns cannot reach a host proxy (v1 out of scope).
        let mut spec = fs_net_spec(SandboxBackend::Bubblewrap, vec![], dir.path());
        assert!(maybe_start_for_session(&mut spec, &paths)
            .await
            .unwrap()
            .is_none());
        assert!(spec.env.is_empty());

        // Container fs+net with an EMPTY egress list keeps --network none.
        let mut spec = fs_net_spec(SandboxBackend::Container, vec![], dir.path());
        assert!(maybe_start_for_session(&mut spec, &paths)
            .await
            .unwrap()
            .is_none());
        assert!(spec.env.is_empty());
    }

    #[tokio::test]
    async fn egress_proxy_maybe_start_failure_is_fail_closed_and_sets_no_env() {
        let dir = tempfile::tempdir().unwrap();
        let paths = temp_paths(&dir);
        let mut spec = fs_net_spec(SandboxBackend::Seatbelt, vec![], dir.path());

        let err = maybe_start_for_session_with(&mut spec, &paths, |_allowlist, _denial_file| {
            Box::pin(async move { Err(EngineError::Backend("injected start failure".to_string())) })
        })
        .await
        .expect_err("a proxy start failure must error the run");
        let message = err.to_string();
        assert!(
            message.contains("refusing to run without enforcement"),
            "{message}"
        );
        assert!(message.contains("injected start failure"), "{message}");
        assert!(
            !spec.env.contains_key(HTTPS_PROXY_ENV),
            "a failed start must not leave proxy env behind"
        );
    }

    #[test]
    fn hostname_approval_is_limited_to_public_resolutions() {
        let domain = AllowEntry::parse("api.example.com:443").unwrap();
        for addr in [
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "100.64.0.1",
            "100.127.255.254",
            "0.1.2.3",
            "224.0.0.1",
            "255.255.255.255",
            "192.0.2.3",
            "198.18.0.1",
            "::ffff:10.0.0.1",
            "::10.0.0.1",
            "64:ff9b::a00:1",
            "fc00::1",
            "fd00::1",
            "fec0::1",
            "ff02::1",
            "2001:db8::1",
            "2002:a00:1::1",
        ] {
            assert!(
                !is_resolved_ip_allowed_for_entries(addr.parse().unwrap(), &[&domain]),
                "{addr}"
            );
        }
        for addr in ["8.8.8.8", "::ffff:8.8.8.8", "2606:4700:4700::1111"] {
            assert!(
                is_resolved_ip_allowed_for_entries(addr.parse().unwrap(), &[&domain]),
                "{addr}"
            );
        }
        let private = AllowEntry::parse("10.0.0.1:443").unwrap();
        assert!(is_resolved_ip_allowed_for_entries(
            "::ffff:10.0.0.1".parse().unwrap(),
            &[&private]
        ));
    }

    #[test]
    fn egress_proxy_resolved_ip_filter_rejects_loopback_and_link_local_unless_explicit() {
        let wildcard_local = AllowEntry::parse("*.localhost:8080").unwrap();
        let exact_sub = AllowEntry::parse("rebind.localhost:8080").unwrap();
        let exact_localhost = AllowEntry::parse("localhost:8080").unwrap();
        let exact_loopback_ip = AllowEntry::parse("127.0.0.1:8080").unwrap();
        let exact_imds_ip = AllowEntry::parse("169.254.169.254:80").unwrap();
        let domain_entry = AllowEntry::parse("api.example.com:80").unwrap();

        let loopback_v4: std::net::IpAddr = "127.0.0.1".parse().unwrap();
        let mapped_loopback_v6: std::net::IpAddr = "::ffff:127.0.0.1".parse().unwrap();
        let imds_v4: std::net::IpAddr = "169.254.169.254".parse().unwrap();
        let link_local_v6: std::net::IpAddr = "fe80::1".parse().unwrap();
        let unspec_v4: std::net::IpAddr = "0.0.0.0".parse().unwrap();

        assert!(
            !is_resolved_ip_allowed_for_entries(loopback_v4, &[&wildcard_local, &exact_sub]),
            "non-localhost domain or wildcard must not resolve to loopback"
        );
        assert!(
            !is_resolved_ip_allowed_for_entries(mapped_loopback_v6, &[&wildcard_local, &exact_sub]),
            "IPv4-mapped IPv6 loopback must also be rejected"
        );
        assert!(
            is_resolved_ip_allowed_for_entries(loopback_v4, &[&exact_localhost]),
            "exact localhost entry authorizes loopback"
        );
        assert!(
            is_resolved_ip_allowed_for_entries(loopback_v4, &[&exact_loopback_ip]),
            "exact 127.0.0.1 entry authorizes 127.0.0.1"
        );
        assert!(
            !is_resolved_ip_allowed_for_entries(imds_v4, &[&domain_entry]),
            "domain resolving to link-local IMDS must be rejected"
        );
        assert!(
            is_resolved_ip_allowed_for_entries(imds_v4, &[&exact_imds_ip]),
            "explicit link-local IP literal is allowed"
        );
        assert!(!is_resolved_ip_allowed_for_entries(
            link_local_v6,
            &[&domain_entry]
        ));
        assert!(!is_resolved_ip_allowed_for_entries(
            unspec_v4,
            &[&domain_entry]
        ));
    }

    #[tokio::test]
    async fn egress_proxy_rejects_hostname_resolving_to_loopback_or_link_local_unless_explicit() {
        let echo = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let echo_port = echo.local_addr().unwrap().port();

        // Live proxy proof: `rebind.localhost:<port>` matches `*.localhost:<port>`
        // in the allowlist, resolves to 127.0.0.1, and is rejected with 403 +
        // denial record because neither `localhost` nor `127.0.0.1` was
        // explicitly allowlisted.
        let dir = tempfile::tempdir().unwrap();
        let denial_file = dir.path().join("denials.jsonl");
        let proxy = EgressProxy::start(
            vec![format!("*.localhost:{echo_port}")],
            denial_file.clone(),
        )
        .await
        .unwrap();

        let mut client = TcpStream::connect(proxy.addr()).await.unwrap();
        client
            .write_all(format!("CONNECT rebind.localhost:{echo_port} HTTP/1.1\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let head = read_response_head(&mut client).await;
        assert!(
            head.starts_with("HTTP/1.1 403"),
            "domain resolving to loopback without explicit localhost/127.0.0.1 allowlist must get 403: {head}"
        );
        let denials = proxy.shutdown().await;
        assert_eq!(
            denials,
            vec![EgressDenial {
                host: "rebind.localhost".to_string(),
                port: echo_port,
            }]
        );
    }
}
