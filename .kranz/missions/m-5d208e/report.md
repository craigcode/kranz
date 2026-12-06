# Mission report — m-5d208e

**Goal:** Make the delivery gate, the queued-operator-message lifecycle, the approved-plan source and pack loading depend on the sealed event log or the pinned base commit rather than on mutable working-tree state, each fix proven by a test that fails without it.

Branch `kranz/mission-m-5d208e` (from `main`). Plan of record: [plan.md](plan.md).

## The plan

2 milestones, 8 features, gated by 14 contract assertions (12 command, 2 judgement).

1. **Delivery, operator-message and plan decisions read sealed state**
   - Delivery gate fails on an empty net diff against base_sha — Repo: kranz (Rust workspace).
   - Queued operator messages are consumed only by an orchestrator turn that saw them — Repo: kranz (Rust workspace).
   - Approved plan comes from the sealed event log; a differing plan.json is reported — Repo: kranz (Rust workspace).
2. **Packs judge a mission from its pinned base**
   - Base-ref pack loader for tracked repo-relative packs — Repo: kranz (Rust workspace).
   - Wire base-ref pack loading into run start, role prompts and the final gate — Repo: kranz (Rust workspace).
   - Document the four trust-source changes — Repo: kranz.

**Chosen approach:** Fix each confirmed defect at the single decision point that reads mutable state, with a test that fails without the fix.
**Elapsed:** 2h 01m 24s
**Tokens:** 924 in / 244403 out / 34385595 cache read / 1407266 cache write
**Cost:** $21.08 actual vs $6.92–$44.59 estimated (expected $19.99)
**Interventions:** 0 (0 steers, 0 grant decisions, 0 revision rulings, 0 operator unblocks)

## Workspace
- **Isolation:** `worktree`
- **Worker/validator cwd:** `/var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-wt-8fc3563e44c243a57868260c-m-5d208e-_integration`
- **Sandbox:** worker `off`; scrutiny `off`; functional `off`
- **Provider:** local-worktree (source isolation) · template: worktree · no workspace contract
- **Workspace contract:** no workspace contract (source isolation only)
- **Preflight:** preflight: clear — no advisory issues recorded

## What shipped

### Milestone 1 — Delivery, operator-message and plan decisions read sealed state ✅

- ✅ **Delivery gate fails on an empty net diff against base_sha** — 1 run
  Repo: kranz (Rust workspace).
  - `4e83110` [f-1-1] fail delivery gate on empty net diff against base_sha
  - ✓ net_empty_deliverable_revert_pair_fails: a commit followed by its revert on the mission branch makes the mission end Failed with a reason containing 'net deliverable diff', and mission.completed is never emitted
  - ✓ net_empty_deliverable_allow_empty_commit_fails: an --allow-empty commit with an ordinary subject makes the mission end Failed the same way
  - ✓ empty_deliverable_mission_terminates_failed, delivering_mission_still_completes and spoofed_meta_subject_commit_counts_as_deliverable still pass unchanged
  - ✓ The original non-meta commit-count check and its reason text are unchanged, and both checks run before check_completion_review and any contract assertion
- ✅ **Queued operator messages are consumed only by an orchestrator turn that saw them** — 3 runs, 2 respawns
  Repo: kranz (Rust workspace).
  - `3b61a40` [f-1-2] checkpoint (engine commit)
  - `afb9e91` [f-1-2] consumedUserMessages: only a turn that saw the queue may clear it
  - ✓ reducer_test user_message_consumption_engine_decision_keeps_queue: a Some(0) decision leaves the queued message in place
  - ✓ reducer_test user_message_consumption_consult_consumes_seen_count: Some(1) removes only the first queued message
  - ✓ reducer_test user_message_consumption_legacy_decision_clears_queue: a decision without consumedUserMessages (legacy log JSON) still clears the whole queue
  - ✓ orchestrator.rs inline test user_message_consumption_consult_turn_clears_after_engine_decision: a queued message survives emit_decision and is cleared only after consult_user_messages runs, whose decision event carries consumedUserMessages=1
  - ✓ decisions_cap_at_ten_and_clear_pending_messages and the question_events_ and answer_replay_ tests still pass
  - ✓ cargo check --workspace --all-targets succeeds
