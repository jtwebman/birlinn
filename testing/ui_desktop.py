"""Desktop drivers operate on the requested app process only."""
import base64
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from threading import Timer
import time

from birlinn_ui import gesture


class Desktop:
    def __init__(self, args):
        self.pid, self.child = args.pid, None
        self.exe = args.exe.resolve(strict=True) if args.exe else None
        if self.pid is not None and self.pid <= 0:
            raise ValueError("Expected a positive process ID")
        self.activity = f"{args.platform}:{self.exe or self.pid}"

    def close(self):
        if self.child and self.child.poll() is None:
            self.child.terminate()
            try:
                self.child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.child.kill()
                self.child.wait()
        self.child = None

    def launch(self):
        self.close()
        self.errors = tempfile.TemporaryFile()
        self.child = subprocess.Popen([str(self.exe)], cwd=self.exe.parent,
                                      stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                      stderr=self.errors)
        self.pid = self.child.pid

    def observe(self):
        deadline = time.monotonic() + 12
        while True:
            if self.child and self.child.poll() is not None:
                self.errors.seek(0)
                said = self.errors.read()[-2000:].decode("utf-8", "replace").strip()
                raise RuntimeError(f"Test app exited with {self.child.returncode}: {said}")
            nodes = self.read()
            if nodes:
                return sorted(nodes, key=lambda n: (n["_rect"][1], n["_rect"][0]))
            if time.monotonic() >= deadline:
                raise RuntimeError("No accessible controls in the requested process")
            time.sleep(.15)

    def act(self, action, nodes=None):
        if action["action"] == "back":
            raise ValueError("System Back is Android only")
        nodes = nodes if nodes is not None else self.observe()
        gesture(nodes, action)  # Apply the same selector and input validation as Android.
        if action["action"] in ("type", "backspace"):
            node = next(n for n in nodes if n["role"] == "EditText" and n.get("focused")
                        and not n.get("disabled"))
        else:
            node = next(n for n in nodes if all(n[k] == action[k] for k in ("role", "name") if k in action))
        self.perform(action, node)
        time.sleep(.55 if action["action"] == "swipe" else .12)
        return self.after_action(action, node)

    def after_action(self, action, target):
        return self.observe()


class Windows(Desktop):
    bridge = None

    def start_bridge(self):
        source = globals().get("WINDOWS_SCRIPT")
        if not source:
            source = Path(__file__).with_name("ui_windows.ps1").read_text(encoding="utf8")
        command = base64.b64encode(source.encode("utf-16le")).decode()
        return subprocess.Popen(
            ["powershell.exe", "-NoProfile", "-NonInteractive", "-OutputFormat", "Text",
             "-EncodedCommand", command],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf8",
            creationflags=subprocess.CREATE_NO_WINDOW)

    def request(self, **kwargs):
        if self.bridge is None:
            self.bridge = self.start_bridge()
        p = self.bridge
        # Reuse one UI Automation client per journey. Never retry a timed-out action.
        deadline = Timer(20, p.kill)
        deadline.start()
        try:
            p.stdin.write(json.dumps(dict(pid=self.pid, **kwargs)) + "\n")
            p.stdin.flush()
            line = p.stdout.readline()
        finally:
            deadline.cancel()
        if not line:
            raise RuntimeError("Windows UI Automation stopped responding")
        result = json.loads(line)
        if "error" in result:
            raise RuntimeError(result["error"])
        return result

    def close(self):
        if self.bridge is not None:
            p, self.bridge = self.bridge, None
            try:
                p.communicate(timeout=2)
            except subprocess.TimeoutExpired:
                p.kill()
                p.communicate()
        super().close()

    def read(self):
        return self.request()

    def perform(self, action, node):
        self.request(action=action, target=dict(role=node["role"], name=node["name"]))


