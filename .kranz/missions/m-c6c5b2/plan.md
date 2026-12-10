# Mission plan — m-c6c5b2

**Goal:** Make scripts/check-actions-allowlist.py refuse, with a file:line error, every workflow `uses` reference it cannot read from a single line: block-scalar, anchored, aliased, tagged, flow, split or continued values, and every structural way of hiding a `uses` key from a line reader. Keep it offline and dependency-free, keep the repository's verified count unchanged, and give each refused shape a --self-test case.

Branch `kranz/mission-m-c6c5b2` (from `main`). Approved plan of record; the machine-readable twin is [plan.json](plan.json). Live status: `kranz status` or the dashboard.

## Authority granted on approval

Approving this plan grants the following to the mission's sessions with no further prompt.

**Commands** (2; each is a prefix, so `x` also allows `x <anything>`):
- `python3 scripts/check-actions-allowlist.py`
- `python3 scripts/check-actions-allowlist.py --self-test`

**Write paths** (2; glob patterns the mission may change):
- `scripts/check-actions-allowlist.py`
- `CHANGELOG.md`

## Cost estimate

Estimated **$2.73 – $16.29** (expected ~$7.29). Rough estimate — live usage is authoritative; based on 71 completed mission(s).

## Considered alternatives

**Chosen approach:** Keep the line reader and add explicit refusals, one per shape that can hide a `uses` reference, each with a self-test case. The user asked to refuse rather than parse, with no YAML library. The planner's stated defaults are applied because the open scoping questions were not answered: refuse anchors, aliases and tags workflow-wide; allow only a single leading `---`; refuse flow mappings, key-value pairs in flow sequences and multi-line flow collections; refuse case-variant `Uses` keys. There are two sequential features because both edit the same file.

Rejected shapes:
- **Write a minimal YAML subset parser in the script and check the parsed `uses` values** — The user explicitly said refuse, do not parse; a hand-written parser is a larger attack surface and would itself need the fidelity checks this mission avoids
- **Refuse anchors, tags and aliases only on `uses` keys or values, and allow them elsewhere** — Keeps GitHub's anchor feature usable, but an anchor or alias defined elsewhere could bring in a `uses` key, so a line reader could no longer guarantee it had seen every reference
- **A single feature doing all refusals at once** — Over 25 refused shapes plus tests risks exceeding one worker session's budget; splitting value-shape and structural refusals keeps each feature reviewable

## Validation contract

Defined before any feature; gates mission completion.

- **[a1]** The checker's embedded self-test suite passes.
  `python3 scripts/check-actions-allowlist.py --self-test`
- **[a2]** The self-test source contains a literal block scalar `uses: |` case and a folded block scalar `uses: >` case, and the self-test passes.
  `grep -nE 'uses: *[|]' scripts/check-actions-allowlist.py && grep -nE 'uses: *>' scripts/check-actions-allowlist.py && python3 scripts/check-actions-allowlist.py --self-test`
- **[a3]** On the repository's own workflows the new checker exits 0 and prints exactly the same 'verified N SHA-pinned allowlisted uses references' line as the checker at the pinned base commit.
  `t=$(mktemp -d) && git show "$KRANZ_BASE_SHA:scripts/check-actions-allowlist.py" > "$t/base.py" && base=$(python3 "$t/base.py" --allowlist .github/actions-allowlist.json --workflows-dir .github/workflows 2>&1); brc=$?; head=$(python3 scripts/check-actions-allowlist.py 2>&1); hrc=$?; printf 'base_rc=%s\nbase=%s\nhead_rc=%s\nhead=%s\n' "$brc" "$base" "$hrc" "$head"; [ "$brc" -eq 0 ] && [ "$hrc" -eq 0 ] && [ "$base" = "$head" ] && printf '%s\n' "$head" | grep -Eq 'verified [1-9][0-9]* SHA-pinned allowlisted uses references'`
