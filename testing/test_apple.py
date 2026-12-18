"""Exercise the experimental adapter against simulated responses, without a Mac."""
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import plistlib
from tempfile import TemporaryDirectory
from threading import Thread
from types import SimpleNamespace
import unittest

from birlinn_ui import view
import apple_smoke
from ui_apple import Apple, ELEMENT, controls


XML = """<AppiumAUT>
<XCUIElementTypeApplication>
  <XCUIElementTypeSecureTextField label="Private" value="secret" x="1" y="1" width="80" height="40">
    <XCUIElementTypeStaticText value="secret" width="80" height="40"/>
  </XCUIElementTypeSecureTextField>
  <XCUIElementTypeKeyboard>
    <XCUIElementTypeButton label="Hidden key" width="10" height="10"/>
  </XCUIElementTypeKeyboard>
  <XCUIElementTypeButton label="Add one" enabled="true" x="10" y="80" width="80" height="40"/>
  <XCUIElementTypeButton label="Jane's Book" value="off" x="10" y="140" width="80" height="40"/>
  <XCUIElementTypeStaticText value="Count · 0" x="0" y="0" width="80" height="40"/>
  <XCUIElementTypeTextField label="Search" value="" focused="true" x="0" y="200" width="80" height="40"/>
  <XCUIElementTypeScrollView x="0" y="260" width="300" height="600"/>
</XCUIElementTypeApplication>
</AppiumAUT>"""


