"""Alternate GPU-first and automatic startup on one instrumented Windows executable."""
import argparse
import json
import os
from pathlib import Path
import statistics
import subprocess
import time

import psutil

from windows import displayed, find_window, user


def measure(exe, mode):
    # No polling or window captures during startup. Only validate the finished screen.
    with subprocess.Popen([exe], cwd=exe.parent, env=dict(os.environ, RUNE_CPU_FIRST=mode),
                          stdout=subprocess.PIPE, text=True) as child:
        try:
            time.sleep(3)
            private = psutil.Process(child.pid).memory_info().private
            hwnd = find_window(child.pid)
            if not hwnd or not displayed(hwnd):
                raise RuntimeError(f"Missing reading list after three seconds ({mode})")
            user.PostMessageW(hwnd, 0x10, 0, 0)  # WM_CLOSE
            trace, _ = child.communicate(timeout=10)
        finally:
            if child.poll() is None:
                child.terminate()
    if child.returncode:
        raise RuntimeError(f"Profile app exited with {child.returncode}")
    marks = {}
    for line in trace.splitlines():
        name, value = line.split()
        if not name.startswith(("quit.", "window.close", "window.hidden", "loop.exit", "windows.dropped")):
            marks[name] = float(value)
    if "sample.view.done" not in marks:
        raise RuntimeError("Missing startup marks. Build the profile.rs entry point first.")
    if ("frame.first.cpu" in marks) != (mode != "off"):
        raise RuntimeError("Unexpected first renderer. Check the Windows cpu-boot feature.")
    return marks, private


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("--memory", action="store_true",
                        help="Compare private bytes at three seconds with and without GPU handoff")
    args = parser.parse_args()
    exe = args.exe.resolve(strict=True)
    runs = {"only" if args.memory else "off": [], "auto": []}
    for i in range(7):
        for mode in (list(runs) if i % 2 == 0 else reversed(runs)):
            marks, private = measure(exe, mode)
            if args.memory and (("gpu.window.handed" in marks) != (mode == "auto")):
                raise RuntimeError("Expected hardware GPU handoff only in auto mode by three seconds")
            value = private if args.memory else marks["frame.first.presented"]
            print("priming" if not i else i, mode, value, flush=True)
            if i:
                runs[mode].append({"private_bytes": private} if args.memory else marks)
    for mode, samples in runs.items():
        if args.memory:
            print(mode, "median private bytes", statistics.median(s["private_bytes"] for s in samples))
            continue
        print(mode, "median process time (ms)")
        shared = set.intersection(*(set(s) for s in samples))
        for key in sorted(shared, key=samples[0].get):
            print(f"  {key:45} {statistics.median(s[key] for s in samples):9.3f}")
    suffix = "memory" if args.memory else "profile"
    out = Path(__file__).resolve().parents[1] / f"target/comparison-{suffix}.json"
    out.parent.mkdir(exist_ok=True)
    out.write_text(json.dumps(runs, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
