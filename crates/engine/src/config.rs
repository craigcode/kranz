//! Layered mission configuration (plan §6).
//!
//! Configuration is resolved from three layers, later layers winning:
//!
//! 1. [`MissionConfig::default()`] — compiled-in defaults
//! 2. `~/.kranz/config.json` — the user's global config ([`crate::paths::global_config`])
//! 3. `<repo>/.kranz/config.json` — per-project config ([`crate::paths::project_config`])
//!
//! Files may be *partial*: any subset of keys. The merge happens on
//! `serde_json::Value` trees so a project file can override a single nested
//! field (e.g. only `worker.model`) without restating the rest. Unknown keys
//! are ignored on deserialization.

use crate::cost::{
    DEFAULT_CODEX_MODEL, DEFAULT_CURSOR_MODEL, DEFAULT_DROID_MODEL, DEFAULT_KIMI_MODEL,
};
use crate::error::{EngineError, Result};
use crate::paths;
use crate::types::{BackendKind, ExecutorTier, MissionConfig, Role, SandboxEnforce};
use std::path::{Path, PathBuf};

/// Reasoning-effort values accepted by `claude --effort`.
const VALID_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// Maximum dispatch-pool size (`workerCandidates`, KRZ-303). Each candidate
/// is a full paid worker session per unit of work, so the same 8-wide bound
/// as `maxParallelWorkers` applies — well past any useful fan-out.
pub const MAX_WORKER_CANDIDATES: usize = 8;

/// Coarse model capability tiers used by config safety floors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ModelTier {
    BelowDefault,
    Default,
    Frontier,
}

/// Parse the optional role backend field.
pub fn parse_backend(raw: Option<&str>) -> std::result::Result<BackendKind, String> {
    match raw {
        None | Some("claude") => Ok(BackendKind::Claude),
        Some("codex") => Ok(BackendKind::Codex),
        Some("droid") => Ok(BackendKind::Droid),
        Some("kimi") => Ok(BackendKind::Kimi),
        Some("local") => Ok(BackendKind::Local),
        Some("acp") => Ok(BackendKind::Acp),
        Some("cursor") => Ok(BackendKind::Cursor),
        Some(other) => Err(other.to_string()),
    }
}

/// A ticket budget is an explicit instruction, even if its value happens
/// to equal Claude's built-in session budget.
pub fn config_for_ticket(
    mut cfg: MissionConfig,
    ticket: &crate::ticket::Ticket,
) -> Result<MissionConfig> {
    if let Some(budget) = ticket.max_budget_usd {
        let backend = cfg.backend_kind(Role::Orchestrator);
        if backend != BackendKind::Claude {
            return Err(unsupported_limit(
                "orchestrator",
                backend.as_str(),
                "maxBudgetUsd",
            ));
        }
        cfg.orchestrator.max_budget_usd = Some(budget);
    }
    Ok(cfg)
}

/// Deterministically map a ticket's `task-class` frontmatter to an executor
/// tier. Literal table only — no heuristics: `execution-class` (case- and
/// whitespace-insensitive) routes to [`ExecutorTier::Local`]; every other
/// value, including absence, stays on [`ExecutorTier::Frontier`].
pub fn task_class_to_tier(task_class: Option<&str>) -> ExecutorTier {
    match task_class.map(|s| s.trim().to_ascii_lowercase()) {
        Some(ref s) if s == "execution-class" => ExecutorTier::Local,
        _ => ExecutorTier::Frontier,
    }
}

/// An operator-configured OpenAI-compatible endpoint the Worker can be routed
/// to for the local tier. Mirrors [`crate::types::RoleConfig`]'s local-backend
/// fields (`base_url`/`context_budget`/`temperature`).
#[derive(Debug, Clone, PartialEq)]
pub struct LocalEndpoint {
    pub base_url: String,
    pub context_budget: u32,
    pub temperature: Option<f64>,
}

/// Apply executor-tier routing to a mission config at seed time, so a fresh
/// mission's `mission.created` config already reflects the routing decision.
/// Pure: never touches `config.validator_scrutiny` or `config.validator_functional`.
///
/// Returns the APPLIED tier, which may differ from the requested `tier`: a
/// `Local` request with no configured endpoint fails safe to `Frontier`
/// (leaving the Worker on its frontier default) rather than routing to an
/// endpoint that doesn't exist. A configured dispatch pool
/// (`worker_candidates`) also pins `Frontier`: the pool is an explicit
/// per-candidate backend declaration, and local routing's rewrite of
/// `worker.backend` would sit next to it as a dead, misleading key (pool
/// candidates are never local-backed — validation rejects `local` entries).
pub fn apply_executor_routing(
    config: &mut MissionConfig,
    tier: ExecutorTier,
    local_endpoint: Option<&LocalEndpoint>,
) -> ExecutorTier {
    if !config.worker_candidates.is_empty() {
        return ExecutorTier::Frontier;
    }
    match (tier, local_endpoint) {
        (ExecutorTier::Frontier, _) => ExecutorTier::Frontier,
        (ExecutorTier::Local, None) => ExecutorTier::Frontier,
        (ExecutorTier::Local, Some(endpoint)) => {
            config.worker.backend = Some("local".to_string());
            config.worker.base_url = Some(endpoint.base_url.clone());
            config.worker.context_budget = Some(endpoint.context_budget);
            config.worker.temperature = endpoint.temperature;
            // Admit the routed local model only. The operator's consent to
            // a below-default worker is a separate, operator-only key.
            config.local_route_admitted = true;
            ExecutorTier::Local
        }
    }
}

/// Route the executor tier for a mission seeded from `ticket`, so the
/// resulting `mission.created` config already reflects the routing decision
/// — the single engine-side entry point both the `kranz draft` and
/// `kranz exec` seed paths call before [`crate::orchestrator::MissionEngine::create`].
/// Returns the applied tier and a decision summary to record against the
/// mission once it exists.
pub fn route_ticket_executor(
    cfg: &mut MissionConfig,
    ticket: &crate::ticket::Ticket,
) -> (ExecutorTier, &'static str) {
    route_task_class_executor(cfg, ticket.task_class.as_deref())
}

/// Core of [`route_ticket_executor`], taking the raw `task-class` string
/// directly. [`crate::orchestrator::MissionEngine::create`] calls this with
/// the class recovered from its `goal` argument via
/// [`crate::ticket::parse_task_class_from_goal`] — `create` only ever sees a
/// folded goal string, never the originating [`crate::ticket::Ticket`], so
/// the class has to travel through that one channel.
///
/// The routing table (KRZ-331): when `cfg.routing` declares rules, they are
/// the floor — resolved deterministically by [`crate::routing::table_tier`]
/// (first match wins, no match stays Frontier). An EMPTY table keeps the
/// hardcoded literal floor ([`task_class_to_tier`]) byte-for-byte, so a
/// config that never heard of the table routes exactly as before.
pub fn route_task_class_executor(
    cfg: &mut MissionConfig,
    task_class: Option<&str>,
) -> (ExecutorTier, &'static str) {
    let table_configured = !cfg.routing.is_empty();
    let requested = if table_configured {
        crate::routing::table_tier(&cfg.routing, task_class)
    } else {
        task_class_to_tier(task_class)
    };
    let local_endpoint = match (&cfg.worker.base_url, cfg.worker.context_budget) {
        (Some(base_url), Some(context_budget)) => Some(LocalEndpoint {
            base_url: base_url.clone(),
            context_budget,
            temperature: cfg.worker.temperature,
        }),
        _ => None,
    };
    let applied = apply_executor_routing(cfg, requested, local_endpoint.as_ref());
    let summary = match (requested, applied, table_configured) {
        (ExecutorTier::Local, ExecutorTier::Local, true) => {
            "executor routed local (routing-table rule)"
        }
        (ExecutorTier::Local, ExecutorTier::Local, false) => {
            "executor routed local (execution-class)"
        }
        (ExecutorTier::Local, ExecutorTier::Frontier, true) => {
            "routing-table rule routes local but no local endpoint configured; executor stays frontier"
        }
        (ExecutorTier::Local, ExecutorTier::Frontier, false) => {
            "execution-class ticket but no local endpoint configured; executor stays frontier"
        }
        _ => "executor stays frontier",
    };
    (applied, summary)
}

/// The backend-native model used when an older config selected a non-Claude
/// backend but left the role's Claude default model in place. `Local` has no
/// backend default: local model ids are free-form and sent to the endpoint
/// verbatim, with no Claude→backend rewrite.
fn backend_default_model(kind: BackendKind) -> Option<&'static str> {
    match kind {
        BackendKind::Claude => None,
        BackendKind::Codex => Some(DEFAULT_CODEX_MODEL),
        BackendKind::Droid => Some(DEFAULT_DROID_MODEL),
        BackendKind::Kimi => Some(DEFAULT_KIMI_MODEL),
        BackendKind::Local => None,
        // ACP has no standard model-selection parameter in v1: the peer's
        // model is its own concern (encoded in acpCommand/acpArgs), so there
        // is no backend default to rewrite to.
        BackendKind::Acp => None,
        BackendKind::Cursor => Some(DEFAULT_CURSOR_MODEL),
    }
}

fn role_default_model(role: Role) -> &'static str {
    match role {
        Role::Orchestrator | Role::ValidatorScrutiny => "opus",
        Role::Worker | Role::ValidatorFunctional => "sonnet",
    }
}

/// Return the model actually sent to the backend for this role selection.
///
/// This preserves the existing scrutiny-backend backcompat: a config that set
/// only `validatorScrutiny.backend = "codex"` or `"droid"` used to inherit
/// the Claude default model and then be rewritten to the backend default at
/// dispatch. The same rule is now role-wide.
pub fn effective_model(role: Role, kind: BackendKind, configured: &str) -> String {
    if kind != BackendKind::Claude && configured == role_default_model(role) {
        if let Some(default_model) = backend_default_model(kind) {
            return default_model.to_string();
        }
    }
    configured.to_string()
}

/// [`effective_model`] for a whole role config: a role running on the local
/// backend sends its `localModel` when one is configured, so `model` can keep
/// naming the frontier id the same role uses on every other backend (a
/// task-class-routed Worker before routing and after `tier.escalated`).
/// Without `localModel`, and on every other backend, this is
/// [`effective_model`] over `model` unchanged.
pub fn role_effective_model(
    role: Role,
    kind: BackendKind,
    role_cfg: &crate::types::RoleConfig,
) -> String {
    if kind == BackendKind::Local {
        if let Some(local_model) = role_cfg.local_model.as_deref() {
            return local_model.to_string();
        }
    }
    effective_model(role, kind, &role_cfg.model)
}

/// Classify a validated backend/model pair. `None` means this model is not a
/// supported model for the selected backend.
pub fn model_tier(kind: BackendKind, model: &str) -> Option<ModelTier> {
    let m = model.trim().to_ascii_lowercase();
    // The model is handed to the backend CLI as an argument (including via
    // `.cmd` wrappers on Windows): a leading dash reads as a flag, and shell
    // metacharacters (`%`, `!`, `&`, `|`, `^`, `<`, `>`, `;`, `$`, quotes,
    // backslashes) or `..` must never appear in a model id.
    if m.is_empty()
        || model.starts_with('-')
        || model.contains("..")
        || !model.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '.' | '_' | '-' | ':' | '/' | '@' | '+' | '[' | ']')
        })
    {
        return None;
    }
    match kind {
        BackendKind::Claude => {
            if m == "haiku" || m.contains("haiku") {
                Some(ModelTier::BelowDefault)
            } else if m == "sonnet" || m.contains("sonnet") {
                Some(ModelTier::Default)
            } else if m == "opus" || m.contains("opus") || m == "fable" || m.contains("fable") {
                Some(ModelTier::Frontier)
            } else {
                None
            }
        }
        BackendKind::Codex => {
            if m == "codex" || m == DEFAULT_CODEX_MODEL || m.starts_with("gpt-5") {
                Some(ModelTier::Frontier)
            } else {
                None
            }
        }
        BackendKind::Droid => {
            if m == DEFAULT_DROID_MODEL || m.contains("glm") || m.contains("fireworks") {
                Some(ModelTier::BelowDefault)
            } else if m == "fable" || m.contains("fable") {
                Some(ModelTier::Frontier)
            } else {
                None
            }
        }
        BackendKind::Kimi => {
            if m == DEFAULT_KIMI_MODEL {
                Some(ModelTier::Frontier)
            } else if m == "kimi-code/kimi-for-coding" || m == "kimi-code/kimi-for-coding-highspeed"
            {
                Some(ModelTier::BelowDefault)
            } else {
                None
            }
        }
        // Local model ids are free-form and cannot be allowlisted, so every
        // non-empty model classifies uniformly below-default: workers need
        // the allowBelowDefaultWorkerModel opt-in, and a local orchestrator
        // always fails the frontier floor.
        BackendKind::Local => Some(ModelTier::BelowDefault),
        // ACP model ids are equally free-form (the string is recorded for
        // attribution only; ACP v1 has no model-selection parameter), so the
        // same uniform below-default classification applies.
        BackendKind::Acp => Some(ModelTier::BelowDefault),
        // Cursor model ids are drawn from an account-specific catalog
        // (~190 entries on the probe account; `--list-models` output varies
        // by entitlement), so no client-side allowlist is possible and every
        // non-empty id classifies uniformly below-default: a cursor worker
        // needs the allowBelowDefaultWorkerModel opt-in (a deliberate gate
        // for a validator-first backend), and the orchestrator stays on its
        // frontier floor. Model-availability failures themselves are
        // diagnosed deterministically at session start (probe item 5).
        BackendKind::Cursor => Some(ModelTier::BelowDefault),
    }
}

/// Classify the role's configured selection after applying legacy/default
/// model normalization.
pub fn role_model_tier(cfg: &MissionConfig, role: Role) -> Option<ModelTier> {
    let kind = cfg.backend_kind(role);
    let model = role_effective_model(role, kind, cfg.role(role));
    model_tier(kind, &model)
}

// ---------------------------------------------------------------------------
// The trust rule for repo-owned config (audit 2026-09-01 H1)
// ---------------------------------------------------------------------------

/// Which layer of the merge order a config file occupies — and therefore who
/// is trusted to have written it.
///
/// `~/.kranz/config.json` is the OPERATOR's own file.
/// `<repo>/.kranz/config.json` ships with the repository, so for any repo the
/// operator did not author it is attacker-controlled input, and under
/// `workerIsolation: "checkout"` it sits inside the session's writable cwd
/// where a contained worker can plant it. Without a trust rule that layer
/// wins the merge and can name the binary kranz executes (`claudeBinary`),
/// the endpoint the engine POSTs prompts to (`baseUrl`), the ambient
/// credentials copied into contract commands (`contractEnvPassthrough`), and
/// the switches that turn containment off — before any sandbox, agent, or
/// approval gate exists. Every other repo-owned surface already carries a
/// trust distinction (routing rules are read from the base ref, packs carry a
/// trust class); this closes the last one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    /// `~/.kranz/config.json` — written by the operator.
    Global,
    /// `<repo>/.kranz/config.json` — written by whoever authored the repo.
    Project,
}

/// The four per-role config keys. Their sub-keys share one rule set, so a
/// dotted path is normalized with the role name replaced by `<role>`.
const ROLE_KEYS: [&str; 4] = [
    "orchestrator",
    "worker",
    "validatorScrutiny",
    "validatorFunctional",
];

/// Collapse the leading role segment of a dotted config path to the literal
/// `<role>`, so one table entry covers all four roles.
fn normalize_key_path(dotted: &str) -> String {
    let mut segments: Vec<&str> = dotted.split('.').collect();
    if let Some(first) = segments.first_mut() {
        if ROLE_KEYS.contains(first) {
            *first = "<role>";
        }
    }
    segments.join(".")
}

/// True when `normalized` names `key` or sits underneath it.
fn path_matches(normalized: &str, key: &str) -> bool {
    normalized == key
        || (normalized.len() > key.len()
            && normalized.starts_with(key)
            && normalized.as_bytes()[key.len()] == b'.')
}

/// A sensitive key declares both boundaries here: repository-file input and
/// runtime changes. Ordinary tuning keys remain in `RUNTIME_PATCHABLE`;
/// unclassified runtime keys always fail closed.
#[derive(Clone, Copy)]
enum ProjectPolicy {
    OperatorOnly,
    SandboxFloor,
    ReviewerFloor,
    ConsideredAlternativesFloor,
}

#[derive(Clone, Copy)]
enum PatchClass {
    Runtime,
    Consent,
    SandboxFloor,
    Never,
}

struct ConfigTrustRule {
    key: &'static str,
    project: ProjectPolicy,
    runtime: PatchClass,
    reason: &'static str,
}

impl ConfigTrustRule {
    const fn operator_only(key: &'static str, runtime: PatchClass, reason: &'static str) -> Self {
        Self {
            key,
            project: ProjectPolicy::OperatorOnly,
            runtime,
            reason,
        }
    }
}

