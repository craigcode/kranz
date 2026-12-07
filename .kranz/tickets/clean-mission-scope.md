---
title: Make `kranz clean --mission <id>` act on that mission only
priority: 2
schedule: once
---

## Goal

`kranz clean --mission <id>` removes that mission's kept worktree and runtime files and nothing belonging to another mission. Its preview lists only what it will remove.

## Context

Seen on this workspace on 2026-12-05. `kranz clean --mission m-8b9251 --remove-ignored` was run to remove one abandoned mission's kept worktree. Its preview listed 20 mission directories. The operator answered no and nothing was removed. The worktree was removed with `git worktree remove` instead.

A command that names one mission and offers to delete twenty is a data-loss risk: the other directories hold event logs and runtime state for missions that are parked, blocked or still wanted as evidence.

## D-X operator decision (DECIDED 2026-12-06: D-X1)

The operator chose D-X1: `--remove-ignored` with `--mission` is scoped to the named mission. The options are kept for the record.

What does `--remove-ignored` mean when `--mission` is given?

- D-X1: it is scoped to the named mission. Only ignored files under that mission's directory and worktree are removed. Repository-wide removal needs the flag without `--mission`.
- D-X2: `--remove-ignored` with `--mission` is refused with a message that names the two separate commands.

## Scoping answers

- Confirm the defect with a test first: two missions on disk, clean one, assert the other's directory and event log are byte-identical afterwards.
- The preview and the removal use the same list. A test asserts they match.
- `--yes` does not widen the scope.
- No change to what a clean without `--mission` removes.
- The primary checkout's tracked files stay untouched.

## Acceptance hints

- A CLI test: `kranz clean --mission A --remove-ignored` with missions A and B present lists and removes only A's paths.
- A CLI test for the D-X outcome chosen.
- Anti-vacuity: the test filter matches only the new tests.
