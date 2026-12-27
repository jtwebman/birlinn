"""Drive a foreground Android test app using its accessible controls. Python 3.10+, adb."""
import argparse
import json
import os
from pathlib import Path
import random
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
from xml.etree import ElementTree as ET


def controls(xml, package, keyboard=None):
    """Return visible controls in reading order. Keep touch geometry local to the driver.
    Controls under the soft keyboard's top edge are clipped to the part above it."""
    start, end = xml.find("<hierarchy"), xml.find("</hierarchy>")
    if start < 0 or end < start:
        return []
    result = []
    for node in ET.fromstring(xml[start:end + len("</hierarchy>")]).iter("node"):
        if node.get("package") != package or node.get("visible-to-user") == "false":
            continue
        rect = tuple(map(int, re.findall(r"-?\d+", node.get("bounds", ""))))
        if len(rect) == 4 and keyboard is not None and rect[3] > keyboard:
            rect = (*rect[:3], keyboard)
        if len(rect) != 4 or rect[0] >= rect[2] or rect[1] >= rect[3]:
            continue
        role = node.get("class", "").rsplit(".", 1)[-1]
        private = node.get("password") == "true"
        text = "" if private else node.get("text", "")
        name = node.get("content-desc") or text
        if not name and role not in ("EditText", "ListView") and node.get("scrollable") != "true":
            continue
        item = dict(role=role, name=name, _rect=rect)
        if role == "EditText" and not private:
            item["value"] = text
        if node.get("checkable") == "true" or role in ("ToggleButton", "CheckBox", "Switch"):
            item["checked"] = node.get("checked") == "true"
        for key in ("focused", "scrollable", "selected"):
            if node.get(key) == "true":
                item[key] = True
        if private:
            item["password"] = True
        if node.get("enabled") == "false":
            item["disabled"] = True
        result.append(item)
    return sorted(result, key=lambda n: (n["_rect"][1], n["_rect"][0]))


def view(nodes):
    return [{k: v for k, v in n.items() if not k.startswith("_")} for n in nodes]


def gesture(nodes, action):
    """Validate one semantic action and resolve its target against this observation."""
    kind = action["action"]
    if kind == "back":
        return "input keyevent KEYCODE_BACK"
    if kind in ("type", "backspace"):
        editors = [n for n in nodes if n["role"] == "EditText" and n.get("focused")
                   and not n.get("disabled")]
        if len(editors) != 1:
            raise ValueError("Expected one focused text field")
        if kind == "backspace":
            return "input keyevent KEYCODE_DEL"
        text = action["text"]
        if not re.fullmatch(r"[a-zA-Z0-9 @._]{1,80}", text):
            raise ValueError("Use 1 to 80 ASCII letters, digits, spaces, @, . or _")
        return "input text " + text.replace(" ", "%s")
    if kind not in ("tap", "swipe") or not (action.get("name") or action.get("role")):
        raise ValueError("Specify tap or swipe with a control name or role")
    matches = [n for n in nodes if all(n[k] == action[k] for k in ("name", "role") if k in action)]
    if len(matches) != 1 or matches[0].get("disabled"):
        raise ValueError(f"Expected one enabled control, found {len(matches)} matches")
    left, top, right, bottom = matches[0]["_rect"]
    x, y = (left + right) // 2, (top + bottom) // 2
    if kind == "tap":
        return f"input tap {x} {y}"
    distance = (bottom - top) // 4
    direction = action.get("direction", "up")
    if direction not in ("up", "down") or not distance:
        raise ValueError("Expected up or down on a scrollable area")
    offset = distance if direction == "up" else -distance
    return f"input swipe {x} {y + offset} {x} {y - offset} 850"


def keyboard_top(dump):
    """Top of the shown input method window's touchable region in `dumpsys window InputMethod`."""
    for window in dump.split("Window #")[1:]:
        region = re.search(r"touchable region=SkRegion\(\(-?\d+,(-?\d+),", window)
        if "isVisible=true" in window and region:
            return int(region.group(1))
    return None


