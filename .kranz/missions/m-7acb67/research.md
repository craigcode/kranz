# Research — m-7acb67

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- crates/engine/src/sandbox.rs
- crates/engine/src/test_capability.rs
- AGENTS.md
- .github/workflows/ci.yml
- Cargo.lock

## External sources

- crates/engine/src/sandbox.rs:2782-2820 (bwrap_can_apply)
- crates/engine/src/sandbox.rs:5134-5537 and 6442-6531 (Linux bwrap tests)
- AGENTS.md rule 5 (anti-vacuity)
- .github/workflows/ci.yml:383 (ubuntu lane requires bwrap)

## Facts

- The socket test asserts only status.success(), with no stdout or stderr captured. — `crates/engine/src/sandbox.rs:5231-5238`
- Several neighbouring tests treat !status.success() from bwrap as a denial, so a start-up failure passes them silently. — `crates/engine/src/sandbox.rs:5175-5182, 5472, 5493, 5501, 5515, 6482, 6518`
- Every bwrap test is #[cfg(target_os = "linux")]; the mission host is darwin. — `crates/engine/src/sandbox.rs:5134,5192,5427,6445; env Platform: darwin`
- Linux cross-check is impractical here because the dependencies have C build scripts. — `Cargo.lock entries ring, aws-lc-sys`
- Production code ends before `mod tests {` at line 2711, so a byte compare of the file prefix proves the change is test-only. — `crates/engine/src/sandbox.rs:2710-2711`
- No existing identifier contains bwrap_probe or wrap_probe. — `Grep 'bwrap_probe|wrap_probe' over crates/ returned no files`

## Ambiguities & stale docs

- The user did not answer the planning questions, so the stated defaults were applied: platform-neutral helpers plus agent-judgement for the Linux-only code; deny-expecting neighbours included; the bwrap_can_apply smoke-skip left out of scope.
- bwrap_can_apply skips with a bare eprintln! when its smoke sandbox fails and does not use test_capability::skip, so KRANZ_REQUIRED_CAPABILITIES=bwrap on the ubuntu lane cannot catch it. Flagged for a separate ticket, not addressed here.

## Candidate knowledge updates

- validation/gates.md: Linux-only (#[cfg(target_os = "linux")]) tests cannot be contract-gated from the macOS mission host. Put logic in #[cfg(unix)] helpers with local unit tests, and type-check the Linux bodies via a temporary cfg widening.
