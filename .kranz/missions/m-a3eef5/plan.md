# Mission plan — m-a3eef5

**Goal:** When the mission integration worktree's operator-configured build output is why free space is close to the disk floor, the engine removes that output at a milestone boundary before the floor blocks, and records what it removed. An ordinary mission on this repository then finishes without reaching the floor.

Branch `kranz/mission-m-a3eef5` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Write paths** (8; glob patterns the mission may change):
- `crates/engine/src/**`
- `crates/engine/tests/**`
- `crates/cli/**`
- `crates/server/src/**`
- `docs/notes/build-output-growth.md`
- `docs/config-composition.md`
- `docs/knowledge/**`
- `CHANGELOG.md`

## Cost estimate

Estimated **$7.22 – $43.58** (expected ~$19.51). Rough estimate — live usage is authoritative; based on 69 completed mission(s).

Context-fit check (corpus p90 over 81 plan(s): 5487 chars / 25 files):
- **f-1-3** (Symlink-safe, worktree-confined build-output removal primitive) — spec points at 29 files (corpus p90: 25)
- **f-2-1** (Reclaim build output at the two milestone boundaries, with a free-space test seam) — spec is 5590 chars (corpus p90: 5487)

## Considered alternatives

**Chosen approach:** D-X1 as the operator decided. A small, symlink-safe removal step, a config-driven trigger at the two existing boundary measurement points, and end-to-end tests in a separate feature. The growth finding (contract commands and worker builds accumulating artefacts in the integration worktree's target/) points at that single directory, so removing it when free space nears the floor addresses the cause without touching how workers build.

Rejected shapes:
- **D-X2: remove configured build output at every milestone boundary regardless of free space** — Predictable, but every milestone pays a cold rebuild (~50 min of contract commands in this repo) even with plenty of disk
- **D-X3: never delete, only warn at a margin above the floor** — Keeps the engine non-destructive but does not limit growth, so ordinary missions still block and need hand cleanup
- **Point CARGO_TARGET_DIR at a shared or per-mission target outside the worktree, or reduce distinct cargo invocations** — Changes how workers and contract commands build, which the positioning freeze forbids, and a shared target crosses mission isolation

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** The operator-only config keys `buildOutputDirs` (list of worktree-relative directories, default empty) and `buildOutputMarginBytes` (default 15 GiB when unset) parse and round-trip. They are refused from the project config layer, the operator can patch them on a running mission, and entries that are absolute, empty, `.` or contain `..` are refused with an error naming the key.
  `out=$(cargo test -p kranz-engine --lib build_output_config_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a2]** The removal step deletes a configured real directory inside the worktree and reports its bytes. It never removes or follows anything outside the worktree: a configured entry that is a symlink, an entry under a symlinked parent component, or a symlink inside the directory pointing outside leaves the outside target intact. It skips and reports a directory containing git-tracked files. With no configured directories it removes nothing.
  `out=$(cargo test -p kranz-engine --lib build_output_removal_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a3]** At milestone start and at the top of a validation round, the engine removes the configured build output in the mission's own integration worktree only when measured free space is below floor + margin. It does so before the floor check and records an orchestrator.decision naming each removed path, the bytes recovered, and free space before and after. It removes nothing when free space is at or above floor + margin, when no directories are configured, or when the active repo is not the mission's own integration worktree.
  `out=$(cargo test -p kranz-engine --lib build_output_boundary_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a4]** End to end: a worktree-mode mission whose worker leaves a large gitignored `target/` reaches the next boundary without a disk-floor block when free space (via the test seam) is low while `target/` exists. The event log records the removal, and a file outside the worktree reachable through a symlink inside `target/` survives. With no configured directories the same setup removes nothing and blocks on the floor as before.
  `out=$(cargo test -p kranz-engine --test mission_test build_output_cleanup_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a5]** Anti-vacuity: none of the new test-name prefixes existed at the mission base, so every test the a1-a4 filters match is new, and the end-to-end mission tests exist at HEAD.
  `! git grep -qE 'build_output_(config|removal|boundary|cleanup)_' $KRANZ_BASE_SHA -- crates && git grep -qE 'fn build_output_cleanup_' HEAD -- crates/engine/tests/mission_test.rs && git grep -qE 'fn build_output_removal_' HEAD -- crates/engine/src`
- **[a6]** The existing disk-footprint and disk-floor behaviour (records, floor block, resume when space returns) is unchanged: its library and mission tests still pass.
  `out1=$(cargo test -p kranz-engine --lib disk_f 2>&1); rc1=$?; printf '%s\n' "$out1"; out2=$(cargo test -p kranz-engine --test mission_test disk_f 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc1" -eq 0 ] && [ "$rc2" -eq 0 ] && printf '%s\n' "$out1" | grep -qE 'test result: ok\. [1-9]' && printf '%s\n' "$out2" | grep -qE 'test result: ok\. [1-9]'`
- **[a7]** Positioning freeze: worker/validator prompts, the agent build environment and the event schema are unchanged.
  `git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/prompts.rs crates/engine/src/agent_env.rs crates/engine/src/events.rs`
- **[a8]** The workspace is formatted and clippy-clean.
  `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings`
- **[a9]** The full workspace test suite passes (excluding the sandbox-incompatible process_tree tests).
  `cargo test --workspace -- --skip process_tree`
- **[a10]** docs/notes/build-output-growth.md names where the build-output growth comes from, backed by the m-3d0d9a figures: the integration worktree's own target/ grows mostly from contract commands run there between boundaries. It says why validator snapshots, per-feature worktrees and the contract home are not the persistent source, states the D-X1 design and its rebuild cost, and the design matches what the code does. *(agent judgement)*
- **[a11]** Build output is removed only from the two milestone-boundary points (milestone start, top of the validation round), never while a worker or validator session is running. Removal only ever touches paths inside the mission's own integration worktree, never the primary checkout, another mission's worktree, a validator snapshot or a shared cache. *(agent judgement)*
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a6] out1=$(cargo test -p kranz-engine --lib disk_f 2>&1); rc1=$?; printf '%s\n' "$out1"; out2=$(cargo test -p kranz-engine --test mission_test disk_f 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc1" -eq 0 ] && [ "$rc2" -eq 0 ] && printf '%s\n' "$out1" | grep -qE 'test result: ok\. [1-9]' && printf '%s\n' "$out2" | grep -qE 'test result: ok\. [1-9]'; [a7] git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/prompts.rs crates/engine/src/agent_env.rs crates/engine/src/events.rs; [a8] cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
base-expected-to-fail (benign): [a1] out=$(cargo test -p kranz-engine --lib build_output_config_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a2] out=$(cargo test -p kranz-engine --lib build_output_removal_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a3] out=$(cargo test -p kranz-engine --lib build_output_boundary_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a4] out=$(cargo test -p kranz-engine --test mission_test build_output_cleanup_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a5] ! git grep -qE 'build_output_(config|removal|boundary|cleanup)_' $KRANZ_BASE_SHA -- crates && git grep -qE 'fn build_output_cleanup_' HEAD -- crates/engine/tests/mission_test.rs && git grep -qE 'fn build_output_removal_' HEAD -- crates/engine/src; [a9] cargo test --workspace -- --skip process_tree

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: FAIL
  [a9] cargo test filter `process_tree` collides with an existing test at crates/engine/src/command_exec.rs:3554 (`fn shell_command_timeout_kills_the_whole_process_tree`) — the gate can pass on pre-existing tests with zero implementation; the filter must match ONLY the not-yet-written tests: `cargo test --workspace -- --skip process_tree`
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a6] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `out1=$(cargo test -p kranz-engine --lib disk_f 2>&1); rc1=$?; printf '%s\n' "$out1"; out2=$(cargo test -p kranz-engine --test mission_test disk_f 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc1" -eq 0 ] && [ "$rc2" -eq 0 ] && printf '%s\n' "$out1" | grep -qE 'test result: ok\. [1-9]' && printf '%s\n' "$out2" | grep -qE 'test result: ok\. [1-9]'`
  [a7] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/prompts.rs crates/engine/src/agent_env.rs crates/engine/src/events.rs`
  [a8] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings`
