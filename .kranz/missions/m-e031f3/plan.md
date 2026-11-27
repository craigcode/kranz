# Mission plan — m-e031f3

**Goal:** Close the six 2026-11-10 review items for `kranz serve`, all confirmed against current code. Requests sent before authentication, including tokenless PUT/PATCH/DELETE and unsigned webhook POSTs, get no filesystem paths back. Serve tokens come from a file or the environment, never argv, and are printed only once, and only when the operator asks with a flag. The signal-consent actor is assigned by the server. Two simultaneous draft requests for one ticket start exactly one draft. The ticket and webhook handlers run their blocking file and git work on the blocking pool.

Branch `kranz/mission-m-e031f3` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Commands** (5; each is a prefix, so `x` also allows `x <anything>`):
- `git diff $KRANZ_BASE_SHA -- crates/server/src crates/server/tests crates/cli/src crates/cli/tests`
- `git diff $KRANZ_BASE_SHA -- README.md docs apps/dashboard/README.md apps/even-g2/README.md CHANGELOG.md`
- `git diff --stat $KRANZ_BASE_SHA`
- `cargo test -p kranz-server`
- `cargo test -p kranz`

**Write paths** (13; glob patterns the mission may change):
- `crates/server/src/**`
- `crates/server/tests/**`
- `crates/cli/src/cli.rs`
- `crates/cli/src/commands.rs`
- `crates/cli/tests/**`
- `README.md`
- `CHANGELOG.md`
- `docs/protocol.md`
- `docs/deploy.md`
- `docs/handoff.md`
- `docs/even-g2-acceptance.md`
- `apps/dashboard/README.md`
- `apps/even-g2/README.md`

## Cost estimate

Estimated **$6.05 – $39.87** (expected ~$18.36). Rough estimate — live usage is authoritative; based on 60 completed mission(s).

Context-fit check (corpus p90 over 71 plan(s): 5094 chars / 25 files):
- **f-1-1** (Token gate covers every non-read method; unavailable-repository reasons carry no path) — spec points at 26 files (corpus p90: 25)
- **f-1-2** (Webhook routes never echo config errors, and do their config and git work on the blocking pool) — spec points at 28 files (corpus p90: 25)
- **f-1-3** (Serve tokens come from a file or the environment, and are printed only with --show-tokens) — spec is 5153 chars (corpus p90: 5094); spec points at 33 files (corpus p90: 25)
- **f-2-1** (Server-assigned consent actor and a single-start draft claim) — spec is 6369 chars (corpus p90: 5094); spec points at 29 files (corpus p90: 25)

## Considered alternatives

**Chosen approach:** Five features, one per confirmed defect cluster, in two milestones. Milestone 1 covers what leaves the server before authentication: gate and 503 reasons, webhook config errors with their blocking work, and CLI token handling. Milestone 2 covers the ticket draft path: actor and single-start claim, then moving ticket handlers to the blocking pool, which is sequenced after the claim because both restructure draft_async. Every fix gets a deterministic prefixed test filter, and blocking work is proven with a FIFO stall on a current_thread runtime, so each assertion fails on the base code and needs no timing races.

