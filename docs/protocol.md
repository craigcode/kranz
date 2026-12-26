# Kranz server protocol (REST + WebSocket)

Served by `kranz serve` (crate `kranz-server`, axum). The Tauri shell embeds the
same server and points its webview at it. The server NEVER writes
`events.jsonl` (single-writer rule §4.3) — writes go through the control inbox.

Base: `http://127.0.0.1:<port>` (default 4560). All JSON camelCase, matching
the engine's serde shapes.

When global `host.repos` is configured, every repository operation below is
also available under `/api/repos/:repoId/...` (for example,
`/api/repos/kranz/missions`). `GET /api/repos` returns the static operator
catalog with health, display, grouping, and pin metadata. The unscoped forms
remain migration aliases only for an explicit `host.defaultRepo` or one sole
healthy repository; otherwise they fail without selecting a repository.
Every path under an unavailable repository — and every unscoped path when
the explicit default repository is unavailable — returns
`503 {"error":"repository unavailable","repoId",…,"detail",…}`, so an
unhealthy root stays distinguishable from an unknown repo id (404).
Unknown `/api/*` paths always return JSON and never fall through to the
dashboard SPA.

The additive `feature.progress` event records a sequential feature’s pinned
`baseSha` and cumulative commit receipts. Folded state exposes the optional
`featureBaseShas` map; it is absent for legacy logs without these events.
See the [contract change](reviews/2026-09-05-feature-progress-contract.md) for
retry, recovery, and upgrade semantics.

## REST

Error responses retain their HTTP status and `error` text. Planning conflicts
may additionally carry a stable `code`: `mission_not_hosted`, `turn_in_flight`,
`repository_busy`, or `stale_plan`. Clients should use a present code even when
it is unknown; message-based fallback applies only when the field is absent
(older servers). Explanatory wording is not the recovery contract.

Each repository shares its capacity across URL aliases. Expensive REST
reads, writes, pull request creation, GitHub intake, Sentry intake and live polling run
under independent limits. Excess requests receive `503`. Live pollers
retry when capacity returns, keeping their validated cursor.

Mission and ticket mutations that take JSON objects, and signed GitHub
events selected for processing, accept up to 2 MiB. The parser requires
one object with unique keys at every depth. It counts up to 65,536 JSON
values including the root and nested containers, and keeps the JSON
decoder's recursion limit. Oversized bodies receive `413`. Malformed
objects, duplicate fields and excessive nesting or value counts receive
`400`. Routes with optional bodies still accept an empty request.

Command assertions may include optional
[`negativeControl`](contract-controls.md) definitions, and an optional
`timeoutSecs` (integer, 1-14400) overriding the engine's 600-second default
wall-clock limit for that one command; the operator-only config
`contractCommandTimeoutSecs` in `~/.kranz/config.json` is consulted when
`timeoutSecs` is absent (see [gates](knowledge/validation/gates.md)).
Milestone block/lift
events may include optional `blockContext` with typed `owner` and `cause`; see
the [block context contract](reviews/2026-09-12-block-causes-contract.md).
Absent fields retain legacy behavior.