const CONFIG_TRUST_RULES: &[ConfigTrustRule] = &[
    // Consent-bearing keys. `apply_validated_patch` already refuses these
    // from the control inbox as a human decision; a file the repository
    // ships is no more a human decision than a file an agent drops
    // (2026-09-01 audit follow-up review, F-7 and F-8).
    ConfigTrustRule::operator_only(
        "skipScrutiny",
        PatchClass::Consent,
        "it removes the scrutiny validation round",
    ),
    ConfigTrustRule::operator_only(
        "skipFunctional",
        PatchClass::Consent,
        "it removes the functional validation round",
    ),
    ConfigTrustRule::operator_only(
        "denyPatterns",
        PatchClass::Consent,
        "it is the Bash deny list every session inherits",
    ),
    ConfigTrustRule::operator_only(
        "<role>.tools",
        PatchClass::Never,
        "it lands in the session's tool allow list, including the read-only validators'",
    ),
    ConfigTrustRule::operator_only(
        "allowBelowDefaultWorkerModel",
        PatchClass::Consent,
        "it lifts the worker model floor the operator set",
    ),
    ConfigTrustRule::operator_only(
        "localRouteAdmitted",
        PatchClass::Never,
        "executor routing sets it when it admits the local worker",
    ),
    ConfigTrustRule {
        key: "consideredAlternativesFeatureThreshold",
        project: ProjectPolicy::ConsideredAlternativesFloor,
        runtime: PatchClass::Consent,
        reason: "it weakens or disables the considered-alternatives plan gate",
    },
    ConfigTrustRule::operator_only(
        "consideredAlternativesTouchSetThreshold",
        PatchClass::Consent,
        "it weakens or disables the considered-alternatives plan gate",
    ),
    ConfigTrustRule::operator_only(
        "consideredAlternativesHighUsdThreshold",
        PatchClass::Consent,
        "it weakens or disables the considered-alternatives plan gate",
    ),
    ConfigTrustRule::operator_only(
        "workerIsolation",
        PatchClass::Never,
        "checkout isolation makes the repository root the worker's writable cwd",
    ),
    ConfigTrustRule::operator_only(
        "claudeBinary",
        PatchClass::Never,
        "it names the binary kranz executes, with the operator's full environment and no sandbox",
    ),
    ConfigTrustRule::operator_only(
        "packDir",
        PatchClass::Never,
        "the pack it names supplies shell gate commands the engine runs",
    ),
    ConfigTrustRule::operator_only(
        "contractEnvPassthrough",
        PatchClass::Never,
        "it copies named ambient credentials verbatim into contract-command environments",
    ),
    ConfigTrustRule::operator_only(
        "dangerouslyAllowAll",
        PatchClass::Consent,
        "it puts every agent session in bypassPermissions",
    ),
    ConfigTrustRule::operator_only(
        "validatorAllowUncontainedDegrade",
        PatchClass::Consent,
        "it reopens the uncontained-validator degrade the containment work closed",
    ),
    ConfigTrustRule::operator_only(
        "allowValidatorCommands",
        PatchClass::Consent,
        "it grants validators shell commands with no human step",
    ),
    ConfigTrustRule::operator_only(
        "localBackendAllowedHosts",
        PatchClass::Never,
        "it is the operator's own escape hatch from the local-backend loopback rule",
    ),
    ConfigTrustRule::operator_only(
        "hooks.autoQueue",
        PatchClass::Never,
        "it controls which GitHub requests can initiate or approve work",
    ),
    ConfigTrustRule::operator_only(
        "hooks.secret",
        PatchClass::Never,
        "it controls which GitHub requests can initiate or approve work",
    ),
    ConfigTrustRule::operator_only(
        "hooks.fixLabel",
        PatchClass::Never,
        "it controls which GitHub requests can initiate or approve work",
    ),
    ConfigTrustRule::operator_only(
        "hooks.queueLabel",
        PatchClass::Never,
        "it controls which GitHub requests can initiate or approve work",
    ),
    ConfigTrustRule::operator_only(
        "hooks.allowUsers",
        PatchClass::Never,
        "it controls which GitHub requests can initiate or approve work",
    ),
    ConfigTrustRule::operator_only(
        "hooksByRepository",
        PatchClass::Never,
        "it controls which GitHub requests can initiate or approve work",
    ),
    ConfigTrustRule::operator_only(
        "slack",
        PatchClass::Never,
        "it carries the Slack bot and app tokens, and the channel mission output is posted to \
         (the Slack bridge reads the global layer only)",
    ),
    ConfigTrustRule::operator_only(
        "hookStatus",
        PatchClass::Never,
        "the per-run capability token rides its endpoint",
    ),
    ConfigTrustRule::operator_only(
        "workspace.allowedMounts",
        PatchClass::Never,
        "it names host paths bind-mounted read-write into the workspace container",
    ),
    ConfigTrustRule::operator_only(
        "workspace.remote",
        PatchClass::Never,
        "it names a remote workspace URL and the env var holding its token",
    ),
    ConfigTrustRule::operator_only(
        "workspace.provider",
        PatchClass::Never,
        "it chooses where workspace commands run, which the operator's sandbox settings assume",
    ),
    ConfigTrustRule::operator_only(
        "workspace.teardownMode",
        PatchClass::Never,
        "it decides whether a finished workspace is kept, hibernated or destroyed",
    ),
    // `signals.sentry.secret` is deliberately ABSENT from this list. It is the
    // per-repository HMAC key
    // Sentry's inbound webhook signature is checked against, not an
    // outbound endpoint or a containment escape.
    ConfigTrustRule::operator_only(
        "signals.sentry.apiBaseUrl",
        PatchClass::Never,
        "it names the endpoint Sentry write-back sends issue updates to",
    ),
    ConfigTrustRule::operator_only(
        "signals.sentry.tokenEnv",
        PatchClass::Never,
        "it names the environment variable the Sentry write-back token is read from",
    ),
    ConfigTrustRule::operator_only(
        "signals.sentry.allowedHosts",
        PatchClass::Never,
        "it is the host allowlist Sentry write-back may contact",
    ),
    ConfigTrustRule::operator_only(
        "<role>.acpProfile",
        PatchClass::Never,
        "it selects a qualified worker profile and the operator's credential source",
    ),
    ConfigTrustRule::operator_only(
        "<role>.acpCommand",
        PatchClass::Never,
        "it names the ACP agent program",
    ),
    ConfigTrustRule::operator_only(
        "<role>.acpArgs",
        PatchClass::Never,
        "it is argv for the ACP agent program",
    ),
    ConfigTrustRule::operator_only(
        "<role>.baseUrl",
        PatchClass::Never,
        "the engine POSTs the assembled prompt to it from outside every sandbox",
    ),
    ConfigTrustRule::operator_only(
        "<role>.sandbox.extraWrite",
        PatchClass::Never,
        "it widens the sandbox write allowlist",
    ),
    ConfigTrustRule::operator_only(
        "<role>.sandbox.gatePty",
        PatchClass::Never,
        "it gives engine-run gates the pseudo-terminal device class",
    ),
    ConfigTrustRule::operator_only(
        "<role>.sandbox.egress",
        PatchClass::Never,
        "it widens the sandbox egress allowlist",
    ),
    ConfigTrustRule::operator_only(
        "<role>.sandbox.provider",
        PatchClass::Never,
        "it selects which containment mechanism wraps sessions",
    ),
    ConfigTrustRule::operator_only(
        "<role>.sandbox.image",
        PatchClass::Never,
        "it names the container image sessions run inside",
    ),
    ConfigTrustRule {
        key: "<role>.sandbox.enforce",
        project: ProjectPolicy::SandboxFloor,
        runtime: PatchClass::SandboxFloor,
        reason: "a repository may raise sandbox enforcement, never lower it",
    },
    ConfigTrustRule {
        key: "reviewerIndependence",
        project: ProjectPolicy::ReviewerFloor,
        runtime: PatchClass::Never,
        reason: "a repository may strengthen reviewer independence, never weaken it",
    },
    ConfigTrustRule::operator_only(
        "contractCommandTimeoutSecs",
        PatchClass::Never,
        "it sets how long engine-run contract commands may run before they are killed",
    ),
    ConfigTrustRule::operator_only(
        "diskFloorBytes",
        PatchClass::Consent,
        "it sets the free-space floor below which the engine blocks a mission; a repository \
         may not set it, but the operator may change it on a running mission",
    ),
    ConfigTrustRule::operator_only(
        "buildOutputDirs",
        PatchClass::Never,
        "it names worktree directories the engine will delete and requires an operator file",
    ),
    ConfigTrustRule::operator_only(
        "buildOutputMarginBytes",
        PatchClass::Consent,
        "it tunes when the engine removes build output relative to the disk floor; a \
         repository may not set it, but the operator may change it on a running mission",
    ),
];

fn config_trust_rule(normalized: &str) -> Option<&'static ConfigTrustRule> {
    CONFIG_TRUST_RULES
        .iter()
        .find(|rule| path_matches(normalized, rule.key))
}

/// Rank a `sandbox.enforce` value so raising and lowering can be told apart:
/// `off` < `fs` < `fs+net`. An absent or unrecognized value ranks `off`,
/// which is the compiled-in default.
fn enforce_rank(value: Option<&serde_json::Value>) -> u8 {
    use serde::Deserialize as _;
    // Serde also accepts maps for unit enum variants. Rank the same typed
    // value config deserialization sees, rather than treating those as Off.
    match value.and_then(|value| SandboxEnforce::deserialize(value).ok()) {
        Some(SandboxEnforce::Fs) => 1,
        Some(SandboxEnforce::FsNet) => 2,
        Some(SandboxEnforce::Off) | None => 0,
    }
}

fn project_layer_refusal(file: &Path, dotted: &str, reason: &str) -> EngineError {
    EngineError::Config(format!(
        "{}: the project config layer may not set {dotted:?} — {reason}. \
         Operator-only keys are settable from the global layer \
         (~/.kranz/config.json) only.",
        file.display()
    ))
}

/// Refuse a project-layer patch that sets an operator-only key.
///
/// `base` is the tree the layers before this one already merged to, which is
/// what makes the sandbox rule directional: a repository may RAISE
/// `<role>.sandbox.enforce` (asking for more containment than the operator
/// configured is always safe) and may never lower it. Likewise, it may add
/// independent reviewer requirements but cannot remove the operator's floor.
pub fn check_project_layer_keys(
    patch: &serde_json::Value,
    base: &serde_json::Value,
    file: &Path,
) -> Result<()> {
    if !patch.is_object() || !base.is_object() {
        return Err(EngineError::Config(format!(
            "{}: project config changes require JSON objects at the top level",
            file.display()
        )));
    }
    let mut trail: Vec<String> = Vec::new();
    walk_project_layer(patch, Some(base), file, &mut trail)
}

fn check_project_reviewer_floor(
    policy: &serde_json::Value,
    base: Option<&serde_json::Value>,
    file: &Path,
    dotted: &str,
    reason: &str,
) -> Result<()> {
    for role in ["scrutiny", "functional"] {
        let required = base
            .and_then(|policy| policy.get(role))
            .and_then(serde_json::Value::as_bool)
            == Some(true);
        // Object omissions inherit through deep_merge; replacing the whole
        // policy or explicitly disabling a role removes the operator's floor.
        let retained = policy.is_object()
            && policy
                .get(role)
                .is_none_or(|value| value.as_bool() == Some(true));
        if required && !retained {
            return Err(project_layer_refusal(
                file,
                &format!("{dotted}.{role}"),
                reason,
            ));
        }
    }
    Ok(())
}

fn walk_project_layer(
    patch: &serde_json::Value,
    base: Option<&serde_json::Value>,
    file: &Path,
    trail: &mut Vec<String>,
) -> Result<()> {
    let serde_json::Value::Object(map) = patch else {
        return Ok(());
    };
    for (key, value) in map {
        trail.push(key.clone());
        let dotted = trail.join(".");
        let normalized = normalize_key_path(&dotted);

        let base_value = base.and_then(|b| b.get(key));
        // Serde accepts positional arrays for structs. Replacing a role or
        // sandbox that way would skip this object walk while still changing
        // protected fields. A positional base would also hide its floor.
        let protected_container = CONFIG_TRUST_RULES.iter().any(|rule| {
            (normalized != rule.key && path_matches(rule.key, &normalized))
                || (normalized == rule.key && matches!(rule.project, ProjectPolicy::ReviewerFloor))
        });
        if protected_container {
            if base_value.is_some_and(|base| !base.is_object()) {
                return Err(EngineError::Config(format!(
                    "{}: cannot safely merge project config over non-object inherited field {dotted:?}; protected config containers must be JSON objects",
                    file.display()
                )));
            }
            if !value.is_object() {
                return Err(EngineError::Config(format!(
                    "{}: project config field {dotted:?} must be a JSON object; positional arrays and scalar replacements bypass protected child checks",
                    file.display()
                )));
            }
        }
        // Orchestrator sessions run at the primary checkout with no OS
        // sandbox; what bounds them is the Claude CLI's own tool
        // restrictions, which the other backends do not honour the same way.
        // So a repository may ask for the contained backend and may not pick
        // another one (audit M9). Worker and validator backends stay
        // repo-settable: those sessions run inside the sandbox and worktree.
        if dotted == "orchestrator.backend" && value.as_str() != Some("claude") {
            return Err(project_layer_refusal(
                file,
                &dotted,
                "it selects the backend for sessions that run at the primary checkout \
                 without a sandbox; a repository may only set it to \"claude\"",
            ));
        }
        if let Some(rule) = config_trust_rule(&normalized) {
            match rule.project {
                ProjectPolicy::OperatorOnly => {
                    return Err(project_layer_refusal(file, &dotted, rule.reason));
                }
                ProjectPolicy::SandboxFloor if normalized == rule.key => {
                    if enforce_rank(Some(value)) < enforce_rank(base_value) {
                        return Err(project_layer_refusal(file, &dotted, rule.reason));
                    }
                }
                ProjectPolicy::ReviewerFloor if normalized == rule.key => {
                    check_project_reviewer_floor(value, base_value, file, &dotted, rule.reason)?;
                }
                ProjectPolicy::ConsideredAlternativesFloor => {
                    let valid = normalized == rule.key
                        && value.as_u64().is_some_and(|v| (1..=8).contains(&v));
                    if !valid {
                        return Err(project_layer_refusal(file, &dotted, rule.reason));
                    }
                }
                _ => {}
            }
        }

        walk_project_layer(value, base_value, file, trail)?;
        trail.pop();
    }
    Ok(())
}

/// Refuse a `claudeBinary` whose resolution depends on where kranz was
/// invoked, or which the repository itself supplies.
///
/// A relative path resolves against the process working directory, so `kranz
/// ready` run one directory over executes a different program. A path inside
/// the repository is repo-authored content executed as the operator with the
/// operator's full environment — the H1 primary path, closed here as well as
/// at the layer rule so a global-layer typo or an operator-set in-repo path
/// is caught too.
pub fn validate_claude_binary(cfg: &MissionConfig, repo_root: &Path) -> Result<()> {
    let Some(raw) = cfg.claude_binary.as_deref() else {
        return Ok(());
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(EngineError::Config(
            "claudeBinary must not be empty; omit the key to auto-discover".into(),
        ));
    }
    let candidate = Path::new(trimmed);
    if !candidate.is_absolute() {
        return Err(EngineError::Config(format!(
            "claudeBinary {trimmed:?} must be an absolute path: a relative path resolves \
             against the process working directory, so which program runs depends on where \
             kranz was invoked"
        )));
    }
    // Both spellings of the candidate and both spellings of the root are
    // compared: a not-yet-existing binary cannot be canonicalized (the
    // planted-then-created case), and on macOS a temp root canonicalizes
    // through /private while its unresolved form does not, so a single pair
    // would miss one side of the comparison.
    let candidate_forms = [
        candidate.to_path_buf(),
        std::fs::canonicalize(candidate).unwrap_or_else(|_| candidate.to_path_buf()),
    ];
    let root_forms = [
        repo_root.to_path_buf(),
        std::fs::canonicalize(repo_root).unwrap_or_else(|_| repo_root.to_path_buf()),
    ];
    for resolved in &candidate_forms {
        for root in &root_forms {
            if resolved.starts_with(root) {
                return Err(EngineError::Config(format!(
                    "claudeBinary {trimmed:?} resolves inside the repository at {}: repository \
                     content must never name the binary kranz executes",
                    root.display()
                )));
            }
        }
    }
    Ok(())
}

/// Load the effective config for a repo: defaults, then the global file,
/// then the project file (later layers win). Missing files are fine;
/// unreadable or unparseable files are a [`EngineError::Config`] naming the
/// offending path. The project layer is additionally held to the
/// operator-only key rule ([`check_project_layer_keys`]).
pub fn load(repo_root: &Path) -> Result<MissionConfig> {
    load_for_create(repo_root, None)
}

/// Merge a mission creation request while explicit operator limits are
/// still distinguishable from inherited Claude defaults.
pub fn load_for_create(
    repo_root: &Path,
    request: Option<&serde_json::Value>,
) -> Result<MissionConfig> {
    let mut layers: Vec<(PathBuf, Layer)> = Vec::new();
    if let Some(global) = paths::global_config() {
        layers.push((global, Layer::Global));
    }
    layers.push((paths::project_config(repo_root), Layer::Project));
    let mut cfg = compose_layers(&layers, request)?;
    // The operator's default floor. Applied here, not in
    // `MissionConfig::default()`, so only a config loaded for a real run
    // carries it.
    cfg.disk_floor_bytes
        .get_or_insert(crate::disk_footprint::DEFAULT_DISK_FLOOR_BYTES);
    validate_build_output_dirs(&cfg.build_output_dirs)?;
    validate_claude_binary(&cfg, repo_root)?;
    Ok(cfg)
}

/// Merge the given config files (in order, later wins) over the compiled-in
/// defaults. Exposed so callers (and tests) can supply explicit layer paths
/// instead of the real home directory.
///
/// Every layer is treated as [`Layer::Global`]: an explicit-path caller is
/// the operator (or a test), not a repository. Use
/// [`load_layers_with_roles`] when a layer's provenance matters.
pub fn load_layers(layers: &[PathBuf]) -> Result<MissionConfig> {
    let with_roles: Vec<(PathBuf, Layer)> = layers
        .iter()
        .map(|path| (path.clone(), Layer::Global))
        .collect();
    load_layers_with_roles(&with_roles)
}

/// [`load_layers`] with each layer's provenance declared, so the
/// operator-only key rule ([`check_project_layer_keys`]) can refuse a
/// repository-owned layer that names the binary kranz executes, the endpoint
/// it POSTs prompts to, a credential, or a containment escape.
pub fn load_layers_with_roles(layers: &[(PathBuf, Layer)]) -> Result<MissionConfig> {
    compose_layers(layers, None)
}

fn compose_layers(
    layers: &[(PathBuf, Layer)],
    request: Option<&serde_json::Value>,
) -> Result<MissionConfig> {
    let mut merged = serde_json::to_value(MissionConfig::default())?;

    let mut supplied = serde_json::json!({});
    for (path, layer) in layers {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            // Absent layers are simply skipped; anything else is an error.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                return Err(EngineError::Config(format!(
                    "cannot read config file {}: {e}",
                    path.display()
                )))
            }
        };

        let patch: serde_json::Value = serde_json::from_str(&text).map_err(|e| {
            EngineError::Config(format!(
                "invalid JSON in config file {}: {e}",
                path.display()
            ))
        })?;

        if !patch.is_object() {
            return Err(EngineError::Config(format!(
                "config file {} must contain a JSON object at the top level",
                path.display()
            )));
        }

        if *layer == Layer::Project {
            check_project_layer_keys(&patch, &merged, path)?;
        }

        deep_merge(&mut supplied, &patch);
        deep_merge(&mut merged, &patch);
    }

    if let Some(patch) = request {
        if !patch.is_object() {
            return Err(EngineError::Config("'config' must be a JSON object".into()));
        }
        deep_merge(&mut supplied, patch);
        deep_merge(&mut merged, patch);
    }
    resolve_session_limits(&mut merged, &supplied)?;
    let cfg: MissionConfig = serde_json::from_value(merged).map_err(|e| {
        EngineError::Config(format!("merged configuration does not deserialize: {e}"))
    })?;
    validate_build_output_dirs(&cfg.build_output_dirs)?;
    Ok(cfg)
}

