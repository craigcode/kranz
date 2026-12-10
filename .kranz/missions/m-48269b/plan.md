# Mission plan — m-48269b

**Goal:** Make the directory size walk in crates/engine/src/disk_footprint.rs report complete: true only when it read every directory it found, and hold open directory handles bounded by tree depth rather than width, while keeping the no-follow property and the existing deadline and entry limits.

Branch `kranz/mission-m-48269b` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Write paths** (5; glob patterns the mission may change):
- `crates/engine/src/disk_footprint.rs`
- `docs/knowledge/validation/gates.md`
- `docs/knowledge/architecture/mission-pipeline.md`
- `docs/knowledge/decisions/inviolable-invariants.md`
- `docs/knowledge/lessons.md`

## Cost estimate

Estimated **$3.71 – $22.07** (expected ~$9.87). Rough estimate — live usage is authoritative; based on 72 completed mission(s).

Context-fit check (corpus p90 over 85 plan(s): 5505 chars / 25 files):
- **f-1-1** (Depth-bounded, honest directory size walk in disk_footprint.rs) — spec is 8746 chars (corpus p90: 5505)

## Considered alternatives

**Chosen approach:** Rewrite only disk_footprint.rs's walk as a frame stack (one open handle per depth level, pending children held as names), with errors other than NotFound making the result incomplete, proven by a re-exec'd low-RLIMIT_NOFILE child plus a cross-platform counting seam; then a separate small knowledge-recheck milestone for the notes that cite the file. This fixes both faults in the one walk that reports `complete`, keeps every caller unchanged, and isolates the freshness churn the lessons warn about.

Rejected shapes:
- **Also fix or merge disk_preflight.rs's duplicate walk onto the new walker** — It does not share code and has no complete flag; merging changes the start-time space estimate semantics (cap-on-entry-limit) and widens scope beyond the ticket, so it is left for a follow-up ticket.
- **Keep Vec<Dir> but re-open each pending directory by full relative path from the root** — Multi-component opens through cap-std can follow intermediate symlinks inside the sandbox and race with swaps, weakening the no-follow property the scoping requires.
- **Prove the handle bound by lowering RLIMIT_NOFILE inside the normal test process** — The limit is process-wide and libtest runs tests in parallel, so it would randomly break unrelated tests; a re-exec'd child isolates it.

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** The new disk_walk_ tests (wide tree sized in full under a counting seam and under a lowered handle limit, an unreadable subdirectory returning complete: false, an unreadable existing root returning complete: false, a missing root being zero bytes and complete, a symlink to a large directory not followed) all pass, and at least five of them run.
  `out=$(cargo test -p kranz-engine --lib disk_walk_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([5-9]|[1-9][0-9]+) passed'`
- **[a2]** Anti-vacuity: the disk_walk_ test filter matched nothing in crates/ at the pinned base commit, and now matches at least five test functions.
  `b=$(git grep -c 'disk_walk_' "$KRANZ_BASE_SHA" -- crates | wc -l | tr -d ' '); h=$(git grep -h -E 'fn disk_walk_[A-Za-z0-9_]+' -- crates | wc -l | tr -d ' '); printf 'base_files_matching=%s\nhead_test_fns=%s\n' "$b" "$h"; [ "$b" -eq 0 ] && [ "$h" -ge 5 ]`
- **[a3]** The existing disk footprint and preflight walk tests (lib tests named disk_footprint_* and mission_build_footprint_*, 20 at the base commit) still pass, and none of them was removed.
  `out=$(cargo test -p kranz-engine --lib -- disk_footprint_ mission_build_footprint_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. (2[0-9]|[3-9][0-9]|[1-9][0-9]{2,}) passed'`
- **[a4]** crates/engine/src/events.rs and crates/engine/src/types.rs stay additive-only: the diff against the pinned base removes no lines from either file.
  `d=$(git diff "$KRANZ_BASE_SHA" -- crates/engine/src/events.rs crates/engine/src/types.rs); printf 'diff:\n%s\n' "$d"; rm=$(printf '%s\n' "$d" | grep -E '^-' | grep -vE '^--- (a/|/dev/null)'); printf 'removed_lines:\n%s\n' "$rm"; [ -z "$rm" ]`
- **[a5]** The workspace is formatted and clippy-clean with warnings denied.
  `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings`