| Method/Path | Response |
|---|---|
| `GET /api/missions` | `[{ "id", "status", "goal", "createdAt", "merged" }]` (folds each log; tolerate corrupt ones with `"status":"failed"` + `"error"`; `status` now also includes `"approved"` for an approved mission with no run activity yet — additive, backward-compatible). `merged` is a cheap `git merge-base --is-ancestor` probe of the mission branch tip against the LIVE base branch tip (not the pinned `base_sha`): `true` once the base has absorbed the mission's commits (Landed), `false` while still unmerged (Delivered), `null`/absent when there is no mission branch yet or a ref fails to resolve — a per-mission git failure degrades only that row, never the whole list |
| `GET /api/missions/:id/state` | full `MissionState` JSON (fold of events.jsonl; NOT the state.json cache) |
| `GET /api/missions/:id/workspace` | derived local workspace summary: `{"isolation","cwd","lifecycle","worktreeActive","sandboxes":[{role,enforce,extraWriteCount,egressCount}],"preflight":{status,summary,eventSeq},"pin","previews","takeover","contract":{present,services,previews}}`. Values come from folded config, the repository-namespaced deterministic integration-worktree path, and the latest existing `preflight:` decision event (including an explicit clean outcome that supersedes older warnings); no configured paths, hosts, or secrets are copied into the sandbox rows. `contract` is the `.kranz/workspace.json` presence flag (D-H): `present:false` with zero counts when no valid contract exists at the repo root. `pin` is the provider identity pinned at plan approval (`{provider,template,version}` from `workspace.provider.pinned`; `null` on missions approved before pinning existed). `previews`: for local kinds the contract's `[{name,urlTemplate}]` placeholders, UNFILLED and only once a readiness pass is on the log — never a fabricated URL — else `null`; for `remote` the substrate-reported `[{name,url,auth?}]` recorded on the latest `workspace.provisioned` (name-matched, same readiness-pass gate, `auth` omitted when the substrate did not say). `takeover` is how a human takes over: for local-worktree the plain truth "work locally in the workspace cwd (<cwd>)" (no SSH/remote fiction); for `remote` the substrate-reported SSH/web URL from `workspace.provisioned` (`null` until a provision lands); `null` when no pin names the provider |
| `GET /api/missions/:id/events?since=<seq>` | `[Event]` with `seq > since` (omit `since` → all) |
| `GET /api/missions/:id/plan` | contents of plan.json (404 if not approved yet) |
| `GET /api/missions/:id/plan.md` | `{"markdown": "<plan.md contents>"}` (404 if not approved yet) |
| `GET /api/missions/:id/revision-diff` | pending revised-plan review artifact: `{"revision", "instructions", "markdown", "diff"}`. `markdown` is the proposed revised plan rendering; `diff` is a simple line diff from current plan.md to revised-plan.md. 404 if no revision is awaiting approval |
| `GET /api/missions/:id/report.md` | `{"markdown": "<report.md contents>"}` (404 until the mission completes) |
| `GET /api/missions/:id/review-packet` | `{ "packet", "markdown" }` — read-only [human review projection](review-packets.md); always requires the existing read or mutation capability in `x-kranz-token`, including loopback |
| `GET /api/missions/:id/report.md?review=true` | `{ "markdown" }` — report plus a fresh human review packet, generated without writing the report; always requires the header capability |
| `GET /api/missions/:id/diff-stat` | `{"diffStat", "baseSha", "tip"}` — `git diff --stat` of the pinned `base_sha` (set at plan approval) against the mission branch tip. 404 if the plan is not approved yet (no `base_sha`) or the mission branch does not exist yet |
| `GET /api/missions/:id/pr-handoff` | PR handoff for a COMPLETE mission (never pushes): `{"kind":"needsPush","command",…}` \| `{"kind":"readyToCreate",…}` \| `{"kind":"unavailable","reason"}`. Probes whether `origin` advertises the mission branch (`git ls-remote`); missing remote branch → copyable `git push` only |
| `POST /api/missions/:id/pr-handoff/create` | runs `gh pr create` only when handoff is `readyToCreate` (remote branch already present). Never `git push`. `409` otherwise |
| `GET /api/missions/:id/readiness` | backend readiness probe for the mission's config: `{"missionId","roles":[{role,backend,status,detail,nextAction}],"overall","warnings"}`. Status enum: `ok` / `missing` / `unauthenticated` / `rate_limited` / `unsupported` / `unknown` / `meterless`. Requires read authority |
| `GET /api/missions/:id/runs/:runId/transcript` | JSONL parsed into a JSON array of raw stream values (404 if missing) |
| `GET /api/missions/:id/hook-status` | the EPHEMERAL hook-signal projection (ticket `agent-hooks-status-signals`): `{"missionId","authoritative":false,"note","runs":[{"runId","registeredAt","signal":{"signal","detail","receivedAt"}?}]}`. Signals are hook-derived lifecycle hints (`running` / `needs-input` / `interrupted` / `turn-finished`) re-read per request from the gitignored `.kranz/hook-status/` runtime dir — observability only, NEVER folded mission state; `authoritative` is always `false`. 404 for an unknown mission |
| `POST /api/missions/:id/permission/answer` | body `{"requestId","bindingDigest","allow"}` → `202 {"queued":true}`; exact pending one-call consent, mutation authority required. Unknown/stale/expired/prohibited allows are `409`; extra actor fields rejected. See [live permissions](acp-live-permissions.md). |
| `POST /api/hook-status` | the hook-status lane's ONLY write: body `{"token","missionId","runId","signal","detail"?}` from a session's `kranz hook-status` relay → `202 {"recorded":true}`. Authenticates with the per-RUN capability token (constant-time compared against the registration's SHA-256 hash) — NOT the serve mutation token, so the route is exempt from the mutation-token gate (like `POST /api/hooks/github`'s HMAC). The body is limited to 16 KiB (`413`); path-traversal ids and unknown runs are `404`; wrong/stale tokens are `401`; a `signal` outside the four-value vocabulary is a `4xx`. The handler's only write is the projection file — no event, no state mutation, no grant path |
| `GET /api/escalation-metrics` | the flight-surgeon console fold (crates/engine/src/escalation_metrics.rs): `{"autonomy":{closedMissions,zeroInterventionMissions,zeroInterventionShare,completed,failed},"rubberStamp":{decidedGrants,p50Ms,p90Ms,underTenSeconds},"falseGreens":{completedMissions,falseGreens,falseGreenRate,withInterventions,zeroIntervention,tracedDefects},"ledger":[{ts,missionId,kind,milestoneId,ask,decision,latencyMs}]}`. Per-host aggregate computed per-request from the mission event logs plus `traced-from-mission` ticket frontmatter; rate/percentile fields are `null` when their denominator is 0 |
| `GET /api/standards-metrics` | deterministic cross-mission Flight Rules fold, split by stable rule/revision: raw applicable/evaluated/advisory/fail/block/waiver/not-evaluated/false-green counts, honest optional rates, resolution time, score distribution, minimum-sample suppression, and evidence-backed checker smells. Recomputed from event logs and traced-defect tickets; no analytics store |
| `GET /api/missions/:id/standards` | approval-pinned manifest, six-state rule coverage, and exact current waiver candidates for one mission. Absence remains not-evaluated, never green |
| `POST /api/missions/:id/standards/waiver` | Mutation-authenticated human waiver. Send the reviewed `candidateId` from `GET /standards` with the rule, revision, finding subject, reason and expiry. Under the writer lock the server rechecks the approved pin, exact finding and scoped diff. A missing or stale identity returns 409 and requires fresh review. |
| `GET /api/missions/outcomes?windowDays=30` | Existing outcomes plus optional additive `outcomeReasons` (mapping v1): current mission state, historical observations and task-class counts. The inclusive activity window selects missions by latest recorded event and retains their full history; reason categories overlap. Other metrics keep their existing scope. `windowDays` is an integer from 0 to 36525, default 30; invalid values return 400. See [recorded outcome reasons](outcome-reasons.md). |
| `GET /api/cost-per-merged-change?windowDays=30` | cost per merged change for the served repo (KRZ-329; crates/engine/src/outcomes.rs): `{"windowDays","closedInWindow","totalCostUsd","mergedChanges","usdPerMergedChange","zeroInterventionShare"}`. The denominator is derived at fold time from the event logs plus the live ancestry probe (merged.rs), never stored; `usdPerMergedChange`/`zeroInterventionShare` are `null` when their denominator is 0 (absent, never zero). `windowDays` defaults to 30 and is inclusive at both ends |
| `POST /api/missions/:id/control` | body = `ControlCommand` JSON (`{"kind":"msg","text":"...","interrupt":false}`, `{"kind":"pause"}`, `{"kind":"resume"}`, `{"kind":"config-change","patch":{...}}`, `{"kind":"request-revision","instructions":"..."}`, `{"kind":"approve-revision","revision":1}`, `{"kind":"reject-revision","revision":1}`) → `202 {"queued":true}`; a config patch is merged with current state and validated synchronously, with invalid backend/model/floor selections returning `400` before enqueue |
| `POST /api/missions/:id/revise` | body `{"instructions":"..."}` → queues `request-revision` for an active, approved-plan mission; `202 {"queued":true}`. Empty instructions are `400`; Planning/terminal missions are `409` |
| `POST /api/missions/:id/revision/approve` | body `{"revision":1}` → queues `approve-revision` for the matching pending revision; `202 {"queued":true}`. Stale/missing revisions are `409` |
| `POST /api/missions/:id/revision/reject` | body `{"revision":1}` → queues `reject-revision` for the matching pending revision; `202 {"queued":true}`. Stale/missing revisions are `409` |
| `GET /api/health` | `{"ok":true,"version":"<crate version>"}` |

