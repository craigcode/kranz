# Config composition audit — extends-vs-replaces, bypasses, precedence

Ticket: `.kranz/tickets/config-fail-open-audit.md`. Source: the Warp Agent CLI
launch scan (2026-08-04), which shipped two live counterexamples —
`--auto-approve` bypassing the command denylist by default, and a
user-supplied denylist *replacing* the built-in one. This document is the
committed inventory of every kranz config/permission surface, swept for the
three footgun classes:

- **(a) replace-shaped lists** — a custom list that REPLACES safer defaults
  instead of extending them;
- **(b) silent deny bypasses** — a flag that short-circuits a deny/blocklist;
- **(c) wrong precedence** — allow/deny composition that is not deny-wins.

Verdicts per surface: **extends** / **replaces** for list composition, the
named bypass paths (or "none"), and the precedence direction. Every finding
is either FIXED or recorded below as an accepted exception with rationale —
none is left silent. The regression tests pinning each verdict carry the
`composition_audit` substring (`cargo test --workspace composition_audit`);
this audit found **zero unmitigated fail-opens** — each surface below links
its proving test.

## Session limits and runtime changes

Claude enforces `maxBudgetUsd` and `maxTurns` per session. Its built-in
defaults do not imply a spending or turn limit on Codex, Droid, Cursor,
Kimi, ACP or local sessions. An explicit limit on an unsupported role or
mixed dispatch pool is a configuration error, including an inherited limit
from the global file and a budget on a ticket for a non-Claude planner.
A worker with both `baseUrl` and `contextBudget` can route tasks to a local
endpoint. Set `localModel` to the id that endpoint serves; `model` remains
the frontier id (see [routing rules](routing-rules.md)). Omit those
endpoint settings when explicit limits must hold
across all routes. Claude defaults return when a local task escalates to
Claude. A subsequent operator patch still takes precedence.

If the limit is required, choose Claude. Review the cost implications before
choosing an uncapped backend. Switching a capped role through a runtime
patch requires explicit removal of both applicable limits. The dashboard
keeps capped roles on Claude.

Keep hook settings in the operator's global configuration. The server
checks dashboard changes as control inbox input. Choosing a non-Claude
orchestrator and overriding the worker model floor require operator
configuration. Retuning a supported model or reasoning effort stays available.

## The two global composition rules

1. **Layered config arrays replace wholesale; safety floors are compiled
   in.** `config::deep_merge` merges objects key-wise and replaces scalars,
   arrays, and nulls across the defaults ← `~/.kranz/config.json` ←
   `<repo>/.kranz/config.json` layers (`crates/engine/src/config.rs:341`).
   That replace cannot strip a guardrail because every list whose floor
   matters is either a compiled-in constant the config only *extends at use
   time* (`WORKER_DENY`, `READ_ONLY_DENY`, `DEFAULT_EGRESS`) or empty by
   default (`denyPatterns`, `sandbox.extraWrite`, `sandbox.egress`,
   `allowValidatorCommands`, `contractEnvPassthrough`). A layer can only
   replace what another layer added — never the built-in floor. Pinned by
   `composition_audit_layered_deny_patterns_replace_but_never_strip_the_builtin_floor`
   (config.rs).
2. **The naming rule.** No flag short-circuits a deny list unless its name
   carries the `dangerously-` prefix. The prefix is the audit's escape
   valve: a dangerous flag may exist, but its name must say so. The full CLI
   surface is walked by
   `composition_audit_guard_weakening_flags_are_dangerously_prefixed_or_enumerated`
   (crates/cli/src/cli.rs), which fails on any new guard-weakening flag
   lacking the prefix or a recorded exception (the exceptions are F2/F5
   below).

Sensitive keys declare project and runtime permissions together in
`CONFIG_TRUST_RULES`. When composing a project layer, containers for protected
fields must be JSON objects in both the inherited config and the project patch;
positional struct arrays are refused even when serde could deserialize them.
Leaf lists retain their declared policies. Sandbox enforcement comparisons use
the deserialized `SandboxEnforce`, so every supported enum representation receives
the same safety rank. These boundaries are covered by `config_trust_test`.

