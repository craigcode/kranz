#!/usr/bin/env python3
"""Verify the narrow desktop patches and prevent a registry fallback."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tomllib

root = Path(__file__).resolve().parent.parent
base = root / "apps/dashboard/src-tauri"
manifest = json.loads((base / "vendor/backports.json").read_text())
lock_paths = ["Cargo.lock", "security-tests/Cargo.lock"]
locks = [(path, tomllib.loads((base / path).read_text())) for path in lock_paths]
packages = locks[0][1]["package"]
for crate in manifest["crates"]:
    name, version = crate["name"], crate["version"]
    directory = base / "vendor" / name
    actual = {p.relative_to(directory).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest()
              for p in directory.rglob("*") if p.is_file() and p.relative_to(directory).parts[0] != "target"}
    if actual != crate["patchedFiles"]:
        sys.exit(f"desktop backport contents drifted: {name}")
    changed = {path for path in set(crate["upstreamFiles"]) | set(actual)
               if crate["upstreamFiles"].get(path) != actual.get(path)}
    expected = set(crate["patchFiles"])
    if changed != expected:
        sys.exit(f"unexpected desktop backport patch scope: {name}")
    for lock_path, lock in locks:
        resolved = [p for p in lock["package"] if p["name"] == name]
        if lock_path == "Cargo.lock" or resolved:
            if len(resolved) != 1 or resolved[0]["version"] != version or "source" in resolved[0]:
                sys.exit(f"desktop backport bypassed by {lock_path}: {name}")
if any(p["name"] in {"proc-macro-error", "proc-macro-error-attr", "proc-macro-error2", "proc-macro-error-attr2"}
       for _, lock in locks for p in lock["package"]):
    sys.exit("unmaintained macro helper returned to the desktop dependency graph")

# Cargo resolves weak optional features in the lockfile even when the
# dependency is inactive. Confine the maintenance waiver to that one edge.
if any(p["name"] == "chrono" for p in packages):
    parents = {p["name"] for p in packages
               if any(dep.split()[0] == "chrono" for dep in p.get("dependencies", []))}
    if parents != {"serde_with"}:
        sys.exit("unexpected chrono dependency in the desktop lockfile")
    tree = subprocess.check_output(
        ["cargo", "tree", "--locked", "--target", "all", "--prefix", "none", "--format", "{p}"],
        cwd=base, text=True,
    )
    active = {line.split()[0] for line in tree.splitlines() if line.strip()}
    if not {"kranz-dashboard", "serde_with"}.issubset(active):
        sys.exit("could not verify the desktop dependency graph")
    if "chrono" in active:
        sys.exit("chrono is active in the desktop build; the lockfile exception does not apply")
elif "RUSTSEC-2026-0543" in tomllib.loads((base / ".cargo/audit.toml").read_text())["advisories"]["ignore"]:
    sys.exit("remove the obsolete chrono advisory exception")
print("desktop backports: verified patches, path dependencies and inactive chrono exception")
