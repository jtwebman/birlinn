"""Compare the stock Windows reading list with independent, visually equivalent variants."""
import argparse
import hashlib
import json
from pathlib import Path
from statistics import median
import subprocess
import warnings

from paint_stages import CASES, measure as paint
from paint_window import trial
from profile_windows import measure as launch
from runtime_map import core_methods, linked_runtime
from sizes import code_estimate, sections
from windows import launch as visible_launch


def rotation(builds, repeat):
    # Rotate positions, reversing the second cycle.
    n = len(builds)
    order = list(builds) if (repeat // n) % 2 == 0 else list(reversed(builds))
    i = repeat % n
    return order[i:] + order[:i]


def profile(build):
    marks, private = launch(build / "profile.exe", "only")
    return dict(first_ms=marks["frame.first.presented"], ready_ms=marks["input.ready"],
                layout_ms=marks["frame.first.layout"] - marks["frame.first.begin"],
                private_bytes=private)


def allocations(exe):
    result = {}
    for line in subprocess.check_output([exe], text=True, timeout=30).splitlines():
        label, requests, allocated, freed, digest = line.split()
        result[label] = dict(requests=int(requests), allocated=int(allocated),
                             freed=int(freed), digest=digest)
    if list(result) != ["first", "read", "all", "unread", "restore"]:
        raise ValueError("Incomplete allocation data")
    return result


def compare(builds, output, mode, rustfilt, methods=None):
    # Builds sharing a Cargo target directory and package name can reuse a stale
    # executable. Record the identity of the exact file used for every sample.
    filenames = dict(code="currentbooks", link="currentbooks", visible="currentbooks",
                     launch="profile", live="paint_window", paint="paint_stages", heap="runtime_heap")
    digests = {name: hashlib.sha256((build / (filenames[mode] + ".exe")).read_bytes()).hexdigest()
               for name, build in builds.items()}
    if len(set(digests.values())) != len(builds):
        warnings.warn("Identical executables detected. Confirm the comparison is intentional.")
    reference = {}

    def check(key, digest):
        if reference.setdefault(key, digest) != digest:
            raise RuntimeError(f"Image mismatch at {key} for {name}")

    with output.open("x", encoding="utf8") as out:
        def save(**data):
            print(json.dumps(dict(build=name, sha256=digests[name], **data)), file=out, flush=True)

        if mode in ("code", "link"):
            estimate = linked_runtime if mode == "link" else code_estimate
            for name, build in builds.items():
                data, length = sections(build / "currentbooks.exe")
                save(**data, **estimate(build / "app.map", length, rustfilt, methods))
        elif mode == "heap":
            for r in range(len(builds)):
                for name in rotation(builds, r):
                    samples = allocations(builds[name] / "runtime_heap.exe")
                    for label, sample in samples.items():
                        check(label, sample["digest"])
                    save(repeat=r, samples=samples)
        elif mode in ("launch", "visible"):
            def measure(build):
                if mode == "visible":
                    return visible_launch(build / "currentbooks.exe")
                return profile(build)

            timing = "visible_ms" if mode == "visible" else "first_ms"
            for build in builds.values():
                measure(build)
            for r in range(2 * len(builds)):
                for name in rotation(builds, r):
                    sample = measure(builds[name])
                    save(repeat=r, **sample)
                    print(r, name, sample[timing], sample["private_bytes"], flush=True)
        elif mode == "paint":
            for case in CASES:
                count = 100 if case[2] else 40
                for name, build in builds.items():
                    digest = paint(build / "paint_stages.exe", case, 12, count, True)["digest"]
                    check(case, digest)
                for r in range(len(builds)):
                    for name in rotation(builds, r):
                        sample = paint(builds[name] / "paint_stages.exe", case, 12, count, False)
                        check((case, "timed"), sample["digest"])
                        save(repeat=r, case=case, all_pixels=reference[case], **sample)
                print(case, "verified", flush=True)
        elif mode == "live":
            for r in range(len(builds)):
                cases = [(1366, 900, px) for px in ([64, 160] if r % 2 == 0 else [160, 64])]
                for name in rotation(builds, r):
                    for result in trial(builds[name] / "paint_window.exe", None, cases):
                        check("top", result["after"])
                        frames = result["frames"]
                        work = sorted(round((float(f[3]) + float(f[4])) * 1e6) for f in frames)
                        gaps = [int(b[0]) - int(a[0]) for a, b in zip(frames, frames[1:])]
                        save(repeat=r, step=result["step"], top=result["after"], total=median(work),
                             p95=work[56], late=sum(gap > 25_000_000 for gap in gaps))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["code", "link", "heap", "launch", "visible", "paint", "live"])
    parser.add_argument("output", type=Path)
    parser.add_argument("builds", type=Path, nargs="+")
    parser.add_argument("--rustfilt", type=Path)
    parser.add_argument("--runtime-source", type=Path, help="Rune checkout for the RuntimeCore method index")
    args = parser.parse_args()
    if args.mode == "link" and not args.runtime_source:
        parser.error("link requires --runtime-source")
    if args.runtime_source and (args.mode not in ("code", "link") or not args.rustfilt):
        parser.error("--runtime-source requires code or link and --rustfilt")
    builds = {path.name: path.resolve(strict=True) for path in args.builds}
    if not __debug__ or len(builds) < 2 or len(builds) != len(args.builds):
        parser.error("Enable assertions and use at least two uniquely named build directories")
    methods = core_methods(args.runtime_source) if args.runtime_source else None
    compare(builds, args.output, args.mode, args.rustfilt, methods)


if __name__ == "__main__":
    main()