Rejected shapes:
- **Move every one of the ~25 handlers that block inline (all rest.rs and host.rs mutation routes) to the blocking pool in this mission.** — Far larger than the ticket's 'named handlers'. It would blow the turn and budget envelope, and it touches merge, control and grant paths unrelated to this hardening. It is recorded as a follow-up instead.
- **Strip paths from engine EngineError::Config messages at the source instead of at the webhook boundary.** — Operators rely on those path-bearing messages in authenticated CLI and serve contexts, so the change would ripple through engine tests. A boundary fix in hooks.rs closes the pre-authentication leak with no collateral change.
- **Keep --token/--read-token as working but deprecated flags with a warning.** — The value would still be readable in argv by other local processes, which is the defect itself. Refusing them with a pointer to --token-file and the env vars is the only option that actually closes the exposure.

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** With `kranz serve`'s token gate (read auth on), a tokenless PUT, PATCH or DELETE gets 401 when sent to an unavailable repository's scoped routes (/api/repos/<id> and /api/repos/<id>/<path>) or to the unscoped /api alias of an unavailable defaultRepo. The 401 body contains no filesystem path. An authenticated GET to an unavailable repository returns 503 whose detail names the failure category without the repository root path.
  `out=$(cargo test -p kranz-server --test security_patch_test preauth_repo_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 60; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a2]** An unsigned POST to /api/hooks/github or /api/hooks/sentry gets a non-2xx response when the repository's project .kranz/config.json is malformed or sets a global-only key. The response body contains neither the repository root path, nor the home directory, nor '.kranz', nor 'config.json'.
  `out=$(cargo test -p kranz-server --test hooks_test preauth_hook_config_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 60; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a3]** On a single-threaded tokio runtime, while the GitHub or Sentry webhook handler is stalled reading its configuration file, other tasks on the same runtime keep making progress, so the handler's config and git work runs on the blocking pool.
  `out=$(cargo test -p kranz-server blocking_pool_hook_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 60; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a4]** `kranz serve` and `kranz release` refuse a token passed as a command-line value (`--token <v>` and `--read-token <v>`): they exit non-zero before binding, and stderr names --token-file and the environment variable without echoing the value. Tokens supplied through --token-file or --read-token-file, or through KRANZ_TOKEN or KRANZ_READ_TOKEN, authenticate against the live server. By default serve's stdout contains neither token value. With --show-tokens each token value appears on stdout exactly once.
  `out=$(cargo test -p kranz serve_secret_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 60; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a5]** When POST /api/tickets/<slug>/draft consents a signal proposal, the server records the consenting actor as 'serve:mutation-capability', and GET /api/signals reports it as consentedBy. A request body that supplies an 'actor' field is refused with 422 and records nothing.
  `out=$(cargo test -p kranz-server --test tickets_rest consent_actor_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 60; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a6]** When a second draft request for a ticket arrives while the first is still between its state check and its Drafting write, the second gets 409. Exactly one mission is created and only one draft is started. The losing request appends no Consented or Linked signal-ledger record.
  `out=$(cargo test -p kranz-server draft_once_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 60; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a7]** On a single-threaded tokio runtime, while POST /api/tickets/<slug>/draft, POST /api/tickets/<slug>/approve or POST /api/tickets is stalled in its file work, other tasks on the same runtime keep making progress, so those handlers' file and git work runs on the blocking pool.
  `out=$(cargo test -p kranz-server blocking_pool_ticket_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 60; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`
- **[a8]** Contract files change additively only: no line is removed from crates/engine/src/events.rs or crates/engine/src/types.rs relative to the mission base.
  `d=$(git diff $KRANZ_BASE_SHA -- crates/engine/src/events.rs crates/engine/src/types.rs) && ! printf '%s\n' "$d" | grep -qE '^-[^-]'`
- **[a9]** The whole Rust workspace test suite passes.
  `cargo test --workspace`
- **[a10]** The workspace is clippy-clean with warnings denied.
  `cargo clippy --workspace --all-targets -- -D warnings`
- **[a11]** The workspace is rustfmt-clean.
  `cargo fmt --all --check`
- **[a12]** The operator docs (README.md, docs/protocol.md, docs/deploy.md, apps/dashboard/README.md, apps/even-g2/README.md, docs/even-g2-acceptance.md, docs/handoff.md) describe how serve tokens are supplied now: --token-file / --read-token-file or KRANZ_TOKEN / KRANZ_READ_TOKEN. They say tokens are written to 0600 files whose paths serve prints, and that --show-tokens prints them once. No passage still tells the operator to copy a token printed at startup by default, or to pass a token value on the command line. docs/protocol.md states that every method other than GET/HEAD needs the mutation token, and that the webhook routes do not echo configuration errors. CHANGELOG.md has an entry for each of the six fixes. *(agent judgement)*
- **[a13]** Each of the six fixes comes with at least one new test that would fail against the mission base. The tests are deterministic and bounded: no sleep-and-hope races, and no test that can hang. No change alters behaviour outside the six items: GET/HEAD read-auth rules, CORS preflight handling, signature verification order after config load, and the dashboard/Tauri token flow all stay as they were. *(agent judgement)*
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a8] d=$(git diff $KRANZ_BASE_SHA -- crates/engine/src/events.rs crates/engine/src/types.rs) && ! printf '%s\n' "$d" | grep -qE '^-[^-]'
base-expected-to-fail (benign): [a1] out=$(cargo test -p kranz-server --test security_patch_test preauth_repo_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 60; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a2] out=$(cargo test -p kranz-server --test hooks_test preauth_hook_config_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 60; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a3] out=$(cargo test -p kranz-server blocking_pool_hook_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 60; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a4] out=$(cargo test -p kranz serve_secret_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 60; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a5] out=$(cargo test -p kranz-server --test tickets_rest consent_actor_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 60; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a6] out=$(cargo test -p kranz-server draft_once_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 60; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a7] out=$(cargo test -p kranz-server blocking_pool_ticket_ 2>&1); rc=$?; printf '%s\n' "$out" | tail -n 60; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'; [a9] cargo test --workspace
not linted (never run on the base): [a10] cargo clippy --workspace --all-targets -- -D warnings; [a11] cargo fmt --all --check

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: PASS
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a8] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `d=$(git diff $KRANZ_BASE_SHA -- crates/engine/src/events.rs crates/engine/src/types.rs) && ! printf '%s\n' "$d" | grep -qE '^-[^-]'`
- env-sensitive: PASS


