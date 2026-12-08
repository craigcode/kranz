# Mission plan — m-4a7065

**Goal:** At milestone start and at the top of each validation round, when buildOutputDirs is non-empty, the active repo is this mission's own integration worktree, and measured free space is below diskFloorBytes + buildOutputMarginBytes, the engine removes the configured build output with the existing build_output::remove_build_output step before the footprint record and floor check, and records one orchestrator.decision with each directory's outcome and bytes plus free space before and after.

Branch `kranz/mission-m-4a7065` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Write paths** (8; glob patterns the mission may change):
- `crates/engine/src/orchestrator.rs`
- `crates/engine/src/orchestrator/**`
- `crates/engine/src/build_output.rs`
- `crates/engine/src/disk_footprint.rs`
- `crates/engine/tests/mission_test.rs`
- `docs/config-composition.md`
- `CHANGELOG.md`
- `docs/knowledge/**`

## Cost estimate

Estimated **$4.50 – $27.13** (expected ~$12.15). Rough estimate — live usage is authoritative; based on 69 completed mission(s).

Context-fit check (corpus p90 over 82 plan(s): 5487 chars / 25 files):
- **f-1-1** (Reclaim configured build output at both milestone boundaries, with a free-space test seam) — spec is 6799 chars (corpus p90: 5487)

## Considered alternatives

**Chosen approach:** One milestone with four features: engine wiring plus seam and engine tests, separate end-to-end mission tests (lesson m-e7b464), docs, and a separate knowledge freshness pass (lesson m-7ecb5a). Every assertion is scoped to the single milestone, so nothing can come due before the work that satisfies it exists, which is the failure that blocked m-a3eef5. It reuses the existing removal step unchanged and calls it only at the two existing boundary measurement points, as the operator decided in D-X1.

Rejected shapes:
- **Two milestones: engine wiring and tests first, then docs** — Adds a second full validation round (workspace clippy and tests, a cold snapshot build) for docs that only describe the first milestone's code, with no extra integration checkpoint worth tagging
- **Also reclaim in handle_blocked when resuming a disk-floor block** — Would let a block clear without a later boundary, but the scoping answer limits removal to the two existing boundary points, so it is left as a documented known limit
- **Bound growth by pointing CARGO_TARGET_DIR elsewhere or by changing how workers and contract commands build** — Changes the agent build environment and worker behaviour, which the positioning freeze forbids, and a shared target crosses mission isolation

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** Engine tests cover both milestone boundaries. Configured build output in the mission's own integration worktree is removed when probed free space is below floor + margin, and the following floor check sees the post-removal state, so no engine/disk block follows when space is recovered. Nothing is removed at exactly floor + margin or above, when buildOutputDirs is empty, when the active repo is not the mission's own integration worktree, or when free space cannot be measured. A reclaim whose entries are all skipped still records one decision.
  `out=$(cargo test -p kranz-engine --lib build_output_boundary_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a2]** End to end: a worktree-mode mission with a large gitignored target/ and low free space (through the test seam) passes the next boundary without an engine/disk block, and the event log records target removed with its bytes. A file outside the worktree, reachable through a symlink inside target/ or through a configured entry that is itself a symlink, survives. With no configured directories nothing is removed and the milestone blocks on the floor as before.
  `out=$(cargo test -p kranz-engine --test mission_test build_output_cleanup_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a3]** Anti-vacuity: neither new test-name prefix existed at the mission base, and at HEAD there are at least 8 build_output_boundary_ engine tests and at least 3 build_output_cleanup_ mission tests, so the a1/a2 filters match only new tests.
  `! git grep -qE 'build_output_(boundary|cleanup)_' $KRANZ_BASE_SHA -- crates && n1=$(git grep -hE 'fn build_output_boundary_' HEAD -- crates/engine/src | grep -c .) && n2=$(git grep -hE 'fn build_output_cleanup_' HEAD -- crates/engine/tests/mission_test.rs | grep -c .) && printf 'boundary=%s cleanup=%s\n' "$n1" "$n2" && [ "$n1" -ge 8 ] && [ "$n2" -ge 3 ]`
