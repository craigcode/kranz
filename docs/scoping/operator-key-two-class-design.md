# Who signs a Kranz decision?

## D-X3 · Operator decision, 2026-12-29 UTC

The operator chose two key classes for the design. An operator key signs an
exact human decision. A separate tool key signs exported evidence and log
checkpoints. The existing repository HMAC stays in place. **0.8.0 ships
the design and an unsigned Statement.** Neither a signature requirement
nor a signing key is deployed by this decision.

**Approved signing policy for future implementation.** Each repository
opts in to strict signing separately. Each operator enrols their own key.
A human decision requires a local operator signature. Remote requests
stay pending until an enrolled operator countersigns locally.

Under this design each repository pins its minimum assurance. A software
operator key has a distinct, weaker label. A repository requiring hardware
never falls back to software.

[Delegated consent](delegated-plan-consent.md) records where the request
came from. A valid signature would additionally establish which enrolled
key authorized the act. Neither a local account nor a device touch proves
that someone understood the change. Standing approvals and automatic
merges remain out of scope.

## Which acts require the operator?

Inside a signed repository each row requires a fresh operator signature.
The tool key has **no** authority over these rows. It may report their
outcomes even when they were refused.

| Decision | Exact object reviewed and bound to the signature |
| --- | --- |
| Approve a plan, including a parked plan | Reviewed plan digest, pinned base SHA, policy and standards pins, budget and isolation settings |
| Approve a revision | Prior approval, revision number and proposed replacement digest, with the original base and reviewer policy intact |
| Grant a capability or permit one invocation | Pending request sequence, kind and exact target or command digest. For ACP include the request ID, option, binding digest, session and deadline |
| Waive or manually attest a Flight Rule, or accept a gate exception | Rule, revision, verdict, candidate, pinned manifest, affected diff, reason digest and expiry where applicable |
| Merge or accept changed base policy | Live base, validated mission tip, tested integration commit, accepted policy, gate receipts and evidence snapshot described below |
| Author or expand policy | Prior and next config digests for consent, spend, queue overrides, egress, admission and isolation. Include signal proposal consent, trace binding and each explicit dependency override |
| Enrol, rotate or retire keys, change trust policy | Prior policy digest, public key, class, purpose, scope, successor and effective position |
| Abandon or destroy evidence | Exact affected mission set, destructive action, prior manifest digest and reason. A clean confirmation or force flag alone cannot authorize this |
| Author standing consent, if separately approved later | Hardware only. Exact class, bounds, duration, policy and suspension conditions |

Human denials and revision rejections claimed as signed decisions bind the
same request and the negative answer. Automatic refusal, safety stops,
revocation freezes and expiry can always stop work without waiting for a
key. A message, question answer, request for changes, pause or routine
resume within existing authority stays under the authenticated control
channel. None widens consent. A ticket queue operation schedules work
within prior authority and cannot stand in for plan approval. A new spend
or authority override requires its own signed decision. Existing redact-at-write
and bounded build-cache reclamation continue automatically. There is no
permission to rewrite historical events. Destructive cleanup needs a
receipt outside the deleted evidence.

## What is signed?

Use a versioned, bounded, deterministic encoding of the reviewed fields
with explicit lengths and types. Store the exact bytes and algorithm
version for offline verification. Each act has its own SSHSIG namespace
(e.g. `kranz.plan.v1`, `kranz.merge.v1`) and matching domain inside the
payload. Bind repository ID, mission ID, action and decision, principal,
source, key ID and class, policy generation, object digest, previous
verified chain hash and sequence, expiry and a fresh single-use challenge.
Bind the exact control filename where applicable. For repository-wide acts
use an explicit repository scope and the prior policy journal position.
Use typed, scrubbed data only. Reject ambiguous encodings and requests
whose reviewed meaning would change on redaction. Never put a credential
or a raw secret-bearing command in proof metadata.

