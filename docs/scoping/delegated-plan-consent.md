# Who approved the plan?

## D-X decision

On 2026-12-29 (UTC) the operator selected **D-X1, approval provenance only**,
for v0.8.0. Record how each plan entered the approved state and the authority
the caller exercised. Keep the existing rejection of `Actor::Policy`.
Neither standing plan consent (D-X2) nor standing merge consent (D-X3) is
approved. Even a shadow matcher would need a separate decision.

The [implementation ticket](../../.kranz/tickets/approval-source-provenance.md)
owns `CCR-plan-approval-source`. The
[operator-key decision](operator-key-two-class-design.md) selects separate
operator and tool keys for future work. This release does not sign approvals.

## What an approval means

A ticket draft can commit its plan and emit `plan.approved` **before** anyone
has reviewed it. The ticket can still be waiting in Review. A later decision
to queue or start it neither changes that event nor proves who read the plan.
The [draft pipeline](../../crates/engine/src/draft.rs) and
[approval path](../../crates/engine/src/orchestrator.rs) must keep those
decisions separate.

The new optional `plan.approved` payload field `approval` carries `source`
and `actor`. The source names the path that committed the plan. The actor
identifies the capability or authenticated account used there. The CLI, drafts and `exec` act
with local repository authority, including when the draft is triggered by a
hook. The API uses the local mutation capability. Slack reports the verified
user. A source never authorizes a call.

| Source | What the record establishes |
| --- | --- |
| `interactive` | The CLI or TUI received an affirmative answer. CLI input can be piped. |
| `api` | The mission host accepted an explicit request with mutation authority. A dashboard and a script can use the same credential. |
| `slack` | The authorized Slack action supplied a named account. A card must still match the parked plan. A slash approval has no card binding. |
| `exec` | The headless command accepted a ready plan, including for `--enqueue`. An underspecified or wrong plan still stops execution. |
| `draft` | Drafting committed a plan for later review, including a remote draft without queue consent. |
| `draft-enqueue` | The caller requested drafting and queueing together, as with `kranz draft --yes`. |
| `github-auto-queue` | The authenticated GitHub trigger passed both the operator's global `hooks.autoQueue` opt-in and the queue-label check. |
| `repository` | A library caller used the repository approval API without a more specific route. |

