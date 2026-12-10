---
state: done
state-note: "Delivered in craigcode/kranz#290 on 2026-12-10 from the commits of mission m-48269b. The mission did not reach COMPLETE: its final gate ran out of disk during the full workspace test run, and the operator approved merging on local gate results. The separate walk in disk_preflight.rs is ticket preflight-walk-bounded-handles."
title: Bound open handles in the footprint walk and report a skipped directory as incomplete
priority: 3
schedule: once
---

## Goal

The directory size walk in `crates/engine/src/disk_footprint.rs` reports `complete: true` only when it read every directory it found, and it does not hold one open handle per pending directory.

## Context

Found reading main at v0.6.0 on 2026-12-09.

The walk keeps `stack: Vec<Dir>`. For each child directory it calls `open_dir_nofollow` and pushes the open handle before descending, so a directory with many subdirectories holds one handle per sibling. A wide tree can reach the process handle limit.

When that happens, or when a directory is unreadable for any other reason, the walk skips it:

- a failed `open_dir_nofollow` on a child is ignored;
- a failed `entries()` is `continue`, with the comment "Unreadable subdirectory: skipped, not an incomplete walk";
- a failed open of the root returns zero bytes with `complete: true`.

The result is a size that is too small and still marked complete. The footprint record at a milestone boundary and the build output reclaim's "bytes recovered" both use this walk. It is an accuracy fault in reported sizes. It does not delete or expose anything.

## Scoping answers

- Hold names, not handles, for pending directories, or otherwise bound the number of handles open at once by the depth of the tree and not its width. Keep the no-follow property: a symlink anywhere in the tree is never traversed or priced as its target.
- A directory that could not be opened or listed makes the result `complete: false`. A root that does not exist stays zero bytes and complete; a root that exists and cannot be opened is incomplete.
- Keep the existing deadline and entry limits.
- Check every caller of the walk reads `complete` the way the new meaning needs, including `disk_preflight.rs` if it shares the code.
- `events.rs` and `types.rs` stay additive-only.

## Acceptance hints

- A test: a tree with more subdirectories in one directory than a lowered handle limit (or a counting seam) is sized in full.
- A test: a tree holding one unreadable subdirectory returns `complete: false`. Skip with a printed reason where permissions cannot be dropped (root, Windows).
- A test: a missing root is zero bytes and complete.
- A test: a symlink to a large directory is still not followed.
- Anti-vacuity: the test filter matches only the new tests.
