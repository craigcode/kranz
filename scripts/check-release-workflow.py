#!/usr/bin/env python3
"""Verify the release workflow restores no build cache.

A release artifact must be built only from the tagged source, never from a
cache populated by a prior run. This scans `.github/workflows/release.yml`
line by line for anything that restores a cache: a `uses:` of
`Swatinem/rust-cache` or `actions/cache` (including `actions/cache/restore`),
or a `cache:`/`cache-dependency-path:` mapping key (as used by
`actions/setup-node` and similar actions). Non-plain YAML constructs that
could hide those keys or values (bare carriage returns, non-newline line
breaks, flow mappings or unsafe flow sequences, block-scalar or multiline
`uses:`/`cache:` values, explicit `?` keys, anchors/aliases/tags, and
double-quoted escape sequences) are refused fail-closed.
"""

from __future__ import annotations

import argparse
import re
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_WORKFLOW = ROOT / ".github" / "workflows" / "release.yml"

CACHE_USES_PREFIXES = (
    "swatinem/rust-cache",
    "actions/cache",
    "taiki-e/cache-cargo-install-action",
    "mozilla-actions/sccache-action",
)
CACHE_KEYS = ("cache", "cache-dependency-path")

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

DOUBLE_QUOTED_SCALAR_RE = re.compile(r'^"(?:[^"\\]|\\.)*"$')
SINGLE_QUOTED_SCALAR_RE = re.compile(r"^'(?:[^']|'')*'$")
DOUBLE_QUOTED_KEY_RE = re.compile(
    r'^(?P<prefix>\s*(?:-\s+)*)"(?P<key>(?:[^"\\]|\\.)*)"\s*:(?P<rest>.*)$'
)
SINGLE_QUOTED_KEY_RE = re.compile(
    r"^(?P<prefix>\s*(?:-\s+)*)'(?P<key>(?:[^']|'')*)'\s*:(?P<rest>.*)$"
)
PLAIN_KEY_RE = re.compile(
    r"""^(?P<prefix>\s*(?:-\s+)*)(?P<key>[^:\s"'&*!?{}\[\]@`%][^:]*?)\s*:(?:\s+(?P<rest>.*)|\s*)$"""
)
BLOCK_SCALAR_RE = re.compile(
    r"^(?P<indent>\s*)(?:-\s*(?P<seq_key>[A-Za-z0-9_.-]+\s*:\s*)?|[A-Za-z0-9_.-]+\s*:\s*)"
    r"[|>][0-9+-]*(?:\s+#.*)?\s*$"
)
BLOCK_SCALAR_VALUE_RE = re.compile(r"^[|>][0-9+-]*$")
EXPLICIT_KEY_RE = re.compile(r"^\s*(?:-\s+)*\?(?:\s|$)")
EXPLICIT_VALUE_RE = re.compile(r"^\s*(?:-\s+)*:(?:\s|$)")
NODE_PROPERTY_RE = re.compile(
    r"""^\s*(?:-\s+)*(?:[A-Za-z_][\w.-]*\s*:\s+|(?:"(?:[^"\\]|\\.)*"|'(?:[^']|'')*')\s*:\s*)?[&*!]"""
)
FLOW_MAP_START_RE = re.compile(
    r"""^\s*(?:-\s+)*(?:[A-Za-z_][\w.-]*\s*:\s+|(?:"(?:[^"\\]|\\.)*"|'(?:[^']|'')*')\s*:\s*)?\{"""
)
FLOW_SEQ_START_RE = re.compile(
    r"""^\s*(?:-\s+)*(?:[A-Za-z_][\w.-]*\s*:\s+|(?:"(?:[^"\\]|\\.)*"|'(?:[^']|'')*')\s*:\s*)?\["""
)
FLOW_CACHE_OR_USES_RE = re.compile(
    r"""(?<!\$)\{[^{}]*\b(?:uses|cache|cache-dependency-path)["']?\s*:""",
    re.IGNORECASE,
)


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


def strip_trailing_comment(stripped: str) -> str:
    return strip_yaml_comment(stripped)