- ✅ **Approved plan comes from the sealed event log; a differing plan.json is reported** — 1 run
  Repo: kranz (Rust workspace).
  - `48766c2` [f-1-3] read the approved plan from the sealed event log, not plan.json
  - ✓ sealed_plan_reseed_ignores_tampered_plan_json: after plan.json on disk is rewritten with a different goal, the fresh re-seed carries the approved goal from the event log, not the tampered one, and an orchestrator.decision containing 'plan.json differs' is logged
  - ✓ sealed_plan_matching_plan_json_reports_nothing: an untouched plan.json produces no 'plan.json differs' decision
  - ✓ The mission report and both re-seed paths take the plan from the latest plan.approved/plan.revised event
  - ✓ force_reseed_reseeds_with_digest_and_plan and plan_approval_writes_plan_branch_and_commit still pass

### Milestone 2 — Packs judge a mission from its pinned base ✅

- ✅ **Base-ref pack loader for tracked repo-relative packs** — 3 runs, 2 respawns
  Repo: kranz (Rust workspace).
  - `867ce15` [f-2-1] load packs from the pinned base ref, not the mutable worktree
  - `05bd315` [f-2-1] judge pack trackedness at base_ref, not the mutable index
  - ✓ pack_at_base_ignores_working_tree_prompt_edit: an uncommitted edit to a tracked pack prompt file is invisible to the loader at the base sha
  - ✓ pack_at_base_ignores_working_tree_gate_edit: an uncommitted pack.toml gate edit is invisible to the loader at the base sha
  - ✓ pack_at_base_absolute_pack_reads_disk and pack_at_base_untracked_pack_reads_disk: absolute and untracked packs keep loading from disk
  - ✓ pack_at_base_refuses_tracked_symlink: a tracked symlink inside the pack is refused
  - ✓ Existing pack_contract_ and flight_rules_pin_ lib tests still pass; no new dependency is added
- ✅ **Wire base-ref pack loading into run start, role prompts and the final gate** — 2 runs, 1 respawn
  Repo: kranz (Rust workspace).
  - `b3cc5f2` [f-2-2] checkpoint (engine commit)
  - ✓ pack_at_base_mission_branch_edit_ignored_by_gates_and_prompts: with a tracked repo-relative pack edited and committed on the mission branch after approval, the worker prompt carries the base_sha prompt text and the final gate runs the base_sha gate, never the edited one
  - ✓ Run start, worker spec, validator spec and the final-gate fallback all load the pack through load_for_config_at_ref with the mission's base_sha
  - ✓ Existing pack_contract_ mission_test and lib tests still pass
  - ✓ cargo check --workspace --all-targets succeeds
- ✅ **Document the four trust-source changes** — 3 runs, 2 respawns
  Repo: kranz.
  - `d31500d` [f-2-3] checkpoint (engine commit)
  - `5fb8a0c` [f-2-3] document operator-message consumption by consult/blocked turns
  - ✓ AGENTS.md rule 8 and the inviolable-invariants 'A mission must deliver' section describe both the commit-count and the net-diff conditions
  - ✓ docs/pack-contract.md and gates.md say tracked repo-relative packs are read at base_sha for prompts and pack gates, with absolute and untracked packs read from disk
  - ✓ Every edited docs/knowledge note has last_verified set to today's UTC date, newly cited files in verified_against and a 'Rechecked <date> (UTC)' paragraph; docs/knowledge/lessons.md has a matching recheck line
  - ✓ No file outside docs/, AGENTS.md and CHANGELOG.md is changed by this feature
