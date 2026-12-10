---
title: Close config-inbox, project-hook, git-preflight and knowledge-symlink trust gaps
priority: 1
schedule: once
---

## Goal

Enforce operator-only and consent trust boundaries across four paths where repo-controlled or worker-writable inputs can currently escalate privileges or leak host files.

## Context

Found during the 2026-12-09 audit of `main` at v0.6.0:

1. **Control-inbox `config-change` trust bypass (`crates/engine/src/config.rs`):**
   - `diskFloorBytes`, `buildOutputDirs`, `buildOutputMarginBytes`, and `allowBelowDefaultWorkerModel` are `ProjectPolicy::OperatorOnly` in the project layer yet `PatchClass::Runtime` at runtime, so `PatchSource::Inbox` (the unauthenticated `<mission>/control/*.json` channel) can mutate them.
   - `RUNTIME_PATCHABLE` includes `<role>.backend`, allowing `PatchSource::Inbox` to switch the unsandboxed primary-checkout `orchestrator.backend` away from `claude`, bypassing `walk_project_layer`'s restriction.
2. **Project-layer `hooks.*` overrides (`crates/engine/src/hooks.rs`):**
   - `load_hooks()` blocks `hooks.autoQueue` and increases to `hooks.ciDraftsPerHour` from `<repo>/.kranz/config.json`, but allows the project layer to overwrite `hooks.secret`, `hooks.allowUsers`, `hooks.fixLabel`, and `hooks.queueLabel` (including an empty string, which always matches `body.contains("")`).
3. **Incomplete git config preflight before `gh pr create` (`crates/engine/src/pr_handoff.rs`, `crates/engine/src/git_ops.rs`):**
   - `create_pull_request_with` calls `refuse_network_on_armed_local_config()` before spawning `gh pr create` with `GH_TOKEN`/`GITHUB_TOKEN`. That check covers network/transport keys and filter/merge drivers, but not local executable git keys (`core.fsmonitor`, `core.hooksPath`, `core.editor`, `core.pager`, `diff.external`, `diff.*.textconv`, `gpg.*program`, `uploadpack.packObjectsHook`).
4. **Symlink traversal in `docs/knowledge/index.md` (`crates/engine/src/knowledge.rs`):**
   - `render_knowledge_for_planning` uses `vault.is_dir()` (follows symlinks) and `render_index_map` reads `vault.join("index.md")` via `std::fs::read_to_string` without `O_NOFOLLOW`, canonical repo-root containment checks, or `scrub::scrub`.

## Scoping answers

- In `config.rs`, classify `buildOutputDirs` as `PatchClass::Never` (operator-file-only), and classify `buildOutputMarginBytes`, `diskFloorBytes`, `allowBelowDefaultWorkerModel`, and `orchestrator.backend != "claude"` as `PatchClass::Consent` (refused from `PatchSource::Inbox`).
- In `hooks.rs`, treat `hooks.secret`, `hooks.allowUsers`, `hooks.fixLabel`, and `hooks.queueLabel` as operator-only (`~/.kranz/config.json`), and reject empty/whitespace-only `fixLabel`/`queueLabel`.
- In `git_ops.rs` / `pr_handoff.rs`, add a preflight check for external git-calling tools (`gh`) that refuses all executable local git config keys in addition to network keys.
- In `knowledge.rs`, reject symlinks on `docs`, `docs/knowledge`, and `index.md` via no-follow open + canonical repo-root containment checks, and run `scrub::scrub` over rendered knowledge blocks.
- Keep `events.rs` and `types.rs` additive-only.

## Acceptance hints

- Unit tests verifying `PatchSource::Inbox` is refused for `buildOutputDirs`, `buildOutputMarginBytes`, `diskFloorBytes`, `allowBelowDefaultWorkerModel`, and `orchestrator.backend = "codex"`.
- Unit tests verifying `load_hooks()` rejects `hooks.secret`, `hooks.allowUsers`, `hooks.fixLabel`, and `hooks.queueLabel` from the project layer, and rejects empty labels.
- Unit tests verifying `create_pull_request_with` refuses a repo with `core.fsmonitor` or `core.hooksPath` configured in local `.git/config`.
- Unix unit test verifying a symlinked `docs/knowledge/index.md` pointing outside the repo is refused and never included in rendered planning knowledge, and that secrets in rendered knowledge are scrubbed.
- Anti-vacuity: test filters match only newly added tests.
