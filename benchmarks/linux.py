"""Compare X11 reading lists in a private 680 x 760 Xvfb display."""
import argparse
import ctypes as ct
import hashlib
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
from tempfile import TemporaryDirectory
import time


class Screen:
    def __init__(self):
        xlib = ct.CDLL("libX11.so.6")
        ptr, ul, i = ct.c_void_p, ct.c_ulong, ct.c_int

        def function(name, result, *args):
            fn = getattr(xlib, name)
            fn.restype, fn.argtypes = result, args
            return fn

        self.display = function("XOpenDisplay", ptr, ct.c_char_p)(None)
        if not self.display:
            raise RuntimeError("Cannot open the private X11 display")
        self.root = function("XDefaultRootWindow", ul, ptr)(self.display)
        self.image = function("XGetImage", ptr, ptr, ul, i, i, ct.c_uint, ct.c_uint, ul, i)
        self.pixel = function("XGetPixel", ul, ptr, i, i)
        self.drop = function("XDestroyImage", i, ptr)
        self.clear = function("XClearWindow", i, ptr, ul)

    def matches(self, x, y, rgb):
        buf = self.image(self.display, self.root, x, y, 1, 1, ct.c_ulong(-1), 2)
        if not buf:
            return False
        try:
            pixel = self.pixel(buf, 0, 0)
            return all(abs(((pixel >> shift) & 255) - c) <= 10 for shift, c in zip((16, 8, 0), rgb))
        finally:
            self.drop(buf)

    def displayed(self):
        return self.matches(62, 154, (7, 89, 79)) and self.matches(49, 292, (147, 72, 57))


def process_memory(pid):
    pending, seen, sizes = [pid], set(), []
    while pending:
        child = pending.pop()
        if child in seen:
            continue
        seen.add(child)
        proc = Path(f"/proc/{child}")
        try:
            for file in (proc / "task").glob("*/children"):
                pending.extend(map(int, file.read_text().split()))
            rows = (proc / "smaps_rollup").read_text().splitlines()
            sizes.append(int(next(line.split()[1] for line in rows if line.startswith("Pss:"))))
        except FileNotFoundError:
            if child == pid:
                raise
    return sum(sizes), len(sizes)


def measure(screen, name, exe, cache):
    args = [exe]
    if name == "electron":
        args += ["--user-data-dir=" + cache, "--ozone-platform=x11"]
    screen.clear(screen.display, screen.root)
    if screen.displayed():
        raise RuntimeError("Previous list is still visible")
    start = time.monotonic()
    child = subprocess.Popen(args, cwd=exe.parent, start_new_session=True, stdout=subprocess.DEVNULL)
    try:
        while not screen.displayed():
            if child.poll() is not None or time.monotonic() - start > 15:
                raise RuntimeError("Missing reading list in " + name)
            time.sleep(.005)
        elapsed = round((time.monotonic() - start) * 1000, 2)
        time.sleep(3)
        if not screen.displayed():
            raise RuntimeError("Reading list disappeared in " + name)
        pss, n = process_memory(child.pid)
        return dict(visible_ms=elapsed, pss_kib=pss, processes=n)
    finally:
        if child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=4)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()
        time.sleep(.15)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    names = ("release", "thin", "full", "gtk", "flutter", "tauri", "electron")
    for name in names:
        parser.add_argument("--" + name, type=Path)
    args = parser.parse_args()
    apps = {n: p.resolve(strict=True) for n in names if (p := getattr(args, n))}
    if len(apps) < 2:
        parser.error("Supply at least two executables")
    if os.environ.get("BIRLINN_PRIVATE_DISPLAY") != "1":
        env = dict(os.environ, XDG_SESSION_TYPE="x11", GDK_BACKEND="x11", BIRLINN_PRIVATE_DISPLAY="1")
        for key in ("WAYLAND_DISPLAY", "RUNE_CPU_FIRST", "WGPU_ADAPTER_NAME", "GDK_SCALE", "GDK_DPI_SCALE"):
            env.pop(key, None)
        cmd = ["xvfb-run", "-a", "-s", "-screen 0 680x760x24 -nolisten tcp -noreset"]
        return subprocess.run(cmd + [sys.executable, "-B", *sys.argv], env=env).returncode

    screen = Screen()
    data = dict(apps={}, launch_order=[], settle_s=3)
    with TemporaryDirectory() as cache:
        for name, exe in apps.items():
            files = exe.parent.rglob("*") if name in ("electron", "flutter") else [exe]
            size = sum(f.stat().st_size for f in files if f.is_file())
            data["apps"][name] = dict(bytes=size, sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),
                                      prime=measure(screen, name, exe, cache), launches=[])
        count = len(apps)
        # Rotate positions and balance which application runs immediately beforehand.
        steps = [0] + [(j + 1) // 2 if j % 2 else -j // 2 for j in range(1, count)]
        for r in range(count):
            order = [list(apps)[(r + j) % count] for j in steps]
            data["launch_order"].append(order)
            for name in order:
                a = data["apps"][name]
                sample = measure(screen, name, apps[name], cache)
                a["launches"].append(sample)
                print(r + 1, name, sample, flush=True)
                for k in ("visible_ms", "pss_kib"):
                    a["median_" + k] = statistics.median(s[k] for s in a["launches"])
                args.output.write_text(json.dumps(data, indent=2) + "\n", encoding="utf8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