def mapping_key(code: str) -> str | None:
    """The line's mapping key as YAML reads it: unquoted and lower-cased.

    `"cache": npm`, `Cache: npm` and `cache : npm` all name the same input
    to the action as the plain `cache: npm`.
    """
    key, colon, _ = code.partition(":")
    if not colon:
        return None
    key = key.strip()
    if len(key) >= 2 and key[0] == key[-1] and key[0] in {"'", '"'}:
        inner = key[1:-1]
        if key[0] == "'":
            inner = inner.replace("''", "'")
        key = inner.strip()
    return key.lower()


def multiline_quote(line: str) -> bool:
    """Refuse a quoted key or value that would change the next line's context."""
    node = re.sub(r"^(?:-\s+)+", "", line.lstrip())
    for key in (True, False):
        if node.startswith(("'", '"')):
            pattern = r"'(?:[^']|'')*'" if node[0] == "'" else r'"(?:[^"\\]|\\.)*"'
            match = re.match(pattern, node)
            if not match:
                return True
            rest = node[match.end() :].lstrip()
            if not key or not rest.startswith(":"):
                return bool(rest) and not rest.startswith("#")
            node = rest[1:].lstrip()
        elif key:
            parts = re.split(r":\s+", node, maxsplit=1)
            if len(parts) == 1:
                break
            node = parts[1]
    return False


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


