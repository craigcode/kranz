# Mission report — m-11fba3

**Goal:** Make a configured buildOutputDirs entry be removed only when the exact directory the engine opens holds no git-tracked files: the tracked-file guard counts that one path literally, removal refuses an entry whose on-disk spelling differs from the entry, validation and removal share one separator rule (backslash refused), and a guard that cannot answer removes nothing and records why.

Branch `kranz/mission-m-11fba3` (from `main`). Plan of record: [plan.md](plan.md).

## The plan

1 milestone, 5 features, gated by 11 contract assertions (9 command, 2 judgement).

1. **Build output entries name one directory for both guard and removal**
   - One separator rule: refuse backslash in buildOutputDirs entries — Repository: the kranz Rust workspace.
   - Literal, case-insensitive tracked-file count and a recorded reason when the guard fails — Repository: the kranz Rust workspace.
   - Refuse an entry whose on-disk name differs from the entry — Repository: the kranz Rust workspace.
   - Recheck knowledge notes made stale by the build-output changes — Repository: the kranz Rust workspace.

**Chosen approach:** Close every way the guard and removal can name different directories, at the point where each one happens.
**Elapsed:** 41m 57s
**Tokens:** 482 in / 140381 out / 17047857 cache read / 809563 cache write
**Cost:** $9.36 actual vs $4.50–$26.95 estimated (expected $12.07)
**Interventions:** 0 (0 steers, 0 grant decisions, 0 revision rulings, 0 operator unblocks)

## Workspace
- **Isolation:** `worktree`
- **Worker/validator cwd:** `/var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-wt-8fc3563e44c243a57868260c-m-11fba3-_integration`
- **Sandbox:** worker `off`; scrutiny `off`; functional `off`
- **Provider:** local-worktree (source isolation) · template: worktree · no workspace contract
- **Workspace contract:** no workspace contract (source isolation only)
- **Preflight:** preflight: 3 issue(s): [warn] command assertion [a1] runs `cargo test` without anti-vacuity (`ok. [1-9]`); a zero-test filter would pass vacuously; [warn] command assertion [a2] runs `cargo test` with… [truncated]

## What shipped

### Milestone 1 — Build output entries name one directory for both guard and removal ✅

- ✅ **One separator rule: refuse backslash in buildOutputDirs entries** — 1 run
  Repository: the kranz Rust workspace.
  - `193902f` [f-1-1] refuse backslash in buildOutputDirs entries
  - ✓ build_output_entry_backslash_is_refused_by_validation passes: entries a\b, \abs, target\ and build\out are refused with a message naming buildOutputDirs and containing 'backslash', a MissionConfig holding a\b fails validate(), and target and build/out are accepted
  - ✓ build_output_entry_backslash_is_skipped_invalid_by_removal passes: entry a\b yields RemovalOutcome::SkippedInvalid and a/b/file still exists
  - ✓ Neither new test carries a #[cfg] gate
  - ✓ validate_build_output_dirs splits components on '/' only
  - ✓ All existing build_output tests pass (cargo test -p kranz-engine --lib build_output)
  - ✓ docs/config-composition.md, docs/notes/build-output-growth.md and the CHANGELOG Unreleased section state that an entry containing a backslash is refused
- ✅ **Literal, case-insensitive tracked-file count and a recorded reason when the guard fails** — 1 run
  Repository: the kranz Rust workspace.
  - `cda9538` [f-1-2] count the tracked-file guard literally, case-insensitively, and record why it fails
  - `20f97ca` [f-1-2] document the literal, case-insensitive tracked-file guard
  - ✓ build_output_entry_tracked_count_ignores_case passes: the counts for src and SRC are both 1 when src/main.rs is tracked
  - ✓ build_output_entry_pathspec_magic_prefix_is_literal passes: :(exclude)zzz and :/ count 0 tracked files
  - ✓ build_output_entry_glob_matching_tracked_dir_removes_nothing passes: s[r]c and s[a-z]c count 0, and removing s[r]c leaves the tracked src/main.rs in place
  - ✓ build_output_entry_tracked_dir_with_glob_name_is_counted_literally passes: a tracked b[1] is skipped with tracked_files 1, an untracked c[1] is removed, and the tracked c1/f.txt survives
  - ✓ build_output_entry_guard_failure_reason_is_recorded passes: a guard Err removes nothing, and both the outcome and render_removals carry the error text
  - ✓ build_output_entry_guard_failure_reason_in_decision_detail passes: the decision detail for entry -out has outcome skipped-tracked, trackedFiles 0 and a reason containing 'flag-shaped', and -out/x survives
  - ✓ A code comment on ls_files_tracked_count explains the literal and icase choice
  - ✓ All existing build_output tests pass
