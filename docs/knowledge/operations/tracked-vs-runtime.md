---
title: Tracked vs runtime files
owner: human
freshness: check-on-touch
last_verified: 2026-12-26
verified_against:
  - AGENTS.md
  - crates/engine/src/workspace_contract.rs
  - crates/engine/src/routing_rules.rs
  - crates/engine/src/ticket_notes.rs
  - crates/engine/src/domain_lint.rs
  - crates/engine/src/hook_status.rs
  - crates/engine/src/migrate_state.rs
---

Rechecked 2026-12-26 (UTC) against the security audit fixes in this release: macOS gates lose Keychain, Mach registration, IOKit and default pseudo-terminal access (`gatePty` or a `pty-script` contract grants it), every profile denies the clipboard, `runs/pty-transcripts` is session-denied, planning prompts fence repository knowledge and lessons, `workspace.provider` is operator-only, the Slack bridge no longer falls back to a sole healthy repository, and event log appends check the lock holder's token. The statements in this note still hold.

Rechecked 2026-12-26 (UTC) by an agent under the human-note rule in
`CONVENTIONS.md`, against `crates/cli/src/commands.rs`. A single-repo
serve now also writes `.kranz/serve.addr`, its bound address, as gitignored
runtime state beside `serve.token`. The lists in this note do not name it yet.

Rechecked 2026-12-13 (UTC) by an agent under the human-note rule in
`CONVENTIONS.md`, against `crates/engine/src/hook_status.rs` (hook-status
reads and atomic writes now pin `.kranz/hook-status/<mission>` no-follow
with unique temp files). The tracked and runtime file lists in this note
are unchanged.

Rechecked 2026-12-12 (UTC) by an agent under the human-note rule in
`CONVENTIONS.md`. The ticket notes and hook status records now use
`Timestamp`. The tracked and runtime file lists in this note are unchanged.

Rechecked 2026-12-06 (UTC) by an agent under the human-note rule in `CONVENTIONS.md`, against `AGENTS.md`'s rule 8 change: the delivery gate now also fails a mission whose net diff against `base_sha` is empty once mission records are excluded. Nothing in this note changed.

Rechecked 2026-12-04 (UTC) by an agent under the human-note rule in
`CONVENTIONS.md`: the commit landing `AGENTS.md`'s change recorded at
2026-12-04 UTC (past midnight); nothing further changed.

Rechecked 2026-12-03 (UTC) by an agent under the human-note rule in
`CONVENTIONS.md`: `AGENTS.md` rule 5's anti-vacuity recipe changed from a
quiet `cargo test ... | grep -qE ...` pipe to a visible form that captures
and prints the output and checks `cargo`'s own exit status before grepping
it. The tracked and gitignored-runtime file lists this note states
(`runs/` already covers the new `runs/contract-output/` kept-output
artefact directory) are unchanged.

Rechecked 2026-11-18 (UTC) by an agent under the human-note rule in `CONVENTIONS.md`: `AGENTS.md`'s Even G2 command line now runs `scripts/check-npm-audit.py` in place of `npm audit --audit-level=high`. Nothing this note states changed.

Rechecked 2026-11-11 (UTC) against the workspace contract change: service names are now validated (lowercase letters, digits, `-`, `_`; `workspace` is reserved). The tracked and runtime file lists are unchanged.

# Tracked vs runtime

Moved verbatim from AGENTS.md on 2026-11-06.


Committed: `.kranz/merge-gates.json`, `.kranz/workspace.json` (workspace
contract, validated at draft/approve; `crates/engine/src/workspace_contract.rs`),
`.kranz/routing-rules.json` (routing rules, base-branch-owned, validated at
draft/approve; `crates/engine/src/routing_rules.rs`, docs/routing-rules.md),
`.kranz/tickets/<slug>.md`, `.kranz/tickets/<slug>.notes.jsonl` (append-only
discussion sidecar, D-BW-3; `crates/engine/src/ticket_notes.rs`),
`.kranz/domain-denylist.json` + `.kranz/domain-allowlist` (clean-room lint
policy — salted hashes and reviewed waiver fingerprints only, never readable
terms; `crates/engine/src/domain_lint.rs`, docs/domain-lint.md), and each
mission's `plan.md` / `plan.json` / `report.md` (on the mission branch). Gitignored runtime
(never commit): `events.jsonl`, `state.json`, `runs/`, `control/`,
`missions/*/workspace/` (container-provider compose files),
`.kranz/config.json`, `serve.token`, `serve.read.token`, `serve.grant.key`,
`.kranz/missions/*/enqueue-source*.json` (external-producer ownership and
returned receipts),
`.kranz/domain-terms.local` (plaintext lint vocabulary), `.kranz/tickets/*.status`,
`.kranz/hook-status/` (ephemeral hook-signal projection — registrations +
latest signal per run; `crates/engine/src/hook_status.rs`).
Ticket lifecycle state is committed in the ticket .md itself: the additive
`state:` frontmatter key (`open` default; terminal `done`/`superseded`/
`wontfix`, optional `state-note:`) is the single source of truth — the
gitignored `.status` sidecar is a write-through cache of it (frontmatter
wins on conflict, logged; absent key = sidecar governs as before). Reads
resolve via `Ticket::read_state`; lifecycle writes go through
`Ticket::write_lifecycle` (both files); `kranz ticket migrate-state`
(dry-run, `--yes` to apply) folds existing terminal sidecars into
frontmatter, skipping git-dirty tickets by name
(`crates/engine/src/migrate_state.rs`).
