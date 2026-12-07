# Mission plan — m-efb2ff

**Goal:** A milestone blocked only by the disk floor (typed block cause engine/disk) continues on the next `kranz run`, with no operator message, once re-measured free space on the worktree volume is at or above the floor; the engine records the measured free space and floor as a decision, consumes no fix cycle and respawns no worker, and every other blocked milestone keeps today's behaviour.

Branch `kranz/mission-m-efb2ff` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Commands** (1; each is a prefix, so `x` also allows `x <anything>`):
- `cargo run --locked --package kranz -- knowledge-refresh`

**Write paths** (8; glob patterns the mission may change):
- `crates/engine/src/orchestrator.rs`
- `crates/engine/src/orchestrator/**`
- `crates/engine/src/disk_footprint.rs`
- `crates/engine/src/escalation_metrics.rs`
- `crates/engine/src/block_context_tests.rs`
- `crates/engine/tests/mission_test.rs`
- `docs/knowledge/**`
- `CHANGELOG.md`

## Cost estimate

Estimated **$3.61 – $21.93** (expected ~$9.81). Rough estimate — live usage is authoritative; based on 68 completed mission(s).

Context-fit check (corpus p90 over 80 plan(s): 5446 chars / 25 files):
- **f-1-1** (Engine re-measures a disk-floor block on resume and unblocks it when the floor is met) — spec is 7534 chars (corpus p90: 5446)
- **f-1-2** (End-to-end mission tests for disk-floor resume) — spec is 6297 chars (corpus p90: 5446)
- **f-1-3** (Knowledge vault and changelog describe disk-floor resume) — spec points at 26 files (corpus p90: 25)

## Considered alternatives

**Chosen approach:** Check the typed block context from the flushed event log at the top of handle_blocked (mirroring the existing workspace-gate lift precedent), re-read free space with the existing probe against the live floor, and on success record a decision plus an engine/disk unblock; extend is_engine_lift so metrics stay honest. No contract-file or reducer change is needed because BlockCause::Disk is already recorded, and the existing runtime-patchable diskFloorBytes control path is the test seam.

Rejected shapes:
- **Fold the block context into Milestone state in types.rs and the reducer** — Touches a contract file and the reducer for information the log already holds; the log-read precedent (lift_gate_block) exists and survives restarts.
- **Re-enter validation_round directly from the blocked state without emitting an unblock** — Leaves no milestone.unblocked record, keeps mission status Blocked through the round, and breaks the block/unblock pairing projections rely on.
- **Add an injectable free-space probe as a test seam** — Adds production surface for tests only; lowering diskFloorBytes through the existing control inbox exercises the same comparison.
- **D-X2: keep the manual step and only reword the block reason to require kranz msg** — The operator already decided D-X1; the block cause is a repeatable measurement needing no judgement.

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** At least three new end-to-end mission tests named disk_floor_resume_* pass: (a) validation-boundary disk block clears on a resumed run with no user message and the validation round starts; (b) still below the floor on resume stays blocked and starts no session; (c) a block with another cause is not unblocked by this path.
  `cargo test -p kranz-engine --test mission_test disk_floor_resume_ 2>&1 | grep -E 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`
- **[a2]** At least five new engine lib tests named disk_floor_resume_* pass, covering the typed-cause check (reason text alone never qualifies), the engine-level clear and still-below paths of handle_blocked, another-cause block left alone, and the engine disk unblock not counted as an operator intervention.
  `cargo test -p kranz-engine --lib disk_floor_resume_ 2>&1 | grep -E 'test result: ok\. ([5-9]|[1-9][0-9]+) passed'`
- **[a3]** Anti-vacuity: the disk_floor_resume_ test filter matches nothing in the pre-mission tree, so it selects only the new tests.
  `test -z "$(git grep -l disk_floor_resume_ $KRANZ_BASE_SHA -- crates)"`
