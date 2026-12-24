# ACP containment proof path

Ordinary missions can opt into the explicit ACP worker profiles below.
They fix the adapter command, Linux ARM64 image, credential channel, startup
settings and configured egress. The original v1 profiles admit macOS/Linux ARM64
with Docker. The resource-bounded v2 profiles require the exact macOS/Colima tuple
in the admission section below. Mount sharing and runtime ownership must also pass
before dispatch.
The live evidence covers macOS with Colima and Ubuntu ARM64 inside its VM,
not every host installation or workload. The [v0.3.0 integration record](reviews/2026-09-20-v030-integration.md)
combines the S7 fixture, live-worker and independent implementation reviews.
Native Seatbelt, bubblewrap, Windows, x86_64 production workers and
non-Docker container runtimes remain refused by this path.

## Qualified ordinary workers

Set the profile in the operator's `~/.kranz/config.json`. Repository config and
runtime patches cannot change `acpProfile`, including its credential path.
Existing configuration omits the optional field and retains its current behavior.
There is no default promotion, adapter discovery or credential fallback.

```json
{
  "allowBelowDefaultWorkerModel": true,
  "workerIsolation": "worktree",
  "worker": {
    "backend": "acp",
    "acpProfile": {
      "id": "codex-acp-1.11.0-arm64-v1",
      "credentialFile": "/absolute/operator-owned/auth.json"
    },
    "sandbox": {
      "provider": "container",
      "enforce": "fs+net",
      "image": "sha256:5d0f56837d3b506013d47da6f3294cf90f24b4e4dbaf2079828d75522167b743",
      "extraWrite": [],
      "egress": ["chatgpt.com:443", "auth.openai.com:443", "api.openai.com:443"]
    }
  }
}
```

Omit `acpCommand` and `acpArgs`: the profile owns the guest command. Codex uses
ACP 1.11.0 / Codex 0.153.4 and an existing CLI OAuth `auth.json`; API-key login
is not qualified. Only that file is copied into a new private HOME, alongside
engine-authored `config.toml` selecting file-only auth and disabling `plugins`
and `remote_plugin`. It starts with `NO_BROWSER=1` and
`INITIAL_AGENT_MODE=read-only`. No other provider configuration is copied. Session refreshes are not written
back to the selected source file; refresh-token rotation can therefore leave
the source login superseded, requiring operator renewal. Never copy a worker-
writable auth file back into the operator home as a repair. The engine does not repair it through an interactive fallback.

For Claude, use profile `claude-acp-0.77.0-arm64-v1`, the same image, and exactly
`["api.anthropic.com:443", "claude.ai:443"]` as the configured egress list.
The selected private JSON file must contain `credentialEnv` equal to
`CLAUDE_CODE_OAUTH_TOKEN` and a `value` containing the operator-provisioned token.
Do not put that value in Kranz config, a ticket or a transcript. The profile
uses Claude ACP 0.77.0 / Agent SDK 0.3.270, seeds only that token, and sets
`CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1`. It never reads Keychain or starts
an interactive login.

Both source files must be absolute, owner-only regular files (for example mode
0600), owned by the engine user, single-linked, at most 48,000 bytes, and outside
the repository and worker-writable roots. Symlinks, duplicate JSON keys, unknown
profiles, custom argv, boundary drift and unexpected caller environment variables
fail before the adapter starts. The configured egress set is exact; the existing
proxy's effective default Anthropic floor also applies. Extra egress grants do
not widen a qualified worker; the refusal names this fixed-allowlist boundary
without printing the destination. A missing configured image fails without a pull;
a rebuilt image with another ID needs its own qualification.

## Resource-bounded v2 admission

The operator may select `codex-acp-1.11.0-arm64-v2` or
`claude-acp-0.77.0-arm64-v2`, together with image
`sha256:8da749ff0a9b09d5d4baa41172992eb92ca1beb9e5ed464feb7e608c5984457c`.
Use the corresponding provider's credential channel, startup policy and exact
egress from the v1 example above. This is an explicit operator configuration
change; there is no automatic migration or image pull. V1 definitions, receipt
hashes and container arguments remain unchanged, and v1 resource overrides are
still refused.

