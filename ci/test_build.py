"""Small scheduler and coverage guards. Never launch cargo or the release scripts."""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import build


class Checks(unittest.TestCase):
    def test_requirements(self):
        for name, (parents, _) in build.JOBS.items():
            self.assertTrue(set(parents) <= build.JOBS.keys(), name)
        self.assertIn("sessions", build.JOBS["mcp"][0])
        for name in ("sessions", "960", "1380"):
            self.assertIn("harness", build.JOBS[name][0])
        self.assertEqual(len(set(build.SERIAL)), 10)
        for test in build.SERIAL:
            module, function = test.split("::")
            source = Path("src/wire/tests", module + ".rs").read_text()
            self.assertIn(f"fn {function}()", source)

    def test_dependency(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = tmp + "/built"
            times, _, _ = build.run({
                "verify": (["build"], ["test", "-f", path]),
                "build": ([], ["touch", path]),
            })
            self.assertEqual(list(times), ["build", "verify"])

    def test_no_success_after_failure(self):
        with self.assertRaisesRegex(RuntimeError, "bad exited"):
            build.run({"bad": ([], ["false"]), "other": ([], ["sleep", "10"])})

    def test_cycle(self):
        with self.assertRaisesRegex(RuntimeError, "Unreachable"):
            build.run({"bad": (["bad"], ["true"])})

    def test_total_limit(self):
        with patch("build.subprocess.check_output", return_value="2097152\n2097153\n"):
            with self.assertRaises(MemoryError):
                build.run({"bad": ([], ["sleep", "10"])})


if __name__ == "__main__":
    unittest.main()
