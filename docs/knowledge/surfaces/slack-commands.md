---
title: Slack /kranz command surface
owner: agent
freshness: check-on-touch
last_verified: 2027-01-01
verified_against:
  - crates/engine/src/approval.rs
  - crates/slack/src/catalog.rs
  - crates/slack/src/inbound.rs
  - crates/slack/src/bridge.rs
  - crates/slack/src/dispatch.rs
  - crates/slack/src/approve_flow.rs
  - crates/slack/src/format.rs
  - crates/slack/src/host.rs
  - crates/slack/src/config.rs
  - crates/cli/src/host_bridge.rs
  - crates/server/src/host.rs
  - crates/engine/src/planning.rs
  - crates/engine/src/ticket.rs
  - crates/engine/src/signals/proposal.rs
  - crates/engine/src/event_log.rs
  - 'command: cargo test -p kranz-slack'
---

Rechecked 2027-01-01 (UTC) against the audit's Low fixes. A Slack user ID that is empty, longer than 256 bytes or holds a control character is treated as unnamed, and an allowed caller is told the request named no user. Mission ids and branches in replies are escaped. The outcomes card lists plan approvals by source. REST approval refuses a body that names `actor` or `source` with 422. Command routing and allowlists are unchanged.

Rechecked 2026-12-31 (UTC) against the audit's Medium fixes. `PlanningHost` has no unattributed approve: `approve_pending_as` is required and the composed default of `approve_pending_if_as` carries the Slack actor. A plan-bound card clicked with no host is refused like one whose plan is no longer parked. `/kranz config` on a local role with `localModel` set changes `localModel`. The approve flow runs its engine reads and queue writes on the blocking pool. The command surface is otherwise unchanged.

Rechecked 2026-12-31 (UTC) against `crates/engine/src/event_log.rs`. Reading a sealed line now also checks its canonical form. The Slack command surface is unchanged.

Rechecked 2026-12-29 (UTC) against the Slack bridge, dispatch, approval
flow and both hosts. The slash command and plan card pass the authenticated
Slack user to the plan commit. The card still checks the pending plan's
identity. The sealed log retains the user ID. Derived plan approval reports
show the `slack` route and `slack-user` actor class.

Rechecked 2026-12-28 (UTC) for 0.7.1. The Slack bridge checks workspace identity before consent and the event log still checks the writer identity. The command vocabulary is unchanged.

Rechecked 2026-12-27 (UTC) against the Beta 7 security audit remediation in `crates/slack` (`catalog.rs` fails closed when authenticated `team_id` is absent or external on Slack Connect and supports Enterprise Grid `user.team_id`/`authorizations`; `dispatch.rs` gates signal consent on named `permission_actor` and offloads sync folds via `spawn_blocking`; `bridge.rs` bounds concurrent slow tasks and fixes multi-repo backlog links; `outbound_engine.rs` preserves cursors on load errors; `format.rs`/`commands.rs`/`threads.rs` harden escaping, clipping, and atomic writes). The statements in this note still hold.

Rechecked 2026-12-26 (UTC) against the security audit fixes in this release: macOS gates lose Keychain, Mach registration, IOKit and default pseudo-terminal access (`gatePty` or a `pty-script` contract grants it), every profile denies the clipboard, `runs/pty-transcripts` is session-denied, planning prompts fence repository knowledge and lessons, `workspace.provider` is operator-only, the Slack bridge no longer falls back to a sole healthy repository, and event log appends check the lock holder's token. The statements in this note still hold.

Rechecked 2026-12-24 (UTC) against `format.rs`, `bridge.rs`, `dispatch.rs`,
`commands.rs` and `crates/engine/src/ticket.rs`. Ticket titles on the Home
tab, routing errors, planning errors and rejected slugs are escaped before
they reach Slack. Permission cards disable emoji conversion on their plain
text. Ticket writes refuse a linked `.kranz` or `tickets` directory, and a
failed draft leaves a claimed queue entry alone. The command surface is
unchanged.

Rechecked 2026-12-14 (UTC) against `format.rs`, `outbound.rs` and `bridge.rs`.
The `plan.approved` notification records a committed plan. A parked ticket
draft still needs review on its ticket or dashboard. Live pending-plan
reviews retain their identity-bound buttons. Grants and declared authority
use literal text with emoji conversion disabled. Ambiguous or incomplete
targets cannot be approved on these cards. A backend change cannot discard
existing session limits silently.

