"""Build and measure the optimized development Lab on one connected Android device."""
import argparse
import json
import math
import os
from pathlib import Path
import re
import shlex
import shutil
import statistics
import subprocess
import time
import xml.etree.ElementTree as ET
import zipfile

LAB = Path(__file__).resolve().parents[1]
PACKAGE = "dev.birlinn.lab.dev"
ACTIVITY = PACKAGE + "/dev.birlinn.host.BirlinnActivity"
SWIPE_MS = 850
WINDOW_NS = 500_000_000
SETTLE_S = 3


def cold_start(output, activity=ACTIVITY):
    fields = dict(re.findall(r"^(\w+):[ \t]*(.*)$", output, re.M))
    if (fields.get("Activity") != activity or fields.get("Status") != "ok"
            or fields.get("LaunchState") != "COLD" or int(fields.get("TotalTime", 0)) <= 0):
        raise ValueError("Android did not report a successful cold launch of the requested activity")
    return int(fields["TotalTime"])


def memory_kib(output):
    match = re.search(r"\bTOTAL PSS:\s*(\d+)", output)
    if not match or not int(match[1]):
        raise ValueError("No process PSS available")
    return int(match[1])


def surface(output, activity=ACTIVITY):
    # Android may wrap each name in RequestedLayerState{... parentId=...}.
    pattern = r"[\w.]+ SurfaceView\[" + re.escape(activity) + r"\]\(BLAST\)#\d+"
    layers = re.findall(pattern, output)
    if len(layers) != 1:
        raise ValueError("Expected one Lab SurfaceView BLAST layer")
    return shlex.quote(layers[0])


def presentations(output):
    rows = output.strip().splitlines()
    if not rows or not rows[0].isdigit() or int(rows[0]) <= 0:
        raise ValueError("Missing SurfaceFlinger refresh period")
    times = set()
    for row in rows[1:]:
        if row.strip():
            _, presented, _ = map(int, row.split())
            if 0 < presented < 2**63 - 1:
                times.add(presented)
    return int(rows[0]), sorted(times)


def intervals(before, after):
    period, old = presentations(before)
    current, frames = presentations(after)
    if period != current:
        raise ValueError("Refresh period changed during swipe")
    # The ring buffer can also hold pending frames from a previous fling.
    # Measure one fixed window ending at the last presentation of this swipe.
    fresh = [t for t in frames if t > max(old, default=0)]
    if not fresh:
        raise ValueError("No new frame presentations")
    window = [t for t in fresh if fresh[-1] - t <= WINDOW_NS]
    if len(window) < 2 or window[-1] - window[0] < WINDOW_NS * 0.8:
        raise ValueError("Insufficient frame history for the swipe window")
    return period, [b - a for a, b in zip(window, window[1:])]


def controls(xml):
    start = xml.find("<hierarchy")
    end = xml.rfind("</hierarchy>")
    if start < 0 or end < start:
        return {}
    tree = ET.fromstring(xml[start:end + len("</hierarchy>")])
    return {n.get("content-desc"): n for n in tree.iter("node")
            if n.get("package") == PACKAGE and n.get("content-desc")
            and n.get("class", "").endswith("Button")}


def bounds(node):
    return tuple(map(int, re.findall(r"-?\d+", node.attrib["bounds"])))


def visible_tiles(nodes):
    tiles = {}
    for name, node in nodes.items():
        # Localized numbers can contain grouping and bidi controls.
        digits = "".join(c for c in name if c.isdecimal())
        if digits:
            left, top, right, bottom = bounds(node)
            # Rune keeps overscan rows mounted with empty accessibility bounds.
            if left < right and top < bottom:
                tiles[int(digits)] = (left, top, right, bottom)
    if not tiles:
        raise ValueError("No visible grid tiles")
    return tiles