- **[a4]** The existing disk footprint, disk floor and disk-floor resume tests are kept: the set of disk_f* test names is the same as at the mission base, and they all pass in both the engine library and the mission test binary.
  `b_names=$(git grep -hoE 'fn disk_f[a-z0-9_]+' $KRANZ_BASE_SHA -- crates | sort); h_names=$(git grep -hoE 'fn disk_f[a-z0-9_]+' HEAD -- crates | sort); [ "$b_names" = "$h_names" ] || { printf 'disk_f test set changed\n'; exit 1; }; out1=$(cargo test -p kranz-engine --lib disk_f 2>&1); rc1=$?; printf '%s\n' "$out1"; out2=$(cargo test -p kranz-engine --test mission_test disk_f 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc1" -eq 0 ] && [ "$rc2" -eq 0 ] && printf '%s\n' "$out1" | grep -qE 'test result: ok\. [1-9]' && printf '%s\n' "$out2" | grep -qE 'test result: ok\. [1-9]'`
- **[a5]** Positioning freeze: worker/validator prompts, the agent build environment and the event schema are unchanged.
  `git diff --stat --exit-code $KRANZ_BASE_SHA -- crates/engine/src/prompts.rs crates/engine/src/agent_env.rs crates/engine/src/events.rs`
- **[a6]** The workspace is formatted and clippy-clean.
  `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings`
- **[a7]** The full workspace test suite passes, excluding the sandbox-incompatible process_tree tests.
  `cargo test --workspace -- --skip=process_tree`
- **[a8]** The knowledge vault is fresh: knowledge-refresh reports no stale or unverifiable note.
  `cargo run --locked --package kranz -- knowledge-refresh`
- **[a9]** The feature is documented: docs/config-composition.md names buildOutputDirs and buildOutputMarginBytes, CHANGELOG.md gains an entry naming buildOutputDirs, and the mission-pipeline, inviolable-invariants and gates knowledge notes each gain a line about build output.
  `grep -nE 'buildOutputDirs' docs/config-composition.md && grep -nE 'buildOutputMarginBytes' docs/config-composition.md && git diff $KRANZ_BASE_SHA -- CHANGELOG.md | grep -E '^\+.*buildOutputDirs' && for f in docs/knowledge/architecture/mission-pipeline.md docs/knowledge/decisions/inviolable-invariants.md docs/knowledge/validation/gates.md; do git diff $KRANZ_BASE_SHA -- "$f" | grep -iE '^\+.*build output' || exit 1; done`
