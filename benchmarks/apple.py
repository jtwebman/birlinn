"""Measure reading-list apps on macOS and a physical iPhone: launch, memory and bundle size.

Pass each app as NAME=PATH to a .app bundle. iPhone apps must already be installed on the
unlocked phone with the bundle ID in that local .app. The runner never installs apps.
"""
import argparse
import json
from pathlib import Path
import plistlib
import re
import shutil
import statistics
import subprocess
from tempfile import TemporaryDirectory
import time
import xml.etree.ElementTree as ET
import zipfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
MACHO = {b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe", b"\xfe\xed\xfa\xcf", b"\xbe\xba\xfe\xca"}


def info(app):
    plist = app / "Contents/Info.plist" if (app / "Contents").is_dir() else app / "Info.plist"
    return plistlib.loads(plist.read_bytes())


def executable(app):
    name = info(app)["CFBundleExecutable"]
    return app / "Contents/MacOS" / name if (app / "Contents").is_dir() else app / name


def bundle_bytes(app):
    return sum(p.stat().st_size for p in app.rglob("*") if p.is_file() and not p.is_symlink())


def zipped(app, tmp):
    # An IPA-style archive at the highest deflate level, as a rough download size.
    archive = Path(tmp) / "bundle.zip"
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for p in sorted(app.rglob("*")):
            if p.is_file() and not p.is_symlink():
                z.write(p, Path("Payload") / p.relative_to(app.parent))
    return archive.stat().st_size


def size(app):
    with TemporaryDirectory() as tmp:
        built = dict(bundle=bundle_bytes(app), executable=executable(app).stat().st_size,
                     zip=zipped(app, tmp))
        copy = Path(tmp) / "stripped" / app.name
        shutil.copytree(app, copy, symlinks=True)
        for p in copy.rglob("*"):
            if p.is_file() and not p.is_symlink() and p.open("rb").read(4) in MACHO:
                subprocess.run(["strip", "-x", p], check=True, capture_output=True)
        stripped = dict(bundle=bundle_bytes(copy), executable=executable(copy).stat().st_size,
                        zip=zipped(copy, tmp))
    return dict(built=built, stripped=stripped)


def quiet(*args):
    try:
        # A 5 s trace normally finishes within a minute. A frozen device connection never returns.
        proc = subprocess.run([str(a) for a in args], capture_output=True, text=True, timeout=120)
    except subprocess.TimeoutExpired:
        raise RuntimeError(f"{Path(str(args[1])).name} {args[2]} hung for 120 s")
    if proc.returncode:
        tail = (proc.stdout + proc.stderr).strip().splitlines()[-3:]
        raise RuntimeError(f"{Path(str(args[1])).name} {args[2]} failed: " + " / ".join(tail)
                           + ". Keep the iPhone unlocked with Auto-Lock off.")
    return proc.stdout


def rounds(names, count):
    # Rotate the order each round and reverse it for the second half.
    for i in range(count):
        order = names[i % len(names):] + names[:i % len(names)]
        yield order[::-1] if i >= count // 2 else order


def table(trace, schema):
    xml = subprocess.check_output(["xcrun", "xctrace", "export", "--input", trace, "--xpath",
                                   f'/trace-toc/run[@number="1"]/data/table[@schema="{schema}"]'])
    root = ET.fromstring(xml)
    cols = [c.findtext("mnemonic") for c in root.iter("col")]
    ids = {}

    def cell(e):
        if "ref" in e.attrib:
            return ids[e.get("ref")]
        value = (e.text, e.get("fmt"))
        if e.get("id"):
            ids[e.get("id")] = value
        for child in e:
            cell(child)
        return value

    return [dict(zip(cols, map(cell, row))) for row in root.iter("row")]


def pid_of(label):
    match = re.search(r"\((\d+)\)$", label or "")
    return int(match.group(1)) if match else None


def mac(apps, count, settle):
    probe = ROOT / "target/apple-bench/mac_probe"
    subprocess.run(["xcrun", "--sdk", "macosx", "swiftc", "-O", HERE / "mac_probe.swift", "-o", probe],
                   check=True)
    samples = {name: [] for name in apps}

    def measure(name):
        result = json.loads(subprocess.check_output([probe, apps[name], str(settle)], timeout=60))
        if result["content_ms"] is None:
            raise RuntimeError(f"{name} never showed the reading list")
        time.sleep(1)
        return result

    for name in apps:
        measure(name)  # prime caches once
    for order in rounds(list(apps), count):
        for name in order:
            samples[name].append(measure(name))
            print(name, samples[name][-1], flush=True)
    return {name: dict(size=size(apps[name]), samples=s,
                       window_ms=statistics.median(x["window_ms"] for x in s),
                       content_ms=statistics.median(x["content_ms"] for x in s),
                       footprint_bytes=statistics.median(x["footprint_bytes"] for x in s))
            for name, s in samples.items()}


def ios_launch(device, bundle, tmp):
    trace = Path(tmp) / "launch.trace"
    # xctrace launches a fresh process and terminates it when the time limit ends.
    quiet("xcrun", "xctrace", "record", "--template", "App Launch", "--device", device,
          "--time-limit", "5s", "--output", trace, "--launch", "--", bundle)
    rows = table(trace, "life-cycle-period")
    shutil.rmtree(trace)
    if not any(r["period"][1].startswith("Foreground") for r in rows):
        raise RuntimeError(f"The launch trace for {bundle} never reached the foreground")
    start = int(rows[0]["start"][0])
    phases = {r["period"][1]: (int(r["start"][0]) - start) / 1e6 for r in reversed(rows)}
    active = next(t for p, t in phases.items() if p.startswith("Foreground"))
    first_frame = phases.get("Launching - Initial Frame Rendering")
    return dict(launch_ms=active, first_frame_start_ms=first_frame)


def ios_memory(device, bundle, settle, tmp):
    launched = Path(tmp) / "launch.json"
    quiet("xcrun", "devicectl", "device", "process", "launch", "--terminate-existing",
          "--device", device, "--json-output", launched, bundle)
    # Builds of one app can share an executable name, so follow the launched process ID.
    pid = json.loads(launched.read_text())["result"]["process"]["processIdentifier"]
    time.sleep(settle)
    trace = Path(tmp) / "memory.trace"
    quiet("xcrun", "xctrace", "record", "--template", "Activity Monitor", "--device", device,
          "--time-limit", "2s", "--output", trace, "--all-processes")
    rows = table(trace, "activity-monitor-process-live")
    shutil.rmtree(trace)
    latest = {}
    for r in rows:
        latest[pid_of(r["process"][1])] = r
    # Activity Monitor labels processes "executable (pid)". Helpers name the app as responsible.
    if pid not in latest:
        raise RuntimeError(f"{bundle} was not running. Is the iPhone unlocked?")
    app = [pid]
    # iOS names launchd as responsible for WebKit's GPU, network and page processes. The runner
    # starts one app at a time, so WebKit processes newer than the app belong to its web view.
    # ponytail: assumes nothing else opens a web view during the settle time.
    family = [r for p, r in latest.items()
              if p == app[0] or pid_of(r["responsible-process"][1]) == app[0]
              or (p > app[0] and r["process"][1].startswith("com.apple.WebKit."))]
    quiet("xcrun", "devicectl", "device", "process", "terminate", "--device", device,
          "--pid", app[0])
    return dict(footprint_bytes=sum(int(r["memory-physical-footprint"][0]) for r in family),
                app_footprint_bytes=int(latest[app[0]]["memory-physical-footprint"][0]),
                processes=len(family))


def ios(apps, device, count, settle):
    ids = {name: info(app)["CFBundleIdentifier"] for name, app in apps.items()}
    samples = {name: [] for name in apps}
    def reconnect():
        # Instruments can list a connected phone as offline ("Waiting for device to boot").
        # Restarting its broker and asking CoreDevice for the phone's details brings it back.
        subprocess.run(["pkill", "-f", "DTServiceHub"])
        time.sleep(5)
        subprocess.run(["xcrun", "devicectl", "device", "info", "details", "--device", device],
                       capture_output=True, timeout=120)

    reconnect()
    with TemporaryDirectory() as tmp:
        def retry(measure):
            # The USB tunnel to the phone drops now and then. Retry the whole step.
            for attempt in range(3):
                try:
                    return measure()
                except RuntimeError as error:
                    if attempt == 2:
                        raise
                    print("retrying:", error, flush=True)
                    for trace in Path(tmp).glob("*.trace"):
                        shutil.rmtree(trace)
                    reconnect()

        for name in apps:
            retry(lambda: ios_launch(device, ids[name], tmp))  # prime caches once
        for order in rounds(list(apps), count):
            for name in order:
                sample = retry(lambda: {**ios_launch(device, ids[name], tmp),
                                        **ios_memory(device, ids[name], settle, tmp)})
                samples[name].append(sample)
                print(name, sample, flush=True)
    return {name: dict(size=size(apps[name]), bundle_id=ids[name], samples=s,
                       launch_ms=statistics.median(x["launch_ms"] for x in s),
                       footprint_bytes=statistics.median(x["footprint_bytes"] for x in s))
            for name, s in samples.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=("macos", "ios"))
    parser.add_argument("apps", nargs="+", metavar="NAME=APP")
    parser.add_argument("--device", help="Physical iPhone UDID from xcrun devicectl list devices")
    parser.add_argument("--rounds", type=int, default=6)
    parser.add_argument("--settle", type=float, default=3, help="Seconds before reading memory")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    apps = dict(item.split("=", 1) for item in args.apps)
    apps = {name: Path(path).resolve() for name, path in apps.items()}
    for path in apps.values():
        if not (path.suffix == ".app" and path.is_dir()):
            parser.error(f"Expected a .app bundle: {path}")
    if args.platform == "ios" and not args.device:
        parser.error("Pass --device for the iPhone")
    if args.platform == "macos":
        results = mac(apps, args.rounds, args.settle)
    else:
        results = ios(apps, args.device, args.rounds, args.settle)
    args.output.write_text(json.dumps(dict(platform=args.platform, rounds=args.rounds,
                                           settle_seconds=args.settle, apps=results), indent=2) + "\n")


if __name__ == "__main__":
    main()
