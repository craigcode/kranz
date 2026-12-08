# Mission report — m-4a7065

**Goal:** At milestone start and at the top of each validation round, when buildOutputDirs is non-empty, the active repo is this mission's own integration worktree, and measured free space is below diskFloorBytes + buildOutputMarginBytes, the engine removes the configured build output with the existing build_output::remove_build_output step before the footprint record and floor check, and records one orchestrator.decision with each directory's outcome and bytes plus free space before and after.

Branch `kranz/mission-m-4a7065` (from `main`). Plan of record: [plan.md](plan.md).

## The plan

1 milestone, 4 features, gated by 11 contract assertions (9 command, 2 judgement).

1. **Build output is reclaimed at milestone boundaries before the floor blocks**
   - Reclaim configured build output at both milestone boundaries, with a free-space test seam — Rust workspace; crate kranz-engine (crates/engine).
   - End-to-end mission tests for build-output reclaim — Add end-to-end tests to crates/engine/tests/mission_test.rs.
   - Document build-output reclaim in config docs, changelog and knowledge notes — Documentation only.
   - Knowledge vault freshness pass — Make `cargo run --locked --package kranz -- knowledge-refresh` exit 0 after this mission's code and docs changes.

**Chosen approach:** One milestone with four features: engine wiring plus seam and engine tests, separate end-to-end mission tests (lesson m-e7b464), docs, and …
**Elapsed:** 1h 52m 41s
**Tokens:** 516 in / 137781 out / 18409378 cache read / 843697 cache write
**Cost:** $10.41 actual vs $4.50–$27.13 estimated (expected $12.15)
**Interventions:** 0 (0 steers, 0 grant decisions, 0 revision rulings, 0 operator unblocks)

## Workspace
- **Isolation:** `worktree`
- **Worker/validator cwd:** `/var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-wt-8fc3563e44c243a57868260c-m-4a7065-_integration`
- **Sandbox:** worker `off`; scrutiny `off`; functional `off`
- **Provider:** local-worktree (source isolation) · template: worktree · no workspace contract
- **Workspace contract:** no workspace contract (source isolation only)
- **Preflight:** preflight: 1 issue(s): [warn] command assertion [a3] uses '!', which was not found on PATH

## What shipped

### Milestone 1 — Build output is reclaimed at milestone boundaries before the floor blocks ✅

- ✅ **Reclaim configured build output at both milestone boundaries, with a free-space test seam** — 2 runs, 1 respawn
  Rust workspace; crate kranz-engine (crates/engine).
  - `64220b0` [f-1-1] checkpoint (engine commit)
  - `6ba05ac` [f-1-1] add build_output_boundary_* tests for build-output reclaim
  - `3882904` [f-1-1] fmt orchestrator and silence type-complexity on the free-space probe field
  - ✓ With buildOutputDirs [target], the mission's own integration worktree active, and probed free space below floor + margin, validation_round and the milestone-start boundary remove target/ before the footprint record, and no engine/disk block follows when the post-removal probe is above the floor
  - ✓ The reclaim is recorded as exactly one orchestrator.decision starting `build output reclaimed at <ms> <boundary>:` whose detail has freeBeforeBytes, freeAfterBytes, floorBytes, marginBytes and removals with dir, outcome and bytes
  - ✓ Nothing is removed and no reclaimed decision is emitted when free space is exactly floor + margin or above
  - ✓ Nothing is removed when buildOutputDirs is empty, and the existing floor block still happens
  - ✓ Nothing is removed in checkout mode (active repo is the primary checkout)
  - ✓ Nothing is removed when the probe returns None
  - ✓ A reclaim whose entries are all skipped (tracked, absent) still emits one decision listing each outcome
  - ✓ At least 8 tests named build_output_boundary_* exist and pass; cargo test -p kranz-engine --lib disk_f still passes with no disk_f test added, renamed or edited
  - ✓ The free-space probe defaults to disk_preflight::available_bytes and is used by record_disk_footprint and the disk-floor resume re-measure