- **[a10]** docs/knowledge/decisions/inviolable-invariants.md says plainly that the engine may now delete files without per-action human consent, and states every limit: only operator-configured buildOutputDirs entries; only inside the mission's own integration worktree (worktree isolation), never the primary checkout, another mission's worktree, a validator snapshot or a shared cache; never a symlinked entry or parent, never by following a symlink, never a directory holding git-tracked files; only at milestone start or the top of a validation round, with no session running; only when measured free space is below diskFloorBytes + buildOutputMarginBytes; always recorded as an orchestrator.decision. docs/config-composition.md, CHANGELOG.md and the knowledge notes describe what the code actually does, including that a disk-floor resume does not itself reclaim. *(agent judgement)*
- **[a11]** In the mission diff, build-output removal is reachable only from the milestone-start and validation-round boundary points, before the footprint record and floor check: not per feature, per command, in the parallel batch, in handle_blocked/resume or at the final gate. It calls build_output::remove_build_output unchanged (no loosened symlink, tracked-file or confinement rules), and the own-worktree check fails closed: nothing is removed in checkout mode or when a path cannot be canonicalised. *(agent judgement)*
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a4] b_names=$(git grep -hoE 'fn disk_f[a-z0-9_]+' $KRANZ_BASE_SHA -- crates | sort); h_names=$(git grep -hoE 'fn disk_f[a-z0-9_]+' HEAD -- crates | sort); [ "$b_names" = "$h_names" ] || { printf 'disk_f test set changed\n'; exit 1; }; out1=$(cargo test -p kranz-engine --lib disk_f 2>&1); rc1=$?; printf '%s\n' "$out1"; out2=$(cargo test -p kranz-engine --test mission_test disk_f 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc1" -eq 0 ] && [ "$rc2" -eq 0 ] && printf '%s\n' "$out1" | grep -qE 'test result: ok\. [1-9]' && printf '%s\n' "$out2" | grep -qE 'test result: ok\. [1-9]'; [a5] git diff --stat --exit-code $KRANZ_BASE_SHA -- crates/engine/src/prompts.rs crates/engine/src/agent_env.rs crates/engine/src/events.rs; [a6] cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
base-expected-to-fail (benign): [a1] out=$(cargo test -p kranz-engine --lib build_output_boundary_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a2] out=$(cargo test -p kranz-engine --test mission_test build_output_cleanup_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a3] ! git grep -qE 'build_output_(boundary|cleanup)_' $KRANZ_BASE_SHA -- crates && n1=$(git grep -hE 'fn build_output_boundary_' HEAD -- crates/engine/src | grep -c .) && n2=$(git grep -hE 'fn build_output_cleanup_' HEAD -- crates/engine/tests/mission_test.rs | grep -c .) && printf 'boundary=%s cleanup=%s\n' "$n1" "$n2" && [ "$n1" -ge 8 ] && [ "$n2" -ge 3 ]; [a7] cargo test --workspace -- --skip=process_tree
not linted (never run on the base): [a8] cargo run --locked --package kranz -- knowledge-refresh; [a9] grep -nE 'buildOutputDirs' docs/config-composition.md && grep -nE 'buildOutputMarginBytes' docs/config-composition.md && git diff $KRANZ_BASE_SHA -- CHANGELOG.md | grep -E '^\+.*buildOutputDirs' && for f in docs/knowledge/architecture/mission-pipeline.md docs/knowledge/decisions/inviolable-invariants.md docs/knowledge/validation/gates.md; do git diff $KRANZ_BASE_SHA -- "$f" | grep -iE '^\+.*build output' || exit 1; done

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: PASS
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a4] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `b_names=$(git grep -hoE 'fn disk_f[a-z0-9_]+' $KRANZ_BASE_SHA -- crates | sort); h_names=$(git grep -hoE 'fn disk_f[a-z0-9_]+' HEAD -- crates | sort); [ "$b_names" = "$h_names" ] || { printf 'disk_f test set changed\n'; exit 1; }; out1=$(cargo test -p kranz-engine --lib disk_f 2>&1); rc1=$?; printf '%s\n' "$out1"; out2=$(cargo test -p kranz-engine --test mission_test disk_f 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc1" -eq 0 ] && [ "$rc2" -eq 0 ] && printf '%s\n' "$out1" | grep -qE 'test result: ok\. [1-9]' && printf '%s\n' "$out2" | grep -qE 'test result: ok\. [1-9]'`
  [a5] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `git diff --stat --exit-code $KRANZ_BASE_SHA -- crates/engine/src/prompts.rs crates/engine/src/agent_env.rs crates/engine/src/events.rs`
  [a6] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings`
- env-sensitive: PASS
- swallowed-output: FAIL
  [a4] captures `$b_names` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `b_names=$(git grep -hoE 'fn disk_f[a-z0-9_]+' $KRANZ_BASE_SHA -- crates | sort); h_names=$(git grep -hoE 'fn disk_f[a-z0-9_]+' HEAD -- crates | sort); [ "$b_names" = "$h_names" ] || { printf 'disk_f test set changed\n'; exit 1; }; out1=$(cargo test -p kranz-engine --lib disk_f 2>&1); rc1=$?; printf '%s\n' "$out1"; out2=$(cargo test -p kranz-engine --test mission_test disk_f 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc1" -eq 0 ] && [ "$rc2" -eq 0 ] && printf '%s\n' "$out1" | grep -qE 'test result: ok\. [1-9]' && printf '%s\n' "$out2" | grep -qE 'test result: ok\. [1-9]'`
  [a4] captures `$h_names` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `b_names=$(git grep -hoE 'fn disk_f[a-z0-9_]+' $KRANZ_BASE_SHA -- crates | sort); h_names=$(git grep -hoE 'fn disk_f[a-z0-9_]+' HEAD -- crates | sort); [ "$b_names" = "$h_names" ] || { printf 'disk_f test set changed\n'; exit 1; }; out1=$(cargo test -p kranz-engine --lib disk_f 2>&1); rc1=$?; printf '%s\n' "$out1"; out2=$(cargo test -p kranz-engine --test mission_test disk_f 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc1" -eq 0 ] && [ "$rc2" -eq 0 ] && printf '%s\n' "$out1" | grep -qE 'test result: ok\. [1-9]' && printf '%s\n' "$out2" | grep -qE 'test result: ok\. [1-9]'`


## Milestone 1 — Build output is reclaimed at milestone boundaries before the floor blocks

### 1.1 Reclaim configured build output at both milestone boundaries, with a free-space test seam

Rust workspace; crate kranz-engine (crates/engine). Wire the existing build-output removal step into the orchestrator. Read first: crates/engine/src/build_output.rs (remove_build_output, git_tracked_file_count, render_removals, RemovalOutcome), crates/engine/src/disk_footprint.rs (effective_floor, effective_build_output_margin, render_bytes, footprint_summary), and in crates/engine/src/orchestrator.rs: record_disk_footprint (~line 968-1005), the milestone-start block in run() (~3312-3342), handle_blocked's disk-floor resume (~3549-3581), validation_round's top (~6434-6460), setup_mission_worktree (~5357), mission_worktree_path and legacy_mission_worktree_path (~9129, ~9353), active_root/active_repo (~782-795).

Implement:
1. Free-space seam. Add a MissionEngine field `free_space_probe: Arc<dyn Fn(&Path) -> Option<u64> + Send + Sync>`, initialised to `Arc::new(disk_preflight::available_bytes)` in BOTH constructors (the struct literals around lines 591 and 737, next to grant_request_timeout_override). Add `#[doc(hidden)] pub fn set_free_space_probe(&mut self, probe: impl Fn(&Path) -> Option<u64> + Send + Sync + 'static)` next to set_grant_request_timeout. Replace the two `disk_preflight::available_bytes(&path)` calls (record_disk_footprint and handle_blocked) with the probe. Default behaviour must not change.
2. `fn active_tree_is_own_integration_worktree(&self) -> bool`: true only if self.active_tree is Some, canonicalize(active_root()) succeeds, it equals the canonicalised mission_worktree_path(&self.paths.repo_root, mission id) or the canonicalised legacy_mission_worktree_path(mission id) (skip whichever fails to canonicalise), and it does not equal canonicalize(self.paths.repo_root). Any failure means false.
3. `fn reclaim_build_output(&mut self, milestone_id: &str, boundary: &str) -> Result<()>`. Return Ok without emitting anything unless ALL hold: config.build_output_dirs non-empty; active_tree_is_own_integration_worktree(); probe(active_root) is Some(free) and free < effective_floor(config.disk_floor_bytes).saturating_add(effective_build_output_margin(config.build_output_margin_bytes)). Then call build_output::remove_build_output(root, &dirs, &|d| build_output::git_tracked_file_count(self.active_repo(), d)) (clone what you need to satisfy the borrow checker), re-probe free space, and emit exactly ONE decision through self.emit_decision. Summary: `build output reclaimed at {milestone_id} {boundary}: {free before} free before, {free after} free after (floor {floor}, margin {margin}); {render_removals(..)}` with figures from disk_footprint::render_bytes (after-free may be None: render `unknown`). Detail JSON (serde_json::json!, to_string): boundary, milestoneId, worktreePath, freeBeforeBytes, freeAfterBytes, floorBytes, marginBytes, removals: array of objects {dir, outcome} where outcome is one of removed | absent | skipped-symlink | skipped-not-directory | skipped-tracked | skipped-invalid | failed, plus bytes and complete for removed, trackedFiles for skipped-tracked, reason for skipped-invalid and failed. Emit it even when every entry was skipped.
4. Call reclaim_build_output(&milestone_id, "start") right after the MilestoneStarted emit and before record_disk_footprint at milestone start, and reclaim_build_output(&milestone_id, "validation") right after MilestoneValidating and before record_disk_footprint in validation_round. Nowhere else (not per feature, the parallel batch, handle_blocked or the final gate). To make the start boundary testable, move the existing start block (MilestoneStarted emit, reclaim, footprint, floor block) into a method such as `fn begin_milestone(&mut self, mi: usize) -> Result<bool>` returning true when it blocked; run() calls it and `continue`s on true. Same events in the same order as before.
5. Update build_output.rs's module doc, which says it is not wired in, to name the two boundary call sites.
Do NOT change build_output.rs's removal rules, events.rs, prompts.rs, agent_env.rs or types.rs. Do not add, rename or edit any test whose name starts with disk_f.

Tests: in orchestrator.rs's #[cfg(test)] module, every name starting `build_output_boundary_`. Model them on disk_floor_breached_only_at_validation_blocks_the_milestone (~line 12211: lessons_test_repo(), MissionEngine::create, push a Milestone, call validation_round(0)). For worktree mode: before MissionEngine::create commit a `.gitignore` containing `target/` to the test repo; set worker_isolation: WorkerIsolation::Worktree; `let (p, r) = engine.setup_mission_worktree().unwrap(); engine.active_tree = Some((p.clone(), r));`; write files under p/target. Call engine.teardown_mission_worktree() at the end so no temp directory is left behind (CI fails on temp leftovers). Use floor 10 GiB and margin 5 GiB, and set a probe that returns 1 GiB while <worktree>/target exists and 100 GiB otherwise unless a test says otherwise. At least these 10:
- build_output_boundary_validation_removes_when_free_is_within_the_margin: target removed; a `build output reclaimed at ms-1 validation` decision whose detail has removals[0] dir target, outcome removed, bytes > 0, freeBeforeBytes = 1 GiB, freeAfterBytes = 100 GiB; it comes before the `disk footprint at ms-1 validation` decision; no MilestoneBlocked with engine/disk.
- build_output_boundary_validation_keeps_output_at_floor_plus_margin (probe returns exactly 15 GiB) and build_output_boundary_validation_keeps_output_above_floor_plus_margin (20 GiB): target intact, no reclaimed decision.
- build_output_boundary_validation_no_configured_dirs_removes_nothing: dirs empty, probe 1 GiB: target intact, no reclaimed decision, MilestoneBlocked with BlockContext::engine(BlockCause::Disk) as before.
- build_output_boundary_validation_never_cleans_a_non_worktree_checkout: Checkout isolation, active_tree None, gitignored target/ in the primary checkout, dirs [target], probe 1 GiB: intact, no reclaimed decision.
- build_output_boundary_validation_unmeasurable_free_space_removes_nothing: probe returns None.
- build_output_boundary_records_a_decision_when_every_entry_is_skipped: dirs [keep, missing] where keep holds a committed tracked file: decision emitted with outcomes skipped-tracked and absent; keep intact.
- build_output_boundary_start_removes_when_free_is_within_the_margin, build_output_boundary_start_keeps_output_at_or_above_floor_plus_margin, build_output_boundary_start_never_cleans_a_non_worktree_checkout: the same through begin_milestone (decision summary `build output reclaimed at ms-1 start`).

Verification, in priority order. Commit as soon as step 1 passes, then continue:
1. cargo test -p kranz-engine --lib build_output_boundary_
2. cargo test -p kranz-engine --lib disk_f
3. cargo fmt --all, then cargo clippy -p kranz-engine --all-targets -- -D warnings

Done when:
- With buildOutputDirs [target], the mission's own integration worktree active, and probed free space below floor + margin, validation_round and the milestone-start boundary remove target/ before the footprint record, and no engine/disk block follows when the post-removal probe is above the floor
- The reclaim is recorded as exactly one orchestrator.decision starting `build output reclaimed at <ms> <boundary>:` whose detail has freeBeforeBytes, freeAfterBytes, floorBytes, marginBytes and removals with dir, outcome and bytes
- Nothing is removed and no reclaimed decision is emitted when free space is exactly floor + margin or above
- Nothing is removed when buildOutputDirs is empty, and the existing floor block still happens
- Nothing is removed in checkout mode (active repo is the primary checkout)
- Nothing is removed when the probe returns None
- A reclaim whose entries are all skipped (tracked, absent) still emits one decision listing each outcome
- At least 8 tests named build_output_boundary_* exist and pass; cargo test -p kranz-engine --lib disk_f still passes with no disk_f test added, renamed or edited
- The free-space probe defaults to disk_preflight::available_bytes and is used by record_disk_footprint and the disk-floor resume re-measure

### 1.2 End-to-end mission tests for build-output reclaim

Add end-to-end tests to crates/engine/tests/mission_test.rs. This feature only adds tests. If a test exposes a real engine bug, fix it minimally in crates/engine/src/orchestrator.rs and say so in your report. Do not edit any existing test, and do not add or rename tests whose names start with disk_f.

Engine behaviour (from the previous feature; read reclaim_build_output and begin_milestone in crates/engine/src/orchestrator.rs first to confirm the names): MissionEngine::set_free_space_probe(impl Fn(&Path) -> Option<u64> + Send + Sync + 'static) is doc-hidden pub. At milestone start and at the top of each validation round, when config.build_output_dirs is non-empty, the active repo is the mission's own integration worktree (worker_isolation: WorkerIsolation::Worktree) and probe free space < disk floor + build_output_margin_bytes, the engine removes those dirs and emits one orchestrator.decision whose summary starts `build output reclaimed at {ms} {boundary}:`. Its detail JSON has removals (array of {dir, outcome, bytes, ...}; outcome removed or skipped-symlink etc.), freeBeforeBytes and freeAfterBytes.

Scaffolding to COPY, not reinvent: the helper disk_decisions (~line 15386), disk_footprint_records_the_integration_worktree_in_worktree_mode (~15563, a worktree-mode mission that completes with scripts [worker_pass(), orch_script(vec![dirty_tree_commit_as_is(), judgement("complete", ""), no_lesson()])]), disk_footprint_floor_above_free_space_blocks_the_milestone (~15630, how a MilestoneBlocked with BlockContext::engine(BlockCause::Disk) is found) and the disk_floor_resume_* tests (~15718-16100, for a mission that blocks at the validation boundary and its script order). Use the same script ordering. FeatureCompleted.commits entries are "sha subject" strings. The mission id is engine.mission_id() after approve_plan, and the integration worktree is kranz_engine::orchestrator::mission_worktree_path(&root, &mission_id).

Common setup (all three tests #[cfg(unix)]): after init_repo(), commit a `.gitignore` containing `target/` and `linked` (no trailing slash, so it also matches a symlink) to the repo root, using the same git helper other tests in this file use. Config: MissionConfig { worker_isolation: WorkerIsolation::Worktree, disk_floor_bytes: Some(10 GiB), build_output_margin_bytes: Some(5 GiB), build_output_dirs: ..., ..test_cfg() }. The ms-1 worker must leave a gitignored `target/debug/big.bin` of at least 4 MiB in its session cwd (the integration worktree), plus a symlink `target/escape` pointing at a separate tempfile::tempdir() holding keep.txt. Use MockScript::writes_file (check whether it can be chained for several files) and/or MockBackend::observe_start(|spec| ...) to create the directories and symlinks (std::os::unix::fs::symlink) in the worker session's cwd. Probe: Some(1 GiB) while <integration worktree>/target exists, otherwise Some(100 GiB). Free space at ms-1 start is therefore high, and low at ms-1 validation.

Tests (names MUST start with build_output_cleanup_ so `cargo test -p kranz-engine --test mission_test build_output_cleanup_` runs exactly these):
1. build_output_cleanup_reclaims_target_and_passes_the_boundary_without_a_floor_block: build_output_dirs ["target"]. The mission gets past ms-1 validation (Complete with the completing script) with no MilestoneBlocked carrying engine/disk. The log has a `build output reclaimed at ms-1 validation` decision whose removals entry for target has outcome removed and bytes >= 4 MiB, and the outside keep.txt still exists.
2. build_output_cleanup_never_removes_outside_the_worktree_through_a_symlink: build_output_dirs ["target", "linked"], where the worker also creates `linked` in the worktree as a symlink to a second outside tempdir holding keep2.txt. After the run, target is reported removed, linked is reported skipped-symlink, and both outside dirs with keep.txt and keep2.txt exist.
3. build_output_cleanup_no_configured_dirs_removes_nothing_and_blocks_on_the_floor: build_output_dirs empty. Status Blocked, a MilestoneBlocked for ms-1 with BlockContext::engine(BlockCause::Disk), no `build output reclaimed` decision, and the `disk footprint at ms-1 validation` decision's worktreeBytes >= 4 MiB (target/ was still there). Leave no temp directory behind: follow how the blocked disk_floor_resume tests clean up.

Verification, in priority order. Commit as soon as step 1 passes:
1. cargo test -p kranz-engine --test mission_test build_output_cleanup_
2. cargo test -p kranz-engine --test mission_test disk_f
3. cargo fmt --all, then cargo clippy -p kranz-engine --all-targets -- -D warnings

Done when:
- A worktree-mode mission with a >= 4 MiB gitignored target/ and low probed free space passes ms-1 validation with no engine/disk block, and the event log records target removed with bytes >= 4 MiB
- A file outside the worktree reachable through a symlink inside target/ survives the removal
- A configured entry that is a symlink to an outside directory is reported skipped-symlink and its target directory and file survive
- With no configured build directories no reclaimed decision is recorded, target/ is still measured in the footprint, and the milestone blocks with engine/disk as before
- All three tests are selected by the filter build_output_cleanup_ and pass; existing disk_f mission tests still pass

### 1.3 Document build-output reclaim in config docs, changelog and knowledge notes

Documentation only. First read reclaim_build_output, active_tree_is_own_integration_worktree and the two boundary call sites in crates/engine/src/orchestrator.rs, plus crates/engine/src/build_output.rs, crates/engine/src/disk_footprint.rs and docs/notes/build-output-growth.md (the D-X1 design note; do not edit it). Describe only what the code actually does. Check the CONFIG_TRUST_RULES entries for buildOutputDirs and buildOutputMarginBytes in crates/engine/src/config.rs to confirm operator-only status and the PatchClass. Do not edit any code.

1. docs/config-composition.md: directly after the diskFloorBytes bullet (~line 325), add bullets for `buildOutputDirs` and `buildOutputMarginBytes` in the same style. Cover: worktree-relative directories, default empty (feature off); operator-only, refused from the project layer, set in ~/.kranz/config.json or patched on a running mission with POST /api/missions/<id>/control and body {"kind":"config-change","patch":{"buildOutputDirs":["target"]}}; entry validation (relative, no ., .., empty parts); margin default 15 GiB (disk_footprint::DEFAULT_BUILD_OUTPUT_MARGIN_BYTES). The trigger: at milestone start and the top of a validation round, only in worktree isolation for the mission's own integration worktree, when measured free space is below diskFloorBytes + margin (so with a 0 floor, below the margin alone), before the footprint record and floor check. Where free space cannot be measured (e.g. non-Unix hosts) nothing is removed. The safety rules (no symlink followed or removed, directories holding git-tracked files skipped, nothing outside the worktree) and the one orchestrator.decision per reclaim. The cost: the next build is cold. Known limit: a milestone already blocked on the disk floor is only re-measured on resume, not reclaimed; the reclaim runs at the next boundary.
2. CHANGELOG.md: one `- Added:` entry at the top of ## Unreleased, in the style of the existing entries. It must contain the literal text `buildOutputDirs`.
3. Knowledge notes. Each must gain at least one added line containing the phrase `build output`. In the same commit, update each note's front matter: add crates/engine/src/build_output.rs and crates/engine/src/disk_footprint.rs to verified_against if absent, set last_verified to the UTC date from `date -u +%F`, and add a `Rechecked <that date> (UTC) against ...` paragraph as the first body paragraph, like the existing ones.
   - docs/knowledge/architecture/mission-pipeline.md: near the existing disk-floor text (~lines 58 and 394), describe the build output reclaim step at the two boundaries, its conditions, ordering and recorded decision.
   - docs/knowledge/decisions/inviolable-invariants.md: say plainly that the engine may now delete files without per-action human consent, and list every limit: only operator-configured buildOutputDirs entries; only inside the mission's own integration worktree in worktree isolation, never the primary checkout, another mission's worktree, a validator snapshot or a shared cache; never a symlinked entry or parent and never through a symlink; never a directory holding git-tracked files; only at milestone start or the top of a validation round with no session running; only when measured free space is below diskFloorBytes + buildOutputMarginBytes; always recorded as an orchestrator.decision with bytes and free space before and after. State that this widens what the engine may do under operator configuration and that no other invariant changed.
   - docs/knowledge/validation/gates.md: no gate, gate order or verdict changed; at both boundaries the floor check now runs after any build output reclaim, so it measures the post-removal free space.
   - docs/knowledge/glossary.md only if you add a term such as "build output reclaim" (then apply the same front-matter rules).
Commit when the edits are done. Then run `cargo run --locked --package kranz -- knowledge-refresh` once and report its output. A separate feature runs the full freshness loop, so do not spend many turns on it here, but fix any problem in the notes you edited.

Done when:
- docs/config-composition.md documents buildOutputDirs and buildOutputMarginBytes: defaults, operator-only status, the runtime patch form, the trigger and its conditions, the safety rules and the resume limit
- CHANGELOG.md has an Unreleased `Added:` entry containing buildOutputDirs
- mission-pipeline.md, inviolable-invariants.md and gates.md each gain a line containing `build output`, a dated `Rechecked <UTC date> (UTC)` paragraph, last_verified set to the UTC date, and build_output.rs and disk_footprint.rs in verified_against
- inviolable-invariants.md states plainly that the engine may delete files without per-action consent and lists every limit
- No file outside docs/config-composition.md, CHANGELOG.md and docs/knowledge/** is changed

### 1.4 Knowledge vault freshness pass

Make `cargo run --locked --package kranz -- knowledge-refresh` exit 0 after this mission's code and docs changes. Touch only files under docs/knowledge/. Do not change any note's substance beyond what is needed.

Background: knowledge notes under docs/knowledge/ have front matter with last_verified and verified_against. This mission changed crates/engine/src/orchestrator.rs, crates/engine/src/build_output.rs and crates/engine/tests/mission_test.rs, and the previous feature edited mission-pipeline.md, inviolable-invariants.md and gates.md (possibly glossary.md). Any note that cites a changed path, or cites a note that was just rechecked (for example docs/knowledge/lessons.md citing inviolable-invariants.md), can now be reported stale.

Steps:
1. Run `cargo run --locked --package kranz -- knowledge-refresh` (add `--json` if you want a structured list) and read which notes are stale or unverifiable, and why.
2. For each stale note: read the cited change (`git log -p` on the cited path since the note's last_verified date), confirm the note's claims still hold, set last_verified to the UTC date from `date -u +%F`, and add a short `Rechecked <date> (UTC) against <what changed>: ...` paragraph as the first body paragraph, in the style of the existing ones. If a claim no longer holds, correct it minimally and say so in that paragraph.
3. Re-run knowledge-refresh. Rechecking one note can make notes that cite it stale. Repeat until it exits 0. Commit after each round of edits.
Verification: `cargo run --locked --package kranz -- knowledge-refresh` exits 0. Report its final output.

Done when:
- cargo run --locked --package kranz -- knowledge-refresh exits 0
- Every note touched in this feature carries a new dated `Rechecked <UTC date> (UTC)` paragraph and last_verified equal to that UTC date
- No file outside docs/knowledge/ is changed by this feature
