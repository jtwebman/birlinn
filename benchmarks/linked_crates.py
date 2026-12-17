"""Break down ordinary Windows release files for the label and reading-list fixtures."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import re

from sizes import code_spans, demangled_spans, sections


FONT_CRATES = ("skrifa", "harfrust", "read_fonts", "font_types")
FONT_PATH = re.compile(r"\b(?:" + "|".join(FONT_CRATES) + r")::")


def unwind_sections(path):
    # MSVC places .xdata inside the larger .rdata section on Windows x64.
    sizes = Counter()
    with path.open(encoding="utf8", errors="replace") as lines:
        for line in lines:
            if "Publics by Value" in line:
                break
            fields = line.split()
            if len(fields) == 4 and fields[3] == "DATA" and fields[2] in (".xdata", ".pdata"):
                sizes[fields[2]] += int(fields[1].removesuffix("H"), 16)
    return dict(sizes)


def estimate(spans):
    """Charge each span to one object. Other metrics are overlapping views of the same code."""
    objects = Counter()
    cleanup = 0
    font_paths = 0
    for size, crate, name in spans:
        objects[crate] += size
        if name.startswith("?dtor$"):
            cleanup += size
        if FONT_PATH.search(name):
            font_paths += size
    if not objects["rune"] or not objects["rune_text"]:
        raise ValueError("Expected named Rune objects. Use a release without full LTO.")
    return dict(objects=dict(objects.most_common()),
                msvc_cleanup_bytes=cleanup,
                font_library_objects=sum(objects[k] for k in FONT_CRATES),
                font_library_symbol_references=font_paths)


def inspect(directory, rustfilt):
    exe = directory / "currentbooks.exe"
    path = directory / "app.map"
    data, length = sections(exe)
    symbols = demangled_spans(code_spans(path, length), rustfilt)
    estimates = estimate(symbols)
    return dict(**data, sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),
                unwind=unwind_sections(path), **estimates)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("builds", type=Path, nargs="+")
    parser.add_argument("--rustfilt", type=Path, required=True)
    args = parser.parse_args()
    if len({d.name for d in args.builds}) != len(args.builds):
        parser.error("Give each build directory a distinct name")
    result = {d.name: inspect(d, args.rustfilt) for d in args.builds}
    with args.output.open("x", encoding="utf8") as file:
        json.dump(result, file, indent=2)
        file.write("\n")


if __name__ == "__main__":
    main()