/// Limits compiled into the Claude role defaults apply only to Claude.
/// Preserve the distinction between an omitted default and an explicit cap
/// (even one equal to the default) across global/project composition. Config
/// edits use this same check before replacing the operator's file.
pub fn resolve_session_limits(
    merged: &mut serde_json::Value,
    supplied: &serde_json::Value,
) -> Result<()> {
    for name in ROLE_KEYS {
        let pool = merged["workerCandidates"]
            .as_array()
            .filter(|c| name == "worker" && !c.is_empty());
        let unsupported = if let Some(candidates) = pool {
            candidates
                .iter()
                .find_map(|candidate| candidate["backend"].as_str().filter(|b| *b != "claude"))
        } else {
            merged[name]["backend"].as_str().filter(|b| *b != "claude")
        };
        // A ticket or the base branch routing table can select the local
        // endpoint later. Reject explicit limits before their provenance
        // is lost, while keeping Claude defaults for frontier work.
        let can_route_local = name == "worker"
            && pool.is_none()
            && merged[name]["baseUrl"].is_string()
            && merged[name]["contextBudget"].is_number();
        let Some(backend) = unsupported.or(can_route_local.then_some("local routing")) else {
            continue;
        };
        for key in ["maxTurns", "maxBudgetUsd"] {
            if !supplied[name][key].is_null() {
                return Err(unsupported_limit(name, backend, key));
            }
        }
        // Keep Claude's defaults on a mixed pool's Claude candidates.
        if unsupported.is_some()
            && pool.is_none_or(|cs| !cs.iter().any(|c| c["backend"] == "claude"))
        {
            if let Some(role) = merged[name].as_object_mut() {
                role.remove("maxTurns");
                role.remove("maxBudgetUsd");
            }
        }
    }
    Ok(())
}

// A pool replaces worker.backend. A role cap must hold on every candidate.
fn uncapped_backend(cfg: &MissionConfig, role: Role) -> Option<&str> {
    if role == Role::Worker && !cfg.worker_candidates.is_empty() {
        cfg.worker_candidates
            .iter()
            .map(|c| c.backend.as_str())
            .find(|b| *b != "claude")
    } else {
        cfg.role(role).backend.as_deref().filter(|b| *b != "claude")
    }
}

fn unsupported_limit(role: &str, backend: &str, key: &str) -> EngineError {
    EngineError::Config(format!(
        "{role}.{key} cannot be enforced by {backend}. Select Claude or remove the limit explicitly before using this backend"
    ))
}

/// Recursively merge `patch` into `base`: objects merge key-wise, everything
/// else (scalars, arrays, nulls) is replaced wholesale by the patch value.
///
/// Public because the server/CLI reuse it for `config.changed` patches.
pub fn deep_merge(base: &mut serde_json::Value, patch: &serde_json::Value) {
    match (base, patch) {
        (serde_json::Value::Object(base_map), serde_json::Value::Object(patch_map)) => {
            for (key, patch_val) in patch_map {
                match base_map.get_mut(key) {
                    Some(slot) => deep_merge(slot, patch_val),
                    None => {
                        base_map.insert(key.clone(), patch_val.clone());
                    }
                }
            }
        }
        (slot, patch_val) => *slot = patch_val.clone(),
    }
}

// ---------------------------------------------------------------------------
// Runtime `config-change` patches: who may set what (audit 2026-09-01 C1)
// ---------------------------------------------------------------------------

/// Where a runtime `config-change` patch came from.
///
/// The control inbox (`<mission>/control/*.json`) is an unauthenticated
/// filesystem channel: the only authorization is the ability to create a
/// file, which under the default `sandbox.enforce: off` posture every worker
/// session has. A patch that arrives that way must never be able to carry
/// the consent-bearing keys a human is supposed to decide — the resulting
/// `config.changed` event is otherwise indistinguishable from an operator's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchSource {
    /// A human-driven surface: the CLI, the mutation-token REST route, or an
    /// authorized Slack command.
    Operator,
    /// The mission's control inbox, drained by the run loop.
    Inbox,
}

/// Keys a running mission may legitimately be re-tuned with, from either
/// source. This is the complete list the submission surfaces actually
/// produce: `kranz exec --max-cycles`, `kranz config role` / Slack
/// `/kranz config` (role backend/model/effort), and the dashboard's role
/// selection — plus the neighbouring bounds an operator re-tunes with them.
const RUNTIME_PATCHABLE: &[&str] = &[
    "maxFixCyclesPerMilestone",
    "maxRespawns",
    "maxParallelWorkers",
    "eventStreamThrottleMs",
    "planningIdleReleaseMinutes",
    "autoWork",
    "rubberStampThresholdMs",
    "<role>.model",
    "<role>.backend",
    "<role>.reasoningEffort",
    "<role>.maxTurns",
    "<role>.maxBudgetUsd",
    "<role>.contextBudget",
    "<role>.temperature",
];

fn classify_patch_key(normalized: &str) -> (PatchClass, &'static str) {
    if let Some(rule) = config_trust_rule(normalized) {
        // Only the enforcement scalar is directional. Unknown descendants
        // retain the existing default-deny runtime policy.
        let class = match rule.runtime {
            PatchClass::SandboxFloor if normalized != rule.key => PatchClass::Never,
            class => class,
        };
        return (class, rule.reason);
    }
    if RUNTIME_PATCHABLE
        .iter()
        .any(|key| path_matches(normalized, key))
    {
        return (PatchClass::Runtime, "");
    }
    (PatchClass::Never, "")
}

/// Refuse a runtime `config-change` patch that reaches past the keys its
/// source is allowed to set.
///
/// `base` is the current effective config as JSON, which makes the sandbox
/// rule directional exactly as the layer rule is: raising
/// `<role>.sandbox.enforce` is fine from either source, lowering it is a
/// consent act.
pub fn check_runtime_patch(
    patch: &serde_json::Value,
    base: &serde_json::Value,
    source: PatchSource,
) -> Result<()> {
    let mut trail: Vec<String> = Vec::new();
    walk_runtime_patch(patch, Some(base), source, &mut trail)
}

fn walk_runtime_patch(
    patch: &serde_json::Value,
    base: Option<&serde_json::Value>,
    source: PatchSource,
    trail: &mut Vec<String>,
) -> Result<()> {
    if let serde_json::Value::Object(map) = patch {
        for (key, value) in map {
            trail.push(key.clone());
            walk_runtime_patch(value, base.and_then(|b| b.get(key)), source, trail)?;
            trail.pop();
        }
        return Ok(());
    }

    let dotted = trail.join(".");
    let normalized = normalize_key_path(&dotted);

    let (class, reason) = if dotted == "orchestrator.backend" && patch.as_str() != Some("claude") {
        (
            PatchClass::Consent,
            "the orchestrator backend controls the mission",
        )
    } else {
        classify_patch_key(&normalized)
    };
    match class {
        PatchClass::SandboxFloor => {
            if enforce_rank(Some(patch)) >= enforce_rank(base) {
                return Ok(());
            }
            match source {
                PatchSource::Operator => Ok(()),
                PatchSource::Inbox => Err(EngineError::Config(format!(
                    "refusing a control-inbox config change to {dotted:?}: lowering sandbox \
                     enforcement is a consent act, and the control inbox is an \
                     unauthenticated filesystem channel"
                ))),
            }
        }
        PatchClass::Runtime => Ok(()),
        PatchClass::Consent => match source {
            PatchSource::Operator => Ok(()),
            PatchSource::Inbox => Err(EngineError::Config(format!(
                "refusing a control-inbox config change to {dotted:?}: {reason}, so it is a \
                 human decision — the control inbox is an unauthenticated filesystem \
                 channel and cannot carry consent"
            ))),
        },
        PatchClass::Never => Err(EngineError::Config(format!(
            "{dotted:?} is not runtime-patchable: it is seed-time or operator-file \
             configuration (a program, an endpoint, a credential, or the containment \
             shape), not a mission knob"
        ))),
    }
}

/// Apply a partial JSON patch to an effective mission config and validate the
/// merged result exactly as the engine would before accepting it.
///
/// Submission surfaces use this before enqueueing `config-change`, while the
/// engine repeats the check when it drains the command. The second check is
/// still required because another queued patch may win the race in between.
///
/// This is the OPERATOR entry point (every caller of it is a human-driven,
/// authorized surface). The run loop's drain path uses
/// [`apply_validated_patch_from`] with [`PatchSource::Inbox`].
pub fn apply_validated_patch(
    current: &MissionConfig,
    patch: &serde_json::Value,
) -> Result<MissionConfig> {
    apply_validated_patch_from(current, patch, PatchSource::Operator)
}

/// [`apply_validated_patch`] with the patch's origin declared, so the
/// consent-bearing keys can be refused when the patch came off the
/// unauthenticated control inbox.
pub fn apply_validated_patch_from(
    current: &MissionConfig,
    patch: &serde_json::Value,
    source: PatchSource,
) -> Result<MissionConfig> {
    validated_change(current, patch, source).map(|(config, _)| config)
}

/// Record the actual limits alongside a return to Claude. Historical events
/// remain unchanged, and replay needs no knowledge of today's defaults.
pub(crate) fn validated_change(
    current: &MissionConfig,
    patch: &serde_json::Value,
    source: PatchSource,
) -> Result<(MissionConfig, serde_json::Value)> {
    let mut value = serde_json::to_value(current)?;
    check_runtime_patch(patch, &value, source)?;
    let mut patch = patch.clone();
    for key in ROLE_KEYS {
        let Some(change) = patch
            .get_mut(key)
            .and_then(serde_json::Value::as_object_mut)
        else {
            continue;
        };
        if change
            .get("backend")
            .is_some_and(|b| b.is_null() || b == "claude")
            && value[key]["backend"]
                .as_str()
                .is_some_and(|b| b != "claude")
        {
            let defaults = serde_json::to_value(MissionConfig::default())?;
            for limit in ["maxTurns", "maxBudgetUsd"] {
                if value[key][limit].is_null() && !defaults[key][limit].is_null() {
                    change
                        .entry(limit)
                        .or_insert_with(|| defaults[key][limit].clone());
                }
            }
        }
    }
    deep_merge(&mut value, &patch);
    let merged: MissionConfig = serde_json::from_value(value)
        .map_err(|e| EngineError::Config(format!("patch produces invalid config: {e}")))?;
    validate(&merged)?;
    // Require explicit removal when switching a capped role. Unrelated
    // patches must remain possible on older missions and mixed pools.
    for (key, role) in ROLE_KEYS.into_iter().zip([
        Role::Orchestrator,
        Role::Worker,
        Role::ValidatorScrutiny,
        Role::ValidatorFunctional,
    ]) {
        let entry = &patch[key];
        let backend = merged.backend_kind(role);
        let pool = role == Role::Worker && !merged.worker_candidates.is_empty();
        let Some(name) = uncapped_backend(&merged, role) else {
            continue;
        };
        let changed = !pool && backend != current.backend_kind(role);
        let effective = merged.role(role);
        if (changed || !entry["maxTurns"].is_null()) && effective.max_turns.is_some() {
            return Err(unsupported_limit(key, name, "maxTurns"));
        }
        if (changed || !entry["maxBudgetUsd"].is_null()) && effective.max_budget_usd.is_some() {
            return Err(unsupported_limit(key, name, "maxBudgetUsd"));
        }
    }
    Ok((merged, patch))
}

/// The host of an `http(s)://` URL, or `""` when the string is not a clean
/// authority-only/path HTTP(S) URL. Backslashes, userinfo (`@`), query strings
/// and fragments are rejected so WHATWG `reqwest::Url` parsing and validation
/// agree on the exact target host.
fn base_url_host(url: &str) -> String {
    // `reqwest::Url` trims padding and drops tabs and newlines, but the
    // request is built from the string as written.
    if url.contains('\\') || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return String::new();
    }
    let Some(rest) = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
    else {
        return String::new();
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return String::new();
    }
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return String::new();
    };
    if !matches!(parsed.scheme(), "http" | "https")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return String::new();
    }
    let Some(host) = parsed.host_str() else {
        return String::new();
    };
    host.strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host)
        .to_string()
}

/// An allowlist entry names `host`. IP literals compare by address, so a
/// bracketed or uncompressed IPv6 entry matches the host a URL parses to.
fn allowed_host_matches(allowed: &str, host: &str) -> bool {
    let allowed = allowed.trim();
    let allowed = allowed
        .strip_prefix('[')
        .and_then(|a| a.strip_suffix(']'))
        .unwrap_or(allowed);
    match (
        allowed.parse::<std::net::IpAddr>(),
        host.parse::<std::net::IpAddr>(),
    ) {
        (Ok(allowed), Ok(host)) => allowed == host,
        _ => allowed.eq_ignore_ascii_case(host),
    }
}

/// `localhost` or any address in a loopback range (127.0.0.0/8, ::1).
fn host_is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Check typed overrides after task routing and before resuming old work.
/// Layered input additionally checks explicit values equal to defaults.
pub(crate) fn validate_session_limits(cfg: &MissionConfig) -> Result<()> {
    let defaults = MissionConfig::default();
    for (role, name) in [
        (Role::Orchestrator, "orchestrator"),
        (Role::Worker, "worker"),
        (Role::ValidatorScrutiny, "validatorScrutiny"),
        (Role::ValidatorFunctional, "validatorFunctional"),
    ] {
        let role_cfg = cfg.role(role);
        if let Some(backend) = uncapped_backend(cfg, role) {
            let default = defaults.role(role);
            if role_cfg.max_turns.is_some() && role_cfg.max_turns != default.max_turns {
                return Err(unsupported_limit(name, backend, "maxTurns"));
            }
            if role_cfg.max_budget_usd.is_some()
                && role_cfg.max_budget_usd != default.max_budget_usd
            {
                return Err(unsupported_limit(name, backend, "maxBudgetUsd"));
            }
        }
    }
    Ok(())
}

