---
title: Sign checked evidence and log checkpoints under a dedicated tool key
priority: 2
schedule: once
blocked-by: [operator-key-enrolment, in-toto-evidence-attestation]
---

## Goal

After v0.8.0 sign the deterministic in-toto Statement produced by
`crates/engine/src/evidence_bundle.rs` using the mechanical key from
[D-X3](../../docs/scoping/operator-key-two-class-design.md). Produce a
DSSE envelope and a Sigstore-compatible wrapper locally. Keep the
unsigned export available. No uploads, public logs, consent authority or
automatic operator actions.

## contractChangeRequest CCR-tool-evidence-envelope

Review versioned sidecars binding the Statement, tool fingerprint, scope
and checkpoint to the exact log and manifest. Keep all signature files
outside the digested manifest. Leave existing event and config wire formats
unchanged. Any required field in `events.rs` or `types.rs` needs explicit
contract review, `#[serde(default)]`, omission when absent and byte-identical
legacy replay fixtures.

## Acceptance

- Limit signing to reconstructed, checked Statements and typed checkpoints.
  Use a per-repository, per-generation software key in an isolated signer.
  Prove refusal of arbitrary input, human acts, wrong classes, revoked keys,
  stale evidence, missing custody and cross-repository substitution.
- Preserve exact Statement bytes. Use DSSE pre-authentication encoding and
  the authenticated in-toto JSON payload type. Keep key IDs as hints.
  Check bindability to both the Git object and SHA-256 manifest with the
  pinned offline Cosign fixture in the design. Reject changed subjects,
  key or payload, and preserve unresolved artefacts.
- Bind final checkpoints to the exact export, sequence and hash. Include
  pre-merge snapshot references where applicable. Never sign unavailable
  evidence as verified. Preserve no-follow writes, redaction, historical
  MACs, high-water marks, key isolation and dependency policy.

## Regression gate

Use a new test name with the unique prefix below. Check the name again
before writing tests. Run all four workspace gates from AGENTS.md as well.

```sh
out=$(cargo test --workspace opkey_dsse_contract 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'
```
