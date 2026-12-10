# Mission plan — m-7acb67

**Goal:** Make the bubblewrap tests in crates/engine/src/sandbox.rs fail with a readable message. Starting with sandbox_enforcement_linux_bwrap_hides_the_user_runtime_sockets, a failure must say whether the probed path was visible inside the wrap or bubblewrap itself failed to start, and must print bubblewrap's exit status, stdout and stderr. Failures stay hard failures, with no retry and no skip.

Branch `kranz/mission-m-7acb67` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Write paths** (1; glob patterns the mission may change):
- `crates/engine/src/sandbox.rs`

## Cost estimate

Estimated **$2.73 – $16.26** (expected ~$7.27). Rough estimate — live usage is authoritative; based on 72 completed mission(s).

Context-fit check (corpus p90 over 86 plan(s): 5511 chars / 25 files):
- **f-1-1** (Shared probe helper and readable socket-mask test) — spec is 8182 chars (corpus p90: 5511)

## Considered alternatives

**Chosen approach:** Put marker classification and message formatting in pure #[cfg(unix)] helpers, unit-tested on synthetic and real child outputs that run on this macOS host. The Linux-only code then only calls those helpers, so most of the logic is gated locally without passing vacuously. Only the real bwrap runs remain Linux-only, checked by agent-judgement and by the human's Linux CI run on the PR.

Rejected shapes:
- **Contract commands that run the Linux-only bwrap tests by filter.** — On this macOS host the tests compile out, so the filter matches 0 tests and the anti-vacuity gate can never pass.
- **Cross-compiling or `cargo check --target x86_64-unknown-linux-gnu` to type-check the Linux code in the contract.** — ring and aws-lc-sys need a cross C toolchain that is not available here, so the gate would fail for reasons unrelated to the change.
- **Fixing only the socket test and leaving the deny-expecting neighbours alone.** — The neighbours that expect a denial would still pass silently when bubblewrap fails to start, which is the same blind spot in its worse form.

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** The workspace is rustfmt-clean.
  `cargo fmt --all -- --check`
- **[a2]** The new platform-neutral probe tests run and pass on this host, and the filter matches at least 5 of them. Each name begins with bwrap_probe_ inside sandbox::tests. Together they cover the hidden marker, the visible marker, no marker (start-up failure, message includes stderr and says start-up failed), both markers, expected marker with a nonzero exit, and a real child process run through the shared run helper.
  `out=$(cargo test --workspace --locked sandbox::tests::bwrap_probe_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([5-9]|[1-9][0-9]+) passed'`
- **[a3]** Anti-vacuity: no test name containing bwrap_probe_ exists at the base commit, so the a2 filter matches only tests this mission adds. The working tree defines at least one fn bwrap_probe_ in sandbox.rs.
  `test -z "$(git grep -n 'bwrap_probe_' "$KRANZ_BASE_SHA" -- crates)" && git grep -q 'fn bwrap_probe_' -- crates/engine/src/sandbox.rs`
- **[a4]** Test-only change: everything in crates/engine/src/sandbox.rs up to and including the `mod tests {` line is byte-identical to the base commit, so bubblewrap_args and all production code are unchanged.
  `f="${TMPDIR:-/tmp}/kranz-m-7acb67-sandbox-base.rs"; git show "$KRANZ_BASE_SHA:crates/engine/src/sandbox.rs" > "$f" && sed -n '1,/^mod tests {$/p' "$f" > "$f.prefix" && [ "$(wc -l < "$f.prefix")" -gt 2000 ] && sed -n '1,/^mod tests {$/p' crates/engine/src/sandbox.rs | cmp - "$f.prefix"`
- **[a5]** Outside mission-record files under .kranz/, the only file changed relative to the base commit is crates/engine/src/sandbox.rs, and it is changed.
  `changed=$(git diff --name-only "$KRANZ_BASE_SHA" -- . ':(exclude).kranz'); [ -n "$changed" ] && [ -z "$(printf '%s\n' "$changed" | grep -vxF 'crates/engine/src/sandbox.rs')" ]`
