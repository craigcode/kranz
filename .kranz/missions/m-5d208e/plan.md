# Mission plan — m-5d208e

**Goal:** Make the delivery gate, the queued-operator-message lifecycle, the approved-plan source and pack loading depend on the sealed event log or the pinned base commit rather than on mutable working-tree state, each fix proven by a test that fails without it.

Branch `kranz/mission-m-5d208e` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Commands** (5; each is a prefix, so `x` also allows `x <anything>`):
- `git diff $KRANZ_BASE_SHA..`
- `git diff --stat $KRANZ_BASE_SHA..`
- `git diff --name-only $KRANZ_BASE_SHA..`
- `git log --oneline $KRANZ_BASE_SHA..`
- `date -u +%F`

**Write paths** (14; glob patterns the mission may change):
- `crates/engine/src/**`
- `crates/engine/tests/**`
- `crates/server/src/**`
- `crates/server/tests/**`
- `crates/cli/src/**`
- `crates/cli/tests/**`
- `AGENTS.md`
- `CHANGELOG.md`
- `docs/knowledge/decisions/inviolable-invariants.md`
- `docs/knowledge/validation/gates.md`
- `docs/knowledge/architecture/mission-pipeline.md`
- `docs/knowledge/lessons.md`
- `docs/notes/empty-deliverable-safety-net.md`
- `docs/pack-contract.md`

## Cost estimate

Estimated **$6.92 – $44.59** (expected ~$19.99). Rough estimate — live usage is authoritative; based on 65 completed mission(s).

Context-fit check (corpus p90 over 77 plan(s): 5153 chars / 25 files):
- **f-1-2** (Queued operator messages are consumed only by an orchestrator turn that saw them) — spec is 5745 chars (corpus p90: 5153); spec points at 28 files (corpus p90: 25)

## Considered alternatives

**Chosen approach:** Fix each confirmed defect at the single decision point that reads mutable state, with a test that fails without the fix. The three self-contained engine fixes (delivery gate, message consumption, plan source) go in milestone 1. The pack fix, which carries contract-change risk, is isolated in milestone 2 and split into loader, wiring and docs so each fits a fresh 50-turn session. Pack reading reuses the materialize-at-ref pattern already used for standards and evaluators, so no event or plan schema changes.

Rejected shapes:
- **Pin the full pack (prompts and gates) into the approved Plan or StandardsPin at approval time** — Changes the Plan/types.rs consent schema and the approval artifact, which is a contract change request and much larger than reading the pack at the already pinned base_sha.
- **Add a new user.messages.consumed event and stop clearing the queue on orchestrator.decision** — Old logs would fold differently: messages consumed under the old rule would reappear as open in status and on resume. An optional field where None means the legacy behaviour keeps replay byte-identical.
- **One feature per reported item (four features, one milestone)** — The message fix touches roughly 40 construction sites plus tests, and the pack fix needs a new loader plus wiring and an end-to-end test. Each is too large for one 50-turn worker session, which lessons m-e7b464 and m-4ad3ae show leads to respawns.

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** The workspace is rustfmt-clean.
  `cargo fmt --all --check`
- **[a2]** The whole workspace, including every test target in the engine, cli, server and slack crates, compiles without clippy warnings (this is what catches a missed OrchestratorDecision construction site in another crate).
  `cargo clippy --workspace --all-targets -- -D warnings`
- **[a3]** A mission whose non-meta commits have an empty net diff against base_sha (a commit followed by its revert, or an --allow-empty commit) terminates Failed at the delivery gate and never emits mission.completed.
  `out=$(cargo test -p kranz-engine --test mission_test -- net_empty_deliverable_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'`
- **[a4]** The existing delivery-gate behaviour is preserved: a zero-commit mission still fails, a delivering mission still completes, and a spoofed meta subject still counts as a deliverable.
  `out=$(cargo test -p kranz-engine --test mission_test -- empty_deliverable_mission_terminates_failed delivering_mission_still_completes spoofed_meta_subject_commit_counts_as_deliverable 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`
- **[a5]** Folding the log: an engine-written (record-only) orchestrator.decision leaves queued operator messages in place; a consult decision removes exactly the messages its turn saw; a legacy decision without the new field still clears the queue.
  `out=$(cargo test -p kranz-engine --test reducer_test -- user_message_consumption_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`
- **[a6]** In the running engine, a queued operator message survives an engine-written decision and is cleared only once an orchestrator consult turn has seen it.
  `out=$(cargo test -p kranz-engine --lib -- user_message_consumption_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9][0-9]* passed'`
- **[a7]** Existing operator-message and question-answer behaviour still holds (legacy decision clearing, queued answers surviving replay, drain-time audit decisions).
  `out=$(cargo test -p kranz-engine --test reducer_test -- decisions_cap_at_ten_and_clear_pending_messages question_events_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed' && out2=$(cargo test -p kranz-engine --lib -- answer_replay_duplicate_keeps_queued_answer_for_consult question_events_answer_reaches_mission_via_control_drain invalid_drain_time_config_patch_emits_an_audit_decision 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc2" -eq 0 ] && printf '%s\n' "$out2" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`
