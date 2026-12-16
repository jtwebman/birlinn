"""Compare file sections, launch milestones and memory for two Windows reading-list builds."""
import argparse
import json
from pathlib import Path
from statistics import median

from profile_windows import measure
from sizes import code_estimate, sections


def inspect_build(directory):
    data, length = sections(directory / "currentbooks.exe")
    data.update(code_estimate(directory / "app.map", length))
    data["profile_bytes"] = (directory / "profile.exe").stat().st_size
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--rounds", type=int, default=8)
    args = parser.parse_args()
    if args.rounds < 1 or args.output.exists():
        parser.error("Use a positive round count and a new output file")
    builds = dict(base=args.reference.resolve(), trial=args.candidate.resolve())
    sizes = {name: inspect_build(folder) for name, folder in builds.items()}
    pairs = []
    for i in range(args.rounds + 1):
        pair = {}
        for name in (builds if i % 2 == 0 else reversed(builds)):
            marks, private = measure(builds[name] / "profile.exe", "only")
            pair[name] = dict(marks_ms=marks, private_bytes=private)
            print(i or "prime", name, marks["frame.first.presented"], private, flush=True)
        if i:
            pairs.append(pair)
    results = dict(sizes=sizes, pairs=pairs)
    with args.output.open("x", encoding="utf8") as out:
        json.dump(results, out, indent=2)
        out.write("\n")
    for name in builds:
        samples = [pair[name] for pair in pairs]
        print(name, "EXE bytes", sizes[name]["bytes"],
              "first present ms", median(s["marks_ms"]["frame.first.presented"] for s in samples),
              "private bytes", median(s["private_bytes"] for s in samples))


if __name__ == "__main__":
    main()