- **[a4]** All existing mission integration tests still pass (other blocked-milestone flows keep today's behaviour).
  `cargo test -p kranz-engine --test mission_test`
- **[a5]** Engine lib tests for the touched areas (disk footprint, escalation metrics, corpus export, provenance, block context, workspace gate, outcomes, block/unblock flows) still pass.
  `cargo test -p kranz-engine --lib -- escalation_metrics corpus_export provenance block_context workspace_gate disk_footprint disk_floor outcomes unblock blocked`
- **[a6]** The floor's default and how free space and the footprint are measured are unchanged: disk_preflight.rs and config.rs are byte-identical to base, and disk_footprint.rs only gains lines.
  `git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/disk_preflight.rs crates/engine/src/config.rs && test -z "$(git diff $KRANZ_BASE_SHA -- crates/engine/src/disk_footprint.rs | grep -E '^-[^-]')"`
- **[a7]** Contract files and the reducer are untouched (the typed disk cause already exists).
  `git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/types.rs crates/engine/src/events.rs crates/engine/src/reducer.rs`
- **[a8]** No file outside the engine sources, the mission integration test file, the knowledge vault, the changelog and mission records changed.
  `test -z "$(git diff --name-only $KRANZ_BASE_SHA | grep -vE '^(crates/engine/src/|crates/engine/tests/mission_test\.rs$|docs/knowledge/|CHANGELOG\.md$|\.kranz/)')"`
- **[a9]** Code is rustfmt-clean.
  `cargo fmt --all --check`
- **[a10]** The engine crate is clippy-clean with warnings denied.
  `cargo clippy -p kranz-engine --all-targets -- -D warnings`
- **[a11]** The knowledge vault reports no stale or unverifiable notes.
  `cargo run --locked --package kranz -- knowledge-refresh`
- **[a12]** The knowledge vault's mission-pipeline note and the CHANGELOG's Unreleased section accurately describe that a milestone whose latest block has the engine disk cause is re-measured on the next run and continues (with a recorded decision naming free space and floor) when free space is at or above the floor, while every other blocked milestone still waits for guidance. *(agent judgement)*
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a3] test -z "$(git grep -l disk_floor_resume_ $KRANZ_BASE_SHA -- crates)"; [a4] cargo test -p kranz-engine --test mission_test
base-expected-to-fail (benign): [a1] cargo test -p kranz-engine --test mission_test disk_floor_resume_ 2>&1 | grep -E 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'; [a2] cargo test -p kranz-engine --lib disk_floor_resume_ 2>&1 | grep -E 'test result: ok\. ([5-9]|[1-9][0-9]+) passed'
not linted (never run on the base): [a5] cargo test -p kranz-engine --lib -- escalation_metrics corpus_export provenance block_context workspace_gate disk_footprint disk_floor outcomes unblock blocked; [a6] git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/disk_preflight.rs crates/engine/src/config.rs && test -z "$(git diff $KRANZ_BASE_SHA -- crates/engine/src/disk_footprint.rs | grep -E '^-[^-]')"; [a7] git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/types.rs crates/engine/src/events.rs crates/engine/src/reducer.rs; [a8] test -z "$(git diff --name-only $KRANZ_BASE_SHA | grep -vE '^(crates/engine/src/|crates/engine/tests/mission_test\.rs$|docs/knowledge/|CHANGELOG\.md$|\.kranz/)')"; [a9] cargo fmt --all --check; [a10] cargo clippy -p kranz-engine --all-targets -- -D warnings; [a11] cargo run --locked --package kranz -- knowledge-refresh

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: FAIL
  [a5] cargo test filter `escalation_metrics` collides with an existing test at crates/cli/src/output.rs:2177 (`fn escalation_metrics_cli_json_round_trips_to_compute_value`) — the gate can pass on pre-existing tests with zero implementation; the filter must match ONLY the not-yet-written tests: `cargo test -p kranz-engine --lib -- escalation_metrics corpus_export provenance block_context workspace_gate disk_footprint disk_floor outcomes unblock blocked`
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a3] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `test -z "$(git grep -l disk_floor_resume_ $KRANZ_BASE_SHA -- crates)"`
  [a4] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo test -p kranz-engine --test mission_test`
- env-sensitive: PASS
- swallowed-output: PASS


## Milestone 1 — A disk-floor block clears itself on the next run

### 1.1 Engine re-measures a disk-floor block on resume and unblocks it when the floor is met

CONTEXT. Repo: Rust workspace, engine crate `crates/engine` (package `kranz-engine`). A milestone that hits the disk floor is blocked with `EventKind::MilestoneBlocked { block_context: Some(BlockContext::engine(BlockCause::Disk)), .. }` at two sites in `crates/engine/src/orchestrator.rs`: milestone start (~line 3335) and the top of `validation_round` (~line 6423). Today `handle_blocked` (~line 3549) returns `Ok(Some(MissionStatus::Blocked))` whenever `self.state.pending_user_messages` is empty, so a disk-floor block never clears on `kranz run` even after the operator frees space. Fix that, for the disk cause ONLY.

PRECEDENT TO MIRROR: `lift_gate_block` and `latest_block_is_gate_owned` in `crates/engine/src/workspace_gate.rs` (~lines 168 and 546) read the flushed event log (`self.log.flush()?; EventLog::read_events(&self.paths.events_file())?`) and decide from the latest block/unblock of the milestone.

CHANGES.
1. `crates/engine/src/disk_footprint.rs` — ADDITIVE ONLY: do not modify or delete ANY existing line (a contract assertion fails if a single existing line is removed or changed; do not change DEFAULT_DISK_FLOOR_BYTES, measure_tree, check_floor, effective_floor, floor_block_reason, footprint_summary or their tests). Add:
   a. `pub(crate) fn latest_block_is_disk_floor(events: &[Event], milestone_id: &str) -> bool`: walk events in reverse; the first `MilestoneBlocked` or `MilestoneUnblocked` for this milestone decides. A block returns true ONLY when `block_context == Some(BlockContext::engine(BlockCause::Disk))`. A block with `None` context (legacy) or any other context returns false WHATEVER its reason text says — never match reason text. An unblock returns false. No matching event returns false.
   b. `pub(crate) fn floor_cleared_summary(milestone_id: &str, free_bytes: Option<u64>, floor_bytes: u64) -> String` producing `disk floor cleared at {milestone_id}: {free} free, at or above the {floor} floor; resuming` and `pub(crate) fn floor_still_below_summary(milestone_id: &str, free_bytes: Option<u64>, floor_bytes: u64) -> String` producing `disk floor still reached at {milestone_id}: {free} free, below the {floor} floor; staying blocked`, using `render_bytes` and the word `unknown` when free is None. These must NOT start with `disk footprint at ` (existing tests count decisions by that prefix).
2. `crates/engine/src/orchestrator.rs` `handle_blocked(mi)`: BEFORE the existing `pending_user_messages.is_empty()` check, add: milestone_id = milestones[mi].id; flush the log and read events as lift_gate_block does; if `disk_footprint::latest_block_is_disk_floor(&events, &milestone_id)`: path = `self.active_repo().root()`; free = `disk_preflight::available_bytes(path)`; floor = `disk_footprint::effective_floor(self.state.config.disk_floor_bytes)`; cleared = `floor == 0 || matches!(free, Some(f) if f >= floor)` (unmeasurable free space with a positive floor stays blocked). Build detail JSON `{"milestoneId", "worktreePath", "freeBytes" (number or null), "floorBytes", "cleared"}` (serde_json::json!(..).to_string()).
   - cleared: `self.emit_decision(&floor_cleared_summary(..), Some(detail))?;` then `self.emit(EventKind::MilestoneUnblocked { block_context: Some(BlockContext::engine(BlockCause::Disk)), milestone_id, reason: <same summary text>, validator_guidance: self.state.mission.milestones[mi].validator_guidance.clone() })?;` (carry existing guidance forward — the reducer replaces guidance with whatever the unblock carries) and `return Ok(None);`. The run loop then continues from where it blocked: a validation-boundary block re-enters validation_round (milestone is Active with no next feature); a start-boundary block runs the first feature.
   - not cleared: `self.emit_decision(&floor_still_below_summary(..), Some(detail))?;` then FALL THROUGH to the existing code unchanged (no messages → Blocked; queued messages → today's consult path).
   Do NOT call record_disk_footprint or measure_tree here, do NOT start any session, do NOT emit FixFeatureCreated, do NOT touch fix_cycles. Every non-disk block keeps exactly today's behaviour.
3. `crates/engine/src/escalation_metrics.rs` `is_engine_lift` (~line 230): make `Some(context)` return true for `context.is_workspace_gate() || *context == BlockContext::engine(BlockCause::Disk)`; update its doc comment. It is shared by escalation metrics, corpus_export.rs and provenance.rs, so an engine-written disk unblock is no longer counted as an operator intervention. Do not change `types.rs`, `events.rs`, `reducer.rs`, `config.rs`, or `disk_preflight.rs`.

TESTS (lib, every name MUST start with `disk_floor_resume_`; no existing test name contains that string). Write them first:
 T1 in disk_footprint.rs tests: `disk_floor_resume_latest_block_reads_the_typed_cause` — synthetic events (see the `blocked`/`ev` helpers in workspace_gate.rs tests for how to build Events): Disk-context block → true; None-context block whose reason is `disk floor reached at ms-1 validation: ...` → false; FixCycleCap-context block with that same disk reason text → false; Disk block followed by an unblock → false; Disk block on ms-2 only → false for ms-1.
 T2 in escalation_metrics.rs tests: `disk_floor_resume_engine_disk_unblock_is_not_an_operator_intervention` — is_engine_lift true for engine/Disk, false for OPERATOR and for engine/FixCycleCap; `mission_interventions` over a log with a disk-context unblock counts operator_unblocks 0, and with an OPERATOR-context unblock counts 1 (model events on existing tests in that file ~line 1121).
 T3–T5 in orchestrator.rs `mod tests`, `#[cfg(unix)] #[tokio::test]`, modelled exactly on `disk_floor_breached_only_at_validation_blocks_the_milestone` (~line 12180: lessons_test_repo, MockBackend::with_scripts(vec![]), MissionEngine::create, push an Active ms-1 with start_sha, set floor, call validation_round(0)):
  T3 `disk_floor_resume_validation_block_clears_when_the_floor_is_met`: floor Some(u64::MAX) → validation_round(0) blocks; then `engine.state.config.disk_floor_bytes = Some(1)`; `engine.handle_blocked(0).await` returns Ok(None); milestone status Active; log has MilestoneUnblocked ms-1 with Some(BlockContext::engine(BlockCause::Disk)); an OrchestratorDecision whose summary starts `disk floor cleared at ms-1` with detail JSON freeBytes a number >= 1 and floorBytes == 1; no WorkerSpawned; fix_cycles == 0.
  T4 `disk_floor_resume_still_below_floor_stays_blocked`: same block, floor left at u64::MAX; handle_blocked returns Ok(Some(MissionStatus::Blocked)); no MilestoneUnblocked; a decision starting `disk floor still reached at ms-1` with floorBytes == u64::MAX; no WorkerSpawned.
  T5 `disk_floor_resume_other_cause_is_left_alone`: emit `MilestoneBlocked { block_context: Some(BlockContext::engine(BlockCause::FixCycleCap)), reason: "disk floor reached at ms-1 validation: fake" }` directly via engine.emit with floor Some(0); handle_blocked returns Ok(Some(Blocked)); no MilestoneUnblocked and no decision starting `disk floor`.