Under the writer lock, revalidate policy, actor, current request, bytes,
deadline, chain position, writer generation and signature **before** use.
Retain the outer control HMAC. The existing [control mark](../../crates/engine/src/paths.rs)
accepts some out-of-order arrivals within ten minutes. It cannot by itself
make a signature single-use. Durably reserve the challenge outside the
repo, append and sync an authenticated acceptance binding that challenge,
then apply the effect and acknowledge the control. On restart, reconcile
the reservation against the sealed log and the observed effect. Refuse
replay, stale positions or ambiguous recovery. Never retry an uncertain
ACP effect. A changed chain requires fresh review.

### One merge touch

After gates run, freeze a pre-merge bundle at the last verified event.
Preserve its exact manifest and log prefix. Sign the tested integration
commit, mission tip, live base, policy and gate receipt digests, SHA-256 of
that manifest and final hash and sequence **of that prefix** in one act.
The [merge path](../../crates/engine/src/merge.rs) must recheck the pins
and advance only to the tested commit. Record the outcome separately.
A signature authorizes an attempt. It cannot attest that the ref moved.

A manifest containing the approval itself cannot be signed this way.
The later tool checkpoint binds the post-merge log and final export to
the approval receipt and the preserved snapshot. Verification recomputes
both commitments and distinguishes an authorized attempt from a completed
merge. A reader missing the snapshot must see incomplete evidence.

## Enrolment, continuity and recovery

1. In a trusted local session, verify the operator fingerprint and device
   class independently, demonstrate possession and pin a repository ID.
   Require hardware attestation against an accepted root or independently
   verified hardware provisioning before labelling a key hardware. A key
   algorithm string alone is insufficient. Keep distinct operator and tool
   public keys. Refuse key reuse across classes.
2. Pin a public policy outside the checkout in an operator-controlled
   store, alongside a protected repository registration and monotone
   policy generation. Record key fingerprints, allowed purposes, required
   flags, activation points, successor/recovery keys and revocations. Bind
   the active generation and fingerprints in each mission's sealed log.
   The trust model is explicit pinning. Readers receive the initial
   fingerprint, minimum policy and latest trusted checkpoint by a separate
   channel. Bundle copies are hints, never trust roots.
3. Install a signature floor for future missions and the next sequence
   in each open mission before accepting further decisions. Freeze pending
   approvals during migration. Keep a signed registration and floor in
   independently protected storage so removal of checkout files or a local
   key cannot look like first use. Missing, rolled-back or inconsistent
   state blocks protected work. The same check applies to every writer,
   including recovery. Restrict use of older binaries at the host boundary.
   Signatures cannot force an unrelated Git client to obey Kranz.
4. Rotate by signing the successor policy with the current key and proving
   possession of the replacement. Freeze in-flight requests and reissue
   under the new generation. For loss, require an independently pre-enrolled
   recovery key. Without it stop, establish a new root explicitly and
   report the break in continuity. Never lower the old floor. Preserve
   public key history and effective sequence ranges. Verify older proofs
   under the policy then in force. Flag disputed intervals after compromise
   separately from mathematical validity. A local clock cannot establish
   when a compromise occurred.

## Remote, headless and local operation

The dashboard, REST API, Slack and glasses submit authenticated requests.
The host returns a pending decision, preserving the original source and
actor separately from the local signer. A trusted local display shows the
exact diff, authority delta, cost, target and expiry. Recheck those bindings
on countersignature. Timeout, cancellation, lost connection to a live
permission request or drift closes it. The service may keep observing
and executing already approved work unattended.

Drafting may record a plan for review. An automatic `plan.approved` event
is never sufficient to exercise operator authority. Enrolled repositories
require a separate signed review of that exact plan before the queue or
execution can consume it. Never relabel the original draft event.

An enrolled `kranz exec` invocation has its own source and fails before an
unsigned approval or spend. `kranz work` may drain previously authorized
items but parks at the first missing signature for each mission. A webhook,
label, token, queue entry or tool signature supplies no human approval.
Outside enrolled repositories the existing behaviour and its provenance
remain unchanged.

