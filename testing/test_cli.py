"""Integration tests opt in with BIRLINN_TEST_CLI pointing to a freshly built CLI."""
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest


@unittest.skipUnless(os.environ.get("BIRLINN_TEST_CLI"), "set BIRLINN_TEST_CLI for embedded CLI tests")
class Embedded(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name).resolve()
        self.cli = Path(os.environ["BIRLINN_TEST_CLI"]).resolve(strict=True)
        self.app = root / "clicks"
        subprocess.run([self.cli, "new", self.app], capture_output=True, check=True)
        source = Path(__file__).with_name("fixtures") / "adb.rs"
        adb = root / ("adb.exe" if os.name == "nt" else "adb")
        subprocess.run(["rustc", source, "-o", adb], check=True)
        # Keep the real platform tools and all attached devices out of the test.
        self.env = dict(os.environ, PATH=str(root), ANDROID_HOME=str(root),
                        BIRLINN_PYTHON=sys.executable)

    def ui(self, *words, stdin=None, code=0):
        result = subprocess.run([self.cli, "ui", *words], cwd=self.app, input=stdin,
                                env=self.env, text=True, encoding="utf8", capture_output=True,
                                timeout=30)
        self.assertEqual(result.returncode, code, (result.stdout, result.stderr))
        return json.loads(result.stdout)

    def test_installed_counter(self):
        screen = self.ui("observe", "--platform", "android", "--state", "state.json")
        self.assertEqual(screen["screen"][0]["name"], "Count · 0")
        changed = self.ui("act", "-", "--state", "state.json",
                          stdin='{"action":"tap","name":"Add one"}')
        self.assertNotEqual(screen["revision"], changed["revision"])
        self.assertEqual((self.app / "count").read_text(), "1")
        self.assertEqual(self.ui("explore", "--steps", "2", "--output", "trace.json")["steps"], 2)
        self.assertEqual(self.ui("replay", "trace.json")["status"], "passed")
        self.assertEqual((self.app / "count").read_text(), "2")
        self.assertIn("Observe again", self.ui("tap", "Add one", "--state", "state.json",
                                               code=1)["error"])
        self.assertEqual((self.app / "count").read_text(), "2")
        self.assertIn("error", self.ui("explore", "--steps", "0", code=1))
