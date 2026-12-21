"""Command handling for the UI runner embedded in the Birlinn CLI."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import runpy
import sys

from birlinn_ui import Android, PropertyFailure, explore, perform, view
from ui_tools import encode, reduce_failure, revision, update_screen

PRESETS = ("reading-list", "reading-scroll")


class Parser(argparse.ArgumentParser):
    def error(self, message):
        raise ValueError(message)


def options(defaults):
    parser = Parser(prog="birlinn ui", allow_abbrev=False)
    parser.add_argument("command", choices=["observe", "tap", "type", "backspace", "back",
                                            "swipe", "act", "explore", "replay", "shrink"])
    parser.add_argument("value", nargs="?")
    parser.add_argument("--device", default=defaults.get("device"))
    parser.add_argument("--activity", default=defaults.get("activity"))
    parser.add_argument("--platform", choices=["android", "windows", "linux", "macos", "ios"],
                        default="android")
    parser.add_argument("--session")
    parser.add_argument("--bundle")
    parser.add_argument("--appium-port", type=int)
    parser.add_argument("--exe", type=Path)
    parser.add_argument("--pid", type=int)
    parser.add_argument("--role")
    parser.add_argument("--spec")
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--steps", type=int, default=10)
    parser.add_argument("--state", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--no-shrink", action="store_true")
    parser.add_argument("--max-runs", type=int, default=24)
    args = parser.parse_intermixed_args()
    if args.command in ("tap", "type", "act", "replay", "shrink") and not args.value:
        raise ValueError(f"{args.command} needs a value")
    if args.value and args.command in ("observe", "back", "backspace", "explore"):
        raise ValueError(f"{args.command} takes no value")
    if args.steps < 1 or args.max_runs < 1:
        raise ValueError("Use positive steps and trial limits")
    if args.platform != "android" and (args.activity or args.device):
        raise ValueError("--activity and --device are for Android")
    if args.platform in ("macos", "ios"):
        if args.appium_port is None:
            args.appium_port = 4723
    elif any(v is not None for v in (args.session, args.bundle, args.appium_port)):
        raise ValueError("Choose --platform macos or ios for Appium")
    if args.platform == "android" and (args.exe is not None or args.pid is not None):
        raise ValueError("Select a desktop --platform with --pid or --exe")
    if args.command in ("explore", "replay", "shrink"):
        if args.state:
            raise ValueError("--state is for interactive commands. Use --output for a trace")
    elif args.output:
        raise ValueError("--output is for journeys. Use --state to cache observations")
    return args


def spec(name):
    if name == "reading-list":
        import reading_list
        return reading_list.choices, reading_list.check
    if name == "reading-scroll":
        import reading_scroll
        return reading_scroll.choices, reading_scroll.check
    path = Path(name or "tests/ui.py")
    if not path.is_file():
        raise ValueError("Use --spec reading-list, reading-scroll or a trusted choices/check file")
    module = runpy.run_path(str(path))
    if not all(callable(module.get(k)) for k in ("choices", "check")):
        raise ValueError(f"{path} must define choices(screen) and check(before, action, screen)")
    return module["choices"], module["check"]


def action(args):
    if args.command == "act":
        value = json.load(sys.stdin) if args.value == "-" else json.loads(args.value)
        if not isinstance(value, dict) or "action" not in value:
            raise ValueError("Expected a JSON action object")
        return value
    if args.command == "tap":
        return dict(action="tap", name=args.value, **({"role": args.role} if args.role else {}))
    if args.command == "type":
        return dict(action="type", text=args.value)
    if args.command == "swipe":
        return dict(action="swipe", role=args.role or "ListView", direction=args.value or "up")
    return dict(action=args.command)


def interact(driver, args):
    choices = spec(args.spec)[0] if args.spec else None
    target = [driver.state_id if args.session else args.device, driver.activity]
    nodes = driver.observe()
    if args.command != "observe":
        if args.state and args.state.exists():
            state = json.loads(args.state.read_text(encoding="utf8"))
            if (not isinstance(state, dict) or state.get("format") != "birlinn-ui-1"
                    or state.get("target") != target or state.get("screen") != view(nodes)
                    or state.get("revision") != revision(view(nodes))):
                raise ValueError("The screen changed. Observe again before acting")
        nodes = perform(driver, action(args), nodes)
    screen = view(nodes)
    data = update_screen(args.state, target, screen)
    if choices:
        data["actions"] = list(choices(screen))
    return data


def save_reduction(driver, choices, check, trace, output, budget):
    if output.exists():
        raise FileExistsError(f"Choose a fresh output path for {output}")
    reduced = reduce_failure(driver, choices, check, trace, budget)
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("x", encoding="utf8") as f:
        json.dump(reduced, f, ensure_ascii=False, indent=2)
        f.write("\n")
    return dict(trace=str(output), **reduced["reduction"])


def journey(driver, args):
    replay = None
    if args.command != "explore":
        trace = json.loads(Path(args.value).read_text(encoding="utf8"))
        if trace["activity"] != driver.activity:
            raise ValueError("Trace belongs to a different activity")
        args.seed = trace["seed"]
        replay = [e["action"] for e in trace["events"]]
        # A trace may select a bundled preset. Never load a Python path from a trace.
        if not args.spec and "preset" in trace:
            if trace["preset"] not in PRESETS:
                raise ValueError("Unknown UI test preset")
            args.spec = trace["preset"]
    choices, check = spec(args.spec)
    now = datetime.now(timezone.utc).strftime("%Y%m%d-%H%M%S-%f")
    output = args.output or Path("target/ui") / f"{args.command}-{now}.json"
    if args.command == "shrink":
        return dict(status="reduced", **save_reduction(driver, choices, check, trace, output, args.max_runs))
    if output.exists():
        raise FileExistsError(f"Choose a fresh output path for {output}")
    result = dict(trace=str(output), seed=args.seed)
    try:
        trace = explore(driver, choices, check, seed=args.seed, steps=args.steps, output=output,
                        replay=replay, preset=args.spec if args.spec in PRESETS else None)
        return dict(status="passed", steps=len(trace["events"]), **result)
    except Exception as error:
        if not output.is_file():
            raise
        failed = json.loads(output.read_text(encoding="utf8"))
        result.update(status="failed", error=str(error), step=len(failed["events"]))
        if isinstance(error, PropertyFailure) and args.command == "explore" and not args.no_shrink:
            try:
                path = output.with_name(output.stem + ".min.json")
                result["reduction"] = save_reduction(driver, choices, check, failed, path, args.max_runs)
            except Exception as reduction_error:
                result["reduction_error"] = str(reduction_error)
        return result


def connect(args, defaults):
    if args.platform in ("ios", "macos"):
        from ui_apple import Apple
        return Apple(args)
    if args.platform == "android":
        if not args.device or not args.activity:
            raise ValueError("Use --device and --activity or run in an Android app directory")
        driver = Android(args.device, args.activity)
        if defaults.get("adb"):
            driver.argv[0] = defaults["adb"]
        return driver
    from ui_desktop import desktop
    return desktop(args)


def run(defaults):
    try:
        args = options(defaults)
        driver = connect(args, defaults)
        try:
            if args.command in ("explore", "replay", "shrink"):
                result = journey(driver, args)
            else:
                result = interact(driver, args)
        finally:
            if hasattr(driver, "close"):
                driver.close()
    except Exception as error:
        result = dict(status="failed", error=str(error))
    print(encode(result))
    if result.get("status") == "failed":
        raise SystemExit(1)


if __name__ == "__main__":
    run({})