class Linux(Desktop):
    """AT-SPI observations with X11 input on an isolated test display."""

    def __init__(self, args):
        super().__init__(args)
        import pyatspi
        self.spi = pyatspi
        self.root = pyatspi.Registry.getDesktop(0)

    def after_action(self, action, target):
        nodes = self.observe()
        if action["action"] != "tap" or any(
                (n["role"], n["name"]) == (target["role"], target["name"]) for n in nodes):
            return nodes
        # After a row disappears, AT-SPI can report its siblings' old bounds
        # until the exit animation completes. A click there hits the next row.
        # Require two matching observations including the private hit rectangles.
        time.sleep(.35)
        previous = self.observe()
        for _ in range(8):
            time.sleep(.08)
            current = self.observe()
            if current == previous:
                return current
            previous = current
        raise RuntimeError("Controls kept moving after the tap")

    def read(self):
        from gi.repository import GLib
        # Replacing a virtualized row can invalidate its AT-SPI object between
        # enumeration and reading its bounds. Discard the partial observation.
        for attempt in range(4):
            try:
                return self.snapshot()
            except GLib.Error as error:
                if attempt == 3 or "atspi_error" not in str(error):
                    raise
                time.sleep(.08)

    def snapshot(self):
        from gi.repository import GLib
        context = GLib.MainContext.default()
        while context.pending():
            context.iteration(False)
        spi = self.spi
        nodes = []
        roles = {"toggle button": "ToggleButton", "check box": "CheckBox", "entry": "EditText",
                 "push button": "Button", "scroll pane": "ListView", "status bar": "StatusBar"}

        def walk(node, clip=None):
            # Clearing only the application leaves the previous filter's child
            # IDs on the list itself, even after AT-SPI has drained its events.
            node.clear_cache()
            role = node.getRoleName()
            if role == "password text":
                return
            state = node.getState()
            if not state.contains(spi.STATE_SHOWING):
                return
            interfaces = node.get_interfaces()
            if "Component" not in interfaces:
                for child in node:
                    if child is not None:
                        walk(child, clip)
                return
            x, y, w, h = node.queryComponent().getExtents(spi.DESKTOP_COORDS)
            rect = (x, y, x + w, y + h)
            if clip:
                rect = (max(x, clip[0]), max(y, clip[1]), min(x+w, clip[2]), min(y+h, clip[3]))
            if rect[0] >= rect[2] or rect[1] >= rect[3]:
                return
            kind = roles.get(role, role.title())
            # Rune presents its scroll viewport as a panel containing scrollable rows.
            if role == "panel" and not node.name and node.childCount:
                kind = "ListView"
            if role not in ("frame", "window") and (node.name or kind in ("ListView", "EditText")):
                item = dict(name=node.name or "", role=kind, _rect=rect)
                if kind in ("ToggleButton", "CheckBox"):
                    item["checked"] = state.contains(spi.STATE_PRESSED) or state.contains(spi.STATE_CHECKED)
                if kind == "EditText":
                    item["value"] = node.queryText().getText(0, -1)
                if state.contains(spi.STATE_FOCUSED):
                    item["focused"] = True
                if not state.contains(spi.STATE_ENABLED):
                    item["disabled"] = True
                nodes.append(item)
            for child in node:
                if child is not None:
                    walk(child, rect)

        for app in self.root:
            if app and app.get_process_id() == self.pid:
                app.clear_cache()
                for window in app:
                    if window:
                        walk(window)
        return nodes

    def perform(self, action, node):
        def xdo(*args):
            return subprocess.check_output(["xdotool", *args], text=True, timeout=5).strip()

        def check_focus():
            if xdo("getwindowfocus", "getwindowpid") != str(self.pid):
                raise RuntimeError("Test app lost X11 focus")

        check_focus()
        kind = action["action"]
        if kind == "type":
            xdo("type", "--delay", "40", "--", action["text"])
        elif kind == "backspace":
            xdo("key", "BackSpace")
        else:
            l, t, r, b = node["_rect"]
            xdo("mousemove", str((l + r) // 2), str((t + b) // 2))
            check_focus()
            pointer = dict(v.split("=", 1) for v in xdo("getmouselocation", "--shell").splitlines())
            if xdo("getwindowpid", pointer["WINDOW"]) != str(self.pid):
                raise RuntimeError("Another window covers the target")
            if kind == "tap":
                xdo("click", "1")
            else:
                xdo("click", "--repeat", "4", "--delay", "65",
                    "4" if action.get("direction") == "down" else "5")


def desktop(args):
    if args.platform != sys.platform.replace("win32", "windows"):
        raise ValueError(f"Run this on a {args.platform} host")
    journey = args.command in ("explore", "replay", "shrink")
    if journey != (args.exe is not None) or journey == (args.pid is not None):
        raise ValueError("Use --exe for journeys or --pid for an already running app")
    if args.platform == "windows":
        return Windows(args)
    return Linux(args)
