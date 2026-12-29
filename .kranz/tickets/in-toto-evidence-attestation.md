---
state: done
state-note: Implemented unsigned Statements in bundle format 2 for 0.8.0. Five focused tests, all four workspace gates and repeatable SHA-1 and SHA-256 Git exports passed.
title: In-toto attestation export for the mission evidence bundle
priority: 2
schedule: once
---

## D-X3 decision, 2026-12-29 (UTC)

The operator chose the [two-class design](../../docs/scoping/operator-key-two-class-design.md).
Keep this Statement unsigned in 0.8.0. The deferred
[tool-key ticket](tool-key-evidence-signing.md) covers DSSE signing of
mechanical output. Operator acknowledgements remain separate. The software
interoperability checks and their limits are recorded in the design.

## Goal

Add a deterministic, unsigned in-toto Statement to the evidence bundle so that
a mission's commits are bound, in a standard format, to the record of how
they were planned, approved, checked and merged. The Statement is a
projection of the existing bundle and sealed event log. It adds no evidence
store and no new claim. Signing is a separate follow-up, decided below.

## Context

`kranz evidence-bundle <id>` (`crates/engine/src/evidence_bundle.rs`) already
writes a portable directory: `manifest.json` with a sha256 per entry,
`chain.json`, `escalations.json`, `cost.json`, the scrubbed `events.jsonl` and
`artefacts/`. The format is kranz's own, so an outside reader needs kranz
knowledge to use it. The in-toto attestation framework is the format that
artifact-provenance tools already consume:

- Statement v1 requires `_type` (`https://in-toto.io/Statement/v1`),
  `subject` (each entry with a `digest`) and `predicateType`. `predicate` is
  optional in the spec and required here.
- `gitCommit` and `gitTree` are defined digest keys.
- A custom predicate needs no registration. The predicate type URI carries
  the major version, and a `0.x` version counts as major.
- DSSE is the signing envelope, with payload type
  `application/vnd.in-toto+json`. The in-toto envelope specification requires
  signatures. An unsigned Statement is valid JSON that standard verifiers
  such as cosign and Kyverno will not accept.

The worker must check field names and digest keys against the published
in-toto and DSSE specifications before writing code. The list above is a
summary, not the contract.

What the source already provides, checked 2026-12-27:

- `event_log.rs` seals every line with a chain hash `h` over the previous
  line's `h` and a MAC `m` under the repository authority key, with an
  out-of-repo seal floor and high-water mark (`paths.rs`). The final line's
  `h` is therefore a commitment to the whole log and can be cited directly.
- The authority key is an HMAC-SHA256 secret (`control.rs`,
  `paths::load_authority_key`). The same key seals the log and authenticates
  control commands, including approvals. A third party cannot verify an HMAC
  without holding a key that can also forge one, so this key cannot sign an
  attestation meant for outside readers.
- The workspace has `sha2` and no asymmetric signature crate. No code calls
  `ssh-keygen` or uses a hardware key.
- There is no standalone command that verifies a bundle offline. Log
  verification is internal (`event_log::read_events_checked`).
- No vetted in-toto predicate models human plan approval or consent, so a
  kranz predicate is needed.

Technical prior art, as interoperability reference only: the "Agentic process
evidence" preprint (arXiv 2610.40071) defines an in-toto predicate for agent
sessions with providers, session logs by digest, tools, owner, reviewers and
result. It has no plan, approval event, gate result or merge field. Reuse a
field name where the meaning matches exactly. Do not depend on that predicate
type. The in-toto Test Result and Verification Summary predicates fit gate
results and verdicts and are candidates for later compatibility exports.

Constraints that shape the design:

- Bundle assembly is deterministic: same log, same bytes. The Statement must
  keep that property, so it carries no export-time clock value or host path.
- Everything in the bundle has crossed redact-at-write or the bundle's own
  artefact scrub. The Statement must derive from those same bytes.
- AGENTS.md asks for the standard library and existing utilities before any
  new dependency. This ticket adds none.

## D-X operator decision: how the Statement gets signed later

This ticket ships the unsigned Statement whatever the answer. The decision
sets the follow-up ticket and must be flagged before that ticket is drafted.

- **D-X1, detached SSH signature.** `ssh-keygen -Y sign` over the Statement
  under a kranz namespace. No new dependency, works with a hardware
  `ed25519-sk` key that requires touch. It is not a DSSE signature, so
  third-party attestation verifiers will not accept it. Needs the OpenSSH
  binary admitted as a non-agent child and a verifier that checks the
  presence flags on each signature itself.
