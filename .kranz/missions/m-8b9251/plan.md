# Mission plan — m-8b9251

**Goal:** Make a mission's build output visible and bounded: record the integration worktree's size and the free space on its volume at milestone boundaries, block the milestone with a disk cause naming the size and path when free space falls below an operator floor, and have `kranz abandon` and `kranz clean` print the size of ignored files in a kept worktree and remove that output only when the operator passes `--remove-ignored`.

Branch `kranz/mission-m-8b9251` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Commands** (4; each is a prefix, so `x` also allows `x <anything>`):
- `git diff $KRANZ_BASE_SHA -- crates/engine/src/types.rs`
- `git diff $KRANZ_BASE_SHA -- crates/engine/src/events.rs`
- `git diff --stat $KRANZ_BASE_SHA`
- `git grep -nE 'fn [a-z0-9_]*disk_footprint' $KRANZ_BASE_SHA -- crates`

**Write paths** (23; glob patterns the mission may change):
- `crates/engine/src/disk_footprint.rs`
- `crates/engine/src/lib.rs`
- `crates/engine/src/types.rs`
- `crates/engine/src/config.rs`
- `crates/engine/src/contract_health.rs`
- `crates/engine/src/block_context_tests.rs`
- `crates/engine/src/outcomes/**`
- `crates/engine/src/orchestrator.rs`
- `crates/engine/src/orchestrator/**`
- `crates/engine/src/git_ops.rs`
- `crates/engine/src/mission_catalog.rs`
- `crates/engine/tests/mission_test.rs`
- `crates/engine/tests/worktree_isolation.rs`
- `crates/engine/tests/config_trust_test.rs`
- `crates/server/src/**`
- `crates/cli/src/cli.rs`
- `crates/cli/src/commands.rs`
- `crates/cli/tests/cli_test.rs`
- `docs/outcome-reasons.md`
- `docs/config-composition.md`
- `docs/protocol.md`
- `docs/knowledge/**`
- `CHANGELOG.md`

## Cost estimate

Estimated **$6.06 – $39.78** (expected ~$18.10). Rough estimate — live usage is authoritative; based on 62 completed mission(s).

Context-fit check (corpus p90 over 73 plan(s): 5098 chars / 25 files):
- **f-1-3** (Record the worktree footprint at milestone boundaries and block below the floor) — spec is 5904 chars (corpus p90: 5098)
- **f-2-1** (Engine: size of ignored files in kept worktrees and an opt-in remove-ignored policy) — spec is 5425 chars (corpus p90: 5098)

## Considered alternatives

**Chosen approach:** Record sizes as orchestrator.decision records, a scoping-sanctioned form that leaves events.rs untouched. Add one additive BlockCause::Disk variant and one operator-only diskFloorBytes key (default 5 GiB, 0 disables). Check the floor only at milestone start and before each validation round, with a time-limited, no-follow walk. Add an opt-in IgnoredPolicy for abandon and clean, exposed as --remove-ignored. This keeps contract change minimal and puts each behaviour in a feature small enough for one worker session.

