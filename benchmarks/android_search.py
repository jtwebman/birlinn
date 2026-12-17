"""Measure key injection to observable search results on installed Android reading lists."""
import argparse
import json
import math
import re
import statistics

from android import APPS, Device, ROOT, TAURI


def parse_samples(output, pairs):
    match = re.search(r"^INSTRUMENTATION_RESULT: samples=(.+)$", output, re.M)
    if not match or "INSTRUMENTATION_CODE: -1" not in output.splitlines():
        raise RuntimeError("Search probe failed. " + output[-450:])
    samples = json.loads(match[1])
    summary = {}
    for name in ("type", "clear"):
        rows = samples[name]
        if len(rows) != pairs or not rows or any(r["ns"] <= 0 or r["polls"] < 1 for r in rows):
            raise ValueError("Missing or invalid search samples")
        times = sorted(r["ns"] / 1e6 for r in rows)
        summary[name] = dict(median_ms=statistics.median(times),
                             p95_ms=times[math.ceil(.95 * len(times)) - 1], samples=rows)
    return summary


def search(device, pairs=20):
    device.launch()
    device.foreground()
    command = (f"am instrument -w -e app {device.package} -e pairs {pairs} "
               "dev.birlinn.benchprobe/.SearchProbe")
    output = device.gesture(command)
    device.foreground()
    return parse_samples(output, pairs)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--device", required=True)
    parser.add_argument("--tauri", action="store_true")
    args = parser.parse_args()
    apps = dict(APPS)
    if args.tauri:
        apps["Tauri"] = TAURI
    report = {}
    output = ROOT / "target" / "comparison-search.json"
    output.parent.mkdir(exist_ok=True)
    for name, activity in apps.items():
        report[name] = search(Device(args.device, activity))
        output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf8")
        print(name, {k: v["median_ms"] for k, v in report[name].items()}, flush=True)