- **[a8]** The approved plan used for orchestrator re-seeding (and the mission report) is taken from the sealed event log; a plan.json on disk that differs is reported via an orchestrator.decision and its content is not used, while a matching plan.json produces no report.
  `out=$(cargo test -p kranz-engine --test mission_test -- sealed_plan_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'`
- **[a9]** Existing plan approval and re-seed behaviour is preserved.
  `out=$(cargo test -p kranz-engine --test mission_test -- force_reseed_reseeds_with_digest_and_plan plan_approval_writes_plan_branch_and_commit 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'`
- **[a10]** The base-ref pack loader returns the pack as tracked at the given commit: working-tree edits to a tracked repo-relative pack's manifest or prompt files are ignored, tracked symlinks are refused, and absolute packs keep loading from disk.
  `out=$(cargo test -p kranz-engine --lib -- pack_at_base_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`
- **[a11]** End to end, a tracked repo-relative pack edited on the mission branch after approval does not change that mission's pack gates or role prompts: the base_sha version is what runs.
  `out=$(cargo test -p kranz-engine --test mission_test -- pack_at_base_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9][0-9]* passed'`
- **[a12]** Existing pack-contract and Flight Rules pinning behaviour is preserved.
  `out=$(cargo test -p kranz-engine --lib -- pack_contract_ flight_rules_pin_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([5-9]|[1-9][0-9]+) passed' && out2=$(cargo test -p kranz-engine --test mission_test -- pack_contract_ 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc2" -eq 0 ] && printf '%s\n' "$out2" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`
