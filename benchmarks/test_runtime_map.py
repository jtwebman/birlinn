"""Run with python -B -m unittest discover -s benchmarks -p test_runtime_map.py."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from runtime_map import core_methods, summarize


class RuntimeMapTests(unittest.TestCase):
    def test_only_unambiguous_methods_are_assigned(self):
        with TemporaryDirectory() as folder:
            checkout = Path(folder)
            root = checkout / "crates/rune/src/runtime"
            root.mkdir(parents=True)
            with self.assertRaises(ValueError):
                core_methods(checkout)
            for group in ("paint", "input", "paint_tests"):
                (root / f"{group}.rs").write_text(
                    "impl RuntimeCore {\n"
                    f"    pub(in crate::runtime) fn {group}(&self) {{}}\n"
                    "    fn shared(&self) {}\n"
                    "}\n"
                    "impl Other {\n    fn unrelated(&self) {}\n}\n"
                )
            self.assertEqual(core_methods(checkout), {"paint": "paint", "input": "input"})

    def test_cleanup_counts_toward_its_parent_once(self):
        symbols = [
            (60, "<rune::runtime::RuntimeCore>::apply"),
            (16, "?dtor$12@?0?<rune::runtime::RuntimeCore>::apply@4HA"),
            (24, "<rune::runtime::RuntimeCore>::unknown"),
            (30, "rune::runtime::paint::walk"),
            (20, "core::ptr::drop_glue::<rune::runtime::paint::Node>"),
        ]
        report = summarize(symbols, {"apply": "commit"})
        self.assertEqual(report["subsystems"], {
            "commit": 76, "paint": 30, "unresolved method": 24, "other or type reference": 20,
        })
        self.assertEqual(report["msvc_cleanup_bytes"], 16)
        self.assertEqual(report["largest_core_methods"]["apply"], 76)
        self.assertEqual(sum(report["subsystems"].values()), 150)
