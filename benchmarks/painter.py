"""Compare Rune CPU painter thread counts with a full-frame pixel check."""

import argparse
import hashlib
import json
import math
import os
import subprocess
import time
from collections import defaultdict
from datetime import datetime, timedelta
from pathlib import Path
from random import Random
from statistics import median

SIZES = [(680, 760), (390, 844), (1366, 900), (1920, 1080), (2560, 1440)]
STEPS = [27, 160, 4]
COUNTS = [12, 1, 2, 3, 4, 5, 6, 8, 10]
METRICS = ["first", "paint", "p95_paint", "total", "p95", "late", "peak"]


def run(app, threads, shape, frames, verify):
    cmd = [str(app), *map(str, [threads, *shape, frames, int(verify)])]
    proc = subprocess.run(cmd, check=False, timeout=50, capture_output=True, text=True)
    if proc.returncode:
        raise RuntimeError(f"{proc.returncode} {proc.stderr[-800:]}")
    (line,) = [line for line in proc.stdout.splitlines() if line.startswith("trial ")]
    parts = line.split()
    values = dict(zip(METRICS, map(int, parts[1:-1]), strict=True))
    if values["peak"] != (frames // 2) * shape[-1]:
        raise ValueError("Incorrect peak scroll offset")
    return {**values, "pixels": parts[-1]}


def summary(scores, metrics, failed, count, deadline, status):
    noun = "group" if count == 1 else "groups"
    lines = [
        "# Rune CPU painter trials",
        "",
        f"{status} as of {datetime.now().astimezone().isoformat(timespec='seconds')}.",
        f"Local stop time {deadline.isoformat(timespec='minutes')}. Completed {count} paired {noun}.",
        f"Rejected groups {failed}. See trials.jsonl and errors.jsonl for details.",
        "",
        "The Rust reading list scrolls down and back without a desktop window. Times include the runtime and CPU drawing. They exclude OS input, display and presentation. Each candidate must match the 12-thread reference on every verification frame. The time measurements hash only the first, middle and last frames outside the timer.",
        "",
        "Choices are exploratory. After the first three rounds per workload the runner retests the leaders, nearby counts and a rotating challenger against 12 threads. Every fifth round after the first retries all initial counts. Each comparison uses the reference from its own group. Verify promising results in the full app before shipping.",
        "",
        "| Window | Step in px | Threads incl. caller | Pairs | Median frame ms | Median p95 ms | Median frame change | p95 change |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    best = {}
    for shape, values in sorted(scores.items()):
        ranked = sorted(values, key=lambda c: median(values[c]))
        eligible = [c for c in ranked if len(values[c]) >= 3]
        if eligible:
            best[str(shape)] = eligible[0]
        for c in ranked:
            data = metrics[(shape, c)]
            m, p, mt, pt = (median(col) for col in zip(*data))
            w, h, step = shape
            lines.append(
                f"| {w} × {h} | {step} | {c} | {len(data)} | {m / 1e6:.3f} | {p / 1e6:.3f} | {mt - 1:+.1%} | {pt - 1:+.1%} |"
            )
    return "\n".join(lines) + "\n", best


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("out", type=Path)
    end = parser.add_mutually_exclusive_group(required=True)
    end.add_argument(
        "--until", type=datetime.fromisoformat, help="ISO stop time, local unless an offset is provided"
    )
    end.add_argument("--minutes", type=int, help="Run for at most this many minutes")
    parser.add_argument("--interval", type=float, default=45.0, help="Minimum seconds between groups")
    parser.add_argument("--limit", type=int, default=1000)
    args = parser.parse_args()
    app = args.exe.resolve(strict=True)
    if args.interval < 0 or not math.isfinite(args.interval) or args.limit < 1:
        parser.error("Use a nonnegative interval and a positive group limit")
    now = datetime.now().astimezone()
    deadline = args.until.astimezone() if args.until else now + timedelta(minutes=args.minutes)
    if deadline <= now:
        parser.error("Choose a future stop time or a positive duration")
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    digest = hashlib.sha256(app.read_bytes()).hexdigest()
    (out / "run.json").write_text(
        json.dumps(
            {
                "pid": os.getpid(),
                "sha256": digest,
                "started": datetime.now().astimezone().isoformat(),
                "until": deadline.isoformat(),
                "interval": args.interval,
                "limit": args.limit,
            },
            indent=2,
        )
    )
    rng = Random(20261216)
    scores = defaultdict(lambda: defaultdict(list))
    metrics = defaultdict(list)
    rounds = defaultdict(int)
    failed = count = consecutive = 0
    stop = out / "STOP"

    def done():
        return time.time() >= deadline.timestamp() - 5 or stop.exists() or count >= args.limit

    def publish(status):
        report, leaders = summary(scores, metrics, failed, count, deadline, status)
        for name, value in [("report.md", report), ("leaders.json", json.dumps(leaders, indent=2))]:
            tmp = out / (name + ".tmp")
            tmp.write_text(value, encoding="utf-8")
            tmp.replace(out / name)

    publish("Running")
    try:
        while not done() and consecutive < 4:
            cases = [(w, h, s) for s in STEPS for w, h in SIZES]
            if count:
                rng.shuffle(cases)
            for shape in cases:
                if done() or consecutive >= 4:
                    break
                start = time.monotonic()
                attempt = rounds[shape]
                order = COUNTS[:]
                if attempt >= 3 and attempt % 5:
                    leaders = sorted(scores[shape], key=lambda c: median(scores[shape][c]))[:3]
                    pick = leaders[0]
                    order = sorted(
                        {12, *leaders, max(1, pick - 1), min(12, pick + 1), 1 + attempt % 11}
                    )
                rng.shuffle(order)
                try:
                    if hashlib.sha256(app.read_bytes()).hexdigest() != digest:
                        raise RuntimeError("Benchmark executable changed")
                    # Hash every pixel of every verification frame before collecting timings.
                    verification = {}
                    for c in order:
                        if done():
                            break
                        verification[c] = run(app, c, shape, 32, True)["pixels"]
                    if len(verification) != len(order):
                        break
                    if len(set(verification.values())) != 1:
                        raise ValueError(f"Verification mismatch {verification}")
                    group = {}
                    for c in order:
                        if done():
                            break
                        group[c] = run(app, c, shape, 150, False)
                    if len(group) < len(order):
                        break
                    ref = group[12]
                    if any(r["pixels"] != ref["pixels"] for r in group.values()):
                        raise ValueError("Timing pixel mismatch")
                    row = {
                        "at": datetime.now().astimezone().isoformat(),
                        "shape": shape,
                        "round": attempt,
                        "check": verification[12],
                        "samples": group,
                    }
                    with (out / "trials.jsonl").open("a", encoding="utf-8") as f:
                        print(json.dumps(row), file=f)
                    for c, sample in group.items():
                        m = sample["total"] / ref["total"]
                        p = sample["p95"] / ref["p95"]
                        scores[shape][c].append(math.sqrt(m * p))
                        metrics[(shape, c)].append((sample["total"], sample["p95"], m, p))
                    rounds[shape] += 1
                    count += 1
                    consecutive = 0
                    print(datetime.now(), shape, count, "OK", flush=True)
                except (subprocess.TimeoutExpired, ValueError, RuntimeError, OSError) as e:
                    failed += 1
                    consecutive += 1
                    with (out / "errors.jsonl").open("a", encoding="utf-8") as f:
                        print(json.dumps({"shape": shape, "error": str(e)}), file=f)
                    print(datetime.now(), shape, str(e), flush=True)
                publish("Running")
                while not done() and time.monotonic() - start < args.interval and consecutive < 4:
                    time.sleep(1)
    finally:
        publish(
            "Stopped after repeated errors"
            if consecutive >= 4
            else "Stopped early"
            if stop.exists() or (count < args.limit and time.time() < deadline.timestamp() - 5)
            else "Finished"
        )
    if consecutive >= 4:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
