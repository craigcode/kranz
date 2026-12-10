# Mission plan — m-11fba3

**Goal:** Make a configured buildOutputDirs entry be removed only when the exact directory the engine opens holds no git-tracked files: the tracked-file guard counts that one path literally, removal refuses an entry whose on-disk spelling differs from the entry, validation and removal share one separator rule (backslash refused), and a guard that cannot answer removes nothing and records why.

Branch `kranz/mission-m-11fba3` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Write paths** (8; glob patterns the mission may change):
- `crates/engine/src/build_output.rs`
- `crates/engine/src/config.rs`
- `crates/engine/src/git_ops.rs`
- `crates/engine/src/orchestrator.rs`
- `docs/config-composition.md`
- `docs/notes/build-output-growth.md`
- `docs/knowledge/**`
- `CHANGELOG.md`

## Cost estimate

Estimated **$4.50 – $26.95** (expected ~$12.07). Rough estimate — live usage is authoritative; based on 70 completed mission(s).

Context-fit check (corpus p90 over 83 plan(s): 5491 chars / 25 files):
- **f-1-2** (Literal, case-insensitive tracked-file count and a recorded reason when the guard fails) — spec is 7515 chars (corpus p90: 5491); spec points at 38 files (corpus p90: 25)
- **f-1-3** (Refuse an entry whose on-disk name differs from the entry) — spec is 5930 chars (corpus p90: 5491); spec points at 26 files (corpus p90: 25)

## Considered alternatives

**Chosen approach:** Close every way the guard and removal can name different directories, at the point where each one happens. Validation refuses a backslash, so validation and removal both split on '/' only. The guard passes git one literal, case-insensitive pathspec. Removal refuses any component not listed on disk under exactly that name. A guard error becomes a recorded, nothing-removed outcome. Four sequential features (separator, guard, name check, knowledge recheck), so each fits one worker session and the knowledge freshness cascade gets its own turns.

