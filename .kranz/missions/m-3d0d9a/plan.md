# Mission plan — m-3d0d9a

**Goal:** Confirm and fix five integrity defects in kranz-engine: mission layout resolution anchoring on the wrong `.kranz`, mission ids colliding with seal-tree directory names, lock generations repeating after release, late-landing control commands being quarantined as replays, and merge/status reads skipping the rollback check. Each fix carries a test that fails without it.

Branch `kranz/mission-m-3d0d9a` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Commands** (5; each is a prefix, so `x` also allows `x <anything>`):
- `git diff $KRANZ_BASE_SHA..`
- `git diff $KRANZ_BASE_SHA.. -- crates/engine/src/paths.rs`
- `git diff $KRANZ_BASE_SHA.. -- crates/engine/src/event_log.rs`
- `git diff $KRANZ_BASE_SHA.. -- crates/engine/src/control.rs`
- `git log --oneline $KRANZ_BASE_SHA..`

**Write paths** (19; glob patterns the mission may change):
- `crates/engine/src/paths.rs`
- `crates/engine/src/event_log.rs`
- `crates/engine/src/control.rs`
- `crates/engine/src/merge.rs`
- `crates/engine/src/merge/**`
- `crates/engine/src/pr_handoff.rs`
- `crates/engine/src/mission_catalog.rs`
- `crates/engine/src/orchestrator.rs`
- `crates/engine/tests/event_log_test.rs`
- `crates/engine/tests/control_digest_test.rs`
- `crates/engine/tests/merge_test.rs`
- `crates/server/src/host.rs`
- `crates/server/src/rest.rs`
- `crates/server/src/ws.rs`
- `crates/server/src/multi.rs`
- `crates/server/tests/server_test.rs`
- `crates/cli/src/commands.rs`
- `crates/cli/tests/cli_test.rs`
- `CHANGELOG.md`

## Cost estimate

Estimated **$9.53 – $61.94** (expected ~$28.05). Rough estimate — live usage is authoritative; based on 64 completed mission(s).

## Considered alternatives

**Chosen approach:** Five confirmed defects, each fixed at its root with a test that fails first. The work is grouped into three integration checkpoints: path/seal naming, lock and control exactly-once, and rollback-checked reads. The rollback work is split engine, then server, then CLI, so each worker fits its turn budget.

Rejected shapes:
- **Pass an explicit repo root through all ~25 open_read_nofollow/open_parent_nofollow callers instead of choosing the outermost matching `.kranz`** — More exact, but a large diff across engine, server and Slack. The outermost anchor is never less strict and fixes the confirmed escape.
- **Serialize control enqueues under an inbox file lock so names land in order** — Needs stale-lock handling and a portable file-lock dependency the workspace lacks. The engine-side acknowledged-name window fixes it with no cross-process coordination.
- **Make EventLog::read_events itself rollback-checked for every caller** — It would also cover mid-run gate reads (audit F-13), but widens the blast radius beyond the merge/status scope and touches many unrelated callers and tests.

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** Mission-layout path resolution anchors on the repository's own (outermost matching) `.kranz`: a symlink above a nested `.kranz` component is refused by both the read and the parent-pinning helpers, and a repository below an unrelated `.kranz` ancestor still resolves.
  `out=$(cargo test -p kranz-engine --lib layout_anchor_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a2]** The seal-tree directory names (`hwm`, `ctl`, `lockgen`) are refused as mission ids case-insensitively and with trailing dots stripped. Look-alike ids stay valid, and no valid id's seal-floor path can name a mark directory.
  `out=$(cargo test -p kranz-engine --lib reserved_mission_id_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a3]** The kranz CLI refuses a reserved mission id with a non-zero exit and an `invalid mission id` error.
  `out=$(cargo test -p kranz --test cli_test reserved_mission_id_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a4]** A mission lock's generation never repeats across release and reacquire, and a holder whose lock was stolen and then released (or replaced by a fresh acquire) fails closed on its next append.
  `out=$(cargo test -p kranz-engine --test event_log_test lock_generation_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a5]** A correctly signed control file that lands after a later-named file was acknowledged is drained, not quarantined. An already-acknowledged name, and a name older than the replay window, are still refused as replays.
  `out=$(cargo test -p kranz-engine --lib control_late_landing_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a6]** Concurrently enqueued control commands are each drained and applied exactly once, with no file quarantined.
  `out=$(cargo test -p kranz-engine --test control_digest_test concurrent_control_commands_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a7]** The engine's checked event reader refuses a log truncated below its high-water mark or snapshot with the same LogCorruption refusal resume uses, and accepts a healthy log or a snapshot that is behind the log.
  `out=$(cargo test -p kranz-engine --test event_log_test rollback_read_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a8]** The PR-handoff assessment refuses a rolled-back mission log.
  `out=$(cargo test -p kranz-engine --lib rollback_read_pr_handoff_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a9]** The engine merge path refuses to merge a mission whose log was rolled back, including when no external gates are registered.
  `out=$(cargo test -p kranz-engine --test merge_test rollback_read_merge_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a10]** The server's merge route and its mission state/list status reads refuse a rolled-back log the same way they treat a corrupt log.
  `out=$(cargo test -p kranz-server --test server_test rollback_read_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a11]** `kranz status` refuses a rolled-back mission log with an error naming the high-water mark.
  `out=$(cargo test -p kranz --test cli_test rollback_read_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a12]** The contract files `crates/engine/src/events.rs` and `crates/engine/src/types.rs` are unchanged relative to the mission base.
  `git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/events.rs crates/engine/src/types.rs`
- **[a13]** The workspace is rustfmt-clean.
  `cargo fmt --all --check`
- **[a14]** The workspace is clippy-clean with warnings denied.
  `cargo clippy --workspace --all-targets -- -D warnings`
- **[a15]** The full workspace test suite passes (process-group tests that cannot run in the sandboxed validator worktree are skipped).
  `cargo test --workspace -- --skip process_tree`
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a12] git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/events.rs crates/engine/src/types.rs; [a13] cargo fmt --all --check; [a14] cargo clippy --workspace --all-targets -- -D warnings
base-expected-to-fail (benign): [a1] out=$(cargo test -p kranz-engine --lib layout_anchor_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a2] out=$(cargo test -p kranz-engine --lib reserved_mission_id_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a3] out=$(cargo test -p kranz --test cli_test reserved_mission_id_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a4] out=$(cargo test -p kranz-engine --test event_log_test lock_generation_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a5] out=$(cargo test -p kranz-engine --lib control_late_landing_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a6] out=$(cargo test -p kranz-engine --test control_digest_test concurrent_control_commands_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a7] out=$(cargo test -p kranz-engine --test event_log_test rollback_read_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a8] out=$(cargo test -p kranz-engine --lib rollback_read_pr_handoff_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a9] out=$(cargo test -p kranz-engine --test merge_test rollback_read_merge_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a10] out=$(cargo test -p kranz-server --test server_test rollback_read_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a11] out=$(cargo test -p kranz --test cli_test rollback_read_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'
not linted (never run on the base): [a15] cargo test --workspace -- --skip process_tree

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: FAIL
  [a15] cargo test filter `process_tree` collides with an existing test at crates/engine/src/command_exec.rs:3554 (`fn shell_command_timeout_kills_the_whole_process_tree`) — the gate can pass on pre-existing tests with zero implementation; the filter must match ONLY the not-yet-written tests: `cargo test --workspace -- --skip process_tree`
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a12] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/events.rs crates/engine/src/types.rs`
  [a13] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo fmt --all --check`
  [a14] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo clippy --workspace --all-targets -- -D warnings`
