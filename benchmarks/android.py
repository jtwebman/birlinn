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
from benchmark import Device, SETTLE_S, SWIPE_MS, bounds, intervals, memory_kib, presentations, surface
from android_visual import visual_drag

TAURI = "dev.birlinn.compare.tauri/.MainActivity"

APPS = {
    "Birlinn": "dev.birlinn.benchbooks.dev/dev.birlinn.host.BirlinnActivity",
    "Compose": "dev.birlinn.compare.compose/.MainActivity",
    "Flutter": "dev.birlinn.compare.flutterlist/.MainActivity",
    "React Native": "dev.birlinn.compare.react/.MainActivity",
}


def launch_sample(d):
    ms, kib = d.launch()
    sample = dict(total_ms=ms, pss_kib=kib)
    if d.activity == TAURI:
        # Android attributes the isolated WebView renderer to a separate process.
        services = d.shell("dumpsys activity services " + d.package)
        pids = set(re.findall(r"app=ProcessRecord\{\S+ (\d+):[^\s]*:sandboxed_process\d+:", services))
        if not pids:
            raise RuntimeError("Cannot identify the Tauri WebView renderer")
        renderer = sum(memory_kib(d.shell("dumpsys meminfo " + pid)) for pid in pids)
        sample.update(host_pss_kib=kib, renderer_pss_kib=renderer, pss_kib=kib + renderer)
    return sample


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
            if d.activity == TAURI:
                match = re.match(r"(\d+) .+ (?:Read|To read)$", node.get("text", ""))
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


def drag_sample(before, reads, end_ms, age_ms):
    """Count presentations during contact, including swipes with no fresh frames."""
    if age_ms > 200:
        raise ValueError("Missing a recent input timestamp")
    period, old = presentations(before)
    start = max(old, default=0)
    fresh = set()
    for read in reads:
        current, times = presentations(read)
        if period != current:
            raise ValueError("Refresh period changed during swipe")
        fresh.update(t for t in times if t > start)
    offsets = [t - end_ms * 1_000_000 for t in sorted(fresh)]
    return dict(period_ns=period, end_age_ms=age_ms,
                relative_ns=[t for t in offsets if -SWIPE_MS * 1_000_000 <= t <= 400_000_000])


def contact_count(sample):
    return sum(-500_000_000 <= t <= 0 for t in sample["relative_ns"])


def contact_sample(before, combined, later):
    activity, _, immediate = combined.partition("\n")
    match = re.search(r"lastUserActivityTime=(\d+) \((\d+) ms ago", activity)
    if not match:
        raise ValueError("No Android input time")
    end, age = map(int, match.groups())
    sample = drag_sample(before, [immediate, *later], end, age)
    sample["immediate_count"] = contact_count(drag_sample(before, [immediate], end, age))
    sample["later_count"] = contact_count(drag_sample(before, later, end, age))
    return sample


def drag(d, width, height):
    d.launch()
    first, top = visible(d)
    if first != 1 or not height // 5 <= top < height // 3:
        raise RuntimeError("Expected the beginning of the list on a portrait phone")
    latency = "dumpsys SurfaceFlinger --latency " + layer(d)
    swipe = f"input swipe {width // 2} {height * 3 // 4} {width // 2} {height * 3 // 8} {SWIPE_MS}"
    swipes = []
    for _ in range(5):
        time.sleep(SETTLE_S if not swipes else max(0, SETTLE_S - (time.monotonic() - last)))
        before = d.shell(latency)
        # Capture the ring buffer on the phone before waiting for another adb round trip.
        combined = d.gesture(swipe + " && dumpsys power | grep -m1 lastUserActivityTime= && " + latency)
        last = time.monotonic()
        reads = []
        # Re-read late timestamps without counting the fling as part of the drag.
        for delay in (0, .2, .5):
            time.sleep(max(0, delay - (time.monotonic() - last)))
            reads.append(d.shell(latency))
        swipes.append(contact_sample(before, combined, reads))
    time.sleep(2)
    after, _ = visible(d)
    if after <= first:
        raise RuntimeError("List did not scroll")
    counts = [contact_count(s) for s in swipes]
    return dict(first_visible_after=after, count=counts, swipes=swipes)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--device", required=True)
    parser.add_argument("--tauri", action="store_true", help="Include the separately installed WebView app")
    parser.add_argument("--phase", choices=["launch", "scroll", "drag", "visual"], required=True)
    args = parser.parse_args()
    devices = {name: Device(args.device, activity) for name, activity in APPS.items()}
    if args.tauri:
        devices["Tauri"] = Device(args.device, TAURI)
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
        for i in range(2 * len(order)):
            sequence = order if i < len(order) else order[::-1]
            offset = i % len(order)
            for name in sequence[offset:] + sequence[:offset]:
                sample = launch_sample(devices[name])
                result["apps"][name]["launches"].append(sample)
                print(i + 1, name, sample, flush=True)
        for a in result["apps"].values():
            a["median_ms"] = statistics.median(s["total_ms"] for s in a["launches"])
            a["median_pss_kib"] = statistics.median(s["pss_kib"] for s in a["launches"])
    elif args.phase == "visual":
        for name, device in devices.items():
            stats = visual_drag(device, *result["size"], visible)
            result["apps"][name].update(stats)
            print(name, stats, flush=True)
    else:
        for name, device in devices.items():
            measure = drag if args.phase == "drag" else scroll
            stats = measure(device, *result["size"])
            result["apps"][name].update(stats)
            print(name, stats.get("p95_ms", stats["count"]), stats["first_visible_after"], flush=True)
    output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(output)
    if args.phase == "visual" and not all(a["passed"] for a in result["apps"].values()):
        raise SystemExit("Missing or stationary covers during drag")


if __name__ == "__main__":
    main()
