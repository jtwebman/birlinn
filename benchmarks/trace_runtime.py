"""Measure exclusive Rune runtime stage times in a separate Windows diagnostic run."""
import argparse
from collections import defaultdict
from pathlib import Path
from statistics import mean, median

STAGES = "view commit layout text paint apply other".split()
STEPS = (4, 27, 64, 160)


def summarize(path, rounds):
    samples = defaultdict(list)
    for line in path.read_text(encoding="utf8").splitlines():
        px, *row = map(int, line.split())
        if px not in STEPS or len(row) != len(STAGES) or sum(row) == 0 or min(row) < 0:
            raise ValueError(f"Invalid stage timings in {line!r}")
        samples[px].append(row)
    result = []
    for px in STEPS:
        rows = samples[px]
        if len(rows) != rounds * 60:
            raise ValueError(f"Missing or extra frames at {px} px. Check the paint_window build.")
        result.append(dict(step=px, frames=len(rows), commits=sum(row[1] > 0 for row in rows),
                           median_ns=median(map(sum, rows)),
                           mean_ns=dict(zip(STAGES, map(mean, zip(*rows, strict=True)), strict=True))))
    return result


def main():
    from paint_window import trial

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--rounds", type=int, default=4)
    args = parser.parse_args()
    if not __debug__ or args.rounds < 1:
        parser.error("Use a positive number of rounds and enable assertions")
    args.output.touch(exist_ok=False)
    hashes = set()
    for r in range(args.rounds):
        i = r % len(STEPS)
        order = [(1366, 900, px) for px in STEPS[i:] + STEPS[:i]]
        for result in trial(args.exe.resolve(), None, order, trace=args.output):
            hashes.update([result["before"], result["after"]])
            if len(hashes) != 1:
                raise RuntimeError("Top-of-list image changed")
    for row in summarize(args.output, args.rounds):
        print(row)


if __name__ == "__main__":
    main()