## Surface inventory

### Reviewer independence (`reviewerIndependence`)

Set before creating a mission, for example:

```json
{
  "worker": {"backend": "codex", "model": "gpt-5.6-sol"},
  "validatorScrutiny": {"backend": "claude", "model": "opus"},
  "reviewerIndependence": {"scrutiny": true, "functional": false}
}
```

Both switches default to false. Each enabled role must use a known model family
different from **every worker attempt recorded in the mission**, including
repairs, failed attempts, parallel workers and discarded pool candidates. This
conservative scope also covers earlier milestones' influence. A mixed-family
worker pool may therefore require a third family for review.

Project configuration may enable additional reviewer requirements but cannot
disable a role required by the operator's global configuration. Omitted roles
inherit the earlier layer's requirements.

The engine includes the policy in the plan preview and pins it in `plan.json`
and `plan.approved`. Runtime patches cannot change it; plan revisions must retain
it. The separate mission pin remains authoritative after config changes and
restart. A skipped required reviewer, unknown worker provenance or a same-family
resolved reviewer blocks the milestone with a durable explanation, before the
reviewer launches. Fix the pairing and rerun validation, or approve a new mission
with a different policy. There is no automatic waiver.

Milestone closure (including a model-selected skip) and final completion also
require successful reviewer runs from the latest validation round. New recorded
work, a revision changing the reviewed context, or a checkout-integrity failure
invalidates that evidence. Revisions limited to pending milestones preserve the
completed prefix's review when the global goal, contract and scope stay unchanged.
Replaying an older `milestone.completed` event cannot substitute for review.
Final gates start from a clean checkpoint and must preserve its checkout identity;
a gate that edits or commits deliverable work blocks and requires fresh review,
including after resume.

Every new `worker.spawned` event records the **resolved** backend and model.
The check runs after backend discovery/fallback and again for retry and local
PASS confirmation sessions. A missing Droid reviewer may fall back to Claude
only if Claude still differs from all recorded workers. A missing worker backend
that falls back to Claude is recorded as Claude, regardless of the original
configuration. Different versions, effort settings, CLIs or billing accounts
within one family do not count as independence.

The conservative catalog recognizes Claude, GPT, GLM and Kimi through supported
dispatch identifiers. Unmapped identifiers and automatic selection fail closed;
local endpoints and ACP cannot currently establish a family for this strict gate.
This records requested dispatch identity, not provider-side attestation or proof
of statistically independent errors. Existing containment requirements still
apply: the example keeps reviewers on Claude so the process wrapper is available.
No independence setting opts into uncontained validation.

Old plans and logs omit the optional fields and retain their prior behavior.
Regression coverage: `cargo test --workspace reviewer_independence`.

### 1. Role permission profiles and worker deny-rule grants (`crates/engine/src/permissions.rs`)

- **Composition: extends.** Config `denyPatterns` are appended to the
  compiled-in `WORKER_DENY` list (worker) and dedup'd; `READ_ONLY_DENY`
  (orchestrator, validators) has no config hook at all. `allowValidatorCommands`,
  plan `command_grants`, and `validatorFunctional.tools` add ALLOWS only.
  Tests: `composition_audit_config_deny_patterns_extend_never_replace_builtin_worker_deny`,
  `composition_audit_layered_deny_patterns_replace_but_never_strip_the_builtin_floor`.
- **Precedence: deny-wins.** Deny rules take precedence over allows in
  Claude Code, and a grant's allow pattern never removes the matching deny
  rule from the profile — a granted-but-still-denied command stays denied.
  Test: `composition_audit_grants_add_allows_without_lifting_deny`.