## Milestone 1 — Nothing leaves kranz serve before authentication, and tokens stay off argv and stdout

### 1.1 Token gate covers every non-read method; unavailable-repository reasons carry no path

You are working in the kranz Rust workspace (crate `kranz-server` at crates/server). Read AGENTS.md first.

CONFIRMED DEFECT (2026-11-10 review, verified at HEAD 4b5cb043):
- `require_mutation_token` in crates/server/src/lib.rs (~lines 1040-1092) computes `needs_auth = !is_health && (request.method() == Method::POST || ((gate.require_read_token || human_review) && is_read))`. PUT, PATCH, DELETE, OPTIONS and every other method therefore never need a token.
- An unavailable (unmountable) repository is served by `any(handler)` routes: `/api/repos/{id}` and `/api/repos/{id}/{*path}` (lib.rs ~372-381), plus `/api` and `/api/{*path}` when an unavailable repo is the defaultRepo (lib.rs ~409, 418-421).
- The handler `repo_unavailable_handler` (lib.rs ~522-540) answers 503 `{"error":"repository unavailable","repoId":..,"detail":reason}`.
- `reason` comes from `repository_unavailable_reason` in crates/server/src/multi.rs (~575-599). Every branch embeds `root.display()`, and the last one also embeds the GitRepo::open error.
- Result: under real `kranz serve`, where read auth is always on, a tokenless `PUT /api/repos/<id>` returns 503 with the absolute repository root.

REQUIRED BEHAVIOUR:
1. In `require_mutation_token`, every request whose method is neither GET nor HEAD needs the mutation token in the `x-kranz-token` header, exactly as POST does today. The read token and `?token=` are never accepted for these methods. `/api/health` stays exempt. GET/HEAD rules are unchanged.
   - CORS preflights are answered by the outer cors layer, which wraps the gate (layer order at lib.rs ~448-461). Keep it that way, and make sure every existing CORS test still passes: grep -rn cors crates/server.
2. `repository_unavailable_reason` returns path-free category strings and drops the embedded git error text:
   - 'repository root does not exist'
   - 'repository root is not a directory'
   - 'repository root is not a Git worktree'
   - 'repository root is not a usable Git worktree'
   If you want the full detail kept for the operator, write it to stderr at startup with eprintln! where the reason is computed (multi.rs ~363).
   The catalog's `RepoSummary.root` field is intentional and stays.
   Keep the existing tests passing (`unavailable_repo_routes_return_503_with_reason`, `unavailable_default_repo_reports_503_on_the_unscoped_alias` in lib.rs, and multi.rs tests such as `fake_dot_git_directory_is_unavailable`). Adjust only assertions that required the path to be present.

TESTS (write them first, and see them fail on the unmodified code). Add them to crates/server/tests/security_patch_test.rs, each named with the prefix `preauth_repo_`:
- Build the host as `MultiRepoHost::from_config(HostConfig { repos: vec![<RepoConfig for a tempdir child that does not exist>], .. })`. Copy the RepoConfig/HostConfig construction from the lib.rs unit tests around lines 1481-1510, using only public API.
- Build the router with `kranz_server::router_with_multi_repo_host_and_addr(multi, None, MutationAuthority::new(..), None, true, true)`, where the last argument means read auth is on. Drive it with tower::ServiceExt::oneshot and a host header of 127.0.0.1:4560.
- (a) Tokenless PUT, PATCH and DELETE to /api/repos/<id> and /api/repos/<id>/queue each get 401, and the body contains neither the missing root's absolute path nor its final path component.
- (b) Same as (a) for an unavailable defaultRepo hit through /api/queue.
- (c) A GET with the valid mutation token gets 503, and the body's detail contains 'does not exist' but not the root path.

VERIFY, in this priority order. Commit as soon as the first command passes, then run the rest. Do NOT run `cargo test --workspace`.
1. cargo test -p kranz-server --test security_patch_test preauth_repo_
2. cargo test -p kranz-server --lib unavailable_
3. cargo test -p kranz-server --lib cors
4. cargo test -p kranz-server --test host_test
5. cargo fmt --all, then cargo clippy -p kranz-server --all-targets -- -D warnings

Add one line under the Unreleased section of CHANGELOG.md. Do not touch crates/engine/src/events.rs or types.rs.

