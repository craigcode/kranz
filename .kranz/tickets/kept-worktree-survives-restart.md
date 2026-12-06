---
title: Keep a blocked or parked mission's uncommitted work across a machine restart
priority: 2
schedule: once
---

## Goal

When a mission stops with uncommitted work in its worktree, that work is still there when the operator comes back to it, including after the machine restarts. If the worktree is gone anyway, resume says so plainly before any worker runs.

## Context

Mission worktrees live under the system temp directory. `mission_worktree_path` and `parallel_worktree_path` in `crates/engine/src/orchestrator.rs` both build their paths from `std::env::temp_dir()`.

A mission that ends Blocked keeps its worktree so the operator can inspect it and resume. Two block paths leave uncommitted work there on purpose:

- A dirty-tree checkpoint refused by the secret scan. The milestone block reason reads "the working tree still holds the refused content: clean or allowlist these paths, then resume".
- A worker run that ends partial, when the orchestrator's dirty-tree decision cannot be carried out.

The operating system clears the temp directory on restart, and on macOS it also removes temp files that have not been used for a few days. A kept worktree is the only copy of that uncommitted work.

Seen on this workspace. Mission m-e031f3 blocked on 2026-11-28 with a secret-scan refusal on feature f-1-3. The worktree held 194 changed lines across four files. The operator approved allowlisting the two false-positive findings on 2026-12-03. By then the machine had restarted and the worktree directory no longer existed, so the approved action had nothing to act on and the feature had to be redone. `git worktree list` still showed the path, and `git worktree prune -n` reported "gitdir file points to non-existent location".

The committed features on the mission branch were not affected. Only uncommitted work is at risk.

## D-X operator decision (DECIDED 2026-12-06: D-X1)

The operator chose D-X1: a kept worktree is moved out of the temp directory to a durable location when the mission stops, and the new path is recorded. The options are kept for the record.

Where does a stopped mission's uncommitted work live so that it survives a restart?

- D-X1: when a mission stops and its worktree is kept, move the worktree out of the temp directory to a durable location owned by the operator, for example a directory under `~/.kranz`, and record the new path in the event log. Running missions stay in the temp directory as today.
- D-X2: place every mission worktree in a durable location from the start. Simpler to reason about, but build output then accumulates in a directory the operating system never clears, which makes ticket `mission-build-footprint-growth` more pressing.
- D-X3: leave worktrees where they are and save the uncommitted work as a patch file under the mission's `runs/` directory when the mission stops, restoring it on resume. Nothing large is moved. The patch is runtime data and is never committed. A patch of content the secret scan refused needs the same sandbox read-deny treatment as other kept output.

## Scoping answers

- Committed work is out of scope. It is already on the mission branch.
- Whatever is kept stays outside the primary checkout. The primary checkout stays byte-untouched.
- Content the secret scan refused must not reach a commit, a ref or the event log as a side effect of preserving it. The refusal stands until the operator cleans or allowlists the paths.
- Kept work must stay unreadable inside worker and validator sandboxes unless the mission is the one resuming it.
- Resume checks that the worktree it expects exists. When it does not, it stops before starting a worker, names the missing path, says what was lost (the features that had no commit), and points at `git worktree prune`. It does not recreate the worktree silently and carry on as if nothing was lost.
- `kranz status` shows whether a stopped mission's worktree is still present.
- No change to worker isolation, the sandbox profile or where build output goes for a running mission, except as the chosen option requires.

## Acceptance hints

- A mission test blocks a mission with a dirty worktree, removes or relocates the temp path the way a restart would, resumes, and finds the uncommitted change present (D-X1, D-X2 or D-X3 as chosen).
- A mission test deletes the kept work outright, resumes, and gets a stop with the missing path and the affected feature named, with no worker session started.
- `kranz status` output for a stopped mission includes the worktree path and whether it exists.
- The event log records where kept work was put, with an additive field or a decision record. Contract files change additively only.