Rejected shapes:
- **Add a typed optional disk-footprint field to milestone.started and milestone.completed** — Cleaner for dashboards, but it means sweeping ~100 multi-line struct literals across 4 crates (lesson m-777557) and a larger contract change, for evidence a decision record already carries.
- **Measure the worktree after every worker run or command and block mid-feature** — Catches growth sooner but walks a 40+ GB tree many times per milestone, which the scoping answers explicitly rule out.
- **Default the floor to 10 GiB, or leave it off by default** — 10 GiB would make in-process mission tests block on machines with less free space (this one has ~21 GiB), which makes contract runs flaky. Off by default would leave the 2026-11-16 failure mode unguarded unless the operator remembers to opt in.
- **Let --remove-ignored delete only paths under target/** — Safer for local .env files but specific to Rust projects. An explicit, documented operator opt-in that still keeps modified and untracked work is the decided D-X.

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** The time-bounded tree-size walk, the floor decision, the size rendering, the disk block cause and the operator-only floor key are covered by at least ten new engine unit tests whose names start with `disk_footprint`, and all of them pass.
  `out=$(cargo test -p kranz-engine --lib disk_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]+ passed'`
- **[a2]** A two-milestone mission test records the integration worktree's size and free space at each milestone start. The worktree grows during ms-1, and the record at the start of ms-2 shows a larger size than the record at the start of ms-1.
  `out=$(cargo test -p kranz-engine --test mission_test disk_footprint_records_worktree_growth_between_milestones 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'`
- **[a3]** A mission test with the disk floor set above the available free space ends Blocked. The first milestone is blocked with owner `engine` and cause `disk`, the reason names the worktree path and its size in bytes, and no worker session is started.
  `out=$(cargo test -p kranz-engine --test mission_test disk_footprint_floor_above_free_space_blocks_the_milestone 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'`
- **[a4]** Engine tests named `disk_footprint*` in worktree_isolation pass, and there are at least three of them. Abandon keeps a worktree that holds ignored files and reports their size, leaving the directory and files in place. With the remove-ignored policy, a worktree whose only uncommitted content is ignored files is removed and the discarded size is reported. With that policy, a worktree that also holds an untracked or modified file is still kept.
  `out=$(cargo test -p kranz-engine --test worktree_isolation disk_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`
- **[a5]** Running the real `kranz abandon` binary on a mission whose worktree holds ignored files prints a line with the worktree path and the ignored files' size in bytes, and leaves the directory and files in place. `kranz abandon --remove-ignored` removes such a worktree and prints the size it discarded. `kranz clean` parses `--remove-ignored`. At least two new CLI tests named `disk_footprint*` cover this and pass.
  `out=$(cargo test -p kranz --test cli_test disk_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'`
- **[a6]** Anti-vacuity: at the base commit, no test function in the workspace has `disk_footprint` in its name, so every test the `disk_footprint` filters run is new in this mission.
  `! git grep -nE 'fn [a-z0-9_]*disk_footprint' $KRANZ_BASE_SHA -- crates`
- **[a7]** The existing abandon and kept-worktree behaviour is unchanged: the pre-existing worktree_isolation abandon tests still pass.
  `out=$(cargo test -p kranz-engine --test worktree_isolation abandon 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'`
- **[a8]** The pre-mission start-time disk check (`mission_build_footprint`) still behaves as before: its tests pass.
  `out=$(cargo test -p kranz-engine --lib mission_build_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -40; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'`
- **[a9]** The whole engine mission test suite still passes with the new milestone-boundary records and floor check in place.
  `cargo test -p kranz-engine --test mission_test`
- **[a10]** The whole engine library test suite still passes, including orchestrator, contract-health and outcome-reason tests.
  `cargo test -p kranz-engine --lib`
- **[a11]** The CLI's config-composition audit still passes with the new `--remove-ignored` flag present.
  `cargo test -p kranz composition_audit`
- **[a12]** Contract files change additively only. The diff of `crates/engine/src/types.rs` against the base removes no line, and `crates/engine/src/events.rs` is unchanged, so no event kind or event field is added: sizes are recorded as decision records.
  `git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/events.rs && ! git diff $KRANZ_BASE_SHA -- crates/engine/src/types.rs | grep -E '^-[^-]'`
- **[a13]** Out-of-scope options stay out of scope: the workspace Cargo.toml (including build profiles) and any .cargo config are unchanged, and no added line under crates/ sets or shares CARGO_TARGET_DIR.
  `git diff --quiet $KRANZ_BASE_SHA -- Cargo.toml .cargo && ! git diff $KRANZ_BASE_SHA -- crates | grep -E '^\+.*CARGO_TARGET_DIR'`
- **[a14]** The workspace is formatted.
  `cargo fmt --all -- --check`
- **[a15]** The workspace builds without clippy warnings.
  `cargo clippy --workspace --all-targets -- -D warnings`
- **[a16]** The disk-floor block reason is actionable. An operator reading only the `milestone.blocked` reason learns the free space, the floor, the worktree path and its size, and what to do: free disk space, for example the build output under that worktree, or have the operator lower `diskFloorBytes`; then resume. The milestone-boundary decision record states the same figures. *(agent judgement)*
- **[a17]** Nothing written for this mission writes to or deletes from the primary checkout. Size measurement is read-only and never follows symlinks, and its cost is bounded by a time limit and an entry cap. Removal happens only with the explicit `--remove-ignored` opt-in, only for registered mission worktrees whose sole uncommitted content is ignored files, and only through `git worktree remove` without `--force`, so modified, untracked or locked worktrees are still kept. The printed kept and removed lines are clear about the size and the path. *(agent judgement)*
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a6] ! git grep -nE 'fn [a-z0-9_]*disk_footprint' $KRANZ_BASE_SHA -- crates; [a7] out=$(cargo test -p kranz-engine --test worktree_isolation abandon 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'; [a8] out=$(cargo test -p kranz-engine --lib mission_build_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -40; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'; [a9] cargo test -p kranz-engine --test mission_test
base-expected-to-fail (benign): [a1] out=$(cargo test -p kranz-engine --lib disk_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]+ passed'; [a2] out=$(cargo test -p kranz-engine --test mission_test disk_footprint_records_worktree_growth_between_milestones 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'; [a3] out=$(cargo test -p kranz-engine --test mission_test disk_footprint_floor_above_free_space_blocks_the_milestone 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'; [a4] out=$(cargo test -p kranz-engine --test worktree_isolation disk_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'; [a5] out=$(cargo test -p kranz --test cli_test disk_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'
not linted (never run on the base): [a10] cargo test -p kranz-engine --lib; [a11] cargo test -p kranz composition_audit; [a12] git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/events.rs && ! git diff $KRANZ_BASE_SHA -- crates/engine/src/types.rs | grep -E '^-[^-]'; [a13] git diff --quiet $KRANZ_BASE_SHA -- Cargo.toml .cargo && ! git diff $KRANZ_BASE_SHA -- crates | grep -E '^\+.*CARGO_TARGET_DIR'; [a14] cargo fmt --all -- --check; [a15] cargo clippy --workspace --all-targets -- -D warnings

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: FAIL
  [a11] cargo test filter `composition_audit` collides with an existing test at crates/cli/src/cli.rs:1483 (`fn composition_audit_guard_weakening_flags_are_dangerously_prefixed_or_enumerated`) — the gate can pass on pre-existing tests with zero implementation; the filter must match ONLY the not-yet-written tests: `cargo test -p kranz composition_audit`
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a6] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `! git grep -nE 'fn [a-z0-9_]*disk_footprint' $KRANZ_BASE_SHA -- crates`
  [a7] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `out=$(cargo test -p kranz-engine --test worktree_isolation abandon 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'`
  [a8] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `out=$(cargo test -p kranz-engine --lib mission_build_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -40; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'`
  [a9] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo test -p kranz-engine --test mission_test`
- env-sensitive: PASS
- swallowed-output: FAIL
  [a1] captures `$out` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test -p kranz-engine --lib disk_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]+ passed'`
  [a1] the final pipeline ends in a quiet grep with no earlier `tee` and no printed capture of the command's output — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test -p kranz-engine --lib disk_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]+ passed'`
  [a2] captures `$out` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test -p kranz-engine --test mission_test disk_footprint_records_worktree_growth_between_milestones 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'`
  [a2] the final pipeline ends in a quiet grep with no earlier `tee` and no printed capture of the command's output — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test -p kranz-engine --test mission_test disk_footprint_records_worktree_growth_between_milestones 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'`
  [a3] captures `$out` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test -p kranz-engine --test mission_test disk_footprint_floor_above_free_space_blocks_the_milestone 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'`
  [a3] the final pipeline ends in a quiet grep with no earlier `tee` and no printed capture of the command's output — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test -p kranz-engine --test mission_test disk_footprint_floor_above_free_space_blocks_the_milestone 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'`
  [a4] captures `$out` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test -p kranz-engine --test worktree_isolation disk_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`
  [a4] the final pipeline ends in a quiet grep with no earlier `tee` and no printed capture of the command's output — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test -p kranz-engine --test worktree_isolation disk_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. ([3-9]|[1-9][0-9]+) passed'`
  [a5] captures `$out` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test -p kranz --test cli_test disk_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'`
  [a5] the final pipeline ends in a quiet grep with no earlier `tee` and no printed capture of the command's output — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test -p kranz --test cli_test disk_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. ([2-9]|[1-9][0-9]+) passed'`
  [a7] captures `$out` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test -p kranz-engine --test worktree_isolation abandon 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'`
  [a7] the final pipeline ends in a quiet grep with no earlier `tee` and no printed capture of the command's output — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test -p kranz-engine --test worktree_isolation abandon 2>&1); s=$?; printf '%s\n' "$out" | tail -60; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'`
  [a8] captures `$out` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test -p kranz-engine --lib mission_build_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -40; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'`
  [a8] the final pipeline ends in a quiet grep with no earlier `tee` and no printed capture of the command's output — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test -p kranz-engine --lib mission_build_footprint 2>&1); s=$?; printf '%s\n' "$out" | tail -40; [ "$s" -eq 0 ] && printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'`


## Milestone 1 — A running mission records and bounds its disk footprint

### 1.1 Time-bounded tree-size walk and floor decision (disk_footprint module)

Context: kranz is a Rust workspace; the engine crate is `kranz-engine` at crates/engine. `crates/engine/src/disk_preflight.rs` (ticket `mission-build-footprint`) already has `available_bytes(path) -> Option<u64>` (statvfs f_bavail*f_frsize on unix, None elsewhere), `gib(bytes) -> String`, and a capped size walk `dir_size_capped_with_entry_limit` that uses cap_std `Dir::open_ambient_dir` + `open_dir_nofollow` + `symlink_metadata` so it never follows symlinks. That walk has a byte cap and an entry cap but NO time limit. Read that file first and reuse its no-follow technique.

Task: add a new module `crates/engine/src/disk_footprint.rs` (register it in crates/engine/src/lib.rs as `pub mod disk_footprint;`) providing:
1. `#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)] pub struct TreeSize { pub bytes: u64, pub complete: bool }`. `complete == false` means the walk stopped at a limit and `bytes` is a lower bound.
2. `#[derive(Debug, Clone, Copy)] pub struct WalkLimits { pub deadline: std::time::Duration, pub max_entries: usize }`. Add `pub const MILESTONE_WALK_LIMITS: WalkLimits` (deadline 20 s, max_entries 2_000_000) and `pub const CLEANUP_WALK_LIMITS: WalkLimits` (deadline 30 s, max_entries 2_000_000).
3. `pub fn measure_tree(path: &Path, limits: WalkLimits) -> TreeSize`. It sums the byte lengths of regular files (apparent size) under `path`, never following symlinks; symlinks and special files count 0. If `path` itself is a regular file (checked no-follow), return its length with complete=true. If `path` is missing or unreadable, return bytes 0, complete true. Check the deadline (std::time::Instant) at least every directory and every 1024 entries. When the deadline or the entry cap is hit, return the running total with complete=false. Unreadable subdirectories are skipped (complete stays true; note that in a comment).
4. `pub const DEFAULT_DISK_FLOOR_BYTES: u64 = 5 * 1024 * 1024 * 1024;` and `pub fn effective_floor(configured: Option<u64>) -> u64` (None -> DEFAULT_DISK_FLOOR_BYTES, Some(n) -> n; 0 means disabled).
5. `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum FloorCheck { Clear, Below { free_bytes: u64, floor_bytes: u64 } }` and `pub fn check_floor(free: Option<u64>, floor_bytes: u64) -> FloorCheck`. It returns Below only when floor_bytes > 0, free is Some, and free < floor. Unmeasurable free space (None) is Clear: never fabricate a block, mirroring disk_preflight's rule.
6. `pub fn render_bytes(bytes: u64) -> String` renders adaptive binary units plus the exact count, e.g. `512.0 KiB (524288 bytes)`, `46.2 GiB (49606787072 bytes)`, `0 B (0 bytes)`. `pub fn render_size(size: TreeSize) -> String` is the same, prefixed with `at least ` when !complete.

Do NOT change the behaviour of disk_preflight.rs; its existing `mission_build_footprint_*` tests must still pass. You may leave it untouched.

Tests: add a `#[cfg(test)] mod tests` in disk_footprint.rs. EVERY new test name must start with `disk_footprint_` (contract filter; no existing test has that prefix). Required tests, at least 6:
- disk_footprint_measure_sums_file_bytes (nested dirs with known byte counts; complete=true)
- disk_footprint_measure_never_follows_symlinks (#[cfg(unix)]; a symlink to a large external dir counts 0)
- disk_footprint_measure_stops_at_the_entry_cap (complete=false, bytes is a lower bound)
- disk_footprint_measure_stops_at_the_deadline (Duration::ZERO deadline on a non-empty tree gives complete=false)
- disk_footprint_measure_a_single_file_and_a_missing_path
- disk_footprint_floor_blocks_only_below_a_positive_floor (below gives Below; equal or above gives Clear; None free gives Clear; floor 0 with free 0 gives Clear)
- disk_footprint_render_size_names_exact_bytes_and_marks_partial

Verification commands, in priority order (run only these; do NOT run `cargo test --workspace`):
1. `cargo test -p kranz-engine --lib disk_footprint`
2. `cargo test -p kranz-engine --lib mission_build_footprint`
3. `cargo clippy -p kranz-engine --all-targets -- -D warnings` and `cargo fmt --all -- --check`
Commit as soon as the criteria-encoding tests pass, then run the remaining checks and commit fixes.

Done when:
- measure_tree sums regular-file byte lengths under a directory and reports complete=true when no limit is hit
- measure_tree never follows a symlink (an external tree behind a symlink contributes 0 bytes)
- measure_tree returns complete=false with a lower-bound byte count when the entry cap or the deadline is hit (a zero deadline on a non-empty tree is incomplete)
- measure_tree on a single regular file returns its length; on a missing path returns 0 bytes, complete
- check_floor returns Below only for a positive floor with measured free space strictly below it; unmeasurable free space or floor 0 is Clear
- effective_floor(None) is 5 GiB and effective_floor(Some(n)) is n
- render_size includes the exact byte count and prefixes `at least ` for an incomplete walk
- all new tests are named disk_footprint_* and pass under `cargo test -p kranz-engine --lib disk_footprint`; mission_build_footprint tests still pass

### 1.2 Disk block cause and operator-only disk floor config key

Context: kranz-engine (crates/engine). `crates/engine/src/types.rs` is a CONTRACT FILE: change it ADDITIVELY ONLY. Add lines; never remove or rewrite an existing line (a contract assertion checks that `git diff $KRANZ_BASE_SHA -- crates/engine/src/types.rs` has no removed lines). Do NOT touch crates/engine/src/events.rs at all.

A prior feature added `crates/engine/src/disk_footprint.rs` with `DEFAULT_DISK_FLOOR_BYTES` (5 GiB) and `effective_floor(Option<u64>) -> u64`. Read it.

Tasks:
1. types.rs `pub enum BlockCause` (around line 37, serde camelCase, ends with `#[default] #[serde(other)] Unknown`): add a new variant `Disk,` on its own line immediately BEFORE the `#[default]` attribute line, with a doc comment: free disk space on the mission worktree's volume fell below the operator's disk floor. It serializes as "disk".
2. types.rs `pub struct MissionConfig`: add a field as new lines just before the closing brace, after `contract_command_timeout_secs`:
   `/// Free-space floor in bytes ... Absent means disk_footprint::DEFAULT_DISK_FLOOR_BYTES (5 GiB); 0 disables the check. Operator-only.` plus `#[serde(default, skip_serializing_if = "Option::is_none")] pub disk_floor_bytes: Option<u64>,` (camelCase key `diskFloorBytes`). In `impl Default for MissionConfig`, add `disk_floor_bytes: None,` as a new line (do not reflow other lines). Then fix every other `MissionConfig { ... }` struct literal in the workspace that lists fields without `..` (compile errors show them); add the new line only.
3. crates/engine/src/config.rs `CONFIG_TRUST_RULES` (around line 563): add `ConfigTrustRule::operator_only("diskFloorBytes", PatchClass::Never, "it sets the free-space floor below which the engine blocks a mission; a repository could switch the safeguard off")`, mirroring the `contractCommandTimeoutSecs` rule. Mirror the existing project-layer refusal test for contractCommandTimeoutSecs (search config.rs tests for `must be refused from the project layer`) as `disk_footprint_floor_key_is_refused_from_the_project_layer`.
4. crates/engine/src/contract_health.rs: the exhaustive `classify_block` match (around line 74) gets `BlockCause::Disk => "disk"`. Add a `pub disk: u64` counter to the per-cause counts struct next to the others (around line 60) and count it wherever the other labels are counted. Follow the existing pattern exactly, including any test table around line 221. If the struct is constructed literally in crates/server or elsewhere, add the field there too.
5. crates/engine/src/outcomes/reasons.rs `block_category` (around line 181): map `BlockContext { owner: BlockOwner::Engine, cause: BlockCause::Disk }` to `Category::EnvironmentPrerequisite` (like Authentication).
6. Fix any other exhaustive `match` on BlockCause that the compiler flags.
7. Docs: grep docs/ for `fix-cycle-cap` / `fixCycleCap` / `contractCommandTimeoutSecs` and add the `disk` cause and the `diskFloorBytes` key alongside, briefly (docs/outcome-reasons.md, docs/config-composition.md trust-rule inventory if it lists operator-only keys, and any block-cause list in docs/knowledge/).

Tests: every new test name must start with `disk_footprint_`. At least 4 new lib tests:
- disk_footprint_block_cause_disk_round_trips_as_disk (serde: `{"owner":"engine","cause":"disk"}` deserializes to BlockContext::engine(BlockCause::Disk) and back; put it in crates/engine/src/block_context_tests.rs or beside it)
- disk_footprint_contract_health_counts_disk_blocks
- disk_footprint_disk_block_is_an_environment_prerequisite (outcomes reasons tests)
- disk_footprint_floor_key_is_refused_from_the_project_layer (config.rs tests)

Verification commands, in priority order (do NOT run `cargo test --workspace`):
1. `cargo test -p kranz-engine --lib disk_footprint`
2. `git diff $KRANZ_BASE_SHA -- crates/engine/src/types.rs | grep -E '^-[^-]'` must print nothing; `git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/events.rs` must succeed
3. `cargo test -p kranz-engine --lib contract_health` and `cargo test -p kranz-engine --lib outcomes` and `cargo test -p kranz-engine --test config_trust_test`
4. `cargo build --workspace --all-targets`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`
Commit as soon as the criteria-encoding tests pass.

Done when:
- BlockCause has a Disk variant serializing as "disk"; an engine-owned disk BlockContext round-trips through JSON
- MissionConfig has an optional diskFloorBytes field, absent by default, and every MissionConfig struct literal compiles
- diskFloorBytes set in the project config layer is refused like contractCommandTimeoutSecs
- contract health classifies a disk block as "disk" and counts it in a dedicated counter
- outcome reasons classify an engine disk block as an environment prerequisite
- types.rs diff against the base removes no line and events.rs is unchanged
- new tests are named disk_footprint_* and pass under `cargo test -p kranz-engine --lib disk_footprint`

### 1.3 Record the worktree footprint at milestone boundaries and block below the floor

Context: kranz-engine (crates/engine). Earlier features added:
- `crates/engine/src/disk_footprint.rs`: `measure_tree(path, WalkLimits) -> TreeSize {bytes, complete}`, `MILESTONE_WALK_LIMITS`, `effective_floor(Option<u64>)`, `check_floor(Option<u64>, u64) -> FloorCheck::{Clear, Below{free_bytes, floor_bytes}}`, `render_bytes`, `render_size`.
- `BlockCause::Disk` in types.rs, and `MissionConfig.disk_floor_bytes: Option<u64>`.
`crate::disk_preflight::available_bytes(path) -> Option<u64>` gives free bytes on a path's volume. Read these first. Do NOT edit events.rs or types.rs in this feature: sizes are recorded as `orchestrator.decision` records via `self.emit_decision(summary, Some(detail))` (orchestrator.rs ~line 912).

Run loop facts (crates/engine/src/orchestrator.rs):
- Around line 3204: `if self.state.mission.milestones[mi].status == MilestoneStatus::Pending { let start_sha = self.active_repo().head_sha()?; ... self.emit(EventKind::MilestoneStarted { .. })?; }`. This branch runs once per milestone start.
- The validation round emits `EventKind::MilestoneValidating { milestone_id }` (single site in orchestrator.rs; grep it) before validators run.
- Blocks are emitted like `self.emit(EventKind::MilestoneBlocked { block_context: Some(BlockContext::engine(BlockCause::X)), milestone_id, reason })?;`. The loop then sees the Blocked milestone at step (e) and returns Blocked when no user message is queued.

Task:
1. Add a private orchestrator helper, e.g. `fn record_disk_footprint(&mut self, milestone_id: &str, boundary: &str) -> Result<FloorCheck>`. `boundary` is "start" or "validation". It:
   (a) takes the integration worktree directory, i.e. the working directory of `self.active_repo()` (find the accessor on GitRepo; it is the mission's integration worktree in worktree isolation mode);
   (b) measures it with `measure_tree(path, MILESTONE_WALK_LIMITS)` (blocking IO is acceptable; it is time-bounded);
   (c) reads `available_bytes(path)`;
   (d) computes `floor = effective_floor(self.state.config.disk_floor_bytes)`;
   (e) emits one decision with summary `disk footprint at {milestone_id} {boundary}: worktree {path} {render_size(size)}, {free or \"unknown\"} free on its volume (floor {render_bytes(floor)})` and detail = compact JSON `{"boundary":..,"milestoneId":..,"worktreePath":..,"worktreeBytes":u64,"worktreeComplete":bool,"freeBytes":u64|null,"floorBytes":u64}`;
   (f) returns `check_floor(free, floor)`.
   Path and figures must survive `emit_decision`'s scrub/truncation in the DETAIL. If the scrubber rewrites the worktree path, report that as a blocker in your report; do not bypass the scrubber.
2. Call it right after MilestoneStarted is emitted (inside the Pending branch only, so it runs once per milestone start, never per feature or per command). On `FloorCheck::Below{free_bytes, floor_bytes}`, emit MilestoneBlocked with `block_context: Some(BlockContext::engine(BlockCause::Disk))`, then `continue` the loop so the blocked-milestone handling runs and no feature starts. Reason text (must name the size and the path): `disk floor reached at {milestone_id} start: {render_bytes(free)} free on the volume of {path}, below the {render_bytes(floor)} floor; the mission worktree {path} takes {render_size(size)}. Free disk space (for example the build output under {path}) or have the operator lower diskFloorBytes (0 disables), then resume.`
3. Call it at the start of the validation round, right after MilestoneValidating is emitted and before any validator or contract command runs. On Below, emit the same block (boundary `validation`) and return from the round without running validators.
4. Do not measure anywhere else (not per feature, not per command). Do not change disk_preflight.rs or work.rs.

Tests in crates/engine/tests/mission_test.rs. Names must start with `disk_footprint_`, exactly these two:
- `disk_footprint_records_worktree_growth_between_milestones`: a TWO-milestone plan (one feature each). Copy the script sequence from an existing two-milestone test in mission_test.rs; search for `ms-2` near line 738–832 and helpers `worker_pass_writing`, `validator_with(json!([]))`, `orch_script`, `judgement`. Set `cfg.disk_floor_bytes = Some(0)` so a low-disk host cannot block. The ms-1 worker writes a file of 512 KiB (e.g. "x".repeat(512*1024)) and commits. Assert: decision records exist whose summary starts with `disk footprint at ms-1 start` and `disk footprint at ms-2 start` (milestone ids as the plan names them), plus at least one `... validation` record. Parse their detail JSON: same non-empty worktreePath, and ms-2 start worktreeBytes >= ms-1 start worktreeBytes + 512*1024. On unix, freeBytes is a number.
- `disk_footprint_floor_above_free_space_blocks_the_milestone` (#[cfg(unix)]): `cfg.disk_floor_bytes = Some(u64::MAX)`. Run the mission. It ends Blocked. A `milestone.blocked` for the first milestone has `block_context == Some(BlockContext::engine(BlockCause::Disk))`. Its reason contains the worktreePath from the start decision record, the exact `({worktreeBytes} bytes)` substring for that record's size, and the word `floor`. No `worker.spawned` event with the worker role exists.
Existing tests may pin exact event sequences or decision counts and break because of the new decision records. Update ONLY such expectations to include the new records, never weakening any other assertion, and list each touched test in your report.

Verification commands, in priority order (do NOT run `cargo test --workspace`):
1. `cargo test -p kranz-engine --test mission_test disk_footprint`
2. `cargo test -p kranz-engine --test mission_test` (full suite; long)
3. `cargo test -p kranz-engine --lib orchestrator` then `cargo test -p kranz-engine --lib`
4. `cargo clippy -p kranz-engine --all-targets -- -D warnings`, `cargo fmt --all -- --check`
Commit as soon as the two new tests pass, then run the rest and commit fixes.

Done when:
- at each milestone start the event log gains one orchestrator.decision recording the integration worktree path, its size in bytes, whether the walk completed, free bytes on its volume and the floor
- a validation-boundary decision record is emitted before validators run
- a worktree that grew during ms-1 shows a larger recorded size at ms-2 start than at ms-1 start (test disk_footprint_records_worktree_growth_between_milestones)
- with the floor above free space the first milestone is blocked with an engine disk BlockContext, the reason names the worktree path and its exact byte size and the floor, and no worker is spawned (test disk_footprint_floor_above_free_space_blocks_the_milestone)
- unmeasurable free space or floor 0 never blocks
- the full mission_test suite and engine lib suite still pass


## Milestone 2 — Abandon and clean report ignored output and remove it only on request

### 2.1 Engine: size of ignored files in kept worktrees and an opt-in remove-ignored policy

Context: kranz-engine (crates/engine). Read:
- `GitRepo::remove_worktree_if_clean` in crates/engine/src/git_ops.rs (~line 2293). It runs `git status --porcelain --ignored` in the worktree; ANY output line keeps the worktree. Otherwise it runs `git worktree remove <path>` WITHOUT --force. Git itself still refuses untracked/modified/locked worktrees but deletes ignored files.
- `MissionWorktreeCleanup` and `remove_clean_mission_worktrees` in crates/engine/src/orchestrator.rs (~lines 8851–8960).
- `abandon_mission`, `remove_worktrees_of_terminal_mission` and `log_worktree_cleanup` in crates/engine/src/mission_catalog.rs (~lines 141–273).
- `crates/engine/src/disk_footprint.rs`: `measure_tree`, `TreeSize {bytes, complete}` (derives Copy/Eq/Serialize), `CLEANUP_WALK_LIMITS`, `render_size`.

Rule that must hold: by DEFAULT nothing that is not committed is removed (existing behaviour, existing tests must still pass unchanged).

Tasks:
1. Add `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)] pub enum IgnoredPolicy { #[default] Keep, Remove }` (in orchestrator.rs next to MissionWorktreeCleanup, or in git_ops.rs, re-exported where convenient).
2. git_ops.rs: add `pub fn remove_worktree_with_policy(&self, path: &Path, policy: IgnoredPolicy) -> Result<WorktreeRemoval>` with `pub enum WorktreeRemoval { Removed { discarded_ignored: Option<TreeSize> }, Kept { reason: String, ignored: Option<TreeSize> } }`.
   - Run `git status --porcelain=v1 --ignored -z` in the worktree. Parse NUL-separated entries; a rename/copy entry (X or Y is R or C) consumes the next NUL field. Entries starting `!! ` are ignored paths, relative to the worktree root; directories end with '/'.
   - If there are ignored entries, measure them: sum `measure_tree(worktree.join(rel), ...)` across entries, sharing ONE overall deadline from CLEANUP_WALK_LIMITS. complete=false if any walk was cut short or the shared deadline passed before all entries were measured. Symlinks are never followed (measure_tree guarantees this).
   - Keep policy: identical decision to today (any entry keeps it). The kept reason string stays as today's text. Return Kept with `ignored: Some(size)` when ignored entries exist, else None.
   - Remove policy: if ANY entry is not `!!` (modified, untracked, conflicted), keep it exactly as Keep would. If ALL entries are `!!`, run `git worktree remove <path>` WITHOUT --force (same arg building as today). On success return Removed { discarded_ignored: Some(size) }; on failure Kept with git's failure detail.
   - Make the existing `remove_worktree_if_clean` a thin wrapper over the Keep policy so its signature and behaviour are unchanged.
3. orchestrator.rs: add two additive fields to `MissionWorktreeCleanup`: `pub kept_ignored: Vec<(PathBuf, TreeSize)>` (kept worktrees that hold ignored files, with their size) and `pub removed_ignored: Vec<(PathBuf, TreeSize)>` (worktrees removed under Remove, with the discarded size). Keep `#[derive(Default, PartialEq, Eq, ...)]`. Add `pub fn remove_mission_worktrees(repo_root, mission_id, policy: IgnoredPolicy) -> MissionWorktreeCleanup` carrying today's body, and make `remove_clean_mission_worktrees(repo_root, mission_id)` call it with Keep.
4. mission_catalog.rs: add `pub fn abandon_mission_with(repo_root, mission_id, reason, force, policy: IgnoredPolicy)` and `pub fn remove_worktrees_of_terminal_mission_with(repo_root, mission_id, policy)`. Existing `abandon_mission` and `remove_worktrees_of_terminal_mission` delegate with Keep, so the server (crates/server/src/host.rs) and other callers are unchanged. The lock-takeover and lock-file 'not attempted' rules apply to both policies unchanged. Extend `log_worktree_cleanup` so its tracing lines include the ignored size (render_size) for kept and removed-with-ignored worktrees.

Tests in crates/engine/tests/worktree_isolation.rs (reuse its helpers `mission_init_repo`, `mission_worktree_name`, `add_test_worktree`, `raw_git`, `is_registered_worktree`, and the existing abandon test ~line 2540 as a template). Names must start with `disk_footprint_`, at least 3:
- disk_footprint_abandon_keeps_ignored_output_and_reports_its_size: worktree commits a .gitignore with `build-output/`, then writes files totalling a known byte count N under build-output/. `abandon_mission` (default) keeps it; directory and files still exist; `cleanup.kept_ignored` has that path with bytes == N and complete == true.
- disk_footprint_remove_ignored_policy_removes_an_ignored_only_worktree: same setup; `abandon_mission_with(.., IgnoredPolicy::Remove)` removes it (dir gone, no longer registered, branch still exists); `removed_ignored` has bytes == N.
- disk_footprint_remove_ignored_policy_still_keeps_untracked_or_modified_work: a worktree with ignored output AND an untracked file is kept under Remove, with its untracked file intact.
Existing worktree_isolation abandon/clean tests must pass unchanged.

Verification commands, in priority order (do NOT run `cargo test --workspace`):
1. `cargo test -p kranz-engine --test worktree_isolation disk_footprint`
2. `cargo test -p kranz-engine --test worktree_isolation abandon` and `cargo test -p kranz-engine --test worktree_isolation worktree`
3. `cargo test -p kranz-engine --lib git_ops`, `cargo build --workspace --all-targets`
4. `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`
Commit as soon as the criteria-encoding tests pass.

Done when:
- by default abandon keeps a worktree holding ignored files, leaves the directory and files in place, and reports the ignored files' exact byte size for that path
- under IgnoredPolicy::Remove a worktree whose only uncommitted content is ignored files is removed via git worktree remove without --force, its branch survives, and the discarded byte size is reported
- under IgnoredPolicy::Remove a worktree that also holds an untracked or modified file is still kept unchanged
- ignored-size measurement never follows symlinks and is bounded by one overall time limit, marking partial results
- existing abandon_mission / remove_worktrees_of_terminal_mission callers and existing worktree_isolation tests are unchanged and pass

### 2.2 CLI: print ignored size beside kept paths and add --remove-ignored to abandon and clean

Context: the CLI crate is package `kranz` (crates/cli). An earlier feature added to kranz-engine:
- `IgnoredPolicy { Keep (default), Remove }`;
- `mission_catalog::abandon_mission_with(repo, id, reason, force, policy)` and `mission_catalog::remove_worktrees_of_terminal_mission_with(repo, id, policy)`;
- `MissionWorktreeCleanup` gained `kept_ignored: Vec<(PathBuf, TreeSize)>` and `removed_ignored: Vec<(PathBuf, TreeSize)>`;
- `kranz_engine::disk_footprint::render_size(TreeSize)`, which renders e.g. `512.0 KiB (524288 bytes)` and prefixes `at least ` when partial.
Read those, then read crates/cli/src/cli.rs (`Abandon` ~line 291, `Clean` ~line 310, and the `composition_audit_*` tests), and crates/cli/src/commands.rs (`cmd_abandon` ~2371, `report_worktree_cleanup` ~2399, `cmd_clean` ~2483, `remove_missions` ~2523, dispatch ~line 437).

Tasks:
1. Add `#[arg(long)] remove_ignored: bool` to both `Abandon` and `Clean`. Doc text: removes a mission worktree whose only uncommitted content is files git ignores (build output, but also e.g. a local .env); worktrees with modified or untracked files are always kept; without this flag nothing uncommitted is ever removed. Map it to IgnoredPolicy and thread it through cmd_abandon (call abandon_mission_with), cmd_clean and remove_missions (call remove_worktrees_of_terminal_mission_with). If remove_missions has other callers, keep them on Keep.
2. `report_worktree_cleanup` output:
   - kept line becomes `kranz: kept worktree {path} ({render_size(size)} of ignored files) of {mission_id}: {reason}` when the path is in kept_ignored, else unchanged;
   - removed line (stdout, when show_removed) becomes `removed worktree {path} (discarded {render_size(size)} of ignored files)` when the path is in removed_ignored, else unchanged.
3. Run `cargo test -p kranz composition_audit`. If the guard-weakening-flag walker flags `--remove-ignored`, add a recorded exception in the enumerated list with the rationale: explicit operator opt-in, never default, only ignored files, git still refuses modified/untracked/locked. Add the matching line to docs/config-composition.md. Do NOT rename the flag.
4. Update the long help of Abandon/Clean in cli.rs and add a CHANGELOG.md entry covering the size record at milestone boundaries, the disk floor block (`diskFloorBytes`, default 5 GiB, 0 disables) and `--remove-ignored`.

Tests in crates/cli/tests/cli_test.rs. Names must start with `disk_footprint_`, at least 2. Use the existing `abandon_on_a_real_parked_draft_fails_the_mission_and_the_ticket` test (~line 2948) as the template for creating a real mission and spawning `env!("CARGO_BIN_EXE_kranz")` with `--repo`.
- disk_footprint_abandon_prints_ignored_size_and_keeps_the_worktree: create a mission (MissionEngine::create with a mock backend, then drop the engine). Register a worktree named like the mission's integration worktree: use the file name of `kranz_engine::orchestrator::mission_worktree_path(&root, &mission_id)`, placed under a separate tempdir, on branch `kranz/mission-{id}` (create the branch with `git worktree add -b` if it does not exist; pass `-c core.autocrlf=false` like worktree_isolation's add_test_worktree). In it, commit a .gitignore containing `build-output/`, then write files totalling N known bytes under build-output/. Run `kranz --repo <root> abandon <id>`. Assert: success; stderr contains the worktree path (compare against the path as git lists it, or its canonical form) and `({N} bytes)`; directory and files still exist.
- disk_footprint_abandon_remove_ignored_removes_build_output: same setup, run with `--remove-ignored`; assert the directory is gone and stdout contains `discarded` and `({N} bytes)`.
- disk_footprint_clean_and_abandon_parse_remove_ignored: Cli::try_parse_from parses `--remove-ignored` on both subcommands and defaults to false.

Verification commands, in priority order (do NOT run `cargo test --workspace`):
1. `cargo test -p kranz --test cli_test disk_footprint`
2. `cargo test -p kranz composition_audit`
3. `cargo test -p kranz --test cli_test abandon` and `cargo test -p kranz --test cli_test clean`
4. `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`
Commit as soon as the criteria-encoding tests pass.

Done when:
- `kranz abandon` on a mission whose worktree holds ignored files prints a kept line with the worktree path and the ignored size including the exact byte count, and the directory and files remain
- `kranz abandon --remove-ignored` removes an ignored-only mission worktree and prints the discarded size
- `kranz clean` and `kranz abandon` both accept --remove-ignored, defaulting to off
- without the flag no uncommitted or ignored content is removed
- the composition_audit tests pass with the new flag
- CHANGELOG and help text describe the size record, the disk floor and --remove-ignored
