# Mission plan — m-d3c45f

**Goal:** Make `sandbox::tests::cache_write_deny_bwrap_stacks_ro_binds_over_real_cache` pass wherever the suite runs, including the contract environment, after first proving with tests whether a writable root under the home mask that is an ancestor of an existing Cargo cache directory can leave that cache writable inside the bubblewrap wrap.

Branch `kranz/mission-m-d3c45f` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Commands** (1; each is a prefix, so `x` also allows `x <anything>`):
- `cargo run --locked --package kranz -- knowledge-refresh`

**Write paths** (3; glob patterns the mission may change):
- `crates/engine/src/sandbox.rs`
- `CHANGELOG.md`
- `docs/knowledge/**`

## Cost estimate

Estimated **$4.49 – $26.71** (expected ~$11.95). Rough estimate — live usage is authoritative; based on 72 completed mission(s).

Context-fit check (corpus p90 over 87 plan(s): 5519 chars / 25 files):
- **f-1-1** (Settle the production question: ordering helper, ancestor test under the home mask, explanatory comment) — spec is 7226 chars (corpus p90: 5519); spec points at 37 files (corpus p90: 25)

## Considered alternatives

**Chosen approach:** Prove the production question first with an argv-level ancestor test under a deterministic HOME mask (isolated global-home process), keep production behaviour unchanged with an explanatory comment unless that test shows a fault, then relax the original test to the property that matters, add the HOME/TMPDIR variant and a Linux live bwrap proof, and recheck the knowledge notes in a separate small feature.

Rejected shapes:
- **Unconditionally change bubblewrap_args to re-stack every cache ro-bind after the last rebind** — A containment-code change without a demonstrated fault; adds risk and note churn when the planner's reading shows the existing restore loop and Cargo-home mask already cover the case.
- **Keep the literal ordering assertion and skip the test when its tempdirs sit under HOME** — Hides the contract-environment layout instead of covering it, and still never answers whether production can leave the cache writable.
- **One feature doing tests, test fix, Linux proof and knowledge recheck** — Unlikely to fit in 50 turns given cargo build times, and mixes the settle-the-question step with the test change the user asked to come after it.

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** The original test sandbox::tests::cache_write_deny_bwrap_stacks_ro_binds_over_real_cache passes when run by exact name inside the mission's contract environment (HOME = contract home, TMPDIR under it), the environment in which it failed on the base tree in mission m-7acb67.
  `out=$(cargo test -p kranz-engine --lib sandbox::tests::cache_write_deny_bwrap_stacks_ro_binds_over_real_cache -- --exact 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. 1 passed; 0 failed'`
- **[a2]** Anti-vacuity: no function name in sandbox.rs at the base commit starts with the prefix cache_ro_bind_, and at HEAD the filter sandbox::tests::cache_ro_bind_ runs exactly the new tests (3 on non-Linux hosts, 4 on Linux) and all pass, including each named all-platform test.
  `base=$(git grep -h -o -E 'fn cache_ro_bind_[a-z0-9_]+' "$KRANZ_BASE_SHA" -- crates/engine/src/sandbox.rs | sort -u); printf 'base_names=%s\n' "$base"; [ -z "$base" ] || { echo 'prefix cache_ro_bind_ collides with a pre-existing fn'; exit 1; }; if [ "$(uname -s)" = Linux ]; then want=4; else want=3; fi; printf 'want=%s\n' "$want"; out=$(cargo test -p kranz-engine --lib sandbox::tests::cache_ro_bind_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] || exit 1; printf '%s\n' "$out" | grep -qE "test result: ok\. $want passed; 0 failed" || exit 1; for t in cache_ro_bind_order_check_rejects_rw_ancestor_after_last_ro_bind cache_ro_bind_survives_writable_ancestor_under_home_mask cache_ro_bind_stacks_over_real_cache_with_contract_home_env; do printf '%s\n' "$out" | grep -qE "sandbox::tests::$t \.\.\. ok" || { echo "missing passing test $t"; exit 1; }; done`