- **[a6]** Every test in the sandbox::tests module passes on this host, so the edited test module still compiles and the neighbouring tests do not regress.
  `out=$(cargo test --workspace --locked sandbox::tests:: 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a7]** Workspace clippy with all targets is clean at -D warnings.
  `cargo clippy --workspace --all-targets --locked -- -D warnings`
- **[a8]** Judged against the full mission diff, sandbox_enforcement_linux_bwrap_hides_the_user_runtime_sockets meets all of the following:
- Its wrapped /bin/sh command prints KRANZ_PROBE_VISIBLE when the socket exists inside the wrap and KRANZ_PROBE_HIDDEN when it does not, each on its own line.
- On both the Fs and FsNet tiers it asserts through the shared probe helper that the outcome is hidden.
- On failure the panic message names the tier, says either that the host socket was visible inside the wrap or that bubblewrap start-up failed, and includes bubblewrap's exit status, stdout and stderr.
- A Linux-only test named bwrap_probe_linux_* runs a deliberately broken invocation through the same run and verdict helpers: the real bubblewrap_args output with an option bwrap rejects prepended.
- That broken-invocation test asserts the message contains 'bubblewrap start-up failed' and bwrap's non-empty stderr, and does not contain 'visible inside the wrap'.
- The Linux-only code uses only items that exist with the signatures it calls. *(agent judgement)*
- **[a9]** Judged against the full mission diff, the neighbouring Linux bwrap tests no longer decide pass or fail on exit status alone, and each still asserts the same security property as before. The tests are sandbox_enforcement_linux_bwrap_allows_inside_denies_outside, sandbox_enforcement_linux_bwrap_masks_authority_material and validator_containment_linux_bwrap_denies_real_checkout_and_keeps_snapshot. In each of them:
- Every bwrap run that used to be judged only by `status.success()` or `!status.success()` now goes through the shared probe helper.
- A run that expects a denial passes only when the HIDDEN marker is printed, so a bubblewrap start-up failure fails the test and is not counted as a denial.
- Existing content assertions (secret not in stdout, file not created, public content readable) are kept.

sandbox_enforcement_linux_bwrap_tolerates_disappearing_visible_entries and sandbox_bwrap_rebinding_keeps_git_and_authority_protected are unchanged. *(agent judgement)*
- **[a10]** Judged against the full mission diff, no retry loop or rerun of a bwrap invocation was added. A bubblewrap start-up failure is never turned into a skip or an early return, and bwrap_can_apply is unchanged. *(agent judgement)*
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a1] cargo fmt --all -- --check; [a4] f="${TMPDIR:-/tmp}/kranz-m-7acb67-sandbox-base.rs"; git show "$KRANZ_BASE_SHA:crates/engine/src/sandbox.rs" > "$f" && sed -n '1,/^mod tests {$/p' "$f" > "$f.prefix" && [ "$(wc -l < "$f.prefix")" -gt 2000 ] && sed -n '1,/^mod tests {$/p' crates/engine/src/sandbox.rs | cmp - "$f.prefix"; [a7] cargo clippy --workspace --all-targets --locked -- -D warnings
base-expected-to-fail (benign): [a2] out=$(cargo test --workspace --locked sandbox::tests::bwrap_probe_ 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. ([5-9]|[1-9][0-9]+) passed'; [a3] test -z "$(git grep -n 'bwrap_probe_' "$KRANZ_BASE_SHA" -- crates)" && git grep -q 'fn bwrap_probe_' -- crates/engine/src/sandbox.rs; [a5] changed=$(git diff --name-only "$KRANZ_BASE_SHA" -- . ':(exclude).kranz'); [ -n "$changed" ] && [ -z "$(printf '%s\n' "$changed" | grep -vxF 'crates/engine/src/sandbox.rs')" ]; [a6] out=$(cargo test --workspace --locked sandbox::tests:: 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: PASS
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a1] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo fmt --all -- --check`
  [a4] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `f="${TMPDIR:-/tmp}/kranz-m-7acb67-sandbox-base.rs"; git show "$KRANZ_BASE_SHA:crates/engine/src/sandbox.rs" > "$f" && sed -n '1,/^mod tests {$/p' "$f" > "$f.prefix" && [ "$(wc -l < "$f.prefix")" -gt 2000 ] && sed -n '1,/^mod tests {$/p' crates/engine/src/sandbox.rs | cmp - "$f.prefix"`
  [a7] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `cargo clippy --workspace --all-targets --locked -- -D warnings`
