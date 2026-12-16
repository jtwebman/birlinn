"""Compare CPU painting stages, checking the frame pixels across builds."""
from pathlib import Path
from statistics import median
import argparse
import json
import subprocess

METRICS = "total update masks bin hash plan move raster dirty tiles binned instances".split()
CASES = [(680, 760, 27), (680, 760, 64), (680, 760, 160), (1366, 900, 64),
         (1366, 900, 160), (1920, 1080, 96), (1920, 1080, 160), (2560, 1440, 64),
         (3840, 2160, 320), (1366, 900, 0), (2560, 1440, 0)]


def measure(exe, case, threads, count, verify):
    args = [exe, str(threads), *map(str, case), str(count), str(int(verify))]
    lines = subprocess.check_output(args, timeout=60, text=True).splitlines()
    tag, digest = lines[0].split()
    if tag != "work" or len(lines) != count + 2:
        raise ValueError("Incomplete frame sample")
    records = [list(map(int, s.split())) for s in lines[1:]]
    first = records.pop(0)[0]
    columns = list(zip(*records, strict=True))
    p95 = sorted(columns[0])[(95 * count + 99) // 100 - 1]
    return dict(digest=digest, first=first, p95=p95, **dict(zip(METRICS, map(median, columns), strict=True)))


def compare_windows(args):
    from paint_window import trial

    cases = [(680, 760, 64), (1366, 900, 64), (1366, 900, 160),
             (1920, 1080, 96), (2560, 1440, 64)]
    if args.fixed_size:
        cases = [(1366, 900, px) for px in (27, 64, 160, 192)]
    builds = [("base", args.reference.resolve()), ("trial", args.candidate.resolve())]
    hashes = {}
    with args.output.open("x", encoding="utf8") as f:
        for r in range(args.rounds):
            for name, exe in (builds if r % 2 == 0 else builds[::-1]):
                order = cases[r % len(cases):] + cases[:r % len(cases)] if args.fixed_size else cases
                for result in trial(exe, None, order):
                    size = (result["width"], result["height"])
                    if hashes.setdefault(size, result["after"]) != result["after"]:
                        raise RuntimeError(f"Pixels differ between builds at {size}")
                    print(json.dumps(dict(result, repeat=r, build=name)), file=f, flush=True)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("reference", type=Path)
    cli.add_argument("candidate", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--reference-threads", type=int, default=12)
    cli.add_argument("--candidate-threads", type=int, default=12)
    cli.add_argument("--rounds", type=int, default=6)
    cli.add_argument("--windowed", action="store_true", help="compare two builds with the default Windows pool using paint_window executables")
    cli.add_argument("--fixed-size", action="store_true", help="rotate four scroll steps in a 1366 x 900 window")
    args = cli.parse_args()
    if args.fixed_size and not args.windowed:
        cli.error("--fixed-size requires --windowed")
    if args.rounds < 1:
        cli.error("Use a positive number of rounds")
    if args.windowed:
        if not __debug__ or args.reference_threads != 12 or args.candidate_threads != 12:
            cli.error("Live comparisons require assertions enabled and the platform's default pool")
        compare_windows(args)
        return
    builds = [("base", args.reference.resolve(), args.reference_threads),
              ("trial", args.candidate.resolve(), args.candidate_threads)]
    with args.output.open("x", encoding="utf8") as f:
        for case in CASES:
            digests = {measure(exe, case, n, 16, True)["digest"] for _, exe, n in builds}
            if len(digests) != 1:
                raise RuntimeError(f"Verification pixels differ at {case}")
            changes = []
            for r in range(args.rounds):
                runs = {name: measure(exe, case, n, 100 if case[2] else 40, False)
                        for name, exe, n in (builds if r % 2 == 0 else builds[::-1])}
                a, b = runs["base"], runs["trial"]
                if a["digest"] != b["digest"]:
                    raise RuntimeError(f"Timed pixels differ at {case}")
                changes.append(100 * (1 - b["total"] / a["total"]))
                print(json.dumps(dict(case=case, repeat=r, verify=next(iter(digests)), **runs)), file=f, flush=True)
            print(case, f"{median(changes):+.1f}% median frame time saved", flush=True)


if __name__ == "__main__":
    main()