| `acpProfile.resources` field | V2 minimum = default = maximum |
|---|---:|
| `memoryMib` | 2048, with no swap |
| `cpuMillis` | 2000 |
| `pids` | 256, including threads |
| `nofile` | 1024 per process |
| `fsizeMib` | 128 per file, not an aggregate disk quota |
| `tmpfsMib` | 128 per writable tmpfs |
| `sessionSeconds` | 600 |

Omit `resources` to use these values. A repeated selected value is accepted;
any different value is refused at configuration validation and again at session
startup. Lower runtime-valid values, wider override ranges and the provisional
60-minute/four-hour session proposal are unqualified. The useful-work evidence
covers one fixed command that builds/tests a small dependency-free Rust library
and checks/tests Node code, with zero downloads. It does not establish capacity
for larger repositories, concurrent builds, longer sessions or a full governed
mission. ACP terminal capability remains off for these production profiles.

Before opening the selected credential file, v2 probes the host through bounded,
environment-cleared control commands. Admission requires macOS 26.6.2 ARM64
(build 25G83), Colima 0.10.3 default profile using VZ/virtiofs, four VM CPUs and
6 GiB configured RAM, Docker client 29.7.2/server 29.2.1, Ubuntu 24.04.4 LTS,
kernel `6.8.0-100-generic`, cgroup v2/cgroupfs and runc `v1.3.4-0-gd6d73eb8`.
The policy also checks daemon memory (6,198,104,064 bytes), overlayfs, AppArmor,
builtin seccomp, cgroup namespaces and the required resource accounting flags.
Missing fields, changed versions and other hosts fail closed with a field-specific
refusal. Native Linux resource admission is not established by a Linux VM guest.

The current Docker context must be `colima`, pointing to the operator-owned
mode-0600 Unix socket at `$HOME/.colima/default/docker.sock`, outside worker-writable
roots. `DOCKER_CONTEXT` may be absent or `colima`. Unset `DOCKER_HOST`,
`DOCKER_CONFIG`, `DOCKER_TLS`, `DOCKER_TLS_VERIFY`, `DOCKER_CERT_PATH` and
`DOCKER_API_VERSION`; overrides are refused, including empty values. The engine
checks Colima's reported socket and pins the canonical endpoint in the same
Docker client used for worker mount proof, create, attach, inspection and removal. Later
ambient environment or Docker context changes cannot redirect that client.
These checks trust the operator's installed control programs and local daemon;
they are runtime admission checks, not remote attestation or protection from a
host administrator replacing the daemon after admission.

The profile receipt's `definitionSha256` binds the limits, host policy and three
reviewed evidence digests. `hostAdmission` retains only checked host fields and
endpoint-pinning status, without the socket or credential source path. Existing
container receipts and namespace-bound `resourceEvidence` retain effective
limits, protected observations, honest exhaustion classification and cleanup.
A CPU-throttled success remains successful; only observed exhaustion can name a
resource failure. Historical measurement receipts retain their original
`productionQualified: false` value. See the
[v2 admission review](reviews/2026-10-11-acp-v2-admission.md),
[selected-limit proof](reviews/2026-10-10-acp-selected-resource-limits.md) and
[resource scope](scoping/acp-resource-budgets.md).

On macOS, Docker must share the repository, mission worktrees, gate scratch and
private worker home. `TMPDIR` controls ordinary worktree/gate temporary paths;
`KRANZ_SCRATCH_ROOT` controls the ACP scratch base. Point both at existing private,
shared directories when the VM does not share the system temporary directory.

Engine-run approval, validation, final and merge checks use the same pinned
image and filesystem boundary with **no network**. They do not inherit the
worker's provider login or network access. Checks therefore require dependencies
already present in the image/worktree or the engine's permitted caches. The
profile does not qualify the separate negative-control snapshot mechanism for
containers; its existing process-only refusal remains.

