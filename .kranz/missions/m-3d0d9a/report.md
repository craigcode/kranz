# Mission report — m-3d0d9a

**Goal:** Confirm and fix five integrity defects in kranz-engine: mission layout resolution anchoring on the wrong `.kranz`, mission ids colliding with seal-tree directory names, lock generations repeating after release, late-landing control commands being quarantined as replays, and merge/status reads skipping the rollback check. Each fix carries a test that fails without it.

Branch `kranz/mission-m-3d0d9a` (from `main`). Plan of record: [plan.md](plan.md).

## The plan

3 milestones, 8 features, gated by 15 contract assertions (15 command, 0 judgement).

1. **Mission paths resolve unambiguously**
   - Anchor mission-layout resolution on the repository's own .kranz — CONTEXT.
   - Refuse seal-tree directory names as mission ids — CONTEXT.
2. **Lock fencing and control commands apply exactly once**
   - Lock generations never repeat; released or replaced holders fail closed — CONTEXT.
   - Late-landing control commands are applied once, not quarantined — CONTEXT.
3. **Merge and status reads refuse a rolled-back log**
   - Checked event reader and PR-handoff refusal — CONTEXT.
   - Engine merge path refuses a rolled-back log — CONTEXT.
   - Server merge and status routes refuse a rolled-back log — CONTEXT.
   - kranz status refuses a rolled-back log — CONTEXT.

**Chosen approach:** Five confirmed defects, each fixed at its root with a test that fails first.
**Elapsed:** 11h 49m 47s
**Tokens:** 858 in / 246262 out / 33678318 cache read / 1333039 cache write
**Cost:** $19.55 actual vs $9.53–$61.94 estimated (expected $28.05)
**Interventions:** 2 (1 steer, 0 grant decisions, 0 revision rulings, 1 operator unblock)

## Workspace
- **Isolation:** `worktree`
- **Worker/validator cwd:** `/var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-wt-8fc3563e44c243a57868260c-m-3d0d9a-_integration`
- **Sandbox:** worker `off`; scrutiny `off`; functional `off`
- **Provider:** local-worktree (source isolation) · template: worktree · no workspace contract
- **Workspace contract:** no workspace contract (source isolation only)
- **Preflight:** preflight: clear — no advisory issues recorded

## What shipped

### Milestone 1 — Mission paths resolve unambiguously ✅

- ✅ **Anchor mission-layout resolution on the repository's own .kranz** — 1 run
  CONTEXT.
  - `fadf2bf` [f-1-1] anchor mission-layout resolution on the outermost .kranz
  - `6a3fdae` [f-1-1] cargo fmt
  - ✓ open_read_nofollow refuses `<repo>/.kranz/missions/m-1/link/.kranz/tickets/x` when `link` is a symlink (test fails on the unmodified code)
  - ✓ open_parent_nofollow refuses the same path (test fails on the unmodified code)
  - ✓ a repo below an unrelated `.kranz/repos/...` ancestor still reads its own mission files, and a symlinked mission dir inside it is refused
  - ✓ a plain single-`.kranz` mission path reads normally
  - ✓ `cargo test -p kranz-engine --lib paths::` and `--test bounded_file_read_test` still pass
- ✅ **Refuse seal-tree directory names as mission ids** — 3 runs, 2 respawns
  CONTEXT.
  - `ccd3d99` [f-1-2] refuse hwm/ctl/lockgen as mission ids
  - `45a558f` [f-1-2] checkpoint (engine commit)
  - `85b8497` [f-1-2] fix test-order-dependent KRANZ_HOME global in reserved mission id tests
  - ✓ is_safe_id refuses hwm, ctl, lockgen in any ASCII case and with trailing dots (fails on the unmodified code)
  - ✓ look-alike ids such as hwm1, m-hwm, ctl-2 remain safe
  - ✓ seal_floor_path returns None for reserved ids and never names a mark directory for safe ids
  - ✓ high_water_path and control_mark_path build from the shared constants listed in SEAL_RESERVED_NAMES
  - ✓ the kranz CLI exits non-zero with `invalid mission id` for mission id `hwm` (fails on the unmodified code)

### Milestone 2 — Lock fencing and control commands apply exactly once ✅

- ✅ **Lock generations never repeat; released or replaced holders fail closed** — 2 runs, 1 respawn
  CONTEXT.
  - `3a381aa` [f-2-1] persist lock generation outside the lock file so it never repeats
  - `0044945` [f-2-1] cargo fmt
  - ✓ generations observed across repeated acquire/release cycles and a steal on one mission are strictly increasing (fails on the unmodified code)
  - ✓ a holder whose lock was stolen and then released cannot append, nor after a fresh third acquire, while the third holder can (fails on the unmodified code)
  - ✓ replaced_an_existing_lock is false for a fresh acquire after release and true after a steal
  - ✓ the persisted counter lives under `seals/<fp>/lockgen/<mission>` and never lowers
  - ✓ existing event_log_test, event_log:: and mission_catalog:: tests still pass