class Device:
    def __init__(self, serial, activity=ACTIVITY):
        self.activity = activity
        self.package = activity.split("/")[0]
        # Android may abbreviate package-relative activity names in dumpsys.
        expanded = activity.replace("/.", "/" + self.package + ".")
        patterns = " ".join("-e " + shlex.quote(" " + name) for name in sorted({activity, expanded}))
        self.focus_check = "dumpsys window | grep mCurrentFocus | grep -qF " + patterns
        sdk = os.environ.get("ANDROID_HOME") or os.environ.get("ANDROID_SDK_ROOT")
        binary = "adb.exe" if os.name == "nt" else "adb"
        self.adb = shutil.which(binary) or (Path(sdk) / "platform-tools" / binary if sdk else binary)
        self.serial = serial

    def run(self, *args):
        for retry in range(5):
            proc = subprocess.run([self.adb, "-s", self.serial, *args], capture_output=True,
                                  text=True, encoding="utf-8", errors="replace", timeout=90)
            if proc.returncode == 0:
                return proc.stdout.strip()
            # Windows may intermittently fail to connect to the local adb server.
            if "cannot connect to daemon" not in proc.stderr or retry == 4:
                raise RuntimeError(proc.stderr.strip() or "adb command failed")
            time.sleep(0.5)

    def shell(self, command):
        return self.run("shell", command)

    def foreground(self):
        if self.shell(self.focus_check + " && echo focused || echo missing") != "focused":
            raise RuntimeError("App lost focus. Keep the test device awake and unlocked.")

    def inspect(self, *labels):
        for _ in range(3):
            self.foreground()
            nodes = controls(self.run("exec-out", "uiautomator", "dump", "/dev/stdout"))
            if any(label in nodes for label in labels):
                return nodes
            time.sleep(0.5)
        raise RuntimeError(f"Missing Android accessibility controls {labels!r}")

    def gesture(self, command):
        # Recheck in the same shell, including after a bridge connection retry.
        return self.shell(f"{self.focus_check} && {command}")

    def launch(self):
        output = self.shell(f"am start -W -S -n {self.activity}")
        time.sleep(SETTLE_S)
        self.foreground()
        return cold_start(output, self.activity), memory_kib(self.shell(f"dumpsys meminfo {self.package}"))

    def scroll(self, count):
        # Match the actual Lab UI if Android overrides the system language per app.
        catalogs = [json.loads((LAB / f"i18n/lab/{lang}.json").read_text(encoding="utf-8"))
                    for lang in ("en", "ar")]
        nodes = self.inspect(*(c["grid"] for c in catalogs))
        labels = next(c for c in catalogs if c["grid"] in nodes)
        grid = labels["grid"]
        if nodes[labels["checks"]].get("checked") != "true":
            raise ValueError("Checks must be the active page")
        left, top, right, bottom = bounds(nodes[grid])
        if right <= left or bottom <= top:
            raise ValueError("Grid button has no hit box")
        self.gesture(f"input tap {(left + right) // 2} {(top + bottom) // 2}")
        nodes = self.inspect(labels["reset"])
        tiles = visible_tiles(nodes)
        if nodes[grid].get("checked") != "true" or min(tiles) != 1:
            raise ValueError("Grid did not open at the first tile")
        y0 = min(t for _, t, _, _ in tiles.values())
        height = min(top, max(b for _, _, _, b in tiles.values())) - y0
        if height <= 0:
            raise ValueError("Use a portrait phone with bottom navigation")
        # Start over a real tile, away from gaps between columns.
        left, _, right, _ = tiles[1]
        x = (left + right) // 2
        swipe = f"input swipe {x} {y0 + height * 4 // 5} {x} {y0 + height // 5} {SWIPE_MS}"
        latency = "dumpsys SurfaceFlinger --latency " + surface(self.shell("dumpsys SurfaceFlinger --list"))
        samples = []
        for _ in range(count):
            time.sleep(SETTLE_S)
            before = self.shell(latency)
            period, deltas = intervals(before, self.gesture(f"{swipe} && {latency}"))
            samples.append({"period_ns": period, "intervals_ns": deltas})
        time.sleep(SETTLE_S)
        last = min(visible_tiles(self.inspect(labels["reset"])))
        if last <= 1:
            raise ValueError("Grid did not advance")
        deltas = sorted(d for sample in samples for d in sample["intervals_ns"])
        slow = sum(2 * d > 3 * s["period_ns"] for s in samples for d in s["intervals_ns"])
        return dict(swipes=samples, swipe_ms=SWIPE_MS, window_ms=WINDOW_NS // 1_000_000,
                    first_visible_tile_after=last, intervals=len(deltas), above_1_5_periods=slow,
                    median_ms=statistics.median(deltas) / 1e6,
                    p95_ms=deltas[math.ceil(0.95 * len(deltas)) - 1] / 1e6, max_ms=max(deltas) / 1e6)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--device", required=True, help="adb serial of an unlocked test phone")
    parser.add_argument("--runs", type=int, default=7)
    parser.add_argument("--swipes", type=int, default=5)
    args = parser.parse_args()
    if args.runs < 1 or not 1 <= args.swipes <= 10:
        parser.error("use at least one run and 1 to 10 swipes")
    device = Device(args.device)
    abi = device.shell("getprop ro.product.cpu.abi")
    if abi not in ("arm64-v8a", "x86_64"):
        parser.error("expected an ARM64 or x86_64 Android device")
    result = subprocess.check_output(
        ["birlinn", "build", "android", "--release", "--abi", abi],
        cwd=LAB, env=dict(os.environ, CARGO_TARGET_DIR=str(LAB / "target/android-rust")),
        text=True)
    apk = LAB / result.strip().splitlines()[-1]
    with zipfile.ZipFile(apk) as archive:
        lib = archive.getinfo(f"lib/{abi}/libbirlinn_lab_app.so")
    report = dict(model=device.shell("getprop ro.product.model"),
                  api=int(device.shell("getprop ro.build.version.sdk")), abi=abi,
                  apk_bytes=apk.stat().st_size, native_library_bytes=lib.file_size,
                  settle_seconds=SETTLE_S)
    print("Replacing the development Lab with the optimized default build", flush=True)
    if "Success" not in device.run("install", "-r", str(apk)):
        raise RuntimeError("Lab install failed")
    # Discard the first launch. Android may briefly display PackageUpdateActivity.
    time.sleep(SETTLE_S)
    device.shell(f"am start -W -S -n {ACTIVITY}")
    time.sleep(SETTLE_S)
    device.foreground()
    launches = []
    for _ in range(args.runs):
        duration, pss = device.launch()
        launches.append(dict(total_ms=duration, pss_kib=pss))
        print(f"Cold start {duration} ms, PSS {pss / 1024:.2f} MiB", flush=True)
    report.update(launches=launches, median_ms=statistics.median(r["total_ms"] for r in launches),
                  median_pss_kib=statistics.median(r["pss_kib"] for r in launches))
    report["grid"] = device.scroll(args.swipes)
    output = LAB / "target/android-benchmark.json"
    output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({k: v for k, v in report["grid"].items() if k != "swipes"}, indent=2))
    print(output)


if __name__ == "__main__":
    main()
