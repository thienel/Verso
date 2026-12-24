"""Exercise the upstream report with disposable, divergent Git histories."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().with_name("upstream-report.py")


class ReportTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.repo = Path(tmp.name)
        self.env = {**os.environ, "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}
        self.git("init", "-q", "-b", "fork")
        self.write("old file", "obsolete")
        self.write("dist/release-notes/old.txt", "removed notes")
        self.commit("base")
        self.git("tag", "base")
        self.git("switch", "-qc", "upstream")
        self.write("crates/verso/src/screens/reader.rs", "new screen")
        self.write("crates/verso/src/store.rs", "new storage")
        self.write("dist/release-notes/new.txt", "new features and fixes")
        self.write("identical", "same")
        self.git("rm", "-q", "old file", "dist/release-notes/old.txt")
        self.commit("upstream change")
        self.git("tag", "-a", "release", "-m", "release")
        self.git("switch", "-q", "fork")
        self.write("crates/verso/src/screens/reader.rs", "redesigned screen")
        self.write("identical", "same")
        self.write("fork only", "private to fork")
        self.commit("fork change")

    def git(self, *args):
        return subprocess.check_output(
            ["git", "-c", "user.name=Fixture", "-c", "user.email=test@example.invalid", *args],
            cwd=self.repo, env=self.env, text=True,
        )

    def write(self, name, contents):
        file = self.repo / name
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(contents)

    def commit(self, subject):
        self.git("add", "-A")
        self.git("commit", "-qm", subject)

    def run_report(self, *args):
        return subprocess.run([sys.executable, str(SCRIPT), *args], cwd=self.repo,
                              env=self.env, capture_output=True, text=True)

    def test_divergence(self):
        self.write("dirty file", "preserve me")
        refs = self.git("show-ref", "--head")
        status = self.git("status", "--porcelain")
        result = self.run_report("--base", "base", "release")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Shared and different: 1 | same result: 1 | upstream only: 4", result.stdout)
        self.assertIn("Screens and UI (1)", result.stdout)
        self.assertIn("Storage, metadata and compatibility (1)", result.stdout)
        self.assertIn("'old file'", result.stdout)
        self.assertIn("new features and fixes", result.stdout)
        self.assertIn("upstream change", result.stdout)
        for absent in ("fork only", "dirty file", "removed notes"):
            self.assertNotIn(absent, result.stdout)
        self.assertEqual(refs, self.git("show-ref", "--head"))
        self.assertEqual(status, self.git("status", "--porcelain"))

    def test_invalid_revisions(self):
        for args in [("--base", "base", "missing"), ("--base", "fork", "release"),
                     ("--base", "release", "release"), ("--base", "base", "--", "--help")]:
            with self.subTest(args=args):
                result = self.run_report(*args)
                self.assertEqual(result.returncode, 2)
                self.assertEqual(result.stdout, "")

    def test_incremental_review_without_a_merge(self):
        self.git("switch", "-q", "upstream")
        self.write("crates/verso/src/screens/reader.rs", "revised screen")
        self.write("old file", "obsolete")  # upstream reverted the deletion
        self.commit("next change")
        self.git("switch", "-q", "fork")
        result = self.run_report("--base", "base", "--since", "release", "upstream")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Shared and different: 1 | same result: 1 | upstream only: 0", result.stdout)
        self.assertIn("next change", result.stdout)
        self.assertNotIn("upstream change", result.stdout)
        self.assertNotIn("new features and fixes", result.stdout)

    def test_explicit_snapshot(self):
        result = self.run_report("--base", "base", "--fork", "base", "release")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Shared and different: 0 | same result: 0 | upstream only: 6", result.stdout)


if __name__ == "__main__":
    unittest.main()
