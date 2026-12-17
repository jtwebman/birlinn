"""Check the single-label fixtures inside the private Xvfb display in label.Dockerfile."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import statistics
import subprocess
import time

from PIL import Image, ImageChops, ImageGrab


def label_bounds(frame):
    """Reject blank, clipped and unexpectedly full frames in this single-line fixture."""
    background = frame.getpixel((frame.width - 1, frame.height - 1))
    bounds = ImageChops.difference(frame, Image.new(frame.mode, frame.size, background)).getbbox()
    if bounds:
        x, y, right, bottom = bounds
        if x < 8 and y < 16 and 50 <= right <= 140 and 8 <= bottom - y <= 36:
            return bounds
    return None


def capture(width, height):
    return ImageGrab.grab(bbox=(0, 0, width, height), xdisplay=os.environ["DISPLAY"])


def xdo(*args):
    return subprocess.check_output(["xdotool", *map(str, args)], text=True, timeout=5).strip()


def trial(exe):
    # Xvfb has no window manager. The one client opens at the origin.
    if label_bounds(capture(160, 60)):
        raise RuntimeError("Previous label still visible")
    start = time.monotonic()
    child = subprocess.Popen([exe], stdout=subprocess.DEVNULL)
    try:
        while not label_bounds(capture(160, 60)):
            if child.poll() is not None or time.monotonic() - start > 10:
                raise RuntimeError(f"{exe.name} did not display the label (exit {child.poll()})")
            time.sleep(0.005)
        visible_ms = round((time.monotonic() - start) * 1000, 2)
        window, = xdo("search", "--onlyvisible", "--name", "^currentbooks$").splitlines()
        frames = []
        initial_label = None
        for i, (width, height) in enumerate([(680, 760), (960, 820), (680, 760)]):
            if i:
                xdo("windowsize", "--sync", window, width, height)
            geometry = dict(line.split("=", 1) for line in
                            xdo("getwindowgeometry", "--shell", window).splitlines())
            if [int(geometry[k]) for k in ("X", "Y", "WIDTH", "HEIGHT")] != [0, 0, width, height]:
                raise RuntimeError(f"Unexpected client geometry {geometry}")
            time.sleep(0.25)
            frame = capture(width, height)
            bounds = label_bounds(frame)
            if child.poll() is not None or not bounds:
                raise RuntimeError(f"{exe.name} lost the label at {width}x{height}")
            label = frame.crop((0, 0, 160, 60)).tobytes()
            if i == 0:
                initial_label = label
            elif initial_label != label:
                raise RuntimeError(f"{exe.name} changed the label at {width}x{height}")
            frames.append([width, height, list(bounds), hashlib.sha256(frame.tobytes()).hexdigest()])
        if frames[0] != frames[2]:
            raise RuntimeError(f"{exe.name} changed its label after resize")
        return visible_ms, frames
    finally:
        if child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=3)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()


def measure(paths, rounds):
    results = {}
    for path in paths:
        _, frames = trial(path)
        results[path.name] = dict(bytes=path.stat().st_size, frames=frames, visible_ms=[])
    for i in range(rounds):
        # Alternate pairs and rotate larger groups through every position.
        offset = (i // 2) % len(paths) if len(paths) > 2 else 0
        order = paths[offset:] + paths[:offset]
        for path in order if i % 2 == 0 else reversed(order):
            elapsed, frames = trial(path)
            row = results[path.name]
            if row["frames"] != frames:
                raise RuntimeError(f"Unstable pixels for {path.name}")
            row["visible_ms"].append(elapsed)
    for row in results.values():
        row["median_visible_ms"] = round(statistics.median(row["visible_ms"]), 3)
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("builds", nargs="+", type=Path)
    parser.add_argument("--rounds", type=int, default=6)
    args = parser.parse_args()
    if args.rounds < 1 or len(set(p.name for p in args.builds)) != len(args.builds):
        parser.error("Use positive rounds and distinct executable names")
    print(json.dumps(measure([p.resolve() for p in args.builds], args.rounds), indent=2))


if __name__ == "__main__":
    main()
