---
state: done
state-note: "Delivered by mission m-11fba3 in craigcode/kranz#287 on 2026-12-10."
title: Make the build output tracked-file guard and path split agree with what removal opens
priority: 2
schedule: once
---

## Goal

A `buildOutputDirs` entry is removed only when the directory the engine opens holds no tracked files. Today the tracked-file check and the removal can disagree about which directory an entry names. Close both gaps.

## Context

Found reading main at v0.6.0 on 2026-12-09. Removal is off unless the operator sets `buildOutputDirs`, and both gaps need an entry the operator wrote, so neither is reachable in default configuration.

Gap 1, the tracked-file guard. `Repo::ls_files_tracked_count` (`crates/engine/src/git_ops.rs`) runs `git ls-files -z -- <rel_dir>`. The entry is passed as an ordinary pathspec:

- On a case-insensitive filesystem an entry `SRC` matches no index path when the tracked directory is `src`, so the count is zero. `remove_one` (`crates/engine/src/build_output.rs`) then opens `SRC`, which the filesystem resolves to the real `src`.
- Glob characters in an entry (`*`, `?`, `[`) are pathspec magic, so the count is taken over a pattern and not over the one directory removal opens.

Gap 2, separators. `validate_build_output_dirs` (`crates/engine/src/config.rs`) checks components split on both `/` and `\`. `remove_one` splits on `/` only and walks each part with a no-follow check. An entry `a\b` passes validation and is then handed to the no-follow walk as one component. On Unix that is one literal name. On Windows `\` is a separator, so the per-component symlink check is skipped for the inner parts. The behaviour on Windows was not confirmed by running it.

## Scoping answers

- The guard must count tracked files for the exact directory removal will open. A literal pathspec (`:(literal)` or `--literal-pathspecs`) deals with glob characters. Case needs its own answer: either refuse an entry whose on-disk name differs in case from the entry, or compare against the index case-insensitively when the filesystem is case-insensitive. Pick one and say why in the code comment.
- One separator rule in validation and in removal. The simplest is to refuse `\` in an entry outright; entries are written with `/` in the docs.
- Fail closed: when the guard cannot answer, nothing is removed and the event records why.
- No change to when removal runs or to the config keys. `events.rs` and `types.rs` stay additive-only.
- Update `docs/config-composition.md` if an entry that used to validate is now refused.

## Acceptance hints

- A test: a tracked directory `src` and an entry in another case is not removed. Skip with a printed reason on a case-sensitive filesystem.
- A test: an entry containing a glob character that matches a tracked directory removes nothing.
- A test: an entry containing `\` is refused by validation, on every platform.
- A test: an untracked `target` is still removed as before.
- Anti-vacuity: the test filter matches only the new tests.