- env-sensitive: PASS
- swallowed-output: PASS


## Milestone 1 — Mission paths resolve unambiguously

### 1.1 Anchor mission-layout resolution on the repository's own .kranz

CONTEXT. In `crates/engine/src/paths.rs`, `fn mission_layout_anchor` (around lines 406-431) scans path components in REVERSE (`.rev()`) and returns the index of the LAST `.kranz` component whose suffix is a recognised layout (`missions/<id passing MissionPaths::is_safe_id>` or `tickets`). Its callers `open_parent_nofollow` (around line 443) and `open_read_nofollow` (around line 496) treat every component BEFORE that index as a trusted prefix opened with ambient authority (symlinks followed), and walk only from `.kranz` downward with no-follow opens. CONFIRMED DEFECT: for the path `<repo>/.kranz/missions/m-1/link/.kranz/tickets/x`, where `link` is a symlink to a directory outside the mission tree, the inner `.kranz` is chosen as the anchor. The symlink `link` therefore sits in the trusted prefix and is followed, so a planted symlink inside a mission dir escapes the no-follow discipline.

FIX. Make `mission_layout_anchor` return the FIRST (outermost) `.kranz` component whose suffix matches the layout: iterate forward instead of `.rev()`, with the same per-component match. The repository's own `.kranz` then becomes the anchor, and every component below it, including any nested `.kranz`, is opened no-follow. A `.kranz` ancestor whose next components are NOT `missions/<safe id>` or `tickets` (e.g. `/home/u/.kranz/repos/r/.kranz/missions/m-1/f`) must still be skipped, so that repo still resolves at its own `.kranz`. Rewrite the doc comment to explain why the outermost matching component is used (it is never less strict than the inner one). Do not change function signatures, the weaker canonicalize tier for out-of-layout paths, or any other file except CHANGELOG.md.