- **[a4]** Every unreadable or hidden `uses` shape, placed next to one valid allowlisted reference, makes the checker exit nonzero with a `ci.yml:<line>:` error. This includes the issue's `- uses: |-` block scalar, which must be reported at line 5. The shapes are block scalars, anchor/alias/tag values, flow values, unclosed quotes, values on the next line (including after a comment line), plain continuations, explicit `?`/`:` keys, anchored/tagged/aliased keys, nested `- -` sequences, flow mappings, key-value pairs in flow sequences, multi-line flow collections, case-variant keys, second documents, `...` markers, directives, and U+2028/NEL line breaks.
  `python3 - <<'PY'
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
PY`
- **[a5]** A workflow using only legal, readable syntax exits 0 and verifies exactly 2 references. The syntax covers a single leading `---`, a quoted `"on":` key, single-line flow sequences of scalars, a quoted `uses` value, a trailing comment, a `run: |` block containing the text `uses:` and braces, and a plain scalar containing `${{ }}`, `&&` and `*`.
  `python3 - <<'PY'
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
PY`
- **[a6]** The checker imports only Python standard-library modules and no networking or process-spawning module, so it stays offline and dependency-free.
  `python3 - <<'PY'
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
PY`
- **[a7]** The mission does not change any workflow, the allowlist, or anything else under .github/.
  `git diff --stat --exit-code "$KRANZ_BASE_SHA" -- .github/`
- **[a8]** CHANGELOG.md gains a `- Fixed:` entry describing the checker's new refusal of unreadable `uses` references.
  `d=$(git diff "$KRANZ_BASE_SHA" -- CHANGELOG.md); printf '%s\n' "$d"; printf '%s\n' "$d" | grep -Eq '^\+- Fixed: .*uses'`
- **[a9]** Every shape the checker refuses has at least one --self-test case asserting the refusal. Each refusal message names the file, the line and why the shape is refused, without echoing raw line-break control characters. Legitimate syntax used by the repository's workflows is not refused. *(agent judgement)*
## Contract lint

Each `check: command` assertion above was run once against the untouched base tree at approval time. Suspects are assertions that already pass (or could not reach a verdict) before this plan's work lands — a possible polarity/vacuity bug in the assertion itself. This never blocks approval.

author-bug suspects (already pass / no verdict on the untouched base): [a1] python3 scripts/check-actions-allowlist.py --self-test; [a5] python3 - <<'PY'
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
PY; [a6] python3 - <<'PY'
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
PY; [a7] git diff --stat --exit-code "$KRANZ_BASE_SHA" -- .github/
base-expected-to-fail (benign): [a2] grep -nE 'uses: *[|]' scripts/check-actions-allowlist.py && grep -nE 'uses: *>' scripts/check-actions-allowlist.py && python3 scripts/check-actions-allowlist.py --self-test; [a3] t=$(mktemp -d) && git show "$KRANZ_BASE_SHA:scripts/check-actions-allowlist.py" > "$t/base.py" && base=$(python3 "$t/base.py" --allowlist .github/actions-allowlist.json --workflows-dir .github/workflows 2>&1); brc=$?; head=$(python3 scripts/check-actions-allowlist.py 2>&1); hrc=$?; printf 'base_rc=%s\nbase=%s\nhead_rc=%s\nhead=%s\n' "$brc" "$base" "$hrc" "$head"; [ "$brc" -eq 0 ] && [ "$hrc" -eq 0 ] && [ "$base" = "$head" ] && printf '%s\n' "$head" | grep -Eq 'verified [1-9][0-9]* SHA-pinned allowlisted uses references'; [a4] python3 - <<'PY'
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
PY; [a8] d=$(git diff "$KRANZ_BASE_SHA" -- CHANGELOG.md); printf '%s\n' "$d"; printf '%s\n' "$d" | grep -Eq '^\+- Fixed: .*uses'

Lint commands ran under shell: sh