- ✅ **Refuse an entry whose on-disk name differs from the entry** — 1 run
  Repository: the kranz Rust workspace.
  - `55c8a0e` [f-1-3] refuse a buildOutputDirs entry whose on-disk name differs from the entry
  - ✓ build_output_entry_case_variant_of_tracked_dir_is_not_removed passes: SRC and SRC/sub yield SkippedNameMismatch and the tracked src/main.rs survives (it prints the exact SKIP line and returns on a case-sensitive filesystem)
  - ✓ build_output_entry_case_variant_of_untracked_dir_is_refused passes: TARGET and BUILD/out yield SkippedNameMismatch without consulting git, and nothing is removed
  - ✓ build_output_entry_untracked_target_is_still_removed passes: an untracked, gitignored target is removed with the real guard, and src/main.rs survives
  - ✓ On this case-insensitive macOS host the case-variant tests run their assertions and do not print the SKIP line
  - ✓ The orchestrator decision detail maps the new outcome to 'skipped-name-mismatch' with a reason
  - ✓ A code comment states the case choice and why it was preferred over a case-insensitive comparison only on case-insensitive filesystems
  - ✓ All existing build_output tests pass
- ✅ **Recheck knowledge notes made stale by the build-output changes** — 1 run
  Repository: the kranz Rust workspace.
  - `56d51a0` [f-1-4] recheck build-output knowledge notes for name-mismatch and literal tracked-count hardening
  - `58d2b5f` [f-1-4] recheck lessons.md against the inviolable-invariants build-output recheck
  - ✓ cargo run --locked --package kranz -- knowledge-refresh exits 0
  - ✓ docs/knowledge/decisions/inviolable-invariants.md's build-output bullets mention the backslash refusal, the exact on-disk name check, the literal case-insensitive tracked-file count, and the recorded reason on a failed check
  - ✓ Every note edited in this feature has an updated last_verified (UTC date), a matching 'Rechecked <date> (UTC)' paragraph, and every newly cited source listed in verified_against
  - ✓ This feature changes only files under docs/knowledge/
- ✅ **Cite config.rs in mission-pipeline.md's verified_against and drop the duplicate git_ops.rs entry** *(fix)* — 1 run
  Repository: the kranz Rust workspace.
  - `ae63e9b` [ms-1-fix-1-1] add config.rs to mission-pipeline verified_against, dedupe git_ops.rs
  - ✓ The verified_against front matter of docs/knowledge/architecture/mission-pipeline.md lists crates/engine/src/config.rs
  - ✓ crates/engine/src/git_ops.rs appears exactly once in that verified_against list
  - ✓ cargo run --locked --package kranz -- knowledge-refresh exits 0
  - ✓ This fix changes only docs/knowledge/architecture/mission-pipeline.md

## Validation history

### ms-1 round 1 — Build output entries name one directory for both guard and removal