- **Bypass paths (named, all deliberate):**
  - `dangerouslyAllowAll` / `--dangerously-allow-all` → `bypassPermissions`
    for every role. Carries the prefix; loud stderr warning; never default.
    Test: `composition_audit_bypass_permissions_requires_the_dangerously_named_key`.
  - **WorkerDeny grants** (`deny_exceptions`): an operator-approved,
    exact-match lift of one named deny rule, recorded in the event log —
    a deliberate, auditable erosion, not a silent bypass. Approving one
    extends `deny_exceptions` ONLY (never `command_grants`/`touch_set`;
    reducer_test.rs pins the capability honesty).
  - The read-only profiles' `tools` field is deliberately disconnected from
    `SessionSpec` (module docs) — no composition hazard.

### 2. Sandbox enforce/extraWrite/egress + egress grants (`crates/engine/src/sandbox.rs`, `egress_proxy.rs`, `config.rs`)

- **enforce: fail-closed, no bypass.** Unsupported platform/backend pairs
  are rejected at `config::validate` (only the claude backend honors
  enforcement) and resolve to `UnsupportedWarn` → refuse at run time.
  Container `fs+net` with a non-empty egress list is advisory-only
  (proxy-env routing on the default bridge) and is REJECTED at validation;
  empty egress keeps the hard `--network none`. No flag weakens this;
  `sandbox.enforce=off` is the explicit, honest off state.
- **extraWrite: extends.** The writable floor (session cwd +
  session-private scratch) is not configurable away; `extraWrite` only adds.
  Test: `composition_audit_extra_write_extends_never_replaces_the_writable_floor`.
- **egress: extends.** `effective_egress` = `DEFAULT_EGRESS` (Anthropic
  endpoints) + configured `egress[]` + operator-approved `egress_grants`,
  trimmed and dedup'd. Grants fold in extend-only (`apply_egress_grants`;
  the reducer extends `egress_grants` and nothing else). Malformed
  allowlist entries fail closed at proxy start; a proxy that cannot bind
  fails the run closed rather than launch unenforced. Tests:
  `composition_audit_effective_egress_extends_never_replaces_the_default_floor`,
  `composition_audit_egress_grants_extend_the_allowlist_never_replace`.
- **Precedence: deny-wins.** SBPL is deny-default and denies take
  precedence over allows regardless of clause order (verified with
  sandbox-exec); the explicit deny sets — mission-metadata writes, authority
  reads (`serve.token`, `serve.read.token`, `config.json`,
  `domain-terms.local`, the `hook-status/` projection, the mission
  `control/` inbox, cargo credentials), shared cargo-cache writes,
  validator read-deny — survive
  EVERY allow, including an `extraWrite` broad enough to cover them.
  Test: `composition_audit_explicit_denies_survive_a_covering_extra_write_allow`.
  The bwrap argv composes the same denies as ro-bind/tmpfs masks.
- **Bypass paths:** none. Validator containment is mandatory regardless of
  `sandbox.enforce` (an uncontainable platform/backend FAILS CLOSED by
  default — 14th-pass reversal of the loud-degrade default; the
  `validatorAllowUncontainedDegrade` config flag is the explicit per-repo
  opt-in back to the loud per-round degrade).

### 3. Secret/domain allowlist waivers (`crates/engine/src/scrub.rs`, `domain_lint.rs`, `.kranz/secret-allowlist`, `.kranz/domain-allowlist`)

- **Composition: subtract-only over findings, per fingerprint.** A waiver
  is a sha256 fingerprint of one (rule, value) pair (domain lint:
  salt+term+path). `filter_allowed` drops exactly the waived fingerprints;
  no waiver shape disables a rule or a class. Test:
  `composition_audit_secret_allowlist_waives_one_fingerprint_never_a_rule`.
- **Precedence:** n/a (no allow/deny pair — the scan is the control, the
  waiver list the reviewed exception set).
- **Bypass paths:** the checkpoint scan reads the allowlist from the tree
  being committed (`git_ops.rs:617`) — see finding F3. The AUTHORITATIVE
  merge-time scan reads it from the live base SHA (`merge.rs:117`), so a
  mission-branch waiver never applies at the merge gate. The scrub layer
  itself is documented defense-in-depth behind the permission layer.

