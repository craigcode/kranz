# Kranz cloud deploy runbook

> **PREVIEW — not yet exercised end-to-end.** The `Dockerfile`, the
> ref-restricted push path, `kranz exec --push`, non-loopback serve mode, and
> separate read authority are shipped and tested. No cloud mission or hosted
> browser lifecycle has yet run start-to-finish. The remaining operator inputs
> and exact acceptance checks are recorded in the
> [M4/M6 readiness packet](reviews/m4-m6-operator-readiness.md).

Locally, **Kranz never pushes** — git is the source of truth but stays on your
machine (plan §4.4). Cloud missions are the one exception: the mission branch
must leave the container so a human can review it. The escape hatch is narrow
by construction — **only `kranz/*` refs, never `main`, never a merge** — and it
is opt-in: nothing pushes unless a caller explicitly invokes
`push_mission_branch`.

---

## 1. Two shapes (from roadmap M6)

Kranz's event-sourced core and the M2.5 HTTP lifecycle make it location-
independent, so the same binary serves both shapes.

### A. Ephemeral (CI-shaped) — one container per mission

The smallest new surface. A container runner (GitHub Actions, a Railway/Fly
cron job, any CI):

1. clones the target repo (the mission carries the repo URL + ref),
2. runs the mission headless: `kranz exec -f mission.md` (M5 headless mode),
3. **pushes the mission branch** (`kranz/mission-<id>`) via the scoped-push
   flow (§3),
4. exits. The container is disposable; the reviewable `kranz/*` branch on the
   remote is the only durable output.

Nothing stays running between missions. Good for "a mission file landed in the
repo, run it and hand me a branch."

### B. Persistent host — `kranz serve` on rented compute

Use a host with private SSH access and persistent storage for the repository
and `.kranz`. Connect the browser over a loopback tunnel (§4). A public
HTTPS application URL is unsupported. Slack Socket Mode uses outbound
connections and needs no public endpoint.

---

## 2. Required environment

Pass these at `docker run` / in the platform's secret store — **never bake them
into the image** (see the TODO block in the [`Dockerfile`](../Dockerfile)).

| Variable | Shape | Why |
| --- | --- | --- |
| `ANTHROPIC_API_KEY` | secret | Cloud auth for the `claude` CLI. Replaces local OAuth — the container has no browser to log in with. |
| `KRANZ_CLAUDE_BIN` | path | Where the `claude` CLI lives, if not on `PATH`. Kranz shells out to it for every agent turn. |
| `KRANZ_TOKEN` | secret | Stable mutation authority. Required for every API mutation; never give it to a read-only dashboard or agent. |
| `KRANZ_READ_TOKEN` | secret | Stable read-only authority for gated GET/HEAD and WebSocket access. Safe for an observing dashboard; rejected by mutations. |
| `KRANZ_SLACK_BOT_TOKEN` / `KRANZ_SLACK_APP_TOKEN` / `KRANZ_SLACK_CHANNEL` | secrets | Only for a persistent host running `--slack` (§D). The cloud host is its **own Kranz instance and needs its own Slack app** — clone the app and use *that clone's* tokens, never a Mac's (see [docs/slack-management.md](slack-management.md) "Running multiple instances"). |
| `KRANZ_SLACK_INSTANCE` | plain (e.g. `cloud`) | Optional instance label for a `--slack` host: every message the cloud bridge posts gets a leading `[cloud]` tag so it is distinguishable from your other Kranz instances. |
| a deploy key scoped to `kranz/*` | SSH key / GitHub App | Lets the container push the mission branch and **nothing else**. See §3 and §5. |

The `claude` CLI, Linux bubblewrap, and the mission's target toolchain (cargo /
node / go / …) are **not** in the base image — they are deployment-specific
layers. The checked-in image can host the API, but it cannot execute a normal
Claude mission safely by itself. The host image must add the agent
CLI, the selected repository's toolchain, and the containment primitive, then
prove that exact image digest before it is treated as a mission runner.

---

## 3. The scoped-push flow

Only an explicit `kranz exec --push <remote>` requests publication. The
interactive mission loop and server merge API still never push. Delivery
uses `GitRepo::push_mission_branch_at` in
[git_ops.rs](../crates/engine/src/git_ops.rs).

- The destination must be a valid `kranz/` branch. The engine rejects
  caller-supplied refspecs, options, and non-mission branches.
- The source must match the validated commit recorded immediately before
  mission completion. If the branch moves, delivery stops. Git receives
  the verified object ID and one explicit destination under
  `refs/heads/kranz/`. The push carries `--no-follow-tags`,
  `--no-recurse-submodules` and `--no-signed` and clears configured push
  options. It never forces an update.
- The push is refused when the repository's own `.git/config` (a file a worker
  can write) sets a credential helper, an ssh command, a URL rewrite, a
  transport hook, `remote.<name>.pushurl` or `mirror`, `push.followTags`,
  `push.pushOption`, `push.recurseSubmodules` or `submodule.recurse`. The
  refusal names offending settings and redacts credentials in their keys.