- ✅ **End-to-end mission tests for build-output reclaim** — 2 runs, 1 respawn
  Add end-to-end tests to crates/engine/tests/mission_test.rs.
  - `542c0af` [f-1-2] checkpoint (engine commit)
  - `f611313` [f-1-2] add end-to-end build_output_cleanup_ mission tests for build-output reclaim
  - ✓ A worktree-mode mission with a >= 4 MiB gitignored target/ and low probed free space passes ms-1 validation with no engine/disk block, and the event log records target removed with bytes >= 4 MiB
  - ✓ A file outside the worktree reachable through a symlink inside target/ survives the removal
  - ✓ A configured entry that is a symlink to an outside directory is reported skipped-symlink and its target directory and file survive
  - ✓ With no configured build directories no reclaimed decision is recorded, target/ is still measured in the footprint, and the milestone blocks with engine/disk as before
  - ✓ All three tests are selected by the filter build_output_cleanup_ and pass; existing disk_f mission tests still pass
- ✅ **Document build-output reclaim in config docs, changelog and knowledge notes** — 2 runs, 1 respawn
  Documentation only.
  - `a27c190` [f-1-3] document build-output reclaim in config docs, changelog and knowledge notes
  - `3ec0245` [f-1-3] fix review follow-ups in build-output reclaim docs
  - ✓ docs/config-composition.md documents buildOutputDirs and buildOutputMarginBytes: defaults, operator-only status, the runtime patch form, the trigger and its conditions, the safety rules and the resume limit
  - ✓ CHANGELOG.md has an Unreleased `Added:` entry containing buildOutputDirs
  - ✓ mission-pipeline.md, inviolable-invariants.md and gates.md each gain a line containing `build output`, a dated `Rechecked <UTC date> (UTC)` paragraph, last_verified set to the UTC date, and build_output.rs and disk_footprint.rs in verified_against
  - ✓ inviolable-invariants.md states plainly that the engine may delete files without per-action consent and lists every limit
  - ✓ No file outside docs/config-composition.md, CHANGELOG.md and docs/knowledge/** is changed
- ✅ **Knowledge vault freshness pass** — 1 run
  Make `cargo run --locked --package kranz -- knowledge-refresh` exit 0 after this mission's code and docs changes.
  - `9af82a4` [f-1-4] recheck glossary and lessons notes against build-output reclaim
  - ✓ cargo run --locked --package kranz -- knowledge-refresh exits 0
  - ✓ Every note touched in this feature carries a new dated `Rechecked <UTC date> (UTC)` paragraph and last_verified equal to that UTC date
  - ✓ No file outside docs/knowledge/ is changed by this feature

## Validation history

### ms-1 round 1 — Build output is reclaimed at milestone boundaries before the floor blocks

No findings.

## Contract outcomes

- ✅ **[a1]** Engine tests cover both milestone boundaries. Configured build output in the mission's own integration worktree is removed when probed free space is below floor + margin, and the following floor check sees the post-removal state, so no engine/disk block follows when space is recovered. Nothing is removed at exactly floor + margin or above, when buildOutputDirs is empty, when the active repo is not the mission's own integration worktree, or when free space cannot be measured. A reclaim whose entries are all skipped still records one decision. *(command: `out=$(cargo test -p kranz-engine --lib build_output_boundary_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a2]** End to end: a worktree-mode mission with a large gitignored target/ and low free space (through the test seam) passes the next boundary without an engine/disk block, and the event log records target removed with its bytes. A file outside the worktree, reachable through a symlink inside target/ or through a configured entry that is itself a symlink, survives. With no configured directories nothing is removed and the milestone blocks on the floor as before. *(command: `out=$(cargo test -p kranz-engine --test mission_test build_output_cleanup_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a3]** Anti-vacuity: neither new test-name prefix existed at the mission base, and at HEAD there are at least 8 build_output_boundary_ engine tests and at least 3 build_output_cleanup_ mission tests, so the a1/a2 filters match only new tests. *(command: `! git grep -qE 'build_output_(boundary|cleanup)_' $KRANZ_BASE_SHA -- crates && n1=$(git grep -hE 'fn build_output_boundary_' HEAD -- crates/engine/src | grep -c .) && n2=$(git grep -hE 'fn build_output_cleanup_' HEAD -- crates/engine/tests/mission_test.rs | grep -c .) && printf 'boundary=%s cleanup=%s\n' "$n1" "$n2" && [ "$n1" -ge 8 ] && [ "$n2" -ge 3 ]`)*
- ✅ **[a4]** The existing disk footprint, disk floor and disk-floor resume tests are kept: the set of disk_f* test names is the same as at the mission base, and they all pass in both the engine library and the mission test binary. *(command: `b_names=$(git grep -hoE 'fn disk_f[a-z0-9_]+' $KRANZ_BASE_SHA -- crates | sort); h_names=$(git grep -hoE 'fn disk_f[a-z0-9_]+' HEAD -- crates | sort); [ "$b_names" = "$h_names" ] || { printf 'disk_f test set changed\n'; exit 1; }; out1=$(cargo test -p kranz-engine --lib disk_f 2>&1); rc1=$?; printf '%s\n' "$out1"; out2=$(cargo test -p kranz-engine --test mission_test disk_f 2>&1); rc2=$?; printf '%s\n' "$out2"; [ "$rc1" -eq 0 ] && [ "$rc2" -eq 0 ] && printf '%s\n' "$out1" | grep -qE 'test result: ok\. [1-9]' && printf '%s\n' "$out2" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a5]** Positioning freeze: worker/validator prompts, the agent build environment and the event schema are unchanged. *(command: `git diff --stat --exit-code $KRANZ_BASE_SHA -- crates/engine/src/prompts.rs crates/engine/src/agent_env.rs crates/engine/src/events.rs`)*
- ✅ **[a6]** The workspace is formatted and clippy-clean. *(command: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings`)*
- ✅ **[a7]** The full workspace test suite passes, excluding the sandbox-incompatible process_tree tests. *(command: `cargo test --workspace -- --skip=process_tree`)*
- ✅ **[a8]** The knowledge vault is fresh: knowledge-refresh reports no stale or unverifiable note. *(command: `cargo run --locked --package kranz -- knowledge-refresh`)*
- ✅ **[a9]** The feature is documented: docs/config-composition.md names buildOutputDirs and buildOutputMarginBytes, CHANGELOG.md gains an entry naming buildOutputDirs, and the mission-pipeline, inviolable-invariants and gates knowledge notes each gain a line about build output. *(command: `grep -nE 'buildOutputDirs' docs/config-composition.md && grep -nE 'buildOutputMarginBytes' docs/config-composition.md && git diff $KRANZ_BASE_SHA -- CHANGELOG.md | grep -E '^\+.*buildOutputDirs' && for f in docs/knowledge/architecture/mission-pipeline.md docs/knowledge/decisions/inviolable-invariants.md docs/knowledge/validation/gates.md; do git diff $KRANZ_BASE_SHA -- "$f" | grep -iE '^\+.*build output' || exit 1; done`)*
- ✅ **[a10]** docs/knowledge/decisions/inviolable-invariants.md says plainly that the engine may now delete files without per-action human consent, and states every limit: only operator-configured buildOutputDirs entries; only inside the mission's own integration worktree (worktree isolation), never the primary checkout, another mission's worktree, a validator snapshot or a shared cache; never a symlinked entry or parent, never by following a symlink, never a directory holding git-tracked files; only at milestone start or the top of a validation round, with no session running; only when measured free space is below diskFloorBytes + buildOutputMarginBytes; always recorded as an orchestrator.decision. docs/config-composition.md, CHANGELOG.md and the knowledge notes describe what the code actually does, including that a disk-floor resume does not itself reclaim. *(agent judgement)*
- ✅ **[a11]** In the mission diff, build-output removal is reachable only from the milestone-start and validation-round boundary points, before the footprint record and floor check: not per feature, per command, in the parallel batch, in handle_blocked/resume or at the final gate. It calls build_output::remove_build_output unchanged (no loosened symlink, tracked-file or confinement rules), and the own-worktree check fails closed: nothing is removed in checkout mode or when a path cannot be canonicalised. *(agent judgement)*

All assertions passed at the final contract gate (waivers, if any, appear in the validation history).