Rejected shapes:
- **Compare against the index case-insensitively only when the filesystem is case-insensitive (the ticket's option b), with no on-disk name check** — Needs filesystem case detection, which varies per volume and even per directory, and still misses Unicode-normalization folding on APFS and Windows 8.3 short names
- **Resolve the entry to its on-disk spelling and use that resolved name for both the guard and removal** — Silently deletes a directory the operator did not spell, and turns a misconfiguration into an action instead of a refusal
- **Normalize backslash to '/' in validation and removal instead of refusing it** — Gives one entry two spellings and a platform-dependent meaning; refusal is simpler and matches the docs, which write entries with '/'

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** The new build_output_entry_ tests (backslash refusal, literal and case-insensitive guard count, pathspec-magic entry, glob entry, case-variant entry, untracked target still removed, guard-failure reason recorded) all pass, and there are at least 10 of them.
  `out=$(cargo test --locked -p kranz-engine --lib build_output_entry_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 80; printf 'rc=%s\n' "$rc"; [ "$rc" -eq 0 ] || exit 1; n=$(printf '%s\n' "$out" | grep -Eo 'test result: ok\. [0-9]+ passed' | grep -Eo '[0-9]+' | head -n 1); printf 'passed=%s\n' "$n"; [ "${n:-0}" -ge 10 ]`
- **[a2]** Anti-vacuity: the test filter build_output_entry_ matches no test or code at the base commit, and at HEAD it matches exactly the new build_output_entry_ test functions (at least 10), and nothing else.
  `b=$(git grep -c 'build_output_entry_' "$KRANZ_BASE_SHA" -- crates | awk -F: '{s+=$NF} END{print s+0}'); h=$(git grep -c 'fn build_output_entry_' HEAD -- crates | awk -F: '{s+=$NF} END{print s+0}'); l=$(cargo test --locked -p kranz-engine --lib build_output_entry_ -- --list 2>/dev/null | grep -c ': test$'); printf 'base_mentions=%s\nhead_test_fns=%s\nfilter_listed=%s\n' "$b" "$h" "$l"; [ "$b" -eq 0 ] && [ "$h" -ge 10 ] && [ "$l" -eq "$h" ]`
- **[a3]** On a host whose temp filesystem is case-insensitive, the case-variant tests actually run and pass (they do not take their printed skip path); on a case-sensitive host they pass by skipping with a printed reason.
  `p=$(mktemp -d); touch "$p/caseprobe"; if [ -e "$p/CASEPROBE" ]; then ci=yes; else ci=no; fi; rm -rf "$p"; printf 'case_insensitive_tmp=%s\n' "$ci"; out=$(cargo test --locked -p kranz-engine --lib build_output_entry_case_variant -- --nocapture 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 40; printf 'rc=%s\n' "$rc"; [ "$rc" -eq 0 ] || exit 1; printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9]' || { echo 'no case-variant test ran'; exit 1; }; if [ "$ci" = yes ] && printf '%s\n' "$out" | grep -q 'SKIP build_output_entry_case_variant'; then echo 'case-variant test skipped on a case-insensitive filesystem'; exit 1; fi`
- **[a4]** Every existing build-output test (removal, config validation and round-trip, orchestrator boundary reclaim) still passes.
  `out=$(cargo test --locked -p kranz-engine --lib build_output 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 80; printf 'rc=%s\n' "$rc"; [ "$rc" -eq 0 ]`
- **[a5]** The engine crate is clippy-clean with warnings denied.
  `cargo clippy --locked -p kranz-engine --all-targets -- -D warnings`
- **[a6]** The workspace is rustfmt-clean.
  `cargo fmt --all -- --check`
- **[a7]** crates/engine/src/events.rs and crates/engine/src/types.rs change additively only: the diff against the base commit removes no line.
  `d=$(git diff "$KRANZ_BASE_SHA" -- crates/engine/src/events.rs crates/engine/src/types.rs); printf 'diff:\n%s\n' "$d"; removed=$(printf '%s\n' "$d" | grep -E '^-' | grep -vE '^---' || true); printf 'removed:\n%s\n' "$removed"; [ -z "$removed" ]`
- **[a8]** docs/config-composition.md changed and documents that a buildOutputDirs entry containing a backslash is refused.
  `git diff --stat "$KRANZ_BASE_SHA" -- docs/config-composition.md; m=$(grep -n -i 'backslash' docs/config-composition.md || true); printf 'matches:\n%s\n' "$m"; [ -n "$m" ] && ! git diff --quiet "$KRANZ_BASE_SHA" -- docs/config-composition.md`
- **[a9]** The tracked knowledge vault is fresh: knowledge-refresh reports no stale or unverifiable note.
  `cargo run --locked --package kranz -- knowledge-refresh`
- **[a10]** For every entry that passes validate_build_output_dirs, the tracked-file guard and the removal walk name the same directory. The guard passes the entry to git as a literal pathspec (no glob or ':' magic), and the walk splits on '/' only, the same as validation. Every component must match the on-disk name byte for byte, or the entry is skipped, not removed. A code comment explains the case choice (refuse on-disk name mismatch, plus a case-insensitive literal count for index/disk case drift) and why it was chosen over comparing case-insensitively only on case-insensitive filesystems. A guard error or a name mismatch removes nothing, and the orchestrator.decision detail records the reason. *(agent judgement)*
- **[a11]** The operator-facing docs describe the new rules accurately and consistently with the code: refusal of entries containing a backslash, exact on-disk name matching, the literal case-insensitive tracked-file count, and the recorded reason on a failed check. The docs are docs/config-composition.md, docs/notes/build-output-growth.md, the CHANGELOG Unreleased section, and the build-output section of docs/knowledge/decisions/inviolable-invariants.md. *(agent judgement)*
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a4] out=$(cargo test --locked -p kranz-engine --lib build_output 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 80; printf 'rc=%s\n' "$rc"; [ "$rc" -eq 0 ]; [a5] cargo clippy --locked -p kranz-engine --all-targets -- -D warnings; [a6] cargo fmt --all -- --check; [a7] d=$(git diff "$KRANZ_BASE_SHA" -- crates/engine/src/events.rs crates/engine/src/types.rs); printf 'diff:\n%s\n' "$d"; removed=$(printf '%s\n' "$d" | grep -E '^-' | grep -vE '^---' || true); printf 'removed:\n%s\n' "$removed"; [ -z "$removed" ]; [a9] cargo run --locked --package kranz -- knowledge-refresh
base-expected-to-fail (benign): [a1] out=$(cargo test --locked -p kranz-engine --lib build_output_entry_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 80; printf 'rc=%s\n' "$rc"; [ "$rc" -eq 0 ] || exit 1; n=$(printf '%s\n' "$out" | grep -Eo 'test result: ok\. [0-9]+ passed' | grep -Eo '[0-9]+' | head -n 1); printf 'passed=%s\n' "$n"; [ "${n:-0}" -ge 10 ]; [a2] b=$(git grep -c 'build_output_entry_' "$KRANZ_BASE_SHA" -- crates | awk -F: '{s+=$NF} END{print s+0}'); h=$(git grep -c 'fn build_output_entry_' HEAD -- crates | awk -F: '{s+=$NF} END{print s+0}'); l=$(cargo test --locked -p kranz-engine --lib build_output_entry_ -- --list 2>/dev/null | grep -c ': test$'); printf 'base_mentions=%s\nhead_test_fns=%s\nfilter_listed=%s\n' "$b" "$h" "$l"; [ "$b" -eq 0 ] && [ "$h" -ge 10 ] && [ "$l" -eq "$h" ]; [a3] p=$(mktemp -d); touch "$p/caseprobe"; if [ -e "$p/CASEPROBE" ]; then ci=yes; else ci=no; fi; rm -rf "$p"; printf 'case_insensitive_tmp=%s\n' "$ci"; out=$(cargo test --locked -p kranz-engine --lib build_output_entry_case_variant -- --nocapture 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 40; printf 'rc=%s\n' "$rc"; [ "$rc" -eq 0 ] || exit 1; printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9]' || { echo 'no case-variant test ran'; exit 1; }; if [ "$ci" = yes ] && printf '%s\n' "$out" | grep -q 'SKIP build_output_entry_case_variant'; then echo 'case-variant test skipped on a case-insensitive filesystem'; exit 1; fi; [a8] git diff --stat "$KRANZ_BASE_SHA" -- docs/config-composition.md; m=$(grep -n -i 'backslash' docs/config-composition.md || true); printf 'matches:\n%s\n' "$m"; [ -n "$m" ] && ! git diff --quiet "$KRANZ_BASE_SHA" -- docs/config-composition.md

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: PASS
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a4] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `out=$(cargo test --locked -p kranz-engine --lib build_output 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 80; printf 'rc=%s\n' "$rc"; [ "$rc" -eq 0 ]`
  [a5] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo clippy --locked -p kranz-engine --all-targets -- -D warnings`
  [a6] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo fmt --all -- --check`
  [a7] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `d=$(git diff "$KRANZ_BASE_SHA" -- crates/engine/src/events.rs crates/engine/src/types.rs); printf 'diff:\n%s\n' "$d"; removed=$(printf '%s\n' "$d" | grep -E '^-' | grep -vE '^---' || true); printf 'removed:\n%s\n' "$removed"; [ -z "$removed" ]`
  [a9] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo run --locked --package kranz -- knowledge-refresh`
- env-sensitive: PASS
- swallowed-output: FAIL
  [a1] captures `$out` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test --locked -p kranz-engine --lib build_output_entry_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 80; printf 'rc=%s\n' "$rc"; [ "$rc" -eq 0 ] || exit 1; n=$(printf '%s\n' "$out" | grep -Eo 'test result: ok\. [0-9]+ passed' | grep -Eo '[0-9]+' | head -n 1); printf 'passed=%s\n' "$n"; [ "${n:-0}" -ge 10 ]`
  [a3] captures `$p` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `p=$(mktemp -d); touch "$p/caseprobe"; if [ -e "$p/CASEPROBE" ]; then ci=yes; else ci=no; fi; rm -rf "$p"; printf 'case_insensitive_tmp=%s\n' "$ci"; out=$(cargo test --locked -p kranz-engine --lib build_output_entry_case_variant -- --nocapture 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 40; printf 'rc=%s\n' "$rc"; [ "$rc" -eq 0 ] || exit 1; printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9]' || { echo 'no case-variant test ran'; exit 1; }; if [ "$ci" = yes ] && printf '%s\n' "$out" | grep -q 'SKIP build_output_entry_case_variant'; then echo 'case-variant test skipped on a case-insensitive filesystem'; exit 1; fi`
  [a3] captures `$out` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `p=$(mktemp -d); touch "$p/caseprobe"; if [ -e "$p/CASEPROBE" ]; then ci=yes; else ci=no; fi; rm -rf "$p"; printf 'case_insensitive_tmp=%s\n' "$ci"; out=$(cargo test --locked -p kranz-engine --lib build_output_entry_case_variant -- --nocapture 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 40; printf 'rc=%s\n' "$rc"; [ "$rc" -eq 0 ] || exit 1; printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9]' || { echo 'no case-variant test ran'; exit 1; }; if [ "$ci" = yes ] && printf '%s\n' "$out" | grep -q 'SKIP build_output_entry_case_variant'; then echo 'case-variant test skipped on a case-insensitive filesystem'; exit 1; fi`
  [a4] captures `$out` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `out=$(cargo test --locked -p kranz-engine --lib build_output 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 80; printf 'rc=%s\n' "$rc"; [ "$rc" -eq 0 ]`


## Milestone 1 — Build output entries name one directory for both guard and removal

### 1.1 One separator rule: refuse backslash in buildOutputDirs entries

Repository: the kranz Rust workspace. The engine crate is `kranz-engine` at crates/engine. The operator-only config key `buildOutputDirs` lists worktree-relative directories the engine may delete to reclaim disk space.

Problem: `config::validate_build_output_dirs` (crates/engine/src/config.rs, around lines 1505-1543) splits an entry into components on BOTH '/' and '\\'. `build_output::remove_one` (crates/engine/src/build_output.rs, around lines 71-125) first re-validates the entry with that same function, then splits on '/' only and walks each component no-follow. So an entry like a\b (Rust literal "a\\b") passes validation, then reaches the walk as ONE component. On Windows, '\\' is a separator there, so the per-component symlink check is skipped for the inner parts.

Task: make ONE separator rule, '/' only.
1. In `validate_build_output_dirs`, refuse any entry that contains a backslash character, anywhere in the entry. Use an EngineError::Config whose message contains `buildOutputDirs`, the entry (Debug-formatted, as the other messages do), and the word `backslash` (e.g. "buildOutputDirs entry \"a\\\\b\" must not contain a backslash; use '/' as the only separator"). Run this check before the component split.
2. Change the component split to '/' only (`dir.split('/')`). Keep the existing NUL, empty, leading-'/' and Windows drive-prefix (`C:`) checks. The leading-backslash absolute check becomes redundant; you may drop it. Update the function's doc comment to list the backslash refusal.
3. Do NOT change remove_one's logic. It already calls validate_build_output_dirs first, so an entry containing a backslash becomes RemovalOutcome::SkippedInvalid at removal time.

Tests. Use these exact names. Add NO #[cfg] gate: they must compile and run on every platform, including Windows CI. No non-test function may have a name starting with build_output_entry_.
- In config.rs `mod tests`: `build_output_entry_backslash_is_refused_by_validation`. For each of "a\\b", "\\abs", "target\\", "build\\out" (Rust literals), assert validate_build_output_dirs(&[entry]) is Err and the message contains "buildOutputDirs" and "backslash". Also assert that `validate(&MissionConfig { build_output_dirs: vec!["a\\b".into()], ..MissionConfig::default() })` is Err. Also assert "target" and "build/out" are still accepted.
- In build_output.rs `mod tests`: `build_output_entry_backslash_is_skipped_invalid_by_removal`. In a tempdir, create a/b/file. Call remove_build_output with the entry "a\\b" and the existing `never_tracked` helper. Assert the outcome is RemovalOutcome::SkippedInvalid(_) and that a/b/file still exists.
The existing test build_output_config_rejects_unsafe_entries must still pass.

Docs, all in the same commit:
- docs/config-composition.md, the `buildOutputDirs` bullet (around lines 337-343): state that an entry containing a backslash (`\\`) is refused, that `/` is the only separator, and that an entry such as `build\\out`, which validated before this change, now fails config load and is refused as a runtime patch. Use the literal word "backslash".
- docs/notes/build-output-growth.md, first bullet of "## Safety rules" (around line 102): add the backslash refusal.
- CHANGELOG.md, under the existing "## Unreleased" heading: add a bullet "Changed: a `buildOutputDirs` entry containing a backslash is now refused at config load and as a runtime patch; use `/` as the separator."
Do NOT edit anything under docs/knowledge/ (a later feature does that). Do NOT edit crates/engine/src/events.rs or crates/engine/src/types.rs.

Verification commands, in priority order. Commit as soon as the first two pass, then run the rest and commit any fixes:
1. cargo test --locked -p kranz-engine --lib build_output_entry_
2. cargo test --locked -p kranz-engine --lib build_output
3. cargo fmt --all
4. cargo clippy --locked -p kranz-engine --all-targets -- -D warnings

Done when:
- build_output_entry_backslash_is_refused_by_validation passes: entries a\b, \abs, target\ and build\out are refused with a message naming buildOutputDirs and containing 'backslash', a MissionConfig holding a\b fails validate(), and target and build/out are accepted
- build_output_entry_backslash_is_skipped_invalid_by_removal passes: entry a\b yields RemovalOutcome::SkippedInvalid and a/b/file still exists
- Neither new test carries a #[cfg] gate
- validate_build_output_dirs splits components on '/' only
- All existing build_output tests pass (cargo test -p kranz-engine --lib build_output)
- docs/config-composition.md, docs/notes/build-output-growth.md and the CHANGELOG Unreleased section state that an entry containing a backslash is refused

### 1.2 Literal, case-insensitive tracked-file count and a recorded reason when the guard fails

Repository: the kranz Rust workspace. The engine crate is `kranz-engine` at crates/engine. Operator-configured `buildOutputDirs` entries are removed by `build_output::remove_build_output` (crates/engine/src/build_output.rs). Before removing an entry, it asks an `is_tracked` closure how many git-tracked files are under the entry. The orchestrator (crates/engine/src/orchestrator.rs, `MissionEngine::reclaim_build_output`, around lines 1029-1125) passes a closure that calls `build_output::git_tracked_file_count`, which calls `GitRepo::ls_files_tracked_count` (crates/engine/src/git_ops.rs, around lines 2201-2225). That runs `git ls-files -z -- <rel_dir>`.

Problem: the entry is passed as an ordinary pathspec. Glob characters (`*`, `?`, `[`) make git match a pattern, not the one directory removal opens. A leading ':' is pathspec magic, e.g. `:(exclude)x` or `:(attr:...)`. And git pathspec matching is case-sensitive, so on a case-insensitive filesystem an entry `SRC` counts 0 tracked files while removal opens the real `src`. Separately, when the closure returns Err, remove_one (around line 114) returns `SkippedTracked { tracked_files: 0 }` and throws the error text away. The decision event therefore cannot say why.

Task:
1. In `ls_files_tracked_count`, pass the path to git as ONE literal, case-insensitive pathspec: the argument `format!(":(literal,icase){rel_dir}")` after `--`. Keep the existing refusal of a flag-shaped `rel_dir` (leading '-'): it is defence in depth, and a test below relies on it. Write a code comment explaining the choices. `literal` makes the count cover exactly the one path removal opens, with no glob or ':' magic. `icase` is deliberate: removal separately refuses an entry whose on-disk spelling differs from the entry (that check is added by a separate feature), but the index itself can disagree in case with the disk (the index tracks `SRC/x` while the directory is `src/`). A case-insensitive count catches that. The cost: on a case-sensitive filesystem, a tracked sibling differing only in case also blocks removal, which fails closed. If git rejects the combined `literal,icase` magic, use the global options instead (`git --literal-pathspecs --icase-pathspecs ls-files -z -- <rel_dir>`, global options BEFORE the subcommand), and say so in the comment. Update the error message text to match the command actually run.
2. Record why the guard failed. Add a variant to `RemovalOutcome` in build_output.rs, e.g. `TrackedCheckFailed(String)` carrying the error's to_string(), and return it from remove_one when is_tracked returns Err. Nothing is removed in that case. RemovalOutcome lives in build_output.rs, not types.rs, so changing it is allowed. Update the doc comments on SkippedTracked and on the new variant. `render_removals` renders it as `skipped (tracked-file check failed: <reason>)`.
3. In orchestrator.rs `reclaim_build_output`, map the new variant to the EXISTING outcome name "skipped-tracked", with `"trackedFiles": 0` and a new `"reason"` key holding the error text. The event detail stays backward-compatible: it only gains a key. Do not change when reclaim runs, and do not change any config key.

Tests. Use these exact names. No non-test function may have a name starting with build_output_entry_. The tests in build_output.rs use the existing helpers `init_test_repo` and `test_git`, and commit the way `build_output_removal_counts_git_tracked_files` does (`-c commit.gpgsign=false`). No filename in these tests may contain '*', '?' or ':', so they run on Windows too. No #[cfg] gate except where stated.
- build_output.rs `build_output_entry_tracked_count_ignores_case`: a repo with tracked src/main.rs. Assert git_tracked_file_count(&repo, "src") == 1 and git_tracked_file_count(&repo, "SRC") == 1. This passes on any filesystem, because ls-files reads the index.
- build_output.rs `build_output_entry_pathspec_magic_prefix_is_literal`: a repo with tracked src/main.rs and keep/a.txt. Assert git_tracked_file_count(&repo, ":(exclude)zzz") == 0 and git_tracked_file_count(&repo, ":/") == 0. There is no file at those literal names; the old code counted every tracked file.
- build_output.rs `build_output_entry_glob_matching_tracked_dir_removes_nothing`: a repo with tracked src/main.rs. Assert git_tracked_file_count(&repo, "s[r]c") == 0 and git_tracked_file_count(&repo, "s[a-z]c") == 0. Then call remove_build_output(root, &["s[r]c"], real guard closure `|d| git_tracked_file_count(&repo, d)`). Assert the outcome is not Removed and that src/main.rs still exists.
- build_output.rs `build_output_entry_tracked_dir_with_glob_name_is_counted_literally`: a repo with a TRACKED directory literally named `b[1]` holding f.txt, and a tracked c1/f.txt. Also create an UNTRACKED directory literally named `c[1]` holding x, gitignored or simply left unadded. Assert the count for "b[1]" == 1 and the count for "c[1]" == 0. Call remove_build_output with entries ["b[1]", "c[1]"] and the real guard. Assert b[1] yields SkippedTracked { tracked_files: 1 } and b[1]/f.txt exists. Assert c[1] yields Removed and the directory is gone, while c1/f.txt still exists.
- build_output.rs `build_output_entry_guard_failure_reason_is_recorded`: tempdir with target/x. Call remove_build_output with ["target"] and a closure returning Err(EngineError::Git("boom-guard".into())). Assert the outcome is TrackedCheckFailed with a reason containing "boom-guard", that render_removals(&removals) contains "boom-guard", and that target/x still exists.
- orchestrator.rs `mod tests`, gated `#[cfg(unix)] #[tokio::test]` like the neighbouring `build_output_boundary_records_a_decision_when_every_entry_is_skipped` (around line 12760). Copy its setup: lessons_test_repo, build_output_test_config, push_ms_1, setup_mission_worktree, set_free_space_probe(|_| Some(GIB)), validation_round(0), reclaimed_decision. Name it `build_output_entry_guard_failure_reason_in_decision_detail`. Configure the entry "-out" and create an untracked directory -out/x in the worktree. ls_files_tracked_count refuses a flag-shaped path, so the guard errors. Assert removals[0]["outcome"] == "skipped-tracked", removals[0]["trackedFiles"] == 0, that removals[0]["reason"] is a non-empty string containing "flag-shaped", and that -out/x still exists.
Existing tests must keep passing, notably build_output_removal_counts_git_tracked_files and build_output_removal_skips_a_directory_with_tracked_files. Update the latter's Err branch if its matches! pattern needs the new variant.

Docs, same commit:
- docs/config-composition.md, `buildOutputDirs` bullet: say the tracked-file check counts the entry's exact path literally (glob characters and a leading ':' have no special meaning) and case-insensitively. Say that a check that fails removes nothing and records the reason in the decision.
- docs/notes/build-output-growth.md "## Safety rules": the same, briefly.
- CHANGELOG.md "## Unreleased": add "Fixed: the `buildOutputDirs` tracked-file check now counts the entry's exact path, literally and case-insensitively, and a failed check records its reason in the decision."
Do NOT edit docs/knowledge/**, crates/engine/src/events.rs or crates/engine/src/types.rs.

Verification commands, in priority order. Commit as soon as the first two pass, then run the rest and commit any fixes:
1. cargo test --locked -p kranz-engine --lib build_output_entry_
2. cargo test --locked -p kranz-engine --lib build_output
3. cargo fmt --all
4. cargo clippy --locked -p kranz-engine --all-targets -- -D warnings

Done when:
- build_output_entry_tracked_count_ignores_case passes: the counts for src and SRC are both 1 when src/main.rs is tracked
- build_output_entry_pathspec_magic_prefix_is_literal passes: :(exclude)zzz and :/ count 0 tracked files
- build_output_entry_glob_matching_tracked_dir_removes_nothing passes: s[r]c and s[a-z]c count 0, and removing s[r]c leaves the tracked src/main.rs in place
- build_output_entry_tracked_dir_with_glob_name_is_counted_literally passes: a tracked b[1] is skipped with tracked_files 1, an untracked c[1] is removed, and the tracked c1/f.txt survives
- build_output_entry_guard_failure_reason_is_recorded passes: a guard Err removes nothing, and both the outcome and render_removals carry the error text
- build_output_entry_guard_failure_reason_in_decision_detail passes: the decision detail for entry -out has outcome skipped-tracked, trackedFiles 0 and a reason containing 'flag-shaped', and -out/x survives
- A code comment on ls_files_tracked_count explains the literal and icase choice
- All existing build_output tests pass

### 1.3 Refuse an entry whose on-disk name differs from the entry

Repository: the kranz Rust workspace. The engine crate is `kranz-engine` at crates/engine. `build_output::remove_one` (crates/engine/src/build_output.rs) removes one operator-configured `buildOutputDirs` entry. It validates the entry, opens the worktree root with cap_std, and splits the entry on '/'. For each parent component it calls `step_into`, which uses symlink_metadata followed by open_dir_nofollow. For the final component it uses symlink_metadata, then the tracked-file guard (`is_tracked`), then remove_dir_all. By the time this feature runs, an earlier feature has made the guard count the entry's path literally and case-insensitively, and added a `TrackedCheckFailed` outcome.

Problem: on a case-insensitive filesystem (default macOS APFS, Windows NTFS), an entry `SRC` opens the real directory `src`. The same thing happens with other name folding: APFS treats differently composed Unicode forms as the same name, and Windows accepts 8.3 short names such as TARGET~1. So the directory removal opens is not spelled the way the entry is.

Task: refuse an entry when ANY of its components (parents and final) is not present in its parent directory's listing under exactly that name, byte for byte.
1. Add a helper, e.g. `fn exact_name_present(dir: &Dir, name: &str) -> std::io::Result<bool>`. It iterates `dir.entries()` (cap_std) and compares each `entry.file_name()` with `std::ffi::OsStr::new(name)` exactly. In step_into, and for the final component, after symlink_metadata succeeds (NotFound still means RemovalOutcome::Absent), call the helper. If it returns Ok(false), return a new outcome `RemovalOutcome::SkippedNameMismatch(String)`. The String is a reason naming the component, e.g. "entry component \"SRC\" is not spelled that way on disk". If it returns Err, return RemovalOutcome::Failed(err.to_string()). Nothing is removed in either case. This check must happen BEFORE the tracked-file guard and BEFORE any removal.
2. Put a code comment on the helper giving the case decision and why. The ticket required picking between (a) refusing an entry whose on-disk name differs from the entry and (b) comparing against the index case-insensitively when the filesystem is case-insensitive. We picked (a). It needs no detection of filesystem case sensitivity, which varies per volume (APFS can be either) and even per directory (NTFS per-directory case sensitivity, ext4 casefold). It also catches Unicode-normalization folding and Windows 8.3 short names, which (b) would miss. The guard's case-insensitive literal count (git_ops.rs ls_files_tracked_count) separately covers an index whose case disagrees with the disk.
3. render_removals renders the new variant as `skipped (name mismatch: <reason>)`. In crates/engine/src/orchestrator.rs `reclaim_build_output` (around lines 1063-1111), map it to the outcome name "skipped-name-mismatch" with a "reason" key. This is additive. Do not change when reclaim runs, and do not change any config key.

Tests, in build_output.rs `mod tests`. Use these exact names. No non-test function may have a name starting with build_output_entry_. Create every test directory with tempfile::tempdir() (which uses $TMPDIR). For the two case-variant tests, first probe case sensitivity INSIDE that tempdir: create a file `caseprobe`, then check whether `CASEPROBE` exists. If the filesystem is case-sensitive, print EXACTLY a line beginning `SKIP build_output_entry_case_variant: ` followed by a reason (e.g. `case-sensitive filesystem at <path>`) using println!, and return early. The validation contract greps for that prefix, so it must match exactly.
- `build_output_entry_case_variant_of_tracked_dir_is_not_removed`: a git repo (existing helpers init_test_repo and test_git; commit with -c commit.gpgsign=false) with tracked src/main.rs. Call remove_build_output with entries ["SRC", "SRC/sub"] (also create src/sub/y so the second entry exists) and the real guard `|d| git_tracked_file_count(&repo, d)`. Assert both outcomes are SkippedNameMismatch(_), and that src/main.rs and src/sub/y still exist.
- `build_output_entry_case_variant_of_untracked_dir_is_refused`: no git. Create target/x and build/out/y. Call remove_build_output with ["TARGET", "BUILD/out"] and the `never_tracked` helper. Assert both outcomes are SkippedNameMismatch(_), and that target/x and build/out/y still exist. This shows the name check does not depend on the guard.
- `build_output_entry_untracked_target_is_still_removed`: a git repo with .gitignore `target/`, tracked src/main.rs and .gitignore, and an untracked target/nested/leaf. Call remove_build_output with ["target"] and the real guard. Assert the outcome is Removed { .. }, target is gone, and src/main.rs exists. No cfg gate.
No #[cfg] gate on any of these. All existing build_output tests must still pass, including the symlink tests and `build_output_removal_removes_a_configured_directory_and_reports_bytes`.

Docs, same commit:
- docs/config-composition.md, `buildOutputDirs` bullet: say that an entry is removed only when every component matches the on-disk name exactly. For example, `SRC` for a directory named `src` is skipped as `skipped-name-mismatch`, and nothing is removed.
- docs/notes/build-output-growth.md "## Safety rules": the same, briefly.
- CHANGELOG.md "## Unreleased": add "Fixed: a `buildOutputDirs` entry whose spelling differs from the directory on disk (for example by case) is skipped, not removed."
Do NOT edit docs/knowledge/**, crates/engine/src/events.rs or crates/engine/src/types.rs.

Verification commands, in priority order. Commit as soon as the first two pass, then run the rest and commit any fixes:
1. cargo test --locked -p kranz-engine --lib build_output_entry_case_variant -- --nocapture (on this macOS host it must NOT print the SKIP line)
2. cargo test --locked -p kranz-engine --lib build_output
3. cargo fmt --all
4. cargo clippy --locked -p kranz-engine --all-targets -- -D warnings

Done when:
- build_output_entry_case_variant_of_tracked_dir_is_not_removed passes: SRC and SRC/sub yield SkippedNameMismatch and the tracked src/main.rs survives (it prints the exact SKIP line and returns on a case-sensitive filesystem)
- build_output_entry_case_variant_of_untracked_dir_is_refused passes: TARGET and BUILD/out yield SkippedNameMismatch without consulting git, and nothing is removed
- build_output_entry_untracked_target_is_still_removed passes: an untracked, gitignored target is removed with the real guard, and src/main.rs survives
- On this case-insensitive macOS host the case-variant tests run their assertions and do not print the SKIP line
- The orchestrator decision detail maps the new outcome to 'skipped-name-mismatch' with a reason
- A code comment states the case choice and why it was preferred over a case-insensitive comparison only on case-insensitive filesystems
- All existing build_output tests pass

### 1.4 Recheck knowledge notes made stale by the build-output changes

Repository: the kranz Rust workspace. The tracked knowledge vault lives under docs/knowledge/. Each note has YAML front matter with `last_verified` and a `verified_against` list of cited source paths. The CI gate `cargo run --locked --package kranz -- knowledge-refresh` fails when a cited path changed after the note's last_verified date. Earlier features in this mission changed crates/engine/src/build_output.rs, config.rs, git_ops.rs and orchestrator.rs. So these notes are expected to be stale: docs/knowledge/decisions/inviolable-invariants.md, docs/knowledge/validation/gates.md, docs/knowledge/architecture/mission-pipeline.md, docs/knowledge/glossary.md and docs/knowledge/CONVENTIONS.md. Also docs/knowledge/lessons.md, which cites inviolable-invariants.md: rechecking one note makes stale any note that cites it.

What changed (read the diff with `git log -p main..HEAD -- crates docs/config-composition.md` or `git diff <base>..HEAD`):
- A buildOutputDirs entry containing a backslash is refused by validation, and '/' is the only separator.
- The tracked-file guard (`GitRepo::ls_files_tracked_count`) counts the entry's exact path with a literal, case-insensitive pathspec.
- A failed guard removes nothing and records its reason: outcome skipped-tracked, trackedFiles 0, plus a reason key.
- Removal refuses an entry whose components are not spelled exactly as on disk: outcome skipped-name-mismatch, with a reason.

Task:
1. Read docs/knowledge/CONVENTIONS.md first, for the note conventions.
2. Run `cargo run --locked --package kranz -- knowledge-refresh` to list the stale notes.
3. For each stale note, recheck its CONTENT against the current source and fix anything now inaccurate. The build-output section of docs/knowledge/decisions/inviolable-invariants.md (around lines 415-445) MUST be updated:
   - its re-validation bullet gains the backslash refusal and the exact on-disk name check;
   - its tracked-files bullet says the count is literal and case-insensitive over the exact path, and that a failed check is skipped with its reason recorded.
   Check the buildOutputDirs mentions in validation/gates.md, architecture/mission-pipeline.md and glossary.md for accuracy too.
4. In the SAME commit as each content change, update that note's front matter:
   - add every newly cited source file to `verified_against`;
   - set `last_verified` to the UTC date from `date -u +%F` (it can be a day ahead of local time);
   - add a matching `Rechecked <date> (UTC)` paragraph in the style the note already uses.
   Milestone validators enforce this convention.
5. Re-run knowledge-refresh and repeat until it exits 0. Rechecking a note can make notes that cite it stale (e.g. lessons.md), so expect several passes, and leave turns for them.
Edit ONLY files under docs/knowledge/. Do not edit source code, docs/config-composition.md, docs/notes/** or CHANGELOG.md.

Verification commands, in priority order. Commit after each note is fixed:
1. cargo run --locked --package kranz -- knowledge-refresh (must exit 0)
2. git diff --name-only HEAD~N..HEAD shows only docs/knowledge/** paths from this feature

Done when:
- cargo run --locked --package kranz -- knowledge-refresh exits 0
- docs/knowledge/decisions/inviolable-invariants.md's build-output bullets mention the backslash refusal, the exact on-disk name check, the literal case-insensitive tracked-file count, and the recorded reason on a failed check
- Every note edited in this feature has an updated last_verified (UTC date), a matching 'Rechecked <date> (UTC)' paragraph, and every newly cited source listed in verified_against
- This feature changes only files under docs/knowledge/