TESTS, in `paths.rs` `mod tests`. Symlink tests need `#[cfg(unix)]`, as the neighbouring tests do. All test names must start with `layout_anchor_`.
1. `layout_anchor_read_refuses_symlink_above_nested_kranz`: create real dirs `<tmp>/.kranz/missions/m-1/` and `<tmp>/elsewhere/.kranz/tickets/`, write `<tmp>/elsewhere/.kranz/tickets/x` with content, and symlink `<tmp>/.kranz/missions/m-1/link -> <tmp>/elsewhere`. `open_read_nofollow(<tmp>/.kranz/missions/m-1/link/.kranz/tickets/x)` must be Err, and its message must contain `refusing`.
2. `layout_anchor_parent_refuses_symlink_above_nested_kranz`: the same layout; `open_parent_nofollow` on the same path must be Err.
3. `layout_anchor_still_skips_unrelated_kranz_ancestor`: a real file `<tmp>/.kranz/repos/r/.kranz/missions/m-1/f.txt` reads back via `open_read_nofollow`. Also replace a SEPARATE mission dir `<tmp>/.kranz/repos/r/.kranz/missions/m-2` with a symlink to `<tmp>/elsewhere`; reading `.../m-2/f.txt` must be refused, which proves the inner (repo's own) `.kranz` is the anchor there.
4. `layout_anchor_single_kranz_path_reads_normally`: a plain `<tmp>/.kranz/missions/m-1/events.jsonl` reads back.
On macOS tempdirs live under `/var` (itself a symlink); that is above the anchor and is fine.

WORKING RULES. (1) Write the tests FIRST and run `cargo test -p kranz-engine --lib layout_anchor_` against the unmodified code. Tests 1 and 2 must FAIL; keep that failing output for your report's testEvidence, because each fix must carry a test that fails without it. (2) Run only filtered tests: `cargo test -p kranz-engine --lib layout_anchor_`, then `cargo test -p kranz-engine --lib paths::` and `cargo test -p kranz-engine --test bounded_file_read_test`. Never run the unfiltered engine lib suite or `cargo test --workspace`: they exceed your command limit, and `timeout` is not installed. (3) Commit as soon as the criteria tests pass. Then run `cargo fmt --all` and `cargo clippy -p kranz-engine --all-targets -- -D warnings`, and commit any fixups. (4) Never touch `crates/engine/src/events.rs` or `crates/engine/src/types.rs`. (5) Add one `- Fixed: ...` bullet at the top of `## Unreleased` in CHANGELOG.md describing the user-visible fix. (6) Use `tempfile` dirs only and leave nothing in the temp dir.

Done when:
- open_read_nofollow refuses `<repo>/.kranz/missions/m-1/link/.kranz/tickets/x` when `link` is a symlink (test fails on the unmodified code)
- open_parent_nofollow refuses the same path (test fails on the unmodified code)
- a repo below an unrelated `.kranz/repos/...` ancestor still reads its own mission files, and a symlinked mission dir inside it is refused
- a plain single-`.kranz` mission path reads normally
- `cargo test -p kranz-engine --lib paths::` and `--test bounded_file_read_test` still pass

### 1.2 Refuse seal-tree directory names as mission ids

CONTEXT. `crates/engine/src/paths.rs` stores per-mission witness files outside the repo under `<global kranz dir>/seals/<repo fingerprint>/`:
- `seal_floor_path` (around line 708) is `seals/<fp>/<mission_id>`, a FILE.
- `high_water_path` (around line 737) is `seals/<fp>/hwm/<mission_id>`.
- `control_mark_path` (around line 758) is `seals/<fp>/ctl/<mission_id>`.
CONFIRMED DEFECT: a mission whose id is `hwm` or `ctl` has a seal-floor path that IS the shared mark directory. `read_seal_floor` then fails to read a directory and returns None, which silently means no seal floor, so every log line counts as grandfathered (unsealed lines accepted). A floor written first as a file would instead break every other mission's mark writes. On case-insensitive filesystems (macOS default APFS, Windows), `HWM`/`Ctl` collide too, and Windows strips trailing dots (`hwm.` becomes `hwm`). `MissionPaths::is_safe_id` (around line 71) is the single mission-id gate used by the seal path builders, MissionPaths, the CLI (`crates/cli/src/commands.rs` around line 946, message `invalid mission id '...'`), the server and Slack.

FIX.
1. In paths.rs add `pub const HWM_DIR: &str = "hwm";`, `pub const CTL_DIR: &str = "ctl";` and `pub const LOCKGEN_DIR: &str = "lockgen";`. LOCKGEN_DIR is reserved now for a lock-generation counter a later feature adds beside the other marks.
2. Add `pub const SEAL_RESERVED_NAMES: &[&str] = &[HWM_DIR, CTL_DIR, LOCKGEN_DIR];` with a doc comment saying any new subdirectory under `seals/<fp>/` MUST be added to this list.
3. Make `high_water_path` and `control_mark_path` use the constants.
4. Extend `is_safe_id` to return false when the id, lower-cased (ASCII) with trailing `.` characters trimmed, equals any entry of SEAL_RESERVED_NAMES.
5. Update the CLI's invalid-mission-id message in `crates/cli/src/commands.rs` so it also mentions reserved names. Keep the `invalid mission id` prefix.
Do not change `events.rs`/`types.rs`.

TESTS. All test names must start with `reserved_mission_id_`.
In `paths.rs` `mod tests`:
1. `reserved_mission_id_is_refused_by_is_safe_id`: for every name in SEAL_RESERVED_NAMES, its upper-case and mixed-case forms and a trailing-dot form (`hwm.`, `Ctl..`), `is_safe_id` is false and `seal_floor_path(tmp, id)` is None.
2. `reserved_mission_id_lookalikes_stay_safe`: `hwm1`, `m-hwm`, `ctl-2`, `lockgen.x` and `m-abc123` are safe.
3. `reserved_mission_id_cannot_alias_a_mark_dir`: for several safe ids, the file name of `seal_floor_path` is not (case-insensitively) any reserved name. The parent dir names of `high_water_path` and `control_mark_path` are HWM_DIR and CTL_DIR.
In `crates/cli/tests/cli_test.rs`:
4. `reserved_mission_id_is_refused_by_the_cli`: read how existing cli_test tests invoke the CLI and set up a repo, then run a mission-scoped command that goes through the commands.rs mission-id check (e.g. `status hwm` or `--mission hwm status`). Assert a non-zero exit and that output/stderr contains `invalid mission id`.
The existing `safe_id_rejects_path_traversal_shapes` must still pass.

WORKING RULES. (1) Write the tests FIRST and run them against the unmodified code. Tests 1 and 4 must FAIL; keep that output for testEvidence. (2) Run only filtered tests, in this order: `cargo test -p kranz-engine --lib reserved_mission_id_`, `cargo test -p kranz --test cli_test reserved_mission_id_`, `cargo test -p kranz-engine --lib paths::`. Never run the unfiltered engine lib suite or `cargo test --workspace`. (3) Commit as soon as the criteria tests pass. Then run `cargo fmt --all` and `cargo clippy -p kranz-engine -p kranz --all-targets -- -D warnings`, and commit any fixups. (4) Never touch `crates/engine/src/events.rs` or `crates/engine/src/types.rs`. (5) Add one `- Fixed: ...` bullet at the top of `## Unreleased` in CHANGELOG.md. (6) Use `tempfile` dirs only and leave nothing behind.

Done when:
- is_safe_id refuses hwm, ctl, lockgen in any ASCII case and with trailing dots (fails on the unmodified code)
- look-alike ids such as hwm1, m-hwm, ctl-2 remain safe
- seal_floor_path returns None for reserved ids and never names a mark directory for safe ids
- high_water_path and control_mark_path build from the shared constants listed in SEAL_RESERVED_NAMES
- the kranz CLI exits non-zero with `invalid mission id` for mission id `hwm` (fails on the unmodified code)


## Milestone 2 — Lock fencing and control commands apply exactly once

### 2.1 Lock generations never repeat; released or replaced holders fail closed

CONTEXT. `crates/engine/src/event_log.rs` implements the mission single-writer lock `events.jsonl.lock` in the mission dir. Its four lines are pid, acquire secs, identity token and generation, written by `current_lock_holder_record_with_generation` (around line 1465).
- In `EventLog::acquire` (around lines 532-541), a fresh `open_create_new_at` gets generation 0, and a steal gets `prev_gen + 1` (where `steal_lock` may also return 0 when its retry create succeeds, around line 1230).
- `Drop` (around lines 1167-1190) deletes the lock file when its generation and token match.
- The append fence (around lines 733-741) reads the lock file and compares `generation.unwrap_or(0)` with `self.lock_generation`. A MISSING or unreadable file therefore reads as 0.
- `replaced_an_existing_lock()` (around line 487) is `lock_generation > 0`, and `crates/engine/src/mission_catalog.rs` (around line 219) relies on it to skip worktree cleanup.
CONFIRMED DEFECT:
1. A acquires the lock at generation 0.
2. B steals it with `LockForce::EvenIfLive` and gets generation 1.
3. B drops, which deletes the file.
4. A's next append reads the missing file as 0, which equals its own 0, so A appends without a lock.
5. C then acquires fresh at generation 0, so A's appends still pass, and A and C both write the log.
Generations restart at 0 with each fresh lock file, so an old holder record can look current.

FIX.
1. Persist a per-mission lock-generation counter OUTSIDE the repo beside the other marks, following the existing high-water pattern in `crates/engine/src/paths.rs`. Add `pub fn lock_generation_path(repo_root, mission_id) -> Option<PathBuf>` = `seals/<fp>/<LOCKGEN_DIR>/<mission_id>`, plus `read_lock_generation` and `record_lock_generation`. The record function never lowers the value and is written via the existing private `write_mark` helper. `LOCKGEN_DIR` and `SEAL_RESERVED_NAMES` already exist in paths.rs; if they do not, add `pub const LOCKGEN_DIR: &str = "lockgen";`.
2. In `acquire`, compute the new generation as `max(persisted.unwrap_or(0), generation found in an existing lock file being stolen, or 0) + 1` for BOTH the fresh-create and the steal paths. Record it with `record_lock_generation` while holding the lock, BEFORE writing the lock record. If `lock_generation_path` is None (no global kranz dir resolves), fall back to `max(prev + 1, current unix time in nanoseconds)` and say so in a comment. Treat an IO error from recording the same way `append` treats a `record_high_water` failure.
3. Add an explicit `replaced_existing: bool` field set true only when an existing lock file was taken over, and make `replaced_an_existing_lock()` return it. Its documented semantics must stay unchanged.
4. Make the append fence fail closed: a missing lock file, a lock record without a generation line, or a generation != `self.lock_generation` all return the existing `EngineError::LockHeld` stolen/released error.
5. In `Drop`, compare `info.generation == Some(self.lock_generation)`.
6. Add `pub fn lock_generation(&self) -> u64` if no accessor exists.
Do not change the lock-file line format, the LockForce matrix, `events.rs` or `types.rs`.

TESTS, in `crates/engine/tests/event_log_test.rs`. Read the existing `even_if_live_steals_lock_from_live_holder_if_not_live_refuses`, `stolen_from_drop_leaves_stealers_lock` and `drop_removes_lock_file` tests for how to steal from a live holder in-process. All names start with `lock_generation_`.
1. `lock_generation_never_repeats_across_release_and_reacquire`: acquire/drop three times in a row on one mission, then steal once. Every observed generation is strictly greater than all earlier ones.
2. `lock_generation_released_holder_append_fails_closed`: A acquires; B steals with EvenIfLive; B is dropped; `A.append(..)` must be Err. Then C acquires fresh; `A.append(..)` is still Err; `C.append(..)` is Ok.
3. `lock_generation_replaced_flag_tracks_takeover_only`: a fresh acquire after a clean release reports `replaced_an_existing_lock() == false`, and a steal reports true.

WORKING RULES. (1) Write the tests FIRST and run `cargo test -p kranz-engine --test event_log_test lock_generation_` against the unmodified code. Tests 1 and 2 must FAIL; keep that output for testEvidence. (2) Run only filtered tests, in this order: `cargo test -p kranz-engine --test event_log_test lock_generation_`, `cargo test -p kranz-engine --test event_log_test`, `cargo test -p kranz-engine --lib event_log::`, `cargo test -p kranz-engine --lib mission_catalog::`, `cargo test -p kranz-engine --lib paths::`. Never run the unfiltered engine lib suite or `cargo test --workspace`. (3) Commit as soon as the criteria tests pass. Then run `cargo fmt --all` and `cargo clippy -p kranz-engine --all-targets -- -D warnings`, and commit any fixups. (4) Never touch `crates/engine/src/events.rs` or `crates/engine/src/types.rs`. (5) Add one `- Fixed: ...` bullet at the top of `## Unreleased` in CHANGELOG.md. (6) Use `tempfile` dirs only and leave nothing behind.

Done when:
- generations observed across repeated acquire/release cycles and a steal on one mission are strictly increasing (fails on the unmodified code)
- a holder whose lock was stolen and then released cannot append, nor after a fresh third acquire, while the third holder can (fails on the unmodified code)
- replaced_an_existing_lock is false for a fresh acquire after release and true after a steal
- the persisted counter lives under `seals/<fp>/lockgen/<mission>` and never lowers
- existing event_log_test, event_log:: and mission_catalog:: tests still pass

### 2.2 Late-landing control commands are applied once, not quarantined

CONTEXT. `crates/engine/src/control.rs` implements the signed control inbox.
- `enqueue` (around lines 170-215) picks the file name `<zero-padded wall-clock nanos>-<8 hex>.json` FIRST, signs it (the HMAC covers the name), and only then writes a tmp file, fsyncs it and renames it into `control/`.
- `drain` sorts names and runs `authenticate`. Its first check, `is_replayed` (around line 89), refuses any name `<=` the control mark.
- A refused file is renamed to `<name>.bad` (quarantined) with only a tracing warning.
- `acknowledge` (around lines 329-350) deletes the file and calls `crate::paths::record_control_mark` (paths.rs around lines 758-782). That stores the last acknowledged name at `seals/<fp>/ctl/<mission>` and never lowers it.
- `peek_interrupt` (around lines 292-323) also consults `is_replayed`.
CONFIRMED DEFECT:
1. P1 names its file N1, then P2 names N2 > N1.
2. P2's file lands first and is drained and acknowledged, so the mark becomes N2.
3. P1's file lands.
4. N1 <= N2, so it is quarantined as a replay, although its `enqueue` already returned Ok to the CLI/server/Slack caller.
A backwards wall-clock step does the same.

FIX (engine-side; no enqueue locking).
1. Add `pub const CONTROL_REPLAY_WINDOW: Duration` = 10 minutes in control.rs (or paths.rs).
2. Extend the control mark file ADDITIVELY. Line 1 stays the highest acknowledged name, and `read_control_mark` keeps returning only that first non-empty line. Each subsequent line is one acknowledged name whose nanosecond timestamp prefix is >= (highest timestamp - window).
3. `record_control_mark(repo_root, mission_id, name)` reads the existing set, adds `name`, recomputes the highest, prunes names older than the window and writes via the existing `write_mark`. Only the lock-holding engine acknowledges, so it is single-writer.
4. Add `pub fn read_acknowledged_control_names(...) -> Vec<String>` (or equivalent).
5. Rewrite `is_replayed(name)`:
   - no mark means false;
   - name in the acknowledged set means true;
   - a name timestamp more than the window below the highest timestamp means true;
   - a name whose timestamp prefix does not parse means true if `<=` mark;
   - otherwise false.
6. Keep the quarantine reason text for real replays. `peek_interrupt` must use the same rule.
7. If `acknowledge` is not `pub`, make it `pub` (the orchestrator already calls it) so integration tests can use it.
Do not change the control file JSON format, signing, `events.rs` or `types.rs`.

TESTS. Read the existing `replay_tests` module (`an_acknowledged_control_file_cannot_be_replayed`) for how to write a signed file under a chosen name.
In control.rs `mod replay_tests` (names start with `control_late_landing_`):
1. `control_late_landing_older_name_is_drained`: acknowledge signed N2, then land signed N1 < N2 (within the window). `drain` returns N1's command and no `.bad` file exists.
2. `control_late_landing_acknowledged_name_is_still_refused`: after acknowledging N1 and N2, re-landing either is quarantined.
3. `control_late_landing_beyond_window_is_refused`: a name whose timestamp is more than the window below the mark is quarantined.
4. `control_late_landing_mark_first_line_is_highest`: `read_control_mark` returns the highest acknowledged name after out-of-order acknowledgements.
In `crates/engine/tests/control_digest_test.rs` (names start with `concurrent_control_commands_`):
5. `concurrent_control_commands_out_of_order_landing_applies_both_once`: `enqueue` A then B. Move A's file out of `control/` to a sibling temp dir, drain and acknowledge B, move A back, then drain and acknowledge again. Both commands are applied exactly once, a further drain is empty, and no `.bad` file exists.
6. `concurrent_control_commands_threads_apply_each_once`: two threads each `enqueue` 20 distinct commands while the main thread loops drain+acknowledge. After joining, drain until empty. All 40 commands are applied exactly once and no `.bad` file exists.

WORKING RULES. (1) Write the tests FIRST and run them against the unmodified code. Tests 1 and 5 must FAIL; keep that output for testEvidence. (2) Run only filtered tests, in this order: `cargo test -p kranz-engine --lib control_late_landing_`, `cargo test -p kranz-engine --test control_digest_test concurrent_control_commands_`, `cargo test -p kranz-engine --lib control::`, `cargo test -p kranz-engine --test control_digest_test`, `cargo test -p kranz-engine --lib paths::`. Never run the unfiltered engine lib suite or `cargo test --workspace`. (3) Commit as soon as the criteria tests pass. Then run `cargo fmt --all` and `cargo clippy -p kranz-engine --all-targets -- -D warnings`, and commit any fixups. (4) Never touch `crates/engine/src/events.rs` or `crates/engine/src/types.rs`. (5) Add one `- Fixed: ...` bullet at the top of `## Unreleased` in CHANGELOG.md. (6) Use `tempfile` dirs only and leave nothing behind.

Done when:
- a signed file landing after a later-named file was acknowledged is drained, not quarantined (fails on the unmodified code)
- re-landing any acknowledged name is still quarantined as a replay
- a name older than the mark minus CONTROL_REPLAY_WINDOW is quarantined
- read_control_mark still returns the highest acknowledged name (mark file change is additive)
- the out-of-order integration test applies both commands exactly once with no .bad file (fails on the unmodified code)
- 40 concurrently enqueued commands are each applied exactly once with no .bad file
- existing control:: and control_digest_test tests still pass


## Milestone 3 — Merge and status reads refuse a rolled-back log

### 3.1 Checked event reader and PR-handoff refusal

CONTEXT. In `crates/engine/src/event_log.rs`, `pub fn check_no_rollback(paths: &MissionPaths, events: &[Event])` (around lines 201-243) refuses with `EngineError::LogCorruption` when the log's last seq is below the higher of two witnesses: `state.json`'s `last_seq` (via `crate::reducer::read_snapshot`) and the out-of-repo high-water mark (`crate::paths::read_high_water`). It is called only on resume (orchestrator), in `merge/external.rs` when external gates are registered, and in `read_events_and_log_bytes`. `EventLog::read_events` (around line 831) verifies chain/MAC/seal floor but NOT rollback, so a log cut at a line boundary passes it. CONFIRMED DEFECT: merge and status readers use plain `read_events`. Ordering caveat: the engine writes the log first, then the high-water mark, then state.json. A reader running beside a live engine that reads the log and THEN the witnesses can see a witness ahead of its stale log read and falsely report a rollback. The checked reader must therefore read the witnesses BEFORE the log.

FIX.
1. Add `pub fn read_events_checked(paths: &MissionPaths) -> Result<Vec<Event>>` on `EventLog` (or as a free fn in event_log.rs). It reads the snapshot `last_seq` and the high-water mark first, then `read_events(&paths.events_file())`, then applies the same comparison as `check_no_rollback`.
2. Refactor the comparison into a shared private helper so the refusal is identical. Keep `check_no_rollback`'s public signature and resume behaviour. You may make the message operation-neutral (e.g. `refusing to read mission ...`), but it must keep the word `refusing`, the witness name (`high-water mark` / `last snapshot`) and both seq numbers. The existing test `truncation_is_refused_even_when_the_snapshot_is_gone` asserts on those and must keep passing; update its expected wording only if you change `refusing to resume`.
3. In `crates/engine/src/pr_handoff.rs`, switch the mission log read in `assess_mission` (around line 187) to the checked reader so a rolled-back log is refused/errors instead of being assessed.
Do not change `events.rs`/`types.rs`.

TESTS.
In `crates/engine/tests/event_log_test.rs` (names start with `rollback_read_`; reuse the `seeded_log` helper around line 1283, which writes through `EventLog::acquire`/`append` and so records the high-water mark; truncate with the idiom at around lines 1747-1749, rewriting `events.jsonl` to its first line):
1. `rollback_read_checked_refuses_truncated_log`: Err is `LogCorruption` and the message contains `high-water mark`.
2. `rollback_read_checked_accepts_healthy_log`: returns all events.
3. `rollback_read_checked_snapshot_behind_log_is_not_rollback`: a state.json with a lower `last_seq` is accepted.
In `crates/engine/src/pr_handoff.rs` `mod tests`:
4. `rollback_read_pr_handoff_refuses_truncated_log`: build a mission whose log was written through EventLog (so the mark is recorded), truncate it, and assert `assess_mission` errors or returns a refusal naming the rollback. Read the existing pr_handoff tests for setup.

WORKING RULES. (1) Write the tests FIRST and run them against the unmodified code. Test 4 must FAIL; tests 1-3 will not compile, which counts as failing. Keep that output for testEvidence. (2) Run only filtered tests, in this order: `cargo test -p kranz-engine --test event_log_test rollback_read_`, `cargo test -p kranz-engine --lib rollback_read_pr_handoff_`, `cargo test -p kranz-engine --test event_log_test`, `cargo test -p kranz-engine --lib pr_handoff::`. Never run the unfiltered engine lib suite or `cargo test --workspace`. (3) Commit as soon as the criteria tests pass. Then run `cargo fmt --all` and `cargo clippy -p kranz-engine --all-targets -- -D warnings`, and commit any fixups. (4) Never touch `crates/engine/src/events.rs` or `crates/engine/src/types.rs`. (5) Add one `- Fixed: ...` bullet at the top of `## Unreleased` in CHANGELOG.md. (6) Use `tempfile` dirs only and leave nothing behind.

Done when:
- read_events_checked refuses a log truncated below its high-water mark with LogCorruption naming the high-water mark
- read_events_checked accepts a healthy log and a snapshot behind the log
- read_events_checked reads both witnesses before reading the log (visible in the code)
- check_no_rollback keeps its signature and resume still refuses a truncated log
- PR-handoff assessment refuses a rolled-back log (fails on the unmodified code)

### 3.2 Engine merge path refuses a rolled-back log

CONTEXT. A checked reader `read_events_checked(paths: &MissionPaths)` now exists in `crates/engine/src/event_log.rs`. It reads the high-water mark and the state.json snapshot first, then the log, and refuses with `EngineError::LogCorruption` (message contains `refusing` and `high-water mark`) when the log ends below either witness. CONFIRMED DEFECT in the engine merge path:
- `crates/engine/src/merge.rs` (around line 422, in `merge_mission_with_external_evidence`) reads the log with plain `EventLog::read_events`.
- `crates/engine/src/merge/external.rs` `Audit::open` (around lines 36-41) first reads with plain `read_events`, and when no external gates are registered it returns `Ok(None)` BEFORE the rollback check at around lines 48-49.
So in the usual no-external-gates case, a mission whose log was cut back (e.g. to before a later `MissionAbandoned`) merges.

FIX. Switch the mission-log reads at merge.rs (around line 422) and at the first read in `merge/external.rs` `Audit::open` to `read_events_checked`, so the refusal happens before any merge decision whether or not external gates are registered. The second read plus the explicit `check_no_rollback` in Audit::open may then be simplified, but behaviour with gates registered must not weaken. Leave the stage re-read (around line 226) alone unless it is trivially the same call. Do not change `events.rs`/`types.rs` or merge semantics for healthy logs.

TESTS, in `crates/engine/tests/merge_test.rs` (names start with `rollback_read_merge_`). Read the existing merge_test helpers for how a completed mission with a mission branch is set up and merged. Make sure the mission log is written through `EventLog::acquire`/`append` so the high-water mark is recorded; if the helper writes raw lines, extend it or add a small helper.
1. `rollback_read_merge_refuses_truncated_log`: a completed mission with NO external gates registered, whose `events.jsonl` is truncated to fewer lines. The public merge entry used by the server merge route returns Err mentioning the rollback/high-water mark, and the base branch ref is unchanged.
2. `rollback_read_merge_healthy_log_still_merges`: the same setup without truncation still merges (guards against over-refusal).

WORKING RULES. (1) Write the tests FIRST and run `cargo test -p kranz-engine --test merge_test rollback_read_merge_` against the unmodified code. Test 1 must FAIL; keep that output for testEvidence. (2) Run only filtered tests, in this order: `cargo test -p kranz-engine --test merge_test rollback_read_merge_`, `cargo test -p kranz-engine --test merge_test`, `cargo test -p kranz-engine --lib merge`. Never run the unfiltered engine lib suite or `cargo test --workspace`. (3) Commit as soon as the criteria tests pass. Then run `cargo fmt --all` and `cargo clippy -p kranz-engine --all-targets -- -D warnings`, and commit any fixups. (4) Never touch `crates/engine/src/events.rs` or `crates/engine/src/types.rs`. (5) Add one `- Fixed: ...` bullet at the top of `## Unreleased` in CHANGELOG.md. (6) Use `tempfile` dirs only and leave nothing behind.

Done when:
- merging a completed mission whose log was truncated below its high-water mark fails with a rollback refusal and leaves the base branch unchanged, with no external gates registered (fails on the unmodified code)
- a healthy completed mission still merges
- existing merge_test tests still pass

### 3.3 Server merge and status routes refuse a rolled-back log

CONTEXT. A checked reader `read_events_checked(paths: &MissionPaths)` exists in `kranz_engine::event_log`. It reads the high-water mark and the state.json snapshot first, then the log, and refuses with `EngineError::LogCorruption` (message contains `refusing` and `high-water mark`) when the log ends below a witness. CONFIRMED DEFECT in `crates/server`: these sites fold the full log with plain `EventLog::read_events`, so a rolled-back log is served as current state and can be merged:
- `src/host.rs` `MissionHost::merge` (around line 956), behind `POST /missions/{id}/merge`;
- `src/rest.rs` `fold_log` (around line 1312) and the full-log reads around lines 78 (mission list), 240 (`GET /api/missions/{id}/state`), 336, 435 and 1050;
- `src/ws.rs` (around lines 102, 141, 212);
- `src/multi.rs` (around line 221).

FIX. Switch every site that reads the FULL log to fold or judge mission state to `read_events_checked`. A rolled-back log must then be handled at each site EXACTLY as that site already handles a log whose chain fails to verify (another `LogCorruption`): the same status code or omission behaviour. Do not invent new response shapes. Incremental/tail reads (`read_events_after` around rest.rs line 688, `read_tail_events` around line 1069) are out of scope; leave them. Do not change `events.rs`/`types.rs`.

TESTS, in `crates/server/tests/server_test.rs` (names start with `rollback_read_`). Reuse the helpers `setup`, `seed_mission`, `seed_diffable_mission`, `mark_mission_complete`, `merge_app`, `get_json` and `post_json` (read them first). Ensure the seeded log is written through `kranz_engine::event_log::EventLog::acquire`/`append` so the high-water mark is recorded; if a helper writes raw lines, add a variant that does not. Truncate by rewriting `events.jsonl` to fewer lines.
1. `rollback_read_state_route_refuses_truncated_log`: GET `/api/missions/{id}/state` returns a non-2xx status.
2. `rollback_read_merge_route_refuses_truncated_log`: a completed diffable mission, truncated; POST merge is refused (non-2xx) and the base branch is not advanced.
3. `rollback_read_missions_list_treats_truncated_log_as_corrupt`: GET `/api/missions` handles the truncated mission the same way it handles a mission whose log has a broken hash chain (build that control case in the same test and assert equal treatment).

WORKING RULES. (1) Write the tests FIRST and run `cargo test -p kranz-server --test server_test rollback_read_` against the unmodified code. Tests 1 and 2 must FAIL; keep that output for testEvidence. (2) Run only filtered tests, in this order: `cargo test -p kranz-server --test server_test rollback_read_`, `cargo test -p kranz-server --test server_test merge`, `cargo test -p kranz-server --test server_test missions`, `cargo test -p kranz-server --lib`. Never run `cargo test --workspace`. (3) Commit as soon as the criteria tests pass. Then run `cargo fmt --all` and `cargo clippy -p kranz-server --all-targets -- -D warnings`, and commit any fixups. (4) Never touch `crates/engine/src/events.rs` or `crates/engine/src/types.rs`. (5) Add one `- Fixed: ...` bullet at the top of `## Unreleased` in CHANGELOG.md. (6) Use `tempfile` dirs only and leave nothing behind.

Done when:
- GET /api/missions/{id}/state is non-2xx for a log truncated below its high-water mark (fails on the unmodified code)
- POST merge is refused for a truncated completed mission and the base branch is not advanced (fails on the unmodified code)
- the mission list treats a truncated log the same as a broken-chain log
- every full-log state read in host.rs, rest.rs, ws.rs and multi.rs uses the checked reader
- existing server_test merge and missions tests still pass

### 3.4 kranz status refuses a rolled-back log

CONTEXT. A checked reader `read_events_checked(paths: &MissionPaths)` exists in `kranz_engine::event_log`. It reads the high-water mark and the state.json snapshot first, then the log, and refuses with `EngineError::LogCorruption` (message contains `refusing` and `high-water mark`) when the log ends below a witness. CONFIRMED DEFECT: `crates/cli/src/commands.rs` `load_state` (around lines 963-969) reads the log with plain `EventLog::read_events` and folds it. That helper serves `kranz status`, `permission list` and the other read commands, so a log cut back at a line boundary is reported as current state.

FIX. Make `load_state` use `read_events_checked`, so a rolled-back log surfaces as an error. Also switch any other full-log state fold in commands.rs that feeds a status-style read. Do not change `events.rs`/`types.rs`.

TESTS, in `crates/cli/tests/cli_test.rs` (names start with `rollback_read_`). Do NOT use cli_test's `write_events` helper: it writes unsealed lines and records no high-water mark. Build the log with `kranz_engine::event_log::EventLog::acquire` + `append` in a tempdir repo, then truncate `events.jsonl` to its first line.
1. `rollback_read_cli_status_refuses_truncated_log`: `commands::load_state` (public; see its use around cli_test.rs line 752) returns Err whose text contains `high-water mark`.
2. `rollback_read_cli_status_accepts_healthy_log`: the same untruncated log loads.

WORKING RULES. (1) Write the tests FIRST and run `cargo test -p kranz --test cli_test rollback_read_` against the unmodified code. Test 1 must FAIL; keep that output for testEvidence. (2) Run only filtered tests, in this order: `cargo test -p kranz --test cli_test rollback_read_`, `cargo test -p kranz --test cli_test status`. Never run `cargo test --workspace`. (3) Commit as soon as the criteria tests pass. Then run `cargo fmt --all` and `cargo clippy -p kranz --all-targets -- -D warnings`, and commit any fixups. (4) Never touch `crates/engine/src/events.rs` or `crates/engine/src/types.rs`. (5) Add one `- Fixed: ...` bullet at the top of `## Unreleased` in CHANGELOG.md. (6) Use `tempfile` dirs only and leave nothing behind.

Done when:
- load_state errors with a high-water-mark refusal on a truncated sealed log (fails on the unmodified code)
- load_state still loads a healthy sealed log
- existing cli_test status tests still pass
