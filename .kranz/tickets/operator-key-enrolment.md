---
title: Enrol and rotate operator and tool public keys per repository
priority: 3
schedule: once
blocked-by: [operator-key-two-class-design]
---

## Goal

Implement the trust store from [D-X3](../../docs/scoping/operator-key-two-class-design.md)
after v0.8.0. Support explicit local enrolment of a personal operator key
with a separately pinned policy per repository. Keep private keys and
authority records outside the checkout. This ticket prepares enrolment
records. Activation waits for enforcement in
[the signed acts ticket](operator-key-signed-acts.md).

## contractChangeRequest CCR-operator-key-enrolment

Review recording the active policy generation, public key fingerprints,
assurance classes and effective sequences on the existing mission records.
Any additions in `crates/engine/src/events.rs` and `types.rs` require
`#[serde(default)]` with absent values omitted on write. Keep the authority
HMAC, existing floors and control marks in `paths.rs`. Preserve historical
log, control and config bytes and verify their hashes against fixtures.

## Acceptance

- Require an independently checked fingerprint and proof of possession.
  Record allowed purposes, class and UP/UV requirements. Reserve hardware
  claims for verified provisioning. Reject reuse across classes and
  enrolment via project config, worker input, Slack or HTTP.
- Store registration, generations, recovery roots and public key history
  under isolated custody. Exercise no-follow access, owner checks, atomic
  updates, rollback, cross-repository access, interrupted updates and
  missing or malformed state. Fail closed on uncertain ownership.
- Exercise successor rotation, independently authorized recovery,
  revocation and policy loss with open missions. Preserve old signatures
  under historical policy. Flag unknown continuity rather than trusting
  keys supplied by an export. Never put a secret or handle in the log.
- Qualify denied reads, writes, devices and socket access from agent,
  validator and gate fixtures. Reject unsafe uncontained same-user modes.
  Audit any dependencies on every target in `deny.toml`.

## Regression gate

Use a new test name with the unique prefix below. Check the name again
before writing tests. Run all four workspace gates from AGENTS.md as well.

```sh
out=$(cargo test --workspace opkey_enrolment_contract 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'
```
