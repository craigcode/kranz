---
title: The two readiness axes — AMM projection and contract/consent health
owner: agent
freshness: check-on-touch
last_verified: 2026-12-31
verified_against:
  - crates/cli/src/ready.rs
  - crates/cli/src/amm.rs
  - crates/engine/src/contract_health.rs
  - .kranz/tickets/amm-readiness-projection.md
---

Rechecked 2026-12-31 (UTC) against `crates/engine/src/contract_health.rs`. Contract-lint and waiver counts read engine-written decisions only, so consultation text cannot add to them, and a partial waiver granted alongside fix features now counts. The two readiness axes and scoring model are unchanged.

Rechecked 2026-12-28 (UTC) for 0.7.1. The 0.7.1 readiness check includes the serve address among runtime files. The scoring and readiness axes are unchanged.

Rechecked 2026-12-27 (UTC) against `crates/cli/src/ready.rs` (added `.kranz/serve.addr` to the runtime gitignore hygiene sentinel list). The two readiness axes and scoring model in this note are unchanged.

Rechecked 2026-12-26 (UTC) against the security audit fixes in this release: macOS gates lose Keychain, Mach registration, IOKit and default pseudo-terminal access (`gatePty` or a `pty-script` contract grants it), every profile denies the clipboard, `runs/pty-transcripts` is session-denied, planning prompts fence repository knowledge and lessons, `workspace.provider` is operator-only, the Slack bridge no longer falls back to a sole healthy repository, and event log appends check the lock holder's token. The statements in this note still hold.

Rechecked 2026-12-24 (UTC) against `crates/engine/src/contract_health.rs`.
The lint-clean ratio changed from a closure to an eager value for a compiler
lint. The two axes are unchanged.

Rechecked 2026-12-12 (UTC) against `contract_health.rs`. Two test events
now use `Timestamp::now()`. The readiness measurements, mapping and
thresholds are unchanged.

Rechecked 2026-12-06 (UTC) against `contract_health.rs`: its only change is one test literal gaining `consumed_user_messages: Some(0)`. Nothing in this note changed.

Rechecked 2026-12-05 (UTC) against `contract_health.rs`: the milestone.blocked cause histogram gained a `disk` bucket for the new disk-floor block. The list in axis 2 below names it; nothing else in this note changed.

Rechecked 2026-11-23 (UTC) against `contract_health.rs`: a lint decision
whose headline names timed-out command assertion(s) (the configurable
contract-command timeout) counts as linted but not clean, the same
treatment as an author-bug-suspect headline. Measurement, mapping and
threshold are unchanged.

Rechecked 2026-11-19 (UTC) against `contract_health.rs`: the only change is
one existing `Assertion` literal gaining `milestone: None`. No measurement,
mapping or threshold changed.

Rechecked 2026-11-16 (UTC) against the `ready.rs` change: a missing Windows sandbox host preparation is reported as `hostBlockers`, outside the 100-point score and the AMM projection, and becomes the highest-leverage fix when present. The dimensions, weights and mapping are unchanged.

Rechecked 2026-09-29 (UTC) against the readiness ticket cleanup and unchanged amm.rs/contract_health.rs; mapping and event-derived measurements are unchanged.

## Why two axes

`kranz ready` reports readiness on two axes whose source of truth stays
kranz-native:

1. **The AMM projection** (crates/cli/src/amm.rs) — the Factory Autonomy
   Maturity Model's L1–L5 as a *derived view* over the native ready.rs
   dimensions. This exists so people who think in the whitepaper's
   vocabulary can read the scorecard; it is a mapping, never an adoption.
2. **Contract/consent health** (crates/engine/src/contract_health.rs) — the
   event-derived measurements of approval-time contract-lint pass rate,
   validation-finding waivers per mission, and the milestone.blocked cause
   histogram (grant / secret-scan / contract-bug / fix-cycle-cap /
   untrusted-validator / validator-tamper / disk / other), folded from
   mission event logs.

The second axis exists because the evidence says so: every hard bite in the
validator-repair era (m-9e4ef3's five blocks, the a7 hang, the m-66aff8
substring-collision false green) came from the contract/consent machinery —
author-broken assertions, scan friction, grant stalls, vacuous gates — not
from repository setup alone. Track those outcomes separately from the
foundation signals so the scorecard exposes contract and consent failures.

## Mapping rules

- **Map, never adopt.** The mapping uses native readiness signals instead of
  Factory's 5/19/36/60/100 point thresholds. The required dimensions live in
  ONE table (amm.rs `LADDER`); levels are ordinal labels; `MAPPING_VERSION`
  bumps on ladder changes so `--json` consumers can pin.
- **L4+ requires the second axis.** A repo cannot reach "orchestrated"
  without mission history (the contract-health axis must exist to be read),
  and L5 requires the machinery to be *quiet*: lint pass ≥ 0.8, waivers per
  mission ≤ 0.5, zero contract-bug blocks. Those thresholds are kranz-native
  — ours to tune, not Factory's.
- **No second source of truth.** contract_health is a pure projection over
  events the engine already records (orchestrator.decision headlines,
  milestone.blocked reason templates). It measures nothing new.
- **Absent, not zero.** Repos without readable mission history omit the axis
  (`contractHealth` is skipped in JSON); corrupt logs and mission paths reached
  through symlinks are excluded. The result describes the readable history,
  rather than treating missing evidence as a clean record.

## Dogfood

Run `kranz ready` against a named repository and revision to inspect both
axes. Report its observations and any missing mission history alongside
the result.