A hardware-backed plan plus merge costs two confirmations. One grant
and a revision bring that to four. Ten missions with no extra acts cost
twenty confirmations, ten of them already complete if the plans were
approved before the drain. Do not batch unrelated prompts. Show the
decision before requesting presence, expire prompts promptly and suppress
duplicate notifications. Split `kranz outcomes` by source, signed class and
decision type. Track request-to-decision and device waiting separately.
Report sample counts and keep tool decisions, legacy unknowns and remote
requests awaiting confirmation out of human latency and rapid-approval
rates.

## Key custody and implementation boundaries

- A trusted local signer owns the device handle. Admit a pinned OpenSSH
  executable controlled by the host administrator as a non-agent child.
  Use direct argv, `env_clear`, a trusted working directory, bounded I/O, a private
  prompt channel, timeout and process cleanup. Select the key and namespace
  from policy. No shell, ambient agent, repository helper, user-supplied
  provider, askpass program or forwarded descriptor. Return only a detached
  signature. Verify it independently before accepting it.
- Separate signing custody from every worker, validator, gate and
  prompt-injectable client. Use a distinct OS account or a separately isolated
  signer with authenticated, purpose-limited IPC. Deny read, write, rename,
  handle inheritance, device access and socket access across all enforced
  profiles. No key path or endpoint in passthrough, logs or mounts. For
  unsandboxed children require separate OS identities and device/IPC ACLs
  or refuse signing-capable operation. Same-user file permissions alone
  cannot enforce this. Extend the [containment proofs](../knowledge/validation/child-containment.md)
  before enabling a platform.
- Use a dedicated software Ed25519 tool key per repository and generation.
  Generate and retain it outside the repository in the isolated signer,
  open only for an approved operation and clear transient private material.
  Rotate and retire under operator policy. Permit only a schema-checked
  DSSE Statement, an exact chain checkpoint or, if separately authorized,
  a mechanical record of applying standing consent. Reconstruct each
  from checked inputs, with its own domain. No arbitrary signing service.
  Keep the private key away from the engine's agent-facing processes.
- Preserve the [event log](../../crates/engine/src/event_log.rs) MAC,
  seal floor and high-water mark, and the [control inbox](../../crates/engine/src/control.rs)
  HMAC. Signed checkpoints supplement these local checks. The
  [signal ledger](../../crates/engine/src/signals/ledger.rs) uses the
  **same repository authority key** with its own domain. The
  [GitHub webhook](../../crates/engine/src/hooks.rs) uses operator
  `hooks.secret`. [Sgian terminal grants](../../crates/engine/src/sgian_terminal.rs)
  use the separate repo-local `.kranz/serve.grant.key`. None acquires
  operator or tool signing authority.
- Keep the existing `Actor` enum and its wire representation. Add an
  optional signature field beside the actor on the relevant decision
  records, carrying proof bytes and policy references. No new actor
  variant. Require a named `contractChangeRequest` before each affected
  change in `events.rs` and `types.rs`. Use `#[serde(default)]` and omit
  absent fields on write. Replay old logs, configs and controls byte for
  byte, retaining their original attribution, hashes and MACs. Never
  synthesize proof for historical records.

### Verification and platform requirements

Prefer in-process verification to invoking a second platform program and
parsing localized output. Permit only explicitly enrolled Ed25519 SSHSIG
software and OpenSSH security-key Ed25519 profiles initially. Check version,
namespace, pinned key and class, application, signed presence flags,
signature, domain and payload bindings. Reject unknown algorithms and
extensions. Version the algorithm policy so a P-256 profile can be qualified
later. Require user presence (UP) on each hardware signature and user
verification (UV) whenever policy requires it. Pin that requirement at
enrolment. A valid software signature never carries a presence claim.

Evaluate `ssh-key` with minimal `alloc` and `ed25519` features and
`ed25519-dalek` for tool signatures. Their declared licenses and Rust
versions fit [deny.toml](../../deny.toml) and the workspace MSRV. At
implementation review the resolved graph on all targets with cargo-deny,
advisories, license notices, MSRV and cross-platform tests. Shell verification
would add a trusted binary/version requirement and still need equivalent
flag checks. This design adds no dependency.