named contract gates (defect classes):
- vacuous-filter: PASS
- wrong-polarity: PASS
- host-shell-syntax: PASS
- passes-on-base: FAIL
  [a1] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `python3 scripts/check-actions-allowlist.py --self-test`
  [a5] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `python3 - <<'PY'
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
  PY`
  [a6] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `python3 - <<'PY'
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
  PY`
  [a7] already exits zero on the untouched base tree — a correctly-scoped "the work landed" assertion must FAIL before the work lands: `git diff --stat --exit-code "$KRANZ_BASE_SHA" -- .github/`
- env-sensitive: PASS
- swallowed-output: FAIL
  [a3] captures `$t` from a command substitution but never prints it outside a pipe — a failure leaves no evidence; use the visible form instead: `out=$(cmd 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'`: `t=$(mktemp -d) && git show "$KRANZ_BASE_SHA:scripts/check-actions-allowlist.py" > "$t/base.py" && base=$(python3 "$t/base.py" --allowlist .github/actions-allowlist.json --workflows-dir .github/workflows 2>&1); brc=$?; head=$(python3 scripts/check-actions-allowlist.py 2>&1); hrc=$?; printf 'base_rc=%s\nbase=%s\nhead_rc=%s\nhead=%s\n' "$brc" "$base" "$hrc" "$head"; [ "$brc" -eq 0 ] && [ "$hrc" -eq 0 ] && [ "$base" = "$head" ] && printf '%s\n' "$head" | grep -Eq 'verified [1-9][0-9]* SHA-pinned allowlisted uses references'`


## Milestone 1 — Every workflow uses reference the line reader cannot read is refused

### 1.1 Refuse uses values that are not a plain or quoted single-line scalar

Repository: kranz. Only edit `scripts/check-actions-allowlist.py`. Do not touch `.github/` or any other file, and do not edit CHANGELOG.md (a later feature does that). The script is a stdlib-only Python checker run in CI as `python3 scripts/check-actions-allowlist.py --self-test` and `python3 scripts/check-actions-allowlist.py`. It reads `.github/workflows/*.yml|*.yaml` line by line with regexes (no YAML library; do NOT add one, and do not import subprocess, socket, urllib, http or any third-party module). Each `uses:` value must be an exact entry of `.github/actions-allowlist.json` `patterns_allowed`. The embedded unittest class `CheckActionsAllowlistTests` is the self-test; follow its style (`_write_fixture`, a valid `actions/checkout@{self.SHA_A}` reference placed alongside each evasion so the zero-references backstop is not what fails).

BUG: in `extract_workflow_uses`, `BLOCK_SCALAR_RE` matches `- uses: |-` as a block-scalar header (the seq_key group swallows `uses:`), so the line and its indented content are skipped and never counted or checked. A file with `      - uses: actions/checkout@<allowlisted sha>` followed by `      - uses: |-` / `          some-owner/some-action@main` prints 'verified 1 ...' and exits 0.

REQUIRED BEHAVIOUR (each is an error string `f"{path}:{lineno}: <reason>"` appended to the errors list, where lineno is the line of the `uses` key; the checker then exits 1):
1. A `uses` key whose value (after stripping a trailing ` #` comment) starts with `|` or `>` is refused as a block scalar. This applies with any chomping/indentation indicators (`|-`, `|+`, `>-`, `|2+`), with a trailing comment, with and without a leading `- `, and when `uses` is not the first key of the step (e.g. `        uses: >` under `      - name: x`). Detect this BEFORE the generic block-scalar skip. Still skip the block's content lines afterwards so they are not misread.
2. A value starting with `&` (anchor), `*` (alias) or `!` (tag) is refused, even when a plain reference follows the anchor/tag on the same line.
3. A value starting with `{` or `[` (flow collection), or with `@`, `` ` `` or `%`, is refused.
4. A value that opens a quote (`"` or `'`) without the matching close on the same line, or has anything other than a ` #` comment after the closing quote, is refused.
5. An empty value is refused with a message saying the value must be on the same line as the key: `uses:` alone, `uses: # comment`, and a `uses:` whose value comes after an intervening comment line. Keep the existing behaviour that this is an error.
6. A non-empty plain value that continues onto the next line is refused at the `uses` line. That is the case when the next non-blank, non-comment line is indented deeper than the column where the `uses` key starts (column 8 for `      - uses:`), since YAML folds it into the value. A following sibling key at the same column (e.g. `        with:`) is fine.

