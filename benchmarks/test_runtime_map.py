"""Run with python -B -m unittest discover -s benchmarks -p test_runtime_map.py."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from runtime_map import core_methods, linked_runtime, summarize
from sizes import code_spans, object_crate


class RuntimeMapTests(unittest.TestCase):
    def test_objects_before_and_after_thin_lto(self):
        self.assertEqual(object_crate("librune-123.bc:rune.rcgu.o"), "rune")
        self.assertEqual(object_crate("app.rune-3556a63bab074dc9.rune.cgu.01.rcgu.o"), "rune")
        self.assertEqual(object_crate("minimal.rune_el-aabbccdd01234567.rune_el.rcgu.o"), "rune_el")
        self.assertEqual(object_crate("app.rcgu.o"), "app")

    def test_link_mode_tracks_regions_in_a_single_object(self):
        with TemporaryDirectory() as folder:
            path = Path(folder) / "app.map"
            path.write_text(
                " 0001:0000 00000040H .text CODE\n"
                " 0001:0000 runtime_a.llvm.123 1000 f app.rcgu.o\n"
                " 0001:0000 alias 1000 f app.rcgu.o\n"
                " 0001:0020 runtime_other 1020 f app.rcgu.o\n"
                " 0001:0010 runtime_b 1010 f app.rcgu.o\n"
            )
            with self.assertRaises(ValueError):
                list(code_spans(path, 65))
            measurement = "<rune::runtime::commit::measurement::Measurement>"
            decoded = (f"{measurement}::splice_retained\n"
                       f"?dtor$1@?0?{measurement}::expand_retained_node@4HA\n"
                       "<other_rune::runtime::Measurement>::splice_retained\n")
            with patch("sizes.subprocess.check_output", return_value=decoded.encode()) as demangle:
                result = linked_runtime(path, 64, "rustfilt", {})
                demangle.assert_called_once_with(["rustfilt"], input=b"runtime_a\nruntime_b\nruntime_other\n")
            self.assertEqual(result["runtime_named_bytes"], 32)
            self.assertEqual(result["runtime_detail"]["retained_region_paths"],
                             {"splice_retained": 16, "expand_retained": 16})
            self.assertEqual(result["runtime_detail"]["msvc_cleanup_bytes"], 16)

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
