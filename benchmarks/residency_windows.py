"""Sample Windows private bytes and Rune resource counters after repeated scrolls."""
import argparse
from ctypes import wintypes as w
import json
import os
from pathlib import Path
import queue
import subprocess
import threading
import time

import psutil

from windows import displayed, find_window, user


def response(child, tag):
    lines = queue.Queue()
    threading.Thread(target=lambda: lines.put(child.stdout.readline()), daemon=True).start()
    try:
        fields = lines.get(timeout=15).split()
    except queue.Empty as error:
        raise RuntimeError(f"Timed out waiting for {tag}. Keep the test app visible.") from error
    if not fields or fields[0] != tag:
        raise RuntimeError(f"Expected {tag} from the residency.rs entry point, got {fields!r}")
    return list(map(int, fields[1:]))


def run(exe, mode):
    env = os.environ.copy()
    env.pop("RUNE_CPU_FIRST", None)
    if mode != "default":
        env["RUNE_CPU_FIRST"] = mode
    with subprocess.Popen([exe], cwd=exe.parent, env=env, text=True,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
        try:
            count, data = response(child, "ready")
            time.sleep(3)
            hwnd = find_window(child.pid)
            if not hwnd or not user.SetWindowPos(w.HWND(hwnd), w.HWND(-1), 40, 40, 0, 0, 0x11):
                raise RuntimeError("Could not raise the test window")
            time.sleep(.3)
            if count != 10000 or not displayed(hwnd):
                raise RuntimeError("Expected the sample library at 100% desktop scaling")
            process = psutil.Process(child.pid)
            result = dict(initial_private_bytes=process.memory_info().private,
                          records_and_indices_bytes=data, cycles=[])
            for _ in range(5):
                child.stdin.write("scroll\n")
                child.stdin.flush()
                peak, allocated, used, textures, buffers = response(child, "top")
                if peak < 11500 or bool(textures + buffers) != (mode != "default"):
                    raise RuntimeError(f"Unexpected travel or GPU resources in {mode} mode")
                time.sleep(2)
                if not displayed(hwnd):
                    raise RuntimeError("Did not return to the first two rows")
                result["cycles"].append(dict(peak_offset_px=peak, cpu_atlas_bytes=allocated,
                                             cpu_atlas_used_bytes=used, gpu_texture_bytes=textures,
                                             gpu_buffer_bytes=buffers, private_bytes=process.memory_info().private))
            user.PostMessageW(hwnd, 0x10, 0, 0)
            if child.wait(timeout=5):
                raise RuntimeError("Test app failed")
            return result
        finally:
            if child.poll() is None:
                child.terminate()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    args = parser.parse_args()
    result = {}
    for mode in ("default", "auto", "off"):
        result[mode] = run(args.exe.resolve(), mode)
        samples = result[mode]["cycles"]
        print(mode, [round(s["private_bytes"] / 2**20, 2) for s in samples], flush=True)
    target = Path(__file__).resolve().parents[1] / "target" / "windows-residency.json"
    target.parent.mkdir(exist_ok=True)
    target.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