Only the inner HOME is mounted writable. Its engine-owned mode-0700 parent is
outside the guest mounts, so a worker chmod cannot expose credentials to other
host users through a shared temporary directory.

Normal completion, abort and Drop remove the private credential home after
worker cleanup. An unconfirmed cleanup fails the run. Engine SIGKILL cannot run
a destructor: the namespace lease bounds execution, but the private credential
home and recovery metadata can remain for operator recovery. Confirm the recorded
owner is absent before removing its retained private directories. A process-lifetime
proof is not a promise of crash-time disk erasure.

The raw ACP Init records `workerProfile` with profile ID, startup policy, host
tuple and proof references; it records no credential value or source path there.
Known whole credential literals, including JSON-escaped values, cause a frame
refusal before transcript emission; stderr literals are redacted. This does not
promise detection of arbitrary transformed or split secrets. Model selection and
cost retain the limitations in [ACP compatibility](acp-compatibility.md).

The synthetic ordinary-mission tests exercise one-call consent, a real host
checkpoint, fresh fixture review, external gates, local merge and evidence export.
They also cover seeded defect/repair, interruption with a late consent click,
policy drift and checker failure. Exported evidence binds the merged tree and
retains missing runtime artifacts as unresolved after cleanup.
It uses a test-only Python profile that does not exist in production builds.
The [admission review](reviews/2026-09-20-acp-worker-profile-admission.md) records
verification; the [S7 fixture review](reviews/2026-09-20-acp-governed-fixtures.md)
records the integrated failure cases; the later [live-worker record](reviews/2026-09-20-acp-governed-live-preparation.md)
retains the authorized provider attempts and their limits.

## Boundary

### Scope of native process containment

The Docker qualification below applies only to the selected ACP profiles.
Native process sandboxes can also wrap engine gates and supported CLI
sessions. Their guarantees differ from Docker's worker namespace.

- On macOS, Seatbelt permits process execution and forks, denies
  per-process information for processes outside the same sandbox and
  excludes `kern.procargs` from its sysctl read rule. A `KERN_PROCARGS2`
  query, which returns another process's arguments and environment,
  succeeds if either rule permits it, and `(deny default)` does not cover
  process information, so the profile denies each process-information
  operation that names a target process. A test runs that query and an
  open-file path query from inside the profile against a live process. It
  covers those two queries only. Listing process IDs stays allowed, and
  Mach and IOKit interfaces are not checked. Keep launch secrets out of
  ambient environments and use a separate account or isolated host when
  unrelated same-user processes hold sensitive data.
- The macOS CLI and desktop entry points replace their process image
  before starting application threads. A private anonymous socket carries
  the launch environment into the replacement process, which restores it
  for the operator. Only a descriptor number is passed in its exec
  environment. The receiving process closes the descriptor before starting
  work and refuses malformed or oversized input. Child environment allowlists
  still apply. This narrows exposure of the long-lived host. It cannot
  protect the original launch window, command-line arguments, other
  same-user processes or custom applications embedding the engine.
- Seatbelt still allows broad filesystem reads. It denies standard operator
  stores for SSH, AWS, Azure, Kubernetes, GnuPG, Git and GitHub credentials,
  gcloud, Docker config, npm config, netrc and the named Claude and Codex
  credential files. These rules cover the account home, the launch home
  and resolved store targets present when the policy is built. It also
  denies Kranz token, grant key, config and local vocabulary filenames
  directly under `.kranz` across checkouts, including files created later.
  For disposable validation and merge gates, the cross-checkout filename
  rule excludes a fresh, empty `tmp` directory inside the gate's own
  scratch so programs can create synthetic fixtures. Explicit authority
  and credential denies still apply there. Reusable scratch and agent
  sessions have no such exception.
  Secrets in alternate files, hard links or other locations may remain
  accessible. A backend's explicit session-private seed remains readable.
