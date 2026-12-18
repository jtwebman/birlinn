"""Build disposable starter projects and exercise them on macOS and iOS Simulator."""
import argparse
from contextlib import contextmanager
from http.client import HTTPConnection
import json
import os
from pathlib import Path
import plistlib
import secrets
import shutil
import subprocess
import sys
from urllib.parse import quote


ROOT = Path(__file__).resolve().parents[1]


def appium(port, method, path, data=None):
    conn = HTTPConnection("127.0.0.1", port, timeout=300)
    try:
        conn.request(method, path, None if data is None else json.dumps(data),
                     {"Content-Type": "application/json"})
        response = conn.getresponse()
        if not 200 <= response.status < 300:
            raise RuntimeError(f"Appium returned HTTP {response.status}. Check its terminal log.")
        return json.loads(response.read())["value"]
    finally:
        conn.close()


@contextmanager
def session(port, platform, bundle, udid):
    ios = platform == "ios"
    caps = {"platformName": "iOS" if ios else "Mac", "appium:bundleId": bundle,
            "appium:automationName": "XCUITest" if ios else "Mac2",
            "appium:newCommandTimeout": 300}
    if ios:
        caps["appium:udid"] = udid
    else:
        # The helper already opened the app. Without noReset, WDA Mac relaunches it through
        # XCTest, which sometimes waited minutes and then reported "Failed to launch".
        caps["appium:noReset"] = True
    result = appium(port, "POST", "/session", {"capabilities": {"alwaysMatch": caps}})
    sid = result["sessionId"]
    try:
        yield sid
    finally:
        appium(port, "DELETE", "/session/" + quote(sid, safe=""))


def simulator(devices, requested):
    phones = [device for runtime, group in devices.items() if ".iOS-" in runtime
              for device in group if device.get("isAvailable", True)
              and device["name"].startswith("iPhone")]
    if requested:
        phones = [d for d in phones if d["udid"] == requested]
    if not phones:
        raise ValueError("No matching iPhone simulator. Check xcrun simctl list devices available")
    return next((d for d in phones if d["state"] == "Booted"), phones[0])["udid"]


def mac_bundle(binary, bundle, output):
    # The desktop CLI builds a plain executable. Give Launch Services a unique test app.
    contents = output / (binary.name + ".app") / "Contents"
    (contents / "MacOS").mkdir(parents=True)
    shutil.copy2(binary, contents / "MacOS" / binary.name)
    info = dict(CFBundleIdentifier=bundle, CFBundleExecutable=binary.name,
                CFBundleName=binary.name, CFBundlePackageType="APPL",
                CFBundleVersion="1", CFBundleShortVersionString="1.0", NSHighResolutionCapable=True)
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    return contents.parent


def exercise(cli, project, output, platform, bundle, udid, port, large):
    with session(port, platform, bundle, udid) as sid:
        def run(*args):
            proc = subprocess.run([cli, "ui", *args, "--platform", platform, "--bundle", bundle,
                                   "--session", sid, "--appium-port", str(port)],
                                  cwd=project, stdout=subprocess.PIPE, encoding="utf8")
            if proc.returncode:
                raise RuntimeError(proc.stdout.strip() or "UI command failed")
            return json.loads(proc.stdout)

        observed = run("observe")
        (output / "screen.json").write_text(json.dumps(observed, indent=2), encoding="utf8")
        cases = [("reading-scroll", 24, 10), ("reading-list", 2, 8)] if large else [("counter", 1, 3)]
        for name, seed, steps in cases:
            trace = output / (name + ".json")
            options = ["--spec", name] if large else []
            run("explore", "--seed", str(seed), "--steps", str(steps), "--no-shrink",
                "--output", trace, *options)
            run("replay", trace, "--output", output / (name + "-replay.json"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--platform", choices=("macos", "ios", "both"), default="both")
    parser.add_argument("--simulator", help="UDID of an available iPhone simulator")
    parser.add_argument("--port", type=int, default=4723)
    parser.add_argument("--reading-list", action="store_true", help="Also test 10,000 books")
    parser.add_argument("--build-only", action="store_true", help="Skip Appium and all launches")
    parser.add_argument("--compact", action="store_true", help="Test size-optimized release builds")
    args = parser.parse_args()
    if sys.platform != "darwin" or sys.version_info < (3, 10):
        parser.error("Run on a Mac with Python 3.10 or newer")
    if not 1 <= args.port <= 65535:
        parser.error("Invalid Appium port")
    token = secrets.token_hex(4)
    output = ROOT / "target" / "apple-smoke" / token
    output.mkdir(parents=True)
    print("Results in", output, flush=True)
    os.environ["BIRLINN_PYTHON"] = sys.executable
    os.environ["CARGO_TARGET_DIR"] = str(ROOT / "cli" / "target")
    subprocess.run(["cargo", "build", "--locked", "--manifest-path", ROOT / "cli/Cargo.toml"],
                   cwd=ROOT, check=True)
    cli = ROOT / "cli/target/debug/birlinn"
    build = output.parent / "build"
    os.environ["CARGO_TARGET_DIR"] = str(build)
    platforms = ("macos", "ios") if args.platform == "both" else (args.platform,)
    results = {}
    for template in (["counter", "reading-list"] if args.reading_list else ["counter"]):
        large = template == "reading-list"
        name = ("uishelf" if large else "uicounter") + token
        bundle = f"dev.birlinn.{name}.dev"
        project = output / name
        subprocess.run([cli, "new", project, "--template", template], check=True)
        options = (["--features", "sample-library"] if large else []) + (["--compact"] if args.compact else [])
        for platform in platforms:
            case = f"{platform}-{template}"
            folder = output / case
            folder.mkdir()
            print("Checking", case, flush=True)
            try:
                udid = None
                if platform == "ios" and not args.build_only:
                    listing = subprocess.check_output(["xcrun", "simctl", "list", "devices",
                                                       "available", "-j"])
                    udid = simulator(json.loads(listing)["devices"], args.simulator)
                    subprocess.run([cli, "run", "ios", "--device", udid, *options],
                                   cwd=project, check=True)
                else:
                    subprocess.run([cli, "build", platform, *options], cwd=project, check=True)
                if not args.build_only:
                    if platform == "macos":
                        app = mac_bundle(build / ("compact" if args.compact else "debug") / name, bundle, folder)
                        subprocess.run(["codesign", "--sign", "-", "--force", app], check=True)
                        subprocess.run(["open", "-n", app], check=True)
                    exercise(cli, project, folder, platform, bundle, udid, args.port, large)
                results[case] = "built" if args.build_only else "passed"
            except subprocess.CalledProcessError as exc:
                results[case] = f"failed in {Path(exc.cmd[0]).name} (exit {exc.returncode})"
            except (OSError, RuntimeError, ValueError, KeyError) as exc:
                results[case] = f"failed: {exc}"
            print(case, results[case], flush=True)
            (output / "results.json").write_text(json.dumps(results, indent=2), encoding="utf8")
    return int(any(v.startswith("failed") for v in results.values()))


if __name__ == "__main__":
    sys.exit(main())
