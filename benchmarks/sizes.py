"""Compare the files that ship in the Windows and single-ABI Android builds."""
import argparse
from collections import Counter
import json
from pathlib import Path
import struct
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


def code_estimate(path, text_length):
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
                archive = fields[-1].split(":")[0].removeprefix("lib")
                crate = archive.split("-")[0].split(".")[0]
                symbols.setdefault(offset, crate)
    if not symbols or section_end != text_length or max(symbols) >= text_length:
        raise ValueError("Expected the MSVC map from this exact release executable")
    totals = Counter()
    offsets = sorted(symbols)
    for start, end in zip(offsets, offsets[1:] + [text_length]):
        totals[symbols[start]] += end - start
    return dict(rune_family=sum(size for name, size in totals.items()
                                if name == "rune" or name.startswith("rune_")),
                largest_objects=dict(totals.most_common(12)))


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
    args = parser.parse_args()
    if not args.windows and not args.android:
        parser.error("Provide at least one pair of builds")
    if args.release_map and not args.windows:
        parser.error("--release-map needs --windows")
    results = {}
    if args.windows:
        release, text_length = sections(args.windows[0])
        compact, _ = sections(args.windows[1])
        if args.release_map:
            release["estimated_code_bytes"] = code_estimate(args.release_map, text_length)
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
