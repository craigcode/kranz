# Mission evidence Statement

Run `kranz evidence-bundle <mission-id> --out <new-directory>` in the
mission repository. Open `summary.md` for the human report. If the mission
commit and its tree resolve locally, `statement.json` binds them to the
bundle's `manifest.json`.

**This file is unsigned. It proves nothing about its origin by itself.**
Anyone who can replace this directory can replace all its digests. An
external reviewer needs an independently trusted record to authenticate
these claims. Never give a reviewer the repository authority key.

## Format

The producer writes an [in-toto Statement v1](https://github.com/in-toto/attestation/blob/main/spec/v1/statement.md)
with a custom predicate. The predicate type identifier is
`https://github.com/craigcode/kranz/attestation/mission/v0.1`. Compare that
identifier literally. The [versioned JSON Schema](../crates/engine/schemas/mission-statement.v0.1.schema.json)
describes the emitted document, including the predicate under `$defs.predicate`.
Consumers should ignore unknown extension fields and require positive
evidence for each decision. A change of `0.x` identifies a new major
contract under the [in-toto versioning rules](https://github.com/in-toto/attestation/blob/main/spec/v1/README.md#parsing-rules).

Bundle format 2 adds this file outside the manifest. Listing it in the
manifest would make the two digests depend on each other. Readers that
accept bundle format 1 can keep parsing the same entry fields. For version
2, allow `statement.json` as the sole optional file outside the index.
The external gate input manifest continues to use its own v1 schema.

The export creates no key, contacts no service and adds no signature or
[DSSE envelope](https://github.com/in-toto/attestation/blob/main/spec/v1/envelope.md).
A verifier that requires a signature must reject this file as evidence
of authorship.

## Subjects

Each subject has its own name and [digest](https://github.com/in-toto/attestation/blob/main/spec/v1/digest_set.md).
Git IDs are full lowercase hex object IDs, 40 or 64 characters depending on
the repository. The manifest digest covers the exact bytes on disk,
including the final newline.

| Name | Digest key | Meaning |
| --- | --- | --- |
| `mission-head` | `gitCommit` | The validated tip recorded in the log, or the observed mission branch tip when the log predates that record |
| `mission-tree` | `gitTree` | The tree of that exact mission commit |
| `merge` | `gitCommit` | Optional direct integration of the mission tip into the base branch |
| `manifest.json` | `sha256` | The bundle index, including all resolved file digests and unresolved entries |

`headSource` distinguishes `validated-tip` from `local-branch`. A validated
tip remains authoritative for this export even if the branch moved or
was deleted. A branch observation is weaker and can change. An unavailable
pinned object never falls back to a branch. The exporter reads Git locally
with executable configuration disabled, replacement objects and grafts
ignored, and lazy fetching disabled. It checks ancestry against the approved
base when available.

A merge subject requires exactly one two-parent merge on the recorded
base branch's first-parent history with the selected mission head as its
second parent. This is a Git observation. It cannot establish who merged,
whether any gate passed, or whether a person consented. Missing history,
an ambiguous match, a squash or a fast-forward leaves `mergeCommit` null
and omits the merge subject. A later unrelated base commit never substitutes
for the merge.

If no mission commit and tree can be resolved safely, the command still
exports the other evidence and exits successfully. It reports
`statement.json omitted (no-resolvable-mission-commit)` in the CLI and
summary. This can happen before delivery, in a copied mission directory,
with missing objects or with a base mismatch. A corrupt log, failed
integrity check, mission ID mismatch or unsafe output destination instead
fails the export.

## Reading the predicate

JSON `null` means unavailable. Empty arrays mean no corresponding records
were found. Neither represents a pass. Event sequence numbers are one-based.
The exporter preserves log order and uses one validated snapshot for both
the projection and the bundled `events.jsonl`.

- `missionId` and `baseSha` identify the mission and the base pinned at
  approval, in lowercase. Only the first `plan.approved` counts, because it
  is the one the engine applies. A later one changes neither the base nor
  the plan digest and is not listed as a decision. `planSha256` covers the latest approved or revised typed plan,
  serialized as compact JSON in Kranz field order without a trailing
  newline, as for the engine's gate input. Each approval or revision
  retains its own digest. The separate manifest entry for `plan.json`
  covers the exported, scrubbed file bytes.
- `log.eventCount` counts the exported lines. `log.h` is the final line's
  validated chain hash, null for an entirely unchained log. `chainedFrom`
  and `authenticatedFrom` identify where chaining and locally verified
  sealing start. A legacy prefix is outside a later chain's commitment.
- `log.verification` is `sealed` only when local verification establishes a
  seal from the first event. `chain-only` means a complete chain without
  full local authentication, including an imported MAC with no local key.
  `legacy` means at least one line predates chaining. These are reports
  about what the exporter checked locally.
- `decisions` gives each recorded approval, grant, denial, waiver,
  escalation, permission decision and gate resolution its event type and
  sequence number. Source and actor class are explicit where recorded.
  For example, `exec` identifies a headless approval. A repository
  capability does not identify a person. The Statement omits Slack account
  IDs and decision prose. An orchestrator finding waiver reports only
  the recorded count (`waivedFindings`) and leaves the actor unknown.
  It does not establish a human waiver. A standards waiver or attestation
  appears only while it binds the approved standards pin, comes from a
  human surface with a named approver and, for a waiver, has not expired
  at the last event in the log. The finding and diff it covers are
  checked at enforcement, not here. A record that no longer binds stays
  in the verbatim log. A `milestone.unblocked` row the engine made itself,
  after a workspace gate or a disk check cleared, carries `engine` as its
  source and actor class. Any other unblock leaves both unknown. A
  permission or gate resolution with no matching request fails the export.
- `sessions` records each role, run, session ID, milestone, model and
  backend from `worker.spawned`. The exporter never substitutes today's
  configuration for missing history.
- `results` identifies the producer as `engine`, `validator` or `worker`.
  A finding or completion whose run was never spawned in the log, or whose
  run ID was spawned twice, is kept with the producer `unknown`.
  Join by `runId` and `milestoneId` to inspect scrutiny and functional
  reviews separately. A worker verdict is its own report. A successful
  validator `runResult` means its report parsed, even if it found defects.
  Kranz records findings and local confirmation evidence separately.
  `judgmentOpportunity` records whether a confirmation covered judgment
  alone, including when there are no command assertions to list.
  A missing explicit review verdict stays null, even with zero findings.
  Contract command results carry the stated pass or fail, stage and
  available exit details. Command output remains in the source events.
- `mergeGates` lists typed external integration checks by attempt, with
  their candidate, live base and integration tree. Compare these with the
  actual merge before relying on an attempt. The checker verdict, engine
  disposition and consumption are distinct. Consumption alone does not
  establish that the base advanced. `closed` is true for an attempt the
  engine retired without using it, which sets it apart from one that is
  still pending. A merge with no typed gate receipts
  has a null `mergeGates` field. No verdict is inferred from Git history
  or debug text.
- `entries` follows `manifest.json` in order. Join by zero-based `index`
  to recover each source reference. An unresolved artefact keeps its
  `unresolved` status with null path and digest. Generated files have
  null status and a recorded path and digest.
- `redactionFingerprints` contains fingerprints from `secret.redacted`
  events. Review the full bundle for sensitive operational details before
  sharing it. In the derived chain and in `cost.json`, a Slack actor retains the
  actor class but has an empty account ID. Its verbatim log and retained artefacts contain more context
  than the Statement.

## Checking an export

1. Compare the mission head with your independently obtained commit and
   its tree with `git --no-replace-objects rev-parse '<commit>^{tree}'`.
   If present, inspect the merge's actual parents and tree.
2. Hash `manifest.json` with SHA-256 and compare it with the named subject.
   Hash every resolved file as bytes, checking its digest in the manifest
   and the corresponding predicate entry. Treat all paths in an unfamiliar
   bundle as untrusted. Never follow links or paths outside the bundle.
3. Compare the line count and final `h` in `events.jsonl` with `log`.
   Review individual events by sequence for decisions or results of
   interest. These consistency checks alone cannot authenticate the log.
4. Export to a second empty directory and compare both `statement.json`
   files. For the same event snapshot, local verification state, retained
   artefacts and Git subjects, the bytes are identical. The Statement
   uses sorted object keys, two-space indentation, UTF-8 and a final LF.
   It contains no export clock or checkout directory.
