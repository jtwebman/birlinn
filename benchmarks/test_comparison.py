"""Check the Tauri preparation and Android metrics without an SDK or a display."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import Mock

from android import TAURI, contact_count, contact_sample, drag_sample, launch_sample, visible
from android_search import parse_samples
from android_visual import COVERS, compare_bands, cover_bands
from android_workflow import rows, workflow
from tauri.prepare import prepare


def history(*times):
    return "16666667\n" + "".join(f"0 {t * 1_000_000} 0\n" for t in times)


class ComparisonTests(unittest.TestCase):
    def test_immediate_and_delayed_contact_samples(self):
        activity = "lastUserActivityTime=1000 (40 ms ago)\n"
        sample = contact_sample(history(500), activity + history(500, 650, 810),
                                [history(810, 990, 1100)])
        self.assertEqual((sample["immediate_count"], sample["later_count"]), (2, 2))
        self.assertEqual(contact_count(sample), 3)
        with self.assertRaises(ValueError):
            contact_sample(history(500), activity, [history(600)])

    def test_search_timing_requires_both_directions(self):
        import json
        rows = [dict(ns=i * 1000000, polls=2) for i in range(1, 21)]
        output = ("INSTRUMENTATION_RESULT: samples=" + json.dumps({"type": rows, "clear": rows})
                  + "\nINSTRUMENTATION_CODE: -1\n")
        parsed = parse_samples(output, 20)
        self.assertEqual(parsed["type"]["median_ms"], 10.5)
        self.assertEqual(parsed["clear"]["p95_ms"], 19)
        with self.assertRaises(ValueError):
            parse_samples(output, 19)
        with self.assertRaises(RuntimeError):
            parse_samples("INSTRUMENTATION_CODE: 0", 20)

    def test_result_order_follows_screen_positions(self):
        from xml.etree.ElementTree import Element
        nodes = {"5. A": Element("node", bounds="[20,180][100,260]"),
                 "9. B": Element("node", bounds="[20,100][100,180]")}
        self.assertEqual(rows(nodes), [9, 5])

    def test_edit_filter_and_search(self):
        def tree(*labels, focused=False, query="", read=True):
            parts = ['<hierarchy>']
            for label in labels:
                parts.append(f'<node package="books" content-desc="{label}" bounds="[1,3][21,13]" '
                             f'checked="{str(read).lower()}"/>')
            parts.append(f'<node package="books" content-desc="Search books" text="{query}" '
                         f'focused="{str(focused).lower()}" bounds="[2,4][22,14]"/>')
            # Off-screen rows and other packages must never affect the observed result.
            parts.append('<node package="books" content-desc="2. Hidden" bounds="[0,0][0,0]"/>')
            parts.append('<node package="other" content-desc="3. Other" bounds="[0,0][20,20]"/>')
            return "".join(parts) + "</hierarchy>"

        d = Mock(package="books")
        first = "1. Salt and Stars, Ada Reed"
        d.run.side_effect = [tree("2500 read", first), tree("2499 read", first, "Finished", read=False),
                             tree("5. A", "9. B", "13. C"), tree(focused=True),
                             tree("5. A", "13. C", "21. D", focused=True, query="June")]
        self.assertEqual(workflow(d)["results"], [5, 13, 21])
        self.assertEqual([c.args[0] for c in d.gesture.call_args_list],
                         ["input tap 11 8", "input tap 11 8", "input tap 12 9", "input text June"])

    def test_drag_needs_visible_moving_covers(self):
        try:
            from PIL import Image
        except ImportError:
            self.skipTest("Visual sampling requires Pillow")
        image = Image.new("RGB", (128, 384), "white")
        blank = cover_bands(image)
        image.paste(COVERS[0], (10, 140, 24, 180))
        image.paste(COVERS[1], (10, 200, 24, 240))
        initial = cover_bands(image)
        self.assertEqual(len(set(initial) - {0}), 2)
        self.assertFalse(compare_bands(initial, blank)["moving"])
        self.assertFalse(compare_bands(initial, initial)["moving"])
        # A single changed line should not pass for scrolling.
        almost = initial.copy()
        almost[0] = 1
        self.assertFalse(compare_bands(initial, almost)["moving"])
        moved = Image.new("RGB", image.size, "white")
        moved.paste(image, (0, -12))
        self.assertTrue(compare_bands(initial, cover_bands(moved))["moving"])

    def test_generated_views(self):
        source = Path(__file__).resolve().parent / "electron"
        with TemporaryDirectory() as tmp:
            desktop, mobile = Path(tmp) / "desktop", Path(tmp) / "mobile"
            prepare(desktop)
            prepare(mobile, android=True)
            for project in [desktop, mobile / "src-tauri"]:
                self.assertEqual((project / "dist/app.js").read_bytes(), (source / "app.js").read_bytes())
                self.assertEqual({p.name for p in (project / "dist").iterdir()}, {"index.html", "app.js"})
                self.assertTrue((project / "Cargo.lock").exists())
                self.assertEqual((project / "icons/icon.ico").read_bytes()[22:],
                                 (project / "icons/icon.png").read_bytes())
            self.assertEqual((desktop / "dist/index.html").read_bytes(), (source / "index.html").read_bytes())
            self.assertIn("safe-area-inset-top", (mobile / "src-tauri/dist/index.html").read_text())
            self.assertIn("mobile_entry_point", (mobile / "src-tauri/src/lib.rs").read_text())
            with self.assertRaises(FileExistsError):
                prepare(desktop)

    def test_renderer_pss(self):
        d = Mock(activity=TAURI, package=TAURI.split("/")[0])
        d.launch.return_value = 101, 40000
        service = "    app=ProcessRecord{a123 123:com.google.android.webview:sandboxed_process0:content}"
        d.shell.side_effect = [service + "\n" + service, "TOTAL PSS: 8000"]
        self.assertEqual(launch_sample(d), dict(total_ms=101, pss_kib=48000,
                                               host_pss_kib=40000, renderer_pss_kib=8000))
        d.shell.assert_called_with("dumpsys meminfo 123")

    def test_missing_renderer(self):
        d = Mock(activity=TAURI, package=TAURI.split("/")[0])
        d.launch.return_value = 101, 40000
        d.shell.return_value = ""
        with self.assertRaises(RuntimeError):
            launch_sample(d)

    def test_late_and_duplicate_frames(self):
        sample = drag_sample(history(200), [history(200, 550), history(550, 975, 1005, 1660)], 1000, 45)
        self.assertEqual(sample["relative_ns"], [-450000000, -25000000, 5000000])
        self.assertEqual(drag_sample(history(50), [history(50)], 1000, 60)["relative_ns"], [])
        with self.assertRaises(ValueError):
            drag_sample(history(10), [], 1000, 800)
        with self.assertRaises(ValueError):
            drag_sample(history(10), ["8333333\n"], 1000, 20)

    def test_webview_rows(self):
        package = TAURI.split("/")[0]
        d = Mock(activity=TAURI, package=package)
        d.run.side_effect = ["<hierarchy></hierarchy>", f"""<hierarchy>
          <node text="Reading list"/><node text="2500 read"/>
          <node package="{package}" text="1 Title Author Read" bounds="[0,0][0,0]"/>
          <node package="{package}" text="2 Other Author To read" bounds="[4,630][800,821]"/>
          </hierarchy>"""]
        self.assertEqual(visible(d), (2, 630))