- [major] f-1-4: every newly cited source listed in verified_against — docs/knowledge/architecture/mission-pipeline.md's new 'Rechecked 2026-12-10 (UTC)' paragraph (line 55-61) says it rechecked the note 'against the build-output-dirs hardening in `build_output.rs`, `con… [truncated]

Disposition: 1 fix feature(s) created.

### ms-1 round 2 — Build output entries name one directory for both guard and removal

- [minor] f-1-3: build_output_entry_case_variant_of_untracked_dir_is_refused — crates/engine/src/build_output.rs: the test passes `never_tracked` (always `Ok(0)`) as the tracked-file guard. Reading remove_one/step_into confirms check_exact_name runs before is_tracked is ever cal… [truncated]

Disposition: waived.
- f-1-3: build_output_entry_case_variant_of_untracked_dir_is_refused: The ordering this finding wants enforced is already enforced by the sibling test. build_output_entry_case_variant_of_tracked_dir_is_not_removed uses the real case-insensitive guard, which counts 1 tracked file for SRC. If the guard ran before the name check, that test would get SkippedTracked and fail its SkippedNameMismatch assertion, so a reorder is caught. This test's stated purpose is that the name check refuses an entry the guard would allow, and it enforces that: never_tracked returns Ok(0), so without the name check, TARGET would be removed and the test would fail. Swapping in a panicking closure would tighten the test's wording but protects no extra behaviour, and it would spend ms-1's last repair round.

## Contract outcomes

- ✅ **[a1]** The new build_output_entry_ tests (backslash refusal, literal and case-insensitive guard count, pathspec-magic entry, glob entry, case-variant entry, untracked target still removed, guard-failure reason recorded) all pass, and there are at least 10 of them. *(command: `out=$(cargo test --locked -p kranz-engine --lib build_output_entry_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 80; printf 'rc=%s\n' "$rc"; [ "$rc" -eq 0 ] || exit 1; n=$(printf '%s\n' "$out" | grep -Eo 'test result: ok\. [0-9]+ passed' | grep -Eo '[0-9]+' | head -n 1); printf 'passed=%s\n' "$n"; [ "${n:-0}" -ge 10 ]`)*
- ✅ **[a2]** Anti-vacuity: the test filter build_output_entry_ matches no test or code at the base commit, and at HEAD it matches exactly the new build_output_entry_ test functions (at least 10), and nothing else. *(command: `b=$(git grep -c 'build_output_entry_' "$KRANZ_BASE_SHA" -- crates | awk -F: '{s+=$NF} END{print s+0}'); h=$(git grep -c 'fn build_output_entry_' HEAD -- crates | awk -F: '{s+=$NF} END{print s+0}'); l=$(cargo test --locked -p kranz-engine --lib build_output_entry_ -- --list 2>/dev/null | grep -c ': test$'); printf 'base_mentions=%s\nhead_test_fns=%s\nfilter_listed=%s\n' "$b" "$h" "$l"; [ "$b" -eq 0 ] && [ "$h" -ge 10 ] && [ "$l" -eq "$h" ]`)*
- ✅ **[a3]** On a host whose temp filesystem is case-insensitive, the case-variant tests actually run and pass (they do not take their printed skip path); on a case-sensitive host they pass by skipping with a printed reason. *(command: `p=$(mktemp -d); touch "$p/caseprobe"; if [ -e "$p/CASEPROBE" ]; then ci=yes; else ci=no; fi; rm -rf "$p"; printf 'case_insensitive_tmp=%s\n' "$ci"; out=$(cargo test --locked -p kranz-engine --lib build_output_entry_case_variant -- --nocapture 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 40; printf 'rc=%s\n' "$rc"; [ "$rc" -eq 0 ] || exit 1; printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9]' || { echo 'no case-variant test ran'; exit 1; }; if [ "$ci" = yes ] && printf '%s\n' "$out" | grep -q 'SKIP build_output_entry_case_variant'; then echo 'case-variant test skipped on a case-insensitive filesystem'; exit 1; fi`)*
- ✅ **[a4]** Every existing build-output test (removal, config validation and round-trip, orchestrator boundary reclaim) still passes. *(command: `out=$(cargo test --locked -p kranz-engine --lib build_output 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 80; printf 'rc=%s\n' "$rc"; [ "$rc" -eq 0 ]`)*
- ✅ **[a5]** The engine crate is clippy-clean with warnings denied. *(command: `cargo clippy --locked -p kranz-engine --all-targets -- -D warnings`)*
- ✅ **[a6]** The workspace is rustfmt-clean. *(command: `cargo fmt --all -- --check`)*
- ✅ **[a7]** crates/engine/src/events.rs and crates/engine/src/types.rs change additively only: the diff against the base commit removes no line. *(command: `d=$(git diff "$KRANZ_BASE_SHA" -- crates/engine/src/events.rs crates/engine/src/types.rs); printf 'diff:\n%s\n' "$d"; removed=$(printf '%s\n' "$d" | grep -E '^-' | grep -vE '^---' || true); printf 'removed:\n%s\n' "$removed"; [ -z "$removed" ]`)*
- ✅ **[a8]** docs/config-composition.md changed and documents that a buildOutputDirs entry containing a backslash is refused. *(command: `git diff --stat "$KRANZ_BASE_SHA" -- docs/config-composition.md; m=$(grep -n -i 'backslash' docs/config-composition.md || true); printf 'matches:\n%s\n' "$m"; [ -n "$m" ] && ! git diff --quiet "$KRANZ_BASE_SHA" -- docs/config-composition.md`)*
- ✅ **[a9]** The tracked knowledge vault is fresh: knowledge-refresh reports no stale or unverifiable note. *(command: `cargo run --locked --package kranz -- knowledge-refresh`)*
- ✅ **[a10]** For every entry that passes validate_build_output_dirs, the tracked-file guard and the removal walk name the same directory. The guard passes the entry to git as a literal pathspec (no glob or ':' magic), and the walk splits on '/' only, the same as validation. Every component must match the on-disk name byte for byte, or the entry is skipped, not removed. A code comment explains the case choice (refuse on-disk name mismatch, plus a case-insensitive literal count for index/disk case drift) and why it was chosen over comparing case-insensitively only on case-insensitive filesystems. A guard error or a name mismatch removes nothing, and the orchestrator.decision detail records the reason. *(agent judgement)*
- ✅ **[a11]** The operator-facing docs describe the new rules accurately and consistently with the code: refusal of entries containing a backslash, exact on-disk name matching, the literal case-insensitive tracked-file count, and the recorded reason on a failed check. The docs are docs/config-composition.md, docs/notes/build-output-growth.md, the CHANGELOG Unreleased section, and the build-output section of docs/knowledge/decisions/inviolable-invariants.md. *(agent judgement)*

All assertions passed at the final contract gate (waivers, if any, appear in the validation history).
