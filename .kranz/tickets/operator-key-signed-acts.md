---
title: Enforce signed operator decisions above a protected floor
priority: 2
schedule: once
blocked-by: [operator-key-enrolment, approval-source-provenance]
---

## Goal

Implement the operator act inventory and one-use protocol in
[D-X3](../../docs/scoping/operator-key-two-class-design.md) after v0.8.0.
Activate a protected signature floor per enrolled repository and open
mission. Retain the HMAC under every policy. Automated plan approval and
standing consent are outside scope.

## contractChangeRequest CCR-operator-act-signature

Review an optional signature field beside the existing actor on decision
records and corresponding control payloads. Keep `Actor` variants intact.
New fields in `events.rs` and `types.rs` must use `#[serde(default)]` and
omit missing values on write. Replay pre-floor logs, configs and controls
byte for byte. Prove original MACs and chain hashes still verify. Never
infer signatures for old events.

## Acceptance

- Under the writer lock recheck object, policy, namespace, actor, key
  class, flags, prior hash, expiry and single-use challenge. Keep the
  existing filename-bound control MAC. Cover stale, concurrent and late
  controls, interruptions between reservation, append and effect, and
  rollback or loss of the floor. Reject unsigned and tool-signed acts.
- Require the inventory across CLI, server, ticket, Slack, ACP and hook
  paths. Remote clients request local countersignature. Headless calls
  stop before unauthorized effects. Distinguish draft commitment from
  approval, keep pending requests bounded and fail closed on expiry.
  Preserve one-call binding and show countersigner and request source
  separately in outcomes.
- Freeze the pre-merge log and manifest at the tested commit. One touch
  binds those bytes. Recheck before advancing the base. Report the actual
  merge result separately. Cover base movement and an incomplete snapshot.
- Qualify signer isolation, `env_clear`, protected device and key access,
  explicit no-hardware failure and physical UP/UV receipts on each
  supported platform. A software profile cannot satisfy hardware policy.
  Require the dependency and license checks from the design.

## Regression gate

Use a new test name with the unique prefix below. Check the name again
before writing tests. Run all four workspace gates from AGENTS.md as well.

```sh
out=$(cargo test --workspace opkey_act_floor_contract 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'
```
