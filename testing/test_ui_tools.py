import json
from pathlib import Path
import random
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import Mock, patch

from birlinn_ui import PropertyFailure, exercise, write_snapshot
import ui_cli
from ui_tools import changes, reduce_failure, revision, update_screen


def args(*words):
    with patch.object(sys, "argv", ["ui", *words]):
        return ui_cli.options(dict(activity="example/.Main", device="test"))


class Screens(unittest.TestCase):
    def test_failed_snapshot_keeps_previous_trace(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "trace.json"
            write_snapshot(path, '{"step":1}')
            with patch("birlinn_ui.os.replace", side_effect=PermissionError("locked")):
                with self.assertRaises(PermissionError):
                    write_snapshot(path, '{"step":2}')
            self.assertEqual(json.loads(path.read_text()), {"step": 1})
            self.assertEqual(list(path.parent.iterdir()), [path])

    def test_splices_rebuild_reordered_and_duplicate_controls(self):
        rng = random.Random(121)
        for _ in range(250):
            old, new = [[{"name": str(rng.randrange(5))} for _ in range(rng.randrange(25))]
                        for _ in range(2)]
            rebuilt = old.copy()
            for op in changes(old, new):
                start = op["index"]
                rebuilt[start:start + op["remove"]] = op["insert"]
            self.assertEqual(rebuilt, new)

    def test_cache_compacts_changes_and_checks_target_and_integrity(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "sub" / "state.json"
            target = ["device", "app"]
            old = [dict(name=str(i), role="Button") for i in range(20)]
            initial = update_screen(path, target, old)
            self.assertEqual(initial["screen"], old)
            self.assertEqual(update_screen(path, target, old)["changes"], [])
            new = old[:-1]
            delta = update_screen(path, target, new)
            self.assertEqual(delta["changes"], [dict(index=19, remove=1, insert=[])])
            self.assertEqual(delta["base"], initial["revision"])
            self.assertEqual(delta["revision"], revision(new))
            with self.assertRaisesRegex(ValueError, "separate state"):
                update_screen(path, ["another", "app"], new)
            data = json.loads(path.read_text())
            data["screen"] = old
            path.write_text(json.dumps(data))
            with self.assertRaisesRegex(ValueError, "Invalid screen"):
                update_screen(path, target, old)

    def test_stale_observation_never_sends_input(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "state"
            driver = Mock(activity="example/.Main")
            driver.observe.return_value = [{"name": "Select", "role": "Button"}]
            ui_cli.interact(driver, args("observe", "--state", str(path)))
            driver.observe.return_value = [{"name": "Cancel", "role": "Button"}]
            with self.assertRaisesRegex(ValueError, "Observe again"):
                ui_cli.interact(driver, args("tap", "Cancel", "--state", str(path)))
            driver.act.assert_not_called()

    def test_option_mistakes(self):
        for words in (["tap"], ["swipe", "--output", "foo"], ["explore", "--state", "foo"],
                      ["observe", "--pid", "12"], ["tap", "x", "--rolee", "Button"],
                      ["explore", "--steps", "0"], ["replay"]):
            with self.subTest(words=words), self.assertRaises(ValueError):
                args(*words)


def tap(name):
    return {"action": "tap", "name": name}


class Example:
    activity = "example/.Main"

    def launch(self):
        self.value = ""

    def observe(self):
        return [{"role": "Text", "name": self.value}]

    def act(self, action, nodes):
        self.value += action["name"]
        return self.observe()


def choices(screen):
    yield from map(tap, "ax")
    if "a" in screen[0]["name"]:
        yield tap("b")


def check(before, action, screen):
    if screen[0]["name"].endswith("ab"):
        raise AssertionError("rule")
    if screen[0]["name"].endswith("axb"):
        raise AssertionError("rule")


def failure(sequence, rule=check):
    trace = {}
    with unittest.TestCase().assertRaises(PropertyFailure):
        exercise(Example(), choices, rule, seed=10, steps=0,
                 replay=list(map(tap, sequence)), journal=trace.update)
    return trace


class Reductions(unittest.TestCase):
    def test_trace_may_select_only_a_bundled_preset(self):
        with TemporaryDirectory() as tmp, patch.object(ui_cli, "spec") as load:
            path = Path(tmp) / "in.json"
            trace = dict(activity=Example.activity, seed=12, events=[], preset="other.py")
            path.write_text(json.dumps(trace))
            with self.assertRaisesRegex(ValueError, "Unknown UI test preset"):
                ui_cli.journey(Example(), args("replay", str(path)))
            load.assert_not_called()
            path.write_text(json.dumps(dict(trace, preset="reading-scroll")))
            load.return_value = (choices, check)
            out = path.with_name("out.json")
            ui_cli.journey(Example(), args("replay", str(path), "--output", str(out)))
            load.assert_called_once_with("reading-scroll")
            self.assertEqual(json.loads(out.read_text())["preset"], "reading-scroll")

    def test_ignores_divergence_and_different_rule_with_same_message(self):
        original = failure("xxxaxb")
        reduced = reduce_failure(Example(), choices, check, original, 50)
        self.assertEqual([e["action"]["name"] for e in reduced["events"]], list("axb"))
        self.assertTrue(reduced["reduction"]["minimum_subsequence"])
        self.assertEqual(reduced["property"], original["property"])
        self.assertEqual(len(original["events"]), 6)

    def test_trial_budget_includes_confirmation(self):
        result = reduce_failure(Example(), choices, check, failure("xxab"), 1)
        self.assertEqual(result["reduction"], dict(original_steps=4, steps=4, trials=1,
                                                   minimum_subsequence=False))

    def test_initial_failure_can_reduce_to_zero_steps(self):
        def startup(*args):
            raise AssertionError("Already wrong")
        trace = failure("", startup)
        result = reduce_failure(Example(), choices, startup, trace, 1)
        self.assertEqual(result["events"], [])
        self.assertTrue(result["reduction"]["minimum_subsequence"])

    def test_unreproducible_or_infrastructure_failure_cannot_replace_original(self):
        original = failure("xab")
        with self.assertRaisesRegex(ValueError, "did not reproduce"):
            reduce_failure(Example(), choices, lambda *args: None, original, 3)
        with self.assertRaisesRegex(ValueError, "property failure"):
            reduce_failure(Example(), choices, check, dict(original, property=None), 3)
        driver = Example()
        driver.launch = Mock(side_effect=RuntimeError("app unavailable"))
        with self.assertRaisesRegex(RuntimeError, "app unavailable"):
            reduce_failure(driver, choices, check, original, 3)

    def test_automatic_minimization_preserves_trace_and_replay(self):
        with TemporaryDirectory() as tmp, patch.object(ui_cli, "spec", return_value=(choices, check)):
            path = Path(tmp) / "original.json"
            run = args("explore", "--output", str(path), "--seed", "3", "--steps", "40")
            result = ui_cli.journey(Example(), run)
            self.assertEqual(result["status"], "failed")
            small = Path(result["reduction"]["trace"])
            self.assertNotEqual(path, small)
            self.assertTrue(small.is_file())
            self.assertEqual(json.loads(path.read_text())["step"], result["step"])
            replay = args("replay", str(small), "--output", str(path.with_name("replay.json")))
            self.assertEqual(ui_cli.journey(Example(), replay)["error"], "rule")
            with self.assertRaises(FileExistsError):
                ui_cli.journey(Example(), run)


if __name__ == "__main__":
    unittest.main()