Done when:
- Tokenless PUT, PATCH and DELETE to an unavailable repository's /api/repos/<id> and /api/repos/<id>/queue return 401 with no filesystem path in the body (test prefix preauth_repo_).
- Tokenless PUT/PATCH/DELETE to /api/queue get 401 when an unavailable repository is the defaultRepo.
- An authenticated GET to an unavailable repository returns 503 whose detail contains 'does not exist' and not the root path.
- Existing CORS, read-auth and unavailable-repo tests in crates/server still pass.

### 1.2 Webhook routes never echo config errors, and do their config and git work on the blocking pool

You are working in the kranz Rust workspace (crate `kranz-server` at crates/server). Read AGENTS.md first.

CONFIRMED DEFECTS (verified at HEAD 4b5cb043):
(1) Path in a pre-authentication config error.
- The webhook routes POST /hooks/github and /hooks/sentry are mounted at /api/... and /api/repos/{id}/... outside the token gate (crates/server/src/lib.rs ~564, 675-690). Each relies on its own HMAC check.
- `github_hook` (crates/server/src/hooks.rs:40) calls `hooks::load_hooks(&repo_root).map_err(ApiError::from)?` at ~line 52, before the secret check (~55-66) and the HMAC check (~68-74).
- `sentry_hook` (hooks.rs:231) calls `SignalsConfig::load(&repo_root).map_err(ApiError::from)?` at ~line 237, before its secret check.
- The engine errors embed absolute paths: crates/engine/src/hooks.rs ~111-168 ('cannot read config file <path>', 'invalid JSON in config file <path>', '<path>: the project config layer may not set ...') and crates/engine/src/signals/triage.rs ~160-185.
- `EngineError::Config` maps to `ApiError::bad_request(error.to_string())` (crates/server/src/error.rs ~124-126).
- So an UNSIGNED POST answers 400 `{"error":"configuration error: invalid JSON in config file /abs/repo/.kranz/config.json ..."}`.
(2) Blocking work on async workers.
- `github_hook` runs load_hooks, `served_full_name` (~90/186: GitRepo::open + remote_url, which shells out to git), `ci_draft_allowed` (~127) and `draft_trigger_ticket` (~145) inline on the async thread.
- `sentry_hook` runs SignalsConfig::load inline; its ingest is already offloaded with tokio::task::spawn_blocking at ~263, which is the pattern to copy.

REQUIRED BEHAVIOUR:
- In crates/server/src/hooks.rs only, at the server boundary (do NOT change engine error types or messages), a config-load failure in either handler answers with the same status as today (400). The JSON body is exactly `{"error":"hook configuration is invalid; see the kranz serve log"}`. The full engine error goes to stderr through the existing `decision(...)` log line helper (hooks.rs ~194) or eprintln!.
- Move the synchronous work listed in (2) into tokio::task::spawn_blocking. The `draft_async(..).await` call stays async. Map a JoinError to ApiError::internal with a message that contains no path.
- Signature verification semantics and every response for a valid configuration stay unchanged. All existing tests in crates/server/tests/hooks_test.rs must pass, including `signals_sentry_layer_project_api_base_url_refuses_webhook` and the ghook_* tests.

TESTS (write them first, and see them fail on the unmodified code):
(A) In crates/server/tests/hooks_test.rs, using its `hook_app` helper (~166-182), add tests named with the prefix `preauth_hook_config_`.
- For each of two project configs, POST with no signature headers to /api/hooks/github and to /api/hooks/sentry. The configs are: `.kranz/config.json` containing `not json`, and one setting `{"signals":{"sentry":{"apiBaseUrl":"https://x"}}}`.
- Assert the status is non-2xx, and the body contains none of: the repo root path, the root's last path component, '.kranz', 'config.json'.
(B) Add tests named with the prefix `blocking_pool_hook_`. Put them in a `#[cfg(test)]` module in crates/server/src/hooks.rs, or in a server test file if public API suffices. Use this deterministic technique:
- Mark the test #[cfg(unix)]. Create the repo fixture, then replace `<root>/.kranz/config.json` with a FIFO via std::process::Command::new("mkfifo").
- On a dedicated std::thread, build `tokio::runtime::Builder::new_current_thread().enable_all()`. In it, spawn the webhook request as a task (router.oneshot), then a probe task that sleeps 50ms and sends on a std::sync::mpsc channel.
- On the main thread, wait with `recv_timeout(5s)` for the probe. Then ALWAYS release the FIFO by opening it for write and writing `{}`. Do this from a helper std::thread so that a handler which never opened the FIFO cannot hang the test, and bound the wait for it. Join the runtime thread with a bound too.
- Assert the probe arrived.
- On the old code the handler blocks the only runtime thread on the FIFO, so the probe never runs and the test fails within about 5s instead of hanging. See crates/server/src/read_work.rs ~59-96 for the established current_thread responsiveness test style.
- Cover both github_hook and sentry_hook.

