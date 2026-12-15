"""Collect dependency notices from the same Cargo checkout used to build Lab."""
from pathlib import Path


def write_notices(metadata, output):
    with output.open("w", encoding="utf-8") as out:
        for package in sorted(metadata["packages"], key=lambda p: (p["name"], p["version"])):
            if not package["source"]:
                continue
            folder = Path(package["manifest_path"]).parent
            print(package["name"], package["version"], package["license"] or "", file=out)
            if package["repository"]:
                print(package["repository"], file=out)

            files = {p for p in folder.iterdir()
                     if p.is_file() and p.name.upper().startswith(("LICENSE", "COPYING", "NOTICE"))}
            if package["license_file"]:
                files.add(folder / package["license_file"])
            if package["name"] == "rune":
                files.add(folder.parents[1] / "LICENSE")
                files.update((folder / "assets").glob("*-LICENSE.txt"))
            for path in sorted(files):
                print(path.read_text(encoding="utf-8", errors="replace"), file=out)
            print(file=out)
