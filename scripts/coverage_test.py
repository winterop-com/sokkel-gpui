"""Tests of coverage.py: `python3 scripts/coverage_test.py`. Each test runs a copy of the script in a folder of its own."""

import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "coverage.py"


def run(folder: Path, *args: str) -> subprocess.CompletedProcess:
    """Runs a copy of the script in `folder/sokkel-gpui`, where one page names the button as built."""
    repo = folder / "sokkel-gpui"
    (repo / "scripts").mkdir(parents=True)
    (repo / "docs" / "parts").mkdir(parents=True)
    shutil.copy(SCRIPT, repo / "scripts" / "coverage.py")
    (repo / "docs" / "parts" / "values.md").write_text("- button: built\n")
    return subprocess.run([sys.executable, "-B", str(repo / "scripts" / "coverage.py"), *args], capture_output=True, text=True)


class Coverage(unittest.TestCase):
    def test_no_contract_is_a_failure(self):
        for args in ([], ["--check"]):
            with tempfile.TemporaryDirectory() as folder:
                result = run(Path(folder), *args)
                self.assertNotEqual(result.returncode, 0, args)
                self.assertIn("No contract", result.stderr)
                self.assertNotIn("0 of 0", result.stdout)

    def test_a_contract_is_counted(self):
        with tempfile.TemporaryDirectory() as folder:
            parts = Path(folder) / "sokkel-design" / "parts"
            parts.mkdir(parents=True)
            (parts / "button.json").write_text("{}")
            result = run(Path(folder), "--check")
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("1 of 1 parts are built, and 0 of 0 patterns", result.stdout)


if __name__ == "__main__":
    unittest.main()