def find_cache_restores(path: Path) -> list[str]:
    findings: list[str] = []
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
                findings.append(
                    f"{path}:{lineno}: line contains U+000D (carriage return) not "
                    "followed by LF, which YAML treats as a line break; forbidden"
                )
                return findings
        elif ch in FORBIDDEN_LINEBREAK_CHARS:
            lineno = text.count("\n", 0, idx) + 1
            findings.append(
                f"{path}:{lineno}: line contains {FORBIDDEN_LINEBREAK_NAMES[ord(ch)]}, "
                "which Python's line splitting treats as a break but YAML does not; forbidden"
            )
            return findings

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
            findings.append(f"{path}:{lineno}: YAML directive is forbidden")
            seen_content = True
            continue

        uncommented = strip_yaml_comment(raw_line)
        code = uncommented.strip()
        if indent == 0 and code == "---":
            if seen_content:
                findings.append(f"{path}:{lineno}: a second YAML document ('---') is forbidden")
            seen_content = True
            continue
        if indent == 0 and code.startswith("---"):
            findings.append(
                f"{path}:{lineno}: content after the '---' document-start marker is forbidden"
            )
            seen_content = True
            continue
        if indent == 0 and code.startswith("..."):
            findings.append(f"{path}:{lineno}: a YAML document-end marker ('...') is forbidden")
            seen_content = True
            continue
        seen_content = True

        parsed_key: str | None = None
        parsed_rest = ""
        key_col = indent

        dq_match = DOUBLE_QUOTED_KEY_RE.match(uncommented)
        if dq_match is not None:
            raw_key = dq_match.group("key")
            if "\\" in raw_key:
                findings.append(
                    f"{path}:{lineno}: escaped double-quoted YAML key is forbidden; "
                    "use plain unescaped keys"
                )
                continue
            parsed_key = raw_key.strip().lower()
            parsed_rest = dq_match.group("rest")
            key_col = len(dq_match.group("prefix"))
        else:
            sq_match = SINGLE_QUOTED_KEY_RE.match(uncommented)
            if sq_match is not None:
                parsed_key = sq_match.group("key").replace("''", "'").strip().lower()
                parsed_rest = sq_match.group("rest")
                key_col = len(sq_match.group("prefix"))
            else:
                plain_match = PLAIN_KEY_RE.match(uncommented)
                if plain_match is not None:
                    parsed_key = plain_match.group("key").strip().lower()
                    parsed_rest = plain_match.group("rest") or ""
                    key_col = len(plain_match.group("prefix"))

        if parsed_key in CACHE_KEYS:
            findings.append(
                f"{path}:{lineno}: {code} restores a cache; release builds must start clean"
            )
            if BLOCK_SCALAR_VALUE_RE.match(parsed_rest.strip()):
                block_min_indent = key_col
            continue

        if parsed_key == "uses":
            core = parsed_rest.strip()
            if not core:
                findings.append(
                    f"{path}:{lineno}: empty or multiline `uses:` value is forbidden; "
                    "write the reference as a single-line scalar"
                )
                continue
            if BLOCK_SCALAR_VALUE_RE.match(core):
                findings.append(
                    f"{path}:{lineno}: block-scalar `uses:` value is forbidden; "
                    "write the reference as a single-line scalar"
                )
                block_min_indent = key_col
                continue
            if core[:1] in ("&", "*", "!", "{", "[", "@", "`", "%"):
                findings.append(
                    f"{path}:{lineno}: `uses:` value `{core}` is not a plain or quoted "
                    "single-line scalar; forbidden"
                )
                continue
            if core[:1] in ("'", '"'):
                if core[0] == '"':
                    if DOUBLE_QUOTED_SCALAR_RE.fullmatch(core) is None:
                        findings.append(
                            f"{path}:{lineno}: malformed or multiline quoted `uses:` value is forbidden"
                        )
                        continue
                    inner = core[1:-1]
                    if "\\" in inner:
                        findings.append(
                            f"{path}:{lineno}: escaped double-quoted `uses:` value is forbidden"
                        )
                        continue
                    value = inner
                else:
                    if SINGLE_QUOTED_SCALAR_RE.fullmatch(core) is None:
                        findings.append(
                            f"{path}:{lineno}: malformed or multiline quoted `uses:` value is forbidden"
                        )
                        continue
                    value = core[1:-1].replace("''", "'")
            else:
                next_indent = _next_relevant_indent(lines, lineno)
                if next_indent is not None and next_indent > key_col:
                    findings.append(
                        f"{path}:{lineno}: multiline `uses:` value is forbidden; "
                        "write the reference as a single-line scalar"
                    )
                    continue
                value = core

            if value.lower().startswith(CACHE_USES_PREFIXES):
                findings.append(
                    f"{path}:{lineno}: {code} restores a cache; release builds must start clean"
                )
            continue

        if multiline_quote(uncommented):
            findings.append(f"{path}:{lineno}: multiline or malformed quoted YAML is forbidden")
            continue

        if NODE_PROPERTY_RE.match(uncommented):
            findings.append(
                f"{path}:{lineno}: an anchor/alias/tag node property is forbidden; "
                "use standard block YAML"
            )
            continue

        if FLOW_MAP_START_RE.match(uncommented):
            findings.append(
                f"{path}:{lineno}: flow-mapping syntax is forbidden; use standard block YAML"
            )
            continue

        seq_match = FLOW_SEQ_START_RE.match(uncommented)
        if seq_match is not None:
            if not _flow_sequence_closes_safely(uncommented[seq_match.end() :]):
                findings.append(
                    f"{path}:{lineno}: flow-sequence syntax that may hide a mapping "
                    "entry is forbidden; use standard block YAML"
                )
            continue

        block_match = BLOCK_SCALAR_RE.match(raw_line)
        if block_match is not None:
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

        if FLOW_CACHE_OR_USES_RE.search(uncommented):
            findings.append(
                f"{path}:{lineno}: flow-mapping syntax is forbidden; use standard block YAML"
            )
            continue

        if EXPLICIT_KEY_RE.match(raw_line):
            findings.append(
                f"{path}:{lineno}: explicit `? key` mapping syntax is forbidden; "
                "use standard block YAML"
            )
            suppress_colon_value_line = True
            continue

        if EXPLICIT_VALUE_RE.match(raw_line):
            findings.append(
                f"{path}:{lineno}: explicit `: value` mapping syntax is forbidden; "
                "use standard block YAML"
            )
            continue

    return findings