- ✅ **Base-ref pack loader handles packDir "." (a tracked pack at the repo root)** *(fix)* — 1 run
  Repo: kranz (Rust workspace).
  - `3746678` [ms-2-fix-1-1] fix base-ref pack loader for packDir "."
  - ✓ pack_at_base_repo_root_pack_dir_dot: with packDir "." and a tracked repo-root pack.toml, an uncommitted prompt edit is ignored and the base-ref content loads without error
  - ✓ pack_at_base_repo_root_pack_dir_dot_slash: packDir "./" behaves the same
  - ✓ pack_at_base_repo_root_ignores_unrelated_tracked_symlink: a tracked symlink outside the pack's referenced files does not fail a repo-root pack load
  - ✓ All earlier pack_at_base_ lib tests (including pack_at_base_refuses_tracked_symlink for a subdirectory pack), pack_contract_ and flight_rules_pin_ lib tests, and review_packet_test still pass
- ✅ **End-to-end test covers the validator prompt and run-start registration loading the pack at base_sha** *(fix)* — 1 run
  Repo: kranz (Rust workspace).
  - `2730fbf` [ms-2-fix-1-2] e2e: validator prompt and run-start registration load the pack at base_sha
  - ✓ The pack_at_base_ e2e test asserts that the scrutiny validator's prompt carries the base_sha validator-prompt marker and never the mission-branch-edited one
  - ✓ The pack_at_base_ e2e test asserts that the run-start pack-contract orchestrator.decision names the base gate and never the edited gate
  - ✓ Reverting run_validator_in or the run-start load to load_for_config makes the test fail (stated with output in the report); no production code is changed by this feature
  - ✓ cargo test -p kranz-engine --test mission_test -- pack_at_base_ and -- pack_contract_ pass

## Validation history

### ms-1 round 1 — Delivery, operator-message and plan decisions read sealed state

No findings.

### ms-2 round 1 — Packs judge a mission from its pinned base