On macOS and Linux qualify the installed OpenSSH provider, actual device
and isolated custody. On Windows also qualify the native binary, device
support, private ACLs, handle inheritance and process supervision. A
missing provider, device, interactive prompt or qualified isolation blocks
a hardware-required action on any host. An explicitly enrolled software
repository may use its approved weaker profile. Unenrolled repositories
and offline readers need no hardware.

A future standalone offline verifier takes a bundle, pinned public policy,
revocations and optional expected checkpoint. Verify each decision against
its exact snapshot and reconstruct chain order, manifest and subjects.
Verify the tool envelope separately and match the actual commit and tree
against trusted inputs. Report per-act, per-export and continuity verdicts.
Distinguish valid hardware, valid software, valid tool output, historical
unsigned, incomplete, unknown trust, revoked, invalid and unsupported.
Only complete evidence satisfying the requested policy succeeds. A public
reader cannot verify HMACs. Without a trusted recent checkpoint, freshness
and absence of truncation remain unknown.

## Threat model

Assume a qualified sandbox, a functioning verifier and an independently
pinned policy. D-X2 assumes one file-based software private key accessible
to the operator. D-X3 assumes a hardware-required repository with operator
and tool custody outside agent reach. “Rewrite” includes substitution and
reordering. A reader can edit its own copy under every option.

| Design and actor | Can produce accepted human approval? | Can MAC a log line? | Truncate, reorder or rewrite |
| --- | --- | --- | --- |
| D-X1 HMAC · sandboxed child | No | No | Cannot reseal changes or roll back the protected high-water mark |
| D-X1 · same-user process | Yes | Yes | Can replace log and local marks or destroy them |
| D-X1 · operator | Yes | Yes | Can replace all local evidence |
| D-X1 · outside reader | Cannot authenticate locally | No | Can present any copy to another reader who lacks the secret |
| D-X2 software · sandboxed child | No | No | Cannot reseal or replace signed decisions |
| D-X2 · same-user process | Yes, with readable signing material | Yes | Can rebuild both local and signed history or delete it |
| D-X2 · operator | Yes | Yes | Can sign a replacement history or delete it |
| D-X2 · outside reader | No | No | Can omit a suffix or rewrite unsigned portions. Pinned act signatures expose changes to covered bytes |
| D-X3 split · sandboxed child | No | No | Cannot reseal, alter protected decisions or use either signer |
| D-X3 · same-user process | No with independently protected custody and genuine user presence | Yes, with local authority key access | Can destroy local history, rewrite uncovered portions or present an old prefix. Cannot rebind an operator signature |
| D-X3 · operator | Can sign new acts under their own key | Yes | Can destroy or recreate local history. Cannot silently replace a checkpoint retained by a reader |
| D-X3 · outside reader | No | No | Can omit or republish an older valid export. Signed content changes fail verification |

A process able to alter the display can mislead an operator. An unqualified
sandbox collapses to the same-user case. With a readable software operator
key, D-X3 inherits D-X2's operator-forgery risk. Compromise of a tool key
can yield false exports but cannot satisfy an operator act. A signature on
an old prefix cannot establish that it is the newest one. No option prevents
a local operator or same-user process from destroying evidence.

## Primary-source checks