class CheckReleaseWorkflowTests(unittest.TestCase):
    def _write(self, body: str) -> Path:
        tmp = tempfile.NamedTemporaryFile(mode="wb", suffix=".yml", delete=False)
        tmp.write(body.encode("utf-8"))
        tmp.close()
        return Path(tmp.name)

    def test_clean_workflow_passes(self) -> None:
        path = self._write(
            "jobs:\n"
            "  build:\n"
            "    needs: [verify, sbom]\n"
            "    steps:\n"
            "      - uses: actions/checkout@abc\n"
            "      - uses: actions/setup-node@abc\n"
            "        with:\n"
            "          node-version: 22\n"
            "      - run: |\n"
            "          if true; then { echo 'cache: npm'; }; fi\n"
            "          cargo build --release --locked -p kranz\n"
        )
        try:
            self.assertEqual(find_cache_restores(path), [])
        finally:
            path.unlink()

    def test_rust_cache_step_refused(self) -> None:
        path = self._write(
            "jobs:\n"
            "  build:\n"
            "    steps:\n"
            "      - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3\n"
        )
        try:
            findings = find_cache_restores(path)
            self.assertEqual(len(findings), 1)
            self.assertIn("Swatinem/rust-cache", findings[0])
        finally:
            path.unlink()

    def test_quoted_rust_cache_with_tab_comment_refused(self) -> None:
        path = self._write(
            "jobs:\n"
            "  build:\n"
            "    steps:\n"
            '      - uses: "Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0"\t# v2.9.3\n'
        )
        try:
            findings = find_cache_restores(path)
            self.assertEqual(len(findings), 1)
            self.assertIn("Swatinem/rust-cache", findings[0])
        finally:
            path.unlink()

    def test_actions_cache_restore_refused(self) -> None:
        path = self._write(
            "jobs:\n"
            "  build:\n"
            "    steps:\n"
            "      - uses: actions/cache/restore@abc\n"
        )
        try:
            findings = find_cache_restores(path)
            self.assertEqual(len(findings), 1)
            self.assertIn("actions/cache/restore", findings[0])
        finally:
            path.unlink()

    def test_setup_node_cache_npm_refused(self) -> None:
        path = self._write(
            "jobs:\n"
            "  build:\n"
            "    steps:\n"
            "      - uses: actions/setup-node@abc\n"
            "        with:\n"
            "          node-version: 22\n"
            "          cache: npm\n"
        )
        try:
            findings = find_cache_restores(path)
            self.assertEqual(len(findings), 1)
            self.assertIn("cache: npm", findings[0])
        finally:
            path.unlink()

    def test_quoted_case_variant_and_spaced_cache_keys_refused(self) -> None:
        for key in ('"cache":', "'cache':", "Cache:", "CACHE :", '"Cache-Dependency-Path":'):
            path = self._write(
                "jobs:\n"
                "  build:\n"
                "    steps:\n"
                "      - uses: actions/setup-node@abc\n"
                "        with:\n"
                f"          {key} npm\n"
            )
            try:
                with self.subTest(key=key):
                    self.assertEqual(len(find_cache_restores(path)), 1)
            finally:
                path.unlink()

    def test_spaced_and_quoted_uses_key_refused(self) -> None:
        for uses in ("uses :", '"uses":', "'uses' :"):
            path = self._write(
                "jobs:\n"
                "  build:\n"
                "    steps:\n"
                f"      - {uses} Swatinem/rust-cache@abc\n"
            )
            try:
                findings = find_cache_restores(path)
            finally:
                path.unlink()
            self.assertEqual(len(findings), 1, uses)

    def test_commented_out_rust_cache_not_refused(self) -> None:
        path = self._write(
            "jobs:\n"
            "  build:\n"
            "    steps:\n"
            "      # - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3\n"
            "      - uses: actions/checkout@abc\n"
        )
        try:
            self.assertEqual(find_cache_restores(path), [])
        finally:
            path.unlink()

    def test_rejects_flow_mappings_and_unsafe_flow_sequences(self) -> None:
        cases = [
            (
                "flow mapping with cache",
                "jobs:\n  build:\n    steps:\n      - uses: actions/setup-node@abc\n"
                "        with: { cache: npm }\n",
            ),
            (
                "flow sequence single-pair mapping uses",
                'jobs:\n  build:\n    steps: ["uses" :"Swatinem/rust-cache@abc"]\n',
            ),
            (
                "flow sequence single-quoted pair mapping",
                "jobs:\n  build:\n    steps: ['uses' :Swatinem/rust-cache@abc]\n",
            ),
            (
                "flow sequence with nested mapping",
                "jobs:\n  build:\n    steps: [{ uses: Swatinem/rust-cache@abc }]\n",
            ),
            (
                "flow sequence trailing tokens",
                "jobs:\n  build:\n    needs: [verify] : extra\n",
            ),
        ]
        for label, body in cases:
            path = self._write(body)
            try:
                with self.subTest(label=label):
                    findings = find_cache_restores(path)
                    self.assertTrue(findings, f"expected refusal for {label}")
            finally:
                path.unlink()

    def test_rejects_block_scalar_and_multiline_uses_and_cache(self) -> None:
        cases = [
            (
                "block scalar folded uses",
                "jobs:\n  build:\n    steps:\n      - uses: >-\n"
                "          Swatinem/rust-cache@abc\n",
            ),
            (
                "block scalar literal cache",
                "jobs:\n  build:\n    steps:\n      - uses: actions/setup-node@abc\n"
                "        with:\n          cache: |\n            npm\n",
            ),
            (
                "empty uses value on next line",
                "jobs:\n  build:\n    steps:\n      - uses:\n"
                "          Swatinem/rust-cache@abc\n",
            ),
            (
                "multiline plain uses continuation",
                "jobs:\n  build:\n    steps:\n      - uses: Swatinem\n"
                "          /rust-cache@abc\n",
            ),
        ]
        for label, body in cases:
            path = self._write(body)
            try:
                with self.subTest(label=label):
                    findings = find_cache_restores(path)
                    self.assertTrue(findings, f"expected refusal for {label}")
            finally:
                path.unlink()

    def test_rejects_escapes_explicit_keys_anchors_and_linebreaks(self) -> None:
        cases = [
            (
                "double-quoted escaped cache key",
                'jobs:\n  build:\n    steps:\n      - uses: actions/setup-node@abc\n'
                '        with:\n          "ca\\x63he": npm\n',
            ),
            (
                "double-quoted escaped uses value",
                'jobs:\n  build:\n    steps:\n'
                '      - uses: "Sw\\x61tinem/rust-cache@abc"\n',
            ),
            (
                "explicit key syntax",
                "jobs:\n  build:\n    steps:\n      - ? uses\n"
                "        : Swatinem/rust-cache@abc\n",
            ),
            (
                "anchor on key",
                "jobs:\n  build:\n    steps:\n      - &c uses: Swatinem/rust-cache@abc\n",
            ),
            (
                "alias on value",
                "jobs:\n  build:\n    steps:\n      - uses: *c\n",
            ),
            (
                "tag on value",
                "jobs:\n  build:\n    steps:\n      - uses: !!str Swatinem/rust-cache@abc\n",
            ),
            (
                "bare CR hiding uses",
                "jobs:\n  build:\n    steps:\n"
                "      - name: ok\r        uses: Swatinem/rust-cache@abc\n",
            ),
            (
                "NEL linebreak hiding uses",
                "jobs:\n  build:\n    steps:\n"
                "      - name: ok # \x85- run: |\n"
                "        uses: Swatinem/rust-cache@abc\n",
            ),
        ]
        for label, body in cases:
            path = self._write(body)
            try:
                with self.subTest(label=label):
                    findings = find_cache_restores(path)
                    self.assertTrue(findings, f"expected refusal for {label}")
            finally:
                path.unlink()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path", type=Path, nargs="?", default=DEFAULT_WORKFLOW)
    parser.add_argument("--self-test", action="store_true", help="Run embedded unit tests")
    args = parser.parse_args()

    if args.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(CheckReleaseWorkflowTests)
        result = unittest.TextTestRunner(verbosity=1).run(suite)
        return 0 if result.wasSuccessful() else 1

    findings = find_cache_restores(args.path)
    if findings:
        for finding in findings:
            print(f"check-release-workflow: {finding}", file=sys.stderr)
        return 1

    print(f"check-release-workflow: {args.path} restores no cache")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
