#!/usr/bin/env python3
import hashlib
import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parent
TERM = "operator-fixture[private]"
sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location("audit", SCRIPTS / "audit-operator-markers.py")
audit = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(audit)


class OperatorMarkerAuditTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.repo = self.root / "repo"
        self.repo.mkdir()
        self.env = {k: v for k, v in os.environ.items()
                    if not k.startswith(("KRANZ_", "GIT_"))}
        self.git("init")
        self.git("config", "user.name", "audit-fixture")
        self.git("config", "user.email", "audit@example.invalid")
        self.git("config", "commit.gpgsign", "false")
        self.git("commit", "--allow-empty", "-m", "initial")

    def git(self, *args):
        return subprocess.run(["git", "-c", "core.hooksPath=/dev/null",
                               "-c", "core.fsmonitor=false", *args], cwd=self.repo,
                              env=self.env, check=True, capture_output=True)

    def audit(self, scope, markers="", required="1", filename=None, wrapper=False):
        env = dict(self.env, KRANZ_PUBLIC_AUDIT_MARKERS=markers,
                   KRANZ_REQUIRE_OPERATOR_MARKERS=required, KRANZ_SKIP_GITLEAKS="1")
        if filename is not None:
            env["KRANZ_PUBLIC_AUDIT_MARKERS_FILE"] = str(filename)
        command = (["bash", str(SCRIPTS / f"audit-public-{scope}.sh")] if wrapper else
                   [sys.executable, str(SCRIPTS / "audit-operator-markers.py"), scope])
        result = subprocess.run(command, cwd=self.repo, env=env, capture_output=True, text=True)
        self.assertNotIn(TERM, result.stdout + result.stderr)
        return result

    def track(self, name, data):
        path = self.repo / name
        path.write_bytes(data)
        self.git("add", name)
        self.git("commit", "-m", "fixture content")

    def test_both_public_wrappers_require_a_nonempty_vocabulary(self):
        for scope in ("tree", "history"):
            with self.subTest(scope=scope):
                self.assertEqual(self.audit(scope, wrapper=True).returncode, 2)
                self.assertEqual(self.audit(scope, "\n# comment only\n", wrapper=True).returncode, 2)
                self.assertEqual(self.audit(scope, TERM, wrapper=True).returncode, 0)

    def test_literal_markers_are_not_regular_expressions(self):
        self.track("clean.txt", b"operator-fixturep")
        self.assertEqual(self.audit("tree", TERM).returncode, 0)
        (self.repo / "clean.txt").write_text(TERM)
        self.assertEqual(self.audit("tree", TERM, wrapper=True).returncode, 1)

    def test_file_and_environment_vocabularies_are_both_applied(self):
        vocabulary = self.root / "private-vocabulary"
        vocabulary.write_bytes(b"\xef\xbb\xbf# reviewed\r\n" + TERM.encode() + b"\r\n")
        self.track("payload.bin", b"\0" + TERM.encode())
        self.assertEqual(self.audit("tree", "other-fixture", filename=vocabulary).returncode, 1)
        self.assertEqual(self.audit("tree", "other-fixture").returncode, 0)

    def test_missing_or_invalid_files_and_flags_fail_closed_without_echo(self):
        missing = self.root / TERM
        self.assertEqual(self.audit("tree", filename=missing).returncode, 2)
        missing.write_bytes(b"\xff")
        self.assertEqual(self.audit("tree", filename=missing).returncode, 2)
        self.assertEqual(self.audit("tree", TERM, required="yes").returncode, 2)

    def test_history_finds_deleted_content(self):
        self.track("private.txt", TERM.encode())
        self.git("rm", "private.txt")
        self.git("commit", "-m", "remove fixture")
        self.assertEqual(self.audit("tree", TERM).returncode, 0)
        self.assertEqual(self.audit("history", TERM, wrapper=True).returncode, 1)

    def reviewed_fixture(self):
        # Construct the expected receipt independently of the scanner. All
        # changes to the policy constant are confined to this test process.
        self.addCleanup(os.chdir, Path.cwd())
        os.chdir(self.repo)
        (self.repo / "nested").mkdir()
        self.track("nested/old", b"\0" + TERM.encode() + b" other")
        commit, root, tree, blob = self.git(
            "rev-parse", "HEAD", "HEAD^{tree}", "HEAD:nested", "HEAD:nested/old"
        ).stdout.splitlines()
        records = [b"object " + oid for oid in (commit, root, tree, blob)]
        records.append(b"match %s 1 %d" % (blob, len(TERM)))
        self.git("tag", "-a", "old", "-m", "historical fixture")
        tag = self.git("rev-parse", "refs/tags/old").stdout.strip()
        self.git("update-ref", "refs/remotes/pull/1/head", "HEAD")
        records.extend([b"object " + tag, b"ref " + tag + b" refs/tags/old",
                        b"ref " + commit + b" refs/remotes/pull/1/head"])
        digest = hashlib.sha256(b"\n".join(sorted(records))).hexdigest()
        self.git("rm", "nested/old")
        self.git("commit", "-m", "remove fixture")
        patch = mock.patch.object(audit, "REVIEWED_HISTORY", digest)
        patch.start()
        self.addCleanup(patch.stop)
        self.assertEqual(audit.scan_history([TERM.encode()]), 0)
        return commit.decode()

    def test_reviewed_history_allows_clean_descendants_but_never_the_current_tree(self):
        commit = self.reviewed_fixture()
        self.track("clean", b"clean")
        self.assertEqual(audit.scan_history([TERM.encode()]), 0)
        self.git("checkout", commit, "--", "nested/old")
        self.assertEqual(audit.scan_tree([TERM.encode()]), 1)

    def test_reviewed_blob_reintroduced_then_deleted_still_fails(self):
        commit = self.reviewed_fixture()
        self.git("checkout", commit, "--", "nested/old")
        self.git("commit", "-m", "restore identical tree")
        self.git("rm", "nested/old")
        self.git("commit", "-m", "clean tip")
        self.assertEqual(audit.scan_tree([TERM.encode()]), 0)
        self.assertGreater(audit.scan_history([TERM.encode()]), 0)

    def test_reviewed_blob_copied_on_another_branch_fails(self):
        self.reviewed_fixture()
        self.git("checkout", "-b", "unmerged")
        self.track("copy", b"\0" + TERM.encode() + b" other")
        self.git("checkout", "-")
        self.assertGreater(audit.scan_history([TERM.encode()]), 0)

    def test_reviewed_history_rejects_new_ref_to_old_snapshot(self):
        commit = self.reviewed_fixture()
        self.git("branch", "revived", commit)
        self.assertGreater(audit.scan_history([TERM.encode()]), 0)

    def test_reviewed_history_is_specific_to_exact_ranges_and_content(self):
        self.reviewed_fixture()
        self.assertGreater(audit.scan_history([TERM.encode(), b" other"]), 0)
        self.assertGreater(audit.scan_history([TERM.encode()[:-1]]), 0)
        self.track("changed", b"new " + TERM.encode())
        self.assertGreater(audit.scan_history([TERM.encode()]), 0)

    def test_reviewed_history_never_covers_metadata(self):
        self.reviewed_fixture()
        self.git("commit", "--allow-empty", "-m", TERM)
        self.assertGreater(audit.scan_history([TERM.encode()]), 0)

    def test_matching_ranges_include_overlaps(self):
        self.assertEqual(list(audit.matching_ranges(b"aaaa", [b"aaa"])), [(0, 3), (1, 3)])

    def test_reviewed_history_rejects_truncated_git_links(self):
        for kind, raw in [(b"tree", b"100644 file\0short"), (b"tag", b"object short\n"),
                          (b"commit", b"tree short\n")]:
            with self.subTest(kind=kind), self.assertRaises(audit.AuditError):
                list(audit.object_children(kind, raw, 20))

    def test_excess_matches_cannot_be_truncated_into_an_approval(self):
        self.reviewed_fixture()
        with mock.patch.object(audit, "REVIEWED_RANGES", 1):
            self.assertGreater(audit.scan_history([TERM.encode(), b" other"]), 0)

    def test_history_finds_commit_messages_and_identity_headers(self):
        self.git("commit", "--allow-empty", "-m", TERM)
        self.assertEqual(self.audit("history", TERM).returncode, 1)
        self.git("-c", "user.name=identity-fixture", "commit", "--allow-empty", "-m", "identity")
        self.assertEqual(self.audit("history", "identity-fixture").returncode, 1)

    def test_history_finds_branch_names_and_annotated_tag_metadata(self):
        self.git("branch", "private-ref-fixture")
        self.assertEqual(self.audit("history", "private-ref-fixture").returncode, 1)
        self.git("tag", "-a", "fixture-tag", "-m", TERM)
        self.assertEqual(self.audit("history", TERM).returncode, 1)

    def test_tree_checks_symlink_text_without_reading_its_target(self):
        target = self.root / "outside"
        target.write_text(TERM)
        (self.repo / "link").symlink_to(target)
        self.git("add", "link")
        self.assertEqual(self.audit("tree", TERM).returncode, 0)
        (self.repo / "link").unlink()
        (self.repo / "link").symlink_to(TERM)
        self.assertEqual(self.audit("tree", TERM).returncode, 1)

    def test_missing_tracked_content_fails_closed(self):
        self.track("tracked", b"clean")
        (self.repo / "tracked").unlink()
        self.assertEqual(self.audit("tree", TERM).returncode, 2)

    def test_shallow_history_cannot_claim_an_all_history_pass(self):
        clone = self.root / "shallow"
        subprocess.run(["git", "clone", "--depth=1", self.repo.as_uri(), str(clone)],
                       check=True, env=self.env, capture_output=True)
        self.repo = clone
        self.assertEqual(self.audit("history", TERM).returncode, 2)

    def test_unconfigured_optional_scan_preserves_existing_workflow(self):
        for scope in ("tree", "history"):
            with self.subTest(scope=scope):
                result = self.audit(scope, required="0")
                self.assertEqual(result.returncode, 0)
                self.assertIn("optional scan skipped", result.stdout)

    def test_optional_mode_still_rejects_a_configured_match(self):
        self.track("private.txt", TERM.encode())
        for scope in ("tree", "history"):
            with self.subTest(scope=scope):
                self.assertEqual(self.audit(scope, TERM, required="0").returncode, 1)


if __name__ == "__main__":
    unittest.main()
