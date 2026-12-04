# Research — m-e031f3

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- AGENTS.md
- .kranz/tickets/hardening-serve-preauth-and-tokens.md
- .kranz/missions/m-c5cd5f/plan.json
- crates/server/src/lib.rs
- crates/server/src/multi.rs
- crates/server/src/tickets.rs
- crates/server/src/host.rs
- crates/server/src/hooks.rs
- crates/server/src/read_work.rs
- crates/server/src/error.rs
- crates/cli/src/cli.rs
- crates/cli/src/commands.rs
- crates/cli/tests/serve_credentials_test.rs
- crates/engine/src/live_permission.rs
- crates/engine/src/hooks.rs
- crates/engine/src/signals/triage.rs
- apps/dashboard/src-tauri/src/lib.rs
- apps/dashboard/src/lib/api.ts

## External sources

- read-only code inspection at HEAD 4b5cb043
- three read-only Explore investigations, one per defect cluster

## Facts

- The token gate requires auth only for POST and, when read auth is on, for GET/HEAD; PUT/PATCH/DELETE are never checked. — `crates/server/src/lib.rs:1056-1058 needs_auth expression`
- Unavailable-repository 503 bodies embed the absolute root path, and their routes accept any method. — `crates/server/src/multi.rs:575-599; lib.rs:378-381, 522-540`
- kranz serve always runs with read auth on; only the embedder routers pass require_read_token=false. — `crates/cli/src/cli.rs:580-583; crates/server/src/lib.rs:210`
- The webhook routes load config before verifying the signature and echo path-bearing EngineError::Config text as a 400. — `crates/server/src/hooks.rs:52, 237; crates/server/src/error.rs:124-126; crates/engine/src/hooks.rs:124-143`
- serve accepts --token/--read-token in argv and prints both token values to stdout unconditionally. — `crates/cli/src/cli.rs:600-614; crates/cli/src/commands.rs:2714-2716`
- Token files are already written 0600 with an atomic rename, and KRANZ_TOKEN/KRANZ_READ_TOKEN are already supported. — `crates/cli/src/commands.rs:2616-2621, 3017-3060`
- The consent actor comes from the request body (default 'dashboard:operator'); no in-repo HTTP client sends it. — `crates/server/src/tickets.rs:88-98; apps/dashboard/src/lib/api.ts:450-458`
- draft_async reads ticket state and writes Drafting with no lock between them, with config::load in the gap; serve uses a multi-thread runtime. — `crates/server/src/host.rs:463-482; crates/cli/src/main.rs:113`
- The ticket and webhook POST handlers do fs and git work inline; GET handlers already use ReadWork (spawn_blocking). — `crates/server/src/tickets.rs:70-202; crates/server/src/read_work.rs:25-45`
- The Tauri app injects its own token in-process and never passes it on argv. — `apps/dashboard/src-tauri/src/lib.rs:117-148`

## Ambiguities & stale docs

- Item 1 (unmountable repo) reproduces under kranz serve only through non-GET/POST methods, because read auth is always on. A tokenless GET leaks only in the embedder tokenless-read mode, where GET /api/repos exposes `root` by design. The plan fixes the gate and makes the 503 reasons path-free, and leaves the catalog `root` field alone.
- Blocking work is much wider than the ticket implies: about 25 mutation handlers in rest.rs and host.rs block inline. This plan scopes 'the named handlers' to the ticket routes (draft, approve, create) and the GitHub and Sentry webhook routes.
- MissionHost::draft, used by Slack and the CLI host bridge, has no ticket-state check at all. It is not an HTTP route and is out of scope here.
- Refusing --token/--read-token/release --token values is a breaking CLI change for any external script that pins tokens on argv. The env vars and the new --token-file flags are the migration path.
- The comment at apps/dashboard/src/lib/token.ts:6 is stale (it says serve --open appends #token=). It is left alone, because touching dashboard sources drags in the dashboard gates and the embedded-bundle sync.

## Candidate knowledge updates

- docs/knowledge/validation or a new surfaces note: routes mounted outside the token gate (webhooks, hook-status) must never echo engine error text, since EngineError::Config Display embeds absolute paths.
- docs/knowledge: the FIFO-on-current_thread-runtime technique as the deterministic way to prove a handler's blocking work is off the async workers.
- Follow-up ticket: move the remaining rest.rs and host.rs mutation handlers (post_control, revise, grant and permission answers, create, start, approve, delete and merge mission routes, mission_pr_create) to the blocking pool.