- The secret scan checks the message and added lines of every commit in
  `base_sha..<validated tip>`, including intermediate commits and merge
  resolutions. Only the pinned base's `.kranz/secret-allowlist` can waive
  a finding. Use a full checkout because incomplete history blocks delivery.
- Dashboard PR handoff requires the local branch and advertised remote
  branch to match the validated commit. If the remote branch is missing,
  the dashboard can show a manual push command for that exact commit.
  A legacy mission without a completion seal requires manual review.
  PR creation targets the verified GitHub repository explicitly. Use
  a standard SSH or HTTPS remote. For GitHub Enterprise, set the operator's
  `GH_HOST` to the exact hostname.
- A transport failure reports the Git operation, remote name and exit
  status. Raw transport output can contain credentials and is withheld.
- `kranz exec --push <remote>` checks the remote (name shape, configured, no
  armed repository-local config, no `::` remote-helper URL, and a read-only
  `git ls-remote` reachability probe) **before `MissionEngine::create`** —
  before the mission exists at all, not after a wasted run. A refused
  preflight exits 4 and creates no mission. This only proves the remote is
  reachable; write permission is still proven only by the push itself.

End-to-end review flow:

```
container: kranz exec -f mission.md --push origin  # COMPLETE, then scoped push
   remote: kranz/mission-<id> appears (no PR yet, nothing merged)
    human: reviews the kranz/* branch, opens a PR, merges (or not)
```

The human controls the merge. `kranz exec --push` publishes only the mission
branch. Opening a PR from the dashboard requires a separate request. Restrict
the deploy key or GitHub App to `kranz/*` at the provider as well.

---

## 4. Persistent host over SSH

1. On the remote host, install Kranz, the selected agent, the project toolchain
   and the platform sandbox tools. Use a dedicated account and persistent
   checkout. Keep credentials outside the repository.
2. From that checkout, supply separate mutation and read tokens using the
   host's secret store. Start the service on the remote loopback interface.
   Add `--slack` only for a configured instance with its own Slack app.

   ```sh
   kranz serve --host 127.0.0.1 --port 4560 --read-auth
   ```

3. From your workstation, open a local forward to the same port. Replace
   `operator@host` with the SSH destination you have verified.

   ```sh
   ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:4560:127.0.0.1:4560 operator@host
   ```

4. Open `http://127.0.0.1:4560` on the workstation. Check `/api/health`,
   then confirm a gated read fails without a token before using the dashboard.
   Give observers only the read token and keep the mutation token with the
   operator. Close the tunnel when finished.

The server checks the Host header and browser Origin on HTTP and WebSocket
requests. Public reverse-proxy hostnames and HTTPS origins do not fit these
checks. Keep the checks and the browser headers intact. A platform with
only a public router cannot host this browser setup.

For the Slack control surface (thread-centric approve / steer, `/kranz`
commands), an always-on `serve --slack` is the host — see
[docs/slack-management.md](slack-management.md) and
[docs/backlog-and-slack.md](backlog-and-slack.md).

---

## 5. Security notes (read before exposing anything)

Transcripts are source code. Treat the whole surface as sensitive.

- **Use read-only authority for observers.** Off-loopback binds always gate
  reads; `--read-auth` also gates them on loopback. GET/HEAD and WS accept
  either token, but mutations accept only `KRANZ_TOKEN`. Give dashboards and
  observing agents `KRANZ_READ_TOKEN`; reserve mutation authority for the
  operator. `/api/health` stays unauthenticated for liveness checks.
- **Keep the service private.** Kranz has no built-in TLS. Keep its port
  off the public network and use the encrypted SSH tunnel above. The
  `--insecure-lan` switch does not add transport encryption.
- **Scope the push credential.** The deploy key / GitHub App must be able to
  push `kranz/*` and nothing else — no `main`, no force, no merges. The
  in-code guard in `push_mission_branch` backs this up but is not a substitute
  for a correctly scoped credential.
- **Secrets are runtime-only.** `ANTHROPIC_API_KEY`, both serve tokens, Slack
  tokens, and the deploy key are passed at run time via the platform's secret
  store — never committed, never baked into the image, never in `.kranz` on
  the volume. The serve process creates protected runtime token files while it
  is live; sandbox authority-deny paths keep workers from reading them.
- **`.kranz` is confidential.** The volume holds full transcripts. Restrict
  access to it as you would source code and secrets.

---

## References

- [docs/handoff.md](handoff.md) — current shipped state; the local lifecycle
  and the Slack-token gate this runbook builds on.
- [docs/slack-management.md](slack-management.md) — Slack as a full control
  surface; needs an always-on `serve --slack`.
- [docs/roadmap.md](roadmap.md) — M6 "Cloud missions" (the source of the two
  shapes, the scoped-push rule, and the acceptance bar).
- [`Dockerfile`](../Dockerfile) — the container image these flows run in.
- [`crates/engine/src/git_ops.rs`](../crates/engine/src/git_ops.rs) —
  `push_mission_branch` / `has_remote`, the scoped-push primitive.
