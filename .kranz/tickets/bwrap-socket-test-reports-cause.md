---
state: done
state-note: "Delivered in craigcode/kranz#291 on 2026-12-10 from the commits of mission m-7acb67 plus one knowledge-note recheck commit made by hand. The mission did not reach COMPLETE: one contract assertion fails in the contract environment on the base tree (ticket bwrap-cache-bind-order-under-home), and the operator approved the merge."
title: Make the bubblewrap runtime socket test say why it failed
priority: 3
schedule: once
---

## Goal

When `sandbox::tests::sandbox_enforcement_linux_bwrap_hides_the_user_runtime_sockets` fails, the output says whether the host socket was visible inside the wrap or bubblewrap itself did not start.

## Context

The test failed once on craigcode/kranz#277 and once on main at `755937a5` on 2026-12-09, with "FsNet: the host socket must not be visible inside the wrap". Both times a rerun passed. In the second failure the `fs` tier of the same loop had passed just before the `fs+net` tier failed.

The test runs `bwrap ... /bin/sh -c 'test ! -e <socket>'` and asserts only that the exit status is success. A visible socket and a bubblewrap that failed to set up its namespaces both give a nonzero status, so the message can blame the mask for a start-up fault. The cause of the two failures is not known.

A real failure of this test means a sandboxed session can reach the user's runtime sockets, so it must stay a hard failure. It needs to be a failure that can be read.

## Scoping answers

- Capture bubblewrap's exit status, stdout and stderr and print them in the assertion message.
- Tell the two cases apart inside the wrap: have the wrapped command print a marker for "socket visible" and one for "socket hidden", and assert on the marker. A run that prints neither is a bubblewrap start-up failure and is reported as that, still failing.
- Do not add a retry and do not turn a start-up failure into a skip.
- Check the neighbouring bubblewrap tests in `crates/engine/src/sandbox.rs` for the same exit-status-only pattern and give them the same treatment where it applies.
- Test-only change. No change to `bubblewrap_args`.

## Acceptance hints

- The test passes on Linux CI.
- A deliberately broken invocation (for example an argument bubblewrap rejects), run through the same helper, produces a message that includes bubblewrap's stderr and says start-up failed, not that the socket was visible.
- Anti-vacuity: the test filter matches only the tests this ticket changes or adds.
