# Mission report — m-c6c5b2

**Goal:** Make scripts/check-actions-allowlist.py refuse, with a file:line error, every workflow `uses` reference it cannot read from a single line: block-scalar, anchored, aliased, tagged, flow, split or continued values, and every structural way of hiding a `uses` key from a line reader. Keep it offline and dependency-free, keep the repository's verified count unchanged, and give each refused shape a --self-test case.

Branch `kranz/mission-m-c6c5b2` (from `main`). Plan of record: [plan.md](plan.md).

## The plan

1 milestone, 3 features, gated by 9 contract assertions (8 command, 1 judgement).

1. **Every workflow uses reference the line reader cannot read is refused**
   - Refuse uses values that are not a plain or quoted single-line scalar — Repository: kranz.
   - Refuse structural ways of hiding a uses key from the line reader, and record the fix — Repository: kranz.

**Chosen approach:** Keep the line reader and add explicit refusals, one per shape that can hide a `uses` reference, each with a self-test case.
**Elapsed:** 37m 40s
**Tokens:** 238 in / 215446 out / 8255863 cache read / 721391 cache write
**Cost:** $8.03 actual vs $2.73–$16.29 estimated (expected $7.29)
**Interventions:** 0 (0 steers, 0 grant decisions, 0 revision rulings, 0 operator unblocks)

## Workspace
- **Isolation:** `worktree`
- **Worker/validator cwd:** `/var/folders/09/j5btthkd6_qb3trdtjs4wwd80000gn/T/kranz-wt-8fc3563e44c243a57868260c-m-c6c5b2-_integration`
- **Sandbox:** worker `off`; scrutiny `off`; functional `off`
- **Provider:** local-worktree (source isolation) · template: worktree · no workspace contract
- **Workspace contract:** no workspace contract (source isolation only)
- **Preflight:** preflight: 1 issue(s): [warn] command assertion [a3] uses '-d)', which was not found on PATH

## What shipped

### Milestone 1 — Every workflow uses reference the line reader cannot read is refused ✅