- **[a3]** Every test in sandbox::tests passes inside the contract environment (regression guard: no other sandbox test is broken by the change).
  `out=$(cargo test -p kranz-engine --lib sandbox::tests 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a4]** The Linux live bubblewrap test cache_ro_bind_linux_bwrap_denies_write_under_writable_ancestor exists, is compiled only on Linux, runs in an isolated global-home process, and gates on bwrap_can_apply() (so CI's KRANZ_REQUIRED_CAPABILITIES=bwrap turns a missing bwrap into a failure, not a silent skip).
  `f=crates/engine/src/sandbox.rs; n=$(grep -n 'fn cache_ro_bind_linux_bwrap_denies_write_under_writable_ancestor' "$f" | head -1 | cut -d: -f1); printf 'line=%s\n' "$n"; [ -n "$n" ] || exit 1; attrs=$(sed -n "$((n-4)),$((n-1))p" "$f"); body=$(sed -n "$n,$((n+80))p" "$f"); printf 'attrs:\n%s\nbody:\n%s\n' "$attrs" "$body"; printf '%s\n' "$attrs" | grep -q 'cfg(target_os = "linux")' && printf '%s\n' "$body" | grep -q 'bwrap_can_apply()' && printf '%s\n' "$body" | grep -q 'isolated_global_home_test'`
- **[a5]** Workspace clippy passes with warnings denied across all targets.
  `cargo clippy --workspace --all-targets -- -D warnings`
- **[a6]** Formatting is clean across the workspace.
  `cargo fmt --all --check`
- **[a7]** Knowledge freshness holds: knowledge-refresh exits 0, and both notes that list crates/engine/src/sandbox.rs in verified_against (child-containment.md and inviolable-invariants.md) gain a single-line 'Rechecked YYYY-MM-DD (UTC)' paragraph that names sandbox.rs.
  `cargo run --locked --package kranz -- knowledge-refresh; rc=$?; printf 'knowledge-refresh rc=%s\n' "$rc"; [ "$rc" -eq 0 ] || exit 1; for f in docs/knowledge/validation/child-containment.md docs/knowledge/decisions/inviolable-invariants.md; do added=$(git diff "$KRANZ_BASE_SHA" -- "$f" | grep -E '^\+Rechecked [0-9]{4}-[0-9]{2}-[0-9]{2} \(UTC\).*sandbox\.rs'); printf '%s added: %s\n' "$f" "$added"; [ -n "$added" ] || exit 1; done`
- **[a8]** Scope: outside mission records under .kranz/, the mission changes only crates/engine/src/sandbox.rs, CHANGELOG.md and files under docs/knowledge/, and it changes at least one file.
  `changed=$(git diff --name-only "$KRANZ_BASE_SHA" | grep -v '^\.kranz/'); printf 'changed:\n%s\n' "$changed"; outside=$(printf '%s\n' "$changed" | grep -v -E '^(crates/engine/src/sandbox\.rs|CHANGELOG\.md|docs/knowledge/.+)$' | grep -v '^$'); printf 'outside:\n%s\n' "$outside"; [ -n "$changed" ] && [ -z "$outside" ]`
- **[a9]** The open question is answered explicitly and fail-closed. Either (i) bubblewrap_args' bind logic is behaviourally unchanged (only comments differ above the test module) and a code comment in bubblewrap_args states why a read-write writable-root rebind cannot leave an existing Cargo cache directory writable (the restored-deny loop re-stacks cache ro-binds under a rebound private root; the Cargo home is always an authority mask root whose registry/git are re-exposed only by --ro-bind-try under a tmpfs and --remount-ro after any ancestor rebind), or (ii) bubblewrap_args now stacks the cache read-only binds after the last rebind, fails closed, and CHANGELOG.md's Unreleased section has a 'Fixed:' entry naming the containment fault. *(agent judgement)*
- **[a10]** The new tests check what matters, not a literal argv ordering: the ancestor test builds a writable root under the masked HOME that is an ancestor of existing registry/ and git/ cache directories, asserts the precondition (home --tmpfs present and a read-write rebind of the ancestor after the cache's first --ro-bind), and asserts that no read-write bind of the cache or an ancestor follows the cache's last read-only bind; the contract-home variant asserts it reproduces the m-7acb67 shape; the Linux live test shows the ancestor is writable, the cache is readable, and a write into the cache fails, and distinguishes a bubblewrap start-up failure from a verdict. *(agent judgement)*
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a5] cargo clippy --workspace --all-targets -- -D warnings; [a6] cargo fmt --all --check
base-expected-to-fail (benign): [a1] out=$(cargo test -p kranz-engine --lib sandbox::tests::cache_write_deny_bwrap_stacks_ro_binds_over_real_cache -- --exact 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. 1 passed; 0 failed'; [a2] base=$(git grep -h -o -E 'fn cache_ro_bind_[a-z0-9_]+' "$KRANZ_BASE_SHA" -- crates/engine/src/sandbox.rs | sort -u); printf 'base_names=%s\n' "$base"; [ -z "$base" ] || { echo 'prefix cache_ro_bind_ collides with a pre-existing fn'; exit 1; }; if [ "$(uname -s)" = Linux ]; then want=4; else want=3; fi; printf 'want=%s\n' "$want"; out=$(cargo test -p kranz-engine --lib sandbox::tests::cache_ro_bind_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] || exit 1; printf '%s\n' "$out" | grep -qE "test result: ok\. $want passed; 0 failed" || exit 1; for t in cache_ro_bind_order_check_rejects_rw_ancestor_after_last_ro_bind cache_ro_bind_survives_writable_ancestor_under_home_mask cache_ro_bind_stacks_over_real_cache_with_contract_home_env; do printf '%s\n' "$out" | grep -qE "sandbox::tests::$t \.\.\. ok" || { echo "missing passing test $t"; exit 1; }; done; [a3] out=$(cargo test -p kranz-engine --lib sandbox::tests 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a4] f=crates/engine/src/sandbox.rs; n=$(grep -n 'fn cache_ro_bind_linux_bwrap_denies_write_under_writable_ancestor' "$f" | head -1 | cut -d: -f1); printf 'line=%s\n' "$n"; [ -n "$n" ] || exit 1; attrs=$(sed -n "$((n-4)),$((n-1))p" "$f"); body=$(sed -n "$n,$((n+80))p" "$f"); printf 'attrs:\n%s\nbody:\n%s\n' "$attrs" "$body"; printf '%s\n' "$attrs" | grep -q 'cfg(target_os = "linux")' && printf '%s\n' "$body" | grep -q 'bwrap_can_apply()' && printf '%s\n' "$body" | grep -q 'isolated_global_home_test'; [a7] cargo run --locked --package kranz -- knowledge-refresh; rc=$?; printf 'knowledge-refresh rc=%s\n' "$rc"; [ "$rc" -eq 0 ] || exit 1; for f in docs/knowledge/validation/child-containment.md docs/knowledge/decisions/inviolable-invariants.md; do added=$(git diff "$KRANZ_BASE_SHA" -- "$f" | grep -E '^\+Rechecked [0-9]{4}-[0-9]{2}-[0-9]{2} \(UTC\).*sandbox\.rs'); printf '%s added: %s\n' "$f" "$added"; [ -n "$added" ] || exit 1; done; [a8] changed=$(git diff --name-only "$KRANZ_BASE_SHA" | grep -v '^\.kranz/'); printf 'changed:\n%s\n' "$changed"; outside=$(printf '%s\n' "$changed" | grep -v -E '^(crates/engine/src/sandbox\.rs|CHANGELOG\.md|docs/knowledge/.+)$' | grep -v '^$'); printf 'outside:\n%s\n' "$outside"; [ -n "$changed" ] && [ -z "$outside" ]

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: PASS
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a5] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo clippy --workspace --all-targets -- -D warnings`
  [a6] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo fmt --all --check`
- env-sensitive: PASS
- swallowed-output: PASS


## Milestone 1 — Cache ro-bind ordering is proven and the test passes in the contract environment

### 1.1 Settle the production question: ordering helper, ancestor test under the home mask, explanatory comment

Repository: Rust workspace; all work is in crates/engine/src/sandbox.rs (package kranz-engine). Read docs/knowledge/validation/child-containment.md first. Read AGENTS.md rules 1-5.

BACKGROUND. `bubblewrap_args` (sandbox.rs ~line 2416) builds the bwrap argv. Order: (1) `--bind` rw for every `write_allowlist(inputs)` entry (session_cwd, tmpdir, extra_write); (2) `--ro-bind C C` for each existing cache dir from `cargo_cache_write_deny_paths()` (`<CARGO_HOME>/registry`, `<CARGO_HOME>/git`, raw and absolutized forms, filtered by is_dir); (3) git mount-node `--bind`s and protected git/authority `--ro-bind`s; (4) for each `authority_directory_masks(inputs)` entry, in BTreeSet path order (ancestors first): `--tmpfs M`, `--ro-bind-try E E` for visible entries, `--dir` for nested masks, `--remount-ro M`, then for each private root P in [session_cwd, tmpdir] strictly under M: `--bind P P` (rw), git nodes under P, then `restored_denies`: `--ro-bind D D` for every cache/write-deny path D under P (lines ~2630-2671); (5) validator tmpfs masks. Mask roots include the parent of `global_kranz_dir()` (= HOME when HOME/.kranz is the global dir, so HOME gets a tmpfs mask) and the Cargo home itself (parent of the read-denied `$CARGO_HOME/credentials.toml`). Host-source binds replace nested mounts, so an rw bind of an ancestor of the cache after the cache's last ro bind would make the cache writable.

OPEN QUESTION you must settle BY TEST before changing the existing test: with a writable root under the masked HOME that is an ancestor of an existing cache dir, does the cache stay read-only? The planner's code reading says yes (restored_denies + the Cargo-home mask, which always comes later), but you must prove it.

DO:
1. In the `mod tests` of sandbox.rs add a non-test helper `fn cache_bind_order_violation(args: &[String], cache: &Path) -> Option<String>` (name must NOT start with `cache_ro_bind_`). Semantics: consider the forms {cache, absolutize(cache)}. Scan the argv as (flag, src, dest) triples at positions where args[i] is one of the bind flags. Read-only binds: `--ro-bind`, `--ro-bind-try`. Read-write binds: `--bind`, `--bind-try`, `--dev-bind`, `--dev-bind-try`. Let L = index of the LAST read-only bind whose dest equals either cache form; if none, return Some("no read-only bind of <cache>"). If any read-write bind at index > L has a dest that is the cache or an ancestor of either form (component-wise `Path::starts_with`, not string prefix), return Some(message naming both indices, the offending bind and the full argv). Else None.
2. Add `#[test] fn cache_ro_bind_order_check_rejects_rw_ancestor_after_last_ro_bind()` using synthetic argv vectors: (a) `--ro-bind /x/c/registry /x/c/registry` then `--bind /x /x` -> Some; (b) `--ro-bind R R`, `--bind /x /x`, `--ro-bind-try R R` -> None; (c) `--ro-bind R R` then `--bind /x/c/registry-other ...` and `--bind /x/c/reg ...` (string-prefix but not path ancestors) -> None; (d) no ro bind of R -> Some; (e) `--bind R R` after the last ro bind (self) -> Some; (f) `--dev-bind /x /x` after -> Some.
3. Add a layout builder compiled on ALL platforms (no cfg), reusable by a later Linux live test, e.g. `fn home_mask_cache_ancestor_layout(home: &Path, case: AncestorCase) -> AncestorLayout` with an enum of cases TmpdirAncestor, SessionAncestor, ExtraWriteAncestor, returning the SandboxInputs (build via the existing `inputs(...)` test helper ~line 3058), the writable ancestor W, the Cargo home and the existing cache dirs. Layout under home T: W = T/writable-root; CARGO_HOME = W/cargo with BOTH registry/ and git/ created; mission_dir = T/repo/.kranz/missions/m-cache (create it); the other private roots are separate dirs under T (e.g. T/session, T/scratch). TmpdirAncestor: tmpdir = W. SessionAncestor: session_cwd = W. ExtraWriteAncestor: extra_write = [W]. Also return the environment values the caller must set: HOME=T, TMPDIR=T/tmp (create it), CARGO_HOME=W/cargo.
4. Add `#[test] fn cache_ro_bind_survives_writable_ancestor_under_home_mask()`. First line: `if crate::agent_env::isolated_global_home_test("sandbox::tests::cache_ro_bind_survives_writable_ancestor_under_home_mask") { return; }` (global_kranz_dir() is cached once per process; this re-runs the test in a fresh process so HOME/.kranz resolves to the test HOME; see agent_env.rs ~line 730 and the existing usage at sandbox.rs ~line 5521). Then T = tempfile::tempdir(); engage ONE `crate::agent_env::EnvTestGuard::engage(&[("HOME", ..), ("TMPDIR", ..), ("CARGO_HOME", ..)])` (the guard's mutex is not reentrant: never engage a second guard or call git_ceiling_at_temp_root() while holding one; if git discovery walks into an enclosing repo, add GIT_CEILING_DIRECTORIES=<canonical T> to the same engage call). Because CARGO_HOME differs per case, either run each case with its own guard sequentially or put all three cases' layouts under distinct roots each with its own guard scope. For each case call `bubblewrap_args(&layout.inputs, Path::new("/usr/bin/claude"), &[])`. Assert PRECONDITIONS: argv contains `--tmpfs <absolutize(T)>` (the home mask); for Tmpdir/Session cases a `--bind W W` (absolutized W) appears AFTER the first `--ro-bind <registry> <registry>` (i.e. the layout really rebinds an ancestor after the step-2 cache bind); for ExtraWrite a `--bind W W` exists. Then assert `cache_bind_order_violation(&args, &cache).is_none()` for registry AND git, with the returned message in the panic.
5. Run the new tests on unchanged production code: `cargo test -p kranz-engine --lib sandbox::tests::cache_ro_bind_`. IF THE ANCESTOR TEST FAILS ON UNCHANGED PRODUCTION CODE (a real rw bind of an ancestor follows the cache's last ro bind): STOP. Do not modify bubblewrap_args. Commit the tests marked `#[ignore = "reproduces containment fault; fix pending"]` only for the failing test, and report result fail with the full failing argv and violation message in testEvidence. The orchestrator will spec the fix.
6. If it passes: add a code comment in `bubblewrap_args` at the cache ro-bind block (~lines 2502-2521) and a short cross-reference at the restored_denies block, explaining that the step-2 cache ro-bind is not the last word and why no rw bind of an ancestor can follow the cache's last ro bind: (a) restored_denies re-stacks every cache ro-bind beneath a rebound private root immediately after the rebind; (b) the Cargo home is always an authority mask root (its credentials files are read-denied), masks run ancestor-first, so registry/git are re-exposed last by `--ro-bind-try` under a tmpfs followed by `--remount-ro`; (c) extra_write roots are never rebound rw after a mask. Name `cache_ro_bind_survives_writable_ancestor_under_home_mask` as the proof. Comments only: no behavioural change above `mod tests`.
7. Do NOT modify `cache_write_deny_bwrap_stacks_ro_binds_over_real_cache` in this feature.
8. Run `cargo fmt --all`, then `cargo clippy --workspace --all-targets -- -D warnings`, then `cargo test -p kranz-engine --lib sandbox::tests`, each bare with raw exit codes (never pipe gates). Commit.

CONSTRAINTS: touch only crates/engine/src/sandbox.rs. Use tempfile TempDir guards so nothing is left in TMPDIR (CI fails on temp leftovers). No new dependencies.

Done when:
- cache_ro_bind_order_check_rejects_rw_ancestor_after_last_ro_bind passes and covers: rw ancestor after last ro bind rejected; later --ro-bind-try restores; string-prefix siblings are not ancestors; missing ro bind rejected; self rw bind rejected; --dev-bind rejected
- cache_ro_bind_survives_writable_ancestor_under_home_mask passes in an isolated global-home process for the tmpdir, session_cwd and extraWrite ancestor cases, asserting the home --tmpfs mask and the rw rebind of the ancestor after the first cache --ro-bind as preconditions
- For registry/ and git/ in every case, no read-write bind of the cache or an ancestor follows the cache's last read-only bind
- bubblewrap_args has a comment explaining why the fault is unreachable, and nothing above mod tests changed except comments (or, if the test failed, the worker stopped and reported without modifying production code)
- cargo fmt --all --check, workspace clippy with -D warnings, and cargo test -p kranz-engine --lib sandbox::tests all pass

### 1.2 Fix the original test's ordering assertion and add the contract-home HOME/TMPDIR variant

Repository: Rust workspace; work only in crates/engine/src/sandbox.rs (package kranz-engine), `mod tests`. Read AGENTS.md rules 1-5.

BACKGROUND. `cache_write_deny_bwrap_stacks_ro_binds_over_real_cache` (~line 3694) fails inside a mission's contract environment, where HOME = <mission>/runs/contract-home and TMPDIR is under it, with "the cache ro-bind must stack after the rw binds". Cause: its tempdirs then live under HOME, HOME gets an authority tmpfs mask, and bubblewrap_args rebinds the session/scratch private roots rw after the mask; the test compares the FIRST `--ro-bind` of the registry with the LAST `--bind` of ANY path, which is too literal. Those rebinds are not ancestors of the cache, and the cache is re-exposed read-only later by the Cargo-home mask's `--ro-bind-try`. A previous feature added, in `mod tests`, the helper `cache_bind_order_violation(args: &[String], cache: &Path) -> Option<String>` (None = no read-write bind of the cache or an ancestor follows the cache's last read-only bind, counting --ro-bind and --ro-bind-try as read-only and --bind/--bind-try/--dev-bind/--dev-bind-try as read-write) and a test `cache_ro_bind_survives_writable_ancestor_under_home_mask` proving production keeps the cache read-only, plus a comment in bubblewrap_args explaining why. Read them before starting.

DO:
1. In `cache_write_deny_bwrap_stacks_ro_binds_over_real_cache` keep the name, keep the 'missing stacked ro-bind for the real registry cache' check and the 'absent git/ is not bound' check. Replace the `rposition("--bind")` vs `position(--ro-bind ...)` ordering assertion with `assert!(cache_bind_order_violation(&args, &registry).is_none(), ...)` including the returned message. Update its doc comment and the inline comment to say what matters: no read-write bind of the cache or an ancestor may follow the cache's last read-only bind (with a pointer to the comment in bubblewrap_args).
2. Factor the body into a helper (name must NOT start with `cache_ro_bind_`) that the original test and a new variant share, so both assert the same thing.
3. Add `#[test] fn cache_ro_bind_stacks_over_real_cache_with_contract_home_env()`. First line: `if crate::agent_env::isolated_global_home_test("sandbox::tests::cache_ro_bind_stacks_over_real_cache_with_contract_home_env") { return; }`. Then create T = tempfile::tempdir(), create T/tmp, and in ONE EnvTestGuard::engage call set HOME=T, TMPDIR=T/tmp and CARGO_HOME=<a dir created with tempfile::tempdir_in(T/tmp)> (the guard's mutex is not reentrant: the shared body must not engage a second guard while one is held, so pass CARGO_HOME in from the caller or engage inside the body exactly once). The session, mission and scratch tempdirs must be created with tempfile::tempdir() AFTER TMPDIR is set so they land under T/tmp, mirroring the contract environment. Assert, as a reproduction precondition, that the argv contains `--tmpfs <absolutize(T)>` and that some `--bind` appears AFTER the first `--ro-bind <registry> <registry>` (exactly the shape that made the old assertion fail in m-7acb67), then run the shared assertions.
4. Verify the original test now passes in a contract-like environment by hand too: `HOME=$(mktemp -d) && mkdir -p $HOME/tmp && HOME=$HOME TMPDIR=$HOME/tmp cargo test -p kranz-engine --lib sandbox::tests::cache_write_deny_bwrap_stacks_ro_binds_over_real_cache -- --exact` (or equivalent) and record the output; also confirm `git stash`-free evidence that the OLD assertion would fail there by reasoning from the variant's precondition assertion.
5. Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p kranz-engine --lib sandbox::tests`, each bare, reading raw exit codes. Commit.

CONSTRAINTS: only crates/engine/src/sandbox.rs, only inside `mod tests`. Do not change production code. TempDir guards for everything (CI fails on temp leftovers).

Done when:
- cache_write_deny_bwrap_stacks_ro_binds_over_real_cache passes in an ordinary shell and with HOME set to a temp dir and TMPDIR under it
- Its ordering assertion uses cache_bind_order_violation: no read-write bind of the registry or an ancestor follows the registry's last read-only bind; the explicit ro-bind presence and absent-git checks remain
- cache_ro_bind_stacks_over_real_cache_with_contract_home_env passes, runs in an isolated global-home process with HOME=T and TMPDIR=T/tmp, and asserts the home --tmpfs mask plus a --bind after the first registry --ro-bind as reproduction preconditions
- No production code above mod tests changes in this feature
- cargo fmt --all --check, workspace clippy -D warnings and cargo test -p kranz-engine --lib sandbox::tests pass

### 1.3 Linux live bubblewrap test: a wrapped write into the cache fails under a writable ancestor

Repository: Rust workspace; work only in crates/engine/src/sandbox.rs `mod tests` (package kranz-engine). Read AGENTS.md rules 1-5.

BACKGROUND. Earlier features added in `mod tests`: a platform-independent layout builder for the case 'a writable root W under the masked HOME is an ancestor of the Cargo home W/cargo with existing registry/ and git/' (cases TmpdirAncestor, SessionAncestor, ExtraWriteAncestor; it returns SandboxInputs, W, the cache dirs and the HOME/TMPDIR/CARGO_HOME values to set), and argv-level tests proving no rw bind of an ancestor follows the cache's last ro bind. This feature proves the same thing on a real bubblewrap spawn on Linux.

DO:
1. Add `#[cfg(target_os = "linux")] #[test] fn cache_ro_bind_linux_bwrap_denies_write_under_writable_ancestor()`. Mirror the structure of the existing `sandbox_enforcement_linux_bwrap_tolerates_disappearing_visible_entries` (~line 5521): first `if crate::agent_env::isolated_global_home_test("sandbox::tests::cache_ro_bind_linux_bwrap_denies_write_under_writable_ancestor") { return; }`, then `if !bwrap_can_apply() { return; }` (bwrap_can_apply reports through test_capability, so CI with KRANZ_REQUIRED_CAPABILITIES=bwrap fails instead of skipping). Both calls must appear within the first lines of the body.
2. For at least the TmpdirAncestor and SessionAncestor cases: build the layout under a fresh tempdir T, engage ONE EnvTestGuard with HOME/TMPDIR/CARGO_HOME (non-reentrant mutex: one guard at a time), build `bubblewrap_args(&inputs, Path::new("/bin/sh"), &["-c".into(), script])` and run `std::process::Command::new("bwrap").args(&args).output()` the way existing Linux tests do. Use the existing helpers `probe_script(condition)` and `wrap_probe_failure(context, expected, &output)` (~lines 2720-2810) for three probes, each its own bwrap run: (a) the ancestor is writable: condition `touch <W>/kranz-probe-w` -> expect WrapProbe::Visible (proves the layout really has a writable ancestor, anti-vacuity); (b) the cache is readable: `test -d <registry>` -> Visible; (c) a write into the cache fails: `touch <registry>/kranz-probe-cache 2>/dev/null` -> expect WrapProbe::Hidden; repeat (c) for git/. After the runs, assert on the HOST that `<registry>/kranz-probe-cache` and `<git>/kranz-probe-cache` do not exist. Every failure message must come from wrap_probe_failure so a bubblewrap start-up failure is distinguished from a breach.
3. Keep the Linux-only code thin: put any path/probe-string construction in the existing platform-independent builder or in small un-cfg'd helpers so they are type-checked on macOS. This host is macOS and cannot compile cfg(linux) code; optionally, if `rustup target list --installed` already lists a *-unknown-linux-gnu target, run `cargo check -p kranz-engine --tests --target <that target>`; do not spend more than three turns on cross-checking. Use only items and idioms already used by existing cfg(target_os = "linux") tests in this file, and re-read your test line by line for type errors (String vs &str, Path vs PathBuf, imports).
4. Do not rename or alter earlier tests. Name must start with cache_ro_bind_ so the contract filter counts it (4 tests on Linux, 3 elsewhere).
5. Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p kranz-engine --lib sandbox::tests::cache_ro_bind_` (on macOS expect exactly 3 passed), each bare. Commit.

CONSTRAINTS: only crates/engine/src/sandbox.rs, only `mod tests`. TempDir guards (CI fails on temp leftovers).

Done when:
- cache_ro_bind_linux_bwrap_denies_write_under_writable_ancestor exists with #[cfg(target_os = "linux")], calls isolated_global_home_test and bwrap_can_apply() at the top
- On Linux with bwrap it shows the writable ancestor accepts a write, the cache is readable, and touch into registry/ and git/ fails, with no probe file left on the host
- All probe failures are reported via wrap_probe_failure, distinguishing bubblewrap start-up failure from a breach
- On macOS the cache_ro_bind_ filter runs exactly 3 tests, all passing; fmt and workspace clippy pass

### 1.4 Recheck the knowledge notes that cite sandbox.rs

Repository root contains docs/knowledge/ (an Obsidian-style vault with YAML front matter: title, owner, freshness, last_verified, verified_against). Read CONVENTIONS.md (the human-note rule for agent rechecks) and the top of docs/knowledge/validation/child-containment.md for the paragraph style.

BACKGROUND. This mission changed crates/engine/src/sandbox.rs: a comment in `bubblewrap_args` now explains why a read-write rebind of a writable root that is an ancestor of the operator's Cargo cache cannot leave the cache writable (the restored-deny loop re-stacks the cache ro-binds beneath a rebound private root; the Cargo home is always an authority mask root, so registry/ and git/ are re-exposed only by --ro-bind-try under a tmpfs and --remount-ro after any ancestor rebind), and tests were added/changed in `mod tests` (cache_write_deny_bwrap_stacks_ro_binds_over_real_cache now asserts that no read-write bind of the cache or an ancestor follows its last read-only bind; new cache_ro_bind_* tests, including a Linux live bubblewrap test and a HOME/TMPDIR contract-home variant). Inspect `git diff` of sandbox.rs against the mission base (`git log` to find it, or `git merge-base HEAD main`) to confirm exactly what changed above `mod tests`. If production bind behaviour changed (not just comments), describe that instead and make sure CHANGELOG.md has a Fixed entry.

DO:
1. In docs/knowledge/validation/child-containment.md and docs/knowledge/decisions/inviolable-invariants.md (both list crates/engine/src/sandbox.rs in verified_against): add, directly after the front matter above the existing Rechecked paragraphs, ONE single-line paragraph of the form `Rechecked <date> (UTC) by an agent under the human-note rule in \`CONVENTIONS.md\`, against <what changed> in \`crates/engine/src/sandbox.rs\`: <one or two sentences>. <state whether anything this note says changed>.` The paragraph MUST be a single line (no hard wraps) and MUST contain the text `sandbox.rs`. <date> is `date -u +%F`. Set `last_verified` to the same UTC date. Cite only sandbox.rs in the paragraph; every file named in it must already be in that note's verified_against with no duplicates.
2. Run `cargo run --locked --package kranz -- knowledge-refresh` and repeat until it exits 0. Rechecking a note can make notes that cite it stale (for example docs/knowledge/lessons.md cites inviolable-invariants.md; index.md and gates.md may cite these notes); recheck each flagged note the same way (Rechecked paragraph naming the cited file that drifted, last_verified bumped, verified_against consistent).
3. Do not change any note's substantive content unless the sandbox.rs diff makes a statement in it false; if so, fix the statement and say so in the Rechecked paragraph.
4. Commit. Touch only files under docs/knowledge/ (and CHANGELOG.md only in the production-behaviour-changed case).

Done when:
- child-containment.md and inviolable-invariants.md each gain a single-line 'Rechecked YYYY-MM-DD (UTC)' paragraph naming sandbox.rs, with last_verified set to that UTC date
- Every file named in each new Rechecked paragraph is in that note's verified_against, without duplicates
- cargo run --locked --package kranz -- knowledge-refresh exits 0
- Only files under docs/knowledge/ changed in this feature
