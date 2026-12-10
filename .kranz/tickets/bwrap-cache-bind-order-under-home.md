---
title: Decide whether the cache read-only binds are re-stacked after the home mask's rebinds
priority: 2
schedule: once
---

## Goal

`sandbox::tests::cache_write_deny_bwrap_stacks_ro_binds_over_real_cache` passes wherever the suite runs, including inside a mission's contract environment. Before changing the test, settle whether the ordering it checks can be broken in production.

## Context

Seen on 2026-12-10 in mission m-7acb67. The contract ran every `sandbox::tests` test inside the contract environment. This one test failed there, on the base tree and on the mission's tree, with "the cache ro-bind must stack after the rw binds". It passes in an ordinary shell and in CI. The mission blocked on it.

In the contract environment `HOME` is the mission's contract home and `TMPDIR` is a directory under it. The test's temporary directories therefore live under `HOME`. The argument list `bubblewrap_args` produced was, in order:

1. read-write binds for the session and mission directories;
2. the read-only bind for the cache `registry` directory;
3. read-only binds for the protected git paths;
4. a tmpfs over `HOME`, then read-only rebinds of what must stay visible under it, then a read-only remount;
5. read-write binds for the session and mission directories again, because step 4 covered them.

The test asserts the cache read-only bind comes after every read-write bind. Step 5 breaks that literally. In this run it is harmless: the rebinds in step 5 are not ancestors of the cache directory, and the cache directory was already covered by the tmpfs in step 4 and re-exposed read-only.

The open question is the case the test exists for. The test's comment says a wide writable root must not re-cover the cache. If a writable root under `HOME` is an ancestor of a cache directory, step 5 rebinds that root read-write after the cache's read-only bind, and nothing visible in this argument list puts the cache's read-only bind back. Whether production can reach that state was not checked.

## Scoping answers

- First answer the open question from the code and with a test: a writable root under the home mask that is an ancestor of an existing cache directory. If the cache ends up writable inside the wrap, that is a containment fault. Fix it by stacking the cache read-only binds after the last rebind, and say so in the changelog.
- If production cannot reach that state, say why in a code comment and make the test assert what matters: no read-write bind of an ancestor of the cache directory follows the cache's read-only bind.
- Either way the test must pass with `HOME` and `TMPDIR` set the way the contract environment sets them. Add a variant that sets them so, so the ordinary suite covers it.
- Read `docs/knowledge/validation/child-containment.md` before changing `bubblewrap_args`. Fail closed.
- If `sandbox.rs` production code changes, recheck the knowledge notes that cite it in the same mission.

## Acceptance hints

- A test with a writable root under the masked home that is an ancestor of a cache directory shows the cache's read-only bind is the last bind covering it.
- `cache_write_deny_bwrap_stacks_ro_binds_over_real_cache` passes with `HOME` set to a temporary directory and `TMPDIR` under it.
- On Linux CI, where bubblewrap runs, a wrapped write to the cache directory fails in that layout.
- Anti-vacuity: the test filter matches only the new tests.
