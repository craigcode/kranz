//! External trigger core (design D-F, ticket `trigger-ci-pr-fix-mission`):
//! parse an authenticated GitHub webhook into a ticket-draft decision, dedupe
//! by trigger identity, and write the provenance-carrying ticket.
//!
//! D-F's rule is that external triggers create AUDITED work, never prompt
//! loops. Everything this module produces enters the normal ticket pipeline —
//! draft → plan approval → queue → `kranz work` — so spend gates and plan
//! approval stay exactly where they are. The module performs no git
//! operations at all: its only action set is [`TRIGGER_ACTIONS`] (draft, or
//! draft+queue when the operator enabled `hooks.autoQueue` and the comment
//! carried the queue label), and a
//! regression test scans this file to keep it free of any git-mutation path.
//!
//! The webhook HTTP surface lives in `kranz-server` (`POST
//! /api/hooks/github`); this module is the pure, surface-agnostic core so any
//! surface can drive the same decisions.

use crate::error::{EngineError, Result};
use crate::ticket::Ticket;
use crate::{config, paths, scrub};
use serde::Deserialize;
use serde_json::Value;
use std::fmt;
use std::io::ErrorKind;
use std::path::Path;

// ---------------------------------------------------------------------------
// Configuration (`hooks` key of the layered config files)
// ---------------------------------------------------------------------------

/// Default comment label that drafts a fix ticket.
pub const DEFAULT_FIX_LABEL: &str = "kranz:fix";
/// Default comment label that additionally asks for the drafted plan to be
/// queued. Honoured only when the operator set `hooks.autoQueue` in the global
/// config: a queued draft is a plan nobody reviewed locally.
pub const DEFAULT_QUEUE_LABEL: &str = "kranz:fix-and-queue";

/// Webhook trigger configuration — the `hooks` key of `.kranz/config.json`
/// (additive; absent ⇒ the route refuses closed, never open-accepts).
///
/// Loaded separately from [`crate::types::MissionConfig`] on purpose: the
/// secret must never ride into a `mission.created` event's serialized config
/// or any other log, so this type has NO `Serialize` impl and a redacting
/// `Debug`. `Debug`/`tracing` output shows `[REDACTED]` for the secret.
#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HooksConfig {
    /// Per-repo HMAC secret for `X-Hub-Signature-256` verification.
    pub secret: Option<String>,
    /// Comment label that drafts a fix ticket (default `kranz:fix`).
    pub fix_label: String,
    /// Comment label that additionally pre-consents to queueing the drafted
    /// plan (default `kranz:fix-and-queue`).
    pub queue_label: String,
    /// GitHub logins allowed to request work through PR comments. Empty
    /// disables comment triggers; a valid webhook signature authenticates
    /// GitHub, not the commenter's authority to spend or approve work.
    pub allow_users: Vec<String>,
    /// Whether the queue label may queue a drafted plan with no local review.
    /// Default `false`, and read from the global (operator) layer ONLY: a
    /// repository file must not be able to turn a remote comment into an
    /// unreviewed queued mission.
    pub auto_queue: bool,
    /// How many CI-failure tickets may be drafted per rolling hour. Each one
    /// starts a paid planner session, and the trigger is a failing workflow
    /// run on `main` or a mission branch, which anything that can push a
    /// branch can produce in bulk. `0` turns CI-failure drafting off. A
    /// repository's own config may lower this, never raise it.
    pub ci_drafts_per_hour: u32,
}

/// Default for [`HooksConfig::ci_drafts_per_hour`].
pub const DEFAULT_CI_DRAFTS_PER_HOUR: u32 = 3;

impl Default for HooksConfig {
    fn default() -> Self {
        HooksConfig {
            secret: None,
            fix_label: DEFAULT_FIX_LABEL.to_string(),
            queue_label: DEFAULT_QUEUE_LABEL.to_string(),
            allow_users: Vec::new(),
            auto_queue: false,
            ci_drafts_per_hour: DEFAULT_CI_DRAFTS_PER_HOUR,
        }
    }
}

impl fmt::Debug for HooksConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HooksConfig")
            .field("secret", &self.secret.as_ref().map(|_| "[REDACTED]"))
            .field("fix_label", &self.fix_label)
            .field("queue_label", &self.queue_label)
            .field("allow_users", &self.allow_users)
            .field("auto_queue", &self.auto_queue)
            .field("ci_drafts_per_hour", &self.ci_drafts_per_hour)
            .finish()
    }
}

