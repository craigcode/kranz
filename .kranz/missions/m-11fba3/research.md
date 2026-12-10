# Research — m-11fba3

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- crates/engine/src/build_output.rs
- crates/engine/src/git_ops.rs
- crates/engine/src/config.rs
- crates/engine/src/orchestrator.rs
- docs/config-composition.md
- docs/notes/build-output-growth.md
- docs/knowledge/decisions/inviolable-invariants.md
- CHANGELOG.md
- .kranz/tickets/build-output-entry-literal-match.md
- .github/workflows/ci.yml
- .kranz/lessons/*.md

## External sources

- git show dc62b013 (ticket build-output-entry-literal-match)
- git-scm pathspec documentation (literal and icase magic)

## Facts

- The tracked-file guard passes the entry to git as an ordinary pathspec, so glob characters and a leading ':' are treated as pathspec magic — `crates/engine/src/git_ops.rs:2212 self.probe(&["ls-files", "-z", "--", rel_dir])`
- A guard error is thrown away: it is reported only as SkippedTracked { tracked_files: 0 } — `crates/engine/src/build_output.rs:114`
- Validation splits components on both '/' and backslash, while removal splits on '/' only — `crates/engine/src/config.rs:1533; crates/engine/src/build_output.rs:85`
- The orchestrator builds the per-entry decision detail with an exhaustive match on RemovalOutcome; adding a variant forces an orchestrator.rs change — `crates/engine/src/orchestrator.rs:1068-1108`
- Changing build_output.rs, config.rs, git_ops.rs or orchestrator.rs makes several knowledge notes stale (gates, mission-pipeline, glossary, inviolable-invariants, CONVENTIONS), and lessons.md in turn through its citation of inviolable-invariants — `grep of verified_against in docs/knowledge/**; CI job knowledge-refresh in .github/workflows/ci.yml:19-29`
- Windows CI runs the test matrix, so new tests must not create file names containing '*', '?' or ':' — `.github/workflows/ci.yml:149 os: [ubuntu-latest, windows-latest]`
- The test prefix build_output_entry_ is unused at the base commit — `Grep 'build_output_entry' over crates/: 0 matches`

## Ambiguities & stale docs

- The operator did not answer whether to add the case-insensitive literal count on top of the on-disk name check. This plan includes it, as recommended. It fails closed: on a case-sensitive filesystem, a tracked sibling differing only in case blocks removal. Reject the plan if a strictly single case mechanism is wanted.
- The Windows behaviour of a backslash entry was never run. After this change such an entry is refused by validation on every platform, so the Windows walk is no longer reachable with one.
- Git tries an exact-prefix match before a wildmatch, so the old glob gap mostly over-counted, which errs toward keeping files. The unsafe directions were ':' magic (e.g. :(attr:...)) and case. All are closed by the literal, case-insensitive pathspec.

## Candidate knowledge updates

- docs/knowledge/decisions/inviolable-invariants.md: build-output bullets gain the backslash refusal, the exact on-disk name check, the literal case-insensitive tracked-file count, and the recorded reason on a failed check
