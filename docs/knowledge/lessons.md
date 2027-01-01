---
title: Lessons — curated index
owner: mixed
freshness: check-on-touch
last_verified: 2027-01-01
verified_against:
  - .kranz/lessons/index.md
  - crates/engine/src/lessons.rs
  - crates/engine/src/judgement.rs
  - crates/engine/src/orchestrator/finalization.rs
  - crates/engine/src/event_log.rs
  - crates/engine/src/lesson_checks.rs
  - AGENTS.md
  - docs/knowledge/decisions/inviolable-invariants.md
---

Rechecked 2027-01-01 (UTC) against the invariants note's recheck line for the audit's Low fixes, which concerns a seal floor file reading `0`. The lessons and their checklist are unchanged.

Rechecked 2026-12-31 (UTC) against `crates/engine/src/event_log.rs` and the invariants note's recheck line for the pre-release audit fixes. The lessons and their checklist are unchanged.

Rechecked 2026-12-29 (UTC) against the invariants note's recheck line for
the optional `localModel` role key. The lessons and their checklist are
unchanged.

Rechecked 2026-12-28 (UTC) for 0.7.1. Event log lock checks still require matching writer identity. The lesson receipt requirements and index are unchanged.

Rechecked 2026-12-27 (UTC) against `event_log.rs`, `orchestrator/finalization.rs`, and `inviolable-invariants.md` after the Beta 7 security audit remediation (strict `EventLog` lock fencing across `flush`/`Drop` and rollback-checked reads in finalization). The lessons index in this note still holds.

Rechecked 2026-12-26 (UTC) against the security audit fixes in this release: macOS gates lose Keychain, Mach registration, IOKit and default pseudo-terminal access (`gatePty` or a `pty-script` contract grants it), every profile denies the clipboard, `runs/pty-transcripts` is session-denied, planning prompts fence repository knowledge and lessons, `workspace.provider` is operator-only, the Slack bridge no longer falls back to a sole healthy repository, and event log appends check the lock holder's token. The statements in this note still hold.

Rechecked 2026-12-26 (UTC) against the invariants note, which gained only
a dated recheck line for the mission record write change. The lessons
index is unchanged.

Rechecked 2026-12-24 (UTC) against `crates/engine/src/judgement.rs` and
the invariants note's recheck line. Check-line parsing no longer panics on
a multi-byte character. The lessons and their checklist are unchanged.

Rechecked 2026-12-20 (UTC) against the invariants note's recheck line for
the Seatbelt process information rule. The lessons and their checklist are
unchanged.

Rechecked 2026-12-13 (UTC) against the invariants note's review of
server JSON validation. The lessons and their checklist are unchanged.

Rechecked 2026-12-12 (UTC) against the updated publication rule in the
invariants note and the workspace and anti-vacuity rules in `AGENTS.md`.
The checklist below records the verified tip and the command's exit status.

Rechecked 2026-12-10 (UTC) against `inviolable-invariants.md`'s recheck line for the tree-size walk change (pending child directories now held as names rather than open handles, bounding handles by tree depth, and `complete: false` extended to cover a directory that could not be opened or listed). No lesson entry here changed.

Rechecked 2026-12-10 (UTC) against `inviolable-invariants.md`'s recheck line for the build-output-dirs hardening (backslash refusal, on-disk name-mismatch refusal, and a literal case-insensitive tracked-file count). No lesson entry here changed.

Rechecked 2026-12-08 (UTC) against `inviolable-invariants.md`'s recheck line for the build-output reclaim step wired into `orchestrator.rs`'s milestone start and validation boundaries. No lesson entry here changed.

Rechecked 2026-12-07 (UTC) against `inviolable-invariants.md`'s recheck line for the `standardGates` config key and the approval-only `uncovered-standard-gate` report. No lesson entry here changed.

Rechecked 2026-12-06 (UTC) against the four trust-source changes: `inviolable-invariants.md` gained a dated recheck line describing the net-diff delivery check, the pinned-base pack load, the sealed-log plan source, and operator-message consumption. No lesson entry here changed.

Rechecked 2026-12-06 (UTC): `.kranz/lessons/index.md` gained the m-33dbc5 entry, and `inviolable-invariants.md` gained only a dated recheck line. No curated entry here changed.