- env-sensitive: PASS
- swallowed-output: PASS


## Milestone 1 — Growth source recorded and safe build-output removal available

### 1.1 Design note: where mission build output grows and the D-X1 fix

Write a new design note at docs/notes/build-output-growth.md (docs only; touch no code). Look at existing notes in docs/notes/ (e.g. docs/notes/contract-standard-gates.md) for tone and structure. Do NOT edit any file under docs/knowledge/ in this feature.

Content the note must carry (the evidence below was gathered from the m-3d0d9a event log during planning; quote these figures):

1. Problem. Ticket `mission-build-footprint-growth` added a footprint record at each milestone boundary (`record_disk_footprint` in crates/engine/src/orchestrator.rs, called at milestone start and at the top of each validation round) and the disk floor (`diskFloorBytes`, default 5 GiB, crates/engine/src/disk_footprint.rs). These report growth and block the mission; they do not limit growth. On 2026-12-06 m-3d0d9a (3 milestones, 8 features) measured its integration worktree at 25 MiB (ms-1 start), 13.5 GiB (ms-1 validation), 24.4 GiB (ms-2 start), 27.5 GiB (ms-2 validation), 34.5 GiB (ms-3 start), 40.9 GiB (ms-3 validation, 4.4 GiB free, blocked on the 5 GiB floor). 31 GiB of that was the worktree's `target/`. After the operator deleted target/ by hand the next measurement was 25.4 MiB with 35.5 GiB free, and the mission finished. m-5d208e (2 milestones) fell from 28 GiB to 11 GiB free by ms-1 validation.