Static dashboard files served from a configurable dir at `/` (SPA fallback to
index.html).

## Tickets (backlog over REST)

Read-only routes re-parse `.kranz/tickets/<slug>.md` from disk on every
request (no cache, matching the rest of this crate). Both `POST` routes are
mutation-token gated like every other non-GET/HEAD request (see §Authority
below), and
every route validates `:slug` at the route boundary before touching the
filesystem — an invalid slug (bad chars, traversal) is `400`, never a
filesystem error.

| Method/Path | Behavior |
|---|---|
| `GET /api/tickets` | `[{ "slug", "priority", "state", "title", "blockedBy" }]` — one summary row per parseable ticket under `.kranz/tickets/`, matching what `kranz ticket list` renders; rows also carry the additive `trigger` field (webhook provenance, `null` for human-authored tickets) |
| `GET /api/tickets/:slug` | the full parsed ticket — `slug`, `title`, `priority`, `schedule`, `blockedBy`, `goal`, `context`, `scopingAnswers`, `acceptanceHints`, `trigger`, `state` — plus `needsContext`, the orchestrator's clarifying questions if a prior draft came back NEEDS-CONTEXT, and `wrongPlan`, the planner's escalation reason if it came back WRONG-PLAN (`null` otherwise). `400` for an invalid slug, `404` when no ticket file exists for it |
| `POST /api/tickets/:slug/draft` | long-running: mirrors `POST /api/missions/:id/start` by creating the planning mission synchronously (so a real mission id exists for the response) and spawning the draft turns as a background task. `202 {"missionId":"m-…"}`. Draft progress is observable over that mission's existing `GET /api/missions/:id/ws` WebSocket feed — **not** an SSE feed, since this server has no SSE transport. The terminal outcome (drafted into Review vs NEEDS-CONTEXT) shows up back on `GET /api/tickets/:slug`. `400` for an invalid slug, `404` for an unknown ticket — both checked synchronously before anything spawns |
| `POST /api/tickets/:slug/approve` | body `{"force": bool, "missionId": "m-…"}` (`force` default `false`; `missionId` optional) → `200 {"approved":true,"missionId":"m-…"}`. `missionId` is the drafted mission the caller reviewed: `409` when the ticket no longer points at it (re-drafted from another surface), so an unseen plan is never queued. The dashboard always sends it. Runs the same gate as `kranz ticket approve`: `409` when the ticket is not in REVIEW; `409` naming the unsatisfied blocker(s) when a `blocked-by` entry has not reached mission-Complete and `force` is false; `409` with the cycle path (e.g. `a -> b -> a`) when a `blocked-by` cycle is reachable from `:slug` — a cycle is never overridable by `force`. `400` for an invalid slug |