/// GitHub verification and consent settings come from the global operator
/// file. A canonical repository path in hooksByRepository overrides global
/// defaults. Projects may only reduce their CI drafting budget.
pub fn load_hooks(repo_root: &Path) -> Result<HooksConfig> {
    let mut layers: Vec<(std::path::PathBuf, bool)> = Vec::new();
    if let Some(global) = paths::global_config() {
        layers.push((global, false));
    }
    layers.push((paths::project_config(repo_root), true));

    let mut merged = serde_json::json!({});
    for (path, project_layer) in layers {
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => {
                return Err(EngineError::Config(format!(
                    "cannot read config file {}: {e}",
                    path.display()
                )))
            }
        };
        let value: Value = serde_json::from_str(&text).map_err(|e| {
            EngineError::Config(format!(
                "invalid JSON in config file {}: {e}",
                path.display()
            ))
        })?;
        if project_layer {
            config::check_project_layer_keys(&value, &serde_json::json!({}), &path)?;
        }
        if let Some(hooks) = value.get("hooks") {
            if !hooks.is_object() {
                return Err(EngineError::Config("hooks must be an object".into()));
            }
            if project_layer {
                let ceiling = merged
                    .get("ciDraftsPerHour")
                    .and_then(Value::as_u64)
                    .unwrap_or(u64::from(DEFAULT_CI_DRAFTS_PER_HOUR));
                if let Some(asked) = hooks.get("ciDraftsPerHour") {
                    if asked.as_u64().is_none_or(|asked| asked > ceiling) {
                        return Err(EngineError::Config(format!(
                            "{}: the project config layer may lower \"hooks.ciDraftsPerHour\" \
                             (currently {ceiling}) but not raise it — each CI-failure draft \
                             spends on a planner session. Raise it in the global layer \
                             (~/.kranz/config.json).",
                            path.display()
                        )));
                    }
                }
            }
            config::deep_merge(&mut merged, hooks);
        }
        if !project_layer {
            if let Some(entries) = value.get("hooksByRepository") {
                let entries = entries.as_object().ok_or_else(|| {
                    EngineError::Config("hooksByRepository must be an object".into())
                })?;
                let root = repo_root.canonicalize()?;
                let key = root.to_str().ok_or_else(|| {
                    EngineError::Config("hook repository path must be UTF-8".into())
                })?;
                if let Some(repo) = entries.get(key) {
                    if !repo.is_object() {
                        return Err(EngineError::Config(
                            "repository hooks must be an object".into(),
                        ));
                    }
                    config::deep_merge(&mut merged, repo);
                }
            }
        }
    }

    let cfg: HooksConfig = serde_json::from_value(merged)
        .map_err(|_| EngineError::Config("hooks configuration does not deserialize".into()))?;
    if cfg.fix_label.trim().is_empty()
        || cfg.queue_label.trim().is_empty()
        || cfg.secret.as_deref().is_some_and(|s| s.trim().is_empty())
    {
        return Err(EngineError::Config(
            "hook labels and configured secret must be nonblank".into(),
        ));
    }
    Ok(cfg)
}

// ---------------------------------------------------------------------------
// Signature verification (HMAC-SHA256, RFC 2104)
// ---------------------------------------------------------------------------

/// Hex-encoded HMAC-SHA256 (RFC 2104) of `message` under `key`. Implemented
/// over the workspace's existing `sha2` dependency — no crypto crate is
/// added. Tested against the RFC 4231 vectors.
pub fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    const BLOCK: usize = 64; // SHA-256 block size

    let mut key_block = [0u8; BLOCK];
    if key.len() > BLOCK {
        let hashed = Sha256::digest(key);
        key_block[..hashed.len()].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut inner = Sha256::new();
    for byte in key_block {
        inner.update([byte ^ 0x36]);
    }
    inner.update(message);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    for byte in key_block {
        outer.update([byte ^ 0x5c]);
    }
    outer.update(inner_hash);
    let digest = outer.finalize();

    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

/// Verify a GitHub `X-Hub-Signature-256` header value (`sha256=<hex>`)
/// against the raw request body. Constant-time on the digest bytes, and the
/// secret is never logged. A missing or malformed header never verifies.
pub fn verify_signature(secret: &str, body: &[u8], header: Option<&str>) -> bool {
    use subtle::ConstantTimeEq;
    let Some(presented) = header.and_then(|value| value.strip_prefix("sha256=")) else {
        return false;
    };
    let expected = hmac_sha256_hex(secret.as_bytes(), body);
    expected.as_bytes().ct_eq(presented.as_bytes()).into()
}

// ---------------------------------------------------------------------------
// Trigger parsing (the allowlist + payload rules)
// ---------------------------------------------------------------------------

/// `X-GitHub-Event` values the hook route acts on. Everything else is
/// 202-ignored with a decision log line.
pub const ACCEPTED_EVENTS: [&str; 3] = [
    "workflow_run",
    "pull_request_review_comment",
    "issue_comment",
];

/// The only actions a trigger may drive (D-F: draft, or draft+queue on
/// recorded pre-consent). There is deliberately no run/land action: a
/// trigger ticket reaches execution only through the existing approval path.
/// A regression test pins this set.
pub const TRIGGER_ACTIONS: [&str; 2] = ["draft", "queue"];

/// Mission branch prefix — a CI failure on one of these is kranz's own work.
const MISSION_BRANCH_PREFIX: &str = "kranz/mission-";

/// Which external trigger opened the ticket (the `trigger:` frontmatter
/// provenance field).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKind {
    /// `workflow_run` with `conclusion: failure`.
    CiFailure,
    /// A PR comment carrying the configured trigger label.
    PrComment,
}