### 4. Merge-gates and workspace-contract validation (`crates/engine/src/merge_gate.rs`, `workspace_contract.rs`)

- **Merge gates: fail-closed, base-branch-owned.** The suite is read from
  the live base branch (a mission cannot weaken the checks judging its own
  diff). Unparseable, empty, or conditional-only suites are rejected; at
  least one unconditional gate is required; `whenPaths` spelling `.` and
  path escapes are refused. Test:
  `composition_audit_merge_gate_suite_fails_closed_on_every_weakening_shape`.
- **Workspace contract: missing ⇒ `Ok(None)`; present-but-invalid ⇒ fail
  closed.** Missing is the documented worktree-only posture — with no
  contract there are no bootstrap promises to weaken, so this is not a
  fail-open. Unknown `schemaVersion` (including absent ⇒ 0), secret-value
  shapes in the names-only list, and escaping mounts are all refused
  naming the violation; the runtime read comes from the committed base ref.
  Test: `composition_audit_workspace_contract_missing_is_none_and_invalid_fails_closed`.

### 5. `--allow-unvalidated` and every `--dangerously-*` flag (`crates/cli/src/cli.rs`, `exec.rs`)

- **`--dangerously-allow-all`**: permission-gating bypass; carries the
  prefix. **`--dangerously-steal-live-lock`**: steals the engine lock from
  a provably LIVE holder; carries the prefix; implies `--force-lock`.
- **`--force-lock`**: steals only from a holder provably DEAD — the
  liveness probe is fail-closed, so this is not a deny bypass. Accepted
  exception to the prefix rule (F5).
- **`--allow-unvalidated`** (exec, `KRANZ_ALLOW_UNVALIDATED=1`): lifts
  EXACTLY the unattended scrutiny floor — the refuse-to-run gate that keeps
  a headless `skipScrutiny` mission from passing its own tautological
  acceptance. Not a deny-list bypass; the name states what it permits.
  Accepted exception (F2). Test:
  `composition_audit_allow_unvalidated_lifts_only_the_unattended_scrutiny_floor`.
- **`skipScrutiny` / `skipFunctional`** (config): disable validator roles;
  loud names, default false, and the exec floor refuses unattended
  `skipScrutiny` without the acknowledgment above.
- **`ticket queue --force`**: skips blocked-by READINESS only; dependency
  cycles are never overridable. Accepted exception (F5).
- **`serve --insecure-lan`**: acknowledgment that ADDS token requirements
  on non-loopback binds (removes nothing); `--read-auth` forces the read
  token on loopback. Accepted exception (F5).
- Tripwire for future flags:
  `composition_audit_guard_weakening_flags_are_dangerously_prefixed_or_enumerated`
  walks the whole clap tree.

### 6. Slack spend allowlist (`crates/slack/src/config.rs`)

- `restrictReads: true` (global only, default off) extends the same gate to
  read-only commands. It can only narrow: it adds a check and never
  authorizes anyone the list refuses.
- **Composition: replace-by-deliberate-choice, guarded.** An empty
  `allowUsers` FAILS CLOSED for money-spending actions unless the operator
  sets `allowAllUsers: true` (a loud, explicit open-posture
  acknowledgment). Blank entries are dropped at resolve so a stray `""`
  can't wash a configured list into the empty shape; a blank/absent
  `user_id` is denied whenever a list is set. Per-repo lists
  (`merge_repo_allow_users`): a repo with NO list inherits the global one —
  enabling `host.repos` cannot fail-open spend locked at the global level —
  while a repo's own non-empty list replaces it (deliberate: that list is
  itself operator-authored). Finding F4. Test:
  `composition_audit_spend_allowlist_composes_fail_closed_in_every_direction`.
- **Enforcement:** `is_authorized` gates every money-spending and
  spend-adjacent bridge action (new / plan / approve / start / config /
  draft / steering); read-only actions never consult it.