VERIFY, in this priority order. Commit as soon as the first two pass. Do NOT run `cargo test --workspace`.
1. cargo test -p kranz-server --test hooks_test preauth_hook_config_
2. cargo test -p kranz-server blocking_pool_hook_
3. cargo test -p kranz-server --test hooks_test
4. cargo fmt --all, then cargo clippy -p kranz-server --all-targets -- -D warnings

Add one line under the Unreleased section of CHANGELOG.md, and one sentence to docs/protocol.md's webhook section saying config errors are not echoed. Do not touch crates/engine/src/events.rs or types.rs.

Done when:
- An unsigned POST to /api/hooks/github or /api/hooks/sentry with a malformed or global-only-key project config returns non-2xx with no path, '.kranz' or 'config.json' in the body (prefix preauth_hook_config_).
- On a current_thread runtime, a probe task makes progress while github_hook or sentry_hook is stalled reading a FIFO config file (prefix blocking_pool_hook_), and the test is bounded so it cannot hang.
- All existing hooks_test.rs tests still pass.

### 1.3 Serve tokens come from a file or the environment, and are printed only with --show-tokens

You are working in the kranz Rust workspace. The CLI package is `kranz` at crates/cli (lib name kranz_cli). Read AGENTS.md first.

CONFIRMED DEFECT (verified at HEAD 4b5cb043):
- crates/cli/src/cli.rs defines `kranz serve --token <TOKEN>` (~600-604) and `--read-token <TOKEN>` (~606-614), and `kranz release --token` (~635-637). Token values passed this way sit in argv, which any local process can read (ps, /proc/<pid>/cmdline). The code already says so for --open at crates/cli/src/commands.rs ~2749-2753.
- `cmd_serve` (commands.rs ~2599) resolves tokens as flag, then KRANZ_TOKEN / KRANZ_READ_TOKEN, then generated (~2616-2621), and validates them (~2625-2634).
- It then ALWAYS prints both values to stdout (~2714-2716: 'mutation token: {token}', 'read token: [REDACTED] ...').
- Tokens are already persisted 0600 by `write_token_file` (~3017-3060): `<repo>/.kranz/serve.token` and `serve.read.token` for a single repo (~2943-2954), or `~/.kranz/serve/<endpoint>.token` / `.read.token` in the operator catalog (~2960-3004).
- `kranz release` token lookup is at ~3153-3220. Its error messages (~3370-3372, ~3424-3425) point at 'the token kranz serve prints on startup'.
- The Tauri desktop app (apps/dashboard/src-tauri) generates and injects its own token in-process. It is unaffected; do not touch it.

REQUIRED BEHAVIOUR:
1. `kranz serve` gains `--token-file <PATH>` and `--read-token-file <PATH>`. Strip one trailing newline or whitespace from the file contents, then apply the existing validation rules. Errors name the flag and never echo the value.
   Precedence: file flag, then env var (KRANZ_TOKEN / KRANZ_READ_TOKEN), then generated.
   `kranz release` gains `--token-file <PATH>`, with precedence --token-file, then KRANZ_TOKEN, then the existing discovered token files.
2. `--token <v>` and `--read-token <v>` on serve, and `--token <v>` on release, are refused. Keep them as hidden clap args so the message is clear. Exit non-zero before binding, printing or writing any file. The stderr message says that passing a token on the command line exposes it to other local processes, and names the --token-file / --read-token-file flag and the env var. Never echo the value.
3. By default serve prints the URL line ('kranz server on {url}' — keep that exact prefix; tests and tooling read it), plus one line per token naming the 0600 file it was written to (the path actually written in single-repo or operator-catalog mode) and mentioning --show-tokens. Token values are never printed by default.
   `--show-tokens` prints each token value exactly once at startup, using the existing two lines.
   Update the --open message (~2717-2721) so it points at the token file instead of 'the mutation token above'. Update release's error text so it no longer says the token is printed on startup.
4. Update the tests that pass tokens on argv so they use env vars or --token-file instead:
   - crates/cli/tests/serve_credentials_test.rs (`serve_rejects_invalid_read_credentials_before_binding_or_publishing`, `serve_published_read_credential_matches_live_server`)
   - crates/cli/tests/cli_test.rs `parses_serve` (~562-611) and the release parse (~618-642)
   - the cli.rs unit test `serve_parses_read_token_flag` (~1191)
   The token-file and permission unit tests in commands.rs (~4071-4130) must keep passing.