Rechecked 2026-12-05 (UTC): `inviolable-invariants.md` gained only a dated recheck line for the disk floor change. No lesson entry changed.

Rechecked 2026-12-04 (UTC) against `AGENTS.md`'s rule 5 change (the
anti-vacuity recipe became a visible form) and the inviolable-invariants
note's kept-output-artefact recheck: no lesson was added, moved or
retitled, so the curated list is unchanged.

Rechecked 2026-12-03 (UTC) against `.kranz/lessons/index.md`, which gained the m-e031f3 lesson (when a feature touches credential-handling code, tell the worker that the secret scan's keyword rule rejects a line assigning a value to a name containing token, secret, password, credential or api_key). The curated list is unchanged.

Rechecked 2026-11-27 (UTC) against `.kranz/lessons/index.md`, which gained the m-4ad3ae lesson (list a feature spec's verification commands in priority order and have the worker commit once the tests that encode the criteria pass). The curated list is unchanged.

Rechecked 2026-11-25 (UTC) against `.kranz/lessons/index.md`, which gained the m-fbbac4 lesson (pair a prefix `git` allow rule on a read-only role with deny rules for the options that write or run programs). The curated list is unchanged.

Rechecked 2026-11-24 (UTC): lessons gained an optional companion check record
(`.kranz/lessons/<mission-id>.check`) and a read-only `kranz lessons list
[--json] [--needs-check]` listing (see
[Could a check catch it?](#could-a-check-catch-it) below). Lesson bytes,
`index.md` and planning injection are unchanged.

Rechecked 2026-11-24 (UTC) against the invariants note's test-only `contract_lint.rs` recheck: no lesson changed.

Rechecked 2026-11-23 (UTC) against the invariants note's contract command
timeout recheck (a contract `command` assertion's wall-clock limit is now
configurable, via plan `timeoutSecs` or operator config
`contractCommandTimeoutSecs`, capped at 14400 seconds): no lesson changed.

Rechecked 2026-11-23 (UTC) against `.kranz/lessons/index.md`, which gained the m-ec06f2 lesson (scope contract test commands; do not use `cargo test --workspace` as a contract command). The curated list is unchanged.

Rechecked 2026-11-22 (UTC) against the invariants note's worker `git stash` deny recheck: no lesson changed.

Rechecked 2026-11-20 (UTC) against the invariants note's milestone-scoped assertion recheck (not-yet-due assertions are recorded but do not block until their milestone; final gate unchanged): no lesson changed.

Rechecked 2026-11-18 (UTC) against `AGENTS.md`'s Even G2 command line now runs `scripts/check-npm-audit.py` in place of `npm audit --audit-level=high`. No lesson changed.

Rechecked 2026-11-17 (UTC) against the invariants note's grant wait and stall record recheck: no lesson changed.

Rechecked 2026-11-17 (UTC) against the invariants note's temp-directory cleanup recheck: no lesson changed.

Rechecked 2026-11-16 (UTC) against the invariants note's Windows first-run recheck: no lesson changed.

Rechecked 2026-11-15 (UTC) against the invariants note's test-only recheck: no lesson changed.

Rechecked 2026-11-14 (UTC) against the invariants note's grant decision binding recheck: no lesson changed.

Rechecked 2026-11-13 (UTC) after the invariants note was rechecked against a test-only engine change. No lesson changed.

Rechecked 2026-11-12 (UTC) after the Sgian mission-runner terminal invariants recheck; lesson capture and provenance rules remain unchanged.

Rechecked 2026-11-11 (UTC) after the invariants note was rechecked against the second audit round. No lesson changed.

Rechecked 2026-11-11 (UTC) after the invariants note was rechecked against the Linux socket mask. No lesson changed.

Rechecked 2026-11-11 (UTC) after the invariants note was rechecked against the evidence and containment fixes. No lesson changed.

Rechecked 2026-11-11 (UTC) after a recheck-only edit to the inviolable invariants note for the base-policy merge check; no lesson changed.

Rechecked 2026-11-11 (UTC) after a recheck-only edit to the inviolable invariants note for the push-guard and secret-scan fixes; no lesson changed.

Rechecked 2026-11-11 (UTC) after a recheck-only edit to the inviolable invariants note for the consent-binding fixes; no lesson changed.

Rechecked 2026-11-11 (UTC) after a recheck-only edit to the inviolable invariants note; no lesson changed.

Rechecked 2026-11-10 (UTC) after a recheck-only edit to the inviolable invariants note; no lesson changed.

Rechecked 2026-11-10 (UTC) after the Sgian execution-grant invariants recheck; lesson capture and provenance rules remain unchanged.

Rechecked 2026-11-09 (UTC) after merging ACP R4 terminal budgets and v2 admission onto v0.5.0 main; lesson capture and provenance rules remain unchanged.

Rechecked 2026-11-07 (UTC) after the ACP reconciliation and AGENTS.md reference split. Full-workspace gates, exact staging, containment, provenance and lesson capture remain unchanged.

Rechecked 2026-11-07 against the AGENTS.md reference extraction and security invariant update. The containment guidance moved to its own knowledge note; vocabulary and lesson capture rules are unchanged.

Rechecked 2026-11-02 (UTC) after the signal intake invariants update; no lesson changed.

Rechecked 2026-10-22 (UTC) after a recheck-only edit to the inviolable invariants note; no lesson changed.

Rechecked 2026-10-18 (UTC) after a recheck-only edit to the inviolable invariants note; no lesson changed.

Rechecked 2026-10-11 (UTC) after a recheck-only edit to the inviolable invariants note; no lesson changed.

Rechecked 2026-10-06 (UTC) against the R2 invariants note. Resource failures
require observed evidence and explicit cleanup state; lesson capture and its
provenance channel are unchanged.

Rechecked 2026-10-04 (UTC) against the fixture-platform invariants update.
Lesson capture, provenance and the anti-vacuity rule are unchanged.

Rechecked 2026-10-03 (UTC) for the completed container-denial fixture scope.
File and network access probes require guest receipts and confirmed cleanup;
production routing, process ownership and mission contracts are unchanged.

Rechecked 2026-09-30 against the container-denial invariants note. The test
receipts strengthen the existing anti-vacuity rule; lesson capture, provenance
and production cleanup requirements are unchanged.

Rechecked 2026-09-29 (UTC) against the public-documentation rule and invariants note; append-only lesson capture and its provenance rules are unchanged.

Rechecked 2026-09-26 against the updated invariants. Explicit Sgian opt-in, visible approvals, committed-source coverage and fresh mount proofs refine safety rules without changing mission lesson capture.

# Lessons

Rechecked 2026-09-25 against the shared ACP invariants update. The isolated
crate check supplements the full-workspace gate, and shared transport does not
change process ownership, permission authority or the lesson-capture channel.

`.kranz/lessons/` is the append-only, mission-capture memory: at most one
reusable lesson per mission, injected tightly-capped into planning seeds. It
stays the source of truth for hard-won operator scars — this file does **not**
absorb it. Per the [scoping decision](../scoping/repo-knowledge-store.md)
(D-F), the vault only *summarizes and links*.

## Where the lessons live

- Index: [`.kranz/lessons/index.md`](../../.kranz/lessons/index.md) — appended in
  capture order, oldest first. Planning injection selects the newest
  provenance-clean lessons first.
- One file per mission: `.kranz/lessons/<mission>.md`.
- Injected into planning via the engine's lessons channel, with its own byte
  budget, separate from the shipped ranked knowledge-vault block.

## How planning verifies a lesson

After the report commit, the engine records the SHA-256 digest of the
prepared lesson in the local sealed event log alongside the validated
commit and mission completion. Planning checks that the introducing
commit matches that record and the file is still clean. It verifies and
renders the same text, normalizing CRLF to LF. Index entries supply the
order only. A missing or unreadable file contributes no text.

Legacy lessons, edited files and lessons without a verifiable local
receipt stay available for manual review. Planning omits them. A fresh
clone with just the tracked files has no local receipts.

## Could a check catch it?

Each captured lesson may have a companion record,
`.kranz/lessons/<mission-id>.check`, that says whether a deterministic check
(an approval-lint rule, a preflight rule, or a gate) could catch the same
mistake. It is a plain `key: value` text file, deliberately **not**
`.md`, so it can never be mistaken for a lesson body and the renderer that
injects lessons into planning never reads it:

```
# Lesson check record for m-2026-example.
orchestrator: checkable
operator: not-checkable
link: .kranz/tickets/add-lint-rule.md
```

Recognized keys are `orchestrator`, `operator`, and `link`; `#` starts a
comment. `orchestrator` and `operator` take one of `checkable`,
`not-checkable`, or `unclassified`. The **operator's value wins** over the
orchestrator's when both are set; if neither is set, or the file doesn't
exist, the lesson reads as `unclassified`. Every lesson captured before this
record existed therefore reads as `unclassified`. There is no backfill.

The record is a separate file, not a field inside the lesson or the index,
so that writing or editing it can never change a lesson's bytes or its
`index.md` line: provenance and the capped planning-injection budget stay
exactly as before. The renderer that builds the planning-injection block
(`render_verified_manifest`) only ever reads `.md` names out of the index and
never looks at `.check` files.

The orchestrator *proposes* a value at lesson capture: it ends its lesson
reply with a trailing `CHECK: checkable` or `CHECK: not-checkable` line,
which the engine strips out of the saved lesson body and instead records as
the initial `orchestrator:` value of the `.check` file. Operators classify or
link a check by hand. They edit the `.check` file directly and commit it,
the same as any other repo file, setting `operator:` and/or `link:` (a path
or ticket/rule reference, e.g. a line in `AGENTS.md` or the invariants note,
or a ticket under `.kranz/tickets/`). This is decision **D-X**: both sides
may classify a lesson, and when they disagree the operator's answer wins.

`kranz lessons list [--json] [--needs-check]` lists lessons and their
effective classification, oldest first, exactly as they appear in
`index.md`. It is read-only and takes no engine lock. `--json` emits the
listing as JSON; `--needs-check` narrows it to lessons classified
`checkable` with no `link:` set: the ones still waiting for someone to
write the check and link it here.

Lesson checks stay a plain ticket/rule link rather than reusing
`review_memory.rs`'s replay-suite-and-promotion route. That route promotes
*rule text fed to a reviewer model*. That is prompt-shaping, which sits on the
frozen side of the
[positioning note](decisions/positioning-governance-evidence-layer.md). It also
gates promotion on passing a replay suite of required/prohibited findings,
which fits a model-judged rule, not a deterministic code check. A lesson
check, by contrast, is ordinary Rust (or other deterministic) code that ships
through a normal mission gate and PR review, which already supplies the
human approval a replay suite exists to simulate. No lint rule is generated
automatically from a `.check` record; writing the check, and linking it back
here, remains a human task.

## Durable rules already promoted to standing docs

Some lessons recur enough that they are now standing rules, enforced in
[AGENTS.md](../../AGENTS.md) and the
[inviolable invariants](decisions/inviolable-invariants.md) note rather than
left to per-mission capture:

- **Full-workspace gate.** Run `cargo test --workspace`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo fmt --all --check` and `cargo build --workspace`. Run
  `cargo fmt --all` before finishing.
- **Bare exit codes.** Judge gate commands by their exit status; do not pipe the
  final gate command (piping can mask a non-zero exit).
- **Anti-vacuity.** Capture and print the test output, check Cargo's exit
  status, then require a nonzero count for the intended tests. Follow the
  [contract recipe](validation/gates.md#anti-vacuity-test-contract).
- **Contract-file additivity.** A revision may not weaken or drop an existing
  validation assertion; completed milestones are frozen.
- **Separate human review from validator inputs.** Human packets require the
  existing read capability and stay out of committed reports and fresh
  validator inputs. Decision controls still recheck identity and freshness.
- **kranz never pushes by default.** The explicit cloud handoff scans the
  completed mission's history and can push only the validated commit to its
  `kranz/*` branch. See the invariants note.
- **Own preflight helpers.** A host CLI timeout does not remove its daemon
  container. Bound the guest lifetime, delete only owned full IDs, and require
  confirmed absence; retain recovery intent when creation or cleanup is uncertain.
  See mount preflight ownership in the invariants note.
- **Name the actual isolation boundary.** Read-only cache mounts protect guest
  writes, not cache confidentiality or host-side mutation. Default-bridge
  relay access assumes trusted Docker peers; see the invariants note.
- **Sandbox mount ordering.** Restoring a writable private workspace must
  preserve covered Git/cache write protections and later authority masks;
  see the authority-material rule in the invariants note.

When a new lesson turns out to be a durable rule (not just a one-mission scar),
promote it into AGENTS.md / the invariants note and link it here — keep the
`.kranz/lessons/` entry as the origin record.
