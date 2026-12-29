---
state: done
state-note: Operator selected D-X3 for design on 2026-12-29 UTC. Signing implementation remains deferred.
title: "Operator key: scope a two-class signing design and record the decision"
priority: 2
schedule: once
---

## Decision

The operator chose [D-X3, separate operator and tool keys](../../docs/scoping/operator-key-two-class-design.md)
on 2026-12-29 (UTC). The operator confirmed repository opt-in, personal
key enrolment, local signatures for human decisions and local
countersignatures for remote requests. Implementation remains deferred.
Both software-key interoperability checks are recorded there. No physical
security key was exercised. Signing remains outside v0.8.0.

Follow-up work covers [enrolment](operator-key-enrolment.md),
[signed decisions](operator-key-signed-acts.md),
[tool signatures](tool-key-evidence-signing.md) and
[offline verification](offline-evidence-verification.md).

## Goal

Decide whether kranz should separate human approval authority from the key
that seals the event log, and write the design that the decision needs. The
proposal to evaluate is two key classes: an operator key that signs the acts
that are human by definition, and a tool key that signs mechanical output.
The output is a scoping document under `docs/scoping/` with the D-X decision
recorded, plus follow-up tickets for whatever is approved. This ticket ships
no engine behaviour.

## Context

What the source does today, checked 2026-12-27:

- Each repository has one authority key at
  `<global kranz dir>/keys/<repo fingerprint>.key` (`paths::authority_key_path`):
  32 random bytes, directory `0700`, file `0600`, minted on first use
  (`paths::load_or_create_authority_key`).
- That key is an HMAC-SHA256 secret with two jobs. It MACs every line of
  `events.jsonl` (`event_log.rs`), and it authenticates the control inbox
  (`control.rs`), whose commands include grant approval and denial, plan
  revision approval and rejection, permission resolution and config change
  (`ControlCommand` in `types.rs`).
- Protection is by placement. The key sits in the sandbox's
  authority-read-deny set (`sandbox::authority_read_deny_paths`) and, when
  the sandbox is off, behind the agent CLI's own deny rule
  (`permissions::AUTHORITY_DENY`), which is cooperative.
- An approval carries a `live_permission::Actor`: `Policy`,
  `LocalRepositoryAuthority`, `LocalMutationCapability` or `SlackUser`.
  `approve_plan_as` and the merge audit (`merge.rs`) take one. These are
  attributions made by the calling process, not signatures.
- Approvals arrive from the CLI, from the dashboard and REST API through the
  serve mutation token, and from Slack. Only the CLI runs where a local key
  or hardware device is.
- Other HMAC secrets exist and are out of scope unless the design says
  otherwise: the webhook secret (`hooks.rs`), the signal ledger seal
  (`signals/ledger.rs`) and the repo-local Sgian grant key
  (`sgian_terminal.rs`). The document must state which key each uses.
- The workspace has `sha2` and no asymmetric signature crate. No code calls
  `ssh-keygen` or talks to a hardware key.

What this leaves open:

- An HMAC can be verified only by a holder of the key, and every holder can
  forge. An outside reader of an evidence bundle cannot check an approval
  without being able to manufacture one.
- Because one key does both jobs, any process that can seal a log line can
  also sign an approval. The log cannot show that a person decided.
- A process running as the operator's OS user, outside any sandbox, can read
  the key file.

Two tickets depend on this decision: `in-toto-evidence-attestation` (who
signs the Statement) and `delegated-plan-consent` (what credential authors a
standing consent).

Technical facts to confirm from primary sources before the design relies on
them. Each is reported by earlier research and not yet tested here:

- `ssh-keygen -Y sign` produces a detached SSHSIG signature bound to a
  namespace string, and works with FIDO-backed `ed25519-sk` keys that require
  a touch.
- A FIDO `sk` key cannot sign unattended and cannot emit a raw Ed25519
  signature, so it cannot produce a standard DSSE signature.
- An SSHSIG verifier must check the user-presence and user-verification
  flags on each signature itself. Reports from 2025 and 2026 describe
  ambiguity around the `verify-required` option.
- The `ssh-key` crate verifies `sk-ed25519` signatures and cannot sign with
  a FIDO key. `ed25519-dalek` uses the same `sha2` major version as the
  workspace.
- Platform keystores may be limited to P-256.

## D-X operator decision

- **D-X1, keep one HMAC key.** Document the limits above in
  `docs/knowledge/decisions/inviolable-invariants.md` as accepted residuals.
  No new authority model.
- **D-X2, one asymmetric software key.** Replace HMAC approval signing with
  an asymmetric key held in a file or an agent. Approvals become verifiable
  by outsiders. A same-user process can still use the key.
- **D-X3, two key classes (recommended by the ticket author).** A hardware
  operator key with touch signs human acts. A software tool key signs
  mechanical output. The log records which class signed each act. A
  software operator key is allowed and labelled as the weaker class. The
  HMAC key keeps sealing log lines.

Sub-decisions to record with the main one:

- Whether an operator key is required or opt-in, and per repository or per
  operator.
- Which acts must carry an operator signature.
- What an approval from the dashboard, Slack or another remote surface
  becomes.

## Scoping questions the document must answer (for D-X2 and D-X3)