See docs/tickets.md for the `blocked-by` dependency primitive itself
(satisfaction semantics, cycle detection, the CLI's `--force`, and the
work-time skip-with-warning) — this section covers only the REST shapes.

## Webhooks (external triggers; design D-F)

`POST /api/hooks/github` accepts GitHub webhooks for CI failures and PR
review comments and drafts ONE audited ticket per trigger through the normal
ticket pipeline — never a prompt loop, never a run, never a land (ticket
`trigger-ci-pr-fix-mission`). The route authenticates with the per-repo
`hooks.secret` HMAC (`X-Hub-Signature-256`: hex HMAC-SHA256 of the raw body),
NOT the mutation token, and refuses CLOSED when no secret is configured.
Set GitHub identity and consent in `~/.kranz/config.json`. Move existing
project credentials there before upgrading. For separate keys, put a `hooks`
object under `hooksByRepository` keyed by the canonical absolute checkout path.
These entries override the operator’s global defaults. The project can only
reduce its CI draft limit. The operator sets `hooks.secret`, `hooks.fixLabel` (default `kranz:fix`),
`hooks.queueLabel` (default `kranz:fix-and-queue`), and `hooks.allowUsers`
(GitHub logins explicitly allowed to request work through PR comments,
compared case-insensitively). An absent or empty `allowUsers` disables comment
triggers; HMAC verification authenticates GitHub's delivery, not the comment
author's authority. The queue label queues a drafted plan only when the
operator also set `hooks.autoQueue: true` in the global config
(`~/.kranz/config.json`; default `false`, and the project file setting it is a
config error). With it on, a queue-labelled comment from an allowed user puts
the drafted plan in the queue with no local review of the plan; with it off the
draft parks for review like a plain fix label and the ticket records
`fix-and-queue-not-enabled`. For example, set `"allowUsers": ["your-github-login"]`
inside the operator’s `hooks` object to enable your own comment triggers.
Workflow-failure triggers remain independent of this comment allowlist, but
must originate in the receiving repository; a fork's matching branch name
does not authorize a draft. A malformed or operator-only-key config, from
either webhook route, never echoes its filesystem path (or any config
content) back to the caller — the response is a fixed, generic error and the
full error goes to the server's own log.
In a multi-repository
serve the repo-scoped twin `/api/repos/:repoId/hooks/github` verifies against
THAT repository's config and identity. CI-failure triggers are capped: at most `hooks.ciDraftsPerHour` new tickets (default 3) are drafted per rolling hour, and a further failing run is answered `429` with `outcome: "rate-limited"`. The project file may lower that number and may not raise it.

