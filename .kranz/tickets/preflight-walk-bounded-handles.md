---
title: Bound open handles in the preflight size walk
priority: 3
schedule: once
---

## Goal

The size walk in `crates/engine/src/disk_preflight.rs` holds open directory handles along the depth of the tree and not one per pending sibling, the same as the footprint walk after `footprint-walk-bounded-handles`.

## Context

`footprint-walk-bounded-handles` (mission m-48269b, craigcode/kranz#290) fixed `crates/engine/src/disk_footprint.rs`. That mission found `disk_preflight.rs` has its own separate walk, `dir_size_capped_with_entry_limit`, and left it unchanged.

The preflight walk keeps `stack: Vec<Dir>` and pushes an open handle for every child directory before descending. A failed `open_dir_nofollow` on a child and a failed `entries()` are both skipped without a trace. On a wide `target/` tree the walk can reach the process handle limit and under-count.

The stakes are lower than in the footprint walk. The result feeds the pre-run disk estimate, and the estimate already degrades to "proceed" when it cannot measure. An under-count makes the estimate too small; it does not delete or expose anything.

## Scoping answers

- Hold names for pending directories, or reuse the footprint walk if that is simpler and keeps the byte cap and the entry limit this walk has. Reuse is preferred over a second copy of the same loop; say in the code comment why if it is not taken.
- Keep the no-follow property: a symlink in the tree is never traversed or priced as its target.
- Keep the current return type unless reuse changes it. If a skipped directory can be reported, the caller must still degrade to proceed and never refuse on a walk it could not finish.
- `events.rs` and `types.rs` stay additive-only.
- A scope assertion must exclude the mission's own record files under `.kranz/`. The base commit is the one before the plan commit, so a whole-tree comparison counts `plan.md`, `plan.json`, the report, the lessons and `missions/index.md` as stray.
- Knowledge notes that list `disk_preflight.rs` or `disk_footprint.rs` in `verified_against` go stale with this change, and CI gates `knowledge-refresh`. The plan grants `docs/knowledge/**` and `CHANGELOG.md`, rechecks every note `knowledge-refresh` flags under the human-note rule in `CONVENTIONS.md`, asserts `knowledge-refresh` exits 0, and adds one Fixed line under Unreleased.

## Acceptance hints

- A test: a tree with more subdirectories in one directory than a counting seam allows open at once is sized in full.
- A test: a symlink to a large directory is still not followed.
- The existing `mission_build_footprint_*` tests still pass.
- Anti-vacuity: the test filter matches only the new tests.