impl TriggerKind {
    /// The `trigger:` frontmatter value.
    pub fn as_str(self) -> &'static str {
        match self {
            TriggerKind::CiFailure => "ci-failure",
            TriggerKind::PrComment => "pr-comment",
        }
    }
}

/// The consent state recorded into the ticket body (D-F: never bypassed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Consent {
    /// Draft only: a human runs the normal draft → approve → queue path.
    DraftOnly,
    /// The trigger comment carried the queue label and the operator enabled
    /// `hooks.autoQueue`: the drafted plan is committed and queued with no
    /// local review. The operator's standing opt-in is the only human step.
    PreConsentedQueue,
    /// The trigger comment carried the queue label but `hooks.autoQueue` is
    /// off: the draft parks for review exactly like [`Consent::DraftOnly`].
    QueueNotEnabled,
}

impl Consent {
    /// Whether the draft may enqueue on an approved plan — the `then_enqueue`
    /// flag of the existing draft pipeline.
    pub fn then_enqueue(self) -> bool {
        matches!(self, Consent::PreConsentedQueue)
    }

    /// The consent label written into the ticket's provenance block.
    pub fn as_str(self) -> &'static str {
        match self {
            Consent::DraftOnly => "draft-only",
            Consent::PreConsentedQueue => "fix-and-queue",
            Consent::QueueNotEnabled => "fix-and-queue-not-enabled",
        }
    }
}

/// One accepted trigger, normalized out of the webhook payload. Every field
/// that lands in the ticket is already bounded and scrubbed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    pub kind: TriggerKind,
    /// Dedup identity: the workflow run id or the PR number.
    pub dedup_id: String,
    pub title: String,
    /// Trigger source url (workflow run / comment permalink).
    pub source_url: String,
    pub actor: String,
    /// Bounded, scrubbed failure/comment excerpt for the ticket body.
    pub excerpt: String,
    pub consent: Consent,
}

/// Cap on the raw text pulled from a payload BEFORE scrubbing, so scrub work
/// is bounded; the ticket excerpt is then capped to [`MAX_EXCERPT_CHARS`].
const MAX_RAW_CHARS: usize = 8 * 1024;
/// Cap on the excerpt written into the ticket body.
const MAX_EXCERPT_CHARS: usize = 1000;
/// Cap on a one-line field (title, actor).
const MAX_LINE_CHARS: usize = 100;

/// Bound + scrub free text from a payload: the raw text is cut to
/// [`MAX_RAW_CHARS`] first (bounding scrub work while keeping a redaction
/// pass over everything that could survive), scrubbed, then cut to `max`.
fn bound_scrubbed(raw: &str, max: usize) -> String {
    let bounded = scrub::truncate_chars(raw, MAX_RAW_CHARS);
    let scrubbed = scrub::scrub(&bounded);
    scrub::truncate_chars(scrubbed.trim(), max)
}

/// One-line version of [`bound_scrubbed`] for titles and logins.
fn bound_line(raw: &str) -> String {
    let one_line = raw.replace(['\n', '\r'], " ");
    bound_scrubbed(&one_line, MAX_LINE_CHARS)
}

/// Parse a webhook payload into a [`Trigger`], or `None` when the event does
/// not match a trigger rule (the caller 202-ignores it with a decision log).
/// `event` is the `X-GitHub-Event` header value; anything outside
/// [`ACCEPTED_EVENTS`] is `None` here too, keeping the allowlist meaningful
/// at the core as well as at the route.
pub fn parse_trigger(event: &str, payload: &Value, cfg: &HooksConfig) -> Option<Trigger> {
    match event {
        "workflow_run" => parse_workflow_run(payload),
        "pull_request_review_comment" | "issue_comment" => parse_comment(event, payload, cfg),
        _ => None,
    }
}