Source and actor come from the trusted calling path. A posted plan, ticket
field, button value, queue record or current configuration cannot supply
them. The engine carries the same actor through external approval checks.
Neither a local capability nor a Slack account establishes that a person
read the plan. An automation wrapper can still invoke an interactive path.
This distinction also matters when a shared account records an agent's
actions. [Who Approved This?](https://arxiv.org/abs/2610.28683)

Keep a legacy event's missing field absent when serializing it. Show its
origin as unavailable. Never backfill from the mission goal, queue timing
or current owner. Link the source to the original approval sequence in the
provenance chain, review packet and evidence bundle. A later revision
retains its own sequence and cannot inherit the original approver. Derived
reports need the actor class only. Treat the sealed event stream as
sensitive even after secret redaction.

Report plan approvals by source in `kranz outcomes`. There is no reliable
measure of time spent reading a plan. The existing
[grant latency calculation](../../crates/engine/src/outcomes.rs) pairs a
grant request with its later grant decision. It already excludes plan
approvals. Keep the rubber-stamp flag limited to approved grants with
measurable latency, including real grants during headless missions.
Never count an automatic approval as a human intervention or a zero-second
review.

## D-X2 design if reconsidered

The following limits are a proposal for a future decision. Kranz has no
standing-consent store or matching path in v0.8.0.

### Who may delegate

An operator would enroll a hardware-backed key locally and sign the exact
consent revision, repository identity and predecessor digest. Require
verified user presence and enforce the enrolled key's policy whenever an
operator creates, widens, renews or resumes a consent. A tool key could
attest that an evaluated decision followed a signed grant. Neither it nor
the repository HMAC could author a grant.

Keep immutable revisions under the operator's global Kranz directory,
outside all checkouts and worktrees. Reject overlapping paths, links and
unsafe ownership. Only a local operator command could author one. Deny
repository configuration, mission controls, Slack, API and webhook writes.
Check each signature against an independently enrolled key and reject any
planted or superseded revision. Maintain a high-water mark, revocation list
and usage counts separately from the repository HMAC. An activation design
must prove these records cannot be rolled back. Fail closed on loss,
rollback, conflicting writers or uncertain time.

Before admitting a backend, demonstrate that an isolated child cannot read,
write, replace or rename the store, its ancestors, the signer or its socket.
Use private fixtures on every admitted host, including credentials created
after the child starts. Require enforced containment throughout. Missing
proof, a cooperative-only sandbox or access to the signing channel rules out
delegation. File modes alone cannot establish human authorship against
another process running as the operator.

### What may match

Each revision would bind an id, revision number, content digest, author key,
repository, creation and expiry times, use limit and spend window. Compare
only fixed fields derived by the engine. Require an estimate ceiling, exact
task class, local ticket origin, literal repository-relative path prefixes,
approved backends and enforced sandbox profile. Reject empty or ambiguous
touch sets, paths outside the prefixes, patterns whose containment cannot be
proven and any missing or indeterminate input. Never evaluate model prose,
general expressions or a risk score.

Intersect each revision with a tool-wide ceiling. The stricter limit or deny
wins. A mission cannot amend either. Apply restrictions and revocation
immediately to new uses, retaining the old revision as history. Any increase
requires fresh authorization. This follows the ceiling and attenuation ideas
in [IAM permissions boundaries](https://docs.aws.amazon.com/IAM/latest/UserGuide/access_policies_boundaries.html),
[UCAN](https://github.com/ucan-wg/spec#attenuation) and
[Biscuit](https://www.biscuitsec.org/docs/why-biscuit/).

Exclude remote and signal-triggered tickets, mid-mission revisions, requests
for command or egress grants, `skipScrutiny`, a required Flight Rule MUST
waiver, and changes to policy, consent, tests, checks, workflows or gate
definitions, including `.kranz/merge-gates.json`. Preserve the separate
[signal intake decision](signal-intake.md). Neither `exec` nor
`hooks.autoQueue` would count as a use of a standing consent.

### Approval, execution and revocation

1. Under a single writer lock check identity, current revision, expiry and
   suspension. Reserve one use and the full per-mission budget against a
   rolling spend cap, counting other reservations. Require a unique match.
   If a check fails or capacity is exhausted, wait for a human. Reconcile
   interrupted reservations from the sealed decision before releasing them.
2. Pin the signed consent id, revision, digest, evaluated inputs, limits,
   plan digest and base SHA to the approval event. A future
   `Actor::StandingConsent` would need its own contract review and a narrowly
   scoped engine-only constructor. Never generalize the policy principal
   or let other controls accept this actor.
3. Allow immediate local revocation by id. Recheck the live revision and
   limits at queue claim and before worker launch. Hold revoked, narrowed,
   superseded, expired or suspended queued work for fresh review. A running
   mission keeps the pinned approval and base. Its limits and ordinary stop
   controls remain in force.
4. Treat estimates as screening only. Require an enforceable aggregate
   budget across retries, validators and parallel sessions. Bound each spend
   before launch and stop on exhaustion or lost metering. Today's per-session
   limits alone cannot guarantee that bound. Check actual changes against
   both the approved plan and the signed prefixes using
   [the contract sweep](../../crates/engine/src/contract_sweep.rs). Block on
   drift, including deletions and both ends of renames. Keep independent
   review and final gates bound to the tested candidate.
5. Escalate grants, questions, revisions and waivers to a human or fail
   closed under the [headless rules](../../.kranz/tickets/headless-grant-request-fails-fast.md).
   No match may supply a second form of consent.

### Evidence before any activation

Start with zero delegated approvals. If separately authorized, run a
read-only comparison for one narrow class for at least 30 days and 20
completed, individually reviewed cases, whichever takes longer. Record
every match, rejection and uncertainty with the inputs, rule revision,
reason, actual decision, checks, candidate, costs and later outcome.
Shadow decisions cannot enqueue, approve or reserve real capacity.

Require the operator to review false matches, missed hazards, actual costs,
scope changes, review interventions and escaped defects before signing an
activation. No elapsed period activates a class. Require re-authorization at
expiry, after 20 uses or after 30 days, whichever comes first. These are
proposed review thresholds. The model draws on
[standard changes](https://community.peoplecert.org/public/clubs/itil/blogs/the-friday-5-pm-change-committee-2026-10-07)
and [review by change class](https://www.redhat.com/en/blog/when-coding-agents-outpace-code-review-framework-earned-autonomy).

Suspend the class on a failed mission, validator tamper, out-of-contract
write, blocked merge gate, linked escaped defect or later revert. Require a
fresh operator revision to resume. Record class and revision in the review
packet, bundle and dashboard. Show per-class outcomes separately from
explicit decisions, shadows and grant timing.

Activation would also require future work on `worker-test-tamper-detection`
and `held-back-acceptance-checks`. These are proposed ticket names.
[Advisory negative controls](../contract-controls.md) and validator
snapshots alone cannot establish that a worker preserved test coverage or
that the worker never saw independent acceptance checks.

## D-X3 limits

A future merge delegation would need its own signed, single-use authority
for the exact integration commit. Require a completed mission, every
assertion passing, green gates from the current base, no unresolved finding,
no waiver and no stale base. None may be relaxed. Any change of inputs
invalidates the decision. A merge consent can never authorize a push.
Merge stays a separate human action today.

## Invariants

The [standing invariants](../knowledge/decisions/inviolable-invariants.md)
hold unchanged under D-X1.

| Invariant | Consequence |
| --- | --- |
| Authenticated consent outside the repo | Reports observe decisions. The existing key, control inbox and mutation checks retain their roles. Delegation would need an approved amendment defining a separate authority. |
| One-call consent never widens mission policy | No approval source answers a permission, grants a capability or changes policy. |
| Pinned base SHA and independent reviewers | Attribution travels with the original event. Neither the pin nor reviewer requirements change on replay or fallback. |
| Append-only, sealed, redacted log and additive contracts | One writer records the optional field. Earlier bytes, seals and missing values stay intact. |
| Sandbox, authority paths and worktree isolation | No new child access or writable authority store. The primary checkout retains its existing protections. |
| Hardened Git, delivery and local push policy | Existing delivery and merge checks still run. No consent grants push authority. The explicit `exec --push` handoff is unchanged. |
| Full workspace gates | The implementation ticket requires all four gates and pre-change fixtures. |

The controls in [configuration surface 7](../config-composition.md)
remain in force. The [positioning decision](../knowledge/decisions/positioning-governance-evidence-layer.md)
limits this work to accountability for decisions.