- ✅ **Refuse uses values that are not a plain or quoted single-line scalar** — 1 run
  Repository: kranz.
  - `045c5e1` [f-1-1] refuse uses values that are not a plain or quoted single-line scalar
  - ✓ --self-test exits 0 and contains literal (`uses: |`, `uses: |-`) and folded (`uses: >`, `uses: >-`) block scalar cases that assert refusal
  - ✓ The issue example (`- uses: |-` followed by an indented `some-owner/some-action@main`, next to a valid reference) exits nonzero with an error naming ci.yml:5
  - ✓ Values starting with &, *, !, {, [ are refused with file:line errors, each covered by a self-test case
  - ✓ An unclosed quoted value, an empty value (bare, with trailing comment, and with the value after a comment line), and a plain value continued on a deeper-indented next line are each refused with a self-test case
  - ✓ `python3 scripts/check-actions-allowlist.py` on the repository prints the same 'verified N ...' line as before the change and exits 0
- ✅ **Refuse structural ways of hiding a uses key from the line reader, and record the fix** — 1 run
  Repository: kranz.
  - `ad86997` [f-1-2] refuse structural ways of hiding a uses key from the line reader
  - ✓ A workflow containing U+2028 or NEL (\x85) that hides a `uses` line behind a fake block header exits nonzero with a ci.yml:<line> error; self-test case present
  - ✓ A second `---`, a `...` line and a `%YAML` directive are each refused while a single leading `---` is accepted; self-test cases present
  - ✓ `- ?` with the key on the next line, and an explicit `: value` line, are refused; self-test cases present
  - ✓ `- &k uses:`, `- !!str uses:`, `- *k :`, `- - uses:`, `- Uses:` and `- USES:` are each refused; self-test cases present
  - ✓ `- {"uses": x}`, `- {'uses': x}`, `- [ uses: x ]` and a flow mapping spanning lines are refused, while `branches: [main]` and `os: [ubuntu-latest, "windows-latest"]` stay legal; self-test cases present
  - ✓ A legal-syntax control fixture yields zero errors; all pre-existing self-tests pass; `python3 scripts/check-actions-allowlist.py` on the repo prints the same 'verified N ...' line as before and exits 0
  - ✓ CHANGELOG.md has a new `- Fixed:` line under `## Unreleased` describing the refusal
- ✅ **Self-test every forbidden line-break character** *(fix)* — 1 run
  Repository: kranz.
  - `4bb6f1f` [ms-1-fix-1-1] cover all 8 forbidden line-break characters in self-test
  - ✓ test_rejects_non_newline_linebreak_character_hiding_a_uses_line iterates FORBIDDEN_LINEBREAK_CHARS directly, with a subTest per character, covering U+000B, U+000C, U+001C, U+001D, U+001E, U+0085, U+2028 and U+2029
  - ✓ Each subTest asserts a ci.yml:4: error that contains the character's U+XXXX name and does not contain the raw character
  - ✓ A guard assertion checks that FORBIDDEN_LINEBREAK_NAMES keys exactly match the code points in FORBIDDEN_LINEBREAK_CHARS
  - ✓ python3 scripts/check-actions-allowlist.py --self-test exits 0
  - ✓ python3 scripts/check-actions-allowlist.py prints the same 'verified 73 SHA-pinned allowlisted uses references' line and exits 0

## Validation history

### ms-1 round 1 — Every workflow uses reference the line reader cannot read is refused

- [major] a9 — every refused shape must have a self-test case asserting the refusal — scripts/check-actions-allowlist.py:61 defines FORBIDDEN_LINEBREAK_CHARS = "\v\f\x1c\x1d\x1e\x85 " (8 distinct forbidden line-break characters, each individually named in FORBIDDEN_LINEBREAK_NAMES at l… [truncated]

Disposition: 1 fix feature(s) created.

### ms-1 round 2 — Every workflow uses reference the line reader cannot read is refused

No findings.

## Contract outcomes

- ✅ **[a1]** The checker's embedded self-test suite passes. *(command: `python3 scripts/check-actions-allowlist.py --self-test`)*
- ✅ **[a2]** The self-test source contains a literal block scalar `uses: |` case and a folded block scalar `uses: >` case, and the self-test passes. *(command: `grep -nE 'uses: *[|]' scripts/check-actions-allowlist.py && grep -nE 'uses: *>' scripts/check-actions-allowlist.py && python3 scripts/check-actions-allowlist.py --self-test`)*
- ✅ **[a3]** On the repository's own workflows the new checker exits 0 and prints exactly the same 'verified N SHA-pinned allowlisted uses references' line as the checker at the pinned base commit. *(command: `t=$(mktemp -d) && git show "$KRANZ_BASE_SHA:scripts/check-actions-allowlist.py" > "$t/base.py" && base=$(python3 "$t/base.py" --allowlist .github/actions-allowlist.json --workflows-dir .github/workflows 2>&1); brc=$?; head=$(python3 scripts/check-actions-allowlist.py 2>&1); hrc=$?; printf 'base_rc=%s\nbase=%s\nhead_rc=%s\nhead=%s\n' "$brc" "$base" "$hrc" "$head"; [ "$brc" -eq 0 ] && [ "$hrc" -eq 0 ] && [ "$base" = "$head" ] && printf '%s\n' "$head" | grep -Eq 'verified [1-9][0-9]* SHA-pinned allowlisted uses references'`)*
- ✅ **[a4]** Every unreadable or hidden `uses` shape, placed next to one valid allowlisted reference, makes the checker exit nonzero with a `ci.yml:<line>:` error. This includes the issue's `- uses: |-` block scalar, which must be reported at line 5. The shapes are block scalars, anchor/alias/tag values, flow values, unclosed quotes, values on the next line (including after a comment line), plain continuations, explicit `?`/`:` keys, anchored/tagged/aliased keys, nested `- -` sequences, flow mappings, key-value pairs in flow sequences, multi-line flow collections, case-variant keys, second documents, `...` markers, directives, and U+2028/NEL line breaks. *(command: `python3 - <<'PY'
import json, os, re, subprocess, sys, tempfile
NL = chr(10)
SHA = '3d3c42e5aac5ba805825da76410c181273ba90b1'
OK = 'actions/checkout@' + SHA
HEAD = ['jobs:', '  a:', '    steps:', '      - uses: ' + OK]
def body(*ls):
    return HEAD + list(ls)
cases = [
    ('block-literal-strip-issue-example', body('      - uses: |-', '          some-owner/some-action@main'), 5),
    ('block-literal', body('      - uses: |', '          ' + OK), 5),
    ('block-folded', body('      - uses: >', '          ' + OK), 5),
    ('block-folded-strip', body('      - uses: >-', '          ' + OK), 5),
    ('block-indicators-and-comment', body('      - uses: |2+ # pinned', '          ' + OK), 5),
    ('block-non-first-key', body('      - name: x', '        uses: >', '          ' + OK), 6),
    ('anchor-value', body('      - uses: &ref ' + OK), 5),
    ('alias-value', body('      - uses: *ref'), 5),
    ('tag-value', body('      - uses: !!str ' + OK), 5),
    ('flow-seq-value', body('      - uses: [' + OK + ']'), 5),
    ('unclosed-quote', body('      - uses: "' + OK, '          "'), 5),
    ('value-next-line', body('      - uses:', '          ' + OK), 5),
    ('value-after-comment-line', body('      - uses:', '          # pinned', '          ' + OK), 5),
    ('value-after-trailing-comment', body('      - uses: # pinned', '          ' + OK), 5),
    ('plain-continuation', body('      - uses: ' + OK, '          extra'), None),
    ('explicit-key', body('      - ? uses', '        : ' + OK), None),
    ('explicit-key-bare-marker', body('      - ?', '          uses', '        : ' + OK), None),
    ('anchor-on-key', body('      - &k uses: ' + OK), 5),
    ('tag-on-key', body('      - !!str uses: ' + OK), 5),
    ('alias-key', body('      - *k : ' + OK), 5),
    ('nested-sequence', body('      - - uses: ' + OK), 5),
    ('flow-map-double-quoted-key', body('      - {"uses": ' + OK + '}'), 5),
    ('flow-map-single-quoted-key', body("      - {'uses': " + OK + '}'), 5),
    ('flow-seq-pair', body('      - [ uses: ' + OK + ' ]'), 5),
    ('flow-multiline', body('      - {', '          "uses"', '          : ' + OK + ' }'), None),
    ('case-variant-title', body('      - Uses: ' + OK), 5),
    ('case-variant-upper', body('      - USES: ' + OK), 5),
    ('second-document', body('---', 'jobs:', '  b:', '    steps:', '      - uses: ' + OK), 5),
    ('document-end-marker', body('...'), 5),
    ('directive', ['%YAML 1.2', '---'] + HEAD, 1),
    ('u2028-line-break', body('      - name: foo # ' + chr(0x2028) + '- run: |', '        uses: ' + OK), None),
    ('nel-line-break', body('      - name: foo # ' + chr(0x85) + '- run: |', '        uses: ' + OK), None),
]
fails = []
for name, lines, line in cases:
    d = tempfile.mkdtemp()
    wf = os.path.join(d, 'wf')
    os.mkdir(wf)
    al = os.path.join(d, 'al.json')
    with open(al, 'w', encoding='utf-8') as f:
        json.dump({'github_owned_allowed': False, 'verified_allowed': False, 'patterns_allowed': [OK]}, f)
    with open(os.path.join(wf, 'ci.yml'), 'w', encoding='utf-8', newline='') as f:
        f.write(NL.join(lines) + NL)
    p = subprocess.run([sys.executable, 'scripts/check-actions-allowlist.py', '--allowlist', al, '--workflows-dir', wf], capture_output=True, text=True, encoding='utf-8', errors='replace', env=dict(os.environ, PYTHONIOENCODING='utf-8'))
    out = p.stdout + p.stderr
    want = 'ci[.]yml:' + (str(line) if line else '[0-9]+') + ':'
    ok = p.returncode != 0 and re.search(want, out) is not None
    print('PASS' if ok else 'FAIL', name, 'rc=' + str(p.returncode), ascii(out.strip()))
    if not ok:
        fails.append(name)
print('failed cases:', fails)
sys.exit(1 if fails else 0)
PY`)*
- ✅ **[a5]** A workflow using only legal, readable syntax exits 0 and verifies exactly 2 references. The syntax covers a single leading `---`, a quoted `"on":` key, single-line flow sequences of scalars, a quoted `uses` value, a trailing comment, a `run: |` block containing the text `uses:` and braces, and a plain scalar containing `${{ }}`, `&&` and `*`. *(command: `python3 - <<'PY'
import json, os, subprocess, sys, tempfile
NL = chr(10)
SHA = '3d3c42e5aac5ba805825da76410c181273ba90b1'
OK = 'actions/checkout@' + SHA
lines = ['---', 'name: control', '"on":', '  push:', '    branches: [main]', 'jobs:', '  a:', '    runs-on: ubuntu-latest', '    strategy:', '      matrix:', '        os: [ubuntu-latest, "windows-latest"]', '    steps:', '      - uses: ' + OK + ' # v7.0.1', '      - uses: "' + OK + '"', '        with:', '          fetch-depth: 0', '      - name: script', '        run: |', '          echo "uses: unpinned/action@v1"', '          echo {"a": [1]}', '      - run: echo ${{ matrix.os }} && echo a*b']
d = tempfile.mkdtemp()
wf = os.path.join(d, 'wf')
os.mkdir(wf)
al = os.path.join(d, 'al.json')
with open(al, 'w', encoding='utf-8') as f:
    json.dump({'github_owned_allowed': False, 'verified_allowed': False, 'patterns_allowed': [OK]}, f)
with open(os.path.join(wf, 'ci.yml'), 'w', encoding='utf-8', newline='') as f:
    f.write(NL.join(lines) + NL)
p = subprocess.run([sys.executable, 'scripts/check-actions-allowlist.py', '--allowlist', al, '--workflows-dir', wf], capture_output=True, text=True, encoding='utf-8', errors='replace', env=dict(os.environ, PYTHONIOENCODING='utf-8'))
print('rc=' + str(p.returncode))
print('stdout=' + ascii(p.stdout))
print('stderr=' + ascii(p.stderr))
sys.exit(0 if p.returncode == 0 and 'verified 2 SHA-pinned' in p.stdout else 1)
PY`)*
- ✅ **[a6]** The checker imports only Python standard-library modules and no networking or process-spawning module, so it stays offline and dependency-free. *(command: `python3 - <<'PY'
import ast, sys
src = open('scripts/check-actions-allowlist.py', encoding='utf-8').read()
mods = set()
for n in ast.walk(ast.parse(src)):
    if isinstance(n, ast.Import):
        mods |= {a.name.split('.')[0] for a in n.names}
    elif isinstance(n, ast.ImportFrom):
        mods.add((n.module or '').split('.')[0])
net = {'socket', 'urllib', 'http', 'ftplib', 'smtplib', 'ssl', 'subprocess', 'asyncio', 'requests', 'yaml', 'ruamel'}
bad = sorted(m for m in mods if m not in sys.stdlib_module_names or m in net)
print('imports:', sorted(mods))
print('refused:', bad)
sys.exit(1 if bad else 0)
PY`)*
- ✅ **[a7]** The mission does not change any workflow, the allowlist, or anything else under .github/. *(command: `git diff --stat --exit-code "$KRANZ_BASE_SHA" -- .github/`)*
- ✅ **[a8]** CHANGELOG.md gains a `- Fixed:` entry describing the checker's new refusal of unreadable `uses` references. *(command: `d=$(git diff "$KRANZ_BASE_SHA" -- CHANGELOG.md); printf '%s\n' "$d"; printf '%s\n' "$d" | grep -Eq '^\+- Fixed: .*uses'`)*
- ✅ **[a9]** Every shape the checker refuses has at least one --self-test case asserting the refusal. Each refusal message names the file, the line and why the shape is refused, without echoing raw line-break control characters. Legitimate syntax used by the repository's workflows is not refused. *(agent judgement)*

All assertions passed at the final contract gate (waivers, if any, appear in the validation history).
