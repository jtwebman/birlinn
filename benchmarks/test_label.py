"""Fast fixture checks. No SDK, Rust compiler, display or device required."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import Mock, patch

from label_android import PACKAGE, check, status_height, visible_label
from label_project import create
from label_windows import measure


def hierarchy(rect, package=PACKAGE):
    return f"""<hierarchy><node package="{package}" content-desc="Reading list"
    bounds="{rect}" /></hierarchy>UI hierarchy dumped"""


class AndroidLabelTests(unittest.TestCase):
    report = "InsetsSource id=e99 type=statusBars frame=[0,0][720,42] visible=true flags="

    def test_status_bar_occlusion(self):
        inset = status_height(self.report)
        self.assertEqual(inset, 42)
        self.assertIsNone(visible_label(hierarchy("[0,0][720,28]"), inset))
        self.assertIsNone(visible_label(hierarchy("[0,41][720,70]"), inset))
        self.assertEqual(visible_label(hierarchy("[0,42][720,70]"), inset), (0, 42, 720, 70))
        with self.assertRaises(ValueError):
            status_height(self.report.replace("true", "false"))

    def test_ignore_another_window_and_empty_bounds(self):
        self.assertIsNone(visible_label(hierarchy("[28,70][720,98]", "other"), 42))
        self.assertIsNone(visible_label(hierarchy("[28,70][28,98]"), 42))
        self.assertIsNone(visible_label(hierarchy("[28,70][720,70]"), 42))

    @patch("label_android.time.sleep")
    def test_wait_for_accessibility_after_first_frame(self, _sleep):
        device = Mock()
        device.shell.return_value = self.report
        device.run.side_effect = ["<hierarchy></hierarchy>", hierarchy("[28,70][720,98]")]
        self.assertEqual(check(device)["label"], (28, 70, 720, 98))
        self.assertEqual(device.foreground.call_count, 2)

    @patch("label_android.time.sleep")
    def test_missing_label_fails_after_bounded_retries(self, _sleep):
        device = Mock()
        device.shell.return_value = self.report
        device.run.return_value = "<hierarchy></hierarchy>"
        with self.assertRaises(RuntimeError):
            check(device)
        self.assertEqual(device.run.call_count, 3)


class WindowsLabelTests(unittest.TestCase):
    def test_flat_build_cannot_silently_select_full_runtime(self):
        full = [(144, "merged", "<rune::runtime::RuntimeCore>::commit")]
        flat = [(48, "merged", "rune::flat_core::draw::<rune_gpu::Buffer>")]
        self.assertEqual(measure(full, "full-runtime")["rune::runtime::"], 144)
        spans = measure(flat, "flat-core")
        self.assertEqual(spans["rune::flat_core::"], 48)
        self.assertEqual(spans["rune_gpu::"], 48)
        for invalid in ([], full, full + flat):
            with self.assertRaises(ValueError):
                measure(invalid, "flat-core")


class LabelProjectTests(unittest.TestCase):
    def test_distinct_runtime_dependencies(self):
        with TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "crates/rune").mkdir(parents=True)
            (root / "crates/rune/Cargo.toml").touch()
            for kind in ("cpu", "gpu", "android"):
                create(root / kind, root, kind)
                manifest = (root / kind / "Cargo.toml").read_text(encoding="utf8")
                self.assertIn("default-features = false", manifest)
                self.assertEqual('"accessibility"' in manifest, kind != "gpu")
                self.assertEqual('"cpu-boot"' in manifest, kind == "cpu")
                self.assertEqual('"cdylib"' in manifest, kind == "android")
                self.assertEqual('"direct-vulkan"' in manifest, kind == "gpu")
                self.assertNotIn('"flat-core"', manifest)
            self.assertIn(PACKAGE, (root / "android/birlinn.toml").read_text(encoding="utf8"))
            self.assertTrue((root / "android/assets/icon.png").is_file())
            with self.assertRaises(FileExistsError):
                create(root / "android", root, "cpu")


if __name__ == "__main__":
    unittest.main()
