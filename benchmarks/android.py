"""Run the installed reading-list APKs on an unlocked ARM64 test phone."""
import argparse
import json
import math
from pathlib import Path
import re
import shlex
import statistics
import sys
import time
from xml.etree import ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "lab/android"))
from benchmark import Device, SETTLE_S, SWIPE_MS, bounds, intervals, surface

APPS = {
    "Birlinn": "dev.birlinn.benchbooks.dev/dev.birlinn.host.BirlinnActivity",
    "Compose": "dev.birlinn.compare.compose/.MainActivity",
    "Flutter": "dev.birlinn.compare.flutterlist/.MainActivity",
    "React Native": "dev.birlinn.compare.react/.MainActivity",
}


def visible(d):
    for _ in range(3):
        d.foreground()
        xml = d.run("exec-out", "uiautomator", "dump", "/dev/stdout")
        start = xml.find("<hierarchy")
        end = xml.find("</hierarchy>")
        if start < 0 or end < start:
            continue
        tree = ET.fromstring(xml[start:end + len("</hierarchy>")])
        rows = []
        for node in tree.iter("node"):
            if node.get("package") != d.package:
                continue
            match = re.match(r"(\d+)\. .+, .+", node.get("content-desc", ""))
            if match:
                left, top, right, bottom = bounds(node)
                if left < right and top < bottom:
                    rows.append((int(match[1]), top))
        if rows and "2500 read" in xml and "Reading list" in xml:
            return min(rows)
    raise RuntimeError("Cannot verify the initial reading list in " + d.package)


def layer(d):
    layers = d.shell("dumpsys SurfaceFlinger --list")
    activity = d.activity.replace("/.", "/" + d.package + ".")
    if f"SurfaceView[{activity}]" in layers:
        return surface(layers, activity)
    matches = re.findall("VRI-" + re.escape(activity) + r"#\d+", layers)
    if len(matches) != 1:
        raise RuntimeError("Missing unique app window for " + d.package)
    return shlex.quote(matches[0])


def scroll(d, width, height):
    d.launch()
    first, top = visible(d)
    if first != 1 or not height // 5 <= top < height // 3:
        raise RuntimeError("Expected the beginning of the list on a portrait phone")
    latency = "dumpsys SurfaceFlinger --latency " + layer(d)
    swipe = f"input swipe {width // 2} {height * 3 // 4} {width // 2} {height * 3 // 8} {SWIPE_MS}"
    samples = []
    for _ in range(5):
        time.sleep(SETTLE_S)
        before = d.shell(latency)
        period, values = intervals(before, d.gesture(f"{swipe} && {latency}"))
        samples.append(dict(period_ns=period, intervals_ns=values))
    time.sleep(SETTLE_S)
    last, _ = visible(d)
    if last <= first:
        raise RuntimeError("List did not scroll")
    values = sorted(v for s in samples for v in s["intervals_ns"])
    slow = sum(2 * v > 3 * s["period_ns"] for s in samples for v in s["intervals_ns"])
    return dict(first_visible_after=last, count=len(values), over_1_5_periods=slow,
                median_ms=statistics.median(values) / 1e6, max_ms=max(values) / 1e6,
                p95_ms=values[math.ceil(len(values) * .95) - 1] / 1e6, swipes=samples)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--device", required=True)
    parser.add_argument("--phase", choices=["launch", "scroll"], required=True)
    args = parser.parse_args()
    devices = {name: Device(args.device, activity) for name, activity in APPS.items()}
    d = next(iter(devices.values()))
    size = re.findall(r"(\d+)x(\d+)", d.shell("wm size"))[-1]
    result = dict(model=d.shell("getprop ro.product.model"), api=int(d.shell("getprop ro.build.version.sdk")),
                  size=list(map(int, size)), settle_s=SETTLE_S, apps={})
    output = ROOT / "target" / f"comparison-{args.phase}.json"
    output.parent.mkdir(exist_ok=True)
    for name, device in devices.items():
        path = device.shell("pm path " + device.package)
        if not path.startswith("package:") or "\n" in path:
            raise ValueError("Install the single APK for " + name)
        size = int(device.shell("stat -c %s " + shlex.quote(path[8:])))
        result["apps"][name] = dict(bytes=size)
    if args.phase == "launch":
        order = list(devices)
        # Prime each installation once, then balance each position across two cycles.
        for name in order:
            devices[name].launch()
            result["apps"][name]["launches"] = []
        for i in range(8):
            sequence = order if i < 4 else order[::-1]
            for name in sequence[i % 4:] + sequence[:i % 4]:
                ms, kib = devices[name].launch()
                result["apps"][name]["launches"].append(dict(total_ms=ms, pss_kib=kib))
                print(i + 1, name, ms, kib, flush=True)
        for a in result["apps"].values():
            a["median_ms"] = statistics.median(s["total_ms"] for s in a["launches"])
            a["median_pss_kib"] = statistics.median(s["pss_kib"] for s in a["launches"])
    else:
        for name, device in devices.items():
            stats = scroll(device, *result["size"])
            result["apps"][name].update(stats)
            print(name, stats["p95_ms"], stats["first_visible_after"], flush=True)
    output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(output)


if __name__ == "__main__":
    main()
