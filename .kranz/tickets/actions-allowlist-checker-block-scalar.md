---
state: done
state-note: "Delivered by mission m-c6c5b2 in craigcode/kranz#289 on 2026-12-10."
title: Make the actions allowlist checker refuse a uses value it cannot read on one line
priority: 2
schedule: once
---

## Goal

`scripts/check-actions-allowlist.py` fails on any workflow `uses:` whose value it cannot read from the same line. Today a block scalar gets past it.

## Context

Found on 2026-12-09 on main at v0.6.0. The checker reads workflow files line by line with a regular expression. It already refuses flow mappings and quoted keys, and it reports an empty `uses:` whose value sits on the next line.

A block scalar is not covered. This step passes the checker when the file also holds one valid reference:

```yaml
- uses: |-
    some-owner/some-action@main
```

The checker printed "verified 1 SHA-pinned allowlisted uses references" and exited 0. The block scalar reference was not counted or checked.

The repository's selected-actions setting on GitHub still refuses an action that is not listed, so this is a gap in the second line of defence and not a way to run an unlisted action here. The checker is what a reviewer relies on to say a workflow change is pinned.

Related: `actions-allowlist-setting-drift-check`. Not in scope here: the checker does not see an action that an allowed action calls (the nested `actions/attest` commit added to the allowlist by hand on 2026-12-09).

## Scoping answers

- Refuse, do not parse: a `uses:` value that starts with `|` or `>`, is an anchor or alias, a tag, or anything else that is not a plain or quoted single-line scalar is an error naming the file and line.
- Look for other ways to hide a reference from a line reader and add each as a refused case: a `uses` key split from its value by a comment line, a multi-document file, a key written with an explicit `?` marker.
- Keep the checker offline and dependency-free. Do not add a YAML library.
- Every refused shape gets a case in the script's `--self-test`.

## Acceptance hints

- `python3 scripts/check-actions-allowlist.py --self-test` exits 0 and includes a block scalar case, literal and folded, that the checker refuses.
- The checker still passes on the repository's own workflows with the same count of verified references as before the change.
- A fixture with the block scalar above next to a valid reference exits nonzero.