- **[a13]** AGENTS.md rule 8, docs/knowledge/decisions/inviolable-invariants.md, docs/knowledge/validation/gates.md, docs/notes/empty-deliverable-safety-net.md and docs/pack-contract.md accurately describe the shipped behaviour (delivery gate = non-zero non-meta commit count AND non-empty net diff excluding mission records; tracked repo-relative packs read at base_sha; plan taken from the sealed log; operator messages consumed only by consult turns), and every edited docs/knowledge note has updated front matter (last_verified, verified_against including newly cited files) plus a matching 'Rechecked <date> (UTC)' paragraph. *(agent judgement)*
- **[a14]** No change loosens the delivery gate: the existing non-meta commit-count check is kept and still runs before every contract assertion, with the net-diff check added alongside it; events.rs and types.rs change only by additive #[serde(default)] fields, and old event logs fold exactly as before. *(agent judgement)*
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a1] cargo fmt --all --check; [a2] cargo clippy --workspace --all-targets -- -D warnings; [a4] out=$(cargo test -p kranz-engine --test mission_test -- empty_deliverable_mission_terminates_failed delivering_mission_still_completes spoofed_meta_subject_commit_counts_as_deliverable 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'; [a7] out=$(cargo test -p kranz-engine --test reducer_test -- decisions_cap_at_ten_and_clear_pending_messages question_events_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed' && out2=$(cargo test -p kranz-engine --lib -- answer_replay_duplicate_keeps_queued_answer_for_consult question_events_answer_reaches_mission_via_control_drain invalid_drain_time_config_patch_emits_an_audit_decision 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc2" -eq 0 ] && printf '%s\n' "$out2" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'; [a9] out=$(cargo test -p kranz-engine --test mission_test -- force_reseed_reseeds_with_digest_and_plan plan_approval_writes_plan_branch_and_commit 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'; [a12] out=$(cargo test -p kranz-engine --lib -- pack_contract_ flight_rules_pin_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([5-9]|[1-9][0-9]+) passed' && out2=$(cargo test -p kranz-engine --test mission_test -- pack_contract_ 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc2" -eq 0 ] && printf '%s\n' "$out2" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'
base-expected-to-fail (benign): [a3] out=$(cargo test -p kranz-engine --test mission_test -- net_empty_deliverable_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'; [a5] out=$(cargo test -p kranz-engine --test reducer_test -- user_message_consumption_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'; [a6] out=$(cargo test -p kranz-engine --lib -- user_message_consumption_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9][0-9]* passed'; [a8] out=$(cargo test -p kranz-engine --test mission_test -- sealed_plan_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'; [a10] out=$(cargo test -p kranz-engine --lib -- pack_at_base_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'; [a11] out=$(cargo test -p kranz-engine --test mission_test -- pack_at_base_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9][0-9]* passed'

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: PASS
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a1] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo fmt --all --check`
  [a2] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo clippy --workspace --all-targets -- -D warnings`
  [a4] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `out=$(cargo test -p kranz-engine --test mission_test -- empty_deliverable_mission_terminates_failed delivering_mission_still_completes spoofed_meta_subject_commit_counts_as_deliverable 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`
  [a7] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `out=$(cargo test -p kranz-engine --test reducer_test -- decisions_cap_at_ten_and_clear_pending_messages question_events_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed' && out2=$(cargo test -p kranz-engine --lib -- answer_replay_duplicate_keeps_queued_answer_for_consult question_events_answer_reaches_mission_via_control_drain invalid_drain_time_config_patch_emits_an_audit_decision 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc2" -eq 0 ] && printf '%s\n' "$out2" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`
  [a9] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `out=$(cargo test -p kranz-engine --test mission_test -- force_reseed_reseeds_with_digest_and_plan plan_approval_writes_plan_branch_and_commit 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'`
  [a12] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `out=$(cargo test -p kranz-engine --lib -- pack_contract_ flight_rules_pin_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([5-9]|[1-9][0-9]+) passed' && out2=$(cargo test -p kranz-engine --test mission_test -- pack_contract_ 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc2" -eq 0 ] && printf '%s\n' "$out2" | grep -qE 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`
- env-sensitive: PASS
- swallowed-output: PASS


## Milestone 1 — Delivery, operator-message and plan decisions read sealed state

### 1.1 Delivery gate fails on an empty net diff against base_sha

Repo: kranz (Rust workspace). Crate: crates/engine.

CONTEXT. The 'a mission must deliver' gate is an inviolable invariant (AGENTS.md rule 8; docs/knowledge/decisions/inviolable-invariants.md section 'A mission must deliver'). You must TIGHTEN it and never loosen it. Today `final_gate` in crates/engine/src/orchestrator/finalization.rs (around lines 77-136) lists `commits_between(&base, "HEAD")` and counts the commits that are not genuine engine meta commits (`contract_sweep::is_meta_commit_with_paths`). If that count is 0 it emits `EventKind::MissionFailed { reason }` and returns `Ok(Some(MissionStatus::Failed))`. Defect: a commit followed by its revert counts as 2 deliverable commits, and so does an empty `git commit --allow-empty` with an ordinary subject. Both pass the gate with no net change.

CHANGE. Keep the existing commit-count check exactly as it is, including its reason text and its position. Immediately after it, and still before `check_completion_review` and every contract assertion, add a net-diff check:
- Compute `self.active_repo().changed_paths(&base, "HEAD")`. This helper is in crates/engine/src/git_ops.rs around line 1740 and runs `git diff --name-only -z base..HEAD`, a two-tree diff.
- Drop every path for which `contract_sweep::is_mission_record_path(&gate_mission_id, path)` is true. That set is the mission's plan.json, plan.md, revised-plan.md, research.md and report.md, plus .kranz/missions/index.md.
- If nothing remains, call `self.clear_open_questions("mission failed", |_| true)?` exactly as the existing branch does. Then emit `MissionFailed` with a reason containing the phrase `net deliverable diff` (for example: "net deliverable diff {base}..HEAD is empty once mission records are excluded: {n} non-meta commit(s) cancel out. Refusing to COMPLETE on an empty deliverable diff.") and return `Ok(Some(MissionStatus::Failed))`.
- Use the same `base` value the existing code computes: the pinned base_sha, falling back to base_branch only for legacy missions.
- Do not change `deliverable_paths`, `changed_paths` or `actual_paths`.
- Update the comment block above the gate so it describes both checks.

TESTS. Add these to crates/engine/tests/mission_test.rs, next to `empty_deliverable_mission_terminates_failed` (around line 12923). Use `spoofed_meta_subject_commit_counts_as_deliverable` (around line 13017) as the template: it runs in Checkout mode (`test_cfg()`) and calls `raw_git(&root, ...)` to make commits on the mission branch after `engine.approve_plan(...)`. Use `worker_pass_no_write()` as the worker script and `orch_script(vec![judgement("complete", "")])` for the orchestrator.
1. `net_empty_deliverable_revert_pair_fails`: after approve_plan, write and commit a file such as src_extra.txt with an ordinary subject ("feat: add extra"). Then run `git revert --no-edit HEAD`. Run the mission. Assert:
   - status is Failed;
   - events contain mission.failed and no mission.completed;
   - the MissionFailed reason contains "net deliverable diff".
2. `net_empty_deliverable_allow_empty_commit_fails`: after approve_plan, run `git commit --allow-empty -m "feat: nothing"`. Make the same assertions.
Both tests must fail on the unmodified gate. Confirm this by running them before you implement the change.

VERIFY, in this order. Commit as soon as the first two pass. Run only filtered tests, never the unfiltered lib suite and never `cargo test --workspace`.
1. `cargo test -p kranz-engine --test mission_test -- net_empty_deliverable_`
2. `cargo test -p kranz-engine --test mission_test -- empty_deliverable_mission_terminates_failed delivering_mission_still_completes spoofed_meta_subject_commit_counts_as_deliverable`
3. `cargo fmt --all`, then commit.
Do not edit docs; a later feature does that. Do not touch events.rs or types.rs.

Done when:
- net_empty_deliverable_revert_pair_fails: a commit followed by its revert on the mission branch makes the mission end Failed with a reason containing 'net deliverable diff', and mission.completed is never emitted
- net_empty_deliverable_allow_empty_commit_fails: an --allow-empty commit with an ordinary subject makes the mission end Failed the same way
- empty_deliverable_mission_terminates_failed, delivering_mission_still_completes and spoofed_meta_subject_commit_counts_as_deliverable still pass unchanged
- The original non-meta commit-count check and its reason text are unchanged, and both checks run before check_completion_review and any contract assertion

### 1.2 Queued operator messages are consumed only by an orchestrator turn that saw them

Repo: kranz (Rust workspace). Crate: crates/engine. Other crates also construct the event touched here; see below.

CONTEXT. Operator messages are queued in `state.pending_user_messages: Vec<String>` (crates/engine/src/types.rs, around line 956) when a `user.message` event folds (crates/engine/src/reducer.rs, around lines 787-789; `question.answered` also pushes onto it, around lines 722-740). The ONLY place the queue is cleared is the reducer arm for `EventKind::OrchestratorDecision { summary, .. }` (reducer.rs, around lines 791-798). It calls `state.pending_user_messages.clear()` unconditionally. Most decisions, however, are written by the engine itself and not by an orchestrator turn: `emit_decision` (crates/engine/src/orchestrator.rs, around line 916) and many direct `self.emit(EventKind::OrchestratorDecision{..})` calls. Examples are the 'worker run not trusted' judgement in crates/engine/src/judgement.rs (around lines 80-86), grant approve/deny/timeout decisions, the drain_control '...ignored' decisions, backend-fallback decisions and the secret-scan decisions. Any of these wipes messages the orchestrator never saw. The orchestrator actually reads queued messages in only two places: `consult_user_messages` (orchestrator.rs around line 3451, which copies the queue into its prompt, runs orch_turn and then calls emit_decision) and `handle_blocked` (around line 3477, which puts the messages in a JSON-decision prompt and then calls emit_decision).

CONSTRAINT. AGENTS.md rule 6: events.rs and types.rs may only gain `#[serde(default)]` fields, and old logs must fold exactly as before.

CHANGE.
1. In crates/engine/src/events.rs, `OrchestratorDecision` (around lines 977-982) gains `#[serde(rename = "consumedUserMessages", default, skip_serializing_if = "Option::is_none")] consumed_user_messages: Option<u32>`. Its doc comment must say:
   - `None` means a legacy event written before the field existed, and folding it clears the whole queue as before;
   - `Some(n)` means the decision's turn saw the first n queued messages, and folding removes exactly those;
   - `Some(0)` is an engine-written, record-only decision.
2. In reducer.rs, the OrchestratorDecision arm behaves as follows:
   - `None` calls `clear()`;
   - `Some(n)` calls `pending_user_messages.drain(..min(n, len))`;
   - the `recent_decisions` handling is unchanged.
3. In orchestrator.rs, `emit_decision` and `record_decision` emit `Some(0)`. Add a sibling such as `emit_consult_decision(summary, detail, seen: usize)` that emits `Some(seen as u32)`. Use it ONLY in `consult_user_messages` and `handle_blocked`. In each, `seen` is the number of messages in the prompt, captured from the queue before the turn runs, so a message that arrives during the turn survives.
4. Every other construction of `EventKind::OrchestratorDecision { .. }` in non-test code is engine-written and must set `Some(0)`. The compiler will list each one; some are known to be in orchestrator.rs, orchestrator/external_gates.rs, merge.rs, merge/external.rs, contract_health.rs and judgement.rs. Pattern matches that use `..` need no change.
5. In test code, constructions in crates/engine/tests/*.rs, crates/engine/src/*tests*.rs, crates/server and crates/cli get `consumed_user_messages: None` wherever the test relies on the legacy clear-all behaviour (for example `decisions_cap_at_ten_and_clear_pending_messages` in crates/engine/tests/reducer_test.rs around line 1960, which must keep passing unchanged in meaning). Everywhere else use `Some(0)`.
6. Leave the existing question-answer guards alone. These are the comments mentioning that 'an orchestrator.decision fold CONSUMES pending_user_messages' around orchestrator.rs lines 2328-2334 and 3429-3438.
7. Check crates/engine/tests/fixtures for golden orchestrator.decision JSON. Legacy fixtures without the key must keep parsing.

TESTS. Each must fail before the change.
- In crates/engine/tests/reducer_test.rs:
  - `user_message_consumption_engine_decision_keeps_queue`: fold user.message('a'), then orchestrator.decision with `Some(0)`. The queue is still ['a'].
  - `user_message_consumption_consult_consumes_seen_count`: fold messages 'a' and 'b', then a decision with `Some(1)`. The queue is ['b'].
  - `user_message_consumption_legacy_decision_clears_queue`: a decision with `None`, or raw legacy JSON without the key, clears the queue.
- An inline test in crates/engine/src/orchestrator.rs's test module, `user_message_consumption_consult_turn_clears_after_engine_decision`. Model it on `answer_replay_duplicate_keeps_queued_answer_for_consult` (around line 14435) and `question_events_answer_reaches_mission_via_control_drain` (around line 14334). Queue a user message, then call `emit_decision(...)` (an engine decision) and assert that `engine.state.pending_user_messages` still holds the message. Then run the consult path with a scripted mock orchestrator reply and assert the queue is empty. Also assert that the consult's orchestrator.decision event carries `consumedUserMessages` = 1.

VERIFY, in this order. Commit as soon as the first two pass. Filtered tests only; never the unfiltered lib suite or `cargo test --workspace`.
1. `cargo test -p kranz-engine --test reducer_test -- user_message_consumption_`
2. `cargo test -p kranz-engine --lib -- user_message_consumption_`
3. `cargo test -p kranz-engine --test reducer_test -- decisions_cap_at_ten_and_clear_pending_messages question_events_`
4. `cargo test -p kranz-engine --lib -- answer_replay_duplicate_keeps_queued_answer_for_consult question_events_answer_reaches_mission_via_control_drain`
5. `cargo check --workspace --all-targets`, to catch constructions in the server and cli crates.
6. `cargo fmt --all`, then commit.
Do not edit docs.

Done when:
- reducer_test user_message_consumption_engine_decision_keeps_queue: a Some(0) decision leaves the queued message in place
- reducer_test user_message_consumption_consult_consumes_seen_count: Some(1) removes only the first queued message
- reducer_test user_message_consumption_legacy_decision_clears_queue: a decision without consumedUserMessages (legacy log JSON) still clears the whole queue
- orchestrator.rs inline test user_message_consumption_consult_turn_clears_after_engine_decision: a queued message survives emit_decision and is cleared only after consult_user_messages runs, whose decision event carries consumedUserMessages=1
- decisions_cap_at_ten_and_clear_pending_messages and the question_events_ and answer_replay_ tests still pass
- cargo check --workspace --all-targets succeeds

### 1.3 Approved plan comes from the sealed event log; a differing plan.json is reported

Repo: kranz (Rust workspace). Crate: crates/engine.

CONTEXT. `fn plan_json(&self)` in crates/engine/src/orchestrator.rs (around lines 8576-8614) returns the text of `plan.json` read from disk (`self.paths.plan_file()`, i.e. .kranz/missions/<id>/plan.json in the primary tree). It falls back to re-serializing `self.state.mission` only when that read fails. It has three callers:
- `try_write_mission_report` (around line 7811), which parses the text as `Plan` and renders the committed report.md, including 'Contract outcomes';
- `ensure_orchestrator` (around line 8276), the fresh re-seed via `digest::render_reseed`;
- the re-seed after a failed resume (around line 8301).
A tampered or stale plan.json therefore reaches the orchestrator and the report, while every gate already uses the plan folded from the log. The sealed log carries the full plan: `EventKind::PlanApproved { plan, base_sha }` and `EventKind::PlanRevised { revision, plan }` in crates/engine/src/events.rs (around lines 104-121). crates/engine/src/gate_evaluation/authority.rs (around lines 57-66) and review_packet.rs (around line 207) already select the latest PlanApproved or PlanRevised plan from the events. `try_write_mission_report` shows how to read events: `self.log.flush()?; EventLog::read_events(&self.paths.events_file())?`.

CHANGE.
1. Make the approved plan's source the latest `PlanApproved` or `PlanRevised` plan in the sealed event log, serialized with `serde_json::to_string_pretty`. Keep the existing state re-serialization only as the fallback when the log holds neither event.
2. Read plan.json from disk ONLY to compare. Check `self.paths.plan_file()`, and also `self.active_paths().plan_file()` if that is a different path (worktree mode). If a file exists and its parsed `serde_json::Value` differs from `serde_json::to_value(&log_plan)`, or it does not parse, REPORT it as an engine-written decision through `emit_decision`. The summary starts "plan.json differs from the approved plan in the sealed event log — ignored"; the detail names the path and the sha256 of both serializations. Report at most once per engine instance, using a bool field. A missing file is not reported. Restructure as needed: `plan_json` may become `&mut self`, or return the divergence for its callers to emit. All three callers must get the log plan.
3. Leave the 'APPROVED PLAN (plan.json):' label in crates/engine/src/digest.rs unchanged; existing tests assert it.
4. Do not change the REST endpoint in crates/server, evidence_bundle.rs or plan_fit.rs.

TESTS. Add these to crates/engine/tests/mission_test.rs, modelled on `force_reseed_reseeds_with_digest_and_plan` (around line 9735), which forces a fresh re-seed and inspects the seed the mock orchestrator received.
1. `sealed_plan_reseed_ignores_tampered_plan_json`: approve a plan, then overwrite plan.json on disk at `engine.paths().plan_file()` with a valid Plan whose goal is "TAMPERED GOAL". Force the re-seed. Assert:
   - the seed contains the approved goal and does NOT contain "TAMPERED GOAL";
   - the log holds an orchestrator.decision whose summary contains "plan.json differs".
2. `sealed_plan_matching_plan_json_reports_nothing`: the same flow without tampering. Assert that no decision summary contains "plan.json differs".
Test 1 must fail before the change.

VERIFY, in this order. Commit as soon as the first passes. Filtered tests only.
1. `cargo test -p kranz-engine --test mission_test -- sealed_plan_`
2. `cargo test -p kranz-engine --test mission_test -- force_reseed_reseeds_with_digest_and_plan plan_approval_writes_plan_branch_and_commit`
3. `cargo fmt --all`, then commit.
Do not touch events.rs or types.rs, and do not edit docs.

Done when:
- sealed_plan_reseed_ignores_tampered_plan_json: after plan.json on disk is rewritten with a different goal, the fresh re-seed carries the approved goal from the event log, not the tampered one, and an orchestrator.decision containing 'plan.json differs' is logged
- sealed_plan_matching_plan_json_reports_nothing: an untouched plan.json produces no 'plan.json differs' decision
- The mission report and both re-seed paths take the plan from the latest plan.approved/plan.revised event
- force_reseed_reseeds_with_digest_and_plan and plan_approval_writes_plan_branch_and_commit still pass


## Milestone 2 — Packs judge a mission from its pinned base

### 2.1 Base-ref pack loader for tracked repo-relative packs

Repo: kranz (Rust workspace). Crate: crates/engine.

CONTEXT. `pack::load_for_config(cfg: &MissionConfig, repo_root: &Path)` in crates/engine/src/pack.rs (around lines 376-430) loads the whole pack from the filesystem at `repo_root.join(packDir)`: manifest, gates, prompts (prompt `textFile`s are read through cap_std, around lines 929-964), checklists and evaluators. It is called live:
- at run start (orchestrator.rs around line 3009);
- at every worker spawn (runner.rs around line 1649);
- at every validator spawn (runner.rs around line 2024);
- at the final gate's no-standards-pin fallback (orchestrator/finalization.rs around line 515).
So pack prompts and the advisory pack gates come from mutable working-tree state. Standards and external evaluators are already read from git objects at the approved base. See:
- `pack::standards::load_at_ref` (crates/engine/src/pack/standards.rs around line 409), including how it lists tracked files and refuses tracked symlinks (test `flight_rules_contract_load_at_ref_refuses_a_tracked_symlink`, around line 3184);
- `PinnedRegistration::configured_at_ref` (crates/engine/src/pack/evaluator.rs around lines 181-235).
The git helpers are `GitRepo::show_file(ref, path) -> Result<Option<Vec<u8>>>` (crates/engine/src/git_ops.rs around line 2153) and the tree listing that `load_at_ref` uses.

CHANGE. This feature adds the loader and its tests only; a later feature wires it in. Add `pub fn load_for_config_at_ref(cfg: &MissionConfig, repo: &GitRepo, repo_root: &Path, base_ref: Option<&str>) -> Result<Option<Pack>, String>` to pack.rs.
- No packDir returns `Ok(None)`.
- An absolute packDir, or `base_ref == None`, behaves exactly like `load_for_config(cfg, repo_root)`. External packs stay as they are.
- For a repo-relative packDir:
  - Validate it with the same `validate_pack_relative_path` call.
  - If `<packDir>/pack.toml` is NOT tracked at base_ref, fall back to `load_for_config` (an untracked operator-owned pack, unchanged behaviour).
  - Otherwise, materialize the files tracked under `<packDir>/` at base_ref into a fresh temporary directory and load them with `Pack::load_with_trust(dir, StandardsTrust::RepoTracked)`.
  - Refuse a tracked symlink, with the same idiom as `load_at_ref`.
  - Apply the same post-load evaluator checks `load_for_config` applies. Factor them into a shared helper rather than duplicating them.
- If the returned `Pack` keeps any filesystem path that is used after loading, for example a directory for gate cwd or script resolution, make it point at `repo_root.join(packDir)` and not at the temp dir. Read the `Pack` struct to check. The temp dir must not need to outlive the call.
- Do not add a dependency. If `tempfile` is only a dev-dependency in crates/engine/Cargo.toml, reuse an existing engine temp-dir facility instead (grep for `tempdir` and `TempDir` in crates/engine/src).

TESTS. Inline in pack.rs's test module. Build a real git repo in a tempdir; see how the `flight_rules_contract_load_at_ref_*` tests in pack/standards.rs set one up.
1. `pack_at_base_ignores_working_tree_prompt_edit`: commit a pack (schema 3) with a worker prompt textFile containing "BASE PROMPT". Rewrite the file on disk to "EDITED PROMPT" without committing. The loader at the commit sha yields BASE PROMPT.
2. `pack_at_base_ignores_working_tree_gate_edit`: the same, with a gate renamed in pack.toml on disk. The loader yields the committed gate name and command.
3. `pack_at_base_absolute_pack_reads_disk`: an absolute packDir loads the on-disk content.
4. `pack_at_base_untracked_pack_reads_disk`: an untracked repo-relative pack falls back to the disk load.
5. `pack_at_base_refuses_tracked_symlink`: a symlink tracked inside the pack is an error.
Tests 1 and 2 must fail if the function simply delegates to load_for_config.

VERIFY, in this order. Commit as soon as the first passes. Filtered tests only; never the unfiltered lib suite.
1. `cargo test -p kranz-engine --lib -- pack_at_base_`
2. `cargo test -p kranz-engine --lib -- pack_contract_ flight_rules_pin_`
3. `cargo fmt --all`, then commit.
Do not change events.rs, types.rs or the Plan/StandardsPin schema. If you find that a schema change is unavoidable, stop and report blocked: that is a contract change request.

Done when:
- pack_at_base_ignores_working_tree_prompt_edit: an uncommitted edit to a tracked pack prompt file is invisible to the loader at the base sha
- pack_at_base_ignores_working_tree_gate_edit: an uncommitted pack.toml gate edit is invisible to the loader at the base sha
- pack_at_base_absolute_pack_reads_disk and pack_at_base_untracked_pack_reads_disk: absolute and untracked packs keep loading from disk
- pack_at_base_refuses_tracked_symlink: a tracked symlink inside the pack is refused
- Existing pack_contract_ and flight_rules_pin_ lib tests still pass; no new dependency is added

### 2.2 Wire base-ref pack loading into run start, role prompts and the final gate

Repo: kranz (Rust workspace). Crate: crates/engine.

CONTEXT. `pack::load_for_config_at_ref(cfg, repo: &GitRepo, repo_root, base_ref: Option<&str>)` now exists in crates/engine/src/pack.rs. For a tracked repo-relative packDir it loads the pack as committed at base_ref; for absolute or untracked packs it delegates to `load_for_config`. The mission's pinned base is `self.state.mission.base_sha: Option<String>`. It is set at plan approval, never re-resolved, and exported to sessions as KRANZ_BASE_SHA. Four call sites still use the live `pack::load_for_config(cfg, repo_root)`:
1. crates/engine/src/orchestrator.rs around line 3009, the run-start validation and 'pack contract: ... registered' decision.
2. crates/engine/src/runner.rs around line 1649, inside the worker spec builder (worker pack prompts). Callers pass `self.paths`; see orchestrator.rs around lines 3889, 3933 and 3957.
3. crates/engine/src/runner.rs around line 2024, inside the validator spec builder (validator-scrutiny and validator-functional pack prompts).
4. crates/engine/src/orchestrator/finalization.rs around line 515, the final gate's pack gates when there is no standards pin.

CHANGE. Switch all four to `load_for_config_at_ref` with the mission's base_sha. Thread `base_sha: Option<&str>` and a `&GitRepo` for the primary repo (`self.repo`, not the integration worktree) into the runner spec builders. Choose the smallest signature change that fits the existing argument style; a `GitRepo::open(repo_root)` inside the runner is acceptable if that matches the surrounding code. Leave `pack/evaluator.rs`'s internal `load_for_config` uses and every standards or evaluator path unchanged. Update the comments at each site to say the pack is read at the pinned base.

TEST. Add `pack_at_base_mission_branch_edit_ignored_by_gates_and_prompts` to crates/engine/tests/mission_test.rs, modelled on `pack_contract_gate_runs_and_prompt_reaches_worker` (around line 13888). That test uses an ABSOLUTE packDir; yours must use a tracked repo-relative one.
- In the test repo from `init_repo()`, commit `kpack/pack.toml` (schema 3, no standards) with:
  - one advisory gate named `base-gate`, command `true`;
  - a worker prompt whose text contains "BASE PACK MARKER".
- Use `test_cfg()` (Checkout mode) with `pack_dir: Some("kpack".into())` and approve the plan. In Checkout mode the primary checkout is now on the mission branch.
- Rewrite kpack/pack.toml so the gate is named `edited-gate` and the prompt says "EDITED PACK MARKER", and commit it with `raw_git`. This is the 'pack edited on the mission branch' case.
- Run with a worker that writes a deliverable file (so the delivery gate passes) and an orchestrator that judges complete.
- Assert:
  - the prompt the worker received contains "BASE PACK MARKER" and not "EDITED PACK MARKER" (inspect it the way the template test does);
  - the gate.result events name `base-gate` and never `edited-gate`.
The test must fail before your wiring change.

VERIFY, in this order. Commit as soon as the first passes. Filtered tests only; never the unfiltered lib suite or `cargo test --workspace`.
1. `cargo test -p kranz-engine --test mission_test -- pack_at_base_`
2. `cargo test -p kranz-engine --test mission_test -- pack_contract_`
3. `cargo test -p kranz-engine --lib -- pack_at_base_ pack_contract_`
4. `cargo check --workspace --all-targets`
5. `cargo fmt --all`, then commit.
Do not change events.rs, types.rs or the Plan schema, and do not edit docs.

Done when:
- pack_at_base_mission_branch_edit_ignored_by_gates_and_prompts: with a tracked repo-relative pack edited and committed on the mission branch after approval, the worker prompt carries the base_sha prompt text and the final gate runs the base_sha gate, never the edited one
- Run start, worker spec, validator spec and the final-gate fallback all load the pack through load_for_config_at_ref with the mission's base_sha
- Existing pack_contract_ mission_test and lib tests still pass
- cargo check --workspace --all-targets succeeds

### 2.3 Document the four trust-source changes

Repo: kranz. Documentation only; no code changes.

CONTEXT. This mission shipped four changes. Read the mission diff with `git diff $KRANZ_BASE_SHA.. -- crates/` to confirm the exact behaviour before writing.
(1) DELIVERY GATE: `final_gate` in crates/engine/src/orchestrator/finalization.rs still fails a mission with 0 non-meta commits in base_sha..HEAD. It now ALSO fails one whose net diff `git diff base_sha..HEAD`, excluding the mission-record files (`contract_sweep::is_mission_record_path`), is empty, so a commit plus its revert, or an --allow-empty commit, fails. Both checks run before any contract assertion.
(2) OPERATOR MESSAGES: `orchestrator.decision` gained an optional `consumedUserMessages` field. Engine-written decisions are record-only (0) and no longer clear queued operator messages. Only the consult and blocked-milestone orchestrator turns consume the messages their prompt showed. Legacy events without the field clear the queue as before.
(3) PLAN SOURCE: the orchestrator re-seed and the mission report take the approved plan from the latest plan.approved/plan.revised event in the sealed log. A differing plan.json is reported as a 'plan.json differs ... ignored' decision and not used.
(4) PACKS: a tracked repo-relative packDir is read at the pinned base_sha for run start, worker and validator pack prompts and the final gate's pack gates. Absolute and untracked packs still load from disk.

EDIT:
- AGENTS.md rule 8: state both delivery conditions; keep 'never defeat that gate'.
- docs/knowledge/decisions/inviolable-invariants.md, section 'A mission must deliver (empty-deliverable gate)', around lines 330-337: describe both checks. Optionally add one sentence that the approved plan is read from the sealed log, near the event-log section.
- docs/knowledge/validation/gates.md, around lines 640-649 (delivery gate), plus any pack-gate passage that says gates are read from the configured packDir.
- docs/knowledge/architecture/mission-pipeline.md, around line 389, if it describes the delivery gate as a commit count, plus any passage about operator messages being cleared by any decision.
- docs/notes/empty-deliverable-safety-net.md: add the net-diff check.
- docs/pack-contract.md, around lines 226-245: run start, role prompts and the final gate read a tracked repo-relative pack at base_sha; absolute and untracked packs are read from disk.
- CHANGELOG.md: add an entry only if the file keeps an Unreleased section; follow its existing style.

FRONT-MATTER CONVENTION (validators enforce it). For every note you edit under docs/knowledge/:
- set `last_verified` to the UTC date from `date -u +%F`;
- add every newly cited source file to `verified_against`;
- add a 'Rechecked <date> (UTC) ...' paragraph in the same style as the existing ones, saying what changed.
Because the invariants note changes, also add a matching 'Rechecked <date> (UTC)' line to docs/knowledge/lessons.md, saying no lesson entry changed, as that file does for earlier invariants rechecks. Keep the edits factual and short, and match the surrounding prose. Commit once all edits are done.

Done when:
- AGENTS.md rule 8 and the inviolable-invariants 'A mission must deliver' section describe both the commit-count and the net-diff conditions
- docs/pack-contract.md and gates.md say tracked repo-relative packs are read at base_sha for prompts and pack gates, with absolute and untracked packs read from disk
- Every edited docs/knowledge note has last_verified set to today's UTC date, newly cited files in verified_against and a 'Rechecked <date> (UTC)' paragraph; docs/knowledge/lessons.md has a matching recheck line
- No file outside docs/, AGENTS.md and CHANGELOG.md is changed by this feature