- env-sensitive: PASS
- swallowed-output: FAIL
  [a5] captures `$changed` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `changed=$(git diff --name-only "$KRANZ_BASE_SHA" -- . ':(exclude).kranz'); [ -n "$changed" ] && [ -z "$(printf '%s\n' "$changed" | grep -vxF 'crates/engine/src/sandbox.rs')" ]`


## Milestone 1 — bwrap tests tell a sandbox breach from a bubblewrap start-up failure

### 1.1 Shared probe helper and readable socket-mask test

Repository: Rust workspace. Edit ONLY crates/engine/src/sandbox.rs, and ONLY inside its `#[cfg(test)] mod tests { ... }` block, which starts at about line 2711. Everything above the `mod tests {` line must stay byte-identical: production code, `bubblewrap_args` and `current_uid` must not change. Do not touch any other file. This is a test-only change.

PROBLEM
The test `sandbox_enforcement_linux_bwrap_hides_the_user_runtime_sockets` (about line 5194, `#[cfg(target_os = "linux")]`) does the following:
- Binds a unix socket under /run/user/<uid>.
- For enforce in [Fs, FsNet] it runs `bwrap <bubblewrap_args(.., /bin/sh, [-c, "test ! -e <socket>"])>` with `.status()`.
- It asserts only `status.success()` with the message "{enforce:?}: the host socket must not be visible inside the wrap".

A visible socket and a bubblewrap that failed to set up its namespaces both give a nonzero status. The failure has been seen twice on Linux CI and passed on rerun, with no stdout or stderr captured, so nobody could tell which case it was. A real failure means a sandboxed session can reach the user's runtime sockets, so it MUST stay a hard failure: no retry, no skip, no early return on start-up failure.

WHAT TO BUILD
All of this goes inside `mod tests`. Gate the helpers and their unit tests with `#[cfg(unix)]`, NOT linux, so they compile and run on macOS too.

1. Two marker constants: `const PROBE_VISIBLE: &str = "KRANZ_PROBE_VISIBLE";` and `const PROBE_HIDDEN: &str = "KRANZ_PROBE_HIDDEN";`.

2. `fn probe_script(condition: &str) -> String`. It returns the sh script `if <condition>; then printf '\n%s\n' KRANZ_PROBE_VISIBLE; else printf '\n%s\n' KRANZ_PROBE_HIDDEN; fi`. The leading newline matters: when the condition is something like `cat file`, its output may lack a trailing newline, and the marker must still sit on its own line. Callers pass paths as positional args, so the condition uses "$1", and they run it as `/bin/sh -c <script> kranz-probe <path...>`.

3. `#[derive(Debug, Clone, Copy, PartialEq, Eq)] enum WrapProbe { Visible, Hidden }`. Classify stdout by exact whole-line match after trimming each line:
- exactly one of the two markers present → that variant;
- neither marker, or both markers → start-up failure.

4. `fn describe_wrap_output(output: &std::process::Output) -> String`. It renders `exit status: {status}`, then stdout and stderr as UTF-8 lossy text, each under a clear label (`stdout:` / `stderr:`), verbatim.

