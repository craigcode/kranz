#!/usr/bin/env python3
"""Scan tracked content or all reachable Git objects for private operator markers.

Markers are case-sensitive UTF-8 literals from KRANZ_PUBLIC_AUDIT_MARKERS_FILE and/or
KRANZ_PUBLIC_AUDIT_MARKERS. Blank lines and lines starting with # are ignored.
Only counts are reported: private vocabulary and matched content stay private.
"""
import argparse
from collections import defaultdict
import hashlib
import os
from pathlib import Path
import subprocess
import sys


# Owner review, 2026-12-22. One digest for the complete historical exposure
# (11 file versions, 18 exact byte ranges). Never learn this from a checkout
# during verification or accept a caller-supplied replacement.
REVIEWED_HISTORY = "d37b242eb42d4c9d754e1dbe4124827efdef19523248ebb45cc0916ac1bfa5da"
REVIEWED_RANGES = 18


class AuditError(Exception):
    """A public diagnostic that contains no vocabulary, paths or Git data."""


def load_markers():
    required = os.environ.get("KRANZ_REQUIRE_OPERATOR_MARKERS", "0")
    if required not in ("0", "1"):
        raise AuditError("KRANZ_REQUIRE_OPERATOR_MARKERS must be 0 or 1")
    sources = [os.environ.get("KRANZ_PUBLIC_AUDIT_MARKERS", "")]
    filename = os.environ.get("KRANZ_PUBLIC_AUDIT_MARKERS_FILE")
    if filename:
        try:
            sources.append(Path(filename).read_text(encoding="utf-8-sig"))
        except (OSError, UnicodeError) as error:
            raise AuditError("operator markers file cannot be read as UTF-8") from error
    markers = set()
    for source in sources:
        for line in source.removeprefix("\ufeff").splitlines():
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            if "\0" in line:
                raise AuditError("operator markers may not contain NUL")
            markers.add(line.encode("utf-8"))
    if required == "1" and not markers:
        raise AuditError("operator markers are required but no vocabulary was supplied")
    return sorted(markers)


def git(*args):
    return subprocess.check_output(["git", "--no-replace-objects", "-c", "core.fsmonitor=false", *args],
                                   stderr=subprocess.DEVNULL)


def scan_tree(markers):
    root = Path(os.fsdecode(git("rev-parse", "--show-toplevel").strip()))
    paths = git("ls-files", "--cached", "-z").split(b"\0")
    hits = 0
    for relative in paths:
        if not relative:
            continue
        path = root / os.fsdecode(relative)
        # A symlink's target text is what Git publishes, not the external
        # file it might point at on this operator's machine.
        data = os.fsencode(os.readlink(path)) if path.is_symlink() else path.read_bytes()
        if any(marker in relative or marker in data for marker in markers):
            hits += 1
    return hits


def object_children(kind, data, width):
    """Direct containment only. A commit contains its tree, never its parents."""
    if kind == b"tree":
        # Git stores each entry as mode SP name NUL followed by a raw object ID.
        offset = 0
        while offset < len(data):
            start = data.index(b"\0", offset) + 1
            offset = start + width
            if offset > len(data):
                raise AuditError("incomplete tree entry")
            yield data[start:offset].hex().encode("ascii")
    elif kind in (b"commit", b"tag"):
        prefix = b"tree " if kind == b"commit" else b"object "
        first = data[:data.index(b"\n")]
        if not first.startswith(prefix) or len(first) != len(prefix) + 2 * width:
            raise AuditError("invalid Git object link")
        yield first[len(prefix):]
    elif kind != b"blob":
        raise AuditError("unexpected Git object type")


def history_digest(matches, containers, refs):
    # A byte-identical copy reuses a blob ID. Bind every containing tree,
    # commit, tag and direct ref too, including copies deleted before the tip.
    exposed = set(matches)
    pending = list(exposed)
    while pending:
        for parent in containers.get(pending.pop(), ()):
            if parent not in exposed:
                exposed.add(parent)
                pending.append(parent)
    records = [b"object " + oid for oid in exposed]
    for oid, ranges in matches.items():
        for start, length in ranges:
            records.append(b"match %s %d %d" % (oid, start, length))
    for ref in refs.splitlines():
        if ref.partition(b" ")[0] in exposed:
            records.append(b"ref " + ref)
    return hashlib.sha256(b"\n".join(sorted(records))).hexdigest()


def matching_ranges(data, markers):
    for marker in markers:
        start = data.find(marker)
        while start >= 0:
            yield start, len(marker)
            start = data.find(marker, start + 1)


def scan_history(markers):
    if git("rev-parse", "--is-shallow-repository").strip() != b"false":
        raise AuditError("full history is required")
    objects = git("rev-list", "--objects", "--all", "--no-object-names").splitlines()
    if not objects:
        raise AuditError("history inventory is empty")
    refs = git("for-each-ref", "--format=%(refname)%00%(taggername)%00%(taggeremail)%00%(contents)")
    hits = int(any(marker in refs for marker in markers))
    containers = defaultdict(set)
    matches = defaultdict(list)
    range_count = 0
    process = subprocess.Popen(["git", "--no-replace-objects", "cat-file", "--batch"], stdin=subprocess.PIPE,
                               stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    try:
        for oid in objects:
            process.stdin.write(oid + b"\n")
            process.stdin.flush()
            header = process.stdout.readline().split()
            if len(header) != 3 or header[0] != oid:
                raise AuditError("Git object inventory cannot be verified")
            size = int(header[2])
            data = process.stdout.read(size)
            if len(data) != size or process.stdout.read(1) != b"\n":
                raise AuditError("Git object read was incomplete")
            kind = header[1]
            for child in object_children(kind, data, len(oid) // 2):
                containers[child].add(oid)
            if kind == b"blob":
                for span in matching_ranges(data, markers):
                    # Bound memory even for a very short marker in a large file.
                    ranges = matches[oid]
                    range_count += 1
                    if range_count > REVIEWED_RANGES:
                        break
                    ranges.append(span)
            elif any(marker in data for marker in markers):
                hits += 1
        process.stdin.close()
        if process.wait() != 0:
            raise AuditError("Git object scan failed")
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        process.stdout.close()
        if not process.stdin.closed:
            process.stdin.close()
    if matches:
        targets = git("for-each-ref", "--format=%(objectname) %(refname)")
        if (range_count > REVIEWED_RANGES
                or history_digest(matches, containers, targets) != REVIEWED_HISTORY):
            hits += len(matches)
        else:
            print(f"operator-marker audit: verified {len(matches)} previously reviewed file version(s)")
    return hits


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scope", choices=("tree", "history"))
    args = parser.parse_args()
    try:
        markers = load_markers()
        if not markers:
            print("operator-marker audit: no additional vocabulary configured; optional scan skipped")
            return 0
        hits = scan_tree(markers) if args.scope == "tree" else scan_history(markers)
    except AuditError as error:
        print(f"operator-marker audit: {error}", file=sys.stderr)
        return 2
    except (OSError, ValueError, subprocess.SubprocessError):
        # Exceptions can carry a private path, vocabulary or Git output.
        print("operator-marker audit: configuration or Git/content read failed; "
              "supply a readable nonempty vocabulary when required", file=sys.stderr)
        return 2
    if hits:
        print(f"operator-marker audit: {hits} matching {args.scope} entries; "
              "review privately before publication", file=sys.stderr)
        return 1
    print(f"operator-marker audit: {args.scope} passed with {len(markers)} supplied markers")
    return 0


if __name__ == "__main__":
    sys.exit(main())