VERIFY, in priority order; COMMIT as soon as (1) passes, then continue:
 1. `cargo test -p kranz-engine --lib disk_floor_resume_` (must show 5 passed)
 2. `cargo test -p kranz-engine --lib -- disk_footprint escalation_metrics block_context workspace_gate corpus_export provenance`
 3. `cargo fmt --all` then `cargo clippy -p kranz-engine --all-targets -- -D warnings`
Do not run workspace-wide cargo commands and never run `cargo test -p kranz-engine --test backend_claude_test`. Do not edit docs or mission_test.rs (other features own them).

Done when:
- `cargo test -p kranz-engine --lib disk_floor_resume_` runs and passes at least 5 tests (T1–T5)
- latest_block_is_disk_floor is true only for a latest block with context engine/Disk; a None-context or other-context block with disk-floor reason text is false
- handle_blocked on a disk-cause block with free space at/above the floor emits a decision with freeBytes and floorBytes, then MilestoneUnblocked with context engine/Disk, starts no session and leaves fix_cycles unchanged
- handle_blocked on a disk-cause block still below the floor records a decision with the figures and returns Blocked without unblocking
- is_engine_lift is true for engine/Disk so mission_interventions does not count the disk unblock as an operator unblock
- `git diff` of crates/engine/src/disk_footprint.rs against the base shows only added lines; types.rs, events.rs, reducer.rs, config.rs and disk_preflight.rs are unchanged

