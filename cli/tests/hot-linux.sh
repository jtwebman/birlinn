#!/usr/bin/env bash
# Exercise the actual desktop window. Always create a private X server for test input.
set -euo pipefail
unset WAYLAND_DISPLAY WAYLAND_SOCKET
export WINIT_UNIX_BACKEND=x11 XDG_SESSION_TYPE=x11 LIBGL_ALWAYS_SOFTWARE=1
exec xvfb-run -a python3 - <<'PY'
import ctypes as c
import os
from pathlib import Path
import re
import subprocess as sp
import tempfile
import time

def output(*args):
    return sp.check_output(args, timeout=10)

def find_window():
    tree = output("xwininfo", "-root", "-tree")
    found = re.search(rb'(0x[0-9a-f]+) "patch-check":', tree)
    return found[1].decode() if found else None

def click():
    x = c.CDLL("libX11.so.6")
    xt = c.CDLL("libXtst.so.6")
    x.XOpenDisplay.restype = c.c_void_p
    display = c.c_void_p(x.XOpenDisplay(None))
    assert display
    xt.XTestFakeMotionEvent(display, -1, 240, 218, 0)
    xt.XTestFakeButtonEvent(display, 1, 1, 60)
    xt.XTestFakeButtonEvent(display, 1, 0, 100)
    x.XSync(display, 0)
    x.XCloseDisplay(display)

def wait_for(test, seconds, message):
    limit = time.monotonic() + seconds
    while time.monotonic() < limit:
        if process.poll() is not None:
            raise RuntimeError("birlinn dev exited early")
        result = test()
        if result:
            return result
        time.sleep(0.3)
    raise RuntimeError(message)

def frame():
    return output("import", "-silent", "-window", window, "-depth", "8", "rgb:-")

def color(pixels, expected):
    offset = 3 * (480 * 220 + 177)
    return pixels[offset:offset + 3] == bytes.fromhex(expected)

def counter():
    return frame()[:480 * 180 * 3]

with tempfile.TemporaryDirectory(prefix="birlinn-patch-") as folder:
    app = Path(folder) / "patch-check"
    sp.run(["birlinn", "new", app], check=True)
    process = sp.Popen(["birlinn", "dev", "linux", "--hot"], cwd=app,
                       stdin=sp.DEVNULL, start_new_session=True)
    try:
        window = wait_for(find_window, 1200, "no starter window")
        wait_for(lambda: color(frame(), "95e1cd"), 30, "missing original button")
        owner = output("xprop", "-id", window, "_NET_WM_PID")
        assert re.search(rb'= [0-9]+', owner)
        initial = counter()
        click()
        wait_for(lambda: counter() != initial, 5, "button did not increment counter")
        changed = counter()
        source = app / "src/ui/mod.rs"
        source.write_text(source.read_text().replace("#95e1cd", "#fed185"))
        wait_for(lambda: color(frame(), "fed185"), 60, "patch did not repaint the button")
        assert owner == output("xprop", "-id", window, "_NET_WM_PID"), "app restarted"
        assert counter() == changed, "counter reset during patch"
        click()
        wait_for(lambda: counter() != changed, 5, "patched app stopped responding")
        print("Hot patch repainted the existing window and preserved the counter.")
    finally:
        # Rune and dx can create separate process groups in our private session.
        sp.run(["pkill", "-TERM", "-s", str(process.pid)], check=False)
        process.wait(timeout=15)
PY