- **[a6]** The full workspace test suite passes (skipping only the process_tree tests that cannot signal process groups inside the sandboxed validator worktree).
  `cargo test --workspace -- --skip process_tree`
- **[a7]** The knowledge vault is fresh: knowledge-refresh exits 0 after the change to disk_footprint.rs.
  `cargo run --locked --package kranz -- knowledge-refresh`
- **[a8]** Each of the three knowledge notes that cite disk_footprint.rs (validation/gates.md, architecture/mission-pipeline.md, decisions/inviolable-invariants.md) lists crates/engine/src/disk_footprint.rs exactly once in its verified_against front matter.
  `bad=0; for n in docs/knowledge/validation/gates.md docs/knowledge/architecture/mission-pipeline.md docs/knowledge/decisions/inviolable-invariants.md; do c=$(awk '/^---$/{f++; next} f==1' "$n" | grep -cE '^  - crates/engine/src/disk_footprint\.rs$'); printf '%s=%s\n' "$n" "$c"; [ "$c" -eq 1 ] || bad=1; done; [ "$bad" -eq 0 ]`
- **[a9]** Every caller of disk_footprint::measure_tree (orchestrator.rs record_disk_footprint, build_output.rs removal sizing, git_ops.rs measure_ignored_entries, mission_catalog.rs logging) treats complete: false as 'size is a lower bound' consistently with the new meaning (an unreadable or unopenable directory, an existing-but-unopenable root, or a limit hit), no caller turns an incomplete walk into a complete one, and the TreeSize / measure_tree doc comments state the new meaning; disk_preflight.rs was confirmed to hold its own separate walk and left unchanged. *(agent judgement)*
- **[a10]** Every new 'Rechecked <date> (UTC)' paragraph added to a knowledge note names only source files that appear exactly once in that note's verified_against front matter, and each such note's last_verified equals the date in its new paragraph. *(agent judgement)*
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a3] out=$(cargo test -p kranz-engine --lib -- disk_footprint_ mission_build_footprint_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. (2[0-9]|[3-9][0-9]|[1-9][0-9]{2,}) passed'; [a4] d=$(git diff "$KRANZ_BASE_SHA" -- crates/engine/src/events.rs crates/engine/src/types.rs); printf 'diff:\n%s\n' "$d"; rm=$(printf '%s\n' "$d" | grep -E '^-' | grep -vE '^--- (a/|/dev/null)'); printf 'removed_lines:\n%s\n' "$rm"; [ -z "$rm" ]; [a5] cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
base-expected-to-fail (benign): [a1] out=$(cargo test -p kranz-engine --lib disk_walk_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([5-9]|[1-9][0-9]+) passed'; [a2] b=$(git grep -c 'disk_walk_' "$KRANZ_BASE_SHA" -- crates | wc -l | tr -d ' '); h=$(git grep -h -E 'fn disk_walk_[A-Za-z0-9_]+' -- crates | wc -l | tr -d ' '); printf 'base_files_matching=%s\nhead_test_fns=%s\n' "$b" "$h"; [ "$b" -eq 0 ] && [ "$h" -ge 5 ]; [a6] cargo test --workspace -- --skip process_tree
not linted (never run on the base): [a7] cargo run --locked --package kranz -- knowledge-refresh; [a8] bad=0; for n in docs/knowledge/validation/gates.md docs/knowledge/architecture/mission-pipeline.md docs/knowledge/decisions/inviolable-invariants.md; do c=$(awk '/^---$/{f++; next} f==1' "$n" | grep -cE '^  - crates/engine/src/disk_footprint\.rs$'); printf '%s=%s\n' "$n" "$c"; [ "$c" -eq 1 ] || bad=1; done; [ "$bad" -eq 0 ]

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: FAIL
  [a6] cargo test filter `process_tree` collides with an existing test at crates/engine/src/command_exec.rs:3554 (`fn shell_command_timeout_kills_the_whole_process_tree`) — the gate can pass on pre-existing tests with zero implementation; the filter must match ONLY the not-yet-written tests: `cargo test --workspace -- --skip process_tree`
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a3] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `out=$(cargo test -p kranz-engine --lib -- disk_footprint_ mission_build_footprint_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. (2[0-9]|[3-9][0-9]|[1-9][0-9]{2,}) passed'`
  [a4] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `d=$(git diff "$KRANZ_BASE_SHA" -- crates/engine/src/events.rs crates/engine/src/types.rs); printf 'diff:\n%s\n' "$d"; rm=$(printf '%s\n' "$d" | grep -E '^-' | grep -vE '^--- (a/|/dev/null)'); printf 'removed_lines:\n%s\n' "$rm"; [ -z "$rm" ]`
  [a5] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings`
- env-sensitive: PASS
- swallowed-output: PASS


## Milestone 1 — Walk reports honestly and holds handles only along its depth

### 1.1 Depth-bounded, honest directory size walk in disk_footprint.rs

Rewrite the directory size walk in crates/engine/src/disk_footprint.rs (functions `measure_tree` and `walk_dir`, lines ~49-151). Change ONLY this file. Do not touch crates/engine/src/disk_preflight.rs (it has its own separate copy of a walk; it is deliberately out of scope), events.rs, types.rs, or any caller.

CURRENT FAULT: `walk_dir` keeps `stack: Vec<Dir>`; for every child directory it calls `d.open_dir_nofollow(&name)` and pushes the open handle before descending, so a directory with N subdirectories holds N handles at once and a wide tree can hit the process fd limit. Failures are silently skipped while still reporting complete: a failed child `open_dir_nofollow` is ignored; a failed `d.entries()` is `continue` (comment 'Unreadable subdirectory: skipped, not an incomplete walk'); `entries.flatten()` drops iteration errors; a failed root open returns `TreeSize { bytes: 0, complete: true }`.

REQUIRED DESIGN:
1. Hold names, not handles, for pending directories. Use a stack of frames, one per depth level: each frame owns the open `cap_std::fs::Dir` for that directory plus a Vec<OsString> of child directory NAMES not yet visited. Processing a newly opened directory: read ALL of its entries to completion (sum regular file sizes, collect child dir names), drop the ReadDir iterator, then push the frame. Loop: take the top frame, pop one pending child name, open it with `frame_dir.open_dir_nofollow(&name)` (relative to the retained parent capability, so no symlink is ever traversed), list it, push its frame; when a frame's pending list is empty, pop the frame (dropping its handle). Open directory handles at any moment must be at most depth+1 (root counts as depth 0), never proportional to sibling count. No ReadDir may be held open across a descent.
2. No-follow property must be kept exactly: a symlink anywhere (root or nested) is never traversed nor priced as its target; keep the existing re-check of a file entry with `d.symlink_metadata(&name)` and only count `meta.file_type().is_file()`.
3. New meaning of `complete` (true ONLY when the walk read every directory it found and was not cut short):
   - A child directory whose open fails with io::ErrorKind::NotFound (vanished mid-walk, e.g. concurrent cargo clean) is skipped and does NOT make the result incomplete. ANY other open failure on a child (EACCES, EMFILE, ELOOP/ENOTDIR from a swap to a symlink, etc.) makes the result `complete: false` and the walk continues with the rest of the tree.
   - A directory whose `entries()` call fails makes the result incomplete (NotFound -> skipped as vanished). An Err yielded while iterating entries makes the result incomplete (do not use `.flatten()` to discard errors).
   - `entry.file_type()` failing, or `symlink_metadata` on a file entry failing, with any error other than NotFound makes the result incomplete; NotFound is skipped.
   - Deadline and entry-cap behaviour unchanged: keep `WalkLimits`, `MILESTONE_WALK_LIMITS`, `CLEANUP_WALK_LIMITS` and their values; keep checking the deadline per directory and every 1024 entries, and the `visited > max_entries` cap; hitting either returns the bytes so far with `complete: false`.
4. Root handling in `measure_tree`/`walk_dir`:
   - `std::fs::symlink_metadata(path)` failing with NotFound -> `TreeSize { bytes: 0, complete: true }` (unchanged). Failing with ANY other error -> `{ bytes: 0, complete: false }` (the root may exist but cannot be inspected).
   - Root is a regular file -> its length, complete (unchanged). Root is a symlink or special file -> 0, complete (unchanged).
   - Root is a directory: if `path.parent()` is None (e.g. `/`) -> `{0, false}`. If the parent is the empty path (a relative single-component path like `foo`), open the parent as `.` instead of failing. If opening the parent or `open_dir_nofollow(name)` of the root fails -> `{0, false}` (NotFound here, a race, may return `{0, true}`). If the root opens but `entries()` fails -> `{0, false}`.
5. Add a test-only counting seam: e.g. a private function the public `measure_tree` delegates to, which also reports the maximum number of directory handles held open at once during the walk (count the frames/handles alive in your loop). Keep it `#[cfg(test)]`-reachable or private; do not add public API beyond what exists.
6. Update doc comments: the `TreeSize` doc must say `complete == false` means `bytes` is a lower bound because the walk hit a limit OR could not open or list some directory (or the root exists but could not be opened); `measure_tree`'s doc must state the same and that a missing root is 0 bytes and complete. Remove the obsolete 'skipped, not an incomplete walk' comment. Keep the module doc accurate.
7. Read (do not edit) every caller to confirm they read `complete` correctly under the new meaning and say so in your report: crates/engine/src/orchestrator.rs `record_disk_footprint` (~line 1156), crates/engine/src/build_output.rs (~line 129, RemovalOutcome::Removed carries complete), crates/engine/src/git_ops.rs `measure_ignored_entries` (~line 3024, ANDs complete across entries), crates/engine/src/mission_catalog.rs `log_worktree_cleanup` (renders via render_size), crates/engine/tests/worktree_isolation.rs (asserts complete on a normal readable tree). If you believe any caller needs a change, STOP and report it as a knownGap rather than editing outside disk_footprint.rs.

TESTS (in the existing `#[cfg(test)] mod tests` in disk_footprint.rs). Every new test function name MUST start with `disk_walk_` and NO existing test may be renamed, removed, or given that prefix (the contract counts the existing 20 lib tests named disk_footprint_* / mission_build_footprint_* and requires >=5 disk_walk_* tests; the string `disk_walk_` must not appear anywhere else). Write at least these:
- `disk_walk_wide_tree_holds_handles_by_depth`: (all platforms) root with 300 subdirectories, each holding one subdirectory with a 10-byte file (depth 2). Through the counting seam assert exact bytes (3000), complete: true, and max simultaneously open directory handles <= 3.
- `disk_walk_wide_tree_is_sized_in_full_under_a_low_fd_limit`: (#[cfg(unix)]) NEVER lower RLIMIT_NOFILE in the shared test process (tests run in parallel). Instead re-exec the test binary: `std::process::Command::new(std::env::current_exe().unwrap())` with args `["disk_walk_wide_tree_is_sized_in_full_under_a_low_fd_limit", "--exact", "--nocapture", "--test-threads=1"]` and an env var (e.g. KRANZ_DISK_WALK_FD_CHILD=<tree path>). In the child branch (env var set): lower the SOFT RLIMIT_NOFILE to 64 with libc::getrlimit/setrlimit (keep the hard limit), call measure_tree on the tree (200 sibling subdirectories, each with a 10-byte file, built by the parent), and assert bytes == 2000 and complete == true (panic otherwise). In the parent: build the tree, run the child, assert the child exited successfully, printing its stdout/stderr on failure. A precedent for re-exec is crates/engine/src/acp_worker/admission.rs ~line 518. libc is already a dependency of kranz-engine.
- `disk_walk_unreadable_subdirectory_is_incomplete`: (#[cfg(unix)]) tree with a readable 10-byte file and a subdirectory containing a 20-byte file, chmod that subdirectory to 0o000. If `unsafe { libc::geteuid() } == 0`, print a clear reason with eprintln! (root bypasses permissions) and return. Assert complete == false and bytes == 10. Restore permissions to 0o755 via a drop guard so the tempdir is always cleanable even if an assertion panics (CI fails on leftover temp files).
- `disk_walk_unreadable_existing_root_is_incomplete`: (#[cfg(unix)]) chmod the root directory itself to 0o000 (same root skip and drop-guard restore); assert `TreeSize { bytes: 0, complete: false }`.
- `disk_walk_missing_root_is_zero_and_complete`: a nonexistent path returns `TreeSize { bytes: 0, complete: true }`.
- `disk_walk_symlink_to_large_directory_is_not_followed`: (#[cfg(unix)]) an outside tempdir with a 1 MiB file; a symlink to it placed nested two levels deep in the measured tree next to a 5-byte file, AND measure_tree called directly on a symlink to the outside dir. Assert the nested case is exactly 5 bytes and complete, and the root-symlink case is 0 bytes and complete.
Write the tests first and confirm the fd-limit and unreadable-subdirectory tests fail against the old walk before implementing.

GATES before reporting (run bare, read raw exit codes, never pipe a gate): `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p kranz-engine --lib disk_walk_`, `cargo test -p kranz-engine --lib -- disk_footprint_ mission_build_footprint_`, and `cargo test -p kranz-engine --test worktree_isolation disk_footprint`. Include the test-runner output in testEvidence.

Done when:
- A directory with 300 subdirectories (each with a nested subdirectory holding a 10-byte file) measures exactly 3000 bytes, complete: true, with at most 3 directory handles open at once per the counting seam.
- In a re-exec'd child with soft RLIMIT_NOFILE lowered to 64, a directory with 200 subdirectories each holding a 10-byte file measures exactly 2000 bytes, complete: true (unix).
- A tree with a readable 10-byte file and a chmod-000 subdirectory holding a 20-byte file measures 10 bytes, complete: false; the test prints a reason and returns when run as root, and always restores permissions (unix).
- An existing root directory chmod 000 measures 0 bytes, complete: false (unix, root-skip as above).
- A nonexistent root measures 0 bytes, complete: true.
- A symlink to a directory holding a 1 MiB file is not followed: nested two levels deep beside a 5-byte file the tree measures 5 bytes complete; measuring the symlink itself gives 0 bytes complete (unix).
- All pre-existing disk_footprint_* and mission_build_footprint_* lib tests still pass unchanged, including the deadline and entry-cap tests.
- Only crates/engine/src/disk_footprint.rs is modified; every new test name starts with disk_walk_.


## Milestone 2 — Knowledge notes rechecked against the new walk

### 2.1 Recheck knowledge notes that cite disk_footprint.rs

The previous milestone changed crates/engine/src/disk_footprint.rs: the tree-size walk now holds pending directories as names (open handles bounded by tree depth, not width), and reports `complete: false` when any directory could not be opened or listed or an existing root could not be opened (a missing root is still 0 bytes and complete; vanished-mid-walk entries are skipped). No gate, gate order, verdict, event, or invariant changed; the footprint record and build-output 'removed' size simply render 'at least ...' more honestly. Read the current disk_footprint.rs to confirm before writing.

Three knowledge notes list crates/engine/src/disk_footprint.rs in `verified_against` and are now stale for CI's knowledge-refresh: docs/knowledge/validation/gates.md, docs/knowledge/architecture/mission-pipeline.md, docs/knowledge/decisions/inviolable-invariants.md. Rechecking inviolable-invariants.md in turn makes docs/knowledge/lessons.md stale (it cites that note). Edit ONLY these four files.

For each note, in the same commit:
1. Set `last_verified` in the front matter to the UTC date from `date -u +%F` (this may be a day ahead of local time).
2. Add a paragraph `Rechecked <that same date> (UTC) against ...` placed with the note's other Rechecked paragraphs, newest first, matching their style and length (two to five sentences): say what changed in disk_footprint.rs and that nothing the note states (gates, pipeline stages, invariants) changed. For lessons.md, the paragraph names docs/knowledge/decisions/inviolable-invariants.md as the rechecked source.
3. Every source file your new paragraph names MUST already appear in that note's `verified_against` exactly once; add any that are missing; never add a duplicate entry. crates/engine/src/disk_footprint.rs must appear exactly once in each of the three notes' verified_against (it is already listed once in each; do not add it again). Do NOT name disk_preflight.rs, git_ops.rs or build_output.rs in the new paragraphs (they did not change). Do not 'fix' unrelated pre-existing content such as an existing duplicate entry elsewhere in gates.md.

Then run `cargo run --locked --package kranz -- knowledge-refresh` and keep re-running it after each fix until it exits 0. If it reports a stale or broken note OUTSIDE these four files, do not edit it; stop and report it as a knownGap with the tool's output. Include the final knowledge-refresh output in testEvidence.

Done when:
- `cargo run --locked --package kranz -- knowledge-refresh` exits 0.
- gates.md, mission-pipeline.md and inviolable-invariants.md each list crates/engine/src/disk_footprint.rs exactly once in verified_against.
- Each of the four edited notes has last_verified equal to the date in its new 'Rechecked <date> (UTC)' paragraph, and every file that paragraph names appears exactly once in its verified_against.
- Only docs/knowledge/validation/gates.md, docs/knowledge/architecture/mission-pipeline.md, docs/knowledge/decisions/inviolable-invariants.md and docs/knowledge/lessons.md are modified.