Rechecked 2026-12-13 (UTC). The CLI bridge now awaits the shared
host's bounded workers for parked plan identity, release and ticket
approval. The current plan must still match the reviewed identity before
approval, and the bridge retains its existing consent checks.

Rechecked 2026-12-12 (UTC) against `bridge.rs`, `dispatch.rs` and the
hosted draft path. Slack reads check for log rollback, and a failed
consent write stops a signal draft before the bridge calls the host.

Rechecked 2026-12-06 (UTC) against the rolled-back log refusal in `crates/server/src/host.rs`: the merge route now reads the mission's events through `read_events_checked`, so it refuses a log that is behind its recorded high-water mark. No Slack command, routing rule or reply changed.

Rechecked 2026-12-04 (UTC) against the serve hardening change in `crates/server/src/host.rs`: the draft route now finds the ticket file by listing the tickets directory instead of building a path from the request slug, a ticket draft request now takes a single-start claim so two simultaneous requests start one draft, the signal-consent actor is assigned by the server, and the ticket mutation routes do their file and git work on the blocking pool. `MissionHost::approve_ticket` keeps its synchronous form. No Slack command, routing rule or reply changed.

Rechecked 2026-11-23 (UTC) against the configurable contract-command
timeout: `bridge.rs`'s touch is one existing `Assertion` test literal
gaining `timeout_secs: None`, and `planning.rs` only adds the
`timeoutSecs` plan-schema field, its validation and the no-change-on-
revision rule for it (all plan-approval behaviour, not Slack). No command,
route, card or authorization changed.

Rechecked 2026-11-19 (UTC) against the milestone-scoped assertions change:
`bridge.rs`'s touch is one existing `Assertion` literal gaining
`milestone: None`, and `planning.rs` only adds the revised-plan milestone
check and the no-change-on-revision rule for that field (both plan-approval
behaviour, not Slack). No command, route, card or authorization changed.

Rechecked 2026-11-17 (UTC) against the temp-directory cleanup: in `crates/server/src/host.rs` the `ask` session's scratch home is removed when the session ends, and the abandon and delete routes now also remove the mission's worktrees that hold only committed files, through `mission_catalog`. Commands, routing and authorization are unchanged.

Rechecked 2026-11-16 (UTC) against the test temp-directory cleanup: only the test modules of `catalog.rs`, `bridge.rs` and `host.rs` changed, so that their temp directories are removed when the test or the test process ends. Commands, routing and authorization are unchanged.

Rechecked 2026-11-14 (UTC) against the grant decision binding fixes: a grant card's Approve and Deny buttons carry the sequence number and kind of the request the card was posted for. A click for a replaced request, or on a card posted before this change, is refused as superseded and queues nothing. Action ids, identity capture and the allowlist are unchanged.

Rechecked 2026-11-11 (UTC) against the write-path notices: every plan and revision card now carries an authority section, which for a plan with no `touchSet` says the plan does not limit which files the mission may change. Buttons and routing are unchanged.

Rechecked 2026-11-11 (UTC) against the lock split in the host merge call: a Slack Merge is refused as busy when another merge is live or a checkout-mode mission is running, and no longer when a worktree mission is running. Commands and cards are unchanged.

Rechecked 2026-11-11 (UTC) against the second audit round: the plan-ready card offers no approve buttons for a mission already queued or started, and a card Slack rejects as content is replaced by a plain notice (the event is skipped if that is rejected too). Routing and the allowlist gate are unchanged.

Rechecked 2026-11-11 (UTC) against the consent-display fixes: the grant card withholds Approve for a long, padded or hidden-character target and escapes hidden characters in what it shows. Grant routing, the allowlist gate and the button value format are unchanged.

Rechecked 2026-11-11 (UTC) against the ticket-queue binding: the todo Queue button carries the drafted mission its row showed, and the host's ticket approve call takes that mission and refuses a ticket re-drafted since. The typed `queue` and `approve <slug>` commands name no mission and behave as before.

Rechecked 2026-11-11 (UTC) against the base-policy merge check: the host merge call takes an optional accepted policy digest, and the Slack bridge passes none, so a merge refused because the base's gate suite or secret allowlist changed shows the refusal in Slack and is accepted from the dashboard or the REST route. Routing, cards and binding checks are unchanged.

