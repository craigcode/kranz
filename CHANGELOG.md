# Changelog

Notable user-visible changes are documented here. This project follows
[Semantic Versioning](https://semver.org/).

## Unreleased

### Consent and pack integrity

- Slack no longer records signal consent from `/kranz draft` or the old
  **Draft** button. An unconsented signal proposal answers with a card that
  names the signal's source and title. Its **Consent and draft** button
  records consent against that signal id under the clicking user and is
  refused when the ticket no longer carries that signal.
- The dashboard labels unconsented signal rows, names their action
  **Consent and draft**, sends consent only for an unconsented proposal, and
  shows the drafted plan above **Queue for run** on a ticket page.
- `slack.restrictReads: true` gates read-only Slack commands by the same
  allowlist as spend. The default keeps them open to workspace members.
- A pack loaded from disk (an absolute `packDir`, or one not tracked at the
  mission's base) is digested at run start. A later worker or validator
  spawn is refused, and the final gate parks the mission, if the pack
  changed. See [the pack contract](docs/pack-contract.md).
- The Gas City `kranz-dispatch` script reads the merged `skipScrutiny` from
  `kranz config show`, so a value set in the global config counts, and it
  refuses to dispatch when kranz cannot answer.

### Fixes from the pre-release audit

- A sealed log line that no longer matches its canonical form is refused.
  The Statement reads engine markers from engine-written decisions only,
  lists a standards waiver or attestation only while it binds, counts only
  the first plan approval, labels engine unblocks, keeps results with no
  known producer as `unknown`, and resolves a branch recorded as
  `heads/<name>`. Exports no longer carry a Slack account ID in
  `cost.json` or `escalations.json`.
- A plan approval whose source does not match its actor fails replay.
- Routed local workers no longer lift the worker model floor for other
  backends. Resume checks every local role against the current
  `localBackendAllowedHosts`, which now matches IPv6 literals by address.
  A `baseUrl` with whitespace is refused.
- A local model request can be paused while in flight, and a response cut
  short reports the read failure.
- `kranz config role` checks the change before queueing it. On a local role
  with `localModel` set, it and Slack `/kranz config` change `localModel`.
  `kranz config set` accepts `backend`, `baseUrl`, `contextBudget`,
  `temperature` and `acpCommand` on a role.
- A Slack plan card clicked where no plan is parked approves and queues
  nothing. Slack approvals always carry the Slack actor.
- Consultation summaries in the decision log start with `consultation: `.
- The Statement marks a merge gate attempt the engine retired as `closed`,
  and its schema types every field the export writes.
- A seal floor file that reads `0` seals the log from its first line.
- `POST /api/missions/:id/approve` and `approve-pending` refuse a body that
  names an `actor` or `source` with a 422.
- Slack shows plan approvals by source on the outcomes card, escapes mission
  and branch names on its cards, and tells an allowed caller when a request
  named no Slack user.

## 0.8.0 - 2026-12-29

### Mission evidence

- `kranz evidence-bundle` exports an [unsigned in-toto Statement](docs/attestation.md)
  when the mission commit and tree are available. It ties the Git objects to
  the exact manifest bytes and identifies the producer of each result.
  Use an independent trusted record to establish origin.
- The log, provenance chain and review packet distinguish the initial plan
  approval from later revisions. `kranz outcomes` counts approval sources
  separately from timed grants. Older logs have no recorded source.
  [Approval policy](docs/scoping/delegated-plan-consent.md) is unchanged.

### Local models

- Set `worker.localModel` for a [routed local worker](docs/routing-rules.md).
  `worker.model` names the Claude fallback after escalation. The dashboard
  shows the active local ID and identifies the editable fallback.
- Routed endpoints must pass the same host, sandbox and budget checks as
  explicitly configured local workers. Check local settings if a previously
  accepted route now fails validation.

### Upgrade notes

- Bundle readers should accept format 2. Its optional `statement.json` sits
  outside the manifest because it contains the manifest digest.
- Rust clients constructing `EventKind::PlanApproved` or `RoleConfig`
  literals must supply `approval` or `local_model` respectively. Old logs
  and config files still load. Derived report types gained fields as well.
- Signing, standing plan consent and automatic merge remain deferred.

## 0.7.1 - 2026-12-28

### Upgrade notes

- For cloud handoff, use a named Git remote with one unambiguous URL for
  both fetch and push. Remove duplicate URLs and repository-local TLS or
  cookie overrides. A URL that also names a remote or group is refused.
- Check custom model IDs. Use ASCII letters, digits and `._-:/@+[]`. A
  leading dash, two consecutive dots or shell metacharacters are refused.
- Put GitHub fix and queue labels on a separate, unquoted line. Leave a
  blank line after a quotation. Code examples and quoted requests do not
  grant consent. Slack actions require a verified workspace identity.
- Send unique JSON keys for hook status and waiver requests. WebSocket
  clients must not supply multiple Origin headers.
- Check the size of `.kranz/signals/ledger.jsonl` before upgrading. The
  reader refuses ledgers over 16 MiB. New appends that would cross the
  limit fail without invalidating earlier receipts. Preserve the original
  ledger and its seals if already over the limit. Do not truncate it.

### Security and fixes

- Pin Git handoff destinations, protect mission files and queue claims from
  symlink substitution, and check event writer ownership before flushing
  buffered data or releasing a lock.
- Tighten macOS terminal access, Linux temporary mounts, Windows launcher
  and process cleanup, container workspaces and validator snapshot limits.
- Bind dashboard queue actions to the selected repository. Keep newer
  credentials when an older request returns 401 and expose ambiguous text
  in standards and hook evidence. Harden desktop and Even G2 token handling.
- Constrain Slack routing, GitHub comment triggers and Gas City inputs.
  Separate the read-only CI secret scan from status reporting.
- Stabilize macOS and Windows test timing, retry upstream license fetches,
  refresh pinned GitHub Actions and replace a yanked desktop dependency.

## 0.7.0 - 2026-12-26

### Upgrade notes

- Move `hooks.*` from the project's `.kranz/config.json` to the operator's
  global config before upgrading. The engine rejects project hook settings.
- Review session limits before switching backends. Explicit turn and budget
  caps require Claude. The dashboard keeps operator-only settings out of
  runtime patches. See [config composition](docs/config-composition.md).
- After an interrupted draft, retry `kranz draft <slug>` only after the
  original planner has stopped. The engine verifies ownership, planning
  state and queue activity before reusing the ticket.
- Contract checks now start from committed files in an isolated checkout.
  Include setup in the approved checks if they need generated dependencies.
  Previously captured lessons without a local sealed receipt stay on disk
  and are omitted from automatic planning context.
- Use [loopback forwarding](docs/deploy.md) for remote browser access.
  A public HTTPS router cannot satisfy the dashboard's origin checks.
- Restart a running single-repo `kranz serve` after upgrading. `kranz
  release` finds its token automatically only once the serve has recorded
  its address; until then pass `--token-file`.
- Move `workspace.provider` and `workspace.teardownMode` from a project's
  `.kranz/config.json` to the operator's global config. The engine now
  rejects them in project config.
- If a gate, merge gate or workspace command on macOS allocates or
  configures a terminal and its contract has no `pty-script` assertion, set
  `"gatePty": true` under that role's `sandbox` in the operator's global
  config. That lets gate code reach terminals opened while the gate runs.
- Slack with a repository catalog: add a channel route for every channel
  you send commands from, or include `repo:<id>` in the command. On
  Enterprise Grid, events from a second workspace are ignored.
- Remove underscores and trailing dots from egress allowlist hosts. Such
  an entry is now a config error.
- Remote workspaces: list every contract secret name in
  `contractEnvPassthrough` in the operator's config. A name the contract
  asks for that the operator has not listed is no longer injected.
- A contract with a data reset hook cannot run on a remote workspace. The
  mission blocks with the reason.
- A wrapped gate on macOS that needs the Keychain, registers a Mach service
  or opens an IOKit device now fails. Run that check outside the gate.

- Rust clients now use `kranz_engine::timestamp::Timestamp` for event, mission,
  worker and workspace timestamps. Update callers that construct or match
  `chrono::DateTime<Utc>` fields. Existing event logs, signatures and JSON
  timestamps retain their wire format.
- When upgrading from v0.5.0, also review the v0.6.0 notes below, including
  the license change and token file options.

### Changes

- The macOS CLI and desktop host restart with an anonymous environment
  handoff before starting agents. macOS sandboxes can no longer read the
  arguments, environment or open-file paths of processes outside the
  sandbox. Linux and
  macOS narrow local file and socket access. Windows checks toolchain
  paths, protects launch plans and refuses links when copying validator
  snapshots.
- Final review checks the approved plan records and relevant Git state.
  Unrelated branch, tag and preference changes can proceed during checks.
- Session and gate containers retain cleanup records across interruptions.
  Hook status traffic has its own worker limit. Slack renders grant targets
  literally and avoids offering a second approval on committed plans.
  Slack escapes ticket titles, rejected slugs and error text before posting.
- Ticket writes refuse a linked `.kranz` or `tickets` directory. A failed
  draft no longer resets a ticket whose queue entry a worker has claimed.
- The engine no longer follows a link at a mission record such as
  `report.md` or the missions index, or at its directory, when writing a
  checkout. Negative controls that run at approval no longer receive
  `contractEnvPassthrough` values. Plan review, `plan.md` and the review
  packet show a `pty-script` assertion's command and steps, and plan review
  shows pinned gate commands.
- `kranz exec --push` refuses a remote whose URL changed after the
  pre-mission check. A mission cannot use the signal ledger's reserved id.
- The orchestrator session can no longer run `git difftool` or pass git
  options that write a file or run a program. Validators already had these
  restrictions. `git diff --no-index` is denied to both.
- `kranz release` offers the repository's serve token only to the address
  that serve recorded in `.kranz/serve.addr`. A top-level link in a checkout
  no longer adds its target to the validator's read restrictions or stops
  validators from starting.
- On macOS, wrapped gates get no Keychain services, register no Mach
  services and open no IOKit devices. No sandboxed session or gate can read
  the clipboard. Sessions cannot read `runs/pty-transcripts`, and the
  parents of the operator's credential stores cannot be renamed from inside
  a sandbox. A checkout path containing a double quote is refused with an
  error that names the cause.
- On macOS, a gate reaches pseudo-terminals only when the approved
  contract has a `pty-script` assertion or the operator sets
  `<role>.sandbox.gatePty`. Other gates are denied the terminal device
  class, so gate code cannot read or write a terminal opened during the
  round.
- Slack: with a repository catalog, a command in a channel with no route
  must name its repository with `repo:<id>`; the bridge no longer falls
  back to the only healthy repository, and it ignores events from a
  workspace other than the one it is installed in. Plain messages in
  unrouted channels get no reply. Card text escapes Slack markup and code
  fences, a failed notification no longer blocks later ones, and per-repo
  `allowUsers` entries are trimmed.
- The pty harness kills a target's process group before reaping it, so a
  process the target left in the background does not outlive the round.
  The failure tail is cut from the scrubbed transcript. The process tree
  kill stops the leader before it looks for descendants.
- The egress proxy accepts only bounded hostnames (letters, digits,
  hyphens and dots, at most 253 bytes) in CONNECT requests and allowlist
  entries, and only HTTP/1.0 or HTTP/1.1.
- The remote workspace client follows no redirects, caps response bodies
  at 1 MiB and refuses a workspace id that is not a plain path segment. It
  requests only secret names that `contractEnvPassthrough` also lists. A
  data hook on a remote workspace blocks the mission; it no longer runs on
  the local host.
- The hook gate record and the container mount proof sentinel are read
  without following links, with size caps.
- The dashboard's standards panel shows only visible entries, and a plan
  whose text holds more than one estimate line shows no estimate.
  `kranz-dispatch` validates bead ids and the release workflow check reads
  `uses :` with a space.
- Repository knowledge and lessons enter planning prompts fenced as
  repository content with no operator or engine authority.
- `workspace.provider` and `workspace.teardownMode` are operator-only. A
  model name that starts with `-` or holds whitespace is not passed to an
  agent CLI. Engine git commands never recurse into submodules.
- A pack gate cannot take a name the engine reserves for its own contract
  gates. A waived standards failure counts against coverage like a failed
  one. `kranz draft` parks a ticket for review only when it still owns the
  draft. Standards attestation and the review packet read the event log
  with rollback checks.
- A hook label quoted in a `>` line or a code fence in a GitHub comment no
  longer triggers a mission.
- Event log appends check the lock holder's identity as well as its
  generation. The orchestrator session's scratch home is removed when the
  session ends.
- `kranz costs --all` reports a repository whose cost report fails as
  unavailable and applies the window limit. `ticket show` and `draft`
  refuse a path-shaped slug, `kranz otel` refuses an unsafe mission id, and
  ticket notes are sanitised before printing.
- The hook-status relay posts only to a loopback address, follows no
  redirect and ignores proxy settings. `buildOutputDirs` refuses `.git` and
  `.kranz`. Server responses carry `Referrer-Policy: no-referrer` and the
  embedded dashboard answers `405` to anything but GET and HEAD.
- Workflow checks refuse multiline quoted YAML. Both trusted PR checks
  use the default branch policy and domain lint covers intermediate commits.

- Windows sandbox preparation and session grants limited to one directory now leave existing children untouched. Recursive sandbox permissions still cover the intended trees.
- Sequential features now check every worker commit, including its message, before judgement. Deleting a flagged line in a later commit leaves the original finding for operator review.
- The server and Slack bridge now limit concurrent blocking mission operations per repository. Busy HTTP callers receive `503`. GitHub webhook verification has its own capacity limit.
- Mission and ticket JSON objects and accepted GitHub events reject duplicate keys and more than 65,536 values. Existing byte and nesting limits remain in force.
- Final validation now stops if a gate changes the reviewed checkout. File moves trigger checks for both paths, and incomplete validator replies no longer count as passes.
- Merge, explicit push and dashboard PR handoff now scan the full mission history, including intermediate commits. Use a full checkout. Push and PR handoff require the validated commit to match the mission branch.
- Merge cleanup removes only its own temporary worktree. Inspect leftover worktrees manually after an interruption.
- The dashboard cancels pending Iterate requests on navigation. Signal tickets require a recorded consent receipt before planning or execution.
- Container gates verify guest ownership during cleanup. On macOS, sessions using `fs+net` can connect only to their assigned egress proxy.
- Even G2 now requires Even App 2.2.10 and SDK 0.0.16. Token entry stays disabled until the bridge is ready.
- Changed: a `buildOutputDirs` entry containing a backslash is now refused at config load and as a runtime patch; use `/` as the separator.
- Fixed: the `buildOutputDirs` tracked-file check now counts the entry's exact path, literally and case-insensitively, and a failed check records its reason in the decision.
- Fixed: a `buildOutputDirs` entry whose spelling differs from the directory on disk (for example by case) is skipped, not removed.
- Fixed: `scripts/check-actions-allowlist.py` now refuses, with a file and line error, a workflow `uses` reference it cannot read from one line, for example a block scalar, anchor, alias, tag, flow collection, explicit key, extra YAML document or non-newline line break.

## 0.6.0 - 2026-12-09

These notes cover the v0.6.0 candidate. Its changes are included in v0.7.0.

Upgrade notes:

- The project license changed from MIT to Apache 2.0. Releases up to and
  including 0.5.0 remain available under MIT.
- `kranz serve --token`/`--read-token` and `kranz release --token` no longer
  accept a value on the command line. Use `--token-file`/`--read-token-file`
  or `$KRANZ_TOKEN`/`$KRANZ_READ_TOKEN`.
- `kranz serve` requires the mutation token on every request that is not GET
  or HEAD.
- Workers may not run `git stash` unless an operator grants it.

Known limitation: on macOS the `fs+net` sandbox allows outbound TCP to every
loopback port, not only the session's egress proxy. A sandboxed session can
reach any service listening on localhost.

- Added: operator-only `buildOutputDirs` and `buildOutputMarginBytes` config
  keys. At milestone start and at the top of each validation round, when
  `buildOutputDirs` is non-empty, the active tree is the mission's own
  integration worktree, and measured free space is below `diskFloorBytes +
  buildOutputMarginBytes`, the engine removes the configured directories
  before the footprint record and floor check, and records the outcome and
  bytes of each as an `orchestrator.decision`. A milestone already blocked
  on the disk floor is only re-measured on resume, not reclaimed — the
  reclaim runs at the next boundary. See `docs/config-composition.md`.
- Added: `kranz ticket import-atlas` reads bundle schema 4, which every
  bundle of a current Magic Atlas has. Such a bundle can start from a menu
  instead of one root program; its tickets then name the menu, the root
  programs its entries run and the entries the bundle did not follow. A
  schema 4 bundle of one root program gives the tickets schema 3 gives, and
  schema 1 to 3 bundles import as before. See `docs/tickets.md`.
- Fixed: a milestone blocked solely by the disk floor (typed cause
  engine/disk) now re-measures free space on the worktree volume at the top
  of the next `kranz run` and continues automatically, without operator
  guidance, once it is back at or above `diskFloorBytes`; the engine records
  the measured free space and floor as an `orchestrator.decision`, spends no
  fix cycle, and respawns no worker. Every other blocked milestone still
  waits for guidance as before.
- Fixed: `MissionEngine::emit_event` no longer writes `state.json` while a
  stream delta is still buffered and not yet durable in `events.jsonl`,
  which could make `GET /api/missions/{id}/state` intermittently refuse a
  healthy running mission with a rollback error. See
  `docs/notes/state-route-500.md`.
- Added: a `standardGates` config key (global or per-repository, list
  replaces wholesale) naming the repository's standard gate commands. At
  plan approval, the engine compares the contract's command assertions
  against this list and records which configured gates the contract leaves
  uncovered as an advisory, approval-only `uncovered-standard-gate`
  `gate.result` — approval is never refused over it. See
  `docs/notes/contract-standard-gates.md`.
- Fixed: the final gate now also fails a mission whose non-meta commits
  cancel out — a commit immediately reverted, or an `--allow-empty` commit —
  by diffing the two trees directly and excluding mission-record paths,
  instead of only counting non-meta commits.
- Fixed: an engine-written `orchestrator.decision` (record-only, no
  orchestrator turn) no longer clears queued operator messages; only the
  consult and blocked-milestone turns that actually saw the queue may clear
  it, and their decision records how many messages they saw.
- Fixed: the orchestrator re-seed and the mission report now take the
  approved plan from the latest `plan.approved`/`plan.revised` event in the
  sealed event log instead of `plan.json` on disk; a differing on-disk file
  is reported as a decision and ignored.
- Fixed: a tracked repo-relative `packDir` is now read at the mission's
  pinned `base_sha` for run start, worker/validator prompts, and the final
  gate's pack gates, instead of the mutable working tree; absolute and
  untracked packs still load from disk.
- Fixed: `kranz status`, `permission list`, and the other CLI read commands
  now load a mission's event log through `read_events_checked` instead of
  the plain fold, so a log truncated at a line boundary is refused with a
  high-water-mark error instead of being reported as current state.
- Fixed: merge and status reads of a mission's event log now check for a
  rolled-back log the same way resume does, instead of validating only the
  chain/MAC/seal floor; a log truncated at a line boundary stays internally
  valid but is now refused when it falls behind the out-of-repo high-water
  mark or the last snapshot, including in the PR-handoff assessment, which
  previously could assess a rolled-back mission as if it were current.
- Fixed: `merge_mission_with_external_evidence` and `Audit::open`'s
  no-external-gates path now read the mission log with `read_events_checked`
  instead of plain `read_events`, so a log truncated below its high-water
  mark is refused before any merge decision even when no external gates are
  registered; previously the early `Ok(None)` return in `Audit::open` skipped
  the rollback check entirely in that common case, and a rolled-back mission
  merged as if it were current.
- Fixed: a signed control command whose file name sorted below another
  command's name that was acknowledged first (e.g. two processes enqueuing
  concurrently, or a backwards wall-clock step) is now drained instead of
  quarantined as a replay; the control mark now additionally tracks every
  name acknowledged within a 10-minute window, not just the single highest
  name, so a legitimate late-landing file is no longer indistinguishable
  from a captured one re-dropped after acknowledgement.
- Fixed: the mission event-log lock's steal generation is now anchored on a
  persisted, monotonically-increasing counter instead of the lock file's own
  line, which restarted at 0 every time the file was deleted and recreated;
  a released or replaced lock holder's next append now fails closed instead
  of risking a dual write once that counter would otherwise have looked
  current again.
- Fixed: mission ids `hwm`, `ctl`, and `lockgen` (any ASCII case, with or
  without trailing dots) are now refused as invalid, since they would alias
  the shared seal mark directories under `seals/<fp>/`; a mission previously
  named one of these had its seal floor silently ignored, grandfathering
  every log line as unsealed.
- Fixed: mission-layout path resolution now anchors on the outermost
  `.kranz` ancestor instead of the innermost one, so a symlink planted
  inside a mission directory that itself contains a nested `.kranz` path
  can no longer sit in the trusted ambient-authority prefix and be
  followed; it is refused like any other no-follow violation.
- Fixed: the Claude backend's tool-result denial heuristic no longer flags
  a successful command whose output merely contains words like "hook" and
  "block" (e.g. a `git diff` of a Slack webhook handler) as a permission
  denial; a successful result now only counts as denied when its first
  line is refusal-shaped, so it no longer spuriously parks the milestone
  for an operator grant.
- Added: the engine now records the integration worktree's disk size and
  the free space on its volume at milestone boundaries, and blocks the
  milestone with a disk cause naming the size and path when free space
  falls below `diskFloorBytes` (default 5 GiB; `0` disables the check).
- Added: `kranz abandon` and `kranz clean` now report the size of any
  ignored files (build output, a local `.env`, etc.) left in a kept
  mission worktree, and accept `--remove-ignored` to delete that
  ignored-only content and report the discarded size. Without the flag,
  nothing uncommitted is ever removed; a worktree with modified or
  untracked files is always kept regardless of the flag.
- Security: `kranz serve --token`/`--read-token` and `kranz release --token`
  no longer accept a value on the command line (any local process can read
  argv); use `--token-file`/`--read-token-file` or `$KRANZ_TOKEN`/
  `$KRANZ_READ_TOKEN` instead. `kranz serve` writes tokens to 0600 files and
  prints only their paths by default; pass `--show-tokens` to print each
  value once at startup.
- Fixed: `kranz serve`'s `/api/hooks/github` and `/api/hooks/sentry` routes
  no longer echo a config-load failure's filesystem path to an unsigned
  caller (the full error still goes to the server's stderr log), and both
  routes now do their config, git, and ticket-draft file work on the
  blocking pool instead of the async runtime worker.
- Fixed: `POST /api/tickets/:slug/draft` now assigns the signal-consent
  actor itself (`serve:mutation-capability`) instead of trusting an
  `actor` field in the request body; a body carrying `actor` gets 422
  and writes nothing to the ledger or the ticket.
- Fixed: two concurrent `POST /api/tickets/:slug/draft` requests for the
  same ticket now start exactly one draft; the losing request gets 409
  before any file or ledger work, closing a check-then-act race between
  the state check and the `Drafting` write.
- Fixed: `POST /api/tickets/:slug/draft`, `POST /api/tickets`, and
  `POST /api/tickets/:slug/approve` now do their ticket, config, and git
  file work on the blocking pool instead of the async runtime worker, so a
  slow filesystem or git call can no longer stall other in-flight requests.
- Fixed: `kranz serve` now requires the mutation token on every
  non-GET/HEAD request (PUT, PATCH, DELETE, and any other method), not
  just POST, closing a gap where a tokenless mutation could reach an
  unavailable repository's 503 handler before authentication; that
  handler's `detail` field no longer embeds the repository's filesystem
  path, which is instead logged to stderr at startup.
- Added: each contract command the engine runs (validation round,
  not-yet-due run, final gate) now leaves a `contract.command.result`
  event in the mission's event log, carrying the exit code or signal, a
  timed-out or could-not-start marker, the duration, bounded stdout and
  stderr tails, and a failure digest for comparing repeat failures.
- Fixed: a worker that was denied a command but carried on and later
  failed for another reason is no longer parked for a grant to lift that
  deny rule; the run goes to the normal judgement and respawn budget, and
  a decision records why no grant was offered. A denial that was the
  worker's last tool call still raises a grant request, for the rule
  matching that command.
- Fixed: a validator that was denied a command but carried on and later
  stopped for another reason is no longer parked for a grant on that
  command; the engine retries it and, if it still has no report, blocks
  the milestone with a reason saying how the session ended. A denial that
  was the validator's last tool call still raises a grant request.
- Changed: by operator decision, `kranz outcomes`'s autonomy ratio now
  follows the definition published in docs/metrics.md and already used
  by `kranz escalation-metrics` (`.autonomy`): abandoned missions no
  longer count as closed missions, operator unblocks now count as
  interventions (the engine's own workspace-gate lift still does not),
  and steers are classified by event order (seq) instead of timestamp.
  The two commands now report the same autonomy ratio for the same
  repo, where they could previously differ. The same intervention rule
  also feeds the `Interventions:` figure in a mission's evidence
  bundle, and the intervention count behind the per-repo autonomy
  share in `kranz outcomes --all` and `GET /api/cost-per-merged-change`
  (`zeroInterventionShare`); that share's denominator still counts
  abandoned missions, as before. The `.abandoned` section itself is
  unchanged. Reported numbers change only for repos with abandoned
  missions, operator unblocks, or steers recorded with out-of-order
  timestamps.
- Changed: validators can no longer pass git options that write a file or
  run a program. `git diff`, `git log` and `git show` were allowed by prefix,
  which also admitted `--output`, `--ext-diff`, `--textconv` and
  `git difftool`. Validator-only deny rules now close those, including the
  abbreviations git accepts. Worker and orchestrator rules are unchanged.
- Added: `git diff $KRANZ_BASE_SHA..HEAD`, optionally limited to paths, is
  the sanctioned way for a validator to read the mission diff, and both
  validator prompts say so. Pipes stay denied: a validator that pipes the
  diff into a filter still raises a grant request.
- Fixed: a milestone completed again after a reopen (for example, a
  final-gate fix) now moves its `kranz/<mission>/<milestone>` tag to the
  commit that passed, instead of leaving it on the rejected commit from the
  earlier completion. `milestone.completed` gains optional `tagCommit`,
  `retaggedFrom`, and `staleTag` fields recording the tag's new commit, the
  commit it moved from, and (when a real tag failure leaves the completion
  untagged) the name of a stale tag that may still point at an earlier
  completion. The expected case of re-completing a milestone is now logged
  at info, not warn. Nothing in Kranz resolves the milestone tag to pick a
  commit: merge detection uses branch tips, and resume and the mission
  report both ignore the tag field, so only an operator who checked out the
  tag by hand would have seen the stale commit.
- Added: `kranz lessons list [--json] [--needs-check]`, a read-only listing
  of captured lessons with whether a deterministic check could catch the
  same mistake. The classification lives in a companion record,
  `.kranz/lessons/<mission-id>.check`: the orchestrator proposes a value at
  lesson capture, an operator can set their own by hand, and the operator's
  value wins. `--needs-check` shows checkable lessons with no linked check.
  Lesson files and the lessons index are unchanged.
- Added: a mission report now carries an `Interventions:` line counting
  operator interventions by class (grant decisions, steers, revision
  rulings, operator unblocks). `kranz escalation-metrics` and
  `kranz outcomes` now also report a separate count of abandoned missions
  (JSON `.abandoned`), each with its interventions by class and whether any
  feature had completed before the abandon. Neither autonomy ratio changes.
- Fixed: on Windows, an acquire of the mission lock that raced another
  process stealing a stale lock could fail with "Access is denied" where it
  should report that the mission is locked. The engine already waited out
  Windows' delete-pending window when creating the lock file; it now does
  the same for the file-type check before the acquire and for the remove
  inside the steal. A lock file that really cannot be accessed still
  reports the denial.
- Fixed: a fix feature created after an operator-directed repair
  (`unblock-add-fix`) or after a tier escalation no longer reuses an existing
  fix feature id. The mission used to stop with "duplicate
  fixfeature.created ... with a different payload". The id's cycle number is
  now the next one free on the milestone. Ids in existing event logs, and
  when a fix cycle is spent, are unchanged.
- Added: a contract assertion may name the plan milestone that must satisfy
  it, in the optional field `milestone`. A validation round holds a
  milestone only to the assertions due by it. An assertion that is not yet
  due still runs, and its result is logged as `validation.assertion.notdue`;
  a validator finding that cites it is logged as `validation.finding.notdue`
  and creates no fix feature. The final gate still runs every assertion.
  Approval refuses a plan whose assertion names an unknown milestone, and
  plans without the field behave as before.
- Changed: workers may not run `git stash`. It is in the built-in worker
  deny list as one rule, `Bash(git stash*)`, which covers `list` and `show`
  too, and an operator can lift it with a worker-deny grant. Workers had
  used `git stash push -u` to check a build against a clean tree, which
  moves a feature's uncommitted work out of the worktree until it is popped.
  The grant offer now also names a denied rule when the command follows
  `;`, `&&`, `||`, `|` or a newline. The ACP permission check still matches
  only the start of a command line; a test records that gap.
- Changed: worker and validator sessions on the Claude backend may keep a
  shell command in the foreground for 30 minutes, up from the agent CLI's
  two. A workspace test run that outlasted two minutes was moved to the
  background, and the session then ended without its result. Config
  `agentCommandTimeoutSecs` sets the limit; `0` restores the CLI's own.
- Added: config `grantRequestTimeoutSecs` sets how long a parked grant
  request waits before it is denied by default. Without it the wait stays
  one hour. `kranz exec` now defaults to 300 seconds and takes
  `--grant-wait <SECS>`; an `--enqueue` mission keeps the one-hour default
  unless the flag or the config key is given. When a wait starts the engine
  prints one stderr line naming the request, the wait and the
  `kranz grant approve` command that answers it, and the `grant.denied`
  reason states the wait. Nothing is ever approved by a timeout.
- Changed: a worker run that ends without passing after the agent CLI moved
  one of its commands to the background is recorded as its own
  `orchestrator.decision`, naming the commands. The first such run for a
  feature is not counted against `maxRespawns`. See
  `docs/scoping/worker-long-command-stall.md`.
- Fixed: on macOS and Linux a session's scratch home
  (`kranz-worker-home-<session id>` in the temp directory or under
  `KRANZ_SCRATCH_ROOT`) is removed when the session ends, and also when the
  session is refused before it starts. It can hold a copy of the agent CLI
  credential file, and before this nothing removed it, so a machine that ran
  many missions kept thousands. This covers worker and validator sessions,
  the decompose planner, the contract read-back reviewer, `ask`, and the
  per-mission worker-auth preflight home, whose name now ends in a UUID.
  Removal never follows a symbolic link, removes the credential and keychain
  entries first, and runs on a background thread. In a directory that other
  users or a group can write (a default Linux `/tmp`, or a directory of mode
  `0775`) the home is emptied and the empty directory is kept, so that no
  other user can take its name. Not removed yet: the long-lived orchestrator
  session's home, and every scratch home on Windows.
- Fixed: the `kranz` binary removes its empty `kranz-gitconfig-<uuid>`
  directory when it exits, where the temp directory is private to the user
  (the macOS default). Before, every `kranz` process that ran git left one.
  It is still left in a temp directory other users can write and on Windows.
- Fixed: the worker-auth preflight session runs in a directory of its own
  inside the preflight home. Before, its working directory was the shared
  temp directory, where anything it wrote by relative path stayed.
- Changed: `kranz abandon` and `kranz clean`, and the abandon and delete
  routes of `kranz serve`, remove the mission's leftover git worktree
  directories (`kranz-wt-*`, `kranz-pool-*`), wherever they are. A worktree is
  removed only if it holds nothing but committed files: one holding a
  modified, untracked or ignored file is kept and its path is printed. No
  branch is deleted. Nothing is removed when `kranz abandon` had to take the
  mission lock over from an engine that did not release it, or when
  `kranz clean` finds a lock file still present, because a worker of that
  engine may still be running in a worktree. Before, these commands removed
  no worktree, and a Blocked or Paused mission that was abandoned kept its
  integration worktree for good.
- Added: `docs/scoping/worker-sandboxing.md` lists what Kranz puts in the
  temp directory, when each kind is removed, and how to remove the
  directories earlier versions left behind. Kranz does not delete those
  itself.
- Fixed: on Windows, validation-contract commands run as the planner writes
  them. Without a sandbox (`enforce: off`) they run under the POSIX `sh` that
  Git for Windows ships, found from the engine's own Git installation and
  never from a child's `PATH` or working directory. Where `cmd.exe` still
  runs a command (the AppContainer postures, hosts with no usable `sh`, and
  every repo-authored gate or hook), it receives the command text unencoded,
  so inner double quotes reach the program. Before, a `node -e "..."` check
  failed before any assertion ran.
- Added: validation-round lines, final-gate command findings and the plan.md
  lint section name the shell that ran each contract command. A new advisory
  contract gate, `host-shell-syntax`, records at approval which commands use
  syntax the host shell will not honor. See
  `docs/knowledge/validation/gates.md`.
- Fixed: on Windows, a mission lock left by an engine that was killed is
  now recognised as stale and taken over, as on Unix. `kranz abandon` and a
  resumed `kranz run` no longer need `--force-lock` for it. The holder is
  probed by pid and by its process creation time, so a recycled pid is not
  mistaken for the engine.
- Fixed: `kranz exec` checks the Windows AppContainer host preparation
  before it creates a mission, and `kranz ready` lists a missing one as a
  host blocker. Before, the first validator found it, after planning and a
  worker had been paid for. The message now names `kranz sandbox-prepare`,
  not a script that an installed binary does not carry.
- Fixed: `kranz exec` prints its stdout line with status `ERROR` when the
  run stops on a backend or host error. Before, stdout was empty.
- Added: `kranz review-packet --json` carries `schemaVersion`,
  `missionStatus` and `nativeChecks`, the native gate results as data. See
  `docs/review-packets.md`.
- Changed: `docs/what-is-kranz.md` matches the current product (backends,
  the two validators, who merges, exit codes, the three ways to start work).
  The README documents the Windows host preparation. The 0.2.0 release plan
  at the repository root is removed.
- Added: the engine scans each feature's own commit range for secrets
  after every worker run, before the judgement turn, with the allowlist read
  from the base pinned at plan approval. On the sequential path a finding
  respawns the worker with the fingerprint, rule and location, and fails the
  feature once the respawn limit is spent. In a parallel worktree it fails
  the feature and the branch is not merged. For a dispatch-pool candidate it
  is noted on the candidate's line. The matched text is never quoted. The
  merge and `kranz exec --push` scans are unchanged.
- Changed: tickets `kranz ticket import-atlas` writes from a schema 3 bundle
  say four things more. A link into another application names the callee's
  ticket and, when there are more than one, the occurrences; when a current
  Magic Atlas lists the `facts` behind the link, the bullet also gives the
  kind of each link (call, subform program, selection program, reference)
  with the fact ids, at most 10 for an entry with the rest counted, and
  reads "names" instead of "calls" when every fact is a reference; a pair
  that is also listed as a reference link is said to be one link. A ticket
  whose program `bundle.json` marks `reached_only_through_references` says
  that no chain of calls, subform programs and selection programs leads to
  it from the root and that whether it is ever run must be checked first; a
  group where only some programs are marked names them. A ticket for more
  than one program says why they share it: they reach each other in a
  cycle. A program name that Markdown escaping would change, or that holds
  a character reference such as `&amp;`, is shown in a code span in the
  ticket body, so a backslash is no longer doubled there and the name reads
  as in the title, which still cuts a long name at 60 characters where the
  body cuts at 80.
  Schema 3 tickets with none of these read as before, and so do all schema
  1 and 2 tickets. See `docs/tickets.md`.
- Changed: `kranz ticket import-atlas` reads the `reference_kinds` and
  `facts` a current Magic Atlas writes on each reference link of a schema 3
  bundle. The "reference only" loose end then says how the program is named
  (in an expression, as the selection program of a variable no control is
  bound to, or both) and carries the ids of the `references_program` facts
  behind it, at most 10 for a link with the rest counted. A link that has
  kinds but lists no fact gives the ways without ids. A kind the importer
  does not know, or `unclassified`, is said to be that and never presented as
  a known kind. A fact id or kind that is not a plain token is counted and
  not shown. When every link of a group says something on how, the
  by-reference line points to the pairs instead of listing the ways; when
  only some do, it says so. A link that gives its occurrences and whose facts
  do not add up to them, or whose facts name another caller or callee, is
  imported and the bullet says so. Schema 3 bundles without the two fields,
  and schema 1 and 2 bundles, give the same tickets as before. See
  `docs/tickets.md`.
- Fixed: the hint printed for a parked draft now names the route that
  works (add answers to the ticket, `kranz abandon <id>`, then
  `kranz draft <slug>`) instead of `kranz plan --mission`, which refuses an
  already-approved mission.
- Fixed: the dashboard's one-call permission card stays mounted in place
  after its deadline passes (or after the engine closes it as expired),
  instead of unmounting and shifting the remaining panels and buttons
  underneath the cursor. The card's Allow/Deny buttons disable and a
  reserved status line reads "Expired — no answer was sent" with a Dismiss
  button to remove it. A card the operator already answered, or one closed
  for a reason other than its deadline passing, no longer gets mislabeled
  as expired.
- Fixed: the dashboard's Trajectory Board now pauses background polling and
  shows a "Polling paused — token required" status after an authentication
  failure, instead of parking a fresh token-prompt waiter on every poll
  tick; a "Resume polling" button re-tries once with the normal token gate
  and restarts the timers.
- Fixed: switching missions in the dashboard (back/forward, deep link, or URL
  edit) now clears the revision-request textarea, the per-question free-text
  drafts, the orchestrator composer's text and interrupt flag, and the
  standards waiver reason/expiry form, so a draft typed for one mission can
  no longer be submitted to a different one.
- Fixed: the dashboard's grant request panel now sends the `kind` and
  `requestSeq` of the exact pending request it rendered when approving or
  denying, so a stale or superseded decision is refused by the server
  instead of silently acting on a different request.
- Fixed: a Slack grant card's Approve and Deny buttons carry the sequence
  number and kind of the request the card was posted for. A click on a card
  for a request that has since been replaced is refused as superseded and
  queues nothing, even when the newer request has the same command text. A
  card posted before this change is refused the same way; use the newest
  card or the dashboard.
- Fixed: `POST /api/missions/:id/grant/approve` and `/grant/deny` accept
  optional `kind`/`requestSeq` fields and refuse the decision as superseded
  (409) when they no longer match the pending grant request, binding a
  dashboard/Slack decision to the exact request the operator saw rather than
  to any pending request sharing the same command text. Bodies without these
  fields keep today's behaviour.
- Added: `PendingGrantRequest.requestSeq` records the sequence number of the
  `grant.requested` event that parked the pending capability grant, so a
  later decision can be bound to the exact request the operator saw instead
  of matching on target text alone.
- Changed: Sentry signal intake derives its replay key only from the signed
  request body, so a delivery re-sent with a new `Request-ID`,
  `X-Sentry-Delivery` or timestamp header is refused as a replay. An accepted
  delivery is remembered for at least 24 hours on the server clock, bounded by
  the 4,096-entry in-memory cache; the 300 second timestamp window is a
  freshness check only. A restart or a full cache can shorten the window. See
  `docs/scoping/signal-intake.md`.
- Changed: `signals.sentry.apiBaseUrl`, `signals.sentry.tokenEnv` and
  `signals.sentry.allowedHosts` are settable from the global config layer
  only. A project `.kranz/config.json` that sets one is refused with an error
  naming the key, and the Sentry webhook for that repository refuses
  deliveries until it is removed. `signals.sentry.secret` stays settable per
  repository and merges with the global fields.
- Fixed: loose ends in tickets that `kranz ticket import-atlas` writes from a
  schema 3 bundle. Reference links are read from `groups.json`, counted and
  listed with caller, callee, the callee's ticket and the occurrences; a
  group whose only loose ends are reference links no longer says "none". The
  by-reference line fits a selection program as well as an expression and
  points to the group's `references_program` facts. Each loose end that is a
  fact carries its fact id, the kind of an external invocation reads as
  words ("OS command", not `os\_command`), and stored text such as a path is
  shown in a code span instead of backslash-escaped, with a note after the
  span when the text was cut at 80 characters or held a tab or line break.
  Reference links are listed ahead of the other loose ends. Entries with no
  fact id that read the same become one bullet with a count. Tickets
  imported from schema 1 and 2 bundles are unchanged. See `docs/tickets.md`.
- Changed: release builds no longer restore a Rust or npm cache
  (`.github/workflows/release.yml`), so every release artifact is built only
  from the tagged source; `scripts/check-release-workflow.py` guards this in
  CI's `supply-chain` job.
- Changed: `.github/actions-allowlist.json` now lists exact reviewed commits
  for every first- and third-party action (`github_owned_allowed` and
  `verified_allowed` both `false`, no wildcards); `scripts/check-actions-allowlist.py`
  no longer exempts `actions/*`/`github/*` at any commit or matches
  `patterns_allowed` entries by glob. An Actions update must add its new
  commit to the allowlist in the same PR, and the operator must re-apply the
  file to the repository's selected-actions setting after it changes.
- Changed: `kranz exec -f mission.md --push <remote>` now preflights the
  remote (configured, no armed local config, no `::` remote-helper URL, and a
  read-only `git ls-remote` reachability probe) before `MissionEngine::create`,
  so an unusable `--push` target is refused (exit 4, no mission created)
  before any spend rather than only after the mission runs.
- Changed: `kranz ticket import-atlas` reads Magic Atlas bundles of schema 3
  as well as 1 and 2. A schema 3 ticket says which of its `blocked-by` tickets
  the group reaches by reference only (a program an expression or an unbound
  variable names: a mention, not a call), lists the group's external
  invocations and uninterpreted operations with its other loose ends, and
  warns when the bundle was cut from an export that does not record such
  links, so its dependencies may be incomplete. Tickets imported from schema 1
  and 2 bundles are unchanged. See `docs/tickets.md`.
- Changed: a session that the model declines to carry out is recorded as a
  failed run, with a message in the event log that names the refusal and its
  category when the agent reports one. It was recorded before as a partial run
  with no report, which gave no reason for the missing report. This applies to
  backends whose result reports a stop reason, which today is Claude Code.
- Changed the orchestrator role prompt: it names the decisions that warrant
  blocking (a change to the contract, scope or cost, or something only the
  operator has) and the decisions inside an approved plan that need no
  go-ahead, and it tells the orchestrator to plan from the repository as it is
  and say so when a recorded lesson no longer matches it. The orchestrator
  prompt hash recorded on new sessions changes.
- Changed the worker role prompt: the turn limit is stated as the point where
  the engine ends the session; ordinary obstacles are to be worked through
  while the stops the prompt names are reported; the worker keeps the files its
  feature touches in good shape without changing behaviour the spec does not
  mention; and subagents are for work that splits into independent parts, not
  for reviewing the worker's own diff. The worker prompt hash recorded on new
  sessions changes.
- Wired `SgianTerminalProvider` automatically into `MissionEngine` and `runner`
  (`AcpBackend::for_mission_worker`) for `checkout`-isolated uncontained ACP
  workers when both an external `KRANZ_SGIAN_BIN` and `<repo>/.kranz/serve.grant.key`
  (`0600`) are present, binding each active worker `run_id`, skipping cleanly on
  external `worktree` checkouts outside Sgian's served root, and enforcing
  `SessionSpec.disallowed_tools` (`WORKER_DENY` and `AUTHORITY_DENY`, including
  shell `-c` subcommands and protected `.kranz` authority paths) plus
  ambiguous-display checks before presenting one-call operator consent.
- Added: `kranz queue --timing` reports how long each mission waited in the
  queue and how long it ran, which mission was running when it was queued,
  and how many approved plans declared write paths. Waiting time is recorded
  from now on; earlier missions show `-`.
- Changed: plan review in the dashboard, Slack plan cards, `plan.md` and CLI
  plan output now state when a plan declares no write paths. The planner's
  instructions now ask for `touchSet` on every plan, so expect more plans to
  declare one and more grant requests when a worker writes outside it.
- Changed: a merge no longer waits for a running mission, and a mission can
  start during a merge, when the mission works in its own worktree (the
  default). Merges still run one at a time, and a mission that works in the
  primary checkout still excludes a merge.
- Added `kranz ticket import-atlas <BUNDLE_DIR>`: imports a Magic Atlas
  program bundle as one ticket per group, with `blocked-by` following the
  bundle's group dependencies so missions run callee-first. The bundle is
  verified against `bundle.json` before anything is written, and each ticket
  carries an `mgatlas coverage` command as an acceptance hint that fails until
  every fact of the group is mapped or waived, with a second command that
  fails if `bundle.json` is no longer the file that was imported. See
  `docs/tickets.md`.
- Changed: every `kranz serve` response now forbids being shown inside a
  frame (`Content-Security-Policy: frame-ancestors 'none'`,
  `X-Frame-Options: DENY`) and sets `X-Content-Type-Options: nosniff`.
- Added `SgianTerminalProvider` (`kranz_acp::terminal::TerminalProvider`) behind
  `AcpBackend::with_sgian_terminals` for explicitly opted-in, uncontained host
  ACP sessions (`sandbox.enforce: off`, refused when combined with contained
  profiles): rotates `<repo>/.kranz/serve.grant.key` (`0600`, authority-denied,
  sandbox-masked, and scrubbed), mints RFC 2104 HMAC-SHA256-signed canonical JSON
  `ExecutionGrant`s, and routes `terminal/create|output|wait_for_exit|kill|release`
  through `sgian ctl --workspace <repo> --json grant` with one-call consent,
  scope/generation fencing, lifetime/retention budgets, verified
  `PaneObservation` projection, and fail-closed `CleanupReceipt` confirmation.
- Changed the project license from MIT to Apache 2.0. Releases up to and
  including 0.5.0 remain available under MIT. Contributions now require a
  Developer Certificate of Origin sign-off and carry the relicensing grant
  described in `CONTRIBUTING.md`.
- Changed: at most `hooks.ciDraftsPerHour` CI-failure tickets (default 3)
  are drafted per rolling hour; further failing runs get `429`. Raise it in
  `~/.kranz/config.json`; a repository's own config may only lower it.
- Changed: `gh pr create` from the dashboard runs with only the GitHub and
  network variables it needs, stops after 120 seconds, and is refused when
  the repository's git config names a program.
- Changed: the revision panel shows the diff above its buttons and enables
  Approve only once the diff has loaded.
- Changed: a Slack plan card for a mission already queued or started says so
  and offers no approve buttons. A card Slack rejects is replaced by a short
  notice pointing at the dashboard.
- Changed: workspace service names must be lowercase letters, digits, `-` or
  `_`, and cannot be `workspace`.
- Fixed: `POST /api/missions` now checks a patched `claudeBinary` the way
  the config files are checked.
- Fixed: the Gas City pack ignores receipts and state files that are tracked
  by git.
- Fixed: on Linux, sandboxed sessions can no longer see the Docker, Podman,
  containerd and system-bus sockets or the per-user runtime directory. Add a
  socket's directory to `sandbox.extraWrite` to give a tool access to it.
- Changed: a mission fails its final gate when a declared pty-script
  assertion failed in its most recent session. Before, only a missing
  transcript failed the gate.
- Fixed: stopping a session or command now also kills descendants that moved
  to their own session or process group, on macOS and Linux. A process that
  double-forks and lets its parent exit first is still not found.
- Fixed: the validator snapshot copies each untracked file through a single
  open that follows no symbolic link at the file or any directory above it.
- Changed: workspace bootstrap, readiness and data commands no longer get
  your ssh agent socket or global git config by default. Declare
  `SSH_AUTH_SOCK` or `GIT_CONFIG_GLOBAL` in the workspace contract's
  `secrets[]` and list the same name in `contractEnvPassthrough` to restore
  either. Without the git config these commands commit as `kranz gate`.
- Changed: contract-command and pty output shown to the functional validator
  is fenced as untrusted data, and the orchestrator's state digest keeps each
  item on one line.
- Changed: the plan review, ticket page, status strip and delivered panel
  show hidden and reordering characters as `\uXXXX` escapes, and the plan
  review says when a plan contains any.
- Changed: the box showing a command or invocation awaiting approval wraps
  and grows to its full height, with no scroll region, and long or padded
  text carries a size line.
- Changed: a Slack grant card offers Approve only for a short, unpadded
  target with no hidden characters; other grants are approved in the
  dashboard.
- Changed: a repository's own config file may set `orchestrator.backend`
  only to `claude`. Other orchestrator backends are chosen in
  `~/.kranz/config.json`.
- Changed: a Slack Queue button now queues only the drafted mission its card
  showed, and `kranz ticket queue --mission <id>` is refused when the ticket
  records a different mission. Both name the current mission in the refusal.
  A ticket re-drafted after the card was posted needs a fresh look first.
- Changed: a GitHub comment carrying the queue label (`kranz:fix-and-queue`)
  now queues the drafted plan only when `hooks.autoQueue` is `true` in the
  global config (`~/.kranz/config.json`). It is off by default and cannot be
  set from a repository's own config file. Without it the draft parks for
  review.
- Changed: merging a mission is refused with `base_policy_changed` when
  `.kranz/merge-gates.json` or `.kranz/secret-allowlist` on the base branch
  changed after the plan was approved. The dashboard offers an explicit
  accept step; API callers resend with the digest the refusal names.
- Changed: `kranz exec --push` scans everything the mission added for secrets
  before pushing, and refuses repository git config that would redirect or
  widen the push (`pushurl`, `push.followTags`, `push.pushOption` and
  similar).
- Changed: grants whose target would be enforced as a pattern (a written path
  containing glob syntax, a wildcard host) are no longer offered.
- Fixed: the secret scan skipped added lines that begin with `++`, and
  flagged ordinary prose after the words "basic" or "bearer".
- Fixed: `kranz config set` leaves the config file owner-only.
- Added: the wall-clock limit on an engine-run contract `command` assertion
  is configurable. A per-assertion `timeoutSecs` (1-14400) in the plan wins;
  otherwise the operator-only config `contractCommandTimeoutSecs` in
  `~/.kranz/config.json` wins; otherwise the limit stays 600 seconds. Every
  value is capped at 14400 seconds regardless of source. Validation rounds
  and the final gate resolve and enforce the same limit, and a timed-out
  command is still a critical, non-waivable `command-assertion` finding but
  its evidence says it timed out, names the resolved limit and its source,
  and validation-round evidence shows a `TIMEOUT` verdict rather than
  `PASS`/`FAIL`. The approval-time contract lint now lists timed-out
  commands on their own line, separate from author-bug suspects.

## 0.5.0 - 2026-11-08

- Added the Trajectory Board lens (`#/board` and `#/r/<repo>/board`) to the
  Mission Control dashboard: a figure-8 Apollo flight-plan 2D canvas plot,
  shared pending-ask predicates across mission panels and the fleet model, a
  deterministic scripted demo route (`#/board/demo`), and act-in-place beside
  the board reusing existing ask-owner panels without new mutation call sites.
- Retained deterministic review-effort pilot cases (`review_effort_pilot`
  example, verification harness, and execution receipts) pending human
  observations.
- Marked completed ACP qualification milestones on the roadmap and updated
  workspace, Tauri, dashboard, Even G2, and GitHub Actions dependencies with
  refreshed third-party license notices.

## 0.4.4 - 2026-11-07

- Serve the embedded dashboard by default. Filesystem dashboards require an
  explicit trusted override; pinned directory handles refuse symlinks in asset
  paths and SPA fallbacks, preventing reads outside the selected directory.
- Require read authentication for ordinary CLI serving, including loopback.
  Development browser origins require `--dev-origins`; desktop debug builds
  enable them explicitly. The health endpoint remains public.
- Apply the selected mission sandbox to local workspace bootstrap, readiness,
  clone, migrate, skew-check and reset commands. Refuse unsupported containment
  before execution. Container contracts with host-shell `disk.prune` commands
  are refused; owned Compose resource cleanup remains available.
- Include the TLS certificate and Tokio fixes already on main, and refresh
  both root-store dependencies to 1.0.11. Refresh dependency license notices.
- Backport the upstream GLib iterator pointer fix for the GTK 3 desktop stack,
  remove the unmaintained macro-error helpers, and verify the narrow vendored
  patches with source hashes, optimized iterator tests, compiler diagnostics
  tests and a full Linux desktop build check.

## 0.4.3 - 2026-10-18

- Hardened Git execution and network boundaries: disabled tag signing and GPG
  helper programs during engine-created tags, rejected leading-dash ref/tag
  names across Git operations, blocked `include.*`/`includeIf.*` and URL-scoped
  `http.<url>.*`/`remote.<name>.*` overrides before network calls, and refused
  remote-helper `::` URLs.
- Hardened sandbox, container, and validator containment: refused symlinked or
  hardlinked `target/` trees during validator snapshot warm-copy, created and
  masked absent `.git/hooks`, `.git/info`, and `.git/modules` directories under
  mount-based sandboxes, mounted common `.git` directories read-only for Docker
  worktrees, and resolved DNS targets in the egress proxy to reject loopback,
  unspecified, and link-local addresses unless explicitly allowlisted.
- Tightened URL, credential, and scrubber validation: enforced strict loopback
  URL parsing without backslashes or userinfo on `baseUrl` and hook-status
  endpoints, required `0700`/`0600` modes on isolated credential homes and
  hook-status specs, redacted full JSON secret values containing spaces, and
  prevented short placeholder words inside long alphanumeric tokens from
  suppressing secret detection.
- Hardened validator verdict parsing, live permissions, event-log high-water
  checks, `MissionHost::ask` tool/context isolation, and terminal/Markdown
  output sanitization across the CLI, server, and Slack bridge.
- Added ACP profile resource ceilings (R1), observed resource failure
  classification and session budgets (R2), and test-only qualification
  measurement scaffolding (R3), plus container socket/file denial guest receipts
  and hosted mission stack-headroom boxing.
- Updated OpenTelemetry to 0.33, `rustls` to 0.23.46, `quinn-proto` to 0.11.19,
  and dashboard/Even G2 dependencies; refreshed third-party license notices.

## 0.4.2 - 2026-09-26

- Made Sgian host-control credentials an explicit opt-in through an absolute
  helper path outside the checkout. Enforced sessions never receive them;
  bounded issuance and revocation now run off the async executor.
- Refuse invisible/control characters in live approvals and render them visibly
  in the CLI, Slack, dashboard and review packets. Deny rules now cover repeated
  wildcard suffixes, argument arrays, every supplied path and lexical traversal.
- Require external gate acceptance to cover changed source with clean tracked
  candidate bytes and normal index flags. Changed private or detected-secret
  files block acceptance; ordinary web framework and Unicode paths are supported.
- Persist bounded ACP progress batches even without permission requests, retain
  transport failures, and refuse completion with unanswered consent. Mount proofs
  run freshly for the current image and container starts use the owned ID.
- Check configured credentials across adjacent ACP text chunks; verify retained
  evidence digests before export redaction. Added offline adapter-lock receipt
  checks and refusal to run proof checkers under optimized Python.
- Keep feature-execution futures on the heap to avoid exhausting hosted mission
  runtime stacks; the full REST lifecycle has a bounded-stack regression check.


- Extract bounded ACP v1 framing and session protocol into `kranz-acp`, with a
  provider-free threaded consumer and shared conformance fixtures. Kranz retains
  permission authority, event normalization, credentials and process containment;
  filesystem, terminal and resume capabilities remain disabled.


## 0.4.1 - 2026-09-23

- Isolated expired ACP permission requests from sibling candidates, clarified
  which operator controls stop the active batch, and made fixed-profile egress
  refusals identify the grant mismatch without printing destinations.
- Filtered Docker egress now requires a recognized stable daemon version of at
  least 25.0.5 for the internal-network DNS prerequisite. Documented cache
  readability and default-bridge relay trust assumptions. Optional container
  tests distinguish an unavailable daemon from a missing CLI; explicitly
  requested proofs still fail closed.

- Updated dashboard and experimental Even G2 dependencies, rebuilt the embedded
  dashboard, and refreshed CodeQL action pins.

## 0.4.0 - 2026-09-22

- Added read-only recorded outcome reasons in the CLI, API, dashboard and
  evidence export. Explicit authentication blocks, checker findings and human
  boundaries remain distinct; ambiguous failures stay unknown. Activity-window
  counts preserve repair history and label overlapping mission populations.
  See [recorded outcome reasons](docs/outcome-reasons.md).

- Added opt-in baseline/candidate evidence using the existing contained control
  runner. Approved expectations, source and checker identities, test overlays,
  environment configuration and both receipts travel through advisory gate
  inputs, human review packets and digest-verified exports. Missing evidence
  stays unresolved; stale observations do not authorize reuse. See
  [baseline/candidate observations](docs/contract-controls.md#baseline-and-candidate-observations).

- Added a read-only human review packet in the CLI, dashboard and authenticated
  report view. It brings approved scope, candidate changes, check freshness,
  findings, explicit exceptions and pending decisions together, with references
  to their recorded evidence. Dirty edits make prior checks historical; missing
  evidence remains visible. Human packets stay outside validator inputs and
  use the existing decision controls. See [review packets](docs/review-packets.md).

- Worker runs in a repository served by a Sgian daemon now identify
  themselves there as `kranz:<run-id>`: the engine issues a write-scoped
  credential before the session, passes it as `SGIAN_CLIENT_TOKEN`, and
  attempts revocation when the run ends, including dropped worker futures. Silent when `sgian` or its daemon is absent;
  `KRANZ_SGIAN_BIN` overrides or disables the lane. See
  [Sgian coordination](docs/sgian-coordination.md). Control calls now use bounded
  process-tree supervision and an explicit environment allowlist; helper reply
  bytes are excluded from error logs. The shared scrubber recognizes Sgian client
  credentials in worker output and evidence. Failed revocation or engine death still
  requires operator reconciliation.

## 0.3.0 - 2026-09-20

- Added opt-in, qualified Claude and Codex ACP workers in pinned Linux ARM64
  Docker images on macOS/Linux ARM64 hosts. Profiles pin adapter versions,
  credential channels and egress; unsupported combinations fail before spawn.
  Existing worker defaults remain unchanged. See [ACP containment](docs/acp-containment.md)
  for the tested host/runtime combinations and setup requirements.
- Added durable one-call ACP permission decisions through the existing operator
  surfaces. Requests bind to the exact invocation, expire safely and cannot
  become session-wide or persistent grants; stale decisions cannot authorize a
  later command.
- Added content-pinned external gate evaluators with bounded JSON-RPC stdio,
  isolated evidence inputs and retained results. Initial/revised plan approval,
  milestone validation, final checks and local merge now consume these checks
  on macOS/Linux through the existing authority rules. External command-permission
  evaluators remain unsupported; the one-call consent broker owns that stage.
  Evaluator results never replace required human consent or waive engine prohibitions.
- Added stage evidence and audit exports that bind decisions to approved inputs,
  observed checks and the exact integration tree. Missing retained artifacts
  remain explicitly unresolved after cleanup; exports never replay effects.
- Hardened ACP protocol limits, cancellation, process supervision and container
  cleanup. Namespace leases bound execution after engine death, orphan processes
  are reaped without losing adapter exit status, and uncertain cleanup fails
  visibly. Container mount probes now have their own ownership and recovery
  records.
- Prevented ACP recovery ledgers from retaining session credentials, excluded
  nested private paths and PEM private keys from evaluator inputs, and corrected
  startup and multi-check gate deadlines.
- Added deterministic hostile-process and governed-mission proofs, plus bounded
  live Claude/Codex worker receipts. Live runs used scripted controllers and
  reviewers; they do not establish live model judgment or universal adapter
  compatibility. No ACP filesystem/terminal provider or Windows ACP containment
  is included.
- Fixed a Windows contract-lint timing fixture that depended on a network timeout.

## 0.2.3 - 2026-09-14

- Security: updated rustls from 0.23.44 to 0.23.45 for
  [RUSTSEC-2026-0285 / GHSA-2mjx-qc3c-rqvc](https://github.com/rustls/rustls/security/advisories/GHSA-2mjx-qc3c-rqvc),
  which corrects acceptance of TLS 1.3 handshake messages across encryption
  level boundaries. Both dependency lockfiles and bundled notices include the
  fixed version. Existing v0.2.2 installations need this rebuilt release.
- Added a reusable manual check that verifies release-archive provenance and
  executes the matching binary on all five supported native platforms.
- Added reviewed website guides for first missions, review, validation
  evidence, and optional Slack setup. Scoped the remaining ACP and external
  gate work; those roadmap items are not new runtime capabilities in 0.2.3.

## 0.2.2 - 2026-09-13

- Includes the server security fixes prepared for the unpublished v0.2.1
  candidate below.
- Fixed release verification on Linux: install and probe bubblewrap, enable
  the required user namespaces on the ephemeral runner, and use the same
  linker and disk preparation as regular CI. Enforced gates remain mandatory.
- Added a manual release rehearsal that verifies source and builds every
  platform archive before tagging; manual runs cannot publish a release.

## 0.2.1 - 2026-09-13

Tagged candidate only; no GitHub binaries or crates.io packages were published.
Release verification stopped because its runner lacked bubblewrap. The public
tag is retained, and v0.2.2 carries the corrected release workflow.

- Security: non-JSON POST bodies with no Content-Length, including chunked
  requests, now receive HTTP 415. Known-empty requests remain supported.
- Security: GitHub webhook and hook-status authentication exceptions belong
  only to their registered POST routes; similar path suffixes stay protected.
- Security: gated reads and WebSocket upgrades no longer accept mutation
  tokens in query strings. Native clients can continue using x-kranz-token.
  The dashboard exchanges its header credential at GET /api/read-token and
  sends only read authority in WebSocket URLs, including after reconnect.
  Custom browser clients must use a read token or adopt that exchange.
- Fixed: `serve` rejects empty, malformed, or duplicated read credentials
  before startup, so printed and stored read tokens match the active server.
- Added a security-review index linking historical findings, remediation,
  regression evidence, and recorded limitations.

## 0.2.0 - 2026-09-13

- Fixed Windows validator snapshots failing to replay uncommitted edits when
  mission roots use canonical paths.
- Added an experimental Even Realities G2 thin client (`apps/even-g2`) that
  renders mission status from the existing REST API and lets an operator
  approve or deny a pending grant or pick a structured question's answer,
  each behind a review screen and a separate confirmation tap. Development
  sideload only; the physical-device receipt is tracked in the
  `even-realities-g2-demo` ticket.
- Optional reviewer-independence requirements are pinned at plan approval and
  checked against recorded worker model families after backend resolution,
  fallback and retry. Unknown identities or skipped required reviewers block.
- Run records and provenance exports now identify the resolved backend;
  fallback no longer leaves the requested backend in new run evidence.

- Security: Linux sandbox private-workspace rebinds preserve Git metadata
  and shared-cache write protections while keeping authority files hidden.
- Fixed PTY validation cancellation to finish target process-group cleanup
  before releasing the mission lock. Waiting for output or blocked terminal
  input no longer delays cancellation until the script deadline.
- Fixed Linux sandbox startup racing with removal of ordinary temporary files
  from private directory views. Disappearing entries stay hidden; authority
  masks and read-only restrictions remain mandatory.
- Fixed PTY validation waiting for a timeout after its target exited. Parent
  terminal handles now close after spawning, and child programs inherit only
  the intended standard terminal streams. Continuous output yields to session
  deadline checks instead of keeping the drain loop running indefinitely.
- Fixed Windows AppContainer launches refusing every worktree after authority
  hardening. The isolated worktree's `.kranz` namespace is protected separately,
  including future files and directory renames; ordinary source files remain
  writable and removable. Protected DACL inheritance and retained handles keep
  broad LPAC grants out of that namespace and prevent Git-pointer replacement;
  overlapping launches restore the original ACLs and inheritance settings.
- Fixed retries losing earlier checkpoint commit receipts. Sequential features
  now persist their baseline and cumulative receipts before retry or resume;
  failed features with retained work cannot be mistaken for empty proposals.
- Fixed fractional costs producing event lines that failed their own integrity
  checks. New versioned seals preserve numeric bits; valid legacy seals keep
  their original interpretation and can be continued without rewriting them.
  Older binaries cannot verify the new seals.
- Fixed resume discarding uncommitted integration repairs. Retained worktrees
  are validated and reused; unexpected repositories, branches, and symlinks
  are refused without deleting their contents.
- Fixed secret redaction corrupting escaped JSON decisions and transcripts.
  Redaction preserves JSON structure and duplicate-key rejection.
- Fixed secret-rule labels being mistaken for bearer credentials and hiding
  source paths in redacted finding diagnostics.
- Fixed full-file Python secret scans interpreting conditional-block colons as
  credential assignments; following real credentials remain detectable.
- Fixed double-counted Claude streaming costs: new result events carry each
  turn's incremental cost while retaining the provider's raw cumulative value.
  Existing event logs are not rewritten; their historical estimates may be inflated.
- Fixed Ctrl-C handling for `exec`, `run`, and `work`: native agent sessions
  terminate their process groups when cancelled, while mission logs remain
  available for resume.
- Sandboxed workers now stop retrying denied Git metadata writes and leave
  tested changes for the engine's reviewed, secret-scanned checkpoint.
- Fixed the acceptance rehearsal to verify the delivered branch in a detached
  worktree and to support an existing authenticated Claude Code installation.
  It now preserves failed fixtures for resume and independently verifies the
  final CLI against a fixed HTTP contract.
- Security: webhook comment triggers require an explicit GitHub user allowlist;
  workflow failure triggers refuse fork-owned branches.
- Security: engine diffs disable external programs and text converters, custom
  merge drivers fail closed, and protected Git handles refresh after workers.
- Security: sandbox authority directories hide future and rotated credentials,
  sibling mission metadata stays protected, and validator cache copies refuse
  links and special files.
- Fixed macOS Cursor private Keychain seeding, legacy migration, lock/unlock
  verification, and rejection of injected passphrase commands.
- Fixed container gate launch and timeout cleanup to preserve the host runtime
  context without forwarding ambient secrets or client proxy credentials.
- Updated the yanked `chacha20` dependency to 0.10.2 in both lockfiles.

- Security: authenticated the mission control inbox and the event log so an
  agent process with repository write access can no longer forge operator
  consent, roll a mission back past a denial, or patch consent-bearing config
  at runtime (adversarial audit 2026-09-01, C1 and H6).
- Security: repository-provided `.kranz/config.json` can no longer name the
  agent binary, an ACP program, a pack directory, an ambient-secret
  passthrough, a remote model endpoint, or a containment escape; those keys are
  operator-only. The sandbox now write-denies the authority files it already
  read-denied, on all three tiers (H1, H2, H11).
- Security: engine-side git handles are hooks-disabled by default, workspace
  bootstrap commands and backend version probes run with a cleared
  environment, and the macOS gate profile no longer grants the operator's own
  terminal device (H3, H4, H5, H7). bubblewrap sessions now unshare pid, ipc,
  uts, and cgroup namespaces and start a new session (H8).
- Security: those git handles also neutralize the credential helper, ssh
  command, editors, and transport hooks a repository's own config can name.
  Network operations (`kranz exec --push`, the mission-branch probe) keep the
  operator's global git config in force, so a credential helper, an
  `insteadOf` rewrite, or an `http.proxy` in `~/.gitconfig` still applies —
  and they refuse to run at all when the repository's own config (including a
  linked worktree's `config.worktree`) carries a credential helper, an ssh
  command, a URL rewrite, or a transport hook, naming every offending key.
  Remove such a key from `.git/config` to push.
- Security: Claude sessions launch with `--setting-sources user`, so a
  repository's `.claude/settings.json` hooks and `.mcp.json` servers no longer
  execute inside worker sessions (verified against Claude Code 2.1.220).
- Security: agent-authored text is stripped of terminal control sequences
  before it reaches the operator's terminal, including the plan approval
  screen; Slack posts escape every agent-authored field (H9).
- Security: validator verdict parsing requires the JSON to be the whole reply
  or the sole fenced block, and duplicate verdict ids fail the assertion
  (H10). Container sessions no longer mount the credential-bearing Cargo
  root; the codex scratch credential seed is created 0600 (H12, H13).
- Security: evidence bundles scrub artefact bytes, lesson and review-artifact
  provenance compare committed bytes rather than the working tree, ticket
  prose cannot set the task class, and server file reads refuse symlinks
  (H14).
- Security: the global kranz directory now honours `KRANZ_HOME`; the
  authority key, seal floors, high-water marks, and control marks live
  under it, outside every repository, and keys minted for temporary
  repositories are pruned automatically.
- Security: workspace gate commands see a contract-declared secret only when
  the operator's `contractEnvPassthrough` also names it; container sessions
  run as the operator's uid with all capabilities dropped and a pids limit.
- Upgrade note: stop every running kranz process before installing this
  version. The first sealed acquire records a seal floor for each mission, and
  a pre-seal binary appending above it makes that mission's log unreadable.
- Added `docs/reviews/adversarial-audit-2026-09-01.md`, the consolidated
  audit with the seven per-surface source reports and the two follow-up
  reviews of the fixes beside it.


- Prepared the repository's security, contribution, release, and supply-chain
  controls for public distribution.
- Expanded Kranz from its original three CLI integrations to additional
  worker and validation backends, including Kimi, Cursor, ACP, and local
  OpenAI-compatible inference.
- Hardened validator isolation, gate-command sandboxing, credential handling,
  mission-path filesystem operations, authorization, and audit evidence.
- Added first-class macOS, Linux, Docker, and Windows AppContainer containment
  evidence, including fail-closed validation and gate execution.
- Added multi-repository hosting, dashboard routing, Slack operation, knowledge
  refresh, release evidence, and clean public-distribution automation.

## 0.1.0 - 2026-07-04

Private preview. The historical binaries predate substantial security and
correctness hardening and are not a supported public distribution.
