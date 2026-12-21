import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import Mock, patch

from birlinn_ui import Android, controls, explore, gesture, keyboard_top, view
import reading_list
import reading_scroll
from ui_desktop import Linux


XML = """<hierarchy>
  <node package="test" class="android.widget.ToggleButton" content-desc="All"
        checked="true" clickable="false" bounds="[10,80][70,120]"/>
  <node package="test" class="android.widget.EditText" content-desc="Search"
        text="June" focused="true" bounds="[10,20][320,70]"/>
  <node package="test" class="android.widget.ListView" bounds="[10,120][310,520]"/>
  <node package="test" text="Offscreen" bounds="[0,0][0,0]"/>
  <node package="test" text="Hidden" visible-to-user="false" bounds="[1,2][31,42]"/>
  <node package="other" text="Other" bounds="[1,2][31,42]"/>
</hierarchy>"""


class Tests(unittest.TestCase):
    def test_summary_and_touch(self):
        nodes = controls("noise" + XML + "status", "test")
        screen = view(nodes)
        self.assertEqual([n["name"] for n in screen], ["Search", "All", ""])
        self.assertTrue(screen[1]["checked"])
        self.assertNotIn("_rect", str(screen))
        self.assertEqual(gesture(nodes, {"action": "tap", "name": "All"}), "input tap 40 100")
        self.assertEqual(gesture(nodes, {"action": "swipe", "role": "ListView"}),
                         "input swipe 160 420 160 220 850")
        self.assertEqual(gesture(nodes, {"action": "type", "text": "Blue Hour"}),
                         "input text Blue%sHour")

    def test_no_ambiguous_or_hidden_inputs(self):
        nodes = controls(XML, "test")
        with self.assertRaises(ValueError):
            gesture(nodes * 2, {"action": "tap", "name": "All"})
        with self.assertRaises(ValueError):
            gesture(nodes, {"action": "tap", "name": "Hidden"})
        with self.assertRaises(ValueError):
            gesture(nodes, {"action": "type", "text": "?"})
        password = controls(XML.replace('text="June"', 'text="June" password="true"'), "test")
        self.assertNotIn("June", str(password))
        self.assertEqual(view(password)[0], {"role": "EditText", "name": "Search", "focused": True,
                                             "password": True})
        self.assertEqual(gesture(password, {"action": "type", "text": "me@example.com"}),
                         "input text me@example.com")

    def test_keyboard_top_from_dumpsys(self):
        # Trimmed from `dumpsys window InputMethod` on a Pixel 6a, keyboard shown, then hidden.
        shown = """WINDOW MANAGER WINDOWS (dumpsys window windows)
  Window #0 Window{1 u0 InputMethod}:
    mViewVisibility=0x0 mHaveFrame=true mObscured=false
    mTouchableInsets=3 mGivenInsetsPending=false
    touchable region=SkRegion((0,1501,1080,2400))
    isVisible=true
"""
        hidden = shown.replace("0x0", "0x8").replace("((0,1501,1080,2400))", "()").replace(
            "isVisible=true", "isVisible=false")
        self.assertEqual(keyboard_top(shown), 1501)
        self.assertIsNone(keyboard_top(hidden))
        other = "  Window #1 Window{2 u0 Other}:\n    isVisible=true\n"
        self.assertIsNone(keyboard_top(hidden + other))

    def test_keyboard_clips_and_hides_controls(self):
        nodes = view(controls(XML, "test", keyboard=100))
        self.assertEqual([n["name"] for n in nodes], ["Search", "All"])
        rects = {n["name"]: n["_rect"] for n in controls(XML, "test", keyboard=100)}
        self.assertEqual(rects["All"], (10, 80, 70, 100))
        self.assertEqual([n["name"] for n in view(controls(XML, "test", keyboard=60))], ["Search"])

    def test_focus_guard_and_no_screenshots(self):
        d = Android("test", "test/.Main")
        d.adb = Mock(side_effect=lambda *args: XML if args[0] == "exec-out" else "")
        d.act({"action": "tap", "name": "All"})
        commands = [c.args[-1] for c in d.adb.call_args_list]
        self.assertIn(d.guard + " && input tap 40 100", commands)
        self.assertNotIn("screencap", str(d.adb.call_args_list))
        d.adb = Mock(side_effect=RuntimeError("focus lost"))
        with self.assertRaises(RuntimeError):
            d.act({"action": "back"})
        d.adb.assert_called_once_with("shell", d.guard)

    def test_seed_failure_and_replay(self):
        nodes = controls(XML, "test")
        d = Mock(activity="test/.Main")
        d.observe.return_value = d.act.return_value = nodes

        def options(screen):
            return [{"action": "type", "text": word} for word in ("June", "Hour", "Island")]

        def check(before, action, screen):
            if action and action["text"] == "Island":
                raise AssertionError("example failure")

        with TemporaryDirectory() as tmp:
            traces = []
            for i in range(3):
                path = Path(tmp) / f"{i}.json"
                replay = [e["action"] for e in traces[0]["events"]] if i == 2 else None
                with self.assertRaisesRegex(AssertionError, "example failure"):
                    explore(d, options, check, seed=2 if i < 2 else 99, steps=20,
                            output=path, replay=replay)
                traces.append(json.loads(path.read_text()))
                self.assertEqual(traces[-1]["step"], len(traces[-1]["events"]))
                self.assertEqual(traces[-1]["status"], "failed")
                self.assertEqual(traces[-1]["events"], traces[0]["events"])
            with self.assertRaises(ValueError):
                explore(d, options, check, seed=0, steps=1, output=Path(tmp) / "invalid",
                        replay=[{"action": "back"}])

    @patch("birlinn_ui.time.sleep")
    def test_wait_observes_again_and_stop_ends_the_journey(self, sleep):
        loading = [dict(role="View", name="Loading", _rect=(0, 0, 10, 10))]
        ready = controls(XML, "test")
        d = Mock(activity="test/.Main")
        d.observe.side_effect = [loading, ready]
        d.act.return_value = ready

        def choices(screen):
            if screen[0]["name"] == "Loading":
                yield {"action": "wait"}
            elif screen[1]["checked"]:
                yield {"action": "stop"}

        with TemporaryDirectory() as tmp:
            trace = explore(d, choices, lambda *_: None, seed=1, steps=50,
                            output=Path(tmp) / "run.json")
        self.assertEqual(trace["status"], "passed")
        self.assertEqual([e["action"]["action"] for e in trace["events"]], ["wait", "stop"])
        d.act.assert_not_called()
        sleep.assert_called_once()

        # A replay waits for a slower load, and skips a wait the screen no longer needs.
        for loads in (0, 2):
            d.observe.side_effect = [loading] * (loads + 1) + [ready] * 3
            with TemporaryDirectory() as tmp:
                again = explore(d, choices, lambda *_: None, seed=1, steps=50,
                                output=Path(tmp) / "replay.json",
                                replay=[e["action"] for e in trace["events"]])
            self.assertEqual(again["status"], "passed")

    def test_reading_list_rejects_stale_results(self):
        screen = [dict(role="EditText", name="Search books", value="June")]
        screen.extend(dict(role="ToggleButton", name=n, checked=n == "All")
                      for n in reading_list.FILTERS)
        screen.append(dict(role="ToggleButton", name="3. A Quiet Island, Lina Park", checked=False))
        with self.assertRaisesRegex(AssertionError, "Stale search"):
            reading_list.check(screen, {"action": "type", "text": "June"}, screen)

    def test_scroll_checks_direction_missing_rows_content_and_reset(self):
        def viewport(ids, active="All"):
            result = [dict(role="EditText", name="Search books", value=""),
                      dict(role="Text", name="2500 read"), dict(role="ListView", name="")]
            result.extend(dict(role="ToggleButton", name=n, checked=n == active)
                          for n in reading_list.FILTERS)
            for i in ids:
                result.append(dict(role="ToggleButton", checked=i % 4 == 1,
                                   name=f"{i}. {reading_scroll.TITLES[(i-1) % 8]}"))
            return result

        start, later = viewport([1, 2, 3]), viewport([5, 6, 7])
        up = dict(action="swipe", role="ListView", direction="up")
        reading_scroll.check(None, None, start)
        reading_scroll.check(start, up, later)
        reading_scroll.check(later, dict(up, direction="down"), start)
        with self.assertRaisesRegex(AssertionError, "wrong direction"):
            reading_scroll.check(later, up, start)
        with self.assertRaisesRegex(AssertionError, "Missing row"):
            reading_scroll.check(start, up, viewport([5, 7, 8]))
        with self.assertRaisesRegex(AssertionError, "reset"):
            reading_scroll.check(later, reading_list.tap("Finished"), viewport([5, 9, 13], "Finished"))
        later[-1]["name"] = "7. Yesterday's row"
        with self.assertRaisesRegex(AssertionError, "wrong title"):
            reading_scroll.check(start, up, later)

    def test_short_filtered_search_and_wrong_book(self):
        def screen(ids, count):
            controls = [dict(role="EditText", name="Search books", value="q"),
                        dict(role="Text", name=f"{count} read"), dict(role="ListView", name="")]
            controls.extend(dict(role="ToggleButton", name=n, checked=n == "Finished")
                            for n in reading_list.FILTERS)
            controls.extend(dict(role="ToggleButton", name=f"{i}. A Quiet Island, Lina Park",
                                 checked=True) for i in ids)
            return controls

        before = screen([11, 67, 75, 83], 2504)
        actions = list(reading_list.choices(before))
        self.assertFalse(any(a["action"] == "swipe" for a in actions))
        toggle = reading_list.tap("67. A Quiet Island, Lina Park")
        self.assertIn(toggle, actions)
        reading_list.check(before, toggle, screen([11, 75, 83], 2503))
        with self.assertRaisesRegex(AssertionError, "leave the filtered list"):
            reading_list.check(before, toggle, screen([11, 67, 83], 2503))

    @patch("ui_desktop.time.sleep")
    def test_removed_row_waits_for_stable_hit_rectangles(self, sleep):
        driver = Linux.__new__(Linux)
        target = dict(role="ToggleButton", name="67")

        def row(y):
            return [dict(role="ToggleButton", name="75", _rect=(0, y, 300, y+80))]

        driver.observe = Mock(side_effect=[row(350), row(284), row(270), row(270)])
        self.assertEqual(driver.after_action({"action": "tap"}, target), row(270))
        self.assertEqual(driver.observe.call_count, 4)
        driver.observe = Mock(side_effect=[row(y) for y in range(10)])
        with self.assertRaisesRegex(RuntimeError, "kept moving"):
            driver.after_action({"action": "tap"}, target)