- **Act inventory.** List every human act and the key class it needs. The
  starting list for the operator key: plan approval, merge, plan revision
  approval, grant approval, Flight Rule waiver, consent-class config change,
  standing-consent authoring, and redaction or deletion of recorded
  evidence. State which of these may ever be signed by the tool key, and
  why not.
- **Signed payload.** What each signature covers. The starting position is a
  domain tag per act type, the mission id, the digest of the exact object
  decided (plan digest and pinned base SHA for a plan approval, the tested
  integration commit for a merge), and the log position as the chain hash
  the act follows. State how single use is kept, given the control mark
  that already orders control files.
- **One merge signature.** Whether the merge act signs one payload naming the
  merge commit, the evidence manifest digest and the final log chain hash,
  so a single touch binds all three.
- **Enrolment.** How a public key is enrolled, where its fingerprint is
  recorded inside the sealed log and outside the repository, and how a
  reader of an exported bundle learns which key to trust. Name the trust
  model plainly, for example trust on first use.
- **Rotation, loss and revocation.** What happens to open missions and to old
  logs when a key is rotated or lost. Old signatures must stay verifiable.
- **Downgrade.** A floor, like the existing seal floor, after which an
  unsigned or tool-signed human act is refused, so an attacker cannot fall
  back to the weaker path.
- **Remote surfaces.** An approval clicked in the dashboard, Slack or the
  glasses client cannot touch a device on the engine host. Choose between
  recording it as a distinct weaker class, holding it until the operator
  countersigns locally, and browser-side signing. State the effect on
  `kranz serve` unattended use.
- **Headless paths.** How `kranz exec` and `kranz work` behave when an act
  needs an operator signature and nobody is present. The starting position
  is fail closed for anything in the act inventory, with `kranz exec`
  recorded as its own source.
- **Child process containment.** If signing shells out to OpenSSH, how that
  binary is admitted as a non-agent child under the `env_clear` rule
  (`agent_env.rs`), and how an agent socket or key file is kept unreachable
  from every prompt-injectable child, sandboxed or not.
- **Verification.** In-process verification against shelling out, the
  dependency each needs, and the `deny.toml` audit impact. The verifier
  checks presence flags and the namespace itself.
- **Algorithm agility.** Whether the approval verifier accepts more than one
  algorithm from the start, so platform keystores can be used later.
- **Tool key.** Custody, scope and lifetime of the software key. What it may
  sign: the attestation envelope, log checkpoints, decision records derived
  from a standing consent. What it must never sign.
- **Relation to the HMAC seal.** Whether the per-line MAC stays as local
  integrity. Whether signed checkpoints over the chain hash replace or add
  to it. Old logs must keep verifying.
- **Contract files.** Every new field in `events.rs` and `types.rs` is
  additive, with `#[serde(default)]`, a `contractChangeRequest` and old-log
  fixtures. `Actor` gains variants or a signature field. State which.
- **Operator cost.** Count the touches in a typical mission and in a backlog
  drain. State how the design avoids training the operator to touch without
  reading, and how `kranz outcomes` grant-latency and rubber-stamp figures
  use the new signal.
- **Platforms.** macOS, Linux and Windows behaviour, and what happens on a
  machine with no hardware key.
- **Offline verification.** Whether a standalone command verifies an exported
  bundle's approvals with public keys only, and what verdicts it returns.
- **Threat table.** For each design option and each adversary (a sandboxed
  child, a process running as the operator outside the sandbox, the operator,
  an outside reader with the bundle), state who can forge an approval, forge
  a log line, truncate, reorder or rewrite. Record what no option fixes: a
  same-user process or the operator can always destroy evidence.
- **Invariants.** List each invariant touched in
  `docs/knowledge/decisions/inviolable-invariants.md`, especially "The
  consent substrate is authenticated, and its key lives outside the repo",
  and state whether it holds unchanged, is restated, or needs an
  operator-approved amendment.

## Out of scope

Any implementation, external timestamping, transparency logs, witness
cosigning, the standing-consent design, the attestation predicate, and
changes to the webhook, signal ledger or Sgian grant secrets.

## Acceptance hints

- `docs/scoping/operator-key-two-class-design.md` exists, answers every
  question above, includes the threat table, and records the D-X decision
  and sub-decisions with the date and the operator as decider.
- Each technical fact listed under Context is marked confirmed, with its
  primary source, or refuted. Two interoperability checks are run by hand
  and their commands and results recorded in the document:
  - sign and verify a payload with `ssh-keygen -Y sign` and `-Y verify`
    using a software key, and with a hardware `sk` key if one is available,
    noting the presence flags seen;
  - whether a standard attestation verifier accepts a key-signed DSSE
    envelope whose subject is a `gitCommit` digest.
- If D-X2 or D-X3 is chosen, implementation tickets exist for enrolment,
  signed approvals with the downgrade floor, the tool key, and offline
  verification, each with its `contractChangeRequest` named and an
  anti-vacuity test gate in the capture-and-check form from AGENTS.md
  rule 5.
- The dependent tickets `in-toto-evidence-attestation` and
  `delegated-plan-consent` are updated to cite the decision.
- If the operator chooses D-X1, the document records the accepted residuals
  and the ticket closes with the reason.
- Documentation gates pass. No engine source changes land under this ticket.