- [critical] a12 / f-2-1 / f-2-2: existing pack behaviour preserved (packDir "." regression) — crates/engine/src/pack.rs load_for_config_at_ref: `validate_pack_relative_path` accepts "." (CurDir is allowed, pack.rs:1027-1041). `normalize_pack_rel(".")` then returns "", so `manifest_rel` becomes… [truncated]
- [minor] f-2-2: validator spec and run start load the pack at base_sha (test coverage) — The e2e test pack_at_base_mission_branch_edit_ignored_by_gates_and_prompts (mission_test.rs:14232) checks only the worker system prompt and GateResult names. The validator wiring (runner.rs:2029-2032,… [truncated]

Disposition: 2 fix feature(s) created.

### ms-2 round 2 — Packs judge a mission from its pinned base

- [minor] ms-2-fix-1-1 / pack_at_base_ (repo-root packDir symlink-refusal consistency) — crates/engine/src/pack.rs load_for_config_at_ref: for a non-empty prefix (subdirectory pack), a tracked symlink entry is refused with an explicit 'is a tracked symlink' error naming the D-A/D-J invari… [truncated]

Disposition: waived.
- ms-2-fix-1-1 / pack_at_base_ (repo-root packDir symlink-refusal consistency): This is the behaviour I specified, and it is safe. For a repo-root pack the whole repository is the materialized tree, so tracked symlinks are skipped there rather than refused. If the pack references a file that is a symlink, the load still fails and the symlink target is never read; the validator agrees this is not a bypass. So the guarantee in a10, that a tracked symlink cannot redirect pack bytes, still holds. The only difference is a generic missing-file error instead of the named symlink refusal. Refusing only the symlinks the pack references would mean parsing the manifest before the files are written to the temp dir, and a better error message is not worth this milestone's last repair round.

## Contract outcomes

- ✅ **[a1]** The workspace is rustfmt-clean. *(command: `cargo fmt --all --check`)*
- ✅ **[a2]** The whole workspace, including every test target in the engine, cli, server and slack crates, compiles without clippy warnings (this is what catches a missed OrchestratorDecision construction site in another crate). *(command: `cargo clippy --workspace --all-targets -- -D warnings`)*
- ✅ **[a3]** A mission whose non-meta commits have an empty net diff against base_sha (a commit followed by its revert, or an --allow-empty commit) terminates Failed at the delivery gate and never emits mission.completed. *(command: `out=$(cargo test -p kranz-engine --test mission_test -- net_empty_deliverable_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'`)*
- ✅ **[a4]** The existing delivery-gate behaviour is preserved: a zero-commit mission still fails, a delivering mission still completes, and a spoofed meta subject still counts as a deliverable. *(command: `out=$(cargo test -p kranz-engine --test mission_test -- empty_deliverable_mission_terminates_failed delivering_mission_still_completes spoofed_meta_subject_commit_counts_as_deliverable 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`)*
- ✅ **[a5]** Folding the log: an engine-written (record-only) orchestrator.decision leaves queued operator messages in place; a consult decision removes exactly the messages its turn saw; a legacy decision without the new field still clears the queue. *(command: `out=$(cargo test -p kranz-engine --test reducer_test -- user_message_consumption_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`)*
- ✅ **[a6]** In the running engine, a queued operator message survives an engine-written decision and is cleared only once an orchestrator consult turn has seen it. *(command: `out=$(cargo test -p kranz-engine --lib -- user_message_consumption_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9][0-9]* passed'`)*
- ✅ **[a7]** Existing operator-message and question-answer behaviour still holds (legacy decision clearing, queued answers surviving replay, drain-time audit decisions). *(command: `out=$(cargo test -p kranz-engine --test reducer_test -- decisions_cap_at_ten_and_clear_pending_messages question_events_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed' && out2=$(cargo test -p kranz-engine --lib -- answer_replay_duplicate_keeps_queued_answer_for_consult question_events_answer_reaches_mission_via_control_drain invalid_drain_time_config_patch_emits_an_audit_decision 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc2" -eq 0 ] && printf '%s\n' "$out2" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`)*
- ✅ **[a8]** The approved plan used for orchestrator re-seeding (and the mission report) is taken from the sealed event log; a plan.json on disk that differs is reported via an orchestrator.decision and its content is not used, while a matching plan.json produces no report. *(command: `out=$(cargo test -p kranz-engine --test mission_test -- sealed_plan_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'`)*
- ✅ **[a9]** Existing plan approval and re-seed behaviour is preserved. *(command: `out=$(cargo test -p kranz-engine --test mission_test -- force_reseed_reseeds_with_digest_and_plan plan_approval_writes_plan_branch_and_commit 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'`)*
- ✅ **[a10]** The base-ref pack loader returns the pack as tracked at the given commit: working-tree edits to a tracked repo-relative pack's manifest or prompt files are ignored, tracked symlinks are refused, and absolute packs keep loading from disk. *(command: `out=$(cargo test -p kranz-engine --lib -- pack_at_base_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`)*
- ✅ **[a11]** End to end, a tracked repo-relative pack edited on the mission branch after approval does not change that mission's pack gates or role prompts: the base_sha version is what runs. *(command: `out=$(cargo test -p kranz-engine --test mission_test -- pack_at_base_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9][0-9]* passed'`)*
- ✅ **[a12]** Existing pack-contract and Flight Rules pinning behaviour is preserved. *(command: `out=$(cargo test -p kranz-engine --lib -- pack_contract_ flight_rules_pin_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([5-9]|[1-9][0-9]+) passed' && out2=$(cargo test -p kranz-engine --test mission_test -- pack_contract_ 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc2" -eq 0 ] && printf '%s\n' "$out2" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`)*
- ✅ **[a13]** AGENTS.md rule 8, docs/knowledge/decisions/inviolable-invariants.md, docs/knowledge/validation/gates.md, docs/notes/empty-deliverable-safety-net.md and docs/pack-contract.md accurately describe the shipped behaviour (delivery gate = non-zero non-meta commit count AND non-empty net diff excluding mission records; tracked repo-relative packs read at base_sha; plan taken from the sealed log; operator messages consumed only by consult turns), and every edited docs/knowledge note has updated front matter (last_verified, verified_against including newly cited files) plus a matching 'Rechecked <date> (UTC)' paragraph. *(agent judgement)*
- ✅ **[a14]** No change loosens the delivery gate: the existing non-meta commit-count check is kept and still runs before every contract assertion, with the net-diff check added alongside it; events.rs and types.rs change only by additive #[serde(default)] fields, and old event logs fold exactly as before. *(agent judgement)*

All assertions passed at the final contract gate (waivers, if any, appear in the validation history).