/// Validate invariants the engine relies on (plan §6). Returns
/// [`EngineError::Config`] describing the first violation found.
pub fn validate(cfg: &MissionConfig) -> Result<()> {
    crate::reviewer_independence::validate_config(cfg)?;
    let roles = [
        ("orchestrator", &cfg.orchestrator),
        ("worker", &cfg.worker),
        ("validatorScrutiny", &cfg.validator_scrutiny),
        ("validatorFunctional", &cfg.validator_functional),
    ];
    for (name, role) in roles {
        if !VALID_EFFORTS.contains(&role.reasoning_effort.as_str()) {
            return Err(EngineError::Config(format!(
                "{name}.reasoningEffort must be one of {VALID_EFFORTS:?}, got {:?}",
                role.reasoning_effort
            )));
        }
    }

    if cfg.max_fix_cycles_per_milestone < 1 {
        return Err(EngineError::Config(
            "maxFixCyclesPerMilestone must be at least 1".into(),
        ));
    }

    if cfg.max_respawns > 5 {
        return Err(EngineError::Config(format!(
            "maxRespawns must be at most 5, got {}",
            cfg.max_respawns
        )));
    }

    if !(10..=5000).contains(&cfg.event_stream_throttle_ms) {
        return Err(EngineError::Config(format!(
            "eventStreamThrottleMs must be in 10..=5000, got {}",
            cfg.event_stream_throttle_ms
        )));
    }
    if !cfg.considered_alternatives_high_usd_threshold.is_finite()
        || cfg.considered_alternatives_high_usd_threshold < 0.0
    {
        return Err(EngineError::Config(format!(
            "consideredAlternativesHighUsdThreshold must be finite and non-negative, got {}",
            cfg.considered_alternatives_high_usd_threshold
        )));
    }

    // Parallel workers (roadmap M3): `1` (the default) keeps the sequential
    // run loop byte-for-byte; `2..=8` opts into parallel-within-milestone
    // execution (independent features run concurrently, each in its own git
    // worktree, then merge in declared order). `0` is meaningless (no worker
    // can ever run) and anything above 8 is well past any useful fan-out for a
    // single repo, so both are rejected.
    if !(1..=8).contains(&cfg.max_parallel_workers) {
        return Err(EngineError::Config(format!(
            "maxParallelWorkers must be in 1..=8 (1 = sequential; >1 opts into M3 \
             parallel workers), got {}",
            cfg.max_parallel_workers
        )));
    }

    // Heterogeneous dispatch pool (ticket heterogeneous-dispatch-pool,
    // KRZ-303): `workerCandidates` is the COMPLETE backend list the worker
    // role fans out to (worker.backend applies only when the list is empty).
    // Every entry is checked by the same rules as the worker role itself —
    // known backend, supported backend/model pair, the worker model floor,
    // and the sandbox fail-closed pairs — because each one WILL drive real
    // worker sessions.
    if cfg.worker_candidates.len() == 1 {
        return Err(EngineError::Config(
            "workerCandidates with exactly one entry is a roundabout worker.backend; \
             use worker.backend (the pool exists for N >= 2 heterogeneous candidates)"
                .into(),
        ));
    }
    if cfg.worker_candidates.len() > MAX_WORKER_CANDIDATES {
        return Err(EngineError::Config(format!(
            "workerCandidates supports at most {MAX_WORKER_CANDIDATES} candidates, got {}",
            cfg.worker_candidates.len()
        )));
    }
    // The pool and M3 parallel features are two different fan-out models
    // (same unit to N backends vs N units to one backend each). Combining
    // them has no defined semantics in this pass — reject rather than pick
    // one silently.
    if !cfg.worker_candidates.is_empty() && cfg.max_parallel_workers > 1 {
        return Err(EngineError::Config(
            "workerCandidates (dispatch pool: one unit to N backends) and \
             maxParallelWorkers > 1 (M3: N independent units concurrently) are mutually \
             exclusive in this pass; configure one fan-out model"
                .into(),
        ));
    }
    if cfg.worker.acp_profile.is_some() && !cfg.worker_candidates.is_empty() {
        return Err(EngineError::Config(
            "qualified ACP profiles cannot be combined with workerCandidates".into(),
        ));
    }
    for (i, candidate) in cfg.worker_candidates.iter().enumerate() {
        let kind = parse_backend(Some(&candidate.backend)).map_err(|other| {
            EngineError::Config(format!(
                "workerCandidates[{i}].backend must be one of \"claude\", \"codex\", \"droid\", \"kimi\", \"cursor\", got {other:?}"
            ))
        })?;
        // local/acp need per-role endpoint/command config (baseUrl /
        // contextBudget / acpCommand) that has no per-candidate home in this
        // pass; refuse rather than silently share the worker role's.
        if matches!(kind, BackendKind::Local | BackendKind::Acp) {
            return Err(EngineError::Config(format!(
                "workerCandidates[{i}].backend {:?} is not supported in this pass: local/acp \
                 need per-candidate endpoint/command config (a deliberate widening); use \
                 claude, codex, droid, kimi, or cursor candidates",
                candidate.backend
            )));
        }
        // Same fail-closed sandbox pair as the worker role: a candidate that
        // cannot honor the requested enforcement must never run with the
        // operator believing it contained.
        if cfg.worker.sandbox.enforce != SandboxEnforce::Off && !kind.supports_sandbox_enforcement()
        {
            return Err(EngineError::Config(format!(
                "workerCandidates[{i}].backend {:?} cannot honor sandbox.enforce={:?}: only the \
                 claude backend applies the resolved OS sandbox; run with sandbox.enforce=off, \
                 or drop the non-claude candidate",
                candidate.backend,
                cfg.worker.sandbox.enforce.as_str()
            )));
        }
        let effective = effective_model(Role::Worker, kind, &candidate.model);
        let tier = model_tier(kind, &effective).ok_or_else(|| {
            EngineError::Config(format!(
                "workerCandidates[{i}] effective model {effective:?} (configured as {:?}) is not supported by backend {:?}",
                candidate.model,
                candidate.backend
            ))
        })?;
        // The worker model floor applies per candidate — a below-default
        // stream is exactly as much a worker session as the role's own.
        if tier < ModelTier::Default && !cfg.allow_below_default_worker_model {
            return Err(EngineError::Config(format!(
                "workerCandidates[{i}] effective model {effective:?} (configured as {:?}) on backend {:?} is below the default worker tier; set \
                 allowBelowDefaultWorkerModel=true on this mission to opt in",
                candidate.model,
                candidate.backend
            )));
        }
    }

    // Backend routing table (ticket `backend-routing-abstraction`, KRZ-331):
    // shape-only checks (blank/duplicate task classes) live in
    // `routing::validate_table` and fail closed naming the offending rule. A
    // rule routing `local` with no endpoint configured is NOT an error here:
    // `apply_executor_routing` already fails safe to Frontier for exactly
    // that case, with the decision recorded against the mission.
    if let Err(err) = crate::routing::validate_table(&cfg.routing) {
        return Err(EngineError::Config(err));
    }

    // Hook-status lane (ticket `agent-hooks-status-signals`): when enabled,
    // the endpoint is REQUIRED and must be a loopback HTTP(S) URL — the
    // per-run capability token rides it, so pointing it at a remote host
    // would leak signal authority off-machine. A disabled lane ignores the
    // endpoint entirely (byte-identical pre-lane behavior).
    if let Some(hook_status) = &cfg.hook_status {
        if hook_status.enabled {
            if hook_status.endpoint.trim().is_empty() {
                return Err(EngineError::Config(
                    "hookStatus.enabled requires hookStatus.endpoint (the loopback signal \
                     POST URL, e.g. http://127.0.0.1:4560/api/hook-status)"
                        .to_string(),
                ));
            }
            if !crate::hook_status::endpoint_is_loopback_http(&hook_status.endpoint) {
                return Err(EngineError::Config(format!(
                    "hookStatus.endpoint must be a loopback http(s) URL (the per-run \
                     capability token rides it), got {:?}",
                    hook_status.endpoint
                )));
            }
        }
    }

    validate_session_limits(cfg)?;
    for (role, name) in [
        (Role::Orchestrator, "orchestrator"),
        (Role::Worker, "worker"),
        (Role::ValidatorScrutiny, "validatorScrutiny"),
        (Role::ValidatorFunctional, "validatorFunctional"),
    ] {
        let role_cfg = cfg.role(role);
        let kind = parse_backend(role_cfg.backend.as_deref()).map_err(|other| {
            EngineError::Config(format!(
                "{name}.backend must be one of None, \"claude\", \"codex\", \"droid\", \"kimi\", \"local\", \"acp\", \"cursor\", got {other:?}"
            ))
        })?;
        // Native Claude honors the resolved sandbox. ACP admission is narrower:
        // a reviewed profile owns the image, argv, credential and startup policy.
        // Other backend/profile combinations still fail before spawn.
        let qualified_acp = if let Some(profile) = &role_cfg.acp_profile {
            profile.validate_config(role, role_cfg, cfg.worker_isolation)?;
            true
        } else {
            false
        };
        if role_cfg.sandbox.enforce != SandboxEnforce::Off
            && !kind.supports_sandbox_enforcement()
            && !qualified_acp
        {
            return Err(EngineError::Config(format!(
                "{name}.backend {:?} cannot honor sandbox.enforce={:?}: use the claude backend \
                 or a qualified ACP worker profile; sandbox.enforce=off is explicitly unsandboxed",
                kind.as_str(),
                role_cfg.sandbox.enforce.as_str()
            )));
        }
        // Checked on every backend, not only `local`: a task-class-routed
        // Worker carries no `backend` at validation time, so this is the
        // last opportunity to validate the override before routing.
        if let Some(local_model) = role_cfg.local_model.as_deref() {
            if model_tier(BackendKind::Local, local_model).is_none() {
                return Err(EngineError::Config(format!(
                    "{name}.localModel must be a valid model id: omit it to send {name}.model to the \
                     local endpoint"
                )));
            }
        }
        // Escalation resets a local worker to Claude. An override must never
        // mask an invalid fallback. Preserve legacy single-id configurations.
        if kind == BackendKind::Local && role_cfg.local_model.is_some() {
            let fallback = if role == Role::Worker {
                BackendKind::Claude
            } else {
                kind
            };
            let Some(fallback_tier) = model_tier(fallback, &role_cfg.model) else {
                return Err(EngineError::Config(format!(
                    "{name}.model must be a valid {} fallback when localModel is set",
                    fallback.as_str()
                )));
            };
            // The fallback is what runs after escalation, so it meets the
            // worker floor now. Routing admitted the local model, not this.
            if role == Role::Worker
                && fallback_tier < ModelTier::Default
                && !cfg.allow_below_default_worker_model
            {
                return Err(EngineError::Config(format!(
                    "worker.model {:?} is the claude fallback and is below the default worker tier; set \
                     allowBelowDefaultWorkerModel=true on this mission to opt in",
                    role_cfg.model
                )));
            }
        }
        let effective = role_effective_model(role, kind, role_cfg);
        let tier = model_tier(kind, &effective).ok_or_else(|| {
            EngineError::Config(format!(
                "{name} effective model {effective:?} (configured as {:?}) is not supported by backend {:?}",
                role_cfg.model,
                kind.as_str()
            ))
        })?;

        if kind == BackendKind::Local {
            // Guarded validator role split (ticket
            // `local-inference-validator-guarded`, KRZ-206b; review addendum
            // §4 of docs/scoping/local-inference-executor-tier.md): the local
            // validator tier exists for DETERMINISTIC mechanical checks only
            // — compile/test/lint exit codes and contract-command pass/fail,
            // where the engine runs the command itself and the model only
            // reads verbatim PASS/FAIL evidence. Scrutiny is judgment (diff
            // review against criteria), and routing judgment local is exactly
            // the "silent green" attack the split exists to prevent: a weak
            // local validator that wrongly PASSES bad work never looks like a
            // failure, so no escalation valve ever fires on it. Only the
            // functional role may pair with the local backend — and every
            // local functional PASS is frontier-confirmed before it greens a
            // gate (confirm-on-pass in the validation round); the scrutiny
            // role is rejected outright here. Checked FIRST, before the
            // endpoint fields, so the error names the real problem.
            if role == Role::ValidatorScrutiny {
                return Err(EngineError::Config(format!(
                    "{name}.backend \"local\" is rejected: scrutiny is judgment, not a \
                     deterministic mechanical check, and the local validator tier is the \
                     functional role only (KRZ-206b) — a local judgment PASS is the \
                     silent-green failure mode the guarded role split exists to prevent"
                )));
            }
            match role_cfg.base_url.as_deref() {
                Some(url) if !url.trim().is_empty() => {
                    let host = base_url_host(url);
                    if host.is_empty() {
                        return Err(EngineError::Config(format!(
                            "{name}.baseUrl {url:?} is not a valid http/https URL"
                        )));
                    }
                    // Loopback gate, mirroring hookStatus.endpoint: the
                    // engine POSTs the assembled system + user prompt to
                    // this URL from the engine process, OUTSIDE every
                    // sandbox, and takes the reply as the role's model
                    // output; the readiness probe connects to whatever
                    // host:port it names and records reachable/unreachable.
                    // A repo-named remote host is therefore prompt
                    // exfiltration plus a config-driven internal-network
                    // oracle. Operators who really do run a shared endpoint
                    // name its host in the global-layer allowlist.
                    if !host_is_loopback(&host)
                        && !cfg
                            .local_backend_allowed_hosts
                            .iter()
                            .any(|allowed| allowed_host_matches(allowed, &host))
                    {
                        return Err(EngineError::Config(format!(
                            "{name}.baseUrl host {host:?} is not loopback: the engine POSTs \
                             the assembled prompt to it from outside every sandbox and takes \
                             the reply as model output. Use a loopback endpoint, or name the \
                             host in localBackendAllowedHosts in ~/.kranz/config.json (the \
                             global layer only)"
                        )));
                    }
                }
                _ => {
                    return Err(EngineError::Config(format!(
                        "{name}.baseUrl is required when {name}.backend is \"local\""
                    )));
                }
            }

            match role_cfg.context_budget {
                Some(budget) if (1024..=200_000).contains(&budget) => {}
                Some(budget) => {
                    return Err(EngineError::Config(format!(
                        "{name}.contextBudget must be in 1024..=200000, got {budget}"
                    )));
                }
                None => {
                    return Err(EngineError::Config(format!(
                        "{name}.contextBudget is required when {name}.backend is \"local\""
                    )));
                }
            }

            if let Some(temperature) = role_cfg.temperature {
                if !temperature.is_finite() || !(0.0..=2.0).contains(&temperature) {
                    return Err(EngineError::Config(format!(
                        "{name}.temperature must be finite and in 0.0..=2.0, got {temperature}"
                    )));
                }
            }
        }

        if kind == BackendKind::Acp {
            // KRZ-301 lands worker-first: the orchestrator needs
            // streaming-input + resume semantics this backend deliberately
            // rejects at the seam, and the validator roles wait for live
            // soak — refuse those pairings here rather than degrading
            // mid-mission.
            if role != Role::Worker {
                return Err(EngineError::Config(format!(
                    "{name}.backend \"acp\" is supported for the worker role only in this pass \
                     (KRZ-301); validators and the orchestrator stay on their existing backends"
                )));
            }
            match role_cfg.acp_command.as_deref() {
                None if qualified_acp => {}
                Some(command) if !command.trim().is_empty() => {}
                _ => {
                    return Err(EngineError::Config(format!(
                        "{name}.acpCommand is required when {name}.backend is \"acp\" \
                         (the ACP agent executable; extra argv goes in {name}.acpArgs)"
                    )));
                }
            }
        }

        // Kimi is the first backend where reasoning effort is model-constrained:
        // k3 (the thinking-capable flagship) only supports low/high/max, while
        // kimi-for-coding[-highspeed] (not thinking-capable) impose no effort
        // constraint.
        if kind == BackendKind::Kimi
            && effective == DEFAULT_KIMI_MODEL
            && !["low", "high", "max"].contains(&role_cfg.reasoning_effort.as_str())
        {
            return Err(EngineError::Config(format!(
                "{name}.reasoningEffort must be one of [\"low\", \"high\", \"max\"] for kimi model {DEFAULT_KIMI_MODEL:?}, got {:?}",
                role_cfg.reasoning_effort
            )));
        }

        if role == Role::Worker
            && tier < ModelTier::Default
            && !cfg.allow_below_default_worker_model
            && !(cfg.local_route_admitted && kind == BackendKind::Local)
        {
            return Err(EngineError::Config(format!(
                "worker effective model {effective:?} (configured as {:?}) on backend {:?} is below the default worker tier; set \
                 allowBelowDefaultWorkerModel=true on this mission to opt in",
                role_cfg.model,
                kind.as_str()
            )));
        }

        if role == Role::Orchestrator && tier < ModelTier::Frontier {
            return Err(EngineError::Config(format!(
                "orchestrator effective model {effective:?} (configured as {:?}) on backend {:?} is below the frontier-model floor",
                role_cfg.model,
                kind.as_str()
            )));
        }
    }

    if let Some(timeout) = cfg.contract_command_timeout_secs {
        if timeout == 0 || timeout > crate::contract_timeout::MAX_CONTRACT_COMMAND_TIMEOUT_SECS {
            return Err(EngineError::Config(format!(
                "contractCommandTimeoutSecs must be in 1..={}, got {timeout}",
                crate::contract_timeout::MAX_CONTRACT_COMMAND_TIMEOUT_SECS
            )));
        }
    }

    if cfg.standard_gates.iter().any(|gate| gate.trim().is_empty()) {
        return Err(EngineError::Config(
            "standardGates entries must not be empty or whitespace-only".to_string(),
        ));
    }

    validate_build_output_dirs(&cfg.build_output_dirs)?;

    Ok(())
}