### 1.2 End-to-end mission tests for disk-floor resume

CONTEXT. The previous feature changed `handle_blocked` in `crates/engine/src/orchestrator.rs`: when a milestone's latest block has context `BlockContext::engine(BlockCause::Disk)`, the engine re-reads free space on the next run; if free >= the live `diskFloorBytes` floor (or floor 0) it records an `orchestrator.decision` whose summary starts `disk floor cleared at <ms>` (detail JSON keys milestoneId, worktreePath, freeBytes, floorBytes, cleared) and emits `MilestoneUnblocked` with context engine/Disk, then continues; otherwise it records a decision starting `disk floor still reached at <ms>` and stays blocked. Your job: add THREE end-to-end tests to `crates/engine/tests/mission_test.rs` ONLY (edit no other file). Every test name MUST start with `disk_floor_resume_` (no existing test uses that string). Annotate each `#[cfg(unix)] #[tokio::test(flavor = "multi_thread")]` and start with `if !setup() { return; } let (_dir, root) = init_repo();` like the neighbours.

HELPERS ALREADY IN mission_test.rs (read them, do not reinvent): `test_cfg()` (~line 207: skip_scrutiny and skip_functional true, Checkout isolation, disk_floor_bytes Some(0)), `simple_plan(features, contract)`, `make_engine(&backend, &root, cfg)`, `worker_pass()`, `orch_script(vec![..])`, `dirty_tree_commit_as_is()`, `judgement("complete", "")`, `fix_features(1)`, `validator_with(json!([..]))`, `no_lesson()`, `read_log(&paths)`, `TEST_TIMEOUT`, `control::enqueue(&paths, &ControlCommand::ConfigChange { patch })`, `MissionEngine::resume(backend_dyn, &root, &mission_id, LockForce::No)` followed by `engine.seed_worker_auth_verdict_for_test(AuthVerdict::Inconclusive)`. MODEL FILES: the existing test `disk_footprint_floor_above_free_space_blocks_the_milestone` (~line 15630) for a disk block, and the two-phase resume test whose comment says `Phase 1: block at the fix-cycle cap` (~lines 4780–4884) for block → drop → enqueue → resume → run. Mock scripts are consumed in SESSION-START order. `MockBackend::observe_start(|spec| ..)` runs a callback as each session starts. `diskFloorBytes` is runtime-patchable from the control inbox. `FeatureCompleted.commits` entries are "sha subject" strings if you inspect them.