| Method/Path | Behavior |
|---|---|
| `POST /api/hooks/github` | Headers `X-GitHub-Event`, `X-Hub-Signature-256`, JSON body. `401` on a bad/missing signature; `403` when no `hooks.secret` is configured (refused closed), when the payload's `repository.full_name` does not match the served repo's origin identity, or when that identity cannot be established (no origin / non-github.com URL); `202 {"outcome":"ignored"}` for non-allowlisted event kinds (anything but `workflow_run`, `issue_comment`, `pull_request_review_comment`) and for allowlisted events matching no trigger rule (non-`completed`/`failure` run, run off the default and `kranz/mission-*` branches, comment without the trigger label, comment not on a PR, non-`created` action); `202 {"outcome":"duplicate","ticketSlug"}` when a ticket already exists for that workflow run id / PR number (dedup — never a second ticket); `202 {"outcome":"drafted","ticketSlug","missionId","queued"}` otherwise. The ticket (`trigger-ci-<run id>` / `trigger-pr-<n>`) carries `trigger: ci-failure\|pr-comment` frontmatter and a provenance block in its Context (source url, actor, consent state, bounded + scrubbed excerpt), then goes through the exact `POST /api/tickets/:slug/draft` pipeline. `queued` is true ONLY when the comment carried the queue label AND the operator's global config sets `hooks.autoQueue`; the drafted plan is then committed and queued with no local review of it, so the standing `autoQueue` opt-in is the human decision. A queued mission still starts only via `kranz work` / queue drain (which `autoWork` automates). Every accepted/ignored/refused request emits one decision log line (source, actor, event kind, consent state, outcome); the secret, the signature, and the raw body are never logged |

## Mission lifecycle (server-hosted engine; M2.5)

`kranz serve` can HOST missions: for missions it creates, the server process
IS the single-writer engine (it holds the mission lock; a concurrent
`kranz run` correctly refuses, and either side can resume what the other
started — the event log is the source of truth).

HTTP and Slack share four blocking lifecycle slots per repository.
A request that cannot acquire a slot receives a busy error (HTTP `503`).
Disconnecting does not release a slot while filesystem or Git work is
still running. The separate gates for running missions and approving
plans continue to apply.

