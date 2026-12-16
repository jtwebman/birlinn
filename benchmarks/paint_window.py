"""Time visible, CPU-painted reading-list windows on a 100% scale Windows desktop."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import queue
from statistics import median
import subprocess
import threading
import time

from windows import c, w, user, gdi, find_window, displayed

gdi.SelectObject.argtypes = [w.HDC, w.HANDLE]
gdi.DeleteDC.argtypes = [w.HDC]
gdi.DeleteObject.argtypes = [w.HANDLE]
gdi.GetDIBits.argtypes = [w.HDC, w.HBITMAP, w.UINT, w.UINT, c.c_void_p, c.c_void_p, w.UINT]


def sample(hwnd):
    rect = w.RECT()
    assert user.GetClientRect(hwnd, c.byref(rect))
    width, height = rect.right, rect.bottom
    src = w.HDC(user.GetDC(hwnd))
    dc = w.HDC(gdi.CreateCompatibleDC(src))
    bitmap = w.HBITMAP(gdi.CreateCompatibleBitmap(src, width, height))
    try:
        old = gdi.SelectObject(dc, bitmap)
        ok = user.PrintWindow(hwnd, dc, 3)
        gdi.SelectObject(dc, old)
        assert ok
        info = (w.DWORD * 11)(40, width, -height, 0x200001)
        data = (c.c_ubyte * (width * height * 4))()
        assert gdi.GetDIBits(dc, bitmap, 0, height, data, info, 0) == height
        return width, height, hashlib.sha256(data).hexdigest()
    finally:
        gdi.DeleteObject(bitmap)
        gdi.DeleteDC(dc)
        user.ReleaseDC(hwnd, src)


def response(child, tag):
    lines = queue.Queue()
    threading.Thread(target=lambda: lines.put(child.stdout.readline()), daemon=True).start()
    fields = lines.get(timeout=12).split()
    if not fields or fields[0] != tag:
        raise RuntimeError(f"Expected {tag}, got {fields!r}")
    return fields[1:]


def trial(exe, threads, cases, *, trace=None):
    env = dict(os.environ, RUNE_CPU_FIRST="only")
    if trace is None:
        env.pop("BIRLINN_RUNTIME_TRACE", None)
    else:
        env["BIRLINN_RUNTIME_TRACE"] = str(trace.resolve())
    if threads is None:
        env.pop("BIRLINN_TRIAL_THREADS", None)
    else:
        env["BIRLINN_TRIAL_THREADS"] = str(threads)
    child = subprocess.Popen([exe], cwd=exe.parent, env=env, text=True,
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    hwnd = None
    try:
        if response(child, "ready") != ["10000"]:
            raise RuntimeError("Build with the sample-library feature")
        for _ in range(50):
            hwnd = find_window(child.pid)
            if hwnd and displayed(hwnd):
                break
            time.sleep(.1)
        else:
            raise RuntimeError("Cannot see the first two books")
        assert user.GetDpiForWindow(hwnd) == 96
        results = []
        for width, height, px in cases:
            outer, client = w.RECT(), w.RECT()
            assert user.GetWindowRect(hwnd, c.byref(outer))
            assert user.GetClientRect(hwnd, c.byref(client))
            dx = outer.right - outer.left - client.right
            dy = outer.bottom - outer.top - client.bottom
            assert user.SetWindowPos(w.HWND(hwnd), w.HWND(-1), 10, 5, width + dx, height + dy, 0x10)
            time.sleep(.35)
            before = sample(hwnd)
            assert before[:2] == (width, height), before
            child.stdin.write(f"{px}\n")
            child.stdin.flush()
            frames = [t.split(":") for t in response(child, "top")]
            assert len(frames) == 60
            for step, (_, _, offset, _, _) in enumerate(frames, 1):
                assert abs(float(offset) - min(step, 60 - step) * px) <= .5, (step, offset)
            times = [float(t[3]) + float(t[4]) for t in frames]
            time.sleep(.25)
            after = sample(hwnd)
            if before != after:
                raise RuntimeError(f"Pixels changed on return to the top at {width} x {height}")
            if int(frames[-1][0]) / 59e6 > 30:
                raise RuntimeError("Run on a visible 60 Hz or faster display without covering the window")
            print(threads, width, height, px, round(median(times), 3), round(sorted(times)[56], 3),
                  round(int(frames[-1][0]) / 59e6, 3), before[-1][:8], after[-1][:8], flush=True)
            results.append(dict(threads=threads, width=width, height=height, step=px,
                                before=before[2], after=after[2], frames=frames))
        user.PostMessageW(hwnd, 0x10, 0, 0)
        assert child.wait(timeout=5) == 0
        log = child.stderr.read()
        if threads is not None and f"trial-pool {threads} of 12" not in log:
            raise RuntimeError(log)
        return results
    finally:
        if child.poll() is None:
            child.terminate()
            child.wait()
        if child.returncode:
            print(child.stderr.read()[-1200:])


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--rounds", type=int, default=6)
    parser.add_argument("--smoke", action="store_true")
    args = parser.parse_args()
    cases = [(390, 844, 27), (680, 760, 27), (1366, 900, 160), (1920, 1080, 160), (2560, 1440, 160)]
    counts = [12] if args.smoke else [12, 1, 5, 2, 7, 3]
    print("Display", user.GetSystemMetrics(0), user.GetSystemMetrics(1))
    if not __debug__ or args.rounds <= 0:
        parser.error("Run Python with assertions enabled and use a positive number of rounds")
    reference = {}
    with args.output.open("x", encoding="utf8") as out:
        for r in range(1 if args.smoke else args.rounds):
            rotation = r % len(counts)
            for n in counts[rotation:] + counts[:rotation]:
                for row in trial(args.exe.resolve(), n, cases):
                    size = (row["width"], row["height"])
                    if reference.setdefault(size, row["after"]) != row["after"]:
                        raise RuntimeError(f"Pixels differed across thread counts at {size}")
                    print(json.dumps(dict(row, repeat=r)), file=out, flush=True)
