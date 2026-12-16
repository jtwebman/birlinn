"""Build and compare the same Rust search code with different compiler settings."""
import argparse
import json
import os
from pathlib import Path
import statistics
import subprocess

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target" / "compiler"
OPTIONS = {
    "release": ["-O"],
    "overflow": ["-O", "-Coverflow-checks=yes"],
    "level2": ["-Copt-level=2"],
    "host": ["-O", "-Ctarget-cpu=native"],
    "full_lto": ["-O", "-Clto=fat", "-Ccodegen-units=1"],
    "compact": ["-Copt-level=s", "-Clto=fat", "-Ccodegen-units=1"],
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cpu", type=int, help="Pin the timed runs to one logical CPU using psutil")
    args = parser.parse_args()
    OUT.mkdir(parents=True, exist_ok=True)
    version = subprocess.check_output(["rustc", "--version"], text=True).strip()
    paths = {}
    for name, flags in OPTIONS.items():
        paths[name] = OUT / (name + (".exe" if os.name == "nt" else ""))
        subprocess.run([
            "rustc", "--edition=2024", ROOT / "benchmarks/search.rs",
            "--cfg", 'feature="sample-library"', *flags, "-o", paths[name],
        ], check=True)

    if args.cpu is not None:
        import psutil

        # Children inherit the runner's affinity. Leave compilation unrestricted.
        psutil.Process().cpu_affinity([args.cpu])

    results = {name: {"flags": flags, "ns_per_search": []} for name, flags in OPTIONS.items()}
    for order in (list(paths), list(reversed(paths))):
        for offset in range(len(order)):
            for name in order[offset:] + order[:offset]:
                ns = int(subprocess.check_output([paths[name]]))
                results[name]["ns_per_search"].append(ns)
    for name, row in results.items():
        row["median_ns"] = statistics.median(row["ns_per_search"])
        print(f"{name:12} {row['median_ns'] / 1000:7.1f} us/search")
    data = {"rustc": version, "cpu": args.cpu, "results": results}
    output = "search.json" if args.cpu is None else f"search-cpu{args.cpu}.json"
    (OUT / output).write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
