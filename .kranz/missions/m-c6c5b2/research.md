# Research — m-c6c5b2

Evidence behind the approved plan (roadmap M1 / repo-knowledge-store slice 1). Candidate knowledge updates feed `docs/knowledge/`.

## Files & docs read

- scripts/check-actions-allowlist.py
- .github/workflows/*.yml
- CHANGELOG.md
- .kranz/lessons/m-4a7065.md
- .kranz/lessons/m-bb5321.md

## External sources

- git log -- scripts/check-actions-allowlist.py (a0cb0145, ecd30a4e)

## Facts

- BLOCK_SCALAR_RE treats `- uses: |-` as a block-scalar header and skips it, so the reference is never read — `scripts/check-actions-allowlist.py:31-34,139-154`
- FLOW_USES_RE misses `{"uses": x}` because a quote separates `uses` from `:`; nothing detects `[ uses: x ]` — `scripts/check-actions-allowlist.py:35`
- EXPLICIT_KEY_RE needs whitespace after `?`, so a bare `- ?` line is not refused — `scripts/check-actions-allowlist.py:40`
- splitlines() breaks lines on U+2028, NEL and similar characters that YAML 1.2 does not, which lets a comment fake a block header — `scripts/check-actions-allowlist.py:126`
- The repository's workflows use no anchors, tags, document markers or flow mappings; their only flow syntax is single-line scalar sequences — `grep over .github/workflows (branches: [main], os: [...], types: [...], needs: [build, sbom], language: [...])`

## Ambiguities & stale docs

- Default chosen without an answer: anchors, aliases and tags are refused workflow-wide
- Default chosen without an answer: a single leading `---` is allowed
- Default chosen without an answer: flow mappings, key-value pairs in flow sequences and multi-line flow collections are refused
- Default chosen without an answer: case-variant `Uses:` keys are refused because it is unconfirmed whether GitHub matches keys without regard to case