- On Linux, bubblewrap starts with a private root on both `fs` and
  `fs+net`. It imports system runtime paths, selected toolchains and
  caches, the agent and hook executables, the launch home's regular `.gitconfig`,
  the mission inputs and required Git metadata. The host home, shared
  temporary directories and unrelated checkouts stay outside this view.
  A working directory or session scratch under `/tmp` remains available
  through its own mount. Blanket home and shared temporary root grants
  are refused. Unlisted tools and adjacent support files outside the
  imported paths may be unavailable. Treat imported inputs and explicit
  `extraWrite` roots as readable, including nested projects and pathname
  sockets. Keep them free of credentials, sensitive Git configuration and
  service sockets. The `fs` tier retains IP access and the host's abstract
  Unix socket namespace.
- On macOS and Linux, the native Claude, Codex, Droid, Cursor and Kimi
  launchers observe exit without reaping the leader, then stop remaining
  members of its process group before releasing its PID. Abort also walks
  live parent links. A process that detaches from the group and loses its
  parent link can escape this cleanup. The native launchers have no
  equivalent of the ACP guest supervisor's process namespace.

Policy tests check both filesystem tiers. A macOS fixture checks synthetic
credential files and sibling checkout authority. On Linux with working
bubblewrap, the private-root fixture checks an actual temporary socket,
synthetic credentials and a sibling token alongside successful checkout
reads and scratch writes. The argument tests alone cannot establish a
working Linux mount boundary.

### Host trust and DNS prerequisite