5. `fn wrap_probe_failure(context: &str, expected: WrapProbe, output: &std::process::Output) -> Option<String>`. It returns None only when stdout carries exactly the expected marker AND `output.status.success()`. Otherwise it returns Some(message), and every message ends with `describe_wrap_output(output)`:
- Neither or both markers: `{context}: bubblewrap start-up failed (the wrapped command printed no single probe marker); this is not a verdict on the mask` followed by a newline and the description. This message must NOT contain the phrase 'visible inside the wrap'.
- Visible marker when Hidden was expected: `{context}: was visible inside the wrap`, then the description.
- Hidden marker when Visible was expected: `{context}: was hidden inside the wrap`, then the description.
- Expected marker but non-success status: `{context}: probe printed the expected marker but bubblewrap exited unsuccessfully`, then the description.

6. `fn run_wrap_probe(program: &str, args: &[String]) -> std::process::Output`. It runs `std::process::Command::new(program).args(args).output()` and panics with `failed to spawn {program}: {e}` on spawn error. It never retries.

7. `fn assert_wrap_probe(context: &str, expected: WrapProbe, output: &std::process::Output)`. If `wrap_probe_failure` returns Some(m), it calls `panic!("{m}")`.

PLATFORM-NEUTRAL UNIT TESTS
Use `#[cfg(unix)] #[test]`. Every name MUST start with `bwrap_probe_`; nothing else in the repo uses that prefix, and the contract filters on `sandbox::tests::bwrap_probe_`. Build synthetic outputs with `std::process::Output { status: std::os::unix::process::ExitStatusExt::from_raw(raw), stdout, stderr }`. A raw wait status of 0 is exit 0, and exit code N is raw N<<8. Add at least these six tests:
- (a) `bwrap_probe_hidden_marker_with_success_passes`: wrap_probe_failure returns None for expected Hidden.
- (b) `bwrap_probe_visible_marker_reports_visible_with_full_output`: stdout has the visible marker and stderr is 'some-stderr'. With expected Hidden the message contains the context, 'was visible inside the wrap', 'exit status', the stdout text and 'some-stderr', and does NOT contain 'start-up failed'.
- (c) `bwrap_probe_no_marker_reports_startup_failure_with_stderr`: stdout is empty, stderr is 'bwrap: Unknown option --kranz-no-such-option' and exit code is 1. The message contains 'bubblewrap start-up failed' and that stderr, and does NOT contain 'visible inside the wrap'.
- (d) `bwrap_probe_both_markers_reports_startup_failure`.
- (e) `bwrap_probe_expected_marker_with_failed_status_fails`: returns Some and mentions 'exited unsuccessfully'.
- (f) `bwrap_probe_run_helper_captures_real_child_stderr`: run_wrap_probe("/bin/sh", ["-c", "echo boom-stderr >&2; exit 3"]) then wrap_probe_failure(.., Hidden, ..) → the message contains 'bubblewrap start-up failed', 'boom-stderr' and the exit status. A second assertion runs `/bin/sh -c probe_script("test -e \"$1\"") kranz-probe <a tempfile path that exists>` and asserts the outcome is Visible, i.e. wrap_probe_failure(.., Visible, ..) is None.

LINUX-ONLY CHANGES
Keep these thin, because they cannot be compiled on the macOS dev host.

- Rewrite the body of `sandbox_enforcement_linux_bwrap_hides_the_user_runtime_sockets`. Keep its skip guards (bwrap_can_apply, current_uid, the bind-failure SKIP) and the existing `--tmpfs <runtime>` argv assertion. Pass `&["-c".into(), probe_script("test -e \"$1\""), "kranz-probe".into(), socket.display().to_string()]` to bubblewrap_args. Then run `let output = run_wrap_probe("bwrap", &args);` and `assert_wrap_probe(&format!("{enforce:?}: the host socket {}", socket.display()), WrapProbe::Hidden, &output);`. Keep the trailing `socket.exists()` assertion and the cleanup.