### 7. Auto-approve-shaped paths in serve/exec (`crates/server/src/rest.rs`, `crates/cli/src/exec.rs`)

- **exec auto-approves the plan by design** (headless CI: plan file in,
  exit code out). Compensating controls: the unattended scrutiny floor
  (surface 5), underspecified/wrong-plan escalations exit 3 instead of
  approving, and `--yes` is a documented no-op — no hidden flag.
- **No REST endpoint auto-approves anything.** Approves are explicit
  operator POSTs gated by the mutation token (`x-kranz-token`), and each
  decision endpoint pre-validates the exact pending object (plan revision,
  grant command, question id + option) so a stale or absent target is a
  409, never a silently ignored 202; the engine re-validates at drain time.
- **`autoWork`** (config): drains the queue automatically — but queueing a
  mission is itself an operator act (draft `--yes` / `ticket queue`), so no
  unreviewed plan reaches a run through it. Default off.
- **Slack bridge**: approve/config buttons are spend-gated (surface 6); the
  approve flow re-checks the parked mission before enqueueing.

## Adjacent full-replace lists (recorded for completeness)

These custom lists REPLACE by design; both are validated fail-closed and
neither can strip a safety floor, so they are not findings:

- **`routing.taskClassRules` / `routing.patternRules`** (config.rs): a
  configured table replaces the literal task-class floor — but the omission
  direction is the SAFE side (any class the table doesn't name stays
  Frontier; a `local` route with no endpoint fails safe to Frontier). Shape
  validation (blank/duplicate classes/patterns) fails closed. The tracked,
  base-branch-owned `.kranz/routing-rules.json` file
  (`crates/engine/src/routing_rules.rs`, docs/routing-rules.md) populates the
  same table and supersedes this key wholesale when present — recorded on
  the mission's decision log, never a silent override.
- **`workerCandidates`** (config.rs): the COMPLETE worker backend list when
  non-empty — every candidate is validated by the same rules as the worker
  role (known backend, supported model pair, the worker model floor, the
  fail-closed sandbox pairs), and a single-entry pool is rejected as a
  roundabout `worker.backend`.
- **`contractEnvPassthrough`**: extends the cleared contract-command env
  with NAMED vars only; names colliding with managed keys are refused,
  values never logged. Extends-from-empty. Workspace bootstrap, readiness
  and data commands get a name only when the repo's `secrets[]` also
  declares it. That includes `SSH_AUTH_SOCK` (the forwarded ssh agent) and
  `GIT_CONFIG_GLOBAL` (your global git config): both sign in as you, so
  neither crosses by default. Without the git config those commands commit
  as a neutral `kranz gate` identity. Proxy and CA variables always cross.
- **`workspace.allowedMounts`**: host paths the container workspace provider
  may bind-mount when the workspace contract's `mounts[]` asks for them.
  Operator-only. The contract is repository content, so a mount needs both
  parties: a contract mount that is not listed here refuses provisioning,
  naming it. Paths compare exactly (a trailing `/` is ignored); empty, the
  default, allows none.