# Through a file: up to Android 9, uiautomator writes nothing to /dev/stdout.
DUMP = ("f=/data/local/tmp/birlinn-ui.xml; rm -f $f; uiautomator dump $f >/dev/null 2>&1; "
        "cat $f && rm -f $f")


class Android:
    def __init__(self, device, activity):
        if not re.fullmatch(r"[A-Za-z0-9_.]+/[A-Za-z0-9_.$]+", activity):
            raise ValueError("Use an explicit package/activity")
        self.activity = activity
        self.package = activity.split("/")[0]
        expanded = activity.replace("/.", "/" + self.package + ".")
        names = sorted({activity, expanded})
        self.guard = "dumpsys window | grep mCurrentFocus | grep -qF " + " ".join(
            "-e " + shlex.quote(" " + name + "}") for name in names)
        sdk = os.environ.get("ANDROID_HOME") or os.environ.get("ANDROID_SDK_ROOT")
        exe = "adb.exe" if os.name == "nt" else "adb"
        adb = shutil.which(exe) or (str(Path(sdk) / "platform-tools" / exe) if sdk else exe)
        self.argv = [adb, "-s", device]

    def adb(self, *args):
        for attempt in range(6):
            p = subprocess.run([*self.argv, *args], timeout=30, capture_output=True,
                               text=True, encoding="utf8", errors="replace")
            if p.returncode == 0:
                return p.stdout
            # Retry only when the local client couldn't connect to adb. A
            # transport failure after dispatch might already have sent a tap.
            if "cannot connect to daemon" not in p.stderr or attempt == 5:
                raise RuntimeError(p.stderr.strip() or "Check that the test activity has focus")
            time.sleep(.25 * 2**attempt)

    def launch(self):
        self.adb("shell", "am start -W -S -n " + shlex.quote(self.activity))

    def keyboard(self):
        """Top edge of the soft keyboard when it is up. The app's own tree can't see it."""
        return keyboard_top(self.adb("shell", "dumpsys window InputMethod"))

    def observe(self):
        for _ in range(3):
            self.adb("shell", self.guard)
            keyboard = self.keyboard()
            nodes = controls(self.adb("exec-out", DUMP), self.package, keyboard)
            if nodes:
                self.adb("shell", self.guard)
                return nodes
        raise RuntimeError("No accessible controls for this app")

    def act(self, action, nodes=None):
        # Interactive requests always resolve names again. An uninterrupted run
        # can reuse the hierarchy it just checked, saving a dump per step.
        command = gesture(self.observe() if nodes is None else nodes, action)
        self.adb("shell", self.guard + " && " + command)
        return self.observe()


# Journey-only actions. A spec offers wait while the app loads and stop once its journey is done.
WAIT = {"action": "wait"}
STOP = {"action": "stop"}
WAIT_SECONDS = .5
MAX_WAITS = 40


def perform(driver, action, nodes=None):
    """Run one action, including wait and stop, and return the new observation."""
    if action == WAIT:
        time.sleep(WAIT_SECONDS)
        return driver.observe()
    if action == STOP:
        return driver.observe() if nodes is None else nodes
    return driver.act(action, nodes)


class PropertyFailure(AssertionError):
    """Only a failed user property can be reduced. Driver errors stay distinct."""


class Diverged(ValueError):
    """A replay action is no longer offered by the current screen."""