MUST KEEP: the repository's own workflows still pass with the same count. Before changing anything, run `python3 scripts/check-actions-allowlist.py` and record the 'verified N SHA-pinned allowlisted uses references' line; it must be byte-identical afterwards. Do not change that success message. Single-line plain and quoted values with trailing comments stay accepted, `run: |` blocks containing the text `uses:` stay ignored, and all existing self-tests keep passing.

TESTS: write the self-test cases first, then implement. Add a test method, one subTest per shape, asserting a nonzero error count and that an error contains `ci.yml:<expected line>:`. Include the exact issue example (`      - uses: |-` then `          some-owner/some-action@main` next to a valid reference, error at line 5), literal `uses: |` and folded `uses: >` cases, and one case for each of points 1-6 above.

Done when:
- --self-test exits 0 and contains literal (`uses: |`, `uses: |-`) and folded (`uses: >`, `uses: >-`) block scalar cases that assert refusal
- The issue example (`- uses: |-` followed by an indented `some-owner/some-action@main`, next to a valid reference) exits nonzero with an error naming ci.yml:5
- Values starting with &, *, !, {, [ are refused with file:line errors, each covered by a self-test case
- An unclosed quoted value, an empty value (bare, with trailing comment, and with the value after a comment line), and a plain value continued on a deeper-indented next line are each refused with a self-test case
- `python3 scripts/check-actions-allowlist.py` on the repository prints the same 'verified N ...' line as before the change and exits 0

### 1.2 Refuse structural ways of hiding a uses key from the line reader, and record the fix

Repository: kranz. Only edit `scripts/check-actions-allowlist.py` and `CHANGELOG.md`. Do not touch `.github/`. The script is a stdlib-only line-by-line Python checker for GitHub workflow `uses:` pins (no YAML library; do NOT add one, and do not import subprocess, socket, urllib, http or any third-party module). A previous feature already makes it refuse unreadable `uses` VALUES: block scalars, anchors/aliases/tags, flow, unclosed quotes, values on the next line and plain continuations. This feature refuses the remaining STRUCTURAL ways a real YAML `uses` key can hide from the line regexes. Errors use the existing format `f"{path}:{lineno}: <reason>"` and make the checker exit 1. Do not echo raw control or line-break characters in messages; use repr or a U+XXXX name.

REFUSE (outside block-scalar content and comments; each with a self-test case placed next to one valid `actions/checkout@{self.SHA_A}` reference, in the style of the existing `CheckActionsAllowlistTests`):
1. Line-break mismatch. Python's `str.splitlines()` also splits on \v, \f, \x1c, \x1d, \x1e, \x85, U+2028 and U+2029, which YAML 1.2 does not treat as line breaks. With `      - name: foo # <U+2028>- run: |` followed by `        uses: x`, the checker sees a fake `- run: |` header at column 0 and skips the real `uses` line. Refuse any workflow containing any of those characters, reporting the 1-based line counted by `\n`. Split lines on `\n` (dropping a trailing `\r`) rather than `splitlines()`.
2. Multi-document and directives. A bare `---` line (optionally with a trailing comment) is allowed only as the first non-blank, non-comment line of the file. Any other `---`, a `---` with content after it, any `...` document-end line, and any line starting with `%` at column 0 (`%YAML`, `%TAG`) are refused.
3. Explicit keys. Extend the existing `? ` refusal to a `?` followed by whitespace OR end of line, after any number of `- ` prefixes (e.g. `      - ?` alone). Also refuse a line whose first token after indentation and any `- ` prefixes is `:` followed by whitespace or end of line (explicit value line).
4. Node properties anywhere. Refuse `&` (anchor), `*` (alias) and `!` (tag) when they begin a node: at line start after indentation and any `- ` prefixes, or right after `key:` and spaces. Examples: `- &k uses: x`, `- !!str uses: x`, `- *k : x`, `env: &e`, `steps: *s`. A `*` or `&` inside a plain scalar (`run: echo a*b && c`) is not a node start and must stay legal.
5. Nested sequences. A `uses` key preceded by more than one `- ` (e.g. `      - - uses: x`) is refused. Generalise the prefix used by the uses/quoted-key/explicit-key regexes to any number of `- ` so these are seen.
6. Case variants. A plain key that equals `uses` case-insensitively but not exactly (`Uses:`, `USES:`) is refused.
7. Flow collections. A `{` that begins a node (not part of `${{`) is a flow mapping and is refused. This covers `- {"uses": x}` and `- {'uses': x}`, which the current `FLOW_USES_RE` misses because the quote sits between `uses` and `:`. Keep the word 'flow-mapping' in this message: the existing test asserts it and expects exactly one error for `- { uses: actions/checkout@v4 }`. A `[` that begins a node is a flow sequence. It is refused if it does not close on the same line (ignoring brackets inside quotes), or if it contains a `{`, a `?` entry, a `:` outside quotes followed by whitespace, `,`, `]` or end of line, or a `:` immediately after a closing quote (e.g. `- [ uses: x ]`). Single-line sequences of plain or quoted scalars, such as `branches: [main]`, `types: [opened, synchronize]`, `os: [ubuntu-latest, "windows-latest"]` and `[]`, stay legal.

MUST KEEP: before changing anything, run `python3 scripts/check-actions-allowlist.py` and record the 'verified N SHA-pinned allowlisted uses references' line. It must be byte-identical afterwards (do not change that message), and the repo's workflows must still exit 0. Quoted non-`uses` keys such as `"on":` and `"with":` stay legal, `run: |` blocks containing `uses:` or braces stay ignored, and every existing self-test keeps passing. The existing test `test_rejects_uses_keys_the_plain_pattern_cannot_see` asserts exactly one error, containing 'forbidden', for `? uses` followed by `        : untrusted/action@v1`. Either avoid a second error for the `:` line that follows an already-refused `?` key, or relax only that assertion to at least one error with 'forbidden' in each; keep 'forbidden' in explicit-key messages. Also add a self-test control fixture combining legal syntax (a leading `---`, `"on":`, single-line flow sequences, a quoted `uses` value, a `run: |` block mentioning `uses:` and `{...}`, and `run: echo ${{ matrix.os }} && echo a*b`) that yields zero errors and the expected count.

CHANGELOG: under `## Unreleased` in CHANGELOG.md, add one line starting `- Fixed: ` stating that `scripts/check-actions-allowlist.py` now refuses, with a file and line error, a workflow `uses` reference it cannot read from one line, for example a block scalar, anchor, alias, tag, flow collection, explicit key, extra YAML document or non-newline line break. Match the terse style of neighbouring entries.

Done when:
- A workflow containing U+2028 or NEL (\x85) that hides a `uses` line behind a fake block header exits nonzero with a ci.yml:<line> error; self-test case present
- A second `---`, a `...` line and a `%YAML` directive are each refused while a single leading `---` is accepted; self-test cases present
- `- ?` with the key on the next line, and an explicit `: value` line, are refused; self-test cases present
- `- &k uses:`, `- !!str uses:`, `- *k :`, `- - uses:`, `- Uses:` and `- USES:` are each refused; self-test cases present
- `- {"uses": x}`, `- {'uses': x}`, `- [ uses: x ]` and a flow mapping spanning lines are refused, while `branches: [main]` and `os: [ubuntu-latest, "windows-latest"]` stay legal; self-test cases present
- A legal-syntax control fixture yields zero errors; all pre-existing self-tests pass; `python3 scripts/check-actions-allowlist.py` on the repo prints the same 'verified N ...' line as before and exits 0
- CHANGELOG.md has a new `- Fixed:` line under `## Unreleased` describing the refusal