- ✅ **Late-landing control commands are applied once, not quarantined** — 1 run
  CONTEXT.
  - `e7576cd` [f-2-2] apply late-landing control commands once instead of quarantining them
  - ✓ a signed file landing after a later-named file was acknowledged is drained, not quarantined (fails on the unmodified code)
  - ✓ re-landing any acknowledged name is still quarantined as a replay
  - ✓ a name older than the mark minus CONTROL_REPLAY_WINDOW is quarantined
  - ✓ read_control_mark still returns the highest acknowledged name (mark file change is additive)
  - ✓ the out-of-order integration test applies both commands exactly once with no .bad file (fails on the unmodified code)
  - ✓ 40 concurrently enqueued commands are each applied exactly once with no .bad file
  - ✓ existing control:: and control_digest_test tests still pass

### Milestone 3 — Merge and status reads refuse a rolled-back log ✅

- ✅ **Checked event reader and PR-handoff refusal** — 2 runs, 1 respawn
  CONTEXT.
  - `b2e092b` [f-3-1] refuse a rolled-back log in merge/status reads and PR handoff
  - `0f70263` [f-3-1] fix resumeing/reading typo and false overwrite claim in rollback refusal
  - ✓ read_events_checked refuses a log truncated below its high-water mark with LogCorruption naming the high-water mark
  - ✓ read_events_checked accepts a healthy log and a snapshot behind the log
  - ✓ read_events_checked reads both witnesses before reading the log (visible in the code)
  - ✓ check_no_rollback keeps its signature and resume still refuses a truncated log
  - ✓ PR-handoff assessment refuses a rolled-back log (fails on the unmodified code)
- ✅ **Engine merge path refuses a rolled-back log** — 3 runs, 2 respawns
  CONTEXT.
  - `5d187fa` [f-3-2] checkpoint (engine commit)
  - `156c239` [f-3-2] checkpoint (engine commit)
  - `26f833f` [f-3-2] refuse a rolled-back log in merge_mission_with_external_evidence and Audit::open
  - `4c88fa3` [f-3-2] cargo fmt fixup
  - ✓ merging a completed mission whose log was truncated below its high-water mark fails with a rollback refusal and leaves the base branch unchanged, with no external gates registered (fails on the unmodified code)
  - ✓ a healthy completed mission still merges
  - ✓ existing merge_test tests still pass
- ✅ **Server merge and status routes refuse a rolled-back log** — 3 runs, 2 respawns
  CONTEXT.
  - `4a4187b` [f-3-3] checkpoint (engine commit)
  - `30eee16` [f-3-3] checkpoint (engine commit)
  - `8c240a4` [f-3-3] fix unused-import warning, reorder changelog, cargo fmt fixups
  - ✓ GET /api/missions/{id}/state is non-2xx for a log truncated below its high-water mark (fails on the unmodified code)
  - ✓ POST merge is refused for a truncated completed mission and the base branch is not advanced (fails on the unmodified code)
  - ✓ the mission list treats a truncated log the same as a broken-chain log
  - ✓ every full-log state read in host.rs, rest.rs, ws.rs and multi.rs uses the checked reader
  - ✓ existing server_test merge and missions tests still pass
- ✅ **kranz status refuses a rolled-back log** — 1 run
  CONTEXT.
  - `b30f5f3` [f-3-4] kranz status refuses a rolled-back log
  - ✓ load_state errors with a high-water-mark refusal on a truncated sealed log (fails on the unmodified code)
  - ✓ load_state still loads a healthy sealed log
  - ✓ existing cli_test status tests still pass

## Validation history

### ms-1 round 1 — Mission paths resolve unambiguously

No findings.

### ms-2 round 1 — Lock fencing and control commands apply exactly once

- [minor] event_log.rs LockInfo.generation doc comment / f-2-1 fail-closed fencing — crates/engine/src/event_log.rs:1553-1555 still documents `generation: Option<u64>` as '`None` for legacy lock files — treated as generation 0 by append ownership checks', but the milestone's own fix (… [truncated]

