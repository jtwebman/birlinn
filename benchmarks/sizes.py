"""Compare the files that ship in the Windows and single-ABI Android builds."""
import argparse
from collections import Counter
import json
import re
from pathlib import Path
import struct
import subprocess
import zipfile


def sections(path):
    data = path.read_bytes()
    pe = struct.unpack_from("<I", data, 60)[0]
    if data[pe:pe + 4] != b"PE\0\0":
        raise ValueError("Expected a Windows PE executable")
    count = struct.unpack_from("<H", data, pe + 6)[0]
    table = pe + 24 + struct.unpack_from("<H", data, pe + 20)[0]
    sizes = {}
    text_length = 0
    for i in range(count):
        name, virtual, _, raw = struct.unpack_from("<8sIII", data, table + i * 40)
        name = name.rstrip(b"\0").decode()
        sizes[name] = raw
        if name == ".text":
            text_length = virtual
    if not text_length:
        raise ValueError("Missing PE code section")
    sizes["headers_and_padding"] = len(data) - sum(sizes.values())
    return dict(bytes=len(data), file_sections=sizes), text_length


def object_crate(label):
    # ThinLTO emits linked objects such as
    # app.rune-<hash>.rune.<hash>-cgu.01.rcgu.o.rcgu.o instead of librune-<hash>:...
    match = re.match(r"^[\w-]+\.([\w]+)-[0-9a-f]{16}\.", label)
    if match:
        return match[1]
    archive = label.split(":")[0].removeprefix("lib")
    return archive.split("-")[0].split(".")[0]


def code_spans(path, text_length):
    # MSVC lists public and static symbols separately. Fold aliases at a given
    # address and assign padding up to the next address to the first object.
    symbols = {}
    section_end = 0
    with path.open(encoding="utf-8", errors="replace") as lines:
        for line in lines:
            if not line.startswith(" 0001:"):
                continue
            fields = line.split()
            offset = int(fields[0].split(":")[1], 16)
            if fields[-1] == "CODE":
                section_end = max(section_end, offset + int(fields[1].rstrip("H"), 16))
            elif " f " in line:
                crate = object_crate(fields[-1])
                symbols.setdefault(offset, (crate, fields[1]))
    if not symbols or section_end != text_length or max(symbols) >= text_length:
        raise ValueError("Expected the MSVC map from this exact release executable")
    offsets = sorted(symbols)
    for start, end in zip(offsets, offsets[1:] + [text_length]):
        crate, symbol = symbols[start]
        yield end - start, crate, symbol


def code_estimate(path, text_length, demangler=None, methods=None):
    totals = Counter()
    selected = []
    for size, crate, symbol in code_spans(path, text_length):
        totals[crate] += size
        if demangler and crate in ("rune", "rune_core"):
            selected.append((size, crate, symbol))
    family = sum(size for name, size in totals.items() if name == "rune" or name.startswith("rune_"))
    result = dict(rune_family=family, largest_objects=dict(totals.most_common(12)))
    if demangler:
        groups, runtime = rune_symbols(selected, demangler)
        result["rune_symbol_groups"] = groups
        if methods is not None:
            from runtime_map import summarize
            result["runtime_detail"] = summarize(runtime, methods)
    return result


def demangled_spans(spans, demangler):
    selected = [(size, crate, name.split(".llvm.")[0]) for size, crate, name in spans]
    if not selected:
        raise ValueError("No matching function symbols in this map.")
    payload = "".join(name + "\n" for _, _, name in selected)
    lines = subprocess.check_output([demangler], input=payload.encode("utf-8")).decode("utf-8")
    for (size, crate, _), symbol in zip(selected, lines.splitlines(), strict=True):
        yield size, crate, symbol


def rune_symbols(spans, demangler):
    # Rust v0 mangling can use backreferences for module paths. Match on demangled
    # names and restrict each group to its own archive to limit false positives.
    groups = {
        "rune": ("rune::runtime::", "rune::window::", "rune::render::", "rune::a11y::"),
        "rune_core": ("rune_core::shape::",),
    }
    totals = Counter()
    runtime = []
    for size, crate, symbol in demangled_spans(spans, demangler):
        group = next((prefix[:-2] for prefix in groups[crate] if prefix in symbol),
                     f"{crate} (other)")
        totals[group] += size
        if group == "rune::runtime":
            runtime.append((size, symbol))
    if not totals["rune::runtime"]:
        raise ValueError("Cannot identify Rune runtime symbols. Check rustfilt and the MSVC map.")
    return dict(totals.most_common()), runtime


def apk(path):
    with zipfile.ZipFile(path) as archive:
        files = {f.filename: f.compress_size for f in archive.infolist()
                 if f.filename.endswith((".so", ".dex"))}
    if [name for name in files if name.endswith(".so")] != ["lib/arm64-v8a/libbirlinn_app.so"]:
        raise ValueError("Expected only the reading-list ARM64 library")
    size = path.stat().st_size
    return dict(bytes=size, entries=files, other_bytes=size - sum(files.values()))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--windows", nargs=2, type=Path, metavar=("RELEASE_EXE", "COMPACT_EXE"))
    parser.add_argument("--android", nargs=2, type=Path, metavar=("RELEASE_APK", "COMPACT_APK"))
    parser.add_argument("--release-map", type=Path, help="Optional MSVC link map for RELEASE_EXE")
    parser.add_argument("--rustfilt", type=Path, help="Path to rustfilt for a Rune module breakdown")
    args = parser.parse_args()
    if args.rustfilt and not args.release_map:
        parser.error("--rustfilt needs --release-map")
    if not args.windows and not args.android:
        parser.error("Provide at least one pair of builds")
    if args.release_map and not args.windows:
        parser.error("--release-map needs --windows")
    results = {}
    if args.windows:
        release, text_length = sections(args.windows[0])
        compact, _ = sections(args.windows[1])
        if args.release_map:
            release["estimated_code_bytes"] = code_estimate(args.release_map, text_length, args.rustfilt)
        results["windows"] = dict(release=release, compact=compact)
    if args.android:
        results["android"] = dict(release=apk(args.android[0]), compact=apk(args.android[1]))
    for name, builds in results.items():
        before, after = (builds[key]["bytes"] for key in ("release", "compact"))
        print(f"{name}: {before / 2**20:.2f} to {after / 2**20:.2f} MiB, {1 - after / before:.1%} smaller")
    out = Path(__file__).resolve().parents[1] / "target/comparison-sizes.json"
    out.parent.mkdir(exist_ok=True)
    out.write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