Rechecked 2026-11-10 (UTC) against the plan-consent and branch-resolution fixes: plan and revision cards show the command grants and write paths an approval carries, and withhold approve buttons when the list does not fit. Commands and authorization are unchanged.

Rechecked 2026-11-02 (UTC) against the signal intake pipeline: `SignalProposalReady` cards post an `allowUsers`-gated **Draft** button (`kranz_draft_ticket`) that records explicit operator consent on `signal-proposal: unconsented` tickets through `MissionHost::draft_async_with_consent` before starting a draft.

Rechecked 2027-01-01 (UTC) against the signal consent card: the proposal card now names the signal's source and title and carries one **Consent and draft** button (`kranz_consent_signal`, value `<slug> <signal-id>`). `/kranz draft <slug>` and the older **Draft** button no longer record consent on an unconsented proposal; they answer with the same card. The click is gated like `draft`, needs a named Slack user, and is refused when the ticket no longer carries the signal the card named (`consent_signal_from_card` in `crates/slack/src/dispatch.rs`).

Rechecked 2026-10-18 (UTC) against the security and correctness hardening sweep: plain-text button labels use control-character escaping, slug lengths are bounded, and ask sessions run with read/write tools disabled. Command routing and allowlists are unchanged.

Rechecked 2026-09-26: permission cards render control characters visibly and omit Allow for ambiguous requests. Existing authenticated routing and exact binding checks remain in force.

# Slack /kranz command surface

The single Slack bridge speaks Socket Mode for every repository in the host
catalog. Every inbound interaction arrives as a JSON *envelope* which the
bridge must ack within Slack's 3 s budget. `crate::catalog` first resolves an
explicit `repo:<id>` selector, modal/thread affinity, channel mapping, or the
only/default healthy repository and fails closed on ambiguity. Routing is then
split from side effects: `crate::inbound` is a **pure decision layer** (no I/O,
no clock) that maps the resolved envelope to an [`Action`], and
`crate::bridge` applies it.

## Routing

`inbound::route(envelope, lookup)` dispatches on the envelope `type`:
- `interactive` → `route_interactive` (button clicks / modal `view_submission`)
- `events_api` → `route_event` (thread replies, `app_home_opened`)
- `slash_commands` → `route_slash` (the `/kranz` subcommand router)
- anything else (`hello`, `disconnect`, unknown) → `Action::Ignore`

It returns `Routed { action, envelope_id }` so the caller can ack even an
`Ignore`. Thread→mission resolution goes through the `ThreadLookup` trait (a
closure in tests, `SharedThreads` in production) — that is the only external
input, keeping routing pure and unit-testable against captured fixtures.

`route_slash` requires `command == "/kranz"`, then peels subcommands with
`strip_ci_prefix` (case-insensitive, word-boundary aware, so `ticketing` ≠
`ticket`). Ambiguous prefixes are checked in a deliberate order: `ticket
list`/`show`/`new` are matched *before* the bare `ticket <title>` fallback, so a
ticket literally titled "list" is the one surprising edge case. Any unrecognized
or incomplete subcommand falls through to `Action::Help` — a typo lands on the
command list, never a silent surprise. `clean_id` strips backticks/quotes/angle
brackets that a Slack copy-paste smuggles around id tokens (goals are never
cleaned).

## Auth model: ungated reads, gated spend/mutation