/// `workflow_run`: only `action: completed` with `conclusion: failure` on the
/// repository's default branch or a mission branch.
fn parse_workflow_run(payload: &Value) -> Option<Trigger> {
    if payload.get("action")?.as_str()? != "completed" {
        return None;
    }
    let run = payload.get("workflow_run")?;
    if run.get("conclusion")?.as_str()? != "failure" {
        return None;
    }
    // A fork can name its branch `main` or `kranz/mission-*` too. The
    // workflow's source repository must be the repository receiving the
    // webhook before a branch name can authorize an automatic draft.
    let repository = payload.pointer("/repository/full_name")?.as_str()?;
    let head_repository = run.pointer("/head_repository/full_name")?.as_str()?;
    if repository.is_empty() || !repository.eq_ignore_ascii_case(head_repository) {
        return None;
    }
    let head_branch = run.get("head_branch")?.as_str()?;
    let default_branch = payload
        .pointer("/repository/default_branch")
        .and_then(Value::as_str)
        .unwrap_or("");
    let on_default = !default_branch.is_empty() && head_branch == default_branch;
    if !on_default && !head_branch.starts_with(MISSION_BRANCH_PREFIX) {
        return None;
    }

    let run_id = run.get("id")?.as_u64()?.to_string();
    let workflow = run.get("name").and_then(Value::as_str).unwrap_or("CI");
    let url = run
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let actor = run
        .pointer("/actor/login")
        .and_then(Value::as_str)
        .or_else(|| payload.pointer("/sender/login").and_then(Value::as_str))
        .unwrap_or("unknown");
    let head_sha = run
        .get("head_sha")
        .and_then(Value::as_str)
        .map(|sha| sha.chars().take(12).collect::<String>())
        .unwrap_or_default();
    let excerpt = format!(
        "workflow: {}\nbranch: {}\nhead_sha: {}\nconclusion: failure\nrun id: {}",
        bound_line(workflow),
        bound_line(head_branch),
        head_sha,
        run_id,
    );

    Some(Trigger {
        kind: TriggerKind::CiFailure,
        dedup_id: run_id.clone(),
        title: bound_line(&format!(
            "CI failure: {workflow} on {head_branch} (run {run_id})"
        )),
        source_url: url,
        actor: bound_line(actor),
        excerpt,
        consent: Consent::DraftOnly,
    })
}

/// `issue_comment` / `pull_request_review_comment`: only `action: created`
/// where the comment body carries the configured fix (or queue) label and
/// the target is a pull request. The queue label is checked FIRST: its
/// default (`kranz:fix-and-queue`) starts with the fix label, so checking
/// the fix label first would misread pre-consent as draft-only.
fn parse_comment(event: &str, payload: &Value, cfg: &HooksConfig) -> Option<Trigger> {
    if payload.get("action")?.as_str()? != "created" {
        return None;
    }
    let actor = payload.pointer("/comment/user/login")?.as_str()?;
    if actor.is_empty()
        || !cfg
            .allow_users
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(actor))
    {
        return None;
    }
    let body = payload.pointer("/comment/body")?.as_str()?;
    if cfg.queue_label.trim().is_empty() || cfg.fix_label.trim().is_empty() {
        return None;
    }
    // Only the commenter's own words trigger. Quoting a comment or citing a
    // label inside code/HTML blocks is not a request.
    let authored = authored_comment_text(body);
    let consent = if authored_contains_trigger(&authored, &cfg.queue_label) {
        if cfg.auto_queue {
            Consent::PreConsentedQueue
        } else {
            Consent::QueueNotEnabled
        }
    } else if authored_contains_trigger(&authored, &cfg.fix_label) {
        Consent::DraftOnly
    } else {
        return None;
    };

    let pr_number = match event {
        // A review comment is always on a PR.
        "pull_request_review_comment" => payload.pointer("/pull_request/number")?.as_u64()?,
        // An issue comment only triggers when the issue IS a pull request.
        _ => {
            payload.pointer("/issue/pull_request")?;
            payload.pointer("/issue/number")?.as_u64()?
        }
    };

    let url = payload
        .pointer("/comment/html_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Some(Trigger {
        kind: TriggerKind::PrComment,
        dedup_id: pr_number.to_string(),
        title: bound_line(&format!("PR #{pr_number} fix requested by {actor}")),
        source_url: url,
        actor: bound_line(actor),
        excerpt: bound_scrubbed(body, MAX_EXCERPT_CHARS),
        consent,
    })
}

// ---------------------------------------------------------------------------
// Repository identity (no cross-repo triggers)
// ---------------------------------------------------------------------------