TESTS (write them first). Name every new test with the prefix `serve_secret_`, in crates/cli/tests/serve_credentials_test.rs (live binary; copy its existing spawn/port/env_remove pattern) and/or cli_test.rs:
- (a) `kranz serve --token <distinctive value>` and `--read-token <distinctive value>` exit non-zero; stderr contains '--token-file' or '--read-token-file' and the env var name, and does not contain the value; stdout is empty; no .kranz/serve*.token file is written.
- (b) `kranz release --token <value>` is refused in the same way.
- (c) Live serve with tokens from --token-file and --read-token-file: the mutation token from the file passes `POST /api/queue/drain` auth (not 401), and the read token from the file is returned by GET /api/read-token.
- (d) Live serve with KRANZ_TOKEN / KRANZ_READ_TOKEN: read stdout until the line after the token-file lines (bound the read with a timeout) and assert neither token value appears.
- (e) Live serve with --show-tokens: each value appears in stdout exactly once.

DOCS: update every passage that tells the operator to copy a printed token or to pass a token value on argv:
- README.md ~78-79
- docs/protocol.md 'Authority: mutation token' / 'read-only token' (~172-239)
- docs/deploy.md (~63-64, 145-207)
- apps/dashboard/README.md ~28
- apps/even-g2/README.md ~46, 89
- docs/even-g2-acceptance.md ~102
- docs/handoff.md ~22, 60
Add one line under the Unreleased section of CHANGELOG.md.

VERIFY, in this priority order. Commit as soon as the first passes. Do NOT run `cargo test --workspace`.
1. cargo test -p kranz serve_secret_
2. cargo test -p kranz --test serve_credentials_test
3. cargo test -p kranz --test cli_test serve
4. cargo test -p kranz --lib token
5. cargo test -p kranz --lib release
6. cargo fmt --all, then cargo clippy -p kranz --all-targets -- -D warnings

Done when:
- serve --token <v>, serve --read-token <v> and release --token <v> exit non-zero before binding, with stderr naming the file flag and env var and never echoing <v> (prefix serve_secret_).
- Tokens read from --token-file / --read-token-file authenticate against the live server.
- With env-supplied tokens, serve's stdout contains neither token value; with --show-tokens each value appears exactly once.
- Existing serve_credentials_test, cli_test serve parsing, and commands.rs token-file permission tests pass after being updated to off-argv token sources.
- README.md, docs/protocol.md, docs/deploy.md and the dashboard and even-g2 docs no longer say to copy a token printed by default or to pass a token value on argv.


## Milestone 2 — Ticket drafting starts once, is attributed by the server, and stays off the async workers

### 2.1 Server-assigned consent actor and a single-start draft claim

You are working in the kranz Rust workspace (crate `kranz-server` at crates/server). Read AGENTS.md first.

CONFIRMED DEFECTS (verified at HEAD 4b5cb043):
(1) Consent actor taken from the request.
- `draft_ticket` (crates/server/src/tickets.rs:70-111) reads `actor` from the untyped JSON body (~88-93), defaulting to 'dashboard:operator'. It passes the value to `kranz_engine::signals::proposal::consent_signal_proposal(repo_root, &slug, actor, traced_from_mission, None)` (~95).
- The value is stored in the signal ledger (`SignalRecordKind::Consented { actor }` and `Linked { actor }`, crates/engine/src/signals/ledger.rs ~109-122), and `GET /api/signals` shows it back as `consentedBy` (tickets.rs ~395-406, 488).
- Every caller that reaches this POST holds the single mutation capability; the token gate (crates/server/src/lib.rs ~1040-1092) only admits the mutation token on POST.
- No in-repo HTTP client sends `actor`: the dashboard api.ts ~450-458 sends only consentSignal and tracedFromMission. Slack and the CLI call the engine directly with their own actors and are out of scope.
- Server-side precedent: `post_permission_answer` hard-codes `Actor::LocalMutationCapability` (crates/server/src/rest.rs ~1173), and `post_control` refuses a client-supplied actor with 'permission actor is assigned by the server' (~1044-1047), tested with 422 in crates/server/tests/server_test.rs ~2987-3000.
(2) Check-then-act draft race.
- `MissionHost::draft_async` (crates/server/src/host.rs ~456-533) reads `Ticket::read_state` (~463), returns 409 for Drafting/Queued/Running/Done/Superseded/Wontfix (~464-476), then does `Ticket::load` → `ensure_signal_consented` → `config::load` (~477-481), and only then writes `TicketState::Drafting` (~482).
- No lock spans the check and the write, and serve runs a multi-thread runtime, so two concurrent requests can both pass. The result is two missions (MissionEngine::create ~491), two spawned planner drafts (~514), and two consent ledger records, since consent is recorded in draft_ticket BEFORE the check.
- `hooks::github_hook` (crates/server/src/hooks.rs ~163) also calls draft_async.
- Reservation pattern to copy: `DrainSlot` (host.rs ~213-225, ~1419-1469), with its test `starting_reservation_is_not_overwritten_or_double_spawned` (~3517).