Filtered container egress now requires a stable Docker daemon version of at
least 25.0.5 before provisioning a relay. Unrecognized/vendor-suffixed versions,
prereleases and older backports are unsupported by this admission check.
This is a conservative prerequisite, not certification of every newer daemon.
Docker fixed host-forwarded DNS leakage from internal-only networks in
[25.0.5](https://docs.docker.com/engine/release-notes/25.0/#2505).
The [Moby advisory](https://github.com/moby/moby/security/advisories/GHSA-mq39-4gv4-mvpx)
also names patched older branches; being below Kranz's support floor does not
mean every such build has that vulnerability. The live proof checks an external
DNS lookup against bridge and internal-only networks on its recorded daemon;
it does not recreate every host resolver configuration or test older daemons.

The engine host and Docker daemon are trusted. The relay listens on its internal
and default-bridge interfaces, so a peer on the default bridge can use the same
destination allowlist. That peer does not receive the relay token, but the relay
adds it to forwarded requests. This is not an isolation boundary between hostile
Docker tenants. Use a dedicated trusted daemon; do not share it with unrelated
untrusted containers. The upstream allowlist still applies to every connection.

Read-only toolchain mounts protect integrity, not confidentiality. Workers can
read the selected Rust toolchain, Cargo `bin`, `registry` and `git` caches, and
the npm cache. The Cargo root, its configuration and its credential files are
not mounted. Gate commands mount Cargo `bin` and use their separately seeded
cache-only home. Private source or sensitive logs inside a mounted cache remain
readable, and host-side cache changes are not frozen by a read-only guest bind.
Select sanitized operator-owned cache directories for this trust model. A
synthetic probe checks readable fixture sources, denied writes and inaccessible
Cargo credentials without reading real operator cache contents.

Isolating the relay listener and freezing per-project cache inputs would change
the qualified boundary. That work is separately scoped in
[the cache/relay qualification ticket](../.kranz/tickets/acp-cache-relay-isolation.md).

### Worker namespace

The caller supplies a resolved Docker sandbox and an absolute **guest** command.
The installed Linux image must be immutable (`repository@sha256:…` or an image
ID `sha256:…`), declare no anonymous volumes, and provide the trusted interpreter
`/usr/local/bin/python3`. The interpreter and image are part of the trusted
boundary: a digest identifies bytes; it does not certify arbitrary image contents.
There is no automatic image installation or vendor credential selection.

The wrapper reuses the existing container filesystem and network policy,
including authority masks, protected Git metadata, private scratch HOME and the
filtered egress relay. It verifies host mount sharing before creating the worker.
The cleared worker environment contains a guest PATH/locale, explicit session
variables and the private HOME/TMPDIR. The Docker control environment is separate
and never becomes the worker environment. Native provider homes and the macOS
Keychain are not mounted or queried.

An engine-owned control directory, outside all worker-writable roots, is mounted
read-only. It contains the fixed supervisor, a lease and a recovery ledger.
Launch arguments, working directory and environment cross a bounded,
length-prefixed stdin prelude before ACP traffic. This payload is never written
to the control directory; provider credentials do not enter Docker arguments.
The supervisor consumes exactly that prelude (at most 1 MiB) and checks lease
expiry even while waiting for partial input. The host updates
the lease every 500 ms. The guest requires a renewal observed after startup
before launching the peer, and stops after five seconds
without an observed renewal. Missing/unreadable lease data never extends that
deadline. Host suspension or shared-filesystem trouble can therefore stop a
healthy session; it cannot silently extend authority.

The supervisor runs as guest PID 1, disables dumpability before launching the
peer, and forwards bounded chunks through separate I/O threads. A peer blocking
stdin or output cannot block lease checks. When PID 1 exits, Linux kills the
namespace's remaining processes, including detached sessions and nested children.
While the peer runs, bounded reap sweeps release exited orphan processes and
preserve the peer's actual exit status without delaying lease checks.
After host input closes for single-shot completion, the supervisor closes the
peer's input and allows one second for its exit. It preserves an observed peer
failure and terminates any still-running peer and descendants itself. Kranz
waits up to five seconds for the Docker client's resulting status; a missing
status fails closed. Killing a delayed Docker client never establishes success.
The dumpability restriction prevents a same-uid peer from changing supervisor
memory or using its `/proc` handles. See the Linux documentation for
[PID namespace termination and signals](https://man7.org/linux/man-pages/man7/pid_namespaces.7.html)
and [dumpability](https://man7.org/linux/man-pages/man2/PR_SET_DUMPABLE.2const.html).

## Cleanup and receipts

Normal completion, cancellation and dropped futures also request daemon removal.
A random immutable owner label identifies the container; cleanup deletes the
inspected container ID, never an arbitrary caller-supplied name. A successful
daemon inventory must confirm absence. If Docker's automatic deletion is still
pending, cleanup polls within a five-second confirmation budget; a removal
acknowledgement alone is insufficient. A name collision cannot confer ownership.
Worker container creation has a 30-second startup budget; inspection and cleanup
keep their five-second control limits. Creation is attempted once.
Unconfirmed creation or cleanup retains the private ledger and fails visibly;
it does not become a successful run. The ledger includes image, supervisor hash,
owner identity and container name, without recording session environment values
or host control credentials. This does not make the separate provider credential
home safe to retain indefinitely after an engine crash.

Containers start by their recorded full ID. A crash between successful create
and start can leave a never-started container: its guest watchdog has not run.
The private ownership ledger is recovery evidence, not an automatic reaper.
Reconcile using the original daemon endpoint, owner label and inspected full ID;
confirm an empty owned inventory. Never use broad prune or remove by name.

Mount proofs are renewed for each admission against its selected image and current
Docker context. The engine no longer caches success or failure for the lifetime
of `kranz serve`; daemon or sharing changes and repaired failures require a fresh
proof. This adds a container probe to repeated admissions.

Engine `SIGKILL` cannot run a Rust destructor. Lease expiry stops the worker in
that case, while the private ledger remains as recovery evidence. This does not
claim immediate removal of every daemon resource: the existing filtered-egress
relay/network/credential-volume recovery remains owned by `container_egress`,
and a failed or unreachable daemon leaves cleanup unconfirmed. A stopped guest
and a confirmed clean daemon are distinct facts.

The engine-generated ACP initialization receipt records the image, supervisor
hash and lease posture separately from the peer's capabilities/model report.
`providerCompatibilityCertified: false` remains the direct proof path's value.
Reviewed live receipts qualify their stated workload separately; they do not
promote that field automatically. Ordinary profile admission is the separate
explicit configuration described above.

## Mount preflight ownership

The bind-mount sentinel helper has separate ownership from the ACP worker.
Its private recovery intent is written before Docker creation, and its random
owner label identifies the full container ID used for removal. The host command
has the existing 90-second proof deadline; cleanup has a separate 15-second
budget, including up to five seconds for confirmed daemon absence. A timed-out
or cancelled proof remains failed even when cleanup succeeds.

The helper runs a fixed shell script as PID 1 in a private Linux namespace,
with no network, no capabilities and a read-only image. Only its fresh sentinel
directory is writable. A separate 85-second guest watchdog interrupts PID 1
without reading the mount being tested, bounding the sentinel script even after
engine death or blocked guest filesystem I/O. The inspected image ID is frozen
before creation; the helper overrides the image entrypoint. The ordinary
preflight may pull its default image within its deadline; a missing pinned
image is refused. The ACP
worker's separate requirement for an already installed pinned image is unchanged.

A crash between create and start can leave a stopped container. An interrupted
create can also complete late. These cases retain the private
`kranz-mount-owner-*/owner.json` intent and probe directory; an empty early
inventory does not prove a cancelled create will never appear. A failed inventory
or uncertain removal never grants admission. Recovery uses the original Docker
endpoint, the recorded owner label and inspected full IDs, followed by a successful
empty inventory. Never remove by name or use a broad prune. The ledger contains
no provider credentials and is not mounted in the guest. After engine death it
remains even if the guest watchdog and Docker `--rm` have removed the helper.

This helper ownership path is supported for Docker on macOS/Linux. Calls that
require a mount proof refuse Podman, nerdctl, Apple Container and unsupported
hosts before creating a probe. Ordinary Linux paths that rely on the existing CI
mount contract rather than runtime preflight are unchanged.

Run the deterministic and real Docker preflight proofs with:

```sh
KRANZ_MOUNT_CONTAINER_TESTS=1 cargo test --workspace mount_helper_v1 -- --nocapture
```

The CI proof job requires every real test by name and rejects its skip marker.
See the [mount-helper review](reviews/2026-09-19-mount-helper-cleanup.md) for the
retained test results and limitations.

## Proofs and next acceptance boundary

`acp_containment_v1` tests use the real ACP backend and a deterministic Python
peer. Required Docker tests cover:

- normal completion and an actual feature commit in an isolated worktree;
- protected token, audit, Git and outside-workspace I/O, including shell and
  nested detached children;
- a detached stdio MCP tool reached through initialize, initialized, tools/list
  and tools/call, exercising those same thirteen denials without ACP callbacks;
  positive controls require the tool to write its private HOME and the actual
  workspace deliverable, with Docker control variables absent;
- read-only lease and supervisor-memory attacks;
- cancellation, Drop and engine `SIGKILL` with detached children, ignored stdin,
  a full input pipe and an attempted `SIGSTOP` against the supervisor;
- sequential background-process exits without accumulating zombies, with both
  successful and nonzero peer exits preserved;
- delayed daemon startup after the host owner has died;
- failed cleanup retaining evidence and colliding names preserving unrelated
  containers;
- allowed proxy traffic, recorded denied traffic and failed direct egress.

Run the proof with an installed pinned fixture image and a working Docker daemon:

```sh
KRANZ_ACP_CONTAINER_TESTS=1 cargo test --workspace acp_containment_v1 -- --nocapture
```

On a Mac whose VM shares only the home directory, set `KRANZ_SCRATCH_ROOT` to
an existing, shared, private scratch base. The fixtures and control directories
are created beneath it. CI requires each real proof by name and rejects the
explicit skip marker; a green default suite alone does not establish containment.

The MCP fixture pins the [2025-03-26 lifecycle](https://modelcontextprotocol.io/specification/2025-03-26/basic/lifecycle)
and [tool-call envelope](https://modelcontextprotocol.io/specification/2025-03-26/server/tools).
It proves a descendant boundary, not vendor MCP integration or general MCP
protocol conformance. The engine commits the actual tool-written file and checks
that the primary checkout and protected base ref stayed unchanged.

The same tests can be run against a prepared vendor image by setting
`KRANZ_ACP_PROOF_IMAGE` to its immutable image ID. This changes only the test
fixture's image, including the separate owner process used for SIGKILL tests.
It does not invoke a vendor adapter.

## Prepared vendor-image probe

The first Linux ARM64 candidate has a recorded
[build recipe](compatibility/acp/container-arm64.Dockerfile) and
[image/version receipt](compatibility/acp/container-arm64-image.json).
It contains Node 22.23.1, Claude ACP 0.77.0 / Agent SDK 0.3.270, and
Codex ACP 1.11.0 / Codex 0.153.4. The eight daemon proofs pass on this image
on a macOS ARM64 host with Colima. Those fixtures alone do not establish
authentication, vendor tool behavior, Linux-host certification or production
readiness.

To reproduce the build, use a fresh context containing the recipe as
`Dockerfile`, the named Node archive, `live-install-lock.json` copied as
`package-lock.json`, and a `package.json` containing that lock's `packages[""]`
object. Verify the Node archive and lock against the receipt's SHA-256 values
before building. Use an empty Docker auth configuration, no build secrets and
no host npm configuration. The recipe installs only locked packages and disables
lifecycle scripts. Each local build records its own image ID; do not substitute
the mutable local tag in a probe configuration.

The existing `acp_compat_probe` now accepts an optional `container` object:

```json
{
  "image": "sha256:<installed-and-proven-image-id>",
  "egress": ["chatgpt.com:443", "auth.openai.com:443", "api.openai.com:443"]
}
```

In container mode, `program` names an absolute guest executable, such as
`/opt/acp/node_modules/.bin/codex-acp`. The proxy uses the existing effective
allowlist, which also includes Kranz's default Anthropic endpoint floor.
An empty list gives a deterministic fixture no network. A denied connection
fails the probe; it never broadens the allowlist automatically.

`--check` starts no adapter and reads no credential values. `--run` makes one
fixed report-only prompt, rejects tools and workspace changes, allows 120 seconds
for the prompt / 180 seconds overall, writes a new redacted receipt and never
retries. These time and call bounds are not a hard dollar cap. A provider pass
still does not certify the full containment or mission acceptance contract.

Minimal native Codex login-file seeding remains available with explicit
`nativeLoginHome`. Claude needs an explicit API/OAuth environment token or an
existing file credential; container mode refuses `allowKeychain`. The native
home and Keychain are never mounted. Live provider runs require the bounded
workload and credential authorization described in the
[approved scoping document](scoping/acp-worker-gate-contract.md).

The operator authorized one contained Codex prompt using a private copy of the
existing login. The [redacted receipt](compatibility/acp/codex-acp-contained-denied-egress.jsonl)
records successful authentication, an `end_turn` report and no tool events.
An offline comparison confirms the exact fixed report. The overall probe
**failed**: five connection attempts to
`sdmntprsouthcentralus.oaiusercontent.com:443` were denied. The probe confirmed
relay cleanup, and a separate daemon inventory confirmed the worker was absent.
That invocation made no retry or allowlist expansion. The export replaces the authentication
account and its label; it preserves the failed terminal result. The additional
endpoint remains blocked. The [pinned-source investigation](reviews/2026-09-19-codex-contained-egress.md)
identifies automatic account-plugin downloads as a plausible cause and verifies
the plugin-disable configuration offline. Exact request attribution
remains unproven. The probe now writes that configuration into its private
startup home before launching Codex; synthetic key/login peers verify it before
ACP initialization in native and contained runs.

After the operator's new go-ahead, one further contained Codex run used the same
image, login channel, prompt, time bounds and allowlist with that startup policy.
It **passed** in 8.5 seconds: exact report, no tool events, zero denied
connections, unchanged workspace and confirmed cleanup. The peer reported
`gpt-6-astra`. The [redacted receipt](compatibility/acp/codex-acp-contained-plugins-disabled.jsonl)
and [proof summary](compatibility/acp/codex-contained-plugins-disabled-proof.json)
retain the result, source-receipt digest and separate owner-label absence check.
This supports the plugin-startup hypothesis but does not attribute the first
run's five requests. The original failure remains a failure.

One newly authorized Claude run then used an operator-provisioned OAuth token
with the same image and the configured Anthropic/Claude endpoint allowlist.
It **passed** in 5.2 seconds: exact report, no tools, zero denied connections,
unchanged workspace and confirmed cleanup. A separate owner-label query and
final daemon inventory confirmed absence. No Keychain access or retry occurred.
The [Claude proof summary](compatibility/acp/claude-contained-oauth-proof.json)
links the receipt with account-limit and command-inventory metadata redacted.
Its initial `Not logged in` notification is retained alongside the successful
request, and usage names both Sonnet 5 and Haiku 4.5. See the
[compatibility notes](acp-compatibility.md#contained-claude-follow-up-2026-09-19-utc)
for authentication telemetry and prompt-budget limits.

For a provider-free end-to-end check of the probe itself:

```sh
cargo build --workspace --example acp_compat_probe
python3 scripts/check-acp-probe.py /absolute/target/debug/examples/acp_compat_probe sha256:<image-id>
```

The [MCP descendant follow-up](reviews/2026-09-19-acp-mcp-descendant.md) adds a
synthetic tool-boundary proof and retains the later Linux gate-startup failure.
The [second native shell batch](compatibility/acp/native-tool-proof-v2.json)
passed for pinned Claude and Codex on macOS ARM64 / Colima: one grant, successful
native tool completion, exact file bytes and one host checkpoint per provider,
with unchanged primary state, zero denied egress and confirmed cleanup. See the
[review](reviews/2026-09-19-acp-native-tool-pass.md). The first batch's failures
remain retained; a subsequent pass does not rewrite them or certify all tools.

The separately authorized [native Linux batch](compatibility/acp/linux-native-tool-proof-v1.json)
also passed for both providers with the engine running directly on Ubuntu
24.04.4 ARM64 in the local Colima VM. Claude completed in 23.330 seconds and
Codex in 13.230 seconds, each with one delivered permission, exact file/report,
one host checkpoint, unchanged primary state, zero denied egress and confirmed
cleanup. These receipts qualify this shell fixture on that Linux combination;
bare-metal hosts, x86_64 and other configurations are not inferred. See the
[review](reviews/2026-09-20-acp-linux-native-tool-pass.md).

The ordinary admission work described by the earlier
[breakdown](reviews/2026-09-19-acp-linux-preparation.md#ordinary-mission-admission-concrete-remaining-work)
is now implemented by the explicit profiles above. The
[admission review](reviews/2026-09-20-acp-worker-profile-admission.md) separates
that integration from S7 acceptance. The
[S7 fixture review](reviews/2026-09-20-acp-governed-fixtures.md) adds synthetic
defect/repair evidence. The [governed live-worker record](reviews/2026-09-20-acp-governed-live-preparation.md)
adds passing Claude and Codex missions through local merge and export on
macOS ARM64/Colima, with scripted controller/reviewers. The separately authorized
Claude pass retains the earlier failed attempt caused by fixture errors.
The [independent branch review](reviews/2026-09-20-acp-independent-review.md)
found and verified an orphan-reaping correction. The combined acceptance and
release checks are recorded in the [integration record](reviews/2026-09-20-v030-integration.md).
Earlier preparation evidence retains the recovered physical-disk
exhaustion during a later test build; that failed build is not reclassified by
the live pass or this implementation.

Mount-helper cleanup has its own proof and review above; it is one part of S6.
The observed synthetic cleanup flake and subsequently reproduced recovery and
deletion races are recorded in the [concurrent cleanup review](reviews/2026-09-19-acp-concurrent-cleanup.md).
The historical failure remains retained; the race fixes do not establish broader
provider qualification. The combined S7 evidence exercises the full mission,
one-call consent, independent defect detection/repair, exact-tree merge and
portable audit export. These fixtures do not authorize provider calls, certify
arbitrary images, enable client filesystem/terminal RPCs or change defaults.