| Method/Path | Behavior |
|---|---|
| `POST /api/missions` | body `{"goal":"...", "config": {optional partial MissionConfig patch}}` → creates the mission (engine held in the server registry) → `201 {"id":"m-…"}` |
| `POST /api/missions/:id/planning/turn` | body `{"text":"..."}` → runs one planning turn → `200 {"reply":"..."}`. Seed replies are prepended. Activity streams over the WS feed as usual. `409` if the mission is not hosted here, not in planning, or a turn is already in flight |
| `POST /api/missions/:id/planning/request-plan` | → `200 {"ready":true, "plan":{...}, "planIdentity":"<sha256>", "estimate":{...CostEstimate}}` or `200 {"ready":false, "reply":"<orchestrator prose>"}` (NotReady returns to conversation) |
| `GET /api/missions/:id/pending-plan` | → `200 {"pending":true,"plan":{...},"planIdentity":"<sha256>"}` or `200 {"pending":false}`. The identity binds the exact preview, including its reviewer requirements |
| `POST /api/missions/:id/approve-pending` | body `{"planIdentity":"<sha256>","start":false}` → atomically approves the matching parked plan → `200 {"branch":"kranz/mission-…","started":false}`. Missing/stale identities or no pending plan return `409`; refresh and review the preview before retrying. Optional `"start":true` also starts the approved mission |
| `POST /api/missions/:id/approve` | body `{"plan":{...}}` (the plan previously returned) → commits plan.json/plan.md/index.md exactly like the CLI → `200 {"branch":"kranz/mission-…"}` |
| `POST /api/missions/:id/start` | spawns `engine.run()` as a background task → `202 {"running":true}`. Re-invocable when the mission is Blocked (after queueing guidance via control) or after a server restart (`resume` semantics). `409` while already running, or when a multi-repository serve's `host.maxConcurrentRepos` budget is saturated |
| `POST /api/missions/:id/merge` | COMPLETE missions only. Acquires the repository's merge lock (one merge at a time; `409` `repository_busy` when another merge is live or a mission that works in the primary checkout is running; a mission running in its own worktree does not block it), pins live-base + mission-tip SHAs, merges in a detached scratch worktree, runs the base-owned bounded gate suite there, and fast-forwards the base only to the exact tested integration commit → `200 {"merged":true,"commit":"…"}`. Optional body `{"acceptBasePolicy":"<digest>"}`: when `.kranz/merge-gates.json` or `.kranz/secret-allowlist` on the base branch differs from the commit pinned at plan approval, the merge returns `409` with `code: "base_policy_changed"` before any gate runs, and its message names the files and the digest of the policy now in force; resending with that digest accepts exactly that policy and proceeds. Busy/non-complete/conflict/moving-base requests return `409`; invalid/failing gates or secrets return `422` |
| `POST /api/missions/:id/abandon` | optional body `{"reason":"..."}` → the engine's canonical abandon (terminal-refusing, `mission.abandoned` recorded, then the mission's leftover worktrees that hold only committed files removed) → `200 {"abandoned":true}`. A mission hosted here is taken out of the registry first (an idle engine is dropped; a running task is aborted and awaited). A lock held by a foreign process → `409` — the web never force-steals |
| `POST /api/missions/:id/delete` | optional body `{"all":true}` → removes a TERMINAL mission's directory and, first, its leftover worktrees that hold only committed files, mirroring `kranz clean`: Failed/Abandoned (and planning husks) delete by default; Complete needs `"all":true` (completed missions feed the cost-calibration corpus); live missions and live locks → `409`. POST (not the DELETE verb) so the mutation-token gate applies by construction → `200 {"deleted":true}` |
| `POST /api/missions/:id/release` | un-hosts an idle in-planning mission: drops the engine from the registry and frees its single-writer lock so an external runner (a terminal `kranz plan`, `kranz work`) can take over → `200 {"released":true}`. `409` while a planning turn is in flight (the web never force-steals). `404` for an unknown mission. POST so the mutation-token gate applies by construction; idempotent — calling it on a mission that is not currently hosted still returns `200 {"released":true}`. Prefer the repo-scoped form `POST /api/repos/:repoId/missions/:id/release`; `kranz release` authenticates `GET /api/repos`, maps the selected root against that live catalog, and refuses an unmatched/empty catalog before posting. The unscoped path remains a migration alias only |
| `POST /api/queue/drain` | runs the queue's drain/claim/skip loop (`kranz_engine::work::drain_queue`) as a background task on the serve process — just ANOTHER dispatcher, arbitrating against an external `kranz work` process through the queue claim files and the events.jsonl single-writer lock exactly as today (no new locking) → `200 {"live":bool,"currentMissionId":string|null,"ran":[string],"parked":[string]}`. IDEMPOTENT while a drain is live: a second call while the tracked drain task has not finished returns that live drain's current state instead of spawning a second one. An empty queue settles `live:false` quickly. `409` when a multi-repository serve's `host.maxConcurrentRepos` budget is saturated. Gated by the mutation token like every other non-GET/HEAD request |
| `GET /api/queue` | the queue front-to-back, who (if anyone) currently holds the busy lock, and this host's own drain tracker → `200 {"entries":[{"missionId","ticketSlug"?,"priority","seq","readiness"?}],"busyWith":string|null,"drain":{"live":bool,"currentMissionId":string|null,"ran":[string],"parked":[string]},"maxConcurrentReposAvailable"?,"maxConcurrentReposSaturated"?}`. Each entry's `readiness` is the same shape as `GET /api/missions/:id/readiness` (best-effort; omitted when the probe fails). The optional `maxConcurrentRepos*` fields appear only when the host participates in a multi-repository `host.maxConcurrentRepos` budget — agents use `maxConcurrentReposSaturated:true` to distinguish "queue empty / autoWork idle" from "global cap blocking drains". Tokenless — read-only |