2. Finding: where the growth comes from. Address each candidate the ticket named:
   - Contract commands / several build configurations (the main source): between the ms-1 validation record (13.5 GiB) and ms-2 start (24.4 GiB) no feature worker built anything. The engine ran 15 contract commands in the integration worktree, among them `cargo test -p kranz-engine --lib ...`, `cargo test -p kranz --test cli_test ...`, `cargo test -p kranz-server --test server_test ...`, `cargo test -p kranz-engine --test event_log_test ...`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` (a15 took 397 s). Each distinct package/target selection resolves a different feature set and clippy produces check-mode metadata, so each adds its own artefact set to the same target/. Workers' own builds add the rest during feature runs (25 MiB to 13.5 GiB in ms-1).
   - Incremental artefacts: they live under the same target/debug/incremental and are part of the same directory, so the same fix covers them. No per-subdirectory breakdown was recorded; say so honestly.
   - Validator snapshots: created under the primary checkout's `.kranz/missions/<id>/runs/validator-snapshot-*` (crates/engine/src/validator_snapshot.rs). With target/ above the 2 GiB plain-copy cap and no clonefile/reflink, the snapshot starts with an empty target/ and rebuilds cold (m-3d0d9a seq 651/691 `validation.snapshot` events: `targetTier: fresh`, 'target/ is 24 GiB'). They are discarded after each round, so their space is transient, not the persistent growth.
   - Per-feature worktrees (`parallel_worktree_path`, `kranz-wt-<ns>-<mission>-<feature>` under the temp dir) are separate directories, not part of the measured 31 GiB.
   - Contract home (`.kranz/missions/<id>/runs/contract-home`) holds HOME/TMPDIR and the cargo cache for contract commands. Nothing points CARGO_TARGET_DIR at it in the mission path, so it has no target/ of its own there.
   Conclusion: the persistent growth is the integration worktree's own target/, so the fix targets that directory.

3. Decision D-X1 (operator decided 2026-12-06). New operator-only config keys: `buildOutputDirs` (worktree-relative directories that count as build output, default empty = feature off; this repository's value is `["target"]`, set by the operator in the global config layer `~/.kranz/config.json`, because like `diskFloorBytes` the project layer may not set it) and `buildOutputMarginBytes` (default 15 GiB). The operator can patch both on a running mission through the config-change control. At milestone start and at the top of each validation round, before the floor check: if the active repo is the mission's own integration worktree (workerIsolation = worktree), directories are configured, and measured free space is below floor + margin, the engine removes each configured directory and records an orchestrator.decision listing each removed path with bytes, plus free space before and after. Then it measures and checks the floor as before.

4. Safety rules. Entries must be relative with no `..`, `.`, empty or absolute parts. Removal never follows symlinks: a symlinked entry or parent component is skipped. A directory containing any git-tracked file is skipped and reported, so a misconfigured `src` cannot leave deletions a later worker might commit. Nothing outside the mission's own integration worktree is ever touched: not the primary checkout, other missions' worktrees, validator snapshots or the cargo cache. Removal never runs while a worker or validator session is running.

5. Cost and limits. The next build after a removal is cold (much slower). Transient validator-snapshot growth is out of scope. Worker prompts and how workers build are unchanged (positioning freeze). Rejected alternatives: D-X2 (remove at every boundary: every milestone pays a cold rebuild) and D-X3 (warn only: does not limit growth).

Commit the note as soon as it is written. Verification: `test -f docs/notes/build-output-growth.md` and re-read it once against the list above.

Done when:
- docs/notes/build-output-growth.md exists and quotes the m-3d0d9a per-boundary worktree sizes and the 13.5 GiB to 24.4 GiB growth across the ms-1 validation round's contract commands
- The note addresses each candidate source (build configurations/contract commands, incremental artefacts, validator snapshots, per-feature worktrees, contract home) and concludes the persistent growth is the integration worktree's target/
- The note states the D-X1 design: the `buildOutputDirs` and `buildOutputMarginBytes` keys and their defaults, the trigger (free < floor + margin), the two boundaries, the recorded decision, the safety rules and the cold-rebuild cost
- No file outside docs/notes/build-output-growth.md is changed by this feature

### 1.2 Operator-only config keys buildOutputDirs and buildOutputMarginBytes

Add two operator-only config keys to the Kranz engine (Rust workspace; crate kranz-engine at crates/engine).

Where things live:
- `MissionConfig` is in crates/engine/src/types.rs. See `disk_floor_bytes` around line 1853-1860 (`#[serde(default, skip_serializing_if = "Option::is_none")] pub disk_floor_bytes: Option<u64>`) and its `Default` impl entry around line 1965. The config uses camelCase serde names.
- Trust rules are the `CONFIG_TRUST_RULES` table in crates/engine/src/config.rs (around lines 540-574). `diskFloorBytes` is declared with `ConfigTrustRule::operator_only("diskFloorBytes", PatchClass::Runtime, "...")`: refused from the project layer (`.kranz/config.json`), runtime-patchable by the operator through the `config-change` control. Its tests are `disk_footprint_floor_key_is_refused_from_the_project_layer` and `disk_footprint_floor_key_is_runtime_patchable_by_the_operator` in config.rs (around line 3101-3127); copy their shape.
- crates/engine/tests/config_trust_test.rs (around line 54) enumerates trust-rule keys with tuples like `("diskFloorBytes".to_owned(), true, true)`. Add the new keys there so that test keeps passing.