TEST A `disk_floor_resume_validation_block_clears_and_validation_starts_without_a_message`.
 Phase 1: cfg = `MissionConfig { skip_functional: false, ..test_cfg() }` (one validator per round, floor Some(0)). backend1 = with_scripts(vec![worker_pass(), orch_script(vec![dirty_tree_commit_as_is(), judgement("complete", "")])]). make_engine, `approve_plan(simple_plan(1, vec![]))`, clone paths and mission_id, then `backend1.observe_start(move |_| ..)` which, ONCE (AtomicBool), enqueues ConfigChange patch `json!({"diskFloorBytes": u64::MAX})` (if that patch is refused, use `1u64 << 60`). The first session is the worker, so the floor is raised after milestone start and trips only at validation. run → assert MissionStatus::Blocked; assert a MilestoneBlocked for ms-1 with `Some(BlockContext::engine(BlockCause::Disk))` whose reason contains `ms-1 validation`; assert no validator WorkerSpawned yet. drop(engine).
 Phase 2: enqueue ConfigChange `json!({"diskFloorBytes": 1})`; enqueue NO Msg. backend2 = with_scripts(vec![validator_with(json!([])), orch_script(vec![no_lesson()])]) (expected order: the validation round's validator starts first, the orchestrator only for the completion lesson; if the run reports a script mismatch, print `backend2.started_specs()` roles and adjust the ORDER only). resume + seed auth verdict, run → assert MissionStatus::Complete. From read_log: block_seq = seq of the ms-1 MilestoneBlocked; assert a MilestoneUnblocked for ms-1 after block_seq with context engine/Disk; assert an OrchestratorDecision between them whose summary starts `disk floor cleared at ms-1` and whose detail parses as JSON with freeBytes a u64 >= 1 and floorBytes == 1; assert NO `EventKind::UserMessage` anywhere in the log; assert a MilestoneValidating for ms-1 after the unblock followed by a WorkerSpawned with role ValidatorScrutiny or ValidatorFunctional; assert no WorkerSpawned with role Worker after block_seq; assert no FixFeatureCreated; assert `engine.state().mission.milestones[0].fix_cycles == 0` (read state before dropping).

TEST B `disk_floor_resume_still_below_floor_stays_blocked_and_starts_no_session`.
 Phase 1: cfg = `MissionConfig { disk_floor_bytes: Some(u64::MAX), ..test_cfg() }`, backend1 = with_scripts(vec![]); approve simple_plan(1, vec![]); run → Blocked (start-boundary disk block). drop.
 Phase 2: no control commands; backend2 = Arc::new(MockBackend::with_scripts(vec![])); resume, run → assert Blocked; assert `backend2.started_specs().is_empty()`; assert no MilestoneUnblocked and no WorkerSpawned anywhere in the log; assert a decision after the block whose summary starts `disk floor still reached at ms-1` with detail floorBytes == u64::MAX and freeBytes a number.

TEST C `disk_floor_resume_other_block_cause_is_not_unblocked`.
 Phase 1: copy phase 1 of the fix-cycle-cap resume test exactly: cfg `MissionConfig { skip_functional: false, max_fix_cycles_per_milestone: 1, ..test_cfg() }`; scripts worker_pass(), orch_script(vec![dirty_tree_commit_as_is(), judgement("complete", ""), fix_features(1), dirty_tree_commit_as_is(), judgement("complete", ""), fix_features(1)]), validator_with(finding), worker_pass(), validator_with(finding) with the same `finding` JSON; run → Blocked; assert the ms-1 block's context is NOT `Some(BlockContext::engine(BlockCause::Disk))`. drop.
 Phase 2: enqueue ConfigChange `json!({"diskFloorBytes": 1})` (floor clearly met), NO Msg; backend2 empty; resume, run → Blocked; assert backend2.started_specs() is empty; assert no MilestoneUnblocked; assert no decision whose summary starts `disk floor cleared`.

VERIFY, in priority order; COMMIT as soon as (1) passes:
 1. `cargo test -p kranz-engine --test mission_test disk_floor_resume_` (must show 3 passed)
 2. `cargo fmt --all` then `cargo clippy -p kranz-engine --all-targets -- -D warnings`
Do not run the whole mission_test binary repeatedly, never run workspace-wide cargo, never run backend_claude_test. If a test fails because the ENGINE behaves differently from the CONTEXT above, do not change engine code: report it in knownGaps with the failing assertion.

Done when:
- `cargo test -p kranz-engine --test mission_test disk_floor_resume_` runs and passes exactly the 3 new tests
- Test A: after a validation-boundary disk block and a lowered floor, a resumed run with no UserMessage records a 'disk floor cleared at ms-1' decision with freeBytes and floorBytes, unblocks with context engine/Disk, starts a validator, spawns no Worker, creates no fix feature, keeps fix_cycles 0 and completes
- Test B: still below the floor, the resumed run returns Blocked, starts no session (started_specs empty), emits no unblock and records a 'disk floor still reached at ms-1' decision
- Test C: a fix-cycle-cap block is not unblocked by a resumed run with the floor met and no message, and no session starts

### 1.3 Knowledge vault and changelog describe disk-floor resume

CONTEXT. Earlier features changed `crates/engine/src/orchestrator.rs` (`handle_blocked`), added helpers to `crates/engine/src/disk_footprint.rs`, extended `is_engine_lift` in `crates/engine/src/escalation_metrics.rs`, and added tests. New behaviour: at the top of each run, a milestone whose latest block has the typed cause engine/disk (never matched by reason text) is re-measured: if free space on the worktree volume is at or above the live `diskFloorBytes` floor (or the floor is 0), the engine records an `orchestrator.decision` naming free space and floor, emits `milestone.unblocked` with block context engine/disk, and continues from the boundary that blocked (validation re-runs, or the first feature starts) without a fix cycle or worker respawn; otherwise it records the current figures and stays blocked. Every other block still waits for guidance (`kranz msg`). The engine disk unblock is not counted as an operator intervention. This feature edits DOCS ONLY: `docs/knowledge/**` and `CHANGELOG.md`. Do not edit any code or test.

TASKS.
1. `docs/knowledge/architecture/mission-pipeline.md`: the run-loop paragraph (~line 377) says `A Blocked milestone waits for guidance`. Rewrite that sentence to describe the disk-floor exception above, keeping the rest. Read the code to confirm before writing.
2. Front matter convention (enforced by validators): for EVERY note under docs/knowledge whose `verified_against` cites a file this mission changed (find them: `grep -rln -e 'crates/engine/src/orchestrator.rs' -e 'crates/engine/src/disk_footprint.rs' -e 'crates/engine/src/escalation_metrics.rs' -e 'crates/engine/tests/mission_test.rs' docs/knowledge` — expect at least architecture/mission-pipeline.md, validation/gates.md, glossary.md, decisions/inviolable-invariants.md): set `last_verified` to the UTC date from `date -u +%F` (may be a day ahead of local time) and add a `Rechecked <date> (UTC) against ...` paragraph after the front matter, in the style of the existing ones, saying what changed and whether the note's statements still hold (update any statement that became false, e.g. a glossary entry implying every block needs guidance). In mission-pipeline.md also add `crates/engine/src/disk_footprint.rs` and `crates/engine/src/escalation_metrics.rs` to `verified_against` if absent.
3. `CHANGELOG.md`: under `## Unreleased`, add one entry (match neighbouring style, e.g. `- Fixed: ...`) saying a milestone blocked by the disk floor now continues on the next `kranz run` once free space is back at or above `diskFloorBytes`, with an engine decision recording the figures; other blocks are unchanged.
4. Run `cargo run --locked --package kranz -- knowledge-refresh` (report-only; exits 1 on stale/unverifiable notes). Fix whatever it flags — rechecking one note can make notes that cite it stale (e.g. docs/knowledge/lessons.md citing inviolable-invariants.md) — and re-run until it exits 0.

VERIFY, in priority order; commit as soon as (1) exits 0:
 1. `cargo run --locked --package kranz -- knowledge-refresh`
 2. `git diff --name-only` shows only docs/knowledge/** and CHANGELOG.md changed by you.

Done when:
- `cargo run --locked --package kranz -- knowledge-refresh` exits 0
- mission-pipeline.md's run-loop text states that a disk-cause block is re-measured on the next run and continues when free space is at or above the floor, while other blocks wait for guidance
- every note citing orchestrator.rs, disk_footprint.rs, escalation_metrics.rs or mission_test.rs has last_verified set to the UTC date and a matching 'Rechecked <date> (UTC)' paragraph
- CHANGELOG.md's Unreleased section has an entry describing the disk-floor resume behaviour
- no file outside docs/knowledge/** and CHANGELOG.md is changed by this feature
