---
state: done
state-note: Recorded the initial approval route and actor in 0.8.0. Seven focused tests and all four workspace gates passed. Authorization is unchanged.
title: Record the source and actor of each plan approval
priority: 2
schedule: once
blocked-by: [delegated-plan-consent]
---

## Goal

Implement [D-X1](../../docs/scoping/delegated-plan-consent.md), selected by
the operator on 2026-12-29 (UTC). Distinguish a direct approval from an
automatic one wherever a reader checks the mission. Keep authorization,
start, queue and merge decisions separate.

## contractChangeRequest CCR-plan-approval-source

Add `approval: Option<PlanApproval>` to `EventKind::PlanApproved` in
`crates/engine/src/events.rs` with `#[serde(default, skip_serializing_if = "Option::is_none")]`.
Record the closed source enum and the authenticated `live_permission::Actor`
inside it. Retain the event type, plan, pinned base SHA and existing hash and
seal formats. Old logs with no approval metadata must read and serialize
without inserting a new key. Do not infer a missing principal.

The caller that already owns the decision supplies the source. Neither plan
JSON, a worker, project config nor ticket text may set it. Reject
`Actor::Policy` as before. A local capability is sufficient to name its
class, never a named operator. Only authenticated Slack interactions supply
a Slack identity.

## Acceptance

- Distinguish the planning CLI/TUI, direct and pending-plan API approvals,
  Slack slash commands and cards, `exec`, a parked draft, draft-and-enqueue,
  authenticated GitHub auto-queue and the direct library path. Preserve the
  existing identity check on a parked plan, including stale card refusal.
  Cover the draft retry path. A GitHub draft without queue authorization
  must stay parked. Queueing an existing draft must not relabel it.
- Read a fixed old-log fixture with the checked event reader. Verify its
  original bytes and chain, the missing source on replay and honest unknowns
  in reports. Cover round trips of new approvals and a later plan revision.
- Show the initial approval source and actor class in provenance, review
  packet and evidence bundle, bound to the approval sequence. Keep derived
  summaries free of Slack account ids and credentials. Do not label a
  capability as proof that a human attended.
- Report plan counts by source in `kranz outcomes`. Verify that automatic
  approvals contribute no grant latency, rubber-stamp flag or human review
  time. Preserve an actual grant decision on the same mission.
- Add no standing consent, automatic merge, new policy authority or signing.

## Verification

The filter was absent from the Rust workspace before implementation.
Run the focused checks and all four workspace gates in AGENTS.md.

```sh
out=$(cargo test --workspace plan_approval_source 2>&1)
rc=$?
printf '%s\n' "$out"
[ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'
```