class Adapter(unittest.TestCase):
    def setUp(self):
        self.platform = "ios"
        self.app = "dev.birlinn.counter.dev"
        self.state = 4
        self.active = self.app
        self.focus = "one"
        self.matches = 1
        self.calls = []
        self.count = 0

        class Handler(BaseHTTPRequestHandler):
            def log_message(handler, *args):
                pass

            def do_GET(handler):
                path = handler.path.removeprefix("/session/unit-test/")
                length = int(handler.headers.get("Content-Length", 0))
                body = json.loads(handler.rfile.read(length)) if length else {}
                self.calls.append((path, body))
                if path == "/session" and handler.command == "POST":
                    self.platform = body["capabilities"]["alwaysMatch"]["platformName"]
                    result = {"sessionId": "unit-test"}
                elif path == "appium/capabilities":
                    result = {"platformName": self.platform, "appium:bundleId": self.app,
                              "appium:automationName": "XCUITest" if self.platform.lower() == "ios" else "Mac2"}
                elif path == "execute/sync":
                    op = body["script"].split(": ")[1]
                    if op == "launchApp":
                        self.count = 0
                    result = {"queryAppState": self.state, "activeAppInfo": {"bundleId": self.active}}.get(op)
                elif path == "element/one/click":
                    self.count += 1
                    result = None
                else:
                    result = {"source": XML.replace("Count · 0", f"Count · {self.count}"),
                              "appium/context": "NATIVE_APP",
                              "elements": [{ELEMENT: "one"}] * self.matches,
                              "element/active": {ELEMENT: self.focus},
                              "element/one/attribute/focused": "true",
                              "element/one/enabled": True, "element/one/displayed": True}.get(path)
                handler.send_response(200)
                handler.end_headers()
                handler.wfile.write(json.dumps({"value": result}).encode())

            do_POST = do_GET
            do_DELETE = do_GET

        server = HTTPServer(("127.0.0.1", 0), Handler)
        worker = Thread(target=server.serve_forever, args=(.02,), daemon=True)
        worker.start()
        self.addCleanup(server.server_close)
        self.addCleanup(worker.join)
        self.addCleanup(server.shutdown)
        self.args = SimpleNamespace(platform="ios", pid=None, exe=None, bundle=self.app,
                                    session="unit-test", appium_port=server.server_port)

    def test_observation_and_input(self):
        driver = Apple(self.args)
        nodes = driver.observe()
        screen = view(nodes)
        self.assertEqual(screen[0]["name"], "Count · 0")
        self.assertFalse(screen[2]["checked"])
        for private in ("secret", "Private", "Hidden key", "_selector", "_rect"):
            self.assertNotIn(private, str(screen))
        driver.perform(dict(action="tap"), nodes[2])
        self.assertIn(("element/one/click", {}), self.calls)
        self.assertTrue(any("concat(" in b["value"] for p, b in self.calls if p == "elements"))
        driver.perform(dict(action="type", text="June"), nodes[3])
        self.assertIn(("element/one/value", {"text": "June"}), self.calls)
        driver.perform(dict(action="swipe"), nodes[4])
        drag = next(b for p, b in self.calls if p == "actions")["actions"][0]["actions"]
        self.assertEqual([(a.get("x"), a.get("y")) for a in drag if a["type"] == "pointerMove"],
                         [(150, 710), (150, 410)])  # A slow drag up, as on Android
        driver.act(dict(action="back"))
        self.assertIn(("execute/sync", {"script": "mobile: hideKeyboard", "args": [{}]}), self.calls)

    def test_wrong_session_or_changed_target(self):
        self.args.bundle = "different.app"
        with self.assertRaisesRegex(ValueError, "session does not match"):
            Apple(self.args)
        self.args.bundle = self.app
        driver = Apple(self.args)
        nodes = driver.observe()
        self.focus = "other"
        with self.assertRaisesRegex(RuntimeError, "lost focus"):
            driver.perform(dict(action="backspace"), nodes[3])
        self.matches = 2
        with self.assertRaisesRegex(RuntimeError, "ambiguous"):
            driver.perform(dict(action="tap"), nodes[1])
        self.active = "different.app"
        with self.assertRaisesRegex(RuntimeError, "foreground"):
            driver.perform(dict(action="tap"), nodes[1])
        self.assertFalse(any(p.endswith(("/click", "/value")) for p, _ in self.calls))

    def test_mac_launch_and_foreground(self):
        self.platform, self.args.platform = "Mac", "macos"
        driver = Apple(self.args)
        driver.launch()
        self.assertEqual([b["script"] for p, b in self.calls if p == "execute/sync"],
                         ["macos: queryAppState", "macos: terminateApp", "macos: launchApp"])
        editor = next(n for n in driver.read() if n["role"] == "EditText")
        self.assertTrue(editor["focused"])
        self.assertIn(("element/one/attribute/focused", {}), self.calls)
        driver.perform(dict(action="backspace"), editor)
        self.assertIn(("execute/sync", {"script": "macos: keys",
                                        "args": [{"elementId": "one", "keys": ["\x7f"]}]}), self.calls)
        self.calls.clear()
        self.state = 3
        with self.assertRaisesRegex(RuntimeError, "foreground"):
            driver.read()
        self.assertFalse(any(p == "source" for p, _ in self.calls))

    def test_mac_status_group_reads_as_text(self):
        xml = """<XCUIElementTypeGroup title="" width="80" height="80">
  <XCUIElementTypeGroup title="2500 read" x="0" y="0" width="80" height="20"/>
  <XCUIElementTypeGroup title="" x="0" y="20" width="80" height="20"/>
</XCUIElementTypeGroup>"""
        self.assertEqual([(n["role"], n["name"]) for n in controls(xml)], [("Text", "2500 read")])
        ios = """<XCUIElementTypeOther x="0" y="0" width="400" height="800">
  <XCUIElementTypeButton label="All" x="0" y="0" width="100" height="40"/>
  <XCUIElementTypeButton label="1. Book" x="0" y="300" width="400" height="80"/>
  <XCUIElementTypeButton label="9. Book" x="0" y="0" width="0" height="0"/>
</XCUIElementTypeOther>"""
        host, _, row = controls(ios)
        self.assertEqual((host["role"], host["_selector"], host["_rect"], row["name"]),
                         ("ListView", '//XCUIElementTypeOther[*[@width="0"]]', (0, 300, 400, 380), "1. Book"))

    def test_mac_driver_with_unrelated_platform_is_rejected(self):
        self.platform, self.args.platform = "other", "macos"
        with self.assertRaisesRegex(ValueError, "session does not match"):
            Apple(self.args)

    def test_smoke_uses_only_available_iphone_simulators(self):
        phone = dict(name="iPhone", udid="phone", state="Shutdown")
        devices = {"com.apple.iOS-18": [phone, dict(phone, udid="booted", state="Booted"),
                                       dict(phone, udid="absent", isAvailable=False)],
                   "com.apple.tvOS-18": [dict(phone, udid="tv")]}
        self.assertEqual(apple_smoke.simulator(devices, None), "booted")
        self.assertEqual(apple_smoke.simulator(devices, "phone"), "phone")
        for bad in ("absent", "tv", "physical"):
            with self.assertRaises(ValueError):
                apple_smoke.simulator(devices, bad)

    def test_bundle_and_session_teardown_on_failure(self):
        with TemporaryDirectory() as tmp:
            binary = Path(tmp) / "counter"
            binary.write_bytes(b"fixture")
            app = apple_smoke.mac_bundle(binary, self.app, Path(tmp))
            info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
            self.assertEqual(info["CFBundleIdentifier"], self.app)
            self.assertEqual((app / "Contents/MacOS" / info["CFBundleExecutable"]).read_bytes(),
                             b"fixture")
        with self.assertRaisesRegex(RuntimeError, "example"):
            with apple_smoke.session(self.args.appium_port, "macos", self.app, None):
                raise RuntimeError("example")
        self.assertEqual(self.calls[-1][0], "/session/unit-test")

    @unittest.skipUnless(os.environ.get("BIRLINN_TEST_CLI"), "set BIRLINN_TEST_CLI to test the CLI")
    def test_both_apple_targets_use_embedded_cli_and_replay(self):
        cli = Path(os.environ["BIRLINN_TEST_CLI"]).resolve(strict=True)
        for platform in ("macos", "ios"):
            with self.subTest(platform=platform), TemporaryDirectory() as tmp:
                self.calls.clear()
                project = apple_smoke.ROOT / "cli/template"
                apple_smoke.exercise(cli, project, Path(tmp), platform, self.app, "sim",
                                     self.args.appium_port, False)
                caps = self.calls[0][1]["capabilities"]["alwaysMatch"]
                self.assertEqual(caps["platformName"], "Mac" if platform == "macos" else "iOS")
                self.assertEqual("appium:udid" in caps, platform == "ios")
                self.assertEqual(self.calls[-1][0], "/session/unit-test")
                self.assertEqual(self.count, 3)
                self.assertEqual(sum(p.endswith("/click") for p, _ in self.calls), 6)
                for file in ("counter.json", "counter-replay.json"):
                    self.assertEqual(json.loads((Path(tmp) / file).read_text(encoding="utf8"))["status"],
                                     "passed")