Add:
1. `pub build_output_dirs: Vec<String>` (serde `buildOutputDirs`, `#[serde(default, skip_serializing_if = "Vec::is_empty")]`). Doc comment: worktree-relative directories that count as regenerable build output for the mission integration worktree; empty (default) means the engine never removes anything; operator-only.
2. `pub build_output_margin_bytes: Option<u64>` (serde `buildOutputMarginBytes`, `#[serde(default, skip_serializing_if = "Option::is_none")]`). Doc comment: margin above the disk floor; when free space is below floor + margin at a milestone boundary the engine removes the configured build output; operator-only.
3. Both keys get `ConfigTrustRule::operator_only(..., PatchClass::Runtime, <reason>)` entries.
4. In crates/engine/src/disk_footprint.rs add `pub const DEFAULT_BUILD_OUTPUT_MARGIN_BYTES: u64 = 15 * 1024 * 1024 * 1024;` and `pub fn effective_build_output_margin(configured: Option<u64>) -> u64` (configured value or the default). Do NOT apply a default in `config::load`. The feature is off unless `buildOutputDirs` is non-empty.
5. Validation: an entry of `buildOutputDirs` is refused with an `EngineError::Config` whose message names `buildOutputDirs` and the offending entry if it is empty, absolute (starts with `/` or `\\` or has a Windows drive prefix), or has any `..` or `.` component or an empty component (e.g. `a//b`), or contains a NUL. Apply the validation wherever a loaded config is finalised (`config::load` / the layer-merge path) AND on the runtime config-change patch path (find the merge function the `disk_footprint_floor_key_is_runtime_patchable_by_the_operator` test calls). Put the validation function where the later removal feature can reuse it, e.g. `pub fn validate_build_output_dirs(dirs: &[String]) -> Result<()>` in config.rs.
6. If any crate outside crates/engine (e.g. crates/cli, crates/server) builds `MissionConfig` with an exhaustive struct literal (no `..Default::default()`), add the new fields there so the workspace compiles.

