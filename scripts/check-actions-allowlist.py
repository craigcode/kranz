#!/usr/bin/env python3
"""Verify GitHub Actions workflow `uses:` pins and repository allowlist policy.

Every `uses:` reference across `.github/workflows/*.yml` and `*.yaml` must:
1. Pin an immutable full-length 40-character lowercase hexadecimal commit SHA
   (`<owner>/<repo>(/<subpath>)?@<40-hex-sha>`).
2. Match, by exact string equality, one entry in `.github/actions-allowlist.json`
   `patterns_allowed`. There is no wildcard matching and no shortcut for
   `actions/*` or `github/*`: `github_owned_allowed` and `verified_allowed` must
   both stay `false` so policy enforcement admits only commits that were
   actually reviewed and stays offline and deterministic.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_ALLOWLIST = ROOT / ".github" / "actions-allowlist.json"
DEFAULT_WORKFLOWS_DIR = ROOT / ".github" / "workflows"

USES_LINE_RE = re.compile(
    r"^(?P<prefix>\s*(?:-\s+)*)(?P<key>uses)\s*:\s*(?P<rest>.*?)\s*$", re.IGNORECASE
)
BLOCK_SCALAR_RE = re.compile(
    r"^(?P<indent>\s*)(?:-\s*(?P<seq_key>[A-Za-z0-9_.-]+\s*:\s*)?|[A-Za-z0-9_.-]+\s*:\s*)"
    r"[|>][0-9+-]*(?:\s+#.*)?\s*$"
)
FLOW_USES_RE = re.compile(r"""(?<!\$)\{[^{}]*\buses["']?\s*:""", re.IGNORECASE)
# A quoted mapping key (`"uses": x`, `'uses': x`) or an explicit one (`? uses`).
# YAML reads these as the same key the plain-key pattern above matches, so a
# checker that only knows the plain spelling would wave the reference through.
QUOTED_KEY_RE = re.compile(r"""^\s*(?:-\s+)*(?P<quote>["'])(?P<key>.*?)(?P=quote)\s*:""")
EXPLICIT_KEY_RE = re.compile(r"^\s*(?:-\s+)*\?(?:\s|$)")
EXPLICIT_VALUE_RE = re.compile(r"^\s*(?:-\s+)*:(?:\s|$)")
# A `&anchor`, `*alias` or `!tag` node property starting a node: either right
# at the start of a (possibly nested-sequence) line, or right after `key: `.
# Any of these can carry a `uses` key out of the plain-key regex's view.
# A quoted key needs no space after its colon (`"steps":[...]` is valid YAML),
# so the space is required only after a plain key.
NODE_PROPERTY_RE = re.compile(
    r"""^\s*(?:-\s+)*(?:[A-Za-z_][\w.-]*\s*:\s+|(?:"(?:[^"\\]|\\.)*"|'(?:[^']|'')*')\s*:\s*)?[&*!]"""
)
# A `{` that begins a node (flow mapping) or a `[` that begins a node (flow
# sequence), in either a sequence-entry or a mapping-value position.
FLOW_MAP_START_RE = re.compile(
    r"""^\s*(?:-\s+)*(?:[A-Za-z_][\w.-]*\s*:\s+|(?:"(?:[^"\\]|\\.)*"|'(?:[^']|'')*')\s*:\s*)?\{"""
)
FLOW_SEQ_START_RE = re.compile(
    r"""^\s*(?:-\s+)*(?:[A-Za-z_][\w.-]*\s*:\s+|(?:"(?:[^"\\]|\\.)*"|'(?:[^']|'')*')\s*:\s*)?\["""
)
# Line-break characters `str.splitlines()` treats as breaks but YAML 1.2 does
# not; a line hidden behind one of these is invisible to our `\n`-based
# line reader even though a real YAML parser reads it as one physical line.
FORBIDDEN_LINEBREAK_CHARS = "\v\f\x1c\x1d\x1e\x85\u2028\u2029"
FORBIDDEN_LINEBREAK_NAMES = {
    0x0B: "U+000B (vertical tab)",
    0x0C: "U+000C (form feed)",
    0x1C: "U+001C (file separator)",
    0x1D: "U+001D (group separator)",
    0x1E: "U+001E (record separator)",
    0x85: "U+0085 (NEL)",
    0x2028: "U+2028 (line separator)",
    0x2029: "U+2029 (paragraph separator)",
}
ACTION_REF_RE = re.compile(
    r"^(?P<owner>[A-Za-z0-9_.-]+)/(?P<repo>[A-Za-z0-9_.-]+)(?P<subpath>(?:/[A-Za-z0-9_.-]+)*)@(?P<ref>.+)$"
)
SHA40_RE = re.compile(r"^[0-9a-f]{40}$")
# A block-scalar header value with nothing but the `|`/`>` indicator and
# optional chomping/indentation digits, e.g. `|-`, `>+`, `|2+`.
BLOCK_SCALAR_VALUE_RE = re.compile(r"^[|>][0-9+-]*$")


def strip_yaml_comment(raw: str) -> str:
    """Strip a trailing YAML `#` comment while respecting single/double quotes."""
    in_single = False
    in_double = False
    escaped = False
    for idx, ch in enumerate(raw):
        if escaped:
            escaped = False
            continue
        if in_double and ch == "\\":
            escaped = True
            continue
        if ch == "'" and not in_double:
            in_single = not in_single
            continue
        if ch == '"' and not in_single:
            in_double = not in_double
            continue
        if ch == "#" and not in_single and not in_double:
            if idx == 0 or raw[idx - 1].isspace():
                return raw[:idx].rstrip()
    return raw.rstrip()


def multiline_quote(line: str) -> bool:
    """Refuse a quoted key or value that would change the next line's context."""
    node = re.sub(r"^(?:-\s+)+", "", line.lstrip())
    for key in (True, False):
        if node.startswith(("'", '"')):
            # YAML doubles single quotes and uses backslash escapes in double quotes.
            pattern = r"'(?:[^']|'')*'" if node[0] == "'" else r'"(?:[^"\\]|\\.)*"'
            match = re.match(pattern, node)
            if not match:
                return True
            rest = node[match.end():].lstrip()
            if not key or not rest.startswith(":"):
                return bool(rest) and not rest.startswith("#")
            node = rest[1:].lstrip()
        elif key:
            # Only a separator starts a value. Quotes inside plain text,
            # expressions and shell commands have no YAML significance.
            parts = re.split(r":\s+", node, maxsplit=1)
            if len(parts) == 1:
                break
            node = parts[1]
    return False


def unquote_yaml_scalar(raw: str) -> str:
    value = strip_yaml_comment(raw).strip()
    if len(value) >= 2 and value[0] == value[-1] and value[0] in {"'", '"'}:
        quote = value[0]
        inner = value[1:-1]
        if quote == "'":
            return inner.replace("''", "'")
        return inner
    return value


def load_allowlist(path: Path) -> tuple[bool, list[str]]:
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise ValueError(f"{path}: allowlist root must be a JSON object")
    expected_keys = {"github_owned_allowed", "verified_allowed", "patterns_allowed"}
    unknown = set(data) - expected_keys
    missing = expected_keys - set(data)
    if unknown or missing:
        raise ValueError(
            f"{path}: allowlist keys must be exactly {sorted(expected_keys)} "
            f"(missing={sorted(missing)}, unknown={sorted(unknown)})"
        )
    github_owned = data["github_owned_allowed"]
    verified_allowed = data["verified_allowed"]
    patterns = data["patterns_allowed"]
    if not isinstance(github_owned, bool) or not isinstance(verified_allowed, bool):
        raise ValueError(f"{path}: github_owned_allowed and verified_allowed must be booleans")
    if github_owned:
        raise ValueError(
            f"{path}: github_owned_allowed=true admits every commit of any actions/* or "
            "github/* action, not just reviewed ones; keep false"
        )
    if verified_allowed:
        raise ValueError(
            f"{path}: verified_allowed=true cannot be enforced deterministically offline; keep false"
        )
    if not isinstance(patterns, list) or not all(isinstance(p, str) for p in patterns):
        raise ValueError(f"{path}: patterns_allowed must be a list of explicit action references")
    entries = [p.strip() for p in patterns]
    for entry in entries:
        match = ACTION_REF_RE.match(entry)
        if match is None or SHA40_RE.fullmatch(match.group("ref")) is None:
            raise ValueError(
                f"{path}: patterns_allowed entry `{entry}` is not an exact "
                "`<owner>/<repo>[/<subpath>]@<40-hex-sha>` reviewed commit reference"
            )
    return github_owned, entries


def _flow_sequence_closes_safely(after_bracket: str) -> bool:
    """True if a `[` flow sequence holds only plain/quoted scalars and closes
    on this same line with no trailing non-comment tokens: no nested `{`, no
    `?` entry, no unquoted `:`, and no unquoted `&`/`*`/`!` node properties."""
    depth = 1
    in_single = False
    in_double = False
    idx = 0
    length = len(after_bracket)
    while idx < length:
        ch = after_bracket[idx]
        if in_single:
            if ch == "'":
                if idx + 1 < length and after_bracket[idx + 1] == "'":
                    idx += 2
                    continue
                in_single = False
            idx += 1
            continue
        if in_double:
            if ch == "\\":
                if idx + 1 >= length:
                    return False
                idx += 2
                continue
            if ch == '"':
                in_double = False
            idx += 1
            continue
        if ch == "'":
            in_single = True
        elif ch == '"':
            in_double = True
        elif ch == "{":
            return False
        elif ch == "[":
            depth += 1
        elif ch == "]":
            depth -= 1
            if depth == 0:
                return strip_yaml_comment(after_bracket[idx + 1 :]).strip() == ""
        elif ch in (":", "&", "*", "!"):
            return False
        elif ch == "?" and (idx == 0 or after_bracket[idx - 1] in " \t,["):
            return False
        elif ch == "#" and (idx == 0 or after_bracket[idx - 1].isspace()):
            return False
        idx += 1
    return False


def _next_relevant_indent(lines: list[str], after_lineno: int) -> int | None:
    """Indent of the next non-blank, non-comment-only line after `after_lineno` (1-based)."""
    for other in lines[after_lineno:]:
        s = other.strip()
        if not s or s.startswith("#"):
            continue
        return len(other) - len(other.lstrip(" "))
    return None


def extract_workflow_uses(path: Path) -> tuple[list[tuple[int, str]], list[str]]:
    uses_entries: list[tuple[int, str]] = []
    errors: list[str] = []
    block_min_indent: int | None = None
    seen_content = False
    suppress_colon_value_line = False

    # Read exact UTF-8 bytes so standalone `\r` is never silently normalized by
    # Python's universal-newline reader before we scan for it.
    text = path.read_bytes().decode("utf-8")
    for idx, ch in enumerate(text):
        if ch == "\r":
            if idx + 1 >= len(text) or text[idx + 1] != "\n":
                lineno = text.count("\n", 0, idx) + 1
                errors.append(
                    f"{path}:{lineno}: line contains U+000D (carriage return) not "
                    "followed by LF, which YAML treats as a line break; forbidden"
                )
                return uses_entries, errors
        elif ch in FORBIDDEN_LINEBREAK_CHARS:
            lineno = text.count("\n", 0, idx) + 1
            errors.append(
                f"{path}:{lineno}: line contains {FORBIDDEN_LINEBREAK_NAMES[ord(ch)]}, "
                "which Python's line splitting treats as a break but YAML does not; forbidden"
            )
            return uses_entries, errors

    # Split on `\n` only (dropping a trailing `\r`), not `str.splitlines()`,
    # which also breaks on characters the scan above has already refused.
    lines = [line[:-1] if line.endswith("\r") else line for line in text.split("\n")]
    for lineno, raw_line in enumerate(lines, start=1):
        stripped = raw_line.strip()
        if not stripped:
            continue
        indent = len(raw_line) - len(raw_line.lstrip(" "))
        if block_min_indent is not None:
            if indent > block_min_indent:
                continue
            block_min_indent = None

        if stripped.startswith("#"):
            continue

        if suppress_colon_value_line:
            suppress_colon_value_line = False
            if EXPLICIT_VALUE_RE.match(raw_line):
                seen_content = True
                continue

        if raw_line[:1] == "%":
            errors.append(f"{path}:{lineno}: YAML directive is forbidden")
            seen_content = True
            continue

        comment_stripped = strip_yaml_comment(raw_line).strip()
        if indent == 0 and comment_stripped == "---":
            if seen_content:
                errors.append(
                    f"{path}:{lineno}: a second YAML document ('---') is forbidden"
                )
            seen_content = True
            continue
        if indent == 0 and comment_stripped.startswith("---"):
            errors.append(
                f"{path}:{lineno}: content after the '---' document-start marker "
                "is forbidden"
            )
            seen_content = True
            continue
        if indent == 0 and comment_stripped.startswith("..."):
            errors.append(
                f"{path}:{lineno}: a YAML document-end marker ('...') is forbidden"
            )
            seen_content = True
            continue
        seen_content = True

        # A plain-spelled `uses:` key is handled in full here, before the
        # generic block-scalar skip below: that regex's seq_key group also
        # matches `- uses: |-`, which would otherwise swallow the line (and
        # its indented content) as an ordinary skipped block scalar without
        # ever recording or refusing it.
        uses_match = USES_LINE_RE.match(raw_line)
        if uses_match is not None:
            key_col = len(uses_match.group("prefix"))

            if uses_match.group("key") != "uses":
                errors.append(
                    f"{path}:{lineno}: `{uses_match.group('key')}:` key differs from "
                    "`uses:` only by case, which is forbidden"
                )
                continue

            if uses_match.group("prefix").count("-") > 1:
                errors.append(
                    f"{path}:{lineno}: a `uses:` key nested under more than one `- ` "
                    "sequence marker is forbidden"
                )
                continue

            core = strip_yaml_comment(uses_match.group("rest")).strip()

            if BLOCK_SCALAR_VALUE_RE.match(core):
                errors.append(
                    f"{path}:{lineno}: block-scalar `uses:` value is forbidden; "
                    "write the reference as a plain or quoted single-line scalar"
                )
                block_min_indent = key_col
                continue

            if core[:1] in ("&", "*", "!"):
                errors.append(
                    f"{path}:{lineno}: anchored/aliased/tagged `uses:` value `{core}` "
                    "is forbidden; write a plain or quoted single-line scalar"
                )
                continue

            if core[:1] in ("{", "[", "@", "`", "%"):
                errors.append(
                    f"{path}:{lineno}: `uses:` value `{core}` is not a plain or quoted "
                    "single-line scalar"
                )
                continue

            if core[:1] in ("'", '"'):
                quote = core[0]
                if len(core) < 2 or core[-1] != quote:
                    errors.append(
                        f"{path}:{lineno}: quoted `uses:` value does not close on the "
                        "same line (or has content after the closing quote other than "
                        "a ` #` comment)"
                    )
                    continue
                uses_entries.append((lineno, unquote_yaml_scalar(uses_match.group("rest"))))
                continue

            if core == "":
                uses_entries.append((lineno, ""))
                continue

            next_indent = _next_relevant_indent(lines, lineno)
            if next_indent is not None and next_indent > key_col:
                errors.append(
                    f"{path}:{lineno}: `uses:` value continues onto a following line; "
                    "it must be a single-line scalar"
                )
                continue

            uses_entries.append((lineno, core))
            continue

        uncommented = strip_yaml_comment(raw_line)

        if multiline_quote(uncommented):
            errors.append(f"{path}:{lineno}: multiline or malformed quoted YAML is forbidden")
            continue

        if NODE_PROPERTY_RE.match(uncommented):
            errors.append(
                f"{path}:{lineno}: an anchor/alias/tag node property is forbidden; "
                "use standard block YAML"
            )
            continue

        if FLOW_MAP_START_RE.match(uncommented):
            errors.append(
                f"{path}:{lineno}: flow-mapping `uses:` syntax is forbidden; use standard block YAML"
            )
            continue

        seq_match = FLOW_SEQ_START_RE.match(uncommented)
        if seq_match is not None:
            if not _flow_sequence_closes_safely(uncommented[seq_match.end() :]):
                errors.append(
                    f"{path}:{lineno}: flow-sequence syntax that may hide a mapping "
                    "entry is forbidden; use standard block YAML"
                )
            continue

        block_match = BLOCK_SCALAR_RE.match(raw_line)
        if block_match is not None:
            # For `- run: |`, the mapping key column is after `- `; any sibling or
            # subsequent step key has indent <= that column.
            indent_prefix = block_match.group("indent")
            if raw_line.lstrip(" ").startswith("-"):
                dash_offset = raw_line.index("-")
                after_dash = len(raw_line[dash_offset + 1 :]) - len(
                    raw_line[dash_offset + 1 :].lstrip(" ")
                )
                block_min_indent = (
                    dash_offset + 1 + after_dash if block_match.group("seq_key") else dash_offset
                )
            else:
                block_min_indent = len(indent_prefix)
            continue

        if FLOW_USES_RE.search(uncommented):
            errors.append(
                f"{path}:{lineno}: flow-mapping `uses:` syntax is forbidden; use standard block YAML"
            )
            continue

        quoted = QUOTED_KEY_RE.match(raw_line)
        if quoted is not None:
            key = quoted.group("key")
            # A double-quoted key can spell `uses` with escapes (`"u\x73es"`);
            # no workflow key needs one, so any escape is refused unread.
            if key.strip().lower() == "uses" or (quoted.group("quote") == '"' and "\\" in key):
                errors.append(
                    f"{path}:{lineno}: quoted `uses` key (or an escaped quoted key) is forbidden; "
                    "write a plain `uses:`"
                )
                continue
        if EXPLICIT_KEY_RE.match(raw_line):
            errors.append(
                f"{path}:{lineno}: explicit `? key` mapping syntax is forbidden; use standard block YAML"
            )
            suppress_colon_value_line = True
            continue
        if EXPLICIT_VALUE_RE.match(raw_line):
            errors.append(
                f"{path}:{lineno}: explicit `: value` mapping syntax is forbidden; "
                "use standard block YAML"
            )
            continue

    return uses_entries, errors


def check_action_ref(
    workflow: Path,
    lineno: int,
    ref_value: str,
    github_owned_allowed: bool,
    patterns_allowed: list[str],
) -> str | None:
    if not ref_value:
        return (
            f"{workflow}:{lineno}: empty `uses:` reference; the value must be on the "
            "same line as the key"
        )
    if ref_value.startswith("./") or ref_value.startswith("docker://"):
        return f"{workflow}:{lineno}: unpinned local/docker `uses:` reference `{ref_value}` is not allowed"

    match = ACTION_REF_RE.match(ref_value)
    if match is None:
        return (
            f"{workflow}:{lineno}: invalid `uses:` reference `{ref_value}` "
            "(expected `<owner>/<repo>[/<subpath>]@<40-hex-sha>`)"
        )

    owner = match.group("owner")
    repo = match.group("repo")
    subpath = match.group("subpath")
    pinned_ref = match.group("ref")

    segments = [owner, repo, *[seg for seg in subpath.split("/") if seg]]
    if any(seg in {".", ".."} for seg in segments):
        return f"{workflow}:{lineno}: path traversal segment in `uses:` reference `{ref_value}`"

    if SHA40_RE.fullmatch(pinned_ref) is None:
        return (
            f"{workflow}:{lineno}: `uses: {ref_value}` is not pinned to a 40-character "
            "lowercase hexadecimal commit SHA"
        )

    if ref_value in patterns_allowed:
        return None

    return (
        f"{workflow}:{lineno}: `uses: {ref_value}` is not a reviewed commit "
        "listed in .github/actions-allowlist.json"
    )


def verify_workflows(allowlist_path: Path, workflows_dir: Path) -> tuple[int, list[str]]:
    github_owned_allowed, patterns_allowed = load_allowlist(allowlist_path)
    workflow_files = sorted(
        [*workflows_dir.glob("*.yml"), *workflows_dir.glob("*.yaml")]
    )
    if not workflow_files:
        return 0, [f"{workflows_dir}: no workflow files found"]

    total_uses = 0
    errors: list[str] = []
    for workflow in workflow_files:
        entries, parse_errors = extract_workflow_uses(workflow)
        errors.extend(parse_errors)
        for lineno, ref_value in entries:
            total_uses += 1
            err = check_action_ref(
                workflow, lineno, ref_value, github_owned_allowed, patterns_allowed
            )
            if err is not None:
                errors.append(err)

    if total_uses == 0 and not errors:
        errors.append(f"{workflows_dir}: zero `uses:` references found across workflows")
    return total_uses, errors


class CheckActionsAllowlistTests(unittest.TestCase):
    SHA_A = "3d3c42e5aac5ba805825da76410c181273ba90b1"
    SHA_B = "4be7066ada62dd38de10e7b70166bc74ed198c30"

    def _write_fixture(
        self,
        root: Path,
        workflow_body: str,
        allowlist: dict[str, object] | None = None,
    ) -> tuple[Path, Path]:
        gh = root / ".github"
        wf = gh / "workflows"
        wf.mkdir(parents=True, exist_ok=True)
        allowlist_path = gh / "actions-allowlist.json"
        allowlist_path.write_text(
            json.dumps(
                allowlist
                if allowlist is not None
                else {
                    "github_owned_allowed": False,
                    "verified_allowed": False,
                    "patterns_allowed": [
                        f"actions/checkout@{self.SHA_A}",
                        f"github/codeql-action/init@{self.SHA_A}",
                        f"dtolnay/rust-toolchain@{self.SHA_B}",
                    ],
                }
            ),
            encoding="utf-8",
        )
        (wf / "ci.yml").write_bytes(workflow_body.encode("utf-8"))
        return allowlist_path, wf

    def test_accepts_sha_pinned_allowlisted_actions_and_ignores_statuses_and_run_blocks(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                f"""name: test
permissions:
  statuses: write
jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@{self.SHA_A} # v7.0.1
      - uses: github/codeql-action/init@{self.SHA_A} # v4
      - uses: "dtolnay/rust-toolchain@{self.SHA_B}" # stable
      - name: Shell script mentioning uses inside block scalar
        run: |
          echo "uses: unpinned/action@v1"
""",
            )
            count, errors = verify_workflows(allowlist_path, wf)
            self.assertEqual(errors, [])
            self.assertEqual(count, 3)

    def test_rejects_tag_short_sha_uppercase_sha_and_unallowlisted_repo(self) -> None:
        cases = [
            "actions/checkout@v4",
            "actions/checkout@3d3c42e",
            f"actions/checkout@{self.SHA_A.upper()}",
            f"untrusted/custom-action@{self.SHA_A}",
            "./.github/actions/local",
            "docker://alpine:3.20",
        ]
        for bad_ref in cases:
            with self.subTest(bad_ref=bad_ref), tempfile.TemporaryDirectory() as tmp:
                allowlist_path, wf = self._write_fixture(
                    Path(tmp),
                    f"jobs:\n  a:\n    steps:\n      - uses: {bad_ref}\n",
                )
                _, errors = verify_workflows(allowlist_path, wf)
                self.assertEqual(len(errors), 1, f"expected failure for {bad_ref}: {errors}")

    def test_sibling_uses_after_inline_sequence_run_block_is_not_skipped(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                """jobs:
  a:
    steps:
      - run: |
          echo ok
        uses: actions/checkout@v4
""",
            )
            _, errors = verify_workflows(allowlist_path, wf)
            self.assertEqual(len(errors), 1)
            self.assertIn("40-character", errors[0])

    def test_rejects_uses_keys_the_plain_pattern_cannot_see(self) -> None:
        # Audit M21: each of these is a real `uses` key to a YAML parser. One
        # valid plain reference alongside keeps the "zero references" backstop
        # from being what fails the file.
        evasions = [
            '"uses": untrusted/action@v1',
            "'uses': untrusted/action@v1",
            '"uses" : untrusted/action@v1',
            '"u\\x73es": untrusted/action@v1',
            "? uses\n        : untrusted/action@v1",
        ]
        for evasion in evasions:
            with self.subTest(evasion=evasion), tempfile.TemporaryDirectory() as tmp:
                allowlist_path, wf = self._write_fixture(
                    Path(tmp),
                    "jobs:\n  a:\n    steps:\n"
                    f"      - uses: actions/checkout@{self.SHA_A}\n"
                    f"      - {evasion}\n",
                )
                _, errors = verify_workflows(allowlist_path, wf)
                self.assertEqual(len(errors), 1, f"expected one refusal for {evasion!r}: {errors}")
                self.assertIn("forbidden", errors[0])

        # An ordinary quoted key that is not `uses` stays legal.
        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                '"on": push\njobs:\n  a:\n    steps:\n'
                f"      - uses: actions/checkout@{self.SHA_A}\n"
                '        "with":\n          "fetch-depth": 0\n',
            )
            _, errors = verify_workflows(allowlist_path, wf)
            self.assertEqual(errors, [])

    def test_multiline_quoted_nodes_require_single_line_spelling(self) -> None:
        for node in ['name: "first', "name: 'first", '"name": "first', "'first", '"first\\"']:
            with self.subTest(node=node), tempfile.TemporaryDirectory() as tmp:
                allowlist, wf = self._write_fixture(
                    Path(tmp), f"- uses: actions/checkout@{self.SHA_A}\n- {node}\n  second\n",
                )
                _, errors = verify_workflows(allowlist, wf)
                self.assertTrue(any("multiline" in error for error in errors), errors)
        for node in ["name: builder's check", "name: 'it''s safe'", r'name: "a \"quote\""']:
            self.assertFalse(multiline_quote(node), node)

    def test_rejects_flow_mapping_and_verified_allowed(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                "jobs:\n  a:\n    steps:\n      - { uses: actions/checkout@v4 }\n",
            )
            _, errors = verify_workflows(allowlist_path, wf)
            self.assertEqual(len(errors), 1)
            self.assertIn("flow-mapping", errors[0])

        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                f"jobs:\n  a:\n    steps:\n      - uses: actions/checkout@{self.SHA_A}\n",
                allowlist={
                    "github_owned_allowed": False,
                    "verified_allowed": True,
                    "patterns_allowed": [],
                },
            )
            with self.assertRaises(ValueError) as ctx:
                verify_workflows(allowlist_path, wf)
            self.assertIn("verified_allowed", str(ctx.exception))

    def test_rejects_first_party_commit_not_on_allowlist(self) -> None:
        for ref in (
            f"actions/checkout@{self.SHA_B}",
            f"github/codeql-action/init@{self.SHA_B}",
        ):
            with self.subTest(ref=ref), tempfile.TemporaryDirectory() as tmp:
                allowlist_path, wf = self._write_fixture(
                    Path(tmp),
                    f"jobs:\n  a:\n    steps:\n      - uses: {ref}\n",
                )
                _, errors = verify_workflows(allowlist_path, wf)
                self.assertEqual(len(errors), 1, f"expected refusal for {ref}: {errors}")
                self.assertIn(ref, errors[0])

    def test_rejects_third_party_commit_not_on_allowlist(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                f"jobs:\n  a:\n    steps:\n      - uses: dtolnay/rust-toolchain@{self.SHA_A}\n",
            )
            _, errors = verify_workflows(allowlist_path, wf)
            self.assertEqual(len(errors), 1)
            self.assertIn("dtolnay/rust-toolchain", errors[0])

    def test_github_owned_allowed_true_is_refused(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                f"jobs:\n  a:\n    steps:\n      - uses: actions/checkout@{self.SHA_A}\n",
                allowlist={
                    "github_owned_allowed": True,
                    "verified_allowed": False,
                    "patterns_allowed": [f"actions/checkout@{self.SHA_A}"],
                },
            )
            with self.assertRaises(ValueError) as ctx:
                verify_workflows(allowlist_path, wf)
            self.assertIn("github_owned_allowed", str(ctx.exception))

    def test_rejects_unreadable_single_line_uses_shapes(self) -> None:
        # Each case places a valid reference alongside the evasion so the
        # "zero references" backstop is never what fails the file.
        prefix = "jobs:\n  a:\n    steps:\n" f"      - uses: actions/checkout@{self.SHA_A}\n"
        cases = [
            ("literal |", "      - uses: |\n          some-owner/some-action@main\n", 5),
            ("literal |-", "      - uses: |-\n          some-owner/some-action@main\n", 5),
            ("literal |2+", "      - uses: |2+\n          some-owner/some-action@main\n", 5),
            ("folded >", "      - uses: >\n          some-owner/some-action@main\n", 5),
            ("folded >-", "      - uses: >-\n          some-owner/some-action@main\n", 5),
            (
                "block scalar with trailing comment",
                "      - uses: |- # comment\n          some-owner/some-action@main\n",
                5,
            ),
            (
                "block scalar uses not first key of step",
                "      - name: x\n        uses: >\n          some-owner/some-action@main\n",
                6,
            ),
            ("anchor", "      - uses: &anchor actions/checkout@v4\n", 5),
            ("alias", "      - uses: *anchor\n", 5),
            ("tag", "      - uses: !tag actions/checkout@v4\n", 5),
            ("flow mapping value", "      - uses: {a: b}\n", 5),
            ("flow sequence value", "      - uses: [a, b]\n", 5),
            ("at-sign value", "      - uses: @weird\n", 5),
            ("backtick value", "      - uses: `weird\n", 5),
            ("percent value", "      - uses: %weird\n", 5),
            ("unclosed double quote", '      - uses: "untrusted/action@v1\n', 5),
            ("unclosed single quote", "      - uses: 'untrusted/action@v1\n", 5),
            (
                "content after closing quote",
                '      - uses: "untrusted/action@v1" extra\n',
                5,
            ),
            ("bare empty value", "      - uses:\n", 5),
            ("empty value with comment", "      - uses: # comment\n", 5),
            (
                "empty value with intervening comment line",
                "      - uses:\n        # comment\n          untrusted/action@v1\n",
                5,
            ),
            (
                "plain value continues onto next line",
                "      - uses: untrusted\n          /action@v1\n",
                5,
            ),
        ]
        for label, body, expected_line in cases:
            with self.subTest(label=label), tempfile.TemporaryDirectory() as tmp:
                allowlist_path, wf = self._write_fixture(Path(tmp), prefix + body)
                _, errors = verify_workflows(allowlist_path, wf)
                self.assertTrue(errors, f"expected a refusal for {label}: {errors}")
                self.assertTrue(
                    any(f"ci.yml:{expected_line}:" in err for err in errors),
                    f"expected ci.yml:{expected_line}: in errors for {label}: {errors}",
                )

        # A sibling key at the same column as `uses:` is not a continuation.
        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                prefix.replace(
                    f"      - uses: actions/checkout@{self.SHA_A}\n",
                    f"      - uses: actions/checkout@{self.SHA_A}\n        with:\n          fetch-depth: 0\n",
                ),
            )
            _, errors = verify_workflows(allowlist_path, wf)
            self.assertEqual(errors, [])

    def test_wildcard_patterns_allowed_entries_are_refused(self) -> None:
        for bad_entry in (
            "dtolnay/rust-toolchain@*",
            "actions/*",
            "actions/checkout@v4",
        ):
            with self.subTest(bad_entry=bad_entry), tempfile.TemporaryDirectory() as tmp:
                allowlist_path, wf = self._write_fixture(
                    Path(tmp),
                    f"jobs:\n  a:\n    steps:\n      - uses: actions/checkout@{self.SHA_A}\n",
                    allowlist={
                        "github_owned_allowed": False,
                        "verified_allowed": False,
                        "patterns_allowed": [bad_entry],
                    },
                )
                with self.assertRaises(ValueError) as ctx:
                    verify_workflows(allowlist_path, wf)
                self.assertIn(bad_entry, str(ctx.exception))

    def test_rejects_non_newline_linebreak_character_hiding_a_uses_line(self) -> None:
        # Each of these makes `str.splitlines()` see a fake `- run: |` header
        # at column 0, hiding the real `uses:` line that follows behind it.
        self.assertEqual(
            set(map(ord, FORBIDDEN_LINEBREAK_CHARS)), set(FORBIDDEN_LINEBREAK_NAMES)
        )
        for bad_char in FORBIDDEN_LINEBREAK_CHARS:
            with self.subTest(char=repr(bad_char)), tempfile.TemporaryDirectory() as tmp:
                allowlist_path, wf = self._write_fixture(
                    Path(tmp),
                    "jobs:\n  a:\n    steps:\n"
                    f"      - name: foo # {bad_char}- run: |\n"
                    "        uses: untrusted/action@v1\n",
                )
                _, errors = verify_workflows(allowlist_path, wf)
                matching = [err for err in errors if "ci.yml:4:" in err]
                self.assertTrue(matching, f"expected ci.yml:4: in {errors}")
                name = FORBIDDEN_LINEBREAK_NAMES[ord(bad_char)]
                self.assertTrue(
                    any(name in err for err in matching),
                    f"expected {name!r} in {matching}",
                )
                self.assertTrue(
                    all(bad_char not in err for err in matching),
                    f"raw {bad_char!r} must not be echoed in {matching}",
                )

    def test_rejects_extra_documents_and_directives(self) -> None:
        cases = [
            ("second document", f"---\njobs:\n  a:\n    steps:\n      - uses: actions/checkout@{self.SHA_A}\n---\n"),
            ("document end", f"jobs:\n  a:\n    steps:\n      - uses: actions/checkout@{self.SHA_A}\n...\n"),
            ("yaml directive", f"%YAML 1.2\njobs:\n  a:\n    steps:\n      - uses: actions/checkout@{self.SHA_A}\n"),
            ("content after dashes", f"--- extra\njobs:\n  a:\n    steps:\n      - uses: actions/checkout@{self.SHA_A}\n"),
        ]
        for label, body in cases:
            with self.subTest(label=label), tempfile.TemporaryDirectory() as tmp:
                allowlist_path, wf = self._write_fixture(Path(tmp), body)
                _, errors = verify_workflows(allowlist_path, wf)
                self.assertTrue(errors, f"expected a refusal for {label}")

        # A single leading `---` is still legal.
        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                f"---\njobs:\n  a:\n    steps:\n      - uses: actions/checkout@{self.SHA_A}\n",
            )
            _, errors = verify_workflows(allowlist_path, wf)
            self.assertEqual(errors, [])

    def test_rejects_explicit_key_and_value_lines(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                "jobs:\n  a:\n    steps:\n"
                f"      - uses: actions/checkout@{self.SHA_A}\n"
                "      - ?\n"
                "        foo: bar\n",
            )
            _, errors = verify_workflows(allowlist_path, wf)
            self.assertTrue(any("ci.yml:5:" in err and "forbidden" in err for err in errors), errors)

        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                "jobs:\n  a:\n    steps:\n"
                f"      - uses: actions/checkout@{self.SHA_A}\n"
                "      : bar\n",
            )
            _, errors = verify_workflows(allowlist_path, wf)
            self.assertTrue(any("ci.yml:5:" in err and "forbidden" in err for err in errors), errors)

    def test_rejects_node_properties_nested_sequences_and_case_variants(self) -> None:
        prefix = "jobs:\n  a:\n    steps:\n" f"      - uses: actions/checkout@{self.SHA_A}\n"
        cases = [
            "- &k uses: untrusted/action@v1",
            "- !!str uses: untrusted/action@v1",
            "- *k : untrusted/action@v1",
            "- - uses: untrusted/action@v1",
            "- Uses: untrusted/action@v1",
            "- USES: untrusted/action@v1",
            '- "Uses": untrusted/action@v1',
            "- 'USES': untrusted/action@v1",
        ]
        for case in cases:
            with self.subTest(case=case), tempfile.TemporaryDirectory() as tmp:
                allowlist_path, wf = self._write_fixture(Path(tmp), prefix + f"      {case}\n")
                _, errors = verify_workflows(allowlist_path, wf)
                self.assertTrue(
                    any("ci.yml:5:" in err and "forbidden" in err for err in errors),
                    f"expected a refusal for {case!r}: {errors}",
                )

    def test_rejects_flow_collections_hiding_uses(self) -> None:
        prefix = "jobs:\n  a:\n    steps:\n" f"      - uses: actions/checkout@{self.SHA_A}\n"
        cases = [
            '- {"uses": untrusted/action@v1}',
            "- {'uses': untrusted/action@v1}",
            "- [ uses: untrusted/action@v1 ]",
            # A quoted key needs no space before a flow collection.
            '"with":{ "uses": "untrusted/action@v1" }',
            "'with':{ 'Uses': untrusted/action@v1 }",
            '"with":[{ "uses": "untrusted/action@v1" }]',
        ]
        for case in cases:
            with self.subTest(case=case), tempfile.TemporaryDirectory() as tmp:
                allowlist_path, wf = self._write_fixture(Path(tmp), prefix + f"      {case}\n")
                _, errors = verify_workflows(allowlist_path, wf)
                self.assertTrue(
                    any("ci.yml:5:" in err for err in errors), f"expected a refusal for {case!r}: {errors}"
                )

        # A flow mapping spanning multiple lines is still refused.
        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp), prefix + "      - {\n          uses: untrusted/action@v1\n        }\n"
            )
            _, errors = verify_workflows(allowlist_path, wf)
            self.assertTrue(any("ci.yml:5:" in err for err in errors), errors)

        # Single-line flow sequences of plain/quoted scalars stay legal.
        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                prefix + "        branches: [main]\n"
                '        os: [ubuntu-latest, "windows-latest"]\n',
            )
            _, errors = verify_workflows(allowlist_path, wf)
            self.assertEqual(errors, [])

    def test_rejects_bare_cr_hiding_uses_and_accepts_crlf(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                "jobs:\n  a:\n    steps:\n"
                f"      - uses: actions/checkout@{self.SHA_A}\n"
                "      - name: ok\r        uses: evil/action@main\n",
            )
            _, errors = verify_workflows(allowlist_path, wf)
            self.assertTrue(
                any("ci.yml:5:" in err and "U+000D" in err for err in errors), errors
            )

        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                f"jobs:\n  a:\n    steps:\n      - uses: actions/checkout@{self.SHA_A}\r",
            )
            _, errors = verify_workflows(allowlist_path, wf)
            self.assertTrue(
                any("ci.yml:4:" in err and "U+000D" in err for err in errors), errors
            )

        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                "jobs:\r\n  a:\r\n    steps:\r\n"
                f"      - uses: actions/checkout@{self.SHA_A}\r\n",
            )
            count, errors = verify_workflows(allowlist_path, wf)
            self.assertEqual(errors, [])
            self.assertEqual(count, 1)

    def test_rejects_flow_sequence_evasions(self) -> None:
        prefix = "jobs:\n  a:\n    steps:\n" f"      - uses: actions/checkout@{self.SHA_A}\n"
        cases = [
            'steps: ["uses" :"evil/action@main"]',
            "steps: ['uses' :evil/action@main]",
            "steps: [a] trailing",
            "steps: [a] : evil/action@main",
            "steps: [a] {uses: evil/action@main}",
            "steps: [&anchor foo]",
            "steps: [*alias]",
            "steps: [!tag foo]",
        ]
        for case in cases:
            with self.subTest(case=case), tempfile.TemporaryDirectory() as tmp:
                allowlist_path, wf = self._write_fixture(Path(tmp), prefix + f"    {case}\n")
                _, errors = verify_workflows(allowlist_path, wf)
                self.assertTrue(
                    any("ci.yml:5:" in err and "forbidden" in err for err in errors),
                    f"expected a refusal for {case!r}: {errors}",
                )

    def test_accepts_legal_syntax_control_fixture(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            allowlist_path, wf = self._write_fixture(
                Path(tmp),
                "---\n"
                '"on": push\n'
                "jobs:\n"
                "  a:\n"
                "    runs-on: ubuntu-latest\n"
                "    strategy:\n"
                "      matrix:\n"
                '        os: [ubuntu-latest, "windows-latest"]\n'
                "    steps:\n"
                f'      - uses: "actions/checkout@{self.SHA_A}"\n'
                "      - name: shell\n"
                "        run: |\n"
                '          echo "uses: untrusted/action@v1"\n'
                "          echo '{\"a\": 1}'\n"
                "      - run: echo ${{ matrix.os }} && echo a*b\n",
            )
            count, errors = verify_workflows(allowlist_path, wf)
            self.assertEqual(errors, [])
            self.assertEqual(count, 1)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--allowlist", type=Path, default=DEFAULT_ALLOWLIST)
    parser.add_argument("--workflows-dir", type=Path, default=DEFAULT_WORKFLOWS_DIR)
    parser.add_argument("--self-test", action="store_true", help="Run embedded unit tests")
    args = parser.parse_args()

    if args.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(CheckActionsAllowlistTests)
        result = unittest.TextTestRunner(verbosity=1).run(suite)
        return 0 if result.wasSuccessful() else 1

    try:
        count, errors = verify_workflows(args.allowlist, args.workflows_dir)
    except Exception as exc:  # noqa: BLE001
        print(f"check-actions-allowlist: error: {exc}", file=sys.stderr)
        return 1

    if errors:
        for err in errors:
            print(f"check-actions-allowlist: {err}", file=sys.stderr)
        return 1

    print(f"check-actions-allowlist: verified {count} SHA-pinned allowlisted uses references")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