def exercise(driver, choices, check, *, seed, steps, replay=None, journal=None, preset=None):
    """Start fresh and check the initial screen and every transition. Save failing prefixes."""
    rng = random.Random(seed)
    report = {"activity": driver.activity, "seed": seed, "events": [], "status": "running"}
    if preset:
        report["preset"] = preset

    def save():
        if journal:
            journal(report)

    def verify(before, action, screen):
        try:
            check(before, action, screen)
        except AssertionError as error:
            # Match the assertion site as well as its text. Two rules may share a message.
            frame = error.__traceback__.tb_next
            rule = []
            while frame:
                rule.append([frame.tb_frame.f_code.co_name, frame.tb_lineno])
                frame = frame.tb_next
            report["property"] = rule
            raise PropertyFailure(str(error) or "Property failed") from error

    save()
    try:
        driver.launch()
        nodes = driver.observe()
        screen = view(nodes)
        report["initial"] = screen
        verify(None, None, screen)
        waits = 0
        for i in range(steps if replay is None else len(replay)):
            if replay is None:
                options = list(choices(screen))
                if not options:
                    raise AssertionError("No allowed actions on this screen")
                action = rng.choice(options)
            else:
                action = replay[i]
                # Loading takes its own time on each run: a recorded wait always runs,
                # and a recorded action may wait for the screen that offers it.
                for tries in range(MAX_WAITS + 1):
                    offered = list(choices(screen))
                    if action == WAIT or action in offered or WAIT not in offered or tries == MAX_WAITS:
                        break
                    nodes = perform(driver, WAIT)
                    screen = view(nodes)
                if action != WAIT and action not in offered:
                    raise Diverged(f"Replay diverged before step {i + 1}")
            waits = waits + 1 if action == WAIT else 0
            if waits > MAX_WAITS:
                raise AssertionError("Screen still loading")
            event = {"action": action}
            report["events"].append(event)
            save()
            before = screen
            nodes = perform(driver, action, nodes)
            screen = view(nodes)
            event["screen"] = screen
            if action == STOP:
                break
            verify(before, action, screen)
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", failure=str(error), step=len(report["events"]))
        raise
    finally:
        save()
    return report


def write_snapshot(path, data):
    """Keep the previous complete JSON available until the next snapshot is ready."""
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = tempfile.NamedTemporaryFile(dir=path.parent, delete=False, mode="w", encoding="utf8")
    try:
        with tmp:
            tmp.write(data)
        os.replace(tmp.name, path)
    finally:
        Path(tmp.name).unlink(missing_ok=True)


def explore(driver, choices, check, *, seed, steps, output, replay=None, preset=None):
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("x", encoding="utf8"):
        pass

    def save(report):
        write_snapshot(output, json.dumps(report, ensure_ascii=False, indent=2) + "\n")

    return exercise(driver, choices, check, seed=seed, steps=steps, replay=replay, journal=save,
                    preset=preset)


def run_cli(choices, check):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--device", required=True)
    parser.add_argument("--activity", required=True)
    modes = parser.add_subparsers(dest="mode", required=True)
    modes.add_parser("observe")
    modes.add_parser("act").add_argument("json", help="One JSON action or - for stdin")
    if choices and check:
        run = modes.add_parser("explore")
        run.add_argument("--seed", type=int, default=1)
        run.add_argument("--steps", type=int, default=10)
        run.add_argument("--output", type=Path, required=True)
        replay = modes.add_parser("replay")
        replay.add_argument("trace", type=Path)
        replay.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    driver = Android(args.device, args.activity)
    if args.mode in ("observe", "act"):
        if args.mode == "observe":
            nodes = driver.observe()
        else:
            action = json.load(sys.stdin) if args.json == "-" else json.loads(args.json)
            nodes = perform(driver, action)
        screen = view(nodes)
        data = dict(screen=screen)
        if choices:
            data["actions"] = list(choices(screen))
        print(json.dumps(data))
        return
    actions = None
    if args.mode == "replay":
        trace = json.loads(args.trace.read_text(encoding="utf8"))
        if trace["activity"] != driver.activity or args.output.resolve() == args.trace.resolve():
            parser.error("Use the recorded activity and a separate output path")
        actions = [e["action"] for e in trace["events"]]
        args.seed, args.steps = trace["seed"], len(actions)
    if args.steps < 1:
        parser.error("Use at least one step")
    result = explore(driver, choices, check, seed=args.seed, steps=args.steps,
                     output=args.output, replay=actions)
    print(json.dumps(dict(status=result["status"], seed=args.seed, steps=args.steps,
                          trace=str(args.output))))


def main(choices=None, check=None):
    try:
        run_cli(choices, check)
    except (AssertionError, RuntimeError, ValueError, OSError, KeyError, TypeError,
            subprocess.TimeoutExpired, ET.ParseError) as error:
        print(json.dumps(dict(status="failed", error=str(error))), file=sys.stderr)
        raise SystemExit(1) from None


if __name__ == "__main__":
    main()