REQUIRED BEHAVIOUR:
1. Consent actor.
   - If the draft body contains an `actor` key, answer 422 with error 'consent actor is assigned by the server'. Write nothing: no ledger record, and no ticket or state change.
   - Otherwise record the actor as the literal 'serve:mutation-capability' for both the Consented and the Linked records.
   - Do not change engine types; the ledger field is already a String.
2. Single-start draft.
   - Add a per-MissionHost in-flight claim on the ticket slug, for example a `std::sync::Mutex<HashSet<String>>` with an RAII claim token that removes the slug on drop. The std mutex guard is never held across an .await.
   - Take the claim BEFORE the state read. A request that cannot take the claim gets 409 'ticket '<slug>' is already being drafted' without doing any file or ledger work.
   - Hold the claim until the Drafting state has been written and the mission registered, or until the rollback on error completes. After that, the persisted Drafting state keeps rejecting later requests with the existing 409.
   - draft_ticket must take the claim BEFORE consenting or seeding tracedFromMission, so that a losing request writes no Consented or Linked ledger record. Structure it however you like: for example a `claim_draft(slug) -> Result<DraftClaim, ApiError>` plus a draft_async variant that takes the claim, keeping the existing `draft_async(slug, then_enqueue)` signature working for hooks.rs.
   - Existing tests must keep passing: tickets_rest.rs `rest_ticket_mutations_*`, tickets_host.rs `draft_*`, hooks_test.rs ~959 and ~1031-1075, and host.rs unit tests.