- **`contractCommandTimeoutSecs`**: the wall-clock limit, in seconds, an
  engine-run contract `command` assertion gets when it carries no
  `timeoutSecs` of its own. Operator-only — refused from the project layer
  and from runtime `config-change` patches
  (`crates/engine/src/config.rs`'s `CONFIG_TRUST_RULES`), since it is a
  mission-wide ceiling the repository being validated must not loosen on
  itself. A per-assertion `timeoutSecs` in the plan (1-14400, frozen with
  the approved contract) wins over this key, which wins over the engine's
  600-second default; every value is clamped to 1..=14400 regardless of
  source (`crates/engine/src/contract_timeout.rs`). Validation rounds and
  the final gate resolve and enforce the same limit.
- **`standardGates`** (config.rs, `crates/engine/src/contract_standard_gates.rs`):
  the repository's standard gate commands, compared at plan approval against
  the contract's command assertions to record which configured gates the
  contract leaves uncovered (the advisory `uncovered-standard-gate`
  `gate.result`, D-X1). A repository-layer list REPLACES the global one
  wholesale, like every other config array here — but this is an accepted
  exception rather than a finding: the check is purely advisory (it never
  executes any configured command and never refuses approval), so a
  repository narrowing or clearing the operator's global list cannot make
  anything unsafe run — it only changes which gap gets pointed out to the
  approver. A per-repository standard-gate list legitimately differs from a
  global default one, unlike a safety floor such as a deny list. Absent or
  empty means no gate and no `gate.result`. A blank entry is refused at
  validation; not runtime-patchable. See
  [docs/notes/contract-standard-gates.md](notes/contract-standard-gates.md).
- **`diskFloorBytes`**: the free-space floor, in bytes, on the integration
  worktree's volume. When no config file sets it, `config::load` applies
  `disk_footprint::DEFAULT_DISK_FLOOR_BYTES` (5 GiB); `0` disables the
  check. A config built in code without the key has no floor. Only the
  operator can set this value before mission creation. The project and the
  control inbox cannot change it. At a milestone boundary, free space below
  the floor blocks the milestone with `BlockCause::Disk`. Free space and
  resume with `kranz run --mission <id>`.
- **`buildOutputDirs`**: worktree-relative directories (e.g. `target`) the
  engine may delete to reclaim disk space. Default empty, which turns the
  feature off entirely. Each entry is validated
  (`config::validate_build_output_dirs`): it must be relative, non-empty,
  and contain no `.`, `..`, or empty path component; `/` is the only
  accepted separator, so an entry containing a backslash (`\`) is refused —
  an entry such as `build\out`, which validated before this check was
  added, now fails config load and is refused as a runtime patch. An
  invalid entry is refused at config load, and the removal step
  independently re-validates each entry before touching it. Operator-only — refused from the project
  layer (a repository must not name its own directories for the engine to
  delete). Set the list in `~/.kranz/config.json` before mission creation.
  Runtime changes are refused. At milestone start and at
  the top of each validation round, when this list is non-empty and the
  active tree is this mission's own integration worktree (never the primary
  checkout), the engine probes free space on that worktree's volume and,
  only if it is below `diskFloorBytes + buildOutputMarginBytes`, removes
  each configured directory (`build_output::remove_build_output`) before
  the footprint record and floor check run. Where free space cannot be
  measured (e.g. a non-Unix host without a probe), nothing is removed. A
  symlinked entry or a symlinked parent component is never followed or
  removed, a directory holding git-tracked files is skipped, and nothing
  outside the worktree is touched. The tracked-file check counts the entry's
  exact path literally (glob characters and a leading `:` have no special
  meaning) and case-insensitively; a check that fails to answer removes
  nothing and records the reason in the decision. An entry is removed only
  when every path component matches the on-disk name exactly, byte for
  byte — for example, `SRC` for a directory actually named `src` is skipped
  as `skipped-name-mismatch`, and nothing is removed. One `orchestrator.decision`
  is recorded per reclaim attempt, naming each directory's outcome and bytes
  plus free space before and after, even when every entry was skipped. The
  cost: the next build in that worktree starts cold. Known limit: a milestone already
  blocked on the disk floor is only re-measured on resume
  (`MissionEngine::handle_blocked`), not reclaimed — the next reclaim runs at the
  following boundary (the next milestone start or validation round), not on
  resume itself.
- **`buildOutputMarginBytes`**: the margin, in bytes, added to
  `diskFloorBytes` to decide whether a build-output reclaim runs: it runs
  when measured free space is below `diskFloorBytes + buildOutputMarginBytes`
  (so with a `0` floor, below the margin alone). When unset,
  `disk_footprint::DEFAULT_BUILD_OUTPUT_MARGIN_BYTES` (15 GiB) applies.
  Like `diskFloorBytes` this requires operator consent. Changes through a
  project file or a control-inbox command are refused.

### Runtime consent and webhooks

The engine applies the same restrictions when it drains the inbox as
when REST or Slack previews a request. The inbox cannot lower the worker
model floor with `allowBelowDefaultWorkerModel` or set `orchestrator.backend`
to anything except `claude`. Set protected preferences in the operator
file before starting a mission.

GitHub hook credentials, allowed users, trigger labels and automatic queue
approval belong in `~/.kranz/config.json`. Move those keys out of project
files. A repository can still lower its CI draft limit. To keep keys
separate, use canonical absolute paths in the operator file.

```json
{
  "hooksByRepository": {
    "/srv/projects/example": {
      "secret": "<replace with the GitHub webhook secret>",
      "allowUsers": ["project-reviewer"],
      "autoQueue": false
    }
  }
}
```

Repository entries override the global `hooks` defaults. For a multi-repo
server, omit a global secret to keep unmatched repositories closed.
Blank labels or secrets fail validation.

## Findings and dispositions

- **F1 — hook-guard fails open on guard error (ACCEPTED, documented).**
  `kranz hook-guard` exits 1 (non-blocking) when the guard itself fails —
  an unreadable spec or unparseable payload — so a broken guard never
  freezes a worker session (`crates/cli/src/hook_guard.rs`). The miss stays
  visible: a structured error record is appended, a notice lands in the
  transcript, and the authoritative engine-side out-of-contract sweep still
  judges the session. This is the sweep's only true fail-open, and it is a
  deliberate availability trade with a compensating control, documented at
  the site since KRZ-302. Disposition: accepted exception.
- **F2 — `--allow-unvalidated` lacks the `dangerously-` prefix (ACCEPTED).**
  It overrides a refuse-to-run meta-gate (the unattended scrutiny floor),
  not a deny list; it is scoped to headless `exec`; its name states exactly
  what it permits; and `skipScrutiny` itself remains an operator config
  decision. Pinned to exactly that blast radius by
  `composition_audit_allow_unvalidated_lifts_only_the_unattended_scrutiny_floor`.
  Disposition: accepted exception.
- **F3 — checkpoint secret scan honors mission-tree waivers (ACCEPTED,
  bounded).** The engine's commit-time scan reads `.kranz/secret-allowlist`
  from the tree being committed, so a mission could waive its own finding
  at checkpoint time. Bounded three ways: a waiver must name the exact
  (rule, value) fingerprint; the waiver edit is committed on the mission
  branch in plain sight; and the merge-time scan — the authoritative gate —
  reads the allowlist from the live base SHA, where mission-branch waivers
  do not exist. Disposition: accepted as defense-in-depth layering; the
  merge gate is the boundary. No code change warranted.
- **F4 — Slack per-repo allowlist replaces the global one (ACCEPTED,
  documented).** A non-empty per-repo `allowUsers` replaces the global list
  rather than unioning with it. The replace is deliberate (the repo list is
  operator-authored) and guarded (an empty repo list inherits the global
  one, so the widening cannot happen by omission). Disposition: accepted,
  semantics recorded above and pinned by test.
- **F5 — `--force-lock`, `ticket queue --force`, `serve --insecure-lan`
  lack the prefix (ACCEPTED).** None short-circuits a deny list: the lock
  steal is probe-gated fail-closed, the queue force skips readiness only
  (cycles never overridable), and the LAN flag adds requirements.
  Disposition: accepted exceptions, enumerated in the naming-rule tripwire
  test.
- **F6 — green audit on the three footgun classes.** No surface was found
  where a custom list replaces a safer compiled-in default, where a flag
  silently bypasses a deny/blocklist, or where allow beats deny. Every
  verdict above is pinned by a `composition_audit_*` regression test —
  including
  `composition_audit_config_deny_patterns_extend_never_replace_builtin_worker_deny`,
  which guards the most dangerous surface (the worker deny list) against a
  future replace-shaped regression.
