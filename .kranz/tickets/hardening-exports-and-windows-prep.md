---
title: Scrub trace/corpus exports on read and stop running cargo as Administrator on Windows
priority: 2
schedule: once
---

## Goal

Ensure `export-traces` and `export-corpus` never emit unredacted credentials from historical event logs, and remove elevated `cargo run` execution from `scripts/prepare-windows-appcontainer.ps1`.

## Context

Found during the 2026-12-09 audit of `main` at v0.6.0:

1. **Missing secret scrubbing on read/export (`crates/engine/src/trace_export.rs`, `crates/engine/src/corpus_export.rs`):**
   - Unlike `crates/cli/src/otel/map.rs`, neither `export_validated_traces` nor `export_corpus` runs `crate::scrub::scrub` on exported strings (`feature.spec`, `feature.validation_criteria`, `report.summary`, `report.test_evidence`, `GrantRequested.command`, `UserMessage.text`, `MilestoneBlocked.reason`, divergence `reason`). Any unredacted secret in a historical or committed `events.jsonl` is written raw to fine-tuning/corpus JSONL files.
2. **Elevated Administrator `cargo run` (`scripts/prepare-windows-appcontainer.ps1`):**
   - Documented to be run from an elevated Administrator PowerShell prompt after reboot, the script invokes `& cargo run --locked ... -- sandbox-prepare` directly under elevation, causing ambient `cargo`, `rustc`, `build.rs` scripts, proc-macros, and `.cargo/config.toml` hooks to execute with Administrator privileges.

## Scoping answers

- Apply `crate::scrub::scrub` deterministically to all exported free-text, command, and reason fields in `trace_export.rs` and `corpus_export.rs`.
- Update `scripts/prepare-windows-appcontainer.ps1` to accept an explicit path to a pre-built `kranz.exe` (defaulting to the already-built binary under `target/` only if it exists, failing with clear instructions to build unprivileged first rather than invoking `cargo run` under elevation). Update docs referencing the script if needed.

## Acceptance hints

- Unit tests in `trace_export.rs` and `corpus_export.rs` feeding synthetic secrets in `feature.spec`, `report.test_evidence`, `GrantRequested.command`, and `UserMessage.text` and asserting no raw secret appears in exported JSONL.
- Verification that `scripts/prepare-windows-appcontainer.ps1` never invokes `cargo` and fails clearly when no pre-built `kranz.exe` is present.
- Anti-vacuity: test filters match only newly added tests.
