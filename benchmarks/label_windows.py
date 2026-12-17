"""Check which Rune runtime survived full LTO in a Windows label executable."""
import argparse
import json
from pathlib import Path

from sizes import code_spans, demangled_spans, sections


RUNTIMES = {"full-runtime": "rune::runtime::", "flat-core": "rune::flat_core::"}
NAMES = (*RUNTIMES.values(), "rune::window::", "rune_window::",
         "rune_core::", "rune_gpu::", "rune_render::", "rune_text::", "handover", "reattach")


def measure(symbols, mode):
    # A single symbol can refer to multiple types. Never sum the groups.
    totals = dict.fromkeys(NAMES, 0)
    for length, _, symbol in symbols:
        for name in NAMES:
            if name in symbol:
                totals[name] += length
    expected = RUNTIMES[mode]
    if [name for name in RUNTIMES.values() if totals[name]] != [expected]:
        raise ValueError(f"Expected only {expected} in the label. Check feature unification and map.")
    return totals


def inspect(exe, rustfilt, mode):
    pe, length = sections(exe)
    spans = code_spans(exe.with_suffix(".map"), length)
    names = measure(demangled_spans(spans, rustfilt), mode)
    return dict(bytes=pe["bytes"], named_spans=names)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="Folder with each .exe and matching .map")
    parser.add_argument("--rustfilt", required=True, type=Path)
    args = parser.parse_args()
    print(json.dumps({mode: inspect(args.directory / f"{mode}.exe", args.rustfilt, mode)
                      for mode in RUNTIMES}, indent=2))
