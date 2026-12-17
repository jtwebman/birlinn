"""Compare visible reading-list windows on an unobscured Windows desktop."""
import argparse
import ctypes as c
from ctypes import wintypes as w
import json
from pathlib import Path
import statistics
import subprocess
import time

import psutil

user = c.WinDLL("user32")
gdi = c.WinDLL("gdi32")
dwm = c.WinDLL("dwmapi")
dwm.DwmGetWindowAttribute.argtypes = [w.HWND, w.DWORD, c.c_void_p, w.DWORD]
dwm.DwmGetWindowAttribute.restype = c.HRESULT
user.SetProcessDPIAware()
user.GetDC.restype = w.HDC
gdi.CreateCompatibleDC.restype = w.HDC
gdi.CreateCompatibleBitmap.restype = w.HBITMAP
gdi.SelectObject.restype = w.HANDLE
gdi.GetPixel.argtypes = [w.HDC, c.c_int, c.c_int]
gdi.GetPixel.restype = w.DWORD
user.ReleaseDC.argtypes = [w.HWND, w.HDC]
callback = c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)


def find_window(pid):
    handles = []

    @callback
    def visit(hwnd, _):
        owner = w.DWORD()
        user.GetWindowThreadProcessId(hwnd, c.byref(owner))
        rect = w.RECT()
        if owner.value == pid and user.IsWindowVisible(hwnd) and user.GetClientRect(hwnd, c.byref(rect)):
            if rect.right >= 400 and rect.bottom >= 400:
                handles.append(hwnd)
                return False
        return True

    user.EnumWindows(visit, 0)
    return handles[0] if handles else None


def displayed(hwnd):
    # PrintWindow sends work to the app. Polling a cloaked window can delay its
    # first frame, and its pixels cannot be on screen yet. DWMWA_CLOAKED = 14.
    cloaked = w.DWORD()
    dwm.DwmGetWindowAttribute(hwnd, 14, c.byref(cloaked), c.sizeof(cloaked))
    if cloaked.value:
        return False
    # PW_CLIENTONLY | PW_RENDERFULLCONTENT. Sample only the app, even when occluded.
    scale = user.GetDpiForWindow(hwnd) / 96
    rect = w.RECT()
    user.GetClientRect(hwnd, c.byref(rect))
    src = w.HDC(user.GetDC(hwnd))
    dc = w.HDC(gdi.CreateCompatibleDC(src))
    bitmap = w.HBITMAP(gdi.CreateCompatibleBitmap(src, rect.right, rect.bottom))
    old = w.HANDLE(gdi.SelectObject(dc, bitmap))
    try:
        if not user.PrintWindow(hwnd, dc, 3):
            return False
        for x, y, rgb in [(62, 154, (7, 89, 79)), (49, 292, (147, 72, 57))]:
            pixel = gdi.GetPixel(dc, round(x * scale), round(y * scale))
            if any(abs((pixel >> (8 * n) & 255) - color) > 10 for n, color in enumerate(rgb)):
                return False
        return True
    finally:
        gdi.SelectObject(dc, old)
        gdi.DeleteObject(bitmap)
        gdi.DeleteDC(dc)
        user.ReleaseDC(hwnd, src)


def launch(exe):
    start = time.perf_counter()
    command = [exe]
    if exe.name == "electron.exe":
        command += ["--disable-backgrounding-occluded-windows", "--disable-features=CalculateNativeWinOcclusion"]
    child = subprocess.Popen(command, cwd=exe.parent, stdout=subprocess.DEVNULL)
    hwnd = None
    try:
        while time.perf_counter() - start < 15:
            if child.poll() is not None:
                raise RuntimeError(f"{exe.name} exited before displaying the list")
            if not hwnd:
                hwnd = find_window(child.pid)
                if hwnd:
                    window_ms = round((time.perf_counter() - start) * 1000, 2)
            if hwnd and displayed(hwnd):
                break
            time.sleep(0.005)
        else:
            raise RuntimeError(f"Cannot see {exe.name}. Keep the whole window visible at default zoom.")
        elapsed = round((time.perf_counter() - start) * 1000, 2)
        time.sleep(3)
        parent = psutil.Process(child.pid)
        processes = [parent, *parent.children(recursive=True)]
        private = sum(p.memory_info().private for p in processes)
        return dict(window_ms=window_ms, visible_ms=elapsed, private_bytes=private, processes=len(processes))
    finally:
        if child.poll() is None:
            if hwnd:
                user.PostMessageW(hwnd, 0x10, 0, 0)  # WM_CLOSE
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                child.terminate()
                child.wait()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--birlinn", required=True, type=Path)
    for name in ("electron", "flutter", "tauri", "win32", "wpf", "birlinn-before", "compact", "full-lto"):
        parser.add_argument("--" + name, type=Path)
    args = parser.parse_args()
    apps = {k: v.resolve(strict=True) for k, v in vars(args).items() if v}
    if len(apps) < 2:
        parser.error("Choose at least one other app or --compact for a release comparison")
    results = {}
    for name, exe in apps.items():
        files = exe.parent.rglob("*") if name in ("electron", "flutter", "wpf") else [exe]
        results[name] = dict(bytes=sum(p.stat().st_size for p in files if p.is_file()), launches=[])
        print("Priming", name, launch(exe), flush=True)
    order = list(apps)
    for i in range(2 * len(order)):
        sequence = order if i < len(order) else order[::-1]
        offset = i % len(order)
        for name in sequence[offset:] + sequence[:offset]:
            sample = launch(apps[name])
            print(name, sample, flush=True)
            results[name]["launches"].append(sample)
    for result in results.values():
        for metric in ["window_ms", "visible_ms", "private_bytes"]:
            result["median_" + metric] = statistics.median(r[metric] for r in result["launches"])
    out = Path(__file__).resolve().parents[1] / "target/comparison-windows.json"
    out.parent.mkdir(exist_ok=True)
    out.write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