- Add `#[cfg(target_os = "linux")] #[test] fn bwrap_probe_linux_broken_invocation_reports_startup_failure()`. It returns early only if `!bwrap_can_apply()`. It builds real args via `bubblewrap_args(&inputs(..tempdirs..), Path::new("/bin/sh"), &["-c".into(), probe_script("test -e \"$1\""), "kranz-probe".into(), "/".into()])`, then inserts `--kranz-no-such-option` at index 0 of the returned Vec. Do NOT change bubblewrap_args. It runs that through `run_wrap_probe("bwrap", &args)` and calls `wrap_probe_failure("broken invocation", WrapProbe::Hidden, &output)`. Assert that the result is Some(m), that the stderr is non-empty and contained in m, that m contains 'bubblewrap start-up failed', and that m does not contain 'visible inside the wrap'.

COMPILE-CHECKING THE LINUX CODE ON macOS
You cannot run bwrap here, but you can type-check:
1. Temporarily change the two edited tests' `#[cfg(target_os = "linux")]` to `#[cfg(unix)]`. Also change bwrap_can_apply's `#[cfg(target_os = "linux")]` (about line 2782) to `#[cfg(unix)]`. bwrap_can_apply returns false on macOS, so the tests would skip.
2. Run `cargo test --workspace --locked --no-run`.
3. REVERT every one of those cfg changes before committing, and confirm with `git diff` that bwrap_can_apply is unchanged.

Report this in testEvidence.

CONSTRAINTS
- No retry loops.
- No turning a start-up failure into a skip.
- Do not modify bwrap_can_apply.
- Match the surrounding code style: short doc comments on helpers explaining why the markers exist.
- Run `cargo fmt --all` before committing.
- Do NOT convert the other neighbouring bwrap tests; a separate feature does that.