Hosted-engine rules: planning endpoints serialize per mission (one turn at a
time) and lazily ATTACH an on-disk in-planning mission into the registry
(resume under the single-writer lock); `start` consumes the hosted engine
into the run task; when the run ends (Complete/Blocked/Failed) the registry
entry is dropped and the lock released — the mission is then
observable/resumable from anywhere.

## Authority: mutation token

Every `/api/...` request whose method is other than GET/HEAD — POST, PUT,
PATCH, DELETE, and any other method — requires the per-serve session token
via the `x-kranz-token` header; the read-only token (see below) is never
accepted for them. CLI serving requires authentication for GET/HEAD and
WebSocket upgrades on every bind, including loopback, using either the mutation
token or the separate read-only token described below. `/api/health` remains
public. `--read-auth` is retained as a compatibility flag and is enabled by
default. Development origins on localhost ports 5173/1420 require
`--dev-origins`; normal serving admits its own origin and the Tauri app.
Human review packets and `report.md?review=true` requests always
require a header capability, even on loopback; see [human review packets](review-packets.md).
ONE exemption: `POST /api/hooks/github` (and its repo-scoped twin) — GitHub
cannot present the token, so that route authenticates with its own per-repo
HMAC signature and refuses closed when unconfigured (see §Webhooks).
The token is generated at serve start (or pinned via `--token-file`/
`$KRANZ_TOKEN`, or passed in by the embedding Tauri shell) and written to a
`0600` file; by default serve prints only that file's path, never the value
— `--show-tokens` prints the value once, at startup. A value on the command
line is refused: argv is readable by any local process (`ps`,
`/proc/<pid>/cmdline`). `--open` launches the bare URL with no
token in it (a URL is argv, and argv is world-readable); the dashboard shows
a paste-token field when an authenticated request is attempted without one and stores the
pasted token in sessionStorage. Missing/wrong
token → `401 {"error":"missing or invalid token"}`. Rationale: 127.0.0.1
binding + CORS stop the network and the browser; the token stops other local
processes and link-borne CSRF from creating or steering missions that spend
money. Single-repo compatibility stores it at `<repo>/.kranz/serve.token`,
with the bound address in `.kranz/serve.addr`; automatic discovery offers
that token only to a URL naming the recorded address. An
operator-catalog serve stores the one process token at
`~/.kranz/serve/<bound-endpoint>.token` with mode `0600`, never in every hosted
repository. Automatic CLI discovery matches the URL's complete local endpoint
and refuses host-ambiguous credentials. As a temporary compatibility fallback,
when no endpoint-scoped file matches, discovery also accepts a legacy
`~/.kranz/serve/<port>.token` from earlier serves (deprecated — the next
`kranz serve` rewrite writes the endpoint-scoped name). A live single-repo
`.kranz/serve.token` takes precedence over this legacy-only fallback so a
credential left by an ungraceful older serve cannot mask the current token.

