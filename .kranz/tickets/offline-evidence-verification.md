---
title: Verify exported approval and tool signatures offline against public policy
priority: 2
schedule: once
blocked-by: [operator-key-signed-acts, tool-key-evidence-signing]
---

## Goal

Provide a standalone, public-key-only offline bundle verifier after
v0.8.0 following [D-X3](../../docs/scoping/operator-key-two-class-design.md).
Accept independent policy pins, historical keys and revocations, expected
subjects and an optional trusted final checkpoint. Do not contact a network,
open a secret store, initialize a mission or execute bundle content.

## contractChangeRequest CCR-offline-evidence-verdict

Review a versioned machine report and stable failure exits. Add no event,
authority or config state. A later need to extend `events.rs` or `types.rs`
requires separate review, `#[serde(default)]`, omission when absent and
exact replay of legacy fixtures.

## Acceptance

- Bound input size and paths, refuse symlinks and ambiguous encodings.
  Verify the manifest and files, exact Statement and envelope bytes,
  subject digests, log order and anchored checkpoints. Reconstruct each
  act and its signing context, including pre-merge snapshots. Check pinned
  policy, purpose, namespace, application, class, UP/UV, scope and sequence.
- Distinguish tool, software operator and hardware operator verdicts.
  Report unknown roots, revocation, disputed intervals, incomplete evidence,
  unsigned history, unsupported versions and invalid proofs separately.
  Never claim to check HMACs with public keys. Without an independent tip
  mark freshness unknown. Return success only for the requested policy.
- Cover valid, unsigned and old-log fixtures alongside changed subject,
  wrong namespace, missing presence flag, substituted bundle key, truncation,
  post-revocation use, missing snapshot and cross-repository negatives.
  Test with no hardware, no network and no private material.

## Regression gate

Use a new test name with the unique prefix below. Check the name again
before writing tests. Run all four workspace gates from AGENTS.md as well.

```sh
out=$(cargo test --workspace opkey_bundle_check_contract 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'
```
