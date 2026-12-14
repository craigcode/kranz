#!/usr/bin/env python3
"""Exercise the trusted domain-lint workflow step against local Git fixtures."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import textwrap
import unittest

WORKFLOW = Path(__file__).resolve().parents[1] / ".github/workflows/domain-lint.yml"
CANARY = "zz-acme lint canary"


class DomainLintWorkflowTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.trusted = self.root / "trusted"
        self.repo = self.root / "proposal.git"
        self.repo.mkdir()
        self.env = dict(PATH=os.environ["PATH"], HOME=str(self.root), GIT_CONFIG_NOSYSTEM="1")
        self.git("init", "--quiet", "--template=")
        binary = self.trusted / "target/debug/kranz"
        binary.parent.mkdir(parents=True)
        binary.symlink_to(Path(shutil.which("kranz")).resolve())
        terms = self.root / "terms"
        terms.write_text(CANARY)
        subprocess.run([binary, "--repo", self.trusted, "domain-lint", "--seed-config", terms],
                       env=self.env, check=True, capture_output=True)
        self.policy = self.trusted / ".kranz/domain-denylist.json"
        (self.repo / "README").write_text("Clean text")
        self.clean = self.commit()

    def git(self, *args):
        return subprocess.check_output(
            ["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", *args],
            cwd=self.repo, env=self.env, text=True, stderr=subprocess.PIPE,
        ).strip()

    def commit(self):
        self.git("add", "--force", ".")
        self.git("commit", "--quiet", "-m", "fixture")
        self.git("update-ref", "refs/pull/17/head", "HEAD")
        return self.git("rev-parse", "HEAD")

    def scan(self, sha, event="pull_request_target"):
        # Execute the actual reader from the trusted workflow, without a
        # dependency on a YAML library or a local GitHub runner.
        workflow = WORKFLOW.read_text()
        step = workflow.split("- name: Lint raw blobs from the event commit", 1)[1]
        reader = step.split("run: |\n", 1)[1].split("\n  report:", 1)[0]
        env = dict(self.env, GITHUB_SERVER_URL=self.root.as_uri(), GITHUB_REPOSITORY="proposal",
                   GITHUB_EVENT_NAME=event, RUNNER_TEMP=str(self.root), PR_NUMBER="17",
                   PR_HEAD_SHA=sha, TRUSTED_SHA=self.clean, EVENT_SHA=sha if event == "push" else self.clean)
        result = subprocess.run(["bash", "-e", "-c", textwrap.dedent(reader)],
                                cwd=self.trusted, env=env, capture_output=True, text=True)
        stop, *body, resume = result.stdout.splitlines()
        self.assertRegex(stop, "^::stop-commands::[0-9a-f]{64}$")
        self.assertEqual(resume, f"::{stop.split('::')[-1]}::")
        result.stdout = "\n".join(body)
        return result

    def test_clean_pr_and_push_skip_links_and_use_the_event_revision(self):
        (self.repo / "link").symlink_to(self.root / "terms")
        (self.repo / "program").write_text("#!/bin/sh\nexit 1\n")
        (self.repo / "program").chmod(0o755)
        head = self.commit()
        result = self.scan(head)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["filesScanned"], 2)
        pushed = self.scan(self.clean, "push")
        self.assertEqual(pushed.returncode, 0, pushed.stderr)
        self.assertEqual(json.loads(pushed.stdout)["filesScanned"], 1)

    def test_proposed_policy_and_export_rules_cannot_hide_tracked_findings(self):
        (self.repo / "hidden").write_text(CANARY)
        (self.repo / ".gitignore").write_text("hidden\n")
        (self.repo / ".gitattributes").write_text("hidden export-ignore\n")
        first = self.scan(self.commit())
        self.assertEqual(first.returncode, 1, first.stderr)
        finding, = json.loads(first.stdout)["findings"]
        self.assertEqual(finding["path"], "hidden")
        (self.repo / ".kranz").mkdir()
        (self.repo / ".kranz/domain-denylist.json").write_text("{}")
        waiver = self.repo / ".kranz/domain-allowlist"
        waiver.write_text(finding["fingerprint"] + "\n")
        head = self.commit()
        for event in ("pull_request_target", "push"):
            result = self.scan(head, event)
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertEqual(json.loads(result.stdout)["findings"], [finding])
        shutil.copyfile(waiver, self.trusted / ".kranz/domain-allowlist")
        reviewed = self.scan(head)
        self.assertEqual(reviewed.returncode, 0, reviewed.stderr)

    def test_history_includes_side_branches_even_if_tip_is_clean(self):
        initial = self.git("branch", "--show-current")
        self.git("checkout", "-qb", "side")
        (self.repo / "temporary").write_text(CANARY)
        self.commit()
        (self.repo / "temporary").unlink()
        self.commit()
        self.git("checkout", "-q", initial)
        self.git("merge", "--no-ff", "--quiet", "-m", "merge fixture", "side")
        self.git("update-ref", "refs/pull/17/head", "HEAD")
        for event in ("pull_request_target", "push"):
            result = self.scan(self.git("rev-parse", "HEAD"), event)
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertEqual(json.loads(result.stdout)["findings"][0]["path"], "temporary")

    def test_same_blob_needs_its_own_waiver_at_an_earlier_path(self):
        (self.repo / "early").write_text(CANARY)
        self.commit()
        (self.repo / "early").rename(self.repo / "late")
        head = self.commit()
        initial = self.scan(head)
        self.assertEqual(initial.returncode, 1, initial.stderr)
        finding, = json.loads(initial.stdout)["findings"]
        self.assertEqual(finding["path"], "late")
        (self.trusted / ".kranz/domain-allowlist").write_text(finding["fingerprint"] + "\n")
        result = self.scan(head)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(json.loads(result.stdout)["findings"][0]["path"], "early")

    def test_pr_base_cannot_select_the_trusted_policy(self):
        for path in (WORKFLOW, WORKFLOW.with_name("secret-scan.yml")):
            workflow = path.read_text()
            self.assertNotIn("pull_request.base.sha", workflow)
            self.assertIn("github.sha", workflow)

    def test_rejects_paths_that_alias_a_waiver_after_normalization(self):
        # The linter converts backslashes to slashes in waiver paths.
        (self.repo / "docs\\example").write_text("Clean text")
        result = self.scan(self.commit())
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Unsafe tree path", result.stderr)

    def test_moved_ref_and_missing_policy_fail_closed(self):
        (self.repo / "README").write_text("Newer clean text")
        head = self.commit()
        moved = self.scan(self.clean)
        self.assertNotEqual(moved.returncode, 0)
        self.assertIn("does not match event SHA", moved.stderr)
        self.policy.unlink()
        missing = self.scan(head)
        self.assertNotEqual(missing.returncode, 0)
        self.assertIn("domain-denylist.json", missing.stderr)


if __name__ == "__main__":
    unittest.main()