- **D-X2, DSSE envelope signed in process.** Adds an Ed25519 signature
  dependency and a software key under the operator's `~/.kranz`, unreadable
  in every sandbox profile. Standard verifiers can consume it. A FIDO `sk`
  key cannot produce this signature and cannot sign unattended.
- **D-X3, two key classes (recommended by the ticket author).** A hardware
  operator key signs the acts that are human by definition, by D-X1. A
  software tool key signs mechanical output such as this Statement, by D-X2.
  The record states which class signed. This is wider than attestation: it
  also separates approval authority from the log-sealing key, and is scoped
  in ticket `operator-key-two-class-design`.

Untested and to be settled in the follow-up: whether cosign verifies a
hand-built, key-signed DSSE envelope whose subject is a `gitCommit` digest.

## Scope

- Define the predicate type URI at `/v0.1` and a versioned predicate schema.
  Document it in a new `docs/attestation.md`, linked from `docs/README.md`,
  including a plain statement that the unsigned file proves nothing about
  its origin by itself.
- Subjects:
  - the mission branch head as `gitCommit`, and its tree as `gitTree`;
  - the merge commit as `gitCommit`, when the mission has been merged;
  - the bundle's `manifest.json` as a `sha256` digest, so that tools that
    accept only sha256 subjects can still bind to the bundle.
  A mission with no resolvable commit yields no Statement and a named
  reason, never a Statement with an empty subject list.
- Predicate content, all folded from the sealed log and the manifest:
  - mission id, pinned base SHA, plan digest;
  - the log commitment: the final line's chain hash `h`, the event count,
    and whether the log verified as sealed, chain-only or legacy;
  - plan approval and every grant, waiver and escalation decision, each with
    the recorded actor class and event sequence number;
  - per-role backend, model and session identifiers as already recorded;
  - contract command results and both validator verdicts per milestone;
  - merge gate results, when merged;
  - the sha256 of every bundle entry, copied from `manifest.json`;
  - entries the manifest marks `unresolved`, kept visible as unresolved.
- Every result item states who produced it: run by the engine, judged by a
  validator, or reported by a worker. The exporter takes this from the event
  type that carries the item and never upgrades a worker report.
- A field the log does not record is written as an explicit unavailable
  value. The exporter never infers an approver, a model or a pass.
- Write the Statement as part of `kranz evidence-bundle`, as one more bundle
  file named in the summary. `manifest.json` must not list the Statement,
  because the Statement digests the manifest.
- Use the bundle's existing writer or `trace_export::write_export_output`, so
  the no-follow, symlink-refusal and rename discipline is kept.
- Serialize with sorted keys and fixed formatting, so the same log yields
  byte-identical output on every platform.

## Out of scope

Any signature or key handling, a standalone offline verify command, Sigstore
or transparency-log upload, RFC 3161 timestamps, SLSA level claims,
compatibility exports to other predicate types, any new event or field in
`events.rs` or `types.rs`, and any change to what the bundle collects.

## Acceptance hints

- A fixed mission fixture exports a Statement that parses as in-toto
  Statement v1, with `gitCommit` and `gitTree` subjects equal to the
  fixture's mission head, a `gitCommit` subject for its merge commit, and a
  `sha256` subject equal to the digest of `manifest.json` on disk.
- Every digest in the predicate equals the sha256 of the matching bundle
  file. Changing one byte of `events.jsonl` in the fixture changes the log
  commitment and the Statement.
- The log commitment equals the `h` of the last line of the exported
  `events.jsonl`. A legacy unchained fixture reports itself as legacy and
  does not invent a hash.
- Two exports of the same log produce byte-identical Statements.
- A log with `secret.redacted` events yields a Statement containing
  fingerprints only.
- A fixture holding one engine-run result and one worker-reported result
  shows two different producer values.
- A mission with an unresolved artefact shows it as unresolved. A mission
  with no commits produces no Statement and exits with the documented reason.
- An old-log fixture exports with explicit unavailable fields and no panic.
- Test gate, in the capture-and-check form from AGENTS.md rule 5:
  `out=$(cargo test --workspace in_toto_statement 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`.
  No existing test name contains `in_toto` (checked 2026-12-27). Recheck
  before shipping the contract. Do not use `attestation` as the filter:
  `standards_attestation` tests already match it.
- All four workspace gates pass.
