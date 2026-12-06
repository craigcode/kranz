# Research — m-3d0d9a

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- crates/engine/src/paths.rs
- crates/engine/src/event_log.rs
- crates/engine/src/control.rs
- crates/engine/src/orchestrator.rs
- crates/engine/src/acp_worker/admission.rs
- crates/engine/src/acp_container.rs
- crates/engine/src/acp_worker.rs
- crates/engine/src/contract_gates.rs
- crates/server/src/rest.rs
- crates/cli/src/cli.rs
- AGENTS.md
- CHANGELOG.md
- docs/knowledge/validation/gates.md
- docs/reviews/adversarial-audit-2026-09-01/review-consent.md

## External sources

- read-only code inspection of the files above plus two Explore sub-investigations (lock/control and rollback readers)
- .kranz/lessons/m-6112e3.md, m-4ad3ae.md, m-dd7d22.md, m-0e6c27.md, m-bb5321.md, m-e7b464.md, m-33dbc5.md

## Facts

- mission_layout_anchor picks the LAST matching `.kranz` and treats the prefix before it as trusted ambient authority — `crates/engine/src/paths.rs:406-431, 450-457, 506-514`
- seal floor is seals/<fp>/<id> while marks live in seals/<fp>/hwm/ and seals/<fp>/ctl/, and is_safe_id does not refuse hwm/ctl — `crates/engine/src/paths.rs:71-77, 708-763`
- the engine mints ids as m-<6 hex>, but ids also arrive from CLI/server/Slack input gated only by is_safe_id — `crates/engine/src/orchestrator.rs:539; crates/cli/src/commands.rs:946; crates/server/src/rest.rs:1305`
- fresh lock gets generation 0, release deletes the lock file, and the append fence treats a missing file as generation 0 — `crates/engine/src/event_log.rs:532-541, 733-741, 1167-1190`
- replaced_an_existing_lock is lock_generation > 0 and is used to skip worktree cleanup — `crates/engine/src/event_log.rs:487-489; crates/engine/src/mission_catalog.rs:219`
- the control file name is fixed before the write/fsync/rename, and drain quarantines any name <= the mark — `crates/engine/src/control.rs:89-91, 116-120, 170-215`
- check_no_rollback runs only on resume, in external-gate merge audit and in the evidence bundle; merge/status readers use plain read_events — `crates/engine/src/event_log.rs:216-243; crates/engine/src/merge/external.rs:36-49; crates/server/src/host.rs:956; crates/server/src/rest.rs:1312; crates/cli/src/commands.rs:963-969`
- contract files are events.rs and types.rs (additive-only), and contract test gates must anchor a nonzero pass count — `AGENTS.md rules 5-6`

## Ambiguities & stale docs

- Operator did not answer the four planning questions; the plan adopts the recommended options: outermost anchor, out-of-repo lockgen counter with clock fallback, 10-minute engine-side replay window, rollback scope limited to merge/status reads.
- The 2026-11-10 review document is not in the repository, so the items were confirmed from code alone.
- Mid-run gate reads and writers such as abandon/waiver/attestation also skip the rollback check (audit 2026-09-01 F-13); left out of scope as follow-ups.
- Quarantined control files emit no event to events.jsonl; noted, not addressed.

## Candidate knowledge updates

- docs/knowledge/architecture/mission-pipeline.md: document the seals/<fp>/{hwm,ctl,lockgen} witness tree and the reserved-id rule
- docs/knowledge/validation/gates.md: note that merge and status reads use the rollback-checked reader (witness-before-log ordering)