TESTS (write them first and see them fail on the unmodified code):
(A) In crates/server/tests/tickets_rest.rs, using its `hosted_app` helper (~319-322, MockBackend), add tests named with the prefix `consent_actor_`. Set up a signal-proposal ticket as hooks_test.rs ~959-1075 does via the Sentry path, or write the ledger and ticket fixture directly through public engine API.
- POST draft with {consentSignal:true} → 202, and GET /api/signals shows consentedBy == 'serve:mutation-capability'.
- POST draft with {consentSignal:true, actor:'slack:forged'} → 422, the ledger is unchanged, and the ticket is still unconsented.
(B) Add tests named with the prefix `draft_once_`, either as host.rs unit tests or in crates/server/tests/tickets_rest.rs. They must be deterministic on the unmodified code, not a timing race. Recommended technique (#[cfg(unix)], `#[tokio::test(flavor = "multi_thread", worker_threads = 4)]`):
- Make `<root>/.kranz/config.json` a FIFO (std::process::Command::new("mkfifo")). draft_async reads config after the state check and before writing Drafting.
- Start request 1 as a spawned task; it stalls inside config load.
- Send request 2 for the same slug and await it with a 5s tokio timeout. With the fix it returns 409 immediately. On the old code it also passes the check and stalls on the FIFO, so the timeout fires and the test fails.
- In all paths, release the FIFO from a helper std::thread by opening it for write and writing `{}`. Open it again if a second reader needs one, and bound every wait so the test can never hang.
- Then assert exactly one 202, exactly one mission directory (kranz_engine MissionPaths::list_missions, as hooks_test.rs ~1050 does), and at most one MockBackend start (`started_specs()`, crates/engine/src/backend_mock.rs ~467).
- Add a variant with consentSignal:true on a signal-proposal ticket, asserting the ledger holds exactly one Consented record.

VERIFY, in this priority order. Commit as soon as the first two pass. Do NOT run `cargo test --workspace`.
1. cargo test -p kranz-server --test tickets_rest consent_actor_
2. cargo test -p kranz-server draft_once_
3. cargo test -p kranz-server --test tickets_rest
4. cargo test -p kranz-server --test tickets_host
5. cargo test -p kranz-server --test hooks_test
6. cargo fmt --all, then cargo clippy -p kranz-server --all-targets -- -D warnings

Add two lines under the Unreleased section of CHANGELOG.md. Do not touch crates/engine/src/events.rs or types.rs.

Done when:
- Consenting through POST /api/tickets/<slug>/draft records consentedBy 'serve:mutation-capability' (prefix consent_actor_).
- A draft body carrying 'actor' gets 422 and leaves the ledger and ticket unchanged.
- A second draft request arriving while the first is between its state check and its Drafting write gets 409; exactly one mission and at most one backend start result (prefix draft_once_), deterministically and without a hang.
- The losing concurrent consent+draft request appends no Consented or Linked ledger record.
- Existing tickets_rest, tickets_host and hooks_test draft tests still pass.

### 2.2 Ticket mutation handlers run their file and git work on the blocking pool

You are working in the kranz Rust workspace (crate `kranz-server` at crates/server). Read AGENTS.md first.

This feature builds on an earlier feature in this mission, which added a per-host in-flight draft claim to `MissionHost::draft_async` and made `draft_ticket` reject a body `actor` and record 'serve:mutation-capability'. Read the current crates/server/src/host.rs and tickets.rs before starting, and keep those behaviours intact: the `consent_actor_` and `draft_once_` tests must keep passing.

CONFIRMED DEFECT (verified at HEAD 4b5cb043): these async axum handlers do blocking filesystem and git work directly on tokio worker threads.
- `draft_ticket` (crates/server/src/tickets.rs ~70) calls `consent_signal_proposal` and `Ticket::seed_traced_from_mission` inline. `MissionHost::draft_async` (host.rs ~456-533) calls Ticket::read_state, Ticket::load, ensure_signal_consented, config::load and Ticket::write_state inline, then `MissionEngine::create` (~491), which runs git (GitRepo::open, ensure_identity, current_branch) and writes mission files.
- `create_ticket` (tickets.rs ~136) calls Ticket::scaffold, Ticket::load, and `ticket_summary_json` (Ticket::read_state, deps::is_blocked, Ticket::mission_for, merged::ticket_merged).
- `approve_ticket` (tickets.rs ~178) calls `server.host.approve_ticket` (host.rs ~548 → deps::approve_reviewed_ticket).

The established offload patterns are `tokio::task::spawn_blocking` (hooks.rs ~263, host.rs ~878) and `ReadWork::run` (crates/server/src/read_work.rs). ReadWork is a bounded READ pool that answers 503 when busy; do NOT use it for these mutations. Use tokio::task::spawn_blocking, and map a JoinError to ApiError::internal.

REQUIRED BEHAVIOUR:
- All the synchronous work listed above runs inside spawn_blocking closures. The backend resolution `self.backend(..).await` and the tokio::spawn of the draft driver stay async; split draft_async into blocking segments around them as needed.
- The draft claim token must be Send and moved or held correctly across the awaits. It is an RAII token, never a std MutexGuard held across .await.
- Status codes, bodies and side effects of all three routes stay unchanged.

TESTS (write them first and see them fail on the unmodified code). Name them with the prefix `blocking_pool_ticket_`, as #[cfg(unix)] unit tests in crates/server/src/tickets.rs or host.rs, or as server tests using public API. Cover draft, approve and create. Use the deterministic FIFO technique already used by the `blocking_pool_hook_` tests in crates/server/src/hooks.rs or crates/server/tests (reuse their helper if one exists):
- Replace a file the handler reads with a FIFO (mkfifo).
- Run a new_current_thread runtime on a dedicated std::thread. Spawn the request and a 50ms-sleep probe that signals a std mpsc channel.
- The main thread waits recv_timeout(5s) for the probe, then ALWAYS releases the FIFO by writing valid content from a helper thread with bounded waits, joins with a bound, and asserts the probe arrived.
- For draft, `.kranz/config.json` works: draft_async loads config. For approve and create, find a file each handler reads after its first await-free step and stall that one. Candidates: the ticket state file read by Ticket::read_state, or files read by deps::approve_reviewed_ticket and ticket_summary_json.
- Valid FIFO content must let the handler complete normally. If no such file exists for a handler, say so in knownGaps with the reason rather than writing a vacuous test.

VERIFY, in this priority order. Commit as soon as the first passes. Do NOT run `cargo test --workspace`.
1. cargo test -p kranz-server blocking_pool_ticket_
2. cargo test -p kranz-server draft_once_
3. cargo test -p kranz-server --test tickets_rest
4. cargo test -p kranz-server --test tickets_host
5. cargo test -p kranz-server --test hooks_test
6. cargo fmt --all, then cargo clippy -p kranz-server --all-targets -- -D warnings

Add one line under the Unreleased section of CHANGELOG.md. Do not touch crates/engine/src/events.rs or types.rs.

Done when:
- On a current_thread runtime, a probe task makes progress while POST /api/tickets/<slug>/draft is stalled reading a FIFO config file (prefix blocking_pool_ticket_).
- The same holds for POST /api/tickets/<slug>/approve and POST /api/tickets, each stalled on a FIFO file the handler reads.
- The draft_once_ and consent_actor_ tests and all existing tickets_rest, tickets_host and hooks_test tests still pass.
- No test can hang: every FIFO release and thread join is bounded.