- **Confirmed with conditions.** OpenSSH binds the namespace and message
  hash in SSHSIG. A supported provider can use `ed25519-sk` with a physical
  touch. The blanket claim that every security key requires interaction is
  false. A no-touch mode exists on some devices. [SSHSIG format](https://github.com/openssh/openssh-portable/blob/master/PROTOCOL.sshsig)
  and [ssh-keygen](https://man.openbsd.org/ssh-keygen).
- **Qualified.** OpenSSH security keys sign authenticator data including
  application, flags, counter and message hash. That signature cannot be
  passed directly to an ordinary Ed25519 verifier expecting the DSSE
  pre-authentication encoding. DSSE itself permits agreed signature
  formats. A custom security-key verifier would need separate qualification.
  [OpenSSH security-key format](https://github.com/openssh/openssh-portable/blob/master/PROTOCOL.u2f),
  [DSSE protocol](https://github.com/secure-systems-lab/dsse/blob/master/protocol.md)
  and [in-toto envelope](https://github.com/in-toto/attestation/blob/main/spec/v1/envelope.md).
- **Confirmed as a verifier policy.** Check signed UP (bit 0) and, where
  required, UV (bit 2) on each act. Presence differs from verification.
  OpenSSH 10.7 added allowed-signers options for these checks. Support
  cannot be inferred from a key creation option or an earlier binary's
  generic success code. [Authenticator flags](https://www.w3.org/TR/webauthn-3/#authenticator-data)
  and [OpenSSH 10.7 release notes](https://www.openssh.org/releasenotes.html#10.7).
- **Confirmed for these releases.** `ssh-key` 0.7.1 verifies SK Ed25519
  with the relevant features. Its built-in private key signer has no SK
  branch. Verification authenticates the flag bytes and still leaves
  presence policy to the application. `ed25519-dalek` 3.0.0 requires
  `sha2` 0.11, matching the [workspace](../../Cargo.toml).
  [RustCrypto signer and verifier](https://github.com/RustCrypto/SSH/blob/34e2b5557e5765a028669b74a6c9701edbdf4241/ssh-key/src/signature.rs)
  and [Dalek manifest](https://github.com/dalek-cryptography/curve25519-dalek/blob/07bef73ff85998a206cd2cea7f2605c801d0d1c9/ed25519-dalek/Cargo.toml).
- **Confirmed for a specific API.** Apple's Security framework documents
  a P-256 restriction for the described Secure Enclave keys. Do not
  assume it applies to every platform or API.
  [Apple Secure Enclave keys](https://developer.apple.com/documentation/security/protecting-keys-with-the-secure-enclave).

## Offline interoperability checks, 2026-12-29 UTC

Both checks ran on macOS arm64 in a private temporary directory under
`umask 077` with an empty environment except for a fixed executable path
and temporary home. The sandbox denied network access. The keys were
disposable. Use only synthetic input, then discard the directory.

### OpenSSH 10.3p1

```sh
umask 077
ssh-keygen -q -t ed25519 -N '' -C fixture -f op
printf 'fixture %s\n' "$(cat op.pub)" > allowed
printf 'fixture approval\n' > act
ssh-keygen -Y sign -f op -n kranz.plan.v1 act
ssh-keygen -Y verify -f allowed -I fixture -n kranz.plan.v1 -s act.sig < act
ssh-keygen -Y verify -f allowed -I fixture -n kranz.merge.v1 -s act.sig < act
printf 'changed\n' > changed
ssh-keygen -Y verify -f allowed -I fixture -n kranz.plan.v1 -s act.sig < changed
```

Signing and matching verification exited 0. Each negative control exited
255. Decoding the SSHSIG showed `ssh-ed25519`, `sha512`, 64 signature
bytes and no trailing security-key bytes. UP and UV are inapplicable.
No hardware key was supplied for this test. A physical-device test of UP,
UV, expiry and cancellation remains necessary before supporting hardware.

### Cosign 3.1.7 and OpenSSL 4.1.1

The [Cosign release binary](https://github.com/sigstore/cosign/releases/tag/v3.1.7)
matched the published SHA-256 digest. The following builds a hand-signed
DSSE envelope and its Sigstore v0.3 wrapper. The fixture uses a synthetic
object ID and a separate manifest subject to exercise each selection mode.

```sh
umask 077
openssl genpkey -algorithm ED25519 -out tool.pem
openssl pkey -in tool.pem -pubout -out tool.pub
printf '{}\n' > manifest.json
python3 - <<'PY'
import base64, json, hashlib, pathlib, subprocess
encode = lambda data: base64.b64encode(data).decode()
t = 'application/vnd.in-toto+json'
g = {'name':'head','digest':{'gitCommit':'a'*40}}
m = {'name':'manifest.json','digest':{'sha256':hashlib.sha256(b'{}\n').hexdigest()}}
for name, subjects in [('git',[g]),('both',[g,m])]:
    s = {'_type':'https://in-toto.io/Statement/v1', 'subject':subjects,
         'predicateType':'https://example.org/fixture/v0.1','predicate':{}}
    b = json.dumps(s, sort_keys=True).encode()
    pathlib.Path('pae').write_bytes(f'DSSEv1 {len(t)} {t} {len(b)} '.encode()+b)
    sig = subprocess.check_output(['openssl','pkeyutl','-sign','-rawin','-inkey','tool.pem','-in','pae'])
    e = {'payloadType':t,'payload':encode(b),'signatures':[{'sig':encode(sig)}]}
    bundle = {'mediaType':'application/vnd.dev.sigstore.bundle.v0.3+json',
              'verificationMaterial':{'publicKey':{'hint':'fixture'}},'dsseEnvelope':e}
    pathlib.Path(name+'.json').write_text(json.dumps(bundle))
    pathlib.Path(name+'.dsse').write_text(json.dumps(e))
PY
verify_fixture() {
  ./cosign verify-blob-attestation --key tool.pub --type https://example.org/fixture/v0.1 \
    --rekor-threshold=0 --timestamp-threshold=0 "$@"
}
oid=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
verify_fixture --bundle git.json --digestAlg gitCommit --digest "$oid"
verify_fixture --bundle both.json --digestAlg gitCommit --digest "$oid"
verify_fixture --bundle both.json manifest.json
verify_fixture --bundle git.json --digestAlg gitCommit --digest bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
verify_fixture --bundle git.json manifest.json
verify_fixture --signature git.dsse --digestAlg gitCommit --digest "$oid"
```

The first three checks exited 0. The next three exited 1. Repeating the
first check with an unrelated Ed25519 public key also failed. For this
version use the Sigstore bundle path with the explicit `gitCommit` algorithm and
the expected object ID. The deprecated bare `--signature` path verified
the envelope with claims disabled but rejected the Git subject with claims
enabled. A bare Git ID does not give Cosign a file hash algorithm. The
additional SHA-256 manifest subject lets the file check succeed.

These local public-key checks deliberately required neither transparency
nor timestamp services. Cosign warned about the missing transparency proof.
The experiment confirms signature and digest matching only. It does not
resolve a Git ref, verify repository ownership or interpret Kranz policy.

## Implementation after 0.8.0

1. [Enrolment, continuity and revocation](../../.kranz/tickets/operator-key-enrolment.md)
2. [Signed acts and downgrade floor](../../.kranz/tickets/operator-key-signed-acts.md)
3. [Tool signatures and checkpoints](../../.kranz/tickets/tool-key-evidence-signing.md)
4. [Offline verification](../../.kranz/tickets/offline-evidence-verification.md)

### Invariants

The [standing rules](../knowledge/decisions/inviolable-invariants.md)
remain in force. No invariant amendment is approved by this design.

| Invariant | Effect |
| --- | --- |
| Authenticated consent outside the repo | Restated with an additional operator proof for enrolled repositories. Retain the existing control MAC and protected key |
| Log is sealed, single-writer, append-only and scrubbed | Unchanged. Proof goes on a new decision, never on a rewritten old line |
| Pinned base and reviewer independence | Unchanged. Sign the existing pins and preserve all eligibility checks |
| One-call consent | Unchanged. One decision for one live request, with no policy expansion |
| Fail-closed sandbox and protected authority paths | Restated to cover both signers, registration, device access and policy storage |
| Additive contracts | Unchanged. Separate contract requests and legacy fixtures per ticket |
| Hardened Git, isolated checkout, delivery gate and local-only default | Unchanged. A signature cannot bypass gates or authorize a push |
| Automatic build-output reclamation | Unchanged. No authority to delete evidence follows from cache cleanup |
| Full workspace checks and bare exit codes | Unchanged for every implementation ticket |