Disposition: waived.
- event_log.rs LockInfo.generation doc comment / f-2-1 fail-closed fencing: Confirmed: the comment on the `generation` field is stale. It still says a None generation is 'treated as generation 0', but f-2-1 changed both the append fence and Drop to compare against `Some(self.lock_generation)`, so a None generation now fails closed. The code is correct, though, and the generation_ tests (a4) pin the fail-closed behaviour, so no contract assertion or feature criterion is affected. A fix-feature would also force a whole new ms-2 validation round, including the full workspace test run, just to change one comment. Not worth that. The stale comment should be corrected in a later cleanup (one line, flagged in this summary for the operator).

Disposition: milestone blocked — disk floor reached at ms-3 validation: 4.4 GiB (4718059520 bytes) free on the volume of /var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-wt-8fc3563e44c243a57868260c-m-3d0d9a-_integration, below the 5.0 GiB (5368709120 bytes) floor; the mission worktree /var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-wt-8fc3563e44c243a57868260c-m-3d0d9a-_integration takes 40.9 GiB (43882797917 bytes). Free disk space (for example the build output under /var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-wt-8fc3563e44c243a57868260c-m-3d0d9a-_integration), or have the operator lower this mission's diskFloorBytes (0 disables) with `POST /api/missions/<id>/control with body {"kind":"config-change","patch":{"diskFloorBytes":<bytes>}}`, then resume. Editing the config file only affects new missions, not this running one.

### ms-3 round 1 — Merge and status reads refuse a rolled-back log

No findings.

## Contract outcomes

- ✅ **[a1]** Mission-layout path resolution anchors on the repository's own (outermost matching) `.kranz`: a symlink above a nested `.kranz` component is refused by both the read and the parent-pinning helpers, and a repository below an unrelated `.kranz` ancestor still resolves. *(command: `out=$(cargo test -p kranz-engine --lib layout_anchor_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a2]** The seal-tree directory names (`hwm`, `ctl`, `lockgen`) are refused as mission ids case-insensitively and with trailing dots stripped. Look-alike ids stay valid, and no valid id's seal-floor path can name a mark directory. *(command: `out=$(cargo test -p kranz-engine --lib reserved_mission_id_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a3]** The kranz CLI refuses a reserved mission id with a non-zero exit and an `invalid mission id` error. *(command: `out=$(cargo test -p kranz --test cli_test reserved_mission_id_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a4]** A mission lock's generation never repeats across release and reacquire, and a holder whose lock was stolen and then released (or replaced by a fresh acquire) fails closed on its next append. *(command: `out=$(cargo test -p kranz-engine --test event_log_test lock_generation_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a5]** A correctly signed control file that lands after a later-named file was acknowledged is drained, not quarantined. An already-acknowledged name, and a name older than the replay window, are still refused as replays. *(command: `out=$(cargo test -p kranz-engine --lib control_late_landing_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a6]** Concurrently enqueued control commands are each drained and applied exactly once, with no file quarantined. *(command: `out=$(cargo test -p kranz-engine --test control_digest_test concurrent_control_commands_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a7]** The engine's checked event reader refuses a log truncated below its high-water mark or snapshot with the same LogCorruption refusal resume uses, and accepts a healthy log or a snapshot that is behind the log. *(command: `out=$(cargo test -p kranz-engine --test event_log_test rollback_read_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a8]** The PR-handoff assessment refuses a rolled-back mission log. *(command: `out=$(cargo test -p kranz-engine --lib rollback_read_pr_handoff_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a9]** The engine merge path refuses to merge a mission whose log was rolled back, including when no external gates are registered. *(command: `out=$(cargo test -p kranz-engine --test merge_test rollback_read_merge_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a10]** The server's merge route and its mission state/list status reads refuse a rolled-back log the same way they treat a corrupt log. *(command: `out=$(cargo test -p kranz-server --test server_test rollback_read_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a11]** `kranz status` refuses a rolled-back mission log with an error naming the high-water mark. *(command: `out=$(cargo test -p kranz --test cli_test rollback_read_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a12]** The contract files `crates/engine/src/events.rs` and `crates/engine/src/types.rs` are unchanged relative to the mission base. *(command: `git diff --quiet $KRANZ_BASE_SHA -- crates/engine/src/events.rs crates/engine/src/types.rs`)*
- ✅ **[a13]** The workspace is rustfmt-clean. *(command: `cargo fmt --all --check`)*
- ✅ **[a14]** The workspace is clippy-clean with warnings denied. *(command: `cargo clippy --workspace --all-targets -- -D warnings`)*
- ✅ **[a15]** The full workspace test suite passes (process-group tests that cannot run in the sandboxed validator worktree are skipped). *(command: `cargo test --workspace -- --skip process_tree`)*

All assertions passed at the final contract gate (waivers, if any, appear in the validation history).