Check these before finishing, reading raw exit codes and never piping a gate:
- `cargo test --workspace --locked sandbox::tests::bwrap_probe_` must show ≥6 passed.
- `cargo test --workspace --locked sandbox::tests::` must pass.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` must be clean.
- `cargo fmt --all -- --check` must be clean.

Done when:
- The cfg(unix) tests sandbox::tests::bwrap_probe_* (at least 6) pass on macOS via `cargo test --workspace --locked sandbox::tests::bwrap_probe_`.
- When no probe marker is printed, the message contains 'bubblewrap start-up failed' and the child's stderr, and does not contain 'visible inside the wrap'.
- When the visible marker is printed but hidden was expected, the message contains 'was visible inside the wrap', 'exit status', stdout and stderr.
- The socket test uses probe_script, run_wrap_probe and assert_wrap_probe with WrapProbe::Hidden on both tiers, and its context string names the tier.
- bwrap_probe_linux_broken_invocation_reports_startup_failure exists, is gated to Linux and prepends a rejected option to the real bubblewrap_args output.
- Production code above `mod tests {` and bwrap_can_apply are byte-identical to base, and the Linux code was type-checked with a temporary cfg widening that was then reverted.

### 1.2 Apply the probe treatment to neighbouring exit-status-only bwrap tests

Repository: Rust workspace. Edit ONLY the `#[cfg(test)] mod tests { ... }` block of crates/engine/src/sandbox.rs. Everything above the `mod tests {` line, including bubblewrap_args, must stay byte-identical. This is a test-only change.

EXISTING HELPERS (added by the previous feature; read them first and use them unchanged), all inside mod tests and gated `#[cfg(unix)]`:
- `probe_script(condition: &str) -> String`. It produces a sh script that prints the marker KRANZ_PROBE_VISIBLE on its own line if the condition succeeds, else KRANZ_PROBE_HIDDEN. The condition refers to paths as "$1", "$2" and so on. Run it as `/bin/sh -c <script> kranz-probe <paths...>`.
- `enum WrapProbe { Visible, Hidden }`.
- `run_wrap_probe(program, &args) -> Output`.
- `wrap_probe_failure(context, expected, &output) -> Option<String>`.
- `assert_wrap_probe(context, expected, &output)`. It panics with a message that says either '<context>: was visible inside the wrap', '<context>: was hidden inside the wrap', or 'bubblewrap start-up failed', plus the exit status, stdout and stderr.

PROBLEM
Several Linux bwrap tests decide pass or fail on the exit status alone. Where the test expects a DENIAL (`!status.success()`), a bubblewrap that never started also exits nonzero, so the test passes silently as if the denial had worked. Where it expects success, a start-up failure gives a message with no stderr.

CONVERT these, keeping each test's security property and its existing content assertions:

1. `sandbox_enforcement_linux_bwrap_allows_inside_denies_outside` (about line 5136):
- Inside write: use `/bin/sh` with probe_script(`printf hi > "$1"`) and the inside file as $1. Run through run_wrap_probe("bwrap", ..) and assert_wrap_probe(.., WrapProbe::Visible, ..). Keep `inside_file.exists()`.
- Outside write: same probe shape with the outside file, asserting WrapProbe::Hidden. Keep `!outside_file.exists()`.

2. `sandbox_enforcement_linux_bwrap_masks_authority_material` (about line 5429). Convert each run whose verdict is `!status.success()` to a probe expecting Hidden:
- serve_token read (`cat "$1"`);
- the late serve.read.token read. Keep the order: compute args, then write the late file, then run;
- the /proc/<pid>/root host_view read;
- the loop over ("/bin/cat", config_target) and ("/bin/rm", alias), using `cat "$1"` and `rm "$1"` respectively.
Keep every `!stdout.contains("secret")` / `"late-secret"` assertion and the `alias.is_symlink()` assertion.

The control read of public.txt currently asserts `stdout == "public"`. Change it to a probe expecting Visible and assert that stdout contains 'public'. Exact equality would now fail because of the marker line.

3. `validator_containment_linux_bwrap_denies_real_checkout_and_keeps_snapshot` (about line 6447). Change its `run` closure so it takes a sh condition plus paths, or wraps the command string in probe_script, and returns the Output. Then:
- The shadowed src/secret.rs read (`!status.success()`) expects Hidden.
- The three must-be-denied writes in the for-loop expect Hidden, with the command in the context.
- The git HEAD read, the `echo built > snapshot/target-out` write and the `git log` read in the snapshot expect Visible.
- Content-only checks stay content checks: the masked tracked.rs content absent, the authority content absent, and the snapshot tracked.rs content present (use contains, because a marker line is appended).

DO NOT TOUCH:
- `sandbox_enforcement_linux_bwrap_tolerates_disappearing_visible_entries`
- `sandbox_bwrap_rebinding_keeps_git_and_authority_protected`
- `sandbox_enforcement_linux_bwrap_hides_the_user_runtime_sockets`
- `bwrap_can_apply`
- the bwrap_probe_* tests

No retry loops. Never turn a start-up failure into a skip or an early return.

COMPILE-CHECKING ON macOS (this host has no bwrap, and these tests are `#[cfg(target_os = "linux")]`):
1. Temporarily widen the three edited tests' cfg and bwrap_can_apply's cfg (about line 2782) to `#[cfg(unix)]`.
2. Run `cargo test --workspace --locked --no-run`. bwrap_can_apply returns false on macOS, so nothing executes bwrap.
3. REVERT every cfg change and confirm with git diff that bwrap_can_apply and the cfg attributes match base.

Report this in testEvidence.

Before finishing, run these and read raw exit codes:
- `cargo fmt --all`
- `cargo test --workspace --locked sandbox::tests::` must pass.
- `cargo test --workspace --locked sandbox::tests::bwrap_probe_` must show ≥6 passed.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` must be clean.

Done when:
- In the three named tests, every bwrap run formerly judged only by status.success()/!status.success() goes through run_wrap_probe plus assert_wrap_probe, with the expected WrapProbe matching the original intent (denial → Hidden, success → Visible).
- Content assertions are preserved: secret and late-secret are absent from stdout, the outside file is not created, the alias is still a symlink, public content is readable, and the snapshot content is readable.
- tolerates_disappearing_visible_entries, rebinding_keeps_git_and_authority_protected, the socket test and bwrap_can_apply are unchanged by this feature.
- The edited Linux-only tests type-check, shown by a temporary cfg widening and `cargo test --workspace --locked --no-run` that was then reverted, and `cargo test --workspace --locked sandbox::tests::` passes.
