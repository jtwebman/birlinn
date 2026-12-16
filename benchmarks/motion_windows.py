"""Measure motion in the generated Windows app with and without GPU handoff."""
import argparse
import contextlib
import ctypes as c
from ctypes import wintypes as w
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import time
import threading

import psutil

from power_windows import EnergyMeter, NvidiaBoard
from windows import displayed, find_window, user

OUTPUT = Path(__file__).resolve().parents[1] / "target"
SECONDS = 5


def wait_until(deadline):
    time.sleep(max(0, deadline - time.perf_counter()))
    if time.perf_counter() - deadline > 0.1:
        raise RuntimeError("Missed sample window. Repeat with less background load.")


def cpu_seconds(process):
    times = process.cpu_times()
    return times.user + times.system


def measure(process, start, package, board):
    wait_until(start)
    energy = package.read() if package else None
    t0 = time.perf_counter()
    cpu = cpu_seconds(process)
    watts = []
    if board:
        for i in range(1, SECONDS + 1):
            wait_until(start + i)
            watts.append(board.read())
    else:
        wait_until(start + SECONDS)
    elapsed = time.perf_counter() - t0
    used = cpu_seconds(process) - cpu
    result = dict(cpu_ms_per_s=round(used * 1000 / elapsed, 2),
                  private_bytes=process.memory_info().private)
    if package:
        delta = package.read() - energy
        if delta <= 0:
            raise RuntimeError("Energy Meter stopped or reset")
        result["package_w"] = round(delta * 3.6e-9 / elapsed, 2)
    if watts:
        result["board_w"] = round(statistics.mean(watts), 2)
    return result


def analyze(trace, mode, phases, stats):
    frames, skips, unchanged = [], [], []
    handoff = None
    for line in trace.splitlines():
        tag, *values = line.split()
        if tag == "frame":
            frames.append(tuple(map(float, values)))
        elif tag == "Skipped":
            skips.append(float(values[0]))
        elif tag == "Unchanged":
            unchanged.append(float(values[0]))
        elif tag == "handoff":
            handoff = values[0] == "true"
    if handoff != (mode == "auto"):
        raise RuntimeError("Expected a hardware GPU handoff only in automatic mode")
    for i, name in enumerate(phases):
        start = i * 7 + 1.5
        end = start + SECONDS
        sample = [(t, y, x) for t, y, x in frames if start <= t < end]
        result = stats[name]
        result["frames"] = len(sample)
        result["skips"] = sum(start <= t < end for t in skips)
        result["unchanged"] = sum(start <= t < end for t in unchanged)
        if name == "idle":
            continue
        if len(sample) < 2:
            raise RuntimeError(f"No motion during {name}. Keep the app visible.")
        times, offsets, positions = zip(*sample)
        # Count a frame interval in the phase where it ends.
        gaps = [(b - a) * 1000 for (a, _, _), (b, _, _) in zip(frames, frames[1:])
                if start <= b < end]
        result.update(p95_ms=round(sorted(gaps)[math.ceil(len(gaps) * .95) - 1], 2),
                      max_ms=round(max(gaps), 2),
                      over_25ms=sum(g > 25 for g in gaps))
        if times[0] - start > .2 or end - times[-1] > .2:
            raise RuntimeError(f"Incomplete {name} interval")
        if name == "scroll":
            if any(x != -1 for x in positions):
                raise RuntimeError("Progress indicator still visible while scrolling")
            distance = offsets[-1] - offsets[0]
            if abs(distance - 1600 * (times[-1] - times[0])) > 100:
                raise RuntimeError(f"Unexpected scroll distance {distance}")
            result["travel_px"] = round(distance, 1)
        elif any(offsets) or min(positions) < 0 or max(positions) - min(positions) < 540:
            raise RuntimeError("Progress indicator failed to traverse the header")
        else:
            result["span_px"] = round(max(positions) - min(positions), 1)


def run(exe, mode, first, package, board, pci, trial):
    phases = ["idle", first, "animate" if first == "scroll" else "scroll"]
    with subprocess.Popen([exe], cwd=exe.parent, env=dict(os.environ, RUNE_CPU_FIRST=mode),
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, text=True) as child:
        try:
            time.sleep(3)
            hwnd = find_window(child.pid)
            # Raise only this disposable app. A covered Rune window suspends drawing.
            if not hwnd or not user.SetWindowPos(w.HWND(hwnd), w.HWND(-1), 40, 40, 0, 0, 0x11):
                raise RuntimeError("Could not place the benchmark window on the primary display")
            time.sleep(.3)
            if not displayed(hwnd):
                raise RuntimeError("Expected the reading list at 100% desktop scaling")
            process = psutil.Process(child.pid)
            child.stdin.write(first + "\n")
            child.stdin.flush()
            # Don't hang if the ordinary app was passed instead of the instrumented one.
            response = []
            reader = threading.Thread(target=lambda: response.append(child.stdout.readline().strip()),
                                      daemon=True)
            reader.start()
            reader.join(timeout=5)
            if response != ["ready"]:
                raise RuntimeError("Build the motion.rs entry point first")
            clock = time.perf_counter()
            stats = {name: measure(process, clock + i * 7 + 1.5, package, board)
                     for i, name in enumerate(phases)}
            user.PostMessageW(hwnd, 0x10, 0, 0)
            trace, log = child.communicate(timeout=10)
        finally:
            if child.poll() is None:
                child.terminate()
    if child.returncode:
        raise RuntimeError(f"Motion app exited with {child.returncode}")
    if board and mode == "auto" and pci.lower() not in log.lower():
        raise RuntimeError("Board address does not match Rune's GPU log")
    (OUTPUT / f"motion-{trial}-{mode}.txt").write_text(trace, encoding="utf-8")
    analyze(trace, mode, phases, stats)
    return stats


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("--cpu-package", help="Windows Energy Meter channel, e.g. RAPL_Package0_PKG")
    parser.add_argument("--gpu-pci", help="NVIDIA bus address as logged by Rune, e.g. 0000:06:00.0")
    args = parser.parse_args()
    exe = args.exe.resolve(strict=True)
    OUTPUT.mkdir(exist_ok=True)
    runs = []
    with contextlib.ExitStack() as stack:
        package = EnergyMeter(args.cpu_package) if args.cpu_package else None
        if package:
            stack.callback(package.close)
        board = NvidiaBoard(args.gpu_pci) if args.gpu_pci else None
        if board:
            stack.callback(board.close)
        for trial in range(4):
            first = "scroll" if trial in (0, 3) else "animate"
            for mode in (("auto", "only") if trial % 2 else ("only", "auto")):
                stats = run(exe, mode, first, package, board, args.gpu_pci, trial)
                print(trial, mode, stats, flush=True)
                runs.append(dict(mode=mode, first=first, **stats))
    out = OUTPUT / "comparison-motion.json"
    out.write_text(json.dumps(runs, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