/// The `repository.full_name` (`owner/repo`) a GitHub webhook payload claims.
pub fn repo_full_name_from_payload(payload: &Value) -> Option<String> {
    payload
        .pointer("/repository/full_name")
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// Derive `owner/repo` from a GitHub remote URL (`git@github.com:o/r.git`,
/// `ssh://git@github.com/o/r.git`, `https://github.com/o/r[.git]`). Any other
/// host or shape is `None` — the caller refuses closed when it cannot
/// establish the served repository's identity.
pub fn github_full_name_from_remote(url: &str) -> Option<String> {
    let path = if let Some(scp) = url.strip_prefix("git@github.com:") {
        scp
    } else {
        url.strip_prefix("https://github.com/")
            .or_else(|| url.strip_prefix("ssh://git@github.com/"))?
    };
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut parts = path.split('/');
    let (owner, repo) = (parts.next()?, parts.next()?);
    if parts.next().is_some() || owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some(format!("{owner}/{repo}"))
}

// ---------------------------------------------------------------------------
// Ticket drafting (dedup + provenance)
// ---------------------------------------------------------------------------

/// Outcome of drafting a trigger ticket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerDraft {
    /// The ticket was written (state New, ready for the draft pipeline).
    Drafted { slug: String },
    /// A ticket for this trigger already exists — a second event for the
    /// same workflow run / PR is a no-op, never a duplicate ticket.
    Duplicate { slug: String },
}

