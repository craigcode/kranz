# UTC timestamp contract change

The operator approved the `time` migration and six Rust field changes on 2026-12-12. This is the contract change request for [replace-chrono](../../.kranz/tickets/replace-chrono.md). A desktop lockfile entry remains open.

## D-X decision

Use `time` and keep Kranz's wire format in [Timestamp](../../crates/engine/src/timestamp.rs). [RustSec RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) identifies all `chrono` releases as unmaintained. It lists `time` and `jiff` as alternatives. Neither default formatter reproduced every signed timestamp in a comparison against 0.4.45.

| Property | Selected `time` 0.3.54 | Evaluated `jiff` 0.2.37 |
| --- | --- | --- |
| Calendar | UTC instants, fixed offsets and calendar dates cover the existing uses. | Named zones are available with additional features. The harness uses UTC. |
| Compatibility | Accepts excess fractional digits with truncation. Leap seconds and exact output width need explicit handling. | Rejects excess fractional digits in the tested parser. Leap seconds and exact output width also need explicit handling. |
| Dependencies | Already locked in both workspaces. Formatting, macros, parsing and extended dates add one root entry, `time-macros`. | With only `std`, the resolution added seven root entries and eight desktop entries. |
| Rust and licensing | Rust 1.88, MIT or Apache-2.0. | Rust 1.70, Unlicense or MIT. |

The repository license policy already covers the tested graphs. No new license exception is needed.

## Rust and wire compatibility

The six affected fields are `Event.ts`, `EventKind::StandardsWaiverApproved.expires_at`, `Mission.created_at`, `WorkerRun.started_at`, `WorkerRun.ended_at` and `WorkspaceLifecycle.ts`. Existing Rust callers constructing them should use `kranz_engine::timestamp::Timestamp`. The optional worker end remains optional and is omitted when unset. Consumers doing calendar arithmetic use `time::SignedDuration` and `time::Date`.

The JSON names, event variants, hashing algorithm and seal keys are unchanged. Old logs require no rewriting. Offsets normalize to UTC. Machine timestamps end in `Z` and report timestamps retain `+00:00`. Deadlines that previously omitted subseconds keep whole seconds. Preserve zero, three, six or nine fractional digits and explicit leap seconds. For example, `.120Z` and `.12Z` denote the same instant but have different signed bytes.

Run `cargo test --workspace --locked --test timestamp_compat`. The [compatibility tests](../../crates/engine/tests/timestamp_compat.rs) read a fixed pre-migration v2 chain, re-seal it with a synthetic key, reject a one-nanosecond change and cover state, ticket notes, leap seconds and calendar boundaries. The fixtures contain no operator data.

## Remaining desktop exception

The root workspace no longer resolves `chrono`. Its Cargo Deny exception is removed. The desktop workspace still locks `chrono` through the optional `tauri-utils` → `serde_with` edge. The all-target build graph does not activate that dependency. Cargo Audit still reads the entire lockfile and reports the informational advisory without the desktop exception.

[The desktop check](../../scripts/check-desktop-backports.py) rejects a new parent or active `chrono` dependency. Keep the ticket open until upstream removes the unused edge. Then refresh the desktop lockfile, remove that exception, restore the maintenance policy sentence and run Cargo Deny and all three audits. Keep the independent GTK backport rules intact.
