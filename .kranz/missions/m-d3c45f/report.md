# Mission report — m-d3c45f

**Goal:** Make `sandbox::tests::cache_write_deny_bwrap_stacks_ro_binds_over_real_cache` pass wherever the suite runs, including the contract environment, after first proving with tests whether a writable root under the home mask that is an ancestor of an existing Cargo cache directory can leave that cache writable inside the bubblewrap wrap.

Branch `kranz/mission-m-d3c45f` (from `main`). Plan of record: [plan.md](plan.md).

## The plan

1 milestone, 4 features, gated by 10 contract assertions (8 command, 2 judgement).

1. **Cache ro-bind ordering is proven and the test passes in the contract environment**
   - Settle the production question: ordering helper, ancestor test under the home mask, explanatory comment — Repository: Rust workspace; all work is in crates/engine/src/sandbox.rs (package kranz-engine).
   - Fix the original test's ordering assertion and add the contract-home HOME/TMPDIR variant — Repository: Rust workspace; work only in crates/engine/src/sandbox.rs (package kranz-engine), `mod tests`.
   - Linux live bubblewrap test: a wrapped write into the cache fails under a writable ancestor — Repository: Rust workspace; work only in crates/engine/src/sandbox.rs `mod tests` (package kranz-engine).
   - Recheck the knowledge notes that cite sandbox.rs — Repository root contains docs/knowledge/ (an Obsidian-style vault with YAML front matter: title, owner, freshness, last_verified, verified_…

**Chosen approach:** Prove the production question first with an argv-level ancestor test under a deterministic HOME mask (isolated global-home process), keep p…
**Elapsed:** 50m 22s
**Tokens:** 320 in / 135251 out / 10862229 cache read / 635427 cache write
**Cost:** $7.79 actual vs $4.49–$26.71 estimated (expected $11.95)
**Interventions:** 0 (0 steers, 0 grant decisions, 0 revision rulings, 0 operator unblocks)

## Workspace
- **Isolation:** `worktree`
- **Worker/validator cwd:** `/var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-wt-8fc3563e44c243a57868260c-m-d3c45f-_integration`
- **Sandbox:** worker `off`; scrutiny `off`; functional `off`
- **Provider:** local-worktree (source isolation) · template: worktree · no workspace contract
- **Workspace contract:** no workspace contract (source isolation only)
- **Preflight:** preflight: 3 issue(s): [warn] command assertion [a1] runs `cargo test` without anti-vacuity (`ok. [1-9]`); a zero-test filter would pass vacuously; [warn] command assertion [a2] runs `cargo test` with… [truncated]

## What shipped

### Milestone 1 — Cache ro-bind ordering is proven and the test passes in the contract environment ✅

- ✅ **Settle the production question: ordering helper, ancestor test under the home mask, explanatory comment** — 2 runs, 1 respawn
  Repository: Rust workspace; all work is in crates/engine/src/sandbox.rs (package kranz-engine).
  - `dee2724` [f-1-1] checkpoint (engine commit)
  - ✓ cache_ro_bind_order_check_rejects_rw_ancestor_after_last_ro_bind passes and covers: rw ancestor after last ro bind rejected; later --ro-bind-try restores; string-prefix siblings are not ancestors; missing ro bind rejected; self rw bind rejected; --dev-bind rejected
  - ✓ cache_ro_bind_survives_writable_ancestor_under_home_mask passes in an isolated global-home process for the tmpdir, session_cwd and extraWrite ancestor cases, asserting the home --tmpfs mask and the rw rebind of the ancestor after the first cache --ro-bind as preconditions
  - ✓ For registry/ and git/ in every case, no read-write bind of the cache or an ancestor follows the cache's last read-only bind
  - ✓ bubblewrap_args has a comment explaining why the fault is unreachable, and nothing above mod tests changed except comments (or, if the test failed, the worker stopped and reported without modifying production code)
  - ✓ cargo fmt --all --check, workspace clippy with -D warnings, and cargo test -p kranz-engine --lib sandbox::tests all pass
- ✅ **Fix the original test's ordering assertion and add the contract-home HOME/TMPDIR variant** — 1 run
  Repository: Rust workspace; work only in crates/engine/src/sandbox.rs (package kranz-engine), `mod tests`.
  - `09b7f4c` [f-1-2] fix cache ro-bind ordering assertion, add contract-home variant
  - ✓ cache_write_deny_bwrap_stacks_ro_binds_over_real_cache passes in an ordinary shell and with HOME set to a temp dir and TMPDIR under it
  - ✓ Its ordering assertion uses cache_bind_order_violation: no read-write bind of the registry or an ancestor follows the registry's last read-only bind; the explicit ro-bind presence and absent-git checks remain
  - ✓ cache_ro_bind_stacks_over_real_cache_with_contract_home_env passes, runs in an isolated global-home process with HOME=T and TMPDIR=T/tmp, and asserts the home --tmpfs mask plus a --bind after the first registry --ro-bind as reproduction preconditions
  - ✓ No production code above mod tests changes in this feature
  - ✓ cargo fmt --all --check, workspace clippy -D warnings and cargo test -p kranz-engine --lib sandbox::tests pass
- ✅ **Linux live bubblewrap test: a wrapped write into the cache fails under a writable ancestor** — 1 run
  Repository: Rust workspace; work only in crates/engine/src/sandbox.rs `mod tests` (package kranz-engine).
  - `5f4bc33` [f-1-3] add live bwrap test for cache ro-bind under writable ancestor
  - ✓ cache_ro_bind_linux_bwrap_denies_write_under_writable_ancestor exists with #[cfg(target_os = "linux")], calls isolated_global_home_test and bwrap_can_apply() at the top
  - ✓ On Linux with bwrap it shows the writable ancestor accepts a write, the cache is readable, and touch into registry/ and git/ fails, with no probe file left on the host
  - ✓ All probe failures are reported via wrap_probe_failure, distinguishing bubblewrap start-up failure from a breach
  - ✓ On macOS the cache_ro_bind_ filter runs exactly 3 tests, all passing; fmt and workspace clippy pass
- ✅ **Recheck the knowledge notes that cite sandbox.rs** — 1 run
  Repository root contains docs/knowledge/ (an Obsidian-style vault with YAML front matter: title, owner, freshness, last_verified, verified_…
  - `40b68db` [f-1-4] recheck knowledge notes citing sandbox.rs cache ro-bind proof
  - ✓ child-containment.md and inviolable-invariants.md each gain a single-line 'Rechecked YYYY-MM-DD (UTC)' paragraph naming sandbox.rs, with last_verified set to that UTC date
  - ✓ Every file named in each new Rechecked paragraph is in that note's verified_against, without duplicates
  - ✓ cargo run --locked --package kranz -- knowledge-refresh exits 0
  - ✓ Only files under docs/knowledge/ changed in this feature

## Validation history

### ms-1 round 1 — Cache ro-bind ordering is proven and the test passes in the contract environment

No findings.

## Contract outcomes

- ✅ **[a1]** The original test sandbox::tests::cache_write_deny_bwrap_stacks_ro_binds_over_real_cache passes when run by exact name inside the mission's contract environment (HOME = contract home, TMPDIR under it), the environment in which it failed on the base tree in mission m-7acb67. *(command: `out=$(cargo test -p kranz-engine --lib sandbox::tests::cache_write_deny_bwrap_stacks_ro_binds_over_real_cache -- --exact 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. 1 passed; 0 failed'`)*
- ✅ **[a2]** Anti-vacuity: no function name in sandbox.rs at the base commit starts with the prefix cache_ro_bind_, and at HEAD the filter sandbox::tests::cache_ro_bind_ runs exactly the new tests (3 on non-Linux hosts, 4 on Linux) and all pass, including each named all-platform test. *(command: `base=$(git grep -h -o -E 'fn cache_ro_bind_[a-z0-9_]+' "$KRANZ_BASE_SHA" -- crates/engine/src/sandbox.rs | sort -u); printf 'base_names=%s\n' "$base"; [ -z "$base" ] || { echo 'prefix cache_ro_bind_ collides with a pre-existing fn'; exit 1; }; if [ "$(uname -s)" = Linux ]; then want=4; else want=3; fi; printf 'want=%s\n' "$want"; out=$(cargo test -p kranz-engine --lib sandbox::tests::cache_ro_bind_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] || exit 1; printf '%s\n' "$out" | grep -qE "test result: ok\. $want passed; 0 failed" || exit 1; for t in cache_ro_bind_order_check_rejects_rw_ancestor_after_last_ro_bind cache_ro_bind_survives_writable_ancestor_under_home_mask cache_ro_bind_stacks_over_real_cache_with_contract_home_env; do printf '%s\n' "$out" | grep -qE "sandbox::tests::$t \.\.\. ok" || { echo "missing passing test $t"; exit 1; }; done`)*
- ✅ **[a3]** Every test in sandbox::tests passes inside the contract environment (regression guard: no other sandbox test is broken by the change). *(command: `out=$(cargo test -p kranz-engine --lib sandbox::tests 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`)*
- ✅ **[a4]** The Linux live bubblewrap test cache_ro_bind_linux_bwrap_denies_write_under_writable_ancestor exists, is compiled only on Linux, runs in an isolated global-home process, and gates on bwrap_can_apply() (so CI's KRANZ_REQUIRED_CAPABILITIES=bwrap turns a missing bwrap into a failure, not a silent skip). *(command: `f=crates/engine/src/sandbox.rs; n=$(grep -n 'fn cache_ro_bind_linux_bwrap_denies_write_under_writable_ancestor' "$f" | head -1 | cut -d: -f1); printf 'line=%s\n' "$n"; [ -n "$n" ] || exit 1; attrs=$(sed -n "$((n-4)),$((n-1))p" "$f"); body=$(sed -n "$n,$((n+80))p" "$f"); printf 'attrs:\n%s\nbody:\n%s\n' "$attrs" "$body"; printf '%s\n' "$attrs" | grep -q 'cfg(target_os = "linux")' && printf '%s\n' "$body" | grep -q 'bwrap_can_apply()' && printf '%s\n' "$body" | grep -q 'isolated_global_home_test'`)*
- ✅ **[a5]** Workspace clippy passes with warnings denied across all targets. *(command: `cargo clippy --workspace --all-targets -- -D warnings`)*
- ✅ **[a6]** Formatting is clean across the workspace. *(command: `cargo fmt --all --check`)*
- ✅ **[a7]** Knowledge freshness holds: knowledge-refresh exits 0, and both notes that list crates/engine/src/sandbox.rs in verified_against (child-containment.md and inviolable-invariants.md) gain a single-line 'Rechecked YYYY-MM-DD (UTC)' paragraph that names sandbox.rs. *(command: `cargo run --locked --package kranz -- knowledge-refresh; rc=$?; printf 'knowledge-refresh rc=%s\n' "$rc"; [ "$rc" -eq 0 ] || exit 1; for f in docs/knowledge/validation/child-containment.md docs/knowledge/decisions/inviolable-invariants.md; do added=$(git diff "$KRANZ_BASE_SHA" -- "$f" | grep -E '^\+Rechecked [0-9]{4}-[0-9]{2}-[0-9]{2} \(UTC\).*sandbox\.rs'); printf '%s added: %s\n' "$f" "$added"; [ -n "$added" ] || exit 1; done`)*
- ✅ **[a8]** Scope: outside mission records under .kranz/, the mission changes only crates/engine/src/sandbox.rs, CHANGELOG.md and files under docs/knowledge/, and it changes at least one file. *(command: `changed=$(git diff --name-only "$KRANZ_BASE_SHA" | grep -v '^\.kranz/'); printf 'changed:\n%s\n' "$changed"; outside=$(printf '%s\n' "$changed" | grep -v -E '^(crates/engine/src/sandbox\.rs|CHANGELOG\.md|docs/knowledge/.+)$' | grep -v '^$'); printf 'outside:\n%s\n' "$outside"; [ -n "$changed" ] && [ -z "$outside" ]`)*
- ✅ **[a9]** The open question is answered explicitly and fail-closed. Either (i) bubblewrap_args' bind logic is behaviourally unchanged (only comments differ above the test module) and a code comment in bubblewrap_args states why a read-write writable-root rebind cannot leave an existing Cargo cache directory writable (the restored-deny loop re-stacks cache ro-binds under a rebound private root; the Cargo home is always an authority mask root whose registry/git are re-exposed only by --ro-bind-try under a tmpfs and --remount-ro after any ancestor rebind), or (ii) bubblewrap_args now stacks the cache read-only binds after the last rebind, fails closed, and CHANGELOG.md's Unreleased section has a 'Fixed:' entry naming the containment fault. *(agent judgement)*
- ✅ **[a10]** The new tests check what matters, not a literal argv ordering: the ancestor test builds a writable root under the masked HOME that is an ancestor of existing registry/ and git/ cache directories, asserts the precondition (home --tmpfs present and a read-write rebind of the ancestor after the cache's first --ro-bind), and asserts that no read-write bind of the cache or an ancestor follows the cache's last read-only bind; the contract-home variant asserts it reproduces the m-7acb67 shape; the Linux live test shows the ancestor is writable, the cache is readable, and a write into the cache fails, and distinguishes a bubblewrap start-up failure from a verdict. *(agent judgement)*

All assertions passed at the final contract gate (waivers, if any, appear in the validation history).