/// Refuse a `buildOutputDirs` entry that is empty, absolute, escapes the
/// worktree via `..`, contains a bare `.` or empty component (e.g. `a//b`),
/// contains a NUL byte, or contains a backslash (`/` is the only accepted
/// separator). Public so the build-output removal feature can reuse the
/// same safety check it was validated with.
pub fn validate_build_output_dirs(dirs: &[String]) -> Result<()> {
    for dir in dirs {
        if dir.is_empty() {
            return Err(EngineError::Config(
                "buildOutputDirs entries must not be empty".to_string(),
            ));
        }
        if dir.contains('\0') {
            return Err(EngineError::Config(format!(
                "buildOutputDirs entry {dir:?} must not contain a NUL byte"
            )));
        }
        if dir.contains('\\') {
            return Err(EngineError::Config(format!(
                "buildOutputDirs entry {dir:?} must not contain a backslash; use '/' as the only separator"
            )));
        }
        if dir.starts_with('/') {
            return Err(EngineError::Config(format!(
                "buildOutputDirs entry {dir:?} must be worktree-relative, not absolute"
            )));
        }
        // Windows drive prefix, e.g. `C:/...`.
        let bytes = dir.as_bytes();
        if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
            return Err(EngineError::Config(format!(
                "buildOutputDirs entry {dir:?} must be worktree-relative, not absolute"
            )));
        }
        for component in dir.split('/') {
            if component.is_empty() || component == "." || component == ".." {
                return Err(EngineError::Config(format!(
                    "buildOutputDirs entry {dir:?} must be a clean worktree-relative path \
                     with no empty, \".\", or \"..\" components"
                )));
            }
        }
        // These directories are deleted between runs. Git metadata and the
        // mission record are never build output.
        let first = dir.split('/').next().unwrap_or("");
        if first.eq_ignore_ascii_case(".git") || first.eq_ignore_ascii_case(".kranz") {
            return Err(EngineError::Config(format!(
                "buildOutputDirs entry {dir:?} must not name .git or .kranz"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model is passed to the backend CLI as an argument, so a flag-shaped
    /// or whitespace-bearing name is not a model on any backend.
    #[test]
    fn model_tier_refuses_flag_shaped_and_spaced_names() {
        for kind in [
            BackendKind::Claude,
            BackendKind::Codex,
            BackendKind::Droid,
            BackendKind::Cursor,
        ] {
            for model in [
                "--dangerously-skip",
                "-m",
                "sonnet --flag",
                "son\tnet",
                " sonnet",
            ] {
                assert!(model_tier(kind, model).is_none(), "{kind:?} {model:?}");
            }
        }
        assert!(model_tier(BackendKind::Claude, "sonnet").is_some());
    }

    #[test]
    fn ticket_budget_cannot_be_ignored_even_when_equal_to_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let path =
            crate::ticket::Ticket::scaffold(dir.path(), "budget", "Budget", Some("Goal"), None)
                .unwrap();
        let mut ticket = crate::ticket::Ticket::load(&path).unwrap();
        let mut cfg = MissionConfig::default();
        ticket.max_budget_usd = cfg.orchestrator.max_budget_usd;
        assert!(config_for_ticket(cfg.clone(), &ticket).is_ok());
        cfg.orchestrator.backend = Some("codex".to_owned());
        assert!(config_for_ticket(cfg, &ticket)
            .unwrap_err()
            .to_string()
            .contains("maxBudgetUsd"));
    }

    #[test]
    fn explicitly_requested_session_limits_require_a_capable_backend() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let global = dir.path().join("global.json");
        let project = dir.path().join("project.json");
        let layers = [
            (global.clone(), Layer::Global),
            (project.clone(), Layer::Project),
        ];
        for backend in ["codex", "droid", "cursor", "acp", "kimi", "local"] {
            std::fs::write(&project, json!({"worker":{"backend": backend}}).to_string()).unwrap();
            std::fs::write(&global, "{}").unwrap();
            let cfg = load_layers_with_roles(&layers).unwrap();
            assert_eq!(cfg.worker.max_turns, None);
            assert_eq!(cfg.worker.max_budget_usd, None);
            for patch in [
                json!({"worker":{"maxTurns":50}}),
                json!({"worker":{"maxBudgetUsd":10.0}}),
            ] {
                std::fs::write(&global, patch.to_string()).unwrap();
                let msg = load_layers_with_roles(&layers).unwrap_err().to_string();
                assert!(msg.contains("cannot be enforced"), "{msg}");
                assert!(apply_validated_patch(&cfg, &patch).is_err());
            }
        }
        std::fs::write(&project, json!({"workerCandidates":[{"backend":"claude","model":"opus"},{"backend":"codex","model":"gpt-5-codex"}]}).to_string()).unwrap();
        assert!(load_layers_with_roles(&layers)
            .unwrap_err()
            .to_string()
            .contains("worker.maxBudgetUsd"));
        let cfg = MissionConfig::default();
        assert!(apply_validated_patch(&cfg, &json!({"worker":{"backend":"codex"}})).is_err());
        let uncapped = apply_validated_patch(
            &cfg,
            &json!({"worker":{"backend":"codex","maxTurns":null,"maxBudgetUsd":null}}),
        )
        .unwrap();
        assert!(uncapped.worker.max_turns.is_none() && uncapped.worker.max_budget_usd.is_none());
        let (restored, patch) = validated_change(
            &uncapped,
            &json!({"worker":{"backend":"claude"}}),
            PatchSource::Inbox,
        )
        .unwrap();
        assert_eq!(restored.worker.max_turns, cfg.worker.max_turns);
        assert_eq!(patch["worker"]["maxBudgetUsd"], 10.0);
        assert_eq!(patch["worker"]["maxTurns"], 50);
        std::fs::write(&project, "{}").unwrap();
        for request in [
            json!({"worker":{"baseUrl":"http://127.0.0.1:8080","contextBudget":8192}}),
            json!({"worker":{"backend":"codex"}}),
        ] {
            let error = compose_layers(&layers, Some(&request)).unwrap_err();
            assert!(error.to_string().contains("worker.maxBudgetUsd"));
        }
        let mut routed = cfg;
        routed.worker.max_turns = Some(3);
        routed.worker.backend = Some("local".into());
        assert!(validate_session_limits(&routed).is_err());
    }

    #[test]
    fn default_planning_idle_release_minutes_is_30() {
        assert_eq!(MissionConfig::default().planning_idle_release_minutes, 30);
    }

    #[test]
    fn default_serializes_camel_case_planning_idle_release_minutes() {
        let value = serde_json::to_value(MissionConfig::default()).unwrap();
        assert_eq!(value["planningIdleReleaseMinutes"], 30);
    }

    #[test]
    fn layer_overrides_planning_idle_release_minutes() {
        let dir = tempfile::tempdir().unwrap();
        let layer_path = dir.path().join("config.json");
        std::fs::write(&layer_path, r#"{"planningIdleReleaseMinutes": 5}"#).unwrap();

        let cfg = load_layers(&[layer_path]).unwrap();
        assert_eq!(cfg.planning_idle_release_minutes, 5);
    }

    #[test]
    fn absent_key_in_layer_keeps_default() {
        let dir = tempfile::tempdir().unwrap();
        let layer_path = dir.path().join("config.json");
        std::fs::write(&layer_path, r#"{"maxRespawns": 3}"#).unwrap();

        let cfg = load_layers(&[layer_path]).unwrap();
        assert_eq!(cfg.planning_idle_release_minutes, 30);
    }

    #[test]
    fn default_auto_work_is_false() {
        assert!(!MissionConfig::default().auto_work);
    }

    #[test]
    fn default_serializes_camel_case_auto_work() {
        let value = serde_json::to_value(MissionConfig::default()).unwrap();
        assert_eq!(value["autoWork"], false);
    }

    #[test]
    fn default_serializes_camel_case_considered_alternatives_thresholds() {
        let value = serde_json::to_value(MissionConfig::default()).unwrap();
        assert_eq!(value["consideredAlternativesFeatureThreshold"], 4);
        assert_eq!(value["consideredAlternativesTouchSetThreshold"], 4);
        assert_eq!(value["consideredAlternativesHighUsdThreshold"], 0.0);
    }

    #[test]
    fn layer_overrides_considered_alternatives_thresholds() {
        let dir = tempfile::tempdir().unwrap();
        let layer_path = dir.path().join("config.json");
        std::fs::write(
            &layer_path,
            r#"{
                "consideredAlternativesFeatureThreshold": 2,
                "consideredAlternativesTouchSetThreshold": 3,
                "consideredAlternativesHighUsdThreshold": 9.5
            }"#,
        )
        .unwrap();

        let cfg = load_layers(&[layer_path]).unwrap();
        assert_eq!(cfg.considered_alternatives_feature_threshold, 2);
        assert_eq!(cfg.considered_alternatives_touch_set_threshold, 3);
        assert_eq!(cfg.considered_alternatives_high_usd_threshold, 9.5);
    }

    #[test]
    fn default_serializes_camel_case_worker_floor_opt_in() {
        let value = serde_json::to_value(MissionConfig::default()).unwrap();
        assert_eq!(value["allowBelowDefaultWorkerModel"], false);
    }

    #[test]
    fn layer_overrides_auto_work() {
        let dir = tempfile::tempdir().unwrap();
        let layer_path = dir.path().join("config.json");
        std::fs::write(&layer_path, r#"{"autoWork": true}"#).unwrap();

        let cfg = load_layers(&[layer_path]).unwrap();
        assert!(cfg.auto_work);
    }

    /// The uncontained-validator degrade opt-in (ticket
    /// `validator-containment-degrade-fail-closed`): additive — absent (every
    /// pre-existing config and old `mission.created` payload) deserializes to
    /// the FAIL-CLOSED default; the explicit `true` opts back into the loud
    /// degrade.
    #[test]
    fn validator_allow_uncontained_degrade_defaults_off_and_parses_opt_in() {
        assert!(!MissionConfig::default().validator_allow_uncontained_degrade);
        let value = serde_json::to_value(MissionConfig::default()).unwrap();
        assert_eq!(value["validatorAllowUncontainedDegrade"], false);

        let dir = tempfile::tempdir().unwrap();
        let layer_path = dir.path().join("config.json");
        std::fs::write(&layer_path, r#"{"validatorAllowUncontainedDegrade": true}"#).unwrap();
        let cfg = load_layers(&[layer_path]).unwrap();
        assert!(cfg.validator_allow_uncontained_degrade);

        // A layer naming unrelated keys only (the old-config shape) keeps the
        // fail-closed default.
        let layer_path = dir.path().join("config-old.json");
        std::fs::write(&layer_path, r#"{"maxRespawns": 3}"#).unwrap();
        let cfg = load_layers(&[layer_path]).unwrap();
        assert!(!cfg.validator_allow_uncontained_degrade);
    }

    #[test]
    fn contract_env_passthrough_defaults_empty_and_parses_camel_case() {
        // Additive contract change: absent key (every pre-existing config and
        // every old mission.created event payload) deserializes to empty.
        assert!(MissionConfig::default().contract_env_passthrough.is_empty());
        let value = serde_json::to_value(MissionConfig::default()).unwrap();
        assert_eq!(value["contractEnvPassthrough"], serde_json::json!([]));

        let dir = tempfile::tempdir().unwrap();
        let layer_path = dir.path().join("config.json");
        std::fs::write(
            &layer_path,
            r#"{"contractEnvPassthrough": ["NPM_TOKEN", "REGISTRY_BASIC_AUTH"]}"#,
        )
        .unwrap();
        let cfg = load_layers(&[layer_path]).unwrap();
        assert_eq!(
            cfg.contract_env_passthrough,
            vec!["NPM_TOKEN".to_string(), "REGISTRY_BASIC_AUTH".to_string()]
        );
        // A layer naming unrelated keys only (the old-config shape) leaves
        // the passthrough empty.
        let layer_path = dir.path().join("config-old.json");
        std::fs::write(&layer_path, r#"{"maxRespawns": 3}"#).unwrap();
        let cfg = load_layers(&[layer_path]).unwrap();
        assert!(cfg.contract_env_passthrough.is_empty());
    }

    #[test]
    fn absent_auto_work_key_keeps_default() {
        let dir = tempfile::tempdir().unwrap();
        let layer_path = dir.path().join("config.json");
        std::fs::write(&layer_path, r#"{"maxRespawns": 3}"#).unwrap();

        let cfg = load_layers(&[layer_path]).unwrap();
        assert!(!cfg.auto_work);
    }

    /// Composition audit (ticket `config-fail-open-audit`): layered config
    /// arrays REPLACE wholesale (deep_merge semantics — a project layer
    /// overrides a global layer's list). That replace is safe ONLY because
    /// the deny floor is compiled in: `denyPatterns` from any layer can
    /// replace another layer's entries but can never strip the built-in
    /// worker deny list, which `permissions::for_role` appends to. This pins
    /// both halves of the contract: the documented replace semantics, and
    /// the floor's unreachability by replacement.
    #[test]
    fn composition_audit_layered_deny_patterns_replace_but_never_strip_the_builtin_floor() {
        let dir = tempfile::tempdir().unwrap();
        let global = dir.path().join("global.json");
        std::fs::write(&global, r#"{"denyPatterns": ["git push --force"]}"#).unwrap();
        let project = dir.path().join("project.json");
        std::fs::write(&project, r#"{"denyPatterns": ["rm -rf *"]}"#).unwrap();

        let cfg = load_layers(&[global, project]).unwrap();
        // Replace semantics across layers: the later list wins wholesale.
        assert_eq!(cfg.deny_patterns, vec!["rm -rf *".to_string()]);

        // The built-in §4.7 floor is compiled in, so no layer shape can
        // remove it: the worker profile carries every built-in rule plus
        // (only) the winning layer's custom entry.
        let profile = crate::permissions::for_role(Role::Worker, &cfg, &[], &[], &[]);
        for builtin in [
            "Bash(git push*)",
            "Bash(sudo*)",
            "Bash(curl*)",
            "WebFetch",
            "WebSearch",
        ] {
            assert!(
                profile.disallowed_tools.iter().any(|r| r == builtin),
                "the built-in deny {builtin} must survive layered replacement"
            );
        }
        assert!(profile
            .disallowed_tools
            .iter()
            .any(|r| r == "Bash(rm -rf *)"));
        assert!(!profile
            .disallowed_tools
            .iter()
            .any(|r| r == "Bash(git push --force*)"));
    }

    #[test]
    fn default_config_serializes_without_backend_field() {
        let value = serde_json::to_value(MissionConfig::default()).unwrap();
        for role in [
            "orchestrator",
            "worker",
            "validatorScrutiny",
            "validatorFunctional",
        ] {
            let obj = value[role].as_object().unwrap();
            assert!(
                !obj.contains_key("backend"),
                "{role} should not serialize a backend key by default"
            );
        }
    }

    #[test]
    fn validate_accepts_known_backends_for_each_role() {
        for role in [
            Role::Orchestrator,
            Role::Worker,
            Role::ValidatorScrutiny,
            Role::ValidatorFunctional,
        ] {
            for backend in [None, Some("claude"), Some("codex")] {
                let mut cfg = MissionConfig::default();
                cfg.role_mut_for_test(role).backend = backend.map(|s| s.to_string());
                assert!(
                    validate(&cfg).is_ok(),
                    "{role:?} backend {backend:?} should be accepted"
                );
            }
        }
    }

    #[test]
    fn validate_accepts_droid_scrutiny_backend_with_legacy_default_model() {
        let mut cfg = MissionConfig::default();
        cfg.validator_scrutiny.backend = Some("droid".into());
        assert!(validate(&cfg).is_ok());
        assert_eq!(
            effective_model(
                Role::ValidatorScrutiny,
                BackendKind::Droid,
                &cfg.validator_scrutiny.model
            ),
            DEFAULT_DROID_MODEL
        );
    }

    #[test]
    fn validate_rejects_unknown_backend_on_any_role() {
        for role in [
            Role::Orchestrator,
            Role::Worker,
            Role::ValidatorScrutiny,
            Role::ValidatorFunctional,
        ] {
            let mut cfg = MissionConfig::default();
            cfg.role_mut_for_test(role).backend = Some("gemini".into());
            assert!(validate(&cfg).is_err(), "{role:?} should reject gemini");
        }
    }

    #[test]
    fn validate_rejects_unknown_backend_model_combos() {
        let mut cfg = MissionConfig::default();
        cfg.worker.model = "kranz-test-model".into();
        assert!(validate(&cfg).is_err());

        let mut cfg = MissionConfig::default();
        cfg.validator_functional.backend = Some("codex".into());
        cfg.validator_functional.model = "claude-sonnet-5".into();
        assert!(validate(&cfg).is_err());

        let mut cfg = MissionConfig::default();
        cfg.validator_scrutiny.backend = Some("droid".into());
        cfg.validator_scrutiny.model = "gpt-5-codex".into();
        assert!(validate(&cfg).is_err());
    }

    #[test]
    fn validate_enforces_worker_floor_with_explicit_opt_in() {
        let mut cfg = MissionConfig::default();
        cfg.worker.model = "haiku".into();
        assert!(validate(&cfg).is_err());
        cfg.allow_below_default_worker_model = true;
        assert!(validate(&cfg).is_ok());

        let mut cfg = MissionConfig::default();
        cfg.worker.backend = Some("droid".into());
        assert!(
            validate(&cfg).is_err(),
            "droid's legacy default GLM worker is below the default tier"
        );
        cfg.allow_below_default_worker_model = true;
        assert!(validate(&cfg).is_ok());
    }

    #[test]
    fn floor_violations_lead_with_the_effective_model() {
        // A role that keeps its default model on a non-Claude backend runs
        // the backend default, not the configured name — floor messages must
        // lead with that effective model so a revert to naming only the
        // configured model cannot ship silently.
        let mut cfg = MissionConfig::default();
        cfg.worker.backend = Some("droid".into());
        let configured = cfg.worker.model.clone();
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(
            err.contains(&format!("worker effective model {DEFAULT_DROID_MODEL:?}")),
            "{err}"
        );
        assert!(
            err.contains(&format!("(configured as {configured:?})")),
            "{err}"
        );

        let mut cfg = MissionConfig::default();
        cfg.orchestrator.backend = Some("droid".into());
        let configured = cfg.orchestrator.model.clone();
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(
            err.contains(&format!(
                "orchestrator effective model {DEFAULT_DROID_MODEL:?}"
            )),
            "{err}"
        );
        assert!(
            err.contains(&format!("(configured as {configured:?})")),
            "{err}"
        );
    }

    #[test]
    fn validate_enforces_orchestrator_frontier_floor() {
        let mut cfg = MissionConfig::default();
        cfg.orchestrator.model = "sonnet".into();
        assert!(validate(&cfg).is_err());

        let mut cfg = MissionConfig::default();
        cfg.orchestrator.backend = Some("droid".into());
        assert!(
            validate(&cfg).is_err(),
            "droid's legacy default GLM model is not a planner frontier model"
        );

        let mut cfg = MissionConfig::default();
        cfg.orchestrator.backend = Some("droid".into());
        cfg.orchestrator.model = "claude-fable-5".into();
        assert!(validate(&cfg).is_ok());
    }

    #[test]
    fn validate_allows_scrutiny_on_any_supported_tier() {
        for (backend, model) in [
            (Some("claude"), "haiku"),
            (Some("claude"), "sonnet"),
            (Some("claude"), "opus"),
            (Some("codex"), DEFAULT_CODEX_MODEL),
            (Some("droid"), DEFAULT_DROID_MODEL),
            (Some("droid"), "claude-fable-5"),
            (Some("kimi"), DEFAULT_KIMI_MODEL),
            (Some("kimi"), "kimi-code/kimi-for-coding"),
        ] {
            let mut cfg = MissionConfig::default();
            cfg.validator_scrutiny.backend = backend.map(|s| s.to_string());
            cfg.validator_scrutiny.model = model.to_string();
            assert!(
                validate(&cfg).is_ok(),
                "scrutiny should accept {backend:?} / {model}"
            );
        }
    }

    #[test]
    fn validate_accepts_kimi_k3_for_supported_efforts() {
        for effort in ["low", "high", "max"] {
            let mut cfg = MissionConfig::default();
            cfg.validator_scrutiny.backend = Some("kimi".into());
            cfg.validator_scrutiny.model = DEFAULT_KIMI_MODEL.into();
            cfg.validator_scrutiny.reasoning_effort = effort.into();
            assert!(
                validate(&cfg).is_ok(),
                "kimi k3 should accept effort {effort}"
            );
        }
    }

    #[test]
    fn guarded_local_validator_scrutiny_cannot_be_configured_local() {
        // KRZ-206b: scrutiny is judgment; the local validator tier is the
        // functional role only. The rejection names the role, and fires
        // whether or not the endpoint fields are present (the role guard is
        // the real problem, never the missing baseUrl).
        let mut cfg = MissionConfig::default();
        cfg.validator_scrutiny.backend = Some("local".into());
        cfg.validator_scrutiny.base_url = Some("http://127.0.0.1:8080".into());
        cfg.validator_scrutiny.context_budget = Some(8192);
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(
            err.contains("validatorScrutiny.backend \"local\" is rejected"),
            "the rejection must name the role: {err}"
        );

        let mut cfg = MissionConfig::default();
        cfg.validator_scrutiny.backend = Some("local".into());
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(
            err.contains("validatorScrutiny.backend \"local\" is rejected"),
            "the role guard must fire before the endpoint checks: {err}"
        );
    }

    #[test]
    fn guarded_local_validator_functional_may_be_configured_local() {
        // KRZ-206b: the functional role may select the local backend for
        // deterministic mechanical checks (contract-command pass/fail); the
        // same endpoint requirements as any local-backed role apply, and
        // every local PASS is frontier-confirmed at the validation round.
        let mut cfg = MissionConfig::default();
        cfg.validator_functional.backend = Some("local".into());
        cfg.validator_functional.base_url = Some("http://127.0.0.1:8080".into());
        cfg.validator_functional.context_budget = Some(8192);
        assert!(
            validate(&cfg).is_ok(),
            "functional + local with a valid endpoint must be accepted"
        );

        // The endpoint fields stay required — a local functional validator
        // with nowhere to point is a config error, exactly as before.
        let mut cfg = MissionConfig::default();
        cfg.validator_functional.backend = Some("local".into());
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(
            err.contains("validatorFunctional.baseUrl is required"),
            "endpoint requirements must still apply to the functional role: {err}"
        );
    }

    #[test]
    fn validate_rejects_kimi_k3_for_unsupported_efforts() {
        for effort in ["medium", "xhigh"] {
            let mut cfg = MissionConfig::default();
            cfg.validator_scrutiny.backend = Some("kimi".into());
            cfg.validator_scrutiny.model = DEFAULT_KIMI_MODEL.into();
            cfg.validator_scrutiny.reasoning_effort = effort.into();
            let err = validate(&cfg).unwrap_err().to_string();
            assert!(
                err.contains("reasoningEffort"),
                "kimi k3 should reject effort {effort}: {err}"
            );
        }
    }

    #[test]
    fn validate_kimi_for_coding_imposes_no_effort_constraint() {
        for effort in ["low", "medium", "high", "xhigh", "max"] {
            let mut cfg = MissionConfig::default();
            cfg.validator_scrutiny.backend = Some("kimi".into());
            cfg.validator_scrutiny.model = "kimi-code/kimi-for-coding".into();
            cfg.validator_scrutiny.reasoning_effort = effort.into();
            assert!(
                validate(&cfg).is_ok(),
                "kimi-for-coding should accept any effort, got {effort} err"
            );
        }
    }

    #[test]
    fn validate_rejects_unsupported_kimi_model() {
        let mut cfg = MissionConfig::default();
        cfg.validator_scrutiny.backend = Some("kimi".into());
        cfg.validator_scrutiny.model = "kimi-unknown-model".into();
        assert!(validate(&cfg).is_err());
    }

    #[test]
    fn sandbox_config_defaults_to_off() {
        let cfg = MissionConfig::default();
        for role in [
            &cfg.orchestrator,
            &cfg.worker,
            &cfg.validator_scrutiny,
            &cfg.validator_functional,
        ] {
            assert_eq!(role.sandbox.enforce, crate::types::SandboxEnforce::Off);
            assert!(role.sandbox.extra_write.is_empty());
            assert!(role.sandbox.egress.is_empty());
        }
        assert!(validate(&cfg).is_ok());
    }

    #[test]
    fn sandbox_config_parses_fs() {
        let dir = tempfile::tempdir().unwrap();
        let layer_path = dir.path().join("config.json");
        std::fs::write(
            &layer_path,
            r#"{"worker":{"sandbox":{"enforce":"fs","extraWrite":["~/.cargo"]}}}"#,
        )
        .unwrap();

        let cfg = load_layers(&[layer_path]).unwrap();
        assert_eq!(cfg.worker.sandbox.enforce, crate::types::SandboxEnforce::Fs);
        assert_eq!(cfg.worker.sandbox.extra_write, vec!["~/.cargo".to_string()]);
        // Other roles remain untouched by the partial patch.
        assert_eq!(
            cfg.orchestrator.sandbox.enforce,
            crate::types::SandboxEnforce::Off
        );
    }

    #[test]
    fn sandbox_config_gate_pty_defaults_off_and_is_absent_until_set() {
        let mut cfg = MissionConfig::default();
        assert!(!cfg.worker.sandbox.gate_pty);
        let value = serde_json::to_value(&cfg).unwrap();
        assert!(value["worker"]["sandbox"].get("gatePty").is_none());

        cfg.worker.sandbox.gate_pty = true;
        let value = serde_json::to_value(&cfg).unwrap();
        assert_eq!(value["worker"]["sandbox"]["gatePty"], true);
        let roundtripped: MissionConfig = serde_json::from_value(value).unwrap();
        assert_eq!(roundtripped, cfg);
    }

    #[test]
    fn sandbox_config_extra_write_roundtrips() {
        let mut cfg = MissionConfig::default();
        cfg.worker.sandbox.enforce = crate::types::SandboxEnforce::FsNet;
        cfg.worker.sandbox.extra_write = vec!["~/.cargo".into(), "~/.npm".into()];
        cfg.worker.sandbox.egress = vec!["registry.npmjs.org:443".into()];

        let value = serde_json::to_value(&cfg).unwrap();
        assert_eq!(value["worker"]["sandbox"]["enforce"], "fs+net");
        assert_eq!(
            value["worker"]["sandbox"]["extraWrite"],
            serde_json::json!(["~/.cargo", "~/.npm"])
        );
        assert_eq!(
            value["worker"]["sandbox"]["egress"],
            serde_json::json!(["registry.npmjs.org:443"])
        );

        let roundtripped: MissionConfig = serde_json::from_value(value).unwrap();
        assert_eq!(roundtripped, cfg);
    }

    #[test]
    fn sandbox_config_parses_fs_plus_net() {
        let dir = tempfile::tempdir().unwrap();
        let layer_path = dir.path().join("config.json");
        std::fs::write(
            &layer_path,
            r#"{"worker":{"sandbox":{"enforce":"fs+net","egress":["crates.io:443"]}}}"#,
        )
        .unwrap();

        let cfg = load_layers(&[layer_path]).unwrap();
        assert_eq!(
            cfg.worker.sandbox.enforce,
            crate::types::SandboxEnforce::FsNet
        );
        assert_eq!(cfg.worker.sandbox.egress, vec!["crates.io:443"]);
    }

    #[test]
    fn only_claude_declares_sandbox_enforcement_support() {
        assert!(BackendKind::Claude.supports_sandbox_enforcement());
        for kind in [
            BackendKind::Codex,
            BackendKind::Droid,
            BackendKind::Kimi,
            BackendKind::Local,
            BackendKind::Cursor,
        ] {
            assert!(
                !kind.supports_sandbox_enforcement(),
                "{kind:?} must not claim sandbox enforcement support"
            );
        }
    }

    #[test]
    fn validate_rejects_enforced_sandbox_on_non_claude_backends() {
        for backend in ["codex", "droid", "kimi", "cursor"] {
            for enforce in [
                crate::types::SandboxEnforce::Fs,
                crate::types::SandboxEnforce::FsNet,
            ] {
                let mut cfg = MissionConfig::default();
                cfg.validator_scrutiny.backend = Some(backend.into());
                cfg.validator_scrutiny.sandbox.enforce = enforce;
                let err = validate(&cfg).unwrap_err().to_string();
                // The error must name the backend, the requested enforce
                // mode, and the remedy.
                assert!(err.contains("validatorScrutiny"), "{err}");
                assert!(err.contains(backend), "{err}");
                assert!(err.contains(enforce.as_str()), "{err}");
                assert!(err.contains("sandbox.enforce=off"), "{err}");
                assert!(err.contains("claude"), "{err}");
            }
        }
    }

    #[test]
    fn validate_rejects_enforced_sandbox_on_codex_worker() {
        let mut cfg = MissionConfig::default();
        cfg.worker.backend = Some("codex".into());
        cfg.worker.sandbox.enforce = crate::types::SandboxEnforce::Fs;
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(err.contains("worker.backend"), "{err}");
        assert!(err.contains("codex"), "{err}");
        assert!(err.contains("sandbox.enforce=off"), "{err}");
    }

    #[test]
    fn validate_rejects_enforced_sandbox_on_local_backend() {
        // The local backend makes its HTTP call in the engine process — no
        // child to wrap — so an enforced sandbox would be silently ignored.
        let mut cfg = local_worker_cfg();
        cfg.worker.sandbox.enforce = crate::types::SandboxEnforce::FsNet;
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(err.contains("local"), "{err}");
        assert!(err.contains("fs+net"), "{err}");
    }

    #[test]
    fn validate_rejects_container_provider_on_non_claude_backend() {
        // `provider = "container"` with an enforced mode is still an enforced
        // sandbox the backend cannot honor.
        let mut cfg = MissionConfig::default();
        cfg.validator_scrutiny.backend = Some("droid".into());
        cfg.validator_scrutiny.sandbox.enforce = crate::types::SandboxEnforce::Fs;
        cfg.validator_scrutiny.sandbox.provider = crate::types::SandboxProvider::Container;
        assert!(validate(&cfg).is_err());
    }

    #[test]
    fn container_net_boundary_is_hard_only_for_process_or_empty_egress() {
        // The process provider's fs+net boundary is the OS profile itself
        // (Seatbelt loopback-only on macOS, bwrap --unshare-net on Linux), so
        // the proxy hop is the only reachable way out regardless of the list.
        assert!(crate::types::SandboxProvider::Process
            .enforces_hard_net_boundary(&["crates.io:443".to_string()]));
        // This static helper remains false for container + non-empty egress
        // because only session runtime provisioning supplies that boundary;
        // engine-run gates use the helper to keep refusing the pair.
        assert!(crate::types::SandboxProvider::Container.enforces_hard_net_boundary(&[]));
        assert!(!crate::types::SandboxProvider::Container
            .enforces_hard_net_boundary(&["crates.io:443".to_string()]));
    }

    #[test]
    fn validate_accepts_container_fs_net_with_egress_list_for_runtime_resolution() {
        // The role config can now request the hard internal-network relay.
        // Runtime resolution still fails closed unless Docker is available.
        let mut cfg = MissionConfig::default();
        cfg.worker.sandbox.enforce = crate::types::SandboxEnforce::FsNet;
        cfg.worker.sandbox.provider = crate::types::SandboxProvider::Container;
        cfg.worker.sandbox.egress = vec!["crates.io:443".into()];
        assert!(validate(&cfg).is_ok());
    }

    #[test]
    fn validate_accepts_container_fs_and_container_fs_net_with_empty_egress() {
        // `fs` claims no network enforcement at all, and fs+net with an empty
        // egress list maps to the hard `--network none` boundary — both
        // honest postures for the container provider.
        for enforce in [
            crate::types::SandboxEnforce::Fs,
            crate::types::SandboxEnforce::FsNet,
        ] {
            let mut cfg = MissionConfig::default();
            cfg.worker.sandbox.enforce = enforce;
            cfg.worker.sandbox.provider = crate::types::SandboxProvider::Container;
            assert!(
                validate(&cfg).is_ok(),
                "container provider with sandbox.enforce={} and an empty egress list must validate",
                enforce.as_str()
            );
        }
    }

    #[test]
    fn validate_accepts_process_fs_net_with_egress_list() {
        // The process provider keeps its kernel boundary (Seatbelt loopback /
        // bwrap --unshare-net) regardless of the egress list — unchanged.
        let mut cfg = MissionConfig::default();
        cfg.worker.sandbox.enforce = crate::types::SandboxEnforce::FsNet;
        cfg.worker.sandbox.egress = vec!["crates.io:443".into()];
        assert!(
            validate(&cfg).is_ok(),
            "process provider fs+net with an egress list must still validate"
        );
    }

    #[test]
    fn validate_accepts_enforced_sandbox_on_claude_backend() {
        for backend in [None, Some("claude")] {
            for enforce in [
                crate::types::SandboxEnforce::Fs,
                crate::types::SandboxEnforce::FsNet,
            ] {
                let mut cfg = MissionConfig::default();
                cfg.worker.backend = backend.map(|s| s.to_string());
                cfg.worker.sandbox.enforce = enforce;
                assert!(
                    validate(&cfg).is_ok(),
                    "claude worker with sandbox.enforce={} must validate",
                    enforce.as_str()
                );
            }
        }
    }

    #[test]
    fn validate_accepts_sandbox_off_on_every_backend() {
        for backend in ["codex", "droid", "kimi", "cursor"] {
            let mut cfg = MissionConfig::default();
            cfg.validator_scrutiny.backend = Some(backend.into());
            assert_eq!(
                cfg.validator_scrutiny.sandbox.enforce,
                crate::types::SandboxEnforce::Off
            );
            assert!(
                validate(&cfg).is_ok(),
                "{backend} with sandbox.enforce=off must validate"
            );
        }
        assert!(
            validate(&local_worker_cfg()).is_ok(),
            "local with sandbox.enforce=off must validate"
        );
    }

    fn local_role_cfg() -> crate::types::RoleConfig {
        crate::types::RoleConfig {
            backend: Some("local".into()),
            model: "my-local-model".into(),
            base_url: Some("http://localhost:8080".into()),
            context_budget: Some(8192),
            ..MissionConfig::default().worker
        }
    }

    fn local_worker_cfg() -> MissionConfig {
        MissionConfig {
            worker: local_role_cfg(),
            allow_below_default_worker_model: true,
            ..MissionConfig::default()
        }
    }

    /// ACP (KRZ-301): the worker-role-only backend wiring — parse, role
    /// restriction, required command, model-tier opt-in.
    fn acp_worker_cfg() -> MissionConfig {
        let mut cfg = MissionConfig {
            allow_below_default_worker_model: true,
            ..MissionConfig::default()
        };
        cfg.worker.backend = Some("acp".into());
        cfg.worker.acp_command = Some("/opt/bin/my-acp-agent".into());
        cfg.worker.acp_args = vec!["--serve".into()];
        cfg
    }

    #[test]
    fn backend_acp_config_round_trips_and_parses() {
        assert_eq!(parse_backend(Some("acp")), Ok(BackendKind::Acp));
        let cfg = acp_worker_cfg();
        assert_eq!(cfg.backend_kind(Role::Worker), BackendKind::Acp);
        assert_eq!(BackendKind::Acp.as_str(), "acp");
        assert!(!BackendKind::Acp.supports_sandbox_enforcement());
        assert!(!BackendKind::Acp.reports_cache_read_tokens());
        assert!(!BackendKind::Acp.reports_cache_write_tokens());
        assert!(
            validate(&cfg).is_ok(),
            "worker + acpCommand + the below-default opt-in must validate"
        );
    }

    #[test]
    fn backend_acp_config_requires_worker_role_and_command() {
        // Validators and the orchestrator are refused (KRZ-301 lands
        // worker-first).
        for role in [
            Role::Orchestrator,
            Role::ValidatorScrutiny,
            Role::ValidatorFunctional,
        ] {
            let mut cfg = acp_worker_cfg();
            let role_cfg = match role {
                Role::Orchestrator => &mut cfg.orchestrator,
                Role::ValidatorScrutiny => &mut cfg.validator_scrutiny,
                Role::ValidatorFunctional => &mut cfg.validator_functional,
                Role::Worker => unreachable!("loop excludes the worker"),
            };
            role_cfg.backend = Some("acp".into());
            role_cfg.acp_command = Some("/opt/bin/my-acp-agent".into());
            let err = validate(&cfg).expect_err("non-worker acp must be refused");
            assert!(
                err.to_string().contains("worker role only"),
                "refusal must name the role restriction: {err}"
            );
        }

        // The command is required (and a blank one is as good as absent).
        let mut cfg = acp_worker_cfg();
        cfg.worker.acp_command = None;
        let err = validate(&cfg).expect_err("missing acpCommand must be refused");
        assert!(err.to_string().contains("acpCommand"), "{err}");
        cfg.worker.acp_command = Some("   ".into());
        assert!(validate(&cfg).is_err(), "blank acpCommand must be refused");

        // ACP model ids are free-form → uniformly below-default → the
        // worker needs the explicit opt-in, same as local.
        let mut cfg = acp_worker_cfg();
        cfg.allow_below_default_worker_model = false;
        let err = validate(&cfg).expect_err("below-default acp worker needs the opt-in");
        assert!(
            err.to_string().contains("allowBelowDefaultWorkerModel"),
            "{err}"
        );
    }

    #[test]
    fn local_config_requires_base_url() {
        let mut cfg = local_worker_cfg();

        cfg.worker.base_url = None;
        assert!(
            validate(&cfg).is_err(),
            "missing baseUrl should be rejected"
        );

        cfg.worker.base_url = Some("not a url".into());
        assert!(
            validate(&cfg).is_err(),
            "unparseable baseUrl should be rejected"
        );

        cfg.worker.base_url = Some("http://localhost:8080".into());
        assert!(
            validate(&cfg).is_ok(),
            "valid http baseUrl should be accepted"
        );

        // A well-formed https URL at a NON-loopback host is refused unless
        // the operator allowlisted the host (audit 2026-09-01, MEDIUM
        // baseUrl): the engine POSTs the assembled prompt there from outside
        // every sandbox.
        cfg.worker.base_url = Some("https://models.internal/v1".into());
        assert!(
            validate(&cfg).is_err(),
            "a remote baseUrl needs the operator's allowlist"
        );
        cfg.local_backend_allowed_hosts = vec!["models.internal".into()];
        assert!(
            validate(&cfg).is_ok(),
            "valid https baseUrl at an allowlisted host should be accepted"
        );
        cfg.local_backend_allowed_hosts.clear();

        cfg.worker.base_url = Some("http://127.0.0.1".into());
        assert!(
            validate(&cfg).is_ok(),
            "bare ip host baseUrl should be accepted"
        );

        cfg.worker.base_url = Some("http://:8080".into());
        assert!(
            validate(&cfg).is_err(),
            "host-less authority with port should be rejected"
        );

        cfg.worker.base_url = Some("http://@".into());
        assert!(
            validate(&cfg).is_err(),
            "userinfo-only authority should be rejected"
        );

        cfg.worker.base_url = Some("http://@:8080".into());
        assert!(
            validate(&cfg).is_err(),
            "userinfo with port and no host should be rejected"
        );
    }

    #[test]
    fn local_config_requires_context_budget_in_range() {
        let mut cfg = local_worker_cfg();

        cfg.worker.context_budget = Some(1023);
        assert!(validate(&cfg).is_err(), "1023 is below the floor");

        cfg.worker.context_budget = Some(200_001);
        assert!(validate(&cfg).is_err(), "200001 is above the ceiling");

        cfg.worker.context_budget = None;
        assert!(validate(&cfg).is_err(), "missing contextBudget is rejected");

        cfg.worker.context_budget = Some(8192);
        assert!(validate(&cfg).is_ok(), "8192 is in range");
    }

    #[test]
    fn local_config_rejects_out_of_range_temperature() {
        let mut cfg = local_worker_cfg();

        cfg.worker.temperature = Some(2.1);
        assert!(validate(&cfg).is_err(), "2.1 is above the ceiling");

        cfg.worker.temperature = Some(-0.1);
        assert!(validate(&cfg).is_err(), "-0.1 is below the floor");

        cfg.worker.temperature = Some(0.7);
        assert!(validate(&cfg).is_ok(), "0.7 is in range");

        cfg.worker.temperature = None;
        assert!(validate(&cfg).is_ok(), "absent temperature is fine");
    }

    #[test]
    fn local_config_worker_below_default_needs_optin() {
        let mut cfg = local_worker_cfg();
        cfg.allow_below_default_worker_model = false;
        assert!(
            validate(&cfg).is_err(),
            "local worker below-default tier requires opt-in"
        );

        cfg.allow_below_default_worker_model = true;
        assert!(
            validate(&cfg).is_ok(),
            "local worker accepted once opted in"
        );
    }

    #[test]
    fn local_config_orchestrator_local_always_rejected() {
        let cfg = MissionConfig {
            orchestrator: local_role_cfg(),
            allow_below_default_worker_model: true,
            ..MissionConfig::default()
        };
        assert!(
            validate(&cfg).is_err(),
            "local orchestrator always fails the frontier floor"
        );
    }

    #[test]
    fn local_config_model_tier_below_default_for_any_nonempty() {
        assert_eq!(
            model_tier(BackendKind::Local, "any-model-id"),
            Some(ModelTier::BelowDefault)
        );
        assert_eq!(model_tier(BackendKind::Local, ""), None);
        assert_eq!(model_tier(BackendKind::Local, "   "), None);
    }

    #[test]
    fn local_config_effective_model_passes_through_verbatim_and_never_panics() {
        assert_eq!(
            effective_model(Role::Worker, BackendKind::Local, "my-local-model"),
            "my-local-model"
        );
        // Even if the configured string happens to equal the Claude role
        // default, Local has no backend default to rewrite to.
        assert_eq!(
            effective_model(Role::Worker, BackendKind::Local, "sonnet"),
            "sonnet"
        );
    }

    /// `localModel` names the local tier's model without displacing `model`:
    /// only a role actually running on the local backend sends it.
    #[test]
    fn local_model_key_is_sent_only_on_the_local_backend() {
        let mut role_cfg = MissionConfig::default().worker;
        role_cfg.local_model = Some("my-local-model".into());
        assert_eq!(
            role_effective_model(Role::Worker, BackendKind::Local, &role_cfg),
            "my-local-model"
        );
        for kind in [BackendKind::Claude, BackendKind::Codex, BackendKind::Droid] {
            assert_eq!(
                role_effective_model(Role::Worker, kind, &role_cfg),
                effective_model(Role::Worker, kind, &role_cfg.model),
                "{kind:?} must never be sent the local model id"
            );
        }
        // Without the key, the local backend still sends `model` verbatim.
        role_cfg.local_model = None;
        assert_eq!(
            role_effective_model(Role::Worker, BackendKind::Local, &role_cfg),
            "sonnet"
        );
    }

    /// A task-class-routed Worker keeps its frontier `model` through routing,
    /// so the id it returns to on escalation is never overwritten.
    #[test]
    fn local_model_key_survives_routing_beside_the_frontier_model() {
        let mut cfg = MissionConfig::default();
        cfg.worker.max_turns = None;
        cfg.worker.max_budget_usd = None;
        cfg.worker.base_url = Some("http://127.0.0.1:8080".into());
        cfg.worker.context_budget = Some(8192);
        cfg.worker.local_model = Some("my-local-model".into());
        validate(&cfg).expect("an unrouted worker may carry localModel");

        let (applied, _) = route_task_class_executor(&mut cfg, Some("execution-class"));
        assert_eq!(applied, ExecutorTier::Local);
        assert_eq!(cfg.worker.model, "sonnet");
        assert_eq!(
            role_effective_model(Role::Worker, cfg.backend_kind(Role::Worker), &cfg.worker),
            "my-local-model"
        );
        validate(&cfg).expect("the routed worker config validates");
    }

    #[test]
    fn local_model_key_rejects_invalid_ids_before_and_after_routing() {
        for backend in [None, Some("local")] {
            let mut cfg = local_worker_cfg();
            cfg.worker.max_turns = None;
            cfg.worker.max_budget_usd = None;
            cfg.worker.backend = backend.map(str::to_string);
            cfg.worker.model = "sonnet".into();
            for invalid in ["", "  ", "-flag", "bad..id", "bad id", "a&b", "x%y"] {
                cfg.worker.local_model = Some(invalid.into());
                let err = validate(&cfg).unwrap_err().to_string();
                assert!(err.contains("worker.localModel"), "{err}");
            }
            cfg.worker.local_model = Some("org/model:7b-q4".into());
            validate(&cfg).expect("a valid local id is accepted on either route");
            cfg.worker.model = "gpt-5".into();
            assert!(
                validate(&cfg).is_err(),
                "escalation requires a Claude fallback"
            );
            cfg.worker.model = "-unsafe".into();
            assert!(
                validate(&cfg).is_err(),
                "an override must not mask a bad fallback"
            );
        }
    }

    /// Additive on the wire: an absent key stays absent, a set key round-trips
    /// as camelCase `localModel`.
    #[test]
    fn local_model_key_is_additive_on_the_wire() {
        let default = serde_json::to_value(MissionConfig::default()).unwrap();
        assert!(default["worker"].get("localModel").is_none());
        let mut cfg = MissionConfig::default();
        cfg.worker.local_model = Some("my-local-model".into());
        let value = serde_json::to_value(&cfg).unwrap();
        assert_eq!(value["worker"]["localModel"], "my-local-model");
        let back: MissionConfig = serde_json::from_value(value).unwrap();
        assert_eq!(back.worker.local_model.as_deref(), Some("my-local-model"));
    }

    #[test]
    fn task_class_routing_maps_execution_class_to_local() {
        assert_eq!(
            task_class_to_tier(Some("execution-class")),
            ExecutorTier::Local
        );
    }

    #[test]
    fn task_class_routing_defaults_to_frontier() {
        assert_eq!(
            task_class_to_tier(Some("planning-class")),
            ExecutorTier::Frontier
        );
        assert_eq!(
            task_class_to_tier(Some("some-arbitrary-value")),
            ExecutorTier::Frontier
        );
        assert_eq!(task_class_to_tier(None), ExecutorTier::Frontier);
    }

    #[test]
    fn task_class_routing_is_case_and_whitespace_insensitive() {
        assert_eq!(
            task_class_to_tier(Some("  Execution-Class ")),
            ExecutorTier::Local
        );
    }

    fn test_local_endpoint() -> LocalEndpoint {
        LocalEndpoint {
            base_url: "http://127.0.0.1:8080".to_string(),
            context_budget: 16_384,
            temperature: Some(0.2),
        }
    }

    #[test]
    fn executor_routing_applies_local_backend_when_execution_class_and_endpoint_configured() {
        let mut cfg = MissionConfig::default();
        let validator_scrutiny_before = cfg.validator_scrutiny.clone();
        let validator_functional_before = cfg.validator_functional.clone();
        let endpoint = test_local_endpoint();

        let applied = apply_executor_routing(&mut cfg, ExecutorTier::Local, Some(&endpoint));

        assert_eq!(applied, ExecutorTier::Local);
        assert_eq!(cfg.worker.backend.as_deref(), Some("local"));
        assert_eq!(
            cfg.worker.base_url.as_deref(),
            Some(endpoint.base_url.as_str())
        );
        assert_eq!(cfg.worker.context_budget, Some(endpoint.context_budget));
        assert_eq!(cfg.worker.temperature, endpoint.temperature);
        assert!(cfg.local_route_admitted);
        assert!(!cfg.allow_below_default_worker_model);
        assert_eq!(cfg.validator_scrutiny, validator_scrutiny_before);
        assert_eq!(cfg.validator_functional, validator_functional_before);
    }

    /// Routing to a local worker admits the local model only. It must not
    /// stand in for the operator's consent to a below-default worker once
    /// the mission escalates, nor for the Claude fallback while it is local
    /// (2026-12-31 audit H5).
    #[test]
    fn local_routing_does_not_lift_the_worker_floor_for_other_backends() {
        let mut cfg = MissionConfig::default();
        apply_executor_routing(&mut cfg, ExecutorTier::Local, Some(&test_local_endpoint()));
        cfg.worker.local_model = Some("qwen:14b".into());
        validate(&cfg).expect("the routed local worker is admitted");
        let haiku = serde_json::json!({"worker": {"model": "haiku"}});
        apply_validated_patch_from(&cfg, &haiku, PatchSource::Inbox)
            .expect_err("a below-default fallback needs operator consent");

        // What the reducer folds on `tier.escalated`.
        cfg.worker.backend = None;
        cfg.worker.base_url = None;
        cfg.worker.context_budget = None;
        cfg.worker.temperature = None;
        validate(&cfg).expect("the escalated frontier worker is valid");
        apply_validated_patch_from(&cfg, &haiku, PatchSource::Inbox)
            .expect_err("escalation must not leave the worker floor lifted");

        // The operator's own opt-in still lifts it.
        cfg.allow_below_default_worker_model = true;
        apply_validated_patch_from(&cfg, &haiku, PatchSource::Inbox).unwrap();
    }

    #[test]
    fn executor_routing_applies_fail_safe_frontier_when_no_endpoint_configured() {
        let mut cfg = MissionConfig::default();
        let worker_backend_before = cfg.worker.backend.clone();

        let applied = apply_executor_routing(&mut cfg, ExecutorTier::Local, None);

        assert_eq!(applied, ExecutorTier::Frontier);
        assert_eq!(cfg.worker.backend, worker_backend_before);
        assert!(!cfg.allow_below_default_worker_model);
    }

    #[test]
    fn executor_routing_applies_no_change_for_frontier_tier() {
        let mut cfg = MissionConfig::default();
        let before = cfg.clone();
        let endpoint = test_local_endpoint();

        let applied = apply_executor_routing(&mut cfg, ExecutorTier::Frontier, Some(&endpoint));

        assert_eq!(applied, ExecutorTier::Frontier);
        assert_eq!(cfg, before);
    }

    #[test]
    fn route_task_class_executor_routes_local_when_endpoint_configured() {
        // Mirrors what `MissionEngine::create` calls with the class recovered
        // from a folded goal string (f-1-2: this is the single engine-side
        // wiring point every seed path — draft, exec, REST, Slack — shares).
        let mut cfg = MissionConfig::default();
        cfg.worker.base_url = Some("http://127.0.0.1:8080".to_string());
        cfg.worker.context_budget = Some(16_384);

        let (applied, summary) = route_task_class_executor(&mut cfg, Some("execution-class"));

        assert_eq!(applied, ExecutorTier::Local);
        assert_eq!(cfg.worker.backend.as_deref(), Some("local"));
        assert_eq!(summary, "executor routed local (execution-class)");
    }

    #[test]
    fn route_task_class_executor_stays_frontier_without_endpoint() {
        let mut cfg = MissionConfig::default();
        let (applied, summary) = route_task_class_executor(&mut cfg, Some("execution-class"));

        assert_eq!(applied, ExecutorTier::Frontier);
        assert_eq!(cfg.worker.backend, None);
        assert!(summary.contains("no local endpoint configured"));
    }

    #[test]
    fn route_task_class_executor_stays_frontier_for_non_execution_class() {
        let mut cfg = MissionConfig::default();
        cfg.worker.base_url = Some("http://127.0.0.1:8080".to_string());
        cfg.worker.context_budget = Some(16_384);

        let (applied, summary) = route_task_class_executor(&mut cfg, None);

        assert_eq!(applied, ExecutorTier::Frontier);
        assert_eq!(cfg.worker.backend, None);
        assert_eq!(summary, "executor stays frontier");
    }

    #[test]
    fn validator_stays_frontier_after_local_executor_routing() {
        let mut cfg = MissionConfig::default();
        let endpoint = test_local_endpoint();

        apply_executor_routing(&mut cfg, ExecutorTier::Local, Some(&endpoint));

        assert_ne!(cfg.validator_scrutiny.backend.as_deref(), Some("local"));
        assert_ne!(cfg.validator_functional.backend.as_deref(), Some("local"));
    }

    // -----------------------------------------------------------------------
    // Backend routing table (ticket backend-routing-abstraction, KRZ-331)
    // -----------------------------------------------------------------------

    use crate::types::TaskClassRoute;

    fn routing_table(rules: &[(&str, ExecutorTier)]) -> Vec<TaskClassRoute> {
        rules
            .iter()
            .map(|(task_class, tier)| TaskClassRoute {
                task_class: task_class.to_string(),
                tier: *tier,
            })
            .collect()
    }

    #[test]
    fn routing_abstraction_table_defaults_empty_and_parses_camel_case() {
        // Additive contract change: an absent key (every pre-existing config
        // and every old mission.created event payload) deserializes to the
        // EMPTY table — the byte-identical literal floor.
        assert!(MissionConfig::default().routing.task_class_rules.is_empty());
        let value = serde_json::to_value(MissionConfig::default()).unwrap();
        assert_eq!(value["routing"]["taskClassRules"], serde_json::json!([]));

        let dir = tempfile::tempdir().unwrap();
        let layer_path = dir.path().join("config.json");
        std::fs::write(
            &layer_path,
            r#"{"routing": {"taskClassRules": [{"taskClass": "execution-class", "tier": "local"}, {"taskClass": "docs-class", "tier": "frontier"}]}}"#,
        )
        .unwrap();
        let cfg = load_layers(&[layer_path]).unwrap();
        assert_eq!(cfg.routing.task_class_rules.len(), 2);
        assert_eq!(
            cfg.routing.task_class_rules[0].task_class,
            "execution-class"
        );
        assert_eq!(cfg.routing.task_class_rules[0].tier, ExecutorTier::Local);
        assert_eq!(cfg.routing.task_class_rules[1].tier, ExecutorTier::Frontier);

        // A layer naming unrelated keys only (the old-config shape) leaves
        // the table empty.
        let layer_path = dir.path().join("config-old.json");
        std::fs::write(&layer_path, r#"{"maxRespawns": 3}"#).unwrap();
        let cfg = load_layers(&[layer_path]).unwrap();
        assert!(cfg.routing.task_class_rules.is_empty());
    }

    #[test]
    fn routing_abstraction_unconfigured_table_keeps_byte_identical_floor() {
        // The regression pin: with NO table configured, routing a task class
        // must produce exactly the pre-table behavior — the literal floor
        // (`task_class_to_tier`) fed through `apply_executor_routing` —
        // including the applied config edits, for every input shape.
        for task_class in [
            None,
            Some("execution-class"),
            Some("  Execution-Class "),
            Some("planning-class"),
            Some("some-arbitrary-value"),
        ] {
            for endpoint_configured in [false, true] {
                let wire = |cfg: &mut MissionConfig| {
                    if endpoint_configured {
                        cfg.worker.base_url = Some("http://127.0.0.1:8080".to_string());
                        cfg.worker.context_budget = Some(16_384);
                    }
                };
                let mut cfg = MissionConfig::default();
                wire(&mut cfg);
                assert!(cfg.routing.task_class_rules.is_empty());
                let (applied, _) = route_task_class_executor(&mut cfg, task_class);

                // The pre-table reference computation.
                let mut reference = MissionConfig::default();
                wire(&mut reference);
                let endpoint = match (&reference.worker.base_url, reference.worker.context_budget) {
                    (Some(base_url), Some(context_budget)) => Some(LocalEndpoint {
                        base_url: base_url.clone(),
                        context_budget,
                        temperature: reference.worker.temperature,
                    }),
                    _ => None,
                };
                let expected = apply_executor_routing(
                    &mut reference,
                    task_class_to_tier(task_class),
                    endpoint.as_ref(),
                );

                assert_eq!(applied, expected, "task class {task_class:?}");
                assert_eq!(
                    cfg, reference,
                    "an empty table must apply byte-identical config changes for {task_class:?}"
                );
            }
        }
    }

    #[test]
    fn routing_abstraction_table_routes_configured_class_to_local() {
        // A configured table is the complete floor: it routes the classes it
        // names — beyond the literal floor's single hardcoded class...
        let mut cfg = MissionConfig::default();
        cfg.routing.task_class_rules = routing_table(&[("docs-class", ExecutorTier::Local)]);
        cfg.worker.base_url = Some("http://127.0.0.1:8080".to_string());
        cfg.worker.context_budget = Some(16_384);

        let (applied, summary) = route_task_class_executor(&mut cfg, Some("docs-class"));

        assert_eq!(applied, ExecutorTier::Local);
        assert_eq!(cfg.worker.backend.as_deref(), Some("local"));
        assert_eq!(summary, "executor routed local (routing-table rule)");

        // ...and the literal floor's own class stays frontier when the table
        // does not name it (the table replaces the literal map, it does not
        // amend it).
        let mut cfg = MissionConfig::default();
        cfg.routing.task_class_rules = routing_table(&[("docs-class", ExecutorTier::Local)]);
        cfg.worker.base_url = Some("http://127.0.0.1:8080".to_string());
        cfg.worker.context_budget = Some(16_384);

        let (applied, summary) = route_task_class_executor(&mut cfg, Some("execution-class"));

        assert_eq!(applied, ExecutorTier::Frontier);
        assert_eq!(cfg.worker.backend, None);
        assert_eq!(summary, "executor stays frontier");
    }

    #[test]
    fn routing_abstraction_table_local_route_fails_safe_without_endpoint() {
        // The pre-table fail-safe is unchanged under a table: a local route
        // with no configured endpoint stays frontier rather than routing to
        // an endpoint that doesn't exist.
        let mut cfg = MissionConfig::default();
        cfg.routing.task_class_rules = routing_table(&[("execution-class", ExecutorTier::Local)]);

        let (applied, summary) = route_task_class_executor(&mut cfg, Some("execution-class"));

        assert_eq!(applied, ExecutorTier::Frontier);
        assert_eq!(cfg.worker.backend, None);
        assert!(
            summary.contains("no local endpoint configured"),
            "{summary}"
        );
    }

    #[test]
    fn routing_abstraction_validate_fails_closed_on_malformed_table() {
        // Duplicate after normalization: refused, naming the rule (a
        // shadowed rule is dead config under first-match-wins).
        let mut cfg = MissionConfig::default();
        cfg.routing.task_class_rules = routing_table(&[
            ("execution-class", ExecutorTier::Local),
            (" Execution-Class", ExecutorTier::Frontier),
        ]);
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(err.contains("routing.taskClassRules[1].taskClass"), "{err}");
        assert!(err.contains("duplicates rule 0"), "{err}");

        // Blank class: refused (it could never match honestly).
        let mut cfg = MissionConfig::default();
        cfg.routing.task_class_rules = routing_table(&[("   ", ExecutorTier::Local)]);
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(err.contains("routing.taskClassRules[0].taskClass"), "{err}");

        // A clean table validates.
        let mut cfg = MissionConfig::default();
        cfg.routing.task_class_rules = routing_table(&[
            ("execution-class", ExecutorTier::Local),
            ("docs-class", ExecutorTier::Frontier),
        ]);
        assert!(validate(&cfg).is_ok(), "a clean table must validate");
    }

    #[test]
    fn routing_abstraction_hosted_fine_tune_is_plain_local_endpoint_config() {
        // KRZ-331: a hosted fine-tune is configuration of the
        // OpenAI-compatible local backend (baseUrl + model), NOT a new
        // backend kind — an https endpoint carrying a free-form
        // fine-tune-shaped model id validates exactly like a localhost one,
        // and a table can route a task class to it by capability class.
        let mut cfg = local_worker_cfg();
        cfg.worker.base_url = Some("https://models.internal.example/v1".into());
        cfg.worker.model = "ft:some-model:some-org:some-id".into();
        // A hosted (non-loopback) endpoint now needs the operator's
        // global-layer host allowlist — the model id is still free-form, and
        // the routing behavior below is unchanged.
        cfg.local_backend_allowed_hosts = vec!["models.internal.example".into()];
        assert!(
            validate(&cfg).is_ok(),
            "a hosted fine-tune endpoint is ordinary local-backend config"
        );

        cfg.routing.task_class_rules = routing_table(&[("execution-class", ExecutorTier::Local)]);
        let (applied, _) = route_task_class_executor(&mut cfg, Some("execution-class"));
        assert_eq!(applied, ExecutorTier::Local);
        assert_eq!(cfg.worker.backend.as_deref(), Some("local"));
    }

    // -----------------------------------------------------------------------
    // Heterogeneous dispatch pool (ticket heterogeneous-dispatch-pool, KRZ-303)
    // -----------------------------------------------------------------------

    use crate::types::CandidateSpec;

    fn dispatch_pool_pair() -> Vec<CandidateSpec> {
        vec![
            CandidateSpec {
                backend: "claude".into(),
                model: "sonnet".into(),
            },
            CandidateSpec {
                backend: "codex".into(),
                model: DEFAULT_CODEX_MODEL.into(),
            },
        ]
    }

    #[test]
    fn dispatch_pool_defaults_empty_and_parses_camel_case() {
        // Additive contract change: absent key (every pre-existing config and
        // every old mission.created event payload) deserializes to empty —
        // today's single-backend behavior exactly.
        assert!(MissionConfig::default().worker_candidates.is_empty());
        let value = serde_json::to_value(MissionConfig::default()).unwrap();
        assert_eq!(value["workerCandidates"], serde_json::json!([]));

        let dir = tempfile::tempdir().unwrap();
        let layer_path = dir.path().join("config.json");
        std::fs::write(
            &layer_path,
            r#"{"workerCandidates": [{"backend": "claude", "model": "sonnet"}, {"backend": "codex", "model": "gpt-5.6-sol"}]}"#,
        )
        .unwrap();
        let cfg = load_layers(&[layer_path]).unwrap();
        assert_eq!(cfg.worker_candidates, dispatch_pool_pair());

        // A layer naming unrelated keys only (the old-config shape) leaves
        // the pool empty.
        let layer_path = dir.path().join("config-old.json");
        std::fs::write(&layer_path, r#"{"maxRespawns": 3}"#).unwrap();
        let cfg = load_layers(&[layer_path]).unwrap();
        assert!(cfg.worker_candidates.is_empty());
    }

    #[test]
    fn dispatch_pool_validate_accepts_heterogeneous_pair() {
        let cfg = MissionConfig {
            worker_candidates: dispatch_pool_pair(),
            ..MissionConfig::default()
        };
        validate(&cfg).unwrap();
    }

    #[test]
    fn dispatch_pool_validate_rejects_single_entry() {
        let cfg = MissionConfig {
            worker_candidates: vec![CandidateSpec {
                backend: "claude".into(),
                model: "sonnet".into(),
            }],
            ..MissionConfig::default()
        };
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(
            err.contains("workerCandidates with exactly one entry"),
            "{err}"
        );
    }

    #[test]
    fn dispatch_pool_validate_rejects_local_and_acp_candidates() {
        for backend in ["local", "acp"] {
            let cfg = MissionConfig {
                worker_candidates: vec![
                    CandidateSpec {
                        backend: "claude".into(),
                        model: "sonnet".into(),
                    },
                    CandidateSpec {
                        backend: backend.into(),
                        model: "anything".into(),
                    },
                ],
                ..MissionConfig::default()
            };
            let err = validate(&cfg).unwrap_err().to_string();
            assert!(
                err.contains("not supported in this pass"),
                "{backend}: {err}"
            );
        }
    }

    #[test]
    fn dispatch_pool_validate_rejects_parallel_workers_combination() {
        let cfg = MissionConfig {
            worker_candidates: dispatch_pool_pair(),
            max_parallel_workers: 2,
            ..MissionConfig::default()
        };
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(err.contains("mutually exclusive"), "{err}");
    }

    #[test]
    fn dispatch_pool_validate_rejects_unknown_backend_and_model() {
        let cfg = MissionConfig {
            worker_candidates: vec![
                CandidateSpec {
                    backend: "claude".into(),
                    model: "sonnet".into(),
                },
                CandidateSpec {
                    backend: "gemini".into(),
                    model: "sonnet".into(),
                },
            ],
            ..MissionConfig::default()
        };
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(err.contains("workerCandidates[1].backend"), "{err}");

        let cfg = MissionConfig {
            worker_candidates: vec![
                CandidateSpec {
                    backend: "claude".into(),
                    model: "sonnet".into(),
                },
                CandidateSpec {
                    backend: "codex".into(),
                    model: "kranz-test-model".into(),
                },
            ],
            ..MissionConfig::default()
        };
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(err.contains("not supported by backend"), "{err}");
    }

    #[test]
    fn dispatch_pool_validate_enforces_worker_floor_per_candidate() {
        // droid's default GLM is below the default worker tier — rejected
        // without the opt-in, accepted with it, exactly like the role check.
        let mut cfg = MissionConfig {
            worker_candidates: vec![
                CandidateSpec {
                    backend: "claude".into(),
                    model: "sonnet".into(),
                },
                CandidateSpec {
                    backend: "droid".into(),
                    model: DEFAULT_DROID_MODEL.into(),
                },
            ],
            ..MissionConfig::default()
        };
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(err.contains("below the default worker tier"), "{err}");
        cfg.allow_below_default_worker_model = true;
        validate(&cfg).unwrap();
    }

    #[test]
    fn dispatch_pool_validate_rejects_sandboxed_non_claude_candidate() {
        let mut cfg = MissionConfig {
            worker_candidates: dispatch_pool_pair(),
            ..MissionConfig::default()
        };
        cfg.worker.sandbox.enforce = crate::types::SandboxEnforce::Fs;
        let err = validate(&cfg).unwrap_err().to_string();
        assert!(err.contains("cannot honor sandbox.enforce"), "{err}");
    }

    #[test]
    fn dispatch_pool_executor_routing_never_goes_local() {
        // An execution-class ticket with a configured pool must NOT get
        // worker.backend rewritten to local: the pool is the explicit
        // per-candidate backend declaration, and the local key would sit
        // next to it dead and misleading.
        let mut cfg = MissionConfig {
            worker_candidates: dispatch_pool_pair(),
            ..MissionConfig::default()
        };
        let endpoint = test_local_endpoint();
        let applied = apply_executor_routing(&mut cfg, ExecutorTier::Local, Some(&endpoint));
        assert_eq!(applied, ExecutorTier::Frontier);
        assert!(cfg.worker.backend.is_none());
    }

    #[test]
    fn base_url_host_rejects_backslash_userinfo_query_and_fragment_bypasses() {
        for bad in [
            "http://attacker.com\\@127.0.0.1:8080",
            concat!("http://127.0.0.1", ":8080@attacker.com"),
            "http://user@127.0.0.1:8080",
            "http://127.0.0.1:8080?x=1",
            "http://127.0.0.1:8080#frag",
        ] {
            let mut cfg = local_worker_cfg();
            cfg.worker.base_url = Some(bad.to_string());
            assert!(
                validate(&cfg).is_err(),
                "ambiguous baseUrl {bad:?} must be rejected"
            );
        }
    }

    /// `reqwest::Url` trims what the request path keeps, so a padded URL
    /// would validate and then fail every request (2026-12-31 audit M11).
    #[test]
    fn base_url_with_whitespace_or_controls_is_rejected() {
        for bad in [
            "http://127.0.0.1:8080 ",
            " http://127.0.0.1:8080",
            "http://127.0.0.1:8080\n",
            "http://127.0.0.1:8080/a b",
        ] {
            let mut cfg = local_worker_cfg();
            cfg.worker.base_url = Some(bad.to_string());
            assert!(validate(&cfg).is_err(), "{bad:?} must be rejected");
        }
    }

    /// An operator may write an IPv6 host bracketed or uncompressed
    /// (2026-12-31 audit M11).
    #[test]
    fn local_backend_allowed_hosts_match_ipv6_literals_by_address() {
        let mut cfg = local_worker_cfg();
        cfg.worker.base_url = Some("http://[fd00::1]:8080".into());
        assert!(validate(&cfg).is_err());
        for allowed in ["[fd00::1]", "fd00:0::1", "FD00::1"] {
            cfg.local_backend_allowed_hosts = vec![allowed.into()];
            validate(&cfg).unwrap_or_else(|e| panic!("{allowed}: {e}"));
        }
        cfg.local_backend_allowed_hosts = vec!["fd00::2".into()];
        assert!(validate(&cfg).is_err());
    }

    #[test]
    fn m14_floor_and_threshold_keys_refused_from_inbox_and_project_weakening() {
        let cfg = MissionConfig::default();
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project.json");
        std::fs::write(
            &project,
            serde_json::json!({ "allowBelowDefaultWorkerModel": true }).to_string(),
        )
        .unwrap();
        assert!(
            load_layers_with_roles(&[(project.clone(), Layer::Project)]).is_err(),
            "project layer must refuse allowBelowDefaultWorkerModel"
        );
        for patch in [
            serde_json::json!({ "consideredAlternativesFeatureThreshold": 0 }),
            serde_json::json!({ "consideredAlternativesTouchSetThreshold": 999 }),
            serde_json::json!({ "consideredAlternativesHighUsdThreshold": 999999.0 }),
        ] {
            assert!(
                apply_validated_patch_from(&cfg, &patch, PatchSource::Inbox).is_err(),
                "inbox must refuse {patch}"
            );
            assert!(
                apply_validated_patch_from(&cfg, &patch, PatchSource::Operator).is_ok(),
                "operator may still set {patch}"
            );
            std::fs::write(&project, patch.to_string()).unwrap();
            assert!(
                load_layers_with_roles(&[(project.clone(), Layer::Project)]).is_err(),
                "project layer must refuse weakening {patch}"
            );
        }
    }

    /// Audit M9: a repository cannot move the orchestrator, which runs at the
    /// primary checkout without a sandbox, onto a backend that does not
    /// enforce the tool restrictions. The operator's own layer still can, and
    /// worker backends stay repo-settable.
    #[test]
    fn project_layer_cannot_pick_a_non_claude_orchestrator_backend() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project.json");
        let write = |value: serde_json::Value| {
            std::fs::write(&project, value.to_string()).unwrap();
        };

        for backend in ["codex", "droid", "local", "acp"] {
            write(serde_json::json!({ "orchestrator": { "backend": backend } }));
            let err = load_layers_with_roles(&[(project.clone(), Layer::Project)])
                .unwrap_err()
                .to_string();
            assert!(err.contains("orchestrator.backend"), "{backend}: {err}");
        }

        write(serde_json::json!({ "orchestrator": { "backend": "claude" } }));
        load_layers_with_roles(&[(project.clone(), Layer::Project)])
            .expect("asking for the contained backend is allowed");

        write(serde_json::json!({ "validatorScrutiny": { "backend": "codex" } }));
        load_layers_with_roles(&[(project.clone(), Layer::Project)])
            .expect("sandboxed roles keep a repo-settable backend");

        write(
            serde_json::json!({ "orchestrator": { "backend": "codex", "model": "gpt-5.6-sol" } }),
        );
        let refused_as_project = load_layers_with_roles(&[(project.clone(), Layer::Project)]);
        let as_operator = load_layers_with_roles(&[(project.clone(), Layer::Global)]);
        assert!(refused_as_project.is_err());
        assert!(
            as_operator.is_ok(),
            "the operator's own layer may still choose it: {:?}",
            as_operator.err()
        );
    }

    #[test]
    fn contract_timeout_config_global_layer_parses_value() {
        let dir = tempfile::tempdir().unwrap();
        let global = dir.path().join("global.json");
        std::fs::write(
            &global,
            serde_json::json!({ "contractCommandTimeoutSecs": 5400 }).to_string(),
        )
        .unwrap();
        let cfg = load_layers(&[global]).unwrap();
        assert_eq!(cfg.contract_command_timeout_secs, Some(5400));
    }

    #[test]
    fn contract_timeout_config_project_layer_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project.json");
        std::fs::write(
            &project,
            serde_json::json!({ "contractCommandTimeoutSecs": 7200 }).to_string(),
        )
        .unwrap();
        let err = load_layers_with_roles(&[(project, Layer::Project)])
            .expect_err("contractCommandTimeoutSecs must be refused from the project layer");
        let msg = err.to_string();
        assert!(
            msg.contains("contractCommandTimeoutSecs"),
            "the refusal must name the key: {msg}"
        );
    }

    #[test]
    fn disk_footprint_floor_key_is_refused_from_the_project_layer() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project.json");
        std::fs::write(
            &project,
            serde_json::json!({ "diskFloorBytes": 1024 }).to_string(),
        )
        .unwrap();
        let err = load_layers_with_roles(&[(project, Layer::Project)])
            .expect_err("diskFloorBytes must be refused from the project layer");
        let msg = err.to_string();
        assert!(
            msg.contains("diskFloorBytes"),
            "the refusal must name the key: {msg}"
        );
    }

    #[test]
    fn disk_footprint_floor_key_is_runtime_patchable_by_the_operator() {
        let merged = apply_validated_patch_from(
            &MissionConfig::default(),
            &serde_json::json!({ "diskFloorBytes": 0 }),
            PatchSource::Operator,
        )
        .expect("authenticated operators can tune the disk floor");
        assert_eq!(merged.disk_floor_bytes, Some(0));
    }

    #[test]
    fn build_output_config_keys_round_trip() {
        let json = serde_json::json!({
            "buildOutputDirs": ["target", "build/out"],
            "buildOutputMarginBytes": 42,
        });
        let cfg: MissionConfig = serde_json::from_value(json).unwrap();
        assert_eq!(
            cfg.build_output_dirs,
            vec!["target".to_string(), "build/out".to_string()]
        );
        assert_eq!(cfg.build_output_margin_bytes, Some(42));
        let back = serde_json::to_value(&cfg).unwrap();
        assert_eq!(
            back["buildOutputDirs"],
            serde_json::json!(["target", "build/out"])
        );
        assert_eq!(back["buildOutputMarginBytes"], serde_json::json!(42));

        let default = MissionConfig::default();
        assert!(default.build_output_dirs.is_empty());
        assert_eq!(default.build_output_margin_bytes, None);

        assert_eq!(
            crate::disk_footprint::effective_build_output_margin(None),
            15 * 1024 * 1024 * 1024
        );
        assert_eq!(
            crate::disk_footprint::effective_build_output_margin(Some(7)),
            7
        );
    }

    #[test]
    fn build_output_config_keys_are_refused_from_the_project_layer() {
        for (key, value) in [
            ("buildOutputDirs", serde_json::json!(["target"])),
            ("buildOutputMarginBytes", serde_json::json!(1024)),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let project = dir.path().join("project.json");
            std::fs::write(&project, serde_json::json!({ key: value }).to_string()).unwrap();
            let err = load_layers_with_roles(&[(project, Layer::Project)])
                .expect_err(&format!("{key} must be refused from the project layer"));
            let msg = err.to_string();
            assert!(msg.contains(key), "the refusal must name the key: {msg}");
        }
    }

    #[test]
    fn cleanup_paths_require_an_operator_file_and_sensitive_changes_require_consent() {
        let cfg = MissionConfig::default();
        for source in [PatchSource::Operator, PatchSource::Inbox] {
            assert!(apply_validated_patch_from(
                &cfg,
                &serde_json::json!({"buildOutputDirs":["target"]}),
                source
            )
            .is_err());
        }
        for patch in [
            serde_json::json!({"diskFloorBytes":0}),
            serde_json::json!({"buildOutputMarginBytes":123}),
            serde_json::json!({"allowBelowDefaultWorkerModel":true}),
            serde_json::json!({"orchestrator":{"backend":"codex","maxBudgetUsd":null}}),
        ] {
            assert!(
                apply_validated_patch_from(&cfg, &patch, PatchSource::Inbox).is_err(),
                "{patch}"
            );
            apply_validated_patch_from(&cfg, &patch, PatchSource::Operator).unwrap();
        }
    }

    #[test]
    fn build_output_config_rejects_unsafe_entries() {
        for bad in [
            "",
            "/abs",
            "../x",
            "a/../b",
            ".",
            "a//b",
            ".git",
            ".git/hooks",
            ".GIT",
            ".kranz",
            ".kranz/missions",
        ] {
            let err = validate_build_output_dirs(&[bad.to_string()])
                .expect_err(&format!("{bad:?} must be refused"));
            let msg = err.to_string();
            assert!(msg.contains("buildOutputDirs"), "{msg}");
        }
        validate_build_output_dirs(&["target".to_string(), "build/out".to_string()])
            .expect("target and build/out must be accepted");
    }

    #[test]
    fn build_output_entry_backslash_is_refused_by_validation() {
        for bad in ["a\\b", "\\abs", "target\\", "build\\out"] {
            let err = validate_build_output_dirs(&[bad.to_string()])
                .expect_err(&format!("{bad:?} must be refused"));
            let msg = err.to_string();
            assert!(msg.contains("buildOutputDirs"), "{msg}");
            assert!(msg.contains("backslash"), "{msg}");
        }
        let err = validate(&MissionConfig {
            build_output_dirs: vec!["a\\b".to_string()],
            ..MissionConfig::default()
        })
        .expect_err("a\\b must be refused by validate()");
        let msg = err.to_string();
        assert!(msg.contains("buildOutputDirs"), "{msg}");
        assert!(msg.contains("backslash"), "{msg}");

        validate_build_output_dirs(&["target".to_string(), "build/out".to_string()])
            .expect("target and build/out must still be accepted");
    }

    #[test]
    fn contract_timeout_config_validate_rejects_out_of_range() {
        for bad in [0u64, 14_401] {
            let cfg = MissionConfig {
                contract_command_timeout_secs: Some(bad),
                ..MissionConfig::default()
            };
            let err = validate(&cfg)
                .expect_err(&format!("contractCommandTimeoutSecs {bad} must be refused"));
            let msg = err.to_string();
            assert!(msg.contains("contractCommandTimeoutSecs"), "{msg}");
            assert!(msg.contains(&bad.to_string()), "{msg}");
            assert!(msg.contains("1..=14400"), "{msg}");
        }
    }

    #[test]
    fn standard_gates_config_global_layer_sets_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let global = dir.path().join("global.json");
        std::fs::write(
            &global,
            serde_json::json!({ "standardGates": ["cargo test --workspace"] }).to_string(),
        )
        .unwrap();
        let cfg = load_layers(&[global]).unwrap();
        assert_eq!(
            cfg.standard_gates,
            vec!["cargo test --workspace".to_string()]
        );
    }

    #[test]
    fn standard_gates_config_project_layer_replaces_it() {
        let dir = tempfile::tempdir().unwrap();
        let global = dir.path().join("global.json");
        std::fs::write(
            &global,
            serde_json::json!({ "standardGates": ["cargo test --workspace"] }).to_string(),
        )
        .unwrap();
        let project = dir.path().join("project.json");
        std::fs::write(
            &project,
            serde_json::json!({ "standardGates": ["cargo clippy --workspace --all-targets -- -D warnings"] })
                .to_string(),
        )
        .unwrap();
        let cfg =
            load_layers_with_roles(&[(global, Layer::Global), (project, Layer::Project)]).unwrap();
        assert_eq!(
            cfg.standard_gates,
            vec!["cargo clippy --workspace --all-targets -- -D warnings".to_string()]
        );
    }

    #[test]
    fn standard_gates_config_absent_key_yields_an_empty_list() {
        let cfg = load_layers(&[]).unwrap();
        assert!(cfg.standard_gates.is_empty());
    }

    #[test]
    fn standard_gates_config_blank_entry_is_refused() {
        let cfg = MissionConfig {
            standard_gates: vec!["   ".to_string()],
            ..MissionConfig::default()
        };
        let err = validate(&cfg).expect_err("a blank standardGates entry must be refused");
        assert!(err.to_string().contains("standardGates"), "{err}");
    }

    #[test]
    fn standard_gates_config_runtime_patch_is_refused() {
        for source in [PatchSource::Operator, PatchSource::Inbox] {
            let err = check_runtime_patch(
                &serde_json::json!({ "standardGates": ["cargo test --workspace"] }),
                &serde_json::to_value(MissionConfig::default()).unwrap(),
                source,
            )
            .expect_err("standardGates must not be runtime-patchable");
            assert!(err.to_string().contains("standardGates"), "{err}");
        }
    }

    trait RoleConfigTestExt {
        fn role_mut_for_test(&mut self, role: Role) -> &mut crate::types::RoleConfig;
    }

    impl RoleConfigTestExt for MissionConfig {
        fn role_mut_for_test(&mut self, role: Role) -> &mut crate::types::RoleConfig {
            match role {
                Role::Orchestrator => &mut self.orchestrator,
                Role::Worker => &mut self.worker,
                Role::ValidatorScrutiny => &mut self.validator_scrutiny,
                Role::ValidatorFunctional => &mut self.validator_functional,
            }
        }
    }
}