The gate is `SlackConfig::is_authorized(user_id)` in
[config.rs](../../../crates/slack/src/config.rs) — deliberately kept out of the
router so routing stays pure and config-free. Policy: an **empty** `allowUsers`
list FAILS CLOSED for privileged actions (nobody authorized, including an
absent `user_id`) unless the operator deliberately opens spend with
`slack.allowAllUsers: true`; a **non-empty** list authorizes
only its members, and a blank/absent `user_id` is denied whenever a list is set
(a spoofed-empty user can't slip past). Config key is `slack.allowUsers` in
`~/.kranz/config.json` (camelCase in the file; `allow_users` in Rust).

Read-only slash actions don't even carry a `user_id` (structurally ungated). The
one read-only action that *does* carry a `user_id` is `app_home_opened`
(`Action::AppHome`), and it carries one only to target *which* user's home tab to
publish — it is still ungated (its dispatch arm makes no `is_authorized` check).

Reads stay open to every workspace member by default. An operator who wants
them gated sets `slack.restrictReads: true`: the bridge loop then refuses any
routed action, read-only ones included, whose envelope names no user the
allowlist authorizes (`read_gate_refuses` in
[bridge.rs](../../../crates/slack/src/bridge.rs), `SlackConfig::may_read`).
The refusal is the standard not-authorized reply. The switch reuses the spend
list, so an empty `allowUsers` without `allowAllUsers` refuses every read.
Spend/mutation actions carry the invoking `user_id`, and their dispatch path —
the `dispatch_action` arm itself or a gate helper it calls (`approve_flow`,
`steer`, `revision_control`, `gate_draft_command`, `run_approve_ticket_command`,
…) — checks `is_authorized` first, replying `not_authorized_blocks_for(cfg)` (a
fixed `:no_entry:` ephemeral; the fail-closed-empty variant says how an admin
opens spend deliberately) on refusal before touching the host.

**Ungated (read-only):** `status [<id>]`, `todo`, `roadmap`, `outcomes`, `ticket list`,
`ticket show <slug>`, `work`
(report-only — never drains on the socket loop), `help`, and `app_home_opened`.

**Gated:** `new <goal>` / bare `new` modal, `plan <id>`, `approve <id>`,
`queue <slug>`, `draft <slug>`, `ask <question>` (spends tokens), `merge
<slug|id>`, `work run`, `config …` / bare `config` modal, `pause`/`resume
[<id>]`, `revise <id> <instr>`, `revision approve|reject <id> <rev>`,
`ticket <title>` (scaffold writes backlog state), and
`ticket new <slug> <title…>` (the modal-open is gated). Buttons carry the same
gate: **Approve & queue** (`kranz_approve`), **Approve & start** (`kranz_start`),
**Merge** (`kranz_merge`), the todo **Queue** button (`kranz_queue_ticket`),
the signal-proposal **Draft** button (`kranz_draft_ticket`),
**Approve/Reject revision**, and **Approve/Deny grant** (`kranz_approve_grant` /
`kranz_deny_grant`, on the parked capability-grant card) all capture `user.id` +
`response_url` so the bridge refuses an unlisted clicker exactly like the slash
twin. The grant card offers **Approve** only for a target it can show at a
glance: at most 500 characters, no run of 8 or more blank characters, and no
hidden or control characters (shown as `\u` escapes). Otherwise it keeps
**Deny** and points at the dashboard; a target too long for a Slack button
value gets no buttons. The todo **Queue** button's value is `<slug>:<mission-id>`, the drafted
mission its row showed; the host refuses the click when the ticket has been
re-drafted and records a different mission. The typed `queue <slug>` reviewed
no card and names no mission. A thread reply
(`Action::Guidance`) is gated too: a planning-mission reply runs a hosted
planning turn, and steering a running mission is gated as spend-adjacent.

For an unconsented signal proposal, an authorized draft action records the
Slack actor's consent first. A failed write returns an ephemeral error and
stops before hosted drafting. The host verifies the ledger receipt and
reserves the ticket before the planner runs. Status, Home and mission
projections read checked event logs so a truncated history cannot silently
replace current state.

## Action enum · dispatch_action · apply_action

`route` yields an [`Action`] variant (see the enum in
[inbound.rs](../../../crates/slack/src/inbound.rs)). The bridge has two appliers:
- `dispatch_action` — the async router. It handles everything that replies over
  a slash `response_url` / opens a modal / calls the host (status, help,
  new-mission, plan, approve, config, pause/resume, ask, merge, …), including
  every `is_authorized` check and every host call.
- `apply_action` — the **sync, pure-local-write** path. Only `Approve`,
  `Guidance`, and `NewTicket` do work there; every other variant is an explicit
  no-op. `dispatch_action`'s catch-all arm delegates ticket scaffolding to it.

In production the connection pump acks the envelope **first**, dedups by
envelope id (`SeenEnvelopes`, so a Slack redelivery can't double-approve), then
runs `is_slow_action` variants (claude-spawning or engine-touching) on a spawned
task so the read loop keeps answering pings; pure-local actions run inline. This
read loop lives in `pump_connection` — extracted out of `connect_once` (which
drives it in production) so tests can drive it over an in-memory stream.

## mrkdwn escaping for untrusted input

`format::escape_mrkdwn` escapes `&`, `<`, `>` (ampersand first, so output isn't
double-escaped) so Slack renders user text literally instead of parsing
`<!channel>`, `<@Uxxx>`, or `<url|label>` link/mention markup. It is **not
idempotent**: escape once, at the interpolation, then `clip`.

What is escaped, precisely (mrkdwn `section`/`context` text only):

- Revision instructions, todo/roadmap content, running-mission and unmerged
  rows in `/kranz status`, and the `instanceName` label.
- Since the 2026-09-01 adversarial audit: the needs-context questions, the
  blocked milestone id and reason, the completion card (summary, diff stat,
  PR handoff, branch and mission id), the new-mission ack (goal and opening
  reply), the planning reply, the `/kranz status <id>` body, and merge-gate
  output.
- Since that audit's follow-up review: the plan-review card's **considered
  alternatives** (`chosen`, and each rejected `approach`/`trade_off`), on the
  same card that carries the two real gated approve buttons (M-11); the
  `/kranz ticket list` rows (`slug`, `state`, `title`, `blocked_by`) and the
  `/kranz ticket show` mrkdwn body (`state`, `blocked_by`, `goal`, the
  orchestrator's needs-context questions, the planner's wrong-plan reason)
  (M-12); and every value interpolated into a `bridge::error_blocks` message
  from `dispatch.rs` and `approve_flow.rs` (host/engine error strings,
  mission ids, ticket slugs, branch names and plan identities), through the
  single-value funnel `bridge::esc`.

`bridge::error_blocks` itself is a LITERAL-TEXT funnel and never escapes:
callers frame their own backticks, `*bold*` and `>` quotes, so the escaping
belongs at the interpolation, which is what `bridge::esc` is for.

**plain_text fields (headers) must NOT be escaped**: they render verbatim and
the entities would show literally. That is why `/kranz ticket show`'s header
(slug then title) is deliberately unescaped while its body is escaped.

Approve buttons carry `<mission-id>:<plan-identity>` (the full sha256 of the
plan's canonical JSON, including optional baseline/candidate expectations, shared with dashboard previews through
`planning::plan_identity`). `approve_flow` commits through
`PlanningHost::approve_pending_if_as`, which compares the clicked card's identity
against the parked plan and commits while holding the engine and pending-plan
locks. Failed approval leaves the original plan parked without a later restore
that could overwrite a replacement.
The check and the commit are not separable, so a concurrent `/kranz plan` or
web-UI approve cannot slip a different plan in between (M-13). A mismatch is
refused naming both plans; a card that carries no identity at all (one posted
before the buttons were plan-bound) is refused the same way whenever a plan is
parked; and a card that named a plan which is no longer parked is refused
rather than falling through to starting the mission. The check runs on button
clicks only: the `/kranz approve` slash twin reviews no card, so it claims no
plan and takes the unbound approve.

Field lengths are capped by `clip`/`clip_to` (`MAX_FIELD` 2500, `MAX_HEADER`
150) to stay under Block Kit's per-text limits.

Everything in `format.rs` is a pure `data -> serde_json::Value` transform; the
button `action_id` constants (`APPROVE_ACTION_ID`, …) and modal `callback_id`s
are the shared contract that `route_interactive` keys on.

## Dogfood 2026-07-12 — live M2.9 Slack validation

This mission (m-6a20dc) was driven end-to-end through the Slack surface as its
own live validation of the M2.9 gate. The operator ran `kranz serve --slack`
once to bring the bridge up, then completed the rest of the loop entirely from
Slack: `/kranz draft <slug>` to draft, the **Approve & queue** button to
approve and queue, `/kranz work run` to execute, and the **Merge** button to
merge. The interactive deep-link buttons resolved via `slack.dashboardUrl`
(configured to http://127.0.0.1:4560/ for this run). No other CLI commands
were used — the CLI's role was limited to starting the bridge process.

## ACP one-call permission cards

`PermissionReady` shows the mission, run, workspace, deadline and complete action.
The card offers **Allow once** only when the action and workspace fit the card
and policy permits it; otherwise it points to the dashboard and retains deny.
Permission buttons carry the exact mission/request/binding digest. The bridge
requires a nonempty verified user ID even under `allowAllUsers`, checks the
existing allowlist, and enqueues a signed `ResolvePermission` command with that
Slack identity. A queued answer is distinct from durable resolution and delivery.
No response URL or display label can invent the actor.
See [setup and usage](../../acp-live-permissions.md).