## Authority: read-only token

Alongside the mutation token, every `kranz serve` mints a second, READ-ONLY
token (`--read-token-file` / `$KRANZ_READ_TOKEN` to pin it; generated
otherwise — a value on `--read-token` directly is refused for the same argv
reason as the mutation token) and stores it next to the mutation token with
the same `0600` discipline:
`<repo>/.kranz/serve.read.token` single-repo, or
`~/.kranz/serve/<bound-endpoint>.read.token` for an operator-catalog serve.
Pinned tokens must be non-empty visible ASCII without whitespace, and the read
token must differ from the mutation token. The CLI rejects invalid values before
binding, starting workers, printing credentials, or writing either token file.
With the default CLI read gate (and every non-loopback bind), GET/HEAD `/api/...` and the WS upgrade accept EITHER token via
`x-kranz-token`, but `?token=` accepts ONLY the read token. Mutation tokens
in query strings no longer authenticate as of v0.2.1. Mutating routes accept
ONLY the mutation token
(presenting the read token there is the same `401` as any wrong token). The
read token is therefore the one safe to hand to dashboards and agents — and
the one a deployment should prefer for anything that only observes. Sandboxed
workers can reach neither file: the tier-2 Seatbelt/bwrap profiles explicitly
deny reads of `.kranz/serve.token`, `.kranz/serve.read.token`, and
`.kranz/config.json`, and the tier-3 container masks any such file under the
session root with a `/dev/null` bind.

### Browser read-token exchange

`GET /api/read-token` returns `{"token":"<read-token-placeholder>"}` after validating
an `x-kranz-token` header containing either the mutation token or the read token.
This process-wide route is not repository-scoped. It always requires a valid
header, even when loopback reads are otherwise anonymous; a query credential
alone receives HTTP 401. Responses carry `Cache-Control: no-store`.

The dashboard retains its existing credential for HTTP headers and exchanges
it before each authenticated WebSocket connection. Only the returned read
credential enters the socket URL. Failed exchanges retry without falling back
to a mutation-token URL; closing or replacing a connection cancels its pending
exchange. Anonymous loopback sockets still connect without a token.

Embedders that omit a read token get a generated one through the same exchange.
For compatibility, the infallible router constructor also replaces an empty read
token or one equal to mutation authority with a distinct generated token; the CLI
validates pinned values before calling it. Existing custom WebSocket clients must use read
authority in their query or send a valid `x-kranz-token` header.

## WebSocket `GET /api/missions/:id/ws?since=<seq>`

Server → client messages (JSON text frames):

```json
{ "type": "snapshot", "seq": 412, "state": { ...MissionState } }
{ "type": "event",    "seq": 413, "event": { ...Event } }
{ "type": "state",    "seq": 420, "state": { ...MissionState } }
```

- Each repository accepts up to 32 sessions. Excess upgrades receive `503`.
- A new session receives a `snapshot`. When `?since=` is at most 5,000 events
  behind the head, the server replays events starting at `since+1` instead.
  A cursor ahead of the head gets a snapshot. A malformed cursor gets `400`.
- Subscribers to the same mission share a verified history for up to 250 ms.
  Each refresh checks the complete log and rollback witnesses before sending
  new `event` frames in order. Corruption or rollback closes the connection.
- After each lifecycle event the server sends a `state` frame. Worker
  messages only generate `event` frames.
- Client messages and frames are capped at 4 KiB. A `{"type":"ping"}`
  message of at most 128 bytes gets `{"type":"pong"}`.

Reconnect contract (plan Phase 3 acceptance): client tracks the last `seq`
seen; on reconnect passes it as `?since=`; kill/restart of the dashboard or
server loses nothing because the log is the source of truth.