/// Strip HTML comments (`<!-- ... -->`) and inert quoted/code HTML containers
/// (`<pre>`, `<code>`, `<blockquote>`) fail-closed (an unclosed tag drops the
/// remainder of the body).
fn strip_html_inert_blocks(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let lower = input.to_ascii_lowercase();
    let mut i = 0usize;
    while i < bytes.len() {
        if lower[i..].starts_with("<!--") {
            match lower[i + 4..].find("-->") {
                Some(rel) => {
                    i += 4 + rel + 3;
                    out.push(' ');
                    continue;
                }
                None => break,
            }
        }
        let mut matched_tag = None;
        for tag in ["pre", "code", "blockquote"] {
            let prefix = format!("<{tag}");
            if lower[i..].starts_with(&prefix) {
                let after = lower.as_bytes().get(i + prefix.len()).copied();
                if matches!(after, Some(b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'/')) {
                    matched_tag = Some(tag);
                    break;
                }
            }
        }
        if let Some(tag) = matched_tag {
            let close_pat = format!("</{tag}");
            let open_pat = format!("<{tag}");
            let Some(open_end_rel) = lower[i..].find('>') else {
                break;
            };
            let self_closing = lower[i..i + open_end_rel].trim_end().ends_with('/');
            i += open_end_rel + 1;
            if self_closing {
                out.push(' ');
                continue;
            }
            let mut depth = 1usize;
            while i < lower.len() && depth > 0 {
                let next_open = lower[i..].find(&open_pat).and_then(|rel| {
                    let after = lower.as_bytes().get(i + rel + open_pat.len()).copied();
                    matches!(after, Some(b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'/')).then_some(rel)
                });
                let next_close = lower[i..].find(&close_pat).and_then(|rel| {
                    let after = lower.as_bytes().get(i + rel + close_pat.len()).copied();
                    matches!(after, Some(b'>' | b' ' | b'\t' | b'\n' | b'\r')).then_some(rel)
                });
                match (next_open, next_close) {
                    (Some(o), Some(c)) if o < c => {
                        let Some(end) = lower[i + o..].find('>') else {
                            i = lower.len();
                            break;
                        };
                        if !lower[i + o..i + o + end].trim_end().ends_with('/') {
                            depth += 1;
                        }
                        i += o + end + 1;
                    }
                    (_, Some(c)) => {
                        let Some(end) = lower[i + c..].find('>') else {
                            i = lower.len();
                            break;
                        };
                        depth -= 1;
                        i += c + end + 1;
                    }
                    (_, None) => {
                        i = lower.len();
                        break;
                    }
                }
            }
            out.push(' ');
            continue;
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Strip CommonMark inline backtick code spans (`` `code` ``, ```` ``code`` ````).
fn strip_inline_code_spans(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let mut ticks = 0usize;
            while i + ticks < bytes.len() && bytes[i + ticks] == b'`' {
                ticks += 1;
            }
            // Find an exact-length matching closing backtick run.
            let mut j = i + ticks;
            let mut closed = None;
            while j < bytes.len() {
                if bytes[j] == b'`' {
                    let mut run = 0usize;
                    while j + run < bytes.len() && bytes[j + run] == b'`' {
                        run += 1;
                    }
                    if run == ticks {
                        closed = Some(j + run);
                        break;
                    }
                    j += run;
                } else {
                    j += 1;
                }
            }
            if let Some(end) = closed {
                out.push(' ');
                i = end;
                continue;
            }
            out.push_str(&line[i..i + ticks]);
            i += ticks;
            continue;
        }
        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// A comment body without CommonMark blockquotes (`>`), fenced code blocks
/// (tracking fence char/length/3-space indent), 4-space/tab indented code
/// blocks, inline code spans, HTML comments, and `<pre>`/`<code>`/`<blockquote>`.
fn authored_comment_text(body: &str) -> String {
    let stripped_html = strip_html_inert_blocks(body);
    let mut open_fence: Option<(char, usize)> = None;
    let mut in_quote = false;
    let mut out = String::new();
    for line in stripped_html.lines() {
        let leading_spaces = line.chars().take_while(|&c| c == ' ').count();
        let trimmed = &line[leading_spaces..];
        if let Some((fence_ch, open_len)) = open_fence {
            // CommonMark closing fence: up to 3 leading spaces, >= open_len
            // copies of the matching fence char, and only trailing spaces/tabs.
            if leading_spaces <= 3 {
                let run_len = trimmed.chars().take_while(|&c| c == fence_ch).count();
                let rest = &trimmed[run_len..];
                if run_len >= open_len && rest.chars().all(|c| matches!(c, ' ' | '\t')) {
                    open_fence = None;
                }
            }
            continue;
        }
        // CommonMark permits lazy continuation lines without another >.
        // Require a blank separator before treating more text as consent.
        if line.trim().is_empty() {
            in_quote = false;
            out.push('\n');
            continue;
        }
        if in_quote || (leading_spaces <= 3 && trimmed.starts_with('>')) {
            in_quote = true;
            continue;
        }
        // Indented code block (4+ spaces or leading tab).
        if leading_spaces >= 4 || trimmed.starts_with('\t') {
            continue;
        }
        // CommonMark opening fence: up to 3 leading spaces, 3+ ` or ~.
        // Backtick info strings must not contain backticks (so ```x``` stays
        // an inline code span, not an unclosed fence).
        if let Some(first) = trimmed.chars().next() {
            if matches!(first, '`' | '~') {
                let run_len = trimmed.chars().take_while(|&c| c == first).count();
                let info = &trimmed[run_len..];
                if run_len >= 3 && (first == '~' || !info.contains('`')) {
                    open_fence = Some((first, run_len));
                    continue;
                }
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    // A matching backtick run can be on a later line of the same paragraph.
    out.split("\n\n")
        .map(strip_inline_code_spans)
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Match `label` as a standalone line or whitespace/punctuation-delimited
/// token rather than a raw substring match inside another word.
fn authored_contains_trigger(authored: &str, label: &str) -> bool {
    let needle = label.trim();
    if needle.is_empty() {
        return false;
    }
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let starts_word = needle.chars().next().is_some_and(is_word);
    let ends_word = needle.chars().last().is_some_and(is_word);
    let mut search_start = 0;
    while let Some(rel) = authored[search_start..].find(needle) {
        let start = search_start + rel;
        let end = start + needle.len();
        let prev = authored[..start].chars().next_back();
        let next = authored[end..].chars().next();
        let left_ok = match prev {
            None => true,
            Some(c) if c.is_whitespace() => true,
            Some(c) if !starts_word && !is_word(c) => true,
            _ => false,
        };
        let right_ok = match next {
            None => true,
            Some(c) if c.is_whitespace() => true,
            Some('.' | ',' | '!' | '?' | ':' | ';' | ')') => true,
            Some(c) if !ends_word && !is_word(c) => true,
            _ => false,
        };
        if left_ok && right_ok {
            return true;
        }
        search_start = start + needle.chars().next().map_or(1, char::len_utf8);
    }
    false
}

/// Deterministic ticket slug for a trigger: `trigger-ci-<run id>` /
/// `trigger-pr-<number>`. The dedup identity is numeric in both accepted
/// payloads; the filter keeps the slug valid even if a future payload shape
/// changes that.
pub fn trigger_slug(kind: TriggerKind, dedup_id: &str) -> String {
    let clean: String = dedup_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let prefix = match kind {
        TriggerKind::CiFailure => "trigger-ci",
        TriggerKind::PrComment => "trigger-pr",
    };
    format!("{prefix}-{clean}")
}

/// Whether another CI-failure ticket may be drafted now: fewer than
/// `cfg.ci_drafts_per_hour` `trigger-ci-*` tickets were written in the last
/// hour (audit M23). A ticket that already exists for this trigger is a
/// duplicate, not a new draft, so it is always allowed through to be
/// reported as one. This advisory check fails closed on I/O errors. Hook
/// handlers must use [`reserve_trigger_ticket`] to include creation under lock.
pub fn ci_draft_allowed(repo_root: &Path, trigger: &Trigger, cfg: &HooksConfig) -> bool {
    check_ci_draft_allowed(repo_root, trigger, cfg).unwrap_or(false)
}

fn check_ci_draft_allowed(repo_root: &Path, trigger: &Trigger, cfg: &HooksConfig) -> Result<bool> {
    use std::io::ErrorKind;
    if trigger.kind != TriggerKind::CiFailure {
        return Ok(true);
    }
    let slug = trigger_slug(trigger.kind, &trigger.dedup_id);
    match std::fs::symlink_metadata(Ticket::md_path(repo_root, &slug)) {
        Ok(_) => return Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let entries = match std::fs::read_dir(Ticket::tickets_dir(repo_root)) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(cfg.ci_drafts_per_hour > 0),
        Err(e) => return Err(e.into()),
    };
    let hour = std::time::Duration::from_secs(3600);
    let mut recent = 0;
    for entry in entries {
        let entry = entry?;
        if entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with("trigger-ci-") && name.ends_with(".md"))
            && entry.metadata()?.modified()?.elapsed().unwrap_or_default() < hour
        {
            recent += 1;
        }
    }
    Ok(recent < cfg.ci_drafts_per_hour as usize)
}

/// Serialize CI budget checks and ticket creation across all processes
/// serving this repository. None indicates the hourly limit was reached.
pub fn reserve_trigger_ticket(
    repo_root: &Path,
    trigger: &Trigger,
    cfg: &HooksConfig,
) -> Result<Option<TriggerDraft>> {
    if trigger.kind != TriggerKind::CiFailure {
        return draft_trigger_ticket(repo_root, trigger).map(Some);
    }
    let repo = cap_std::fs::Dir::open_ambient_dir(repo_root, cap_std::ambient_authority())?;
    let kranz = crate::paths::open_real_subdir(&repo, ".kranz", &repo_root.join(".kranz"), true)?;
    let tickets =
        crate::paths::open_real_subdir(&kranz, "tickets", &Ticket::tickets_dir(repo_root), true)?;
    // A dot-prefixed name cannot collide with a valid ticket's status.
    let _guard = crate::paths::acquire_runtime_lock(
        &tickets,
        ".ci-drafts.status",
        std::time::Duration::from_secs(10),
    )?;
    if !check_ci_draft_allowed(repo_root, trigger, cfg)? {
        return Ok(None);
    }
    draft_trigger_ticket(repo_root, trigger).map(Some)
}

/// Write the trigger's ticket, deduped by slug: an existing ticket file for
/// the same workflow run / PR is a no-op ([`TriggerDraft::Duplicate`]).
/// Performs no git operations; the ticket enters the normal pipeline at
/// state New, exactly like a human-authored one.
pub fn draft_trigger_ticket(repo_root: &Path, trigger: &Trigger) -> Result<TriggerDraft> {
    let slug = trigger_slug(trigger.kind, &trigger.dedup_id);
    Ticket::ensure_valid_slug(&slug)?;
    let path = Ticket::md_path(repo_root, &slug);
    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        if meta.file_type().is_symlink() {
            return Err(EngineError::InvalidState(format!(
                "refusing trigger ticket path that is a symlink: {}",
                path.display()
            )));
        }
        return Ok(TriggerDraft::Duplicate { slug });
    }
    let body = trigger_ticket_template(trigger);
    // Self-check, mirroring Ticket::scaffold: a template that does not parse
    // back is a bug, not a ticket.
    Ticket::parse(&slug, &body).map_err(|e| {
        EngineError::Other(format!(
            "internal error: trigger ticket template does not parse: {e}"
        ))
    })?;
    match Ticket::create_markdown(repo_root, &slug, &body) {
        Ok(_) => Ok(TriggerDraft::Drafted { slug }),
        Err(EngineError::InvalidState(msg)) if msg.contains("already exists") => {
            Ok(TriggerDraft::Duplicate { slug })
        }
        Err(e) => Err(e),
    }
}

/// The trigger ticket's markdown: the standard four sections plus the
/// additive `trigger:` frontmatter field and a provenance block in
/// `## Context` (source url, actor, consent state, bounded scrubbed
/// excerpt). Parses back cleanly through [`Ticket::parse`].
pub fn trigger_ticket_template(trigger: &Trigger) -> String {
    let goal = match trigger.kind {
        TriggerKind::CiFailure => format!(
            "Investigate and fix the CI failure recorded at {} (details in Context). \
             Reproduce the failing gate locally, land the minimal fix, and keep the \
             repo's gate suite green.",
            trigger.source_url
        ),
        TriggerKind::PrComment => format!(
            "Address the review feedback from {} (PR #{}, excerpt in Context). \
             Land the minimal change that resolves it.",
            trigger.source_url, trigger.dedup_id
        ),
    };
    let consent_note = match trigger.consent {
        Consent::DraftOnly => {
            "a human drives the normal draft → approve → queue path; \
             the trigger itself queues nothing"
        }
        Consent::PreConsentedQueue => {
            "the operator enabled hooks.autoQueue and the comment carried the queue label: \
             the drafted plan is queued without a local review"
        }
        Consent::QueueNotEnabled => {
            "the comment asked to queue, but hooks.autoQueue is off in the operator's global \
             config: the draft parks for review and the trigger queues nothing"
        }
    };
    let excerpt_heading = match trigger.kind {
        TriggerKind::CiFailure => "Failure excerpt (bounded, scrubbed)",
        TriggerKind::PrComment => "Comment excerpt (bounded, scrubbed)",
    };
    format!(
        "---\n\
         title: {title}\n\
         priority: 2\n\
         schedule: once\n\
         trigger: {kind}\n\
         ---\n\
         \n\
         ## Goal\n\
         {goal}\n\
         \n\
         ## Context\n\
         Trigger: {kind} (GitHub webhook)\n\
         Source: {source}\n\
         Actor: {actor}\n\
         Consent: {consent} — {consent_note}\n\
         \n\
         {excerpt_heading}:\n\
         {excerpt}\n\
         \n\
         ## Scoping answers\n\
         \n\
         ## Acceptance hints\n\
         - Reproduce the failure or concern before changing code.\n\
         - The fix mission starts only through the normal approval path.\n",
        title = bound_line(&trigger.title),
        kind = trigger.kind.as_str(),
        goal = bound_scrubbed(&goal, MAX_EXCERPT_CHARS),
        source = bound_line(&trigger.source_url),
        actor = bound_line(&trigger.actor),
        consent = trigger.consent.as_str(),
        excerpt = crate::signals::fence_untrusted_signal_evidence(&trigger.excerpt),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const LABEL: &str = "kranz:fix";

    fn triggers(body: &str) -> bool {
        authored_contains_trigger(&authored_comment_text(body), LABEL)
    }

    #[test]
    fn authored_label_on_its_own_line_or_in_a_sentence_triggers() {
        assert!(triggers("kranz:fix"));
        assert!(triggers("please kranz:fix, thanks"));
        assert!(triggers("some context\n\n   kranz:fix\n"));
    }

    #[test]
    fn quoted_and_code_text_never_triggers() {
        for body in [
            "> kranz:fix",
            "   > kranz:fix",
            "```\nkranz:fix\n```",
            "~~~~\nkranz:fix\n~~~\nstill fenced kranz:fix\n~~~~",
            "```text\nkranz:fix",
            "    kranz:fix",
            "\tkranz:fix",
            "use `kranz:fix` to ask",
            "use ``kranz:fix `` to ask",
            "<!-- kranz:fix -->",
            "<!-- kranz:fix",
            "<pre>kranz:fix</pre>",
            "<PRE class=\"x\">\nkranz:fix\n</PRE>",
            "<code>kranz:fix</code>",
            "<blockquote><blockquote>a</blockquote> kranz:fix</blockquote>",
            "<pre>unclosed\n\nkranz:fix",
        ] {
            assert!(!triggers(body), "must not trigger: {body:?}");
        }
    }

    #[test]
    fn authored_text_after_a_closed_quote_or_fence_still_triggers() {
        assert!(triggers("> quoted\n\nkranz:fix"));
        assert!(triggers("```\ncode\n```\nkranz:fix"));
        assert!(triggers("```inline``` then\nkranz:fix"));
        assert!(triggers("<pre>code</pre> kranz:fix"));
        assert!(triggers("<!-- note --> kranz:fix"));
        assert!(triggers("a lone ` backtick and kranz:fix"));
        assert!(triggers("<preview> is not a pre tag: kranz:fix"));
    }

    #[test]
    fn label_must_stand_alone_as_a_token() {
        let hit = |text: &str| authored_contains_trigger(text, LABEL);
        assert!(hit("kranz:fix."));
        assert!(hit("(see below) kranz:fix)"));
        assert!(!hit("xkranz:fix"));
        assert!(!hit("kranz:fixes"));
        assert!(!hit("kranz:fix-later"));
        // The left boundary is whitespace or the start of the text.
        assert!(!hit("(kranz:fix)"));
        assert!(!hit("**kranz:fix**"));
        assert!(hit("xkranz:fix kranz:fix"));
        assert!(!authored_contains_trigger("anything", "  "));
    }
}