Tests (all names MUST start with `build_output_config_`, placed in config.rs's `#[cfg(test)]` module so `cargo test -p kranz-engine --lib build_output_config_` runs them):
- `build_output_config_keys_round_trip`: JSON with both keys deserialises to the fields and serialises back; default config has empty dirs and None margin; `effective_build_output_margin(None)` == 15 GiB, `Some(7)` == 7.
- `build_output_config_keys_are_refused_from_the_project_layer`: both keys refused from the project layer, error names the key.
- `build_output_config_keys_are_runtime_patchable_by_the_operator`.
- `build_output_config_rejects_unsafe_entries`: `""`, `"/abs"`, `"../x"`, `"a/../b"`, `"."`, `"a//b"` each refused naming `buildOutputDirs`; `"target"` and `"build/out"` accepted.

Verification, in priority order. Commit as soon as step 1 passes, then continue:
1. `cargo test -p kranz-engine --lib build_output_config_`
2. `cargo test -p kranz-engine --test config_trust_test`
3. `cargo test -p kranz-engine --lib disk_footprint_floor_key`
4. `cargo fmt --all` then `cargo clippy -p kranz-engine --all-targets -- -D warnings`
Do not edit crates/engine/src/prompts.rs, agent_env.rs or events.rs.

Done when:
- `buildOutputDirs` and `buildOutputMarginBytes` deserialise into MissionConfig and default to empty / None
- Both keys are refused from the project config layer with an error naming the key
- Both keys are accepted on the operator runtime config-change patch path
- Unsafe `buildOutputDirs` entries (empty, absolute, `..`, `.`, empty component) are refused with an error naming `buildOutputDirs`; `target` and `build/out` are accepted
- effective_build_output_margin(None) is 15 GiB
- config_trust_test still passes with the new keys listed

### 1.3 Symlink-safe, worktree-confined build-output removal primitive

Create a new module crates/engine/src/build_output.rs (register it in crates/engine/src/lib.rs next to `disk_footprint`). It provides the pure removal step the orchestrator will call later. Do NOT wire it into the orchestrator in this feature.

Reuse the existing no-follow technique: crates/engine/src/disk_footprint.rs uses `cap_std::fs::Dir::open_ambient_dir` on a parent plus `cap_fs_ext::DirExt::open_dir_nofollow` for each child, and `measure_tree(path, WalkLimits) -> TreeSize { bytes, complete }` measures a tree without following symlinks. Use `disk_footprint::measure_tree` with `disk_footprint::MILESTONE_WALK_LIMITS` to size a directory before removing it.

API (adjust names if needed, keep semantics):
```rust
pub struct BuildOutputRemoval { pub dir: String, pub outcome: RemovalOutcome }
pub enum RemovalOutcome {
    Removed { bytes: u64, complete: bool },   // size measured before removal
    Absent,                                   // nothing at that path
    SkippedSymlink,                           // entry or a parent component is a symlink
    SkippedNotDirectory,
    SkippedTracked { tracked_files: usize },  // git tracks files under it
    SkippedInvalid(String),                   // fails config validation
    Failed(String),                           // IO error during removal
}
pub fn remove_build_output(
    worktree_root: &Path,
    dirs: &[String],
    is_tracked: &dyn Fn(&str) -> Result<usize>, // number of git-tracked files under the relative dir
) -> Vec<BuildOutputRemoval>
```
Rules:
- Empty `dirs` returns an empty Vec and touches nothing.
- Each entry is validated with the config validator the config feature added (`validate_build_output_dirs` in crates/engine/src/config.rs, or the equivalent per-entry check). If that function does not exist yet in your checkout, implement a local per-entry check with the same rules: non-empty, relative, no `.`/`..`/empty components, no NUL. Invalid gives SkippedInvalid.
- Open `worktree_root` as a cap_std `Dir`. Walk each parent component with `open_dir_nofollow`; if any component is a symlink or not a directory, give SkippedSymlink / SkippedNotDirectory (Absent if missing). For the final component use `symlink_metadata` on the parent Dir: a symlink gives SkippedSymlink, a non-directory gives SkippedNotDirectory, a missing entry gives Absent.
- Call `is_tracked(dir)`. If it returns > 0 (or Err), give SkippedTracked (an Err counts as tracked: fail closed) and do not remove.
- Otherwise measure (no-follow), then remove with the parent Dir's `remove_dir_all(name)` (cap_std; it removes symlink entries inside the tree without following them). Map an IO error to Failed.
- Also provide `pub fn git_tracked_file_count(repo: &crate::git_ops::GitRepo, rel_dir: &str) -> Result<usize>` that runs `git ls-files -z -- <rel_dir>` through GitRepo's existing command runner (find how other GitRepo methods in crates/engine/src/git_ops.rs run git and capture stdout) and counts entries.
- A short `render_removals(&[BuildOutputRemoval]) -> String` for the decision summary (e.g. `target: removed 1.2 GiB (... bytes); build: skipped (tracked files)`), using `disk_footprint::render_bytes`.

Tests (all names MUST start with `build_output_removal_`, in build_output.rs `#[cfg(test)] mod tests` so `cargo test -p kranz-engine --lib build_output_removal_` runs them; use `tempfile::tempdir()`; gate symlink tests with `#[cfg(unix)]`):
- `build_output_removal_removes_a_configured_directory_and_reports_bytes`: worktree/target with nested files totalling N bytes, removed, outcome Removed{bytes: N, complete: true}, target gone, sibling `src/` untouched.
- `build_output_removal_with_no_configured_dirs_removes_nothing`: dirs empty, all files remain, result empty.
- `build_output_removal_never_follows_a_symlinked_entry`: worktree/target is a symlink to an outside tempdir containing a file; outcome SkippedSymlink; outside file and the symlink still exist.
- `build_output_removal_never_follows_a_symlinked_parent`: configured `build/out` where `build` is a symlink to an outside dir that contains `out/file`; SkippedSymlink; outside file intact.
- `build_output_removal_symlink_inside_does_not_reach_outside`: worktree/target contains a real file and a symlink `target/escape` pointing at an outside dir with a file; target removed; the outside dir and its file still exist.
- `build_output_removal_skips_a_directory_with_tracked_files`: is_tracked returns 2, outcome SkippedTracked{2}, directory intact; and an is_tracked Err also skips.
- `build_output_removal_refuses_invalid_entries`: `../outside` and `/abs` give SkippedInvalid; nothing outside touched.
- `build_output_removal_counts_git_tracked_files`: init a real git repo in a tempdir (follow how existing tests in git_ops.rs build a GitRepo), commit `keep/a.txt`, leave `target/x` untracked and ignored; `git_tracked_file_count` gives 1 for `keep` and 0 for `target`.

Verification, in priority order. Commit as soon as step 1 passes:
1. `cargo test -p kranz-engine --lib build_output_removal_`
2. `cargo fmt --all` then `cargo clippy -p kranz-engine --all-targets -- -D warnings`
Do not edit crates/engine/src/prompts.rs, agent_env.rs or events.rs.

Done when:
- A configured real directory inside the worktree is removed and its pre-removal byte size is reported
- With no configured directories nothing is removed
- A configured entry that is a symlink is skipped and its outside target is intact
- An entry under a symlinked parent component is skipped and the outside target is intact
- A symlink inside a removed directory never causes anything outside the worktree to be removed
- A directory containing git-tracked files (or whose tracked check errors) is skipped and left intact
- Invalid entries (`..`, absolute) are skipped without touching anything
- git_tracked_file_count counts tracked files under a relative dir and returns 0 for an ignored dir


## Milestone 2 — Engine reclaims build output at a milestone boundary before the floor blocks

### 2.1 Reclaim build output at the two milestone boundaries, with a free-space test seam

Wire build-output removal into the orchestrator at the two existing milestone-boundary measurement points (crate kranz-engine).

Context:
- crates/engine/src/orchestrator.rs `record_disk_footprint(&mut self, milestone_id, boundary)` (around line 968-1005) measures `self.active_repo().root()` with `disk_footprint::measure_tree`, reads free space with `disk_preflight::available_bytes(&path)`, records an `orchestrator.decision` via `self.emit_decision(summary, Some(detail_json))`, and returns `(TreeSize, FloorCheck)`. It is called at milestone start (around line 3320, boundary "start") and at the top of the validation round (around line 6439, boundary "validation"). At both points no worker or validator session is running. The disk-floor resume path in `handle_blocked` (around line 3553) re-reads free space with `available_bytes` too.
- crates/engine/src/build_output.rs (from milestone 1) provides `remove_build_output(worktree_root, dirs, is_tracked) -> Vec<BuildOutputRemoval>`, `git_tracked_file_count(repo, rel_dir)` and `render_removals`. Config: `self.state.config.build_output_dirs: Vec<String>`, `self.state.config.build_output_margin_bytes: Option<u64>`, `disk_footprint::effective_build_output_margin`, `disk_footprint::effective_floor(self.state.config.disk_floor_bytes)`.
- The mission integration worktree is at `mission_worktree_path(repo_root, mission_id)` (orchestrator.rs around line 9129) and only exists when `workerIsolation = worktree` (see `setup_mission_worktree` around line 5357). In other modes `active_repo()` is the operator's primary checkout, which must NEVER be cleaned.

Implement:
1. Free-space test seam. Add a field to `MissionEngine` holding a free-space probe, e.g. `free_space_probe: Arc<dyn Fn(&Path) -> Option<u64> + Send + Sync>`, defaulting to `disk_preflight::available_bytes`. Add `#[doc(hidden)] pub fn set_free_space_probe(&mut self, probe: impl Fn(&Path) -> Option<u64> + Send + Sync + 'static)` so integration tests in crates/engine/tests can drive it. Replace the `available_bytes` calls in `record_disk_footprint` and in the disk-floor resume re-measure with the probe. Default behaviour must not change.
2. `fn reclaim_build_output(&mut self, milestone_id: &str, boundary: &str) -> Result<()>`. It does nothing (no event) unless ALL of these hold: `build_output_dirs` is non-empty; `active_repo().root()` canonicalises to the same path as this mission's own `mission_worktree_path(...)` (canonicalise both; if either fails, do nothing); and probe free space is `Some(free)` with `free < floor.saturating_add(margin)`. Then call `remove_build_output(root, dirs, &|d| git_tracked_file_count(active_repo, d))`, re-read free space with the probe, and emit ONE `orchestrator.decision` whose summary starts `build output reclaimed at {milestone_id} {boundary}:` (figures before any long path, as `footprint_summary` does). Its detail JSON has keys `boundary`, `milestoneId`, `worktreePath`, `freeBeforeBytes`, `freeAfterBytes`, `floorBytes`, `marginBytes`, and `removals`: an array of `{dir, outcome, bytes?, complete?, trackedFiles?, reason?}`. Emit the decision even if every entry was skipped, so the operator sees why nothing was recovered.
3. Call `reclaim_build_output` immediately BEFORE `record_disk_footprint` at both call sites (start and validation), so the footprint record and floor check see the post-removal state. Do not call it anywhere else: not per feature, not per command, not in the resume path.
4. Do not change events.rs (use the existing orchestrator.decision), prompts.rs or agent_env.rs.

Tests in orchestrator.rs's `#[cfg(test)]` module, all names starting `build_output_boundary_`, so `cargo test -p kranz-engine --lib build_output_boundary_` runs them. Model them on `disk_floor_breached_only_at_validation_blocks_the_milestone` and the `disk_floor_resume_*` tests around orchestrator.rs lines 12211-12500, which build a test engine with a MissionConfig and drive milestone boundaries. Tests must exercise the real worktree-mode path (find how existing tests enable `workerIsolation` worktree, or how `setup_and_teardown_mission_worktree_round_trip` around line 9770 builds one). Make `target/` gitignored in the test repo (commit a `.gitignore` with `target/`). Required tests:
- `build_output_boundary_removes_when_free_is_within_the_margin`: dirs ["target"], floor 10 GiB, margin 5 GiB, probe returns 12 GiB while `<worktree>/target` exists and 100 GiB otherwise; at the validation boundary target/ is removed, a `build output reclaimed at` decision lists `target` with bytes > 0, and no milestone.blocked with engine/disk context follows.
- `build_output_boundary_keeps_output_when_free_is_above_the_margin`: probe returns 20 GiB, so nothing is removed and no reclaimed decision is emitted.
- `build_output_boundary_no_configured_dirs_removes_nothing`: dirs empty, low probe; target/ intact, no reclaimed decision, and the floor block happens exactly as before.
- `build_output_boundary_never_cleans_a_non_worktree_checkout`: engine running without an integration worktree (active repo is the primary test checkout), dirs ["target"], low probe; the checkout's target/ is intact and no reclaimed decision is emitted.
- `build_output_boundary_runs_at_milestone_start`: removal also happens at the start boundary.

Verification, in priority order. Commit as soon as step 1 passes:
1. `cargo test -p kranz-engine --lib build_output_boundary_`
2. `cargo test -p kranz-engine --lib disk_f` (existing disk tests unchanged)
3. `cargo fmt --all` then `cargo clippy -p kranz-engine --all-targets -- -D warnings`

Done when:
- With configured dirs, the mission's own integration worktree, and free space below floor + margin, the configured dir is removed at the boundary before the floor check, and no disk-floor block follows when the removal frees enough space
- The removal is recorded as an orchestrator.decision starting `build output reclaimed at <ms> <boundary>:` whose detail lists each dir's outcome and bytes, plus free space before and after
- With free space at or above floor + margin nothing is removed and no reclaimed decision is emitted
- With no configured dirs nothing is removed and the existing floor block still happens
- When the active repo is not the mission's own integration worktree nothing is removed
- Removal also runs at the milestone-start boundary
- The free-space probe defaults to disk_preflight::available_bytes and existing disk_f tests still pass

### 2.2 End-to-end mission tests for build-output reclaim

Add end-to-end tests to crates/engine/tests/mission_test.rs covering the build-output reclaim feature. This feature only adds tests. If a test exposes a real engine bug, fix it minimally in crates/engine/src and say so in your report.

Context:
- The engine (from the previous feature) has `MissionEngine::set_free_space_probe(impl Fn(&Path) -> Option<u64> + Send + Sync + 'static)` (doc-hidden pub). At milestone start and the top of each validation round it calls `reclaim_build_output` before the footprint record. When `config.build_output_dirs` is non-empty, the active repo is the mission's own integration worktree (workerIsolation = worktree), and probe free space < floor + `build_output_margin_bytes`, it removes those dirs and emits an `orchestrator.decision` whose summary starts `build output reclaimed at {ms} {boundary}:`. The detail JSON has `removals` (array of `{dir, outcome, bytes, ...}`), `freeBeforeBytes` and `freeAfterBytes`. Read `reclaim_build_output` in crates/engine/src/orchestrator.rs first to confirm the exact names.
- Existing scaffolding to COPY, not reinvent: in mission_test.rs, the helper `disk_decisions` (around line 15386) and the tests `disk_footprint_records_the_integration_worktree_in_worktree_mode` (around line 15563), `disk_footprint_floor_above_free_space_blocks_the_milestone` (around line 15630) and `disk_floor_resume_*` (around lines 15718-16100). They show how to build a MissionConfig with `disk_floor_bytes`, enable worktree isolation, script the orchestrator and worker replies, run to a milestone boundary, and read events. Reuse their exact script ordering. `FeatureCompleted.commits` entries are "sha subject" strings. Keep each new test as close as possible to `disk_footprint_floor_above_free_space_blocks_the_milestone`.

Setup common to the tests: the test repo commits a `.gitignore` containing `target/` before the mission starts. During ms-1 the scripted worker writes a gitignored `target/debug/big.bin` of at least 4 MiB into its checkout, plus a symlink `target/escape` pointing at a separate `tempfile::tempdir()` containing `keep.txt`. If the fake worker script cannot create symlinks, create them directly in the integration worktree path (`kranz_engine::orchestrator::mission_worktree_path(repo_root, mission_id)` or however the existing worktree-mode test locates it) after the feature completes and before the validation boundary, by scripting accordingly. Configure `disk_floor_bytes: Some(10 GiB)`, `build_output_margin_bytes: Some(5 GiB)`, and set the probe to return `Some(1 GiB)` while `<integration worktree>/target` exists and `Some(100 GiB)` once it is gone.

Tests (names MUST start with `build_output_cleanup_` so `cargo test -p kranz-engine --test mission_test build_output_cleanup_` runs exactly these):
1. `build_output_cleanup_reclaims_target_and_reaches_the_next_boundary_without_a_floor_block`: with `build_output_dirs: vec!["target".into()]`, the mission passes the ms-1 validation boundary with no `milestone.blocked` event carrying block context engine/disk. The event log has a `build output reclaimed at ms-1 validation` decision (or at the start boundary, whichever comes first after the worker wrote target/) whose `removals` names `target` with `bytes >= 4 MiB`. The worktree's target/ no longer exists, and the outside `keep.txt` still exists.
2. `build_output_cleanup_no_configured_dirs_removes_nothing_and_blocks_on_the_floor`: same setup but `build_output_dirs` empty; target/ still exists, no reclaimed decision, and the milestone is blocked with engine/disk context (as before this feature).
3. `build_output_cleanup_never_removes_outside_the_worktree_through_a_symlink`: configure `build_output_dirs: vec!["target".into(), "linked".into()]` where the worktree's `linked` is a symlink to an outside tempdir containing `keep2.txt`. After the boundary `target` is removed, `linked` is reported skipped (symlink), and both the symlink target dir and `keep2.txt` exist.

Verification, in priority order. Commit as soon as step 1 passes:
1. `cargo test -p kranz-engine --test mission_test build_output_cleanup_`
2. `cargo fmt --all` then `cargo clippy -p kranz-engine --all-targets -- -D warnings`
Do not edit prompts.rs, agent_env.rs or events.rs.

Done when:
- A worktree-mode mission with a large gitignored target/ and low free space (via the probe) reaches past the next boundary without a disk-floor block, and the event log records target removed with its bytes
- With no configured build directories nothing is removed and the milestone blocks on the floor as before
- A path outside the mission worktree reachable through a symlink (inside target/ or as a configured entry) is never removed
- All three tests are selected by the filter build_output_cleanup_ and pass

### 2.3 Document build-output reclaim in config docs, knowledge vault and changelog

Documentation only (plus the knowledge-refresh pass). Read docs/notes/build-output-growth.md (the design note) and `reclaim_build_output` in crates/engine/src/orchestrator.rs plus crates/engine/src/build_output.rs to confirm what the code does. Describe only what the code actually does.

1. docs/config-composition.md: document `buildOutputDirs` (operator-only; global layer or runtime config-change only, refused from the project layer; worktree-relative; default empty = off; this repository uses `["target"]`) and `buildOutputMarginBytes` (default 15 GiB; cleanup when free < diskFloorBytes + margin), next to where `diskFloorBytes` is documented. Include the runtime patch form: `POST /api/missions/<id>/control` with body `{"kind":"config-change","patch":{"buildOutputDirs":["target"]}}`.
2. CHANGELOG.md: one entry under the unreleased section, matching existing entry style.
3. Knowledge notes (each gets a dated `Rechecked <date> (UTC) against ...` paragraph at the top of the body like the existing ones, and front-matter updates: add newly cited source files such as `crates/engine/src/build_output.rs` to `verified_against`, and set `last_verified` to `date -u +%F`):
   - docs/knowledge/architecture/mission-pipeline.md: at milestone start and the top of the validation round, when configured and free space is within the margin, the engine removes the integration worktree's configured build output before the footprint record and floor check, and records an orchestrator.decision.
   - docs/knowledge/decisions/inviolable-invariants.md: the engine may now delete files without per-action human consent, but only operator-configured, untracked, non-symlinked directories inside the mission's own integration worktree, only at a milestone boundary with no session running, always recorded as a decision. Say plainly that this widens what the engine may do, under operator configuration, and that no other invariant changed.
   - docs/knowledge/validation/gates.md: no gate, gate order or verdict changed; the floor check now runs after any reclaim.
   - docs/knowledge/glossary.md only if you add a term (e.g. "build output reclaim").
4. Run `cargo run --locked --package kranz -- knowledge-refresh` and keep re-running and fixing until it exits 0. Rechecking a note can make notes that cite it stale (e.g. lessons.md cites inviolable-invariants.md), and `last_verified` must be the UTC date. Budget turns for this loop.

Commit after step 3, then again after the refresh passes. Verification: `cargo run --locked --package kranz -- knowledge-refresh` exits 0.

Done when:
- docs/config-composition.md documents buildOutputDirs and buildOutputMarginBytes, their defaults, operator-only status and the runtime patch form
- CHANGELOG.md has an entry for build-output reclaim
- mission-pipeline.md, inviolable-invariants.md and gates.md each carry a dated recheck describing the change accurately, with verified_against and last_verified updated
- `cargo run --locked --package kranz -- knowledge-refresh` exits 0
