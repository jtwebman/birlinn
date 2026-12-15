"""Package the host release builds into portable Lab and CLI archives."""
import json
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile

from notices import write_notices

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target" / "dist"
EXE = ".exe" if sys.platform == "win32" else ""


def mac_app(binary, folder, version):
    app = folder / "Birlinn Lab.app"
    contents = app / "Contents"
    (contents / "MacOS").mkdir(parents=True)
    (contents / "Resources").mkdir()
    shutil.copy(binary, contents / "MacOS" / binary.name)
    info = {
        "CFBundleName": "Birlinn Lab",
        "CFBundleIdentifier": "dev.birlinn.lab.alpha",
        "CFBundleExecutable": binary.name,
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "NSHighResolutionCapable": True,
    }
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    subprocess.run(["codesign", "--force", "--sign", "-", app], check=True)
    subprocess.run(["codesign", "--verify", "--strict", app], check=True)


def package(kind, target, metadata):
    lab = kind == "lab"
    crate = ROOT / kind
    binary = crate / "target" / "release" / (("birlinn-lab" if lab else "birlinn") + EXE)
    name = "birlinn-" + kind + "-" + target
    with tempfile.TemporaryDirectory() as temp:
        folder = Path(temp) / name
        folder.mkdir()
        shutil.copy(ROOT / "LICENSE", folder)
        shutil.copy(crate / "README.md", folder)
        if lab:
            write_notices(metadata, folder / "THIRD-PARTY.txt")
        if lab and sys.platform == "darwin":
            version = next(p["version"] for p in metadata["packages"] if p["name"] == "birlinn-lab")
            mac_app(binary, folder, version)
        else:
            shutil.copy(binary, folder)
        fmt = "zip" if sys.platform == "win32" else "gztar"
        print(shutil.make_archive(str(OUT / name), fmt, temp, name))


if __name__ == "__main__":
    host = next(line.split()[1] for line in subprocess.check_output(
        ["rustc", "-vV"], text=True).splitlines() if line.startswith("host:"))
    target = {
        "x86_64-pc-windows-msvc": "windows-x64",
        "aarch64-apple-darwin": "macos-arm64",
        "x86_64-unknown-linux-gnu": "linux-x64",
    }[host]
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", host,
    ], cwd=ROOT / "lab"))
    OUT.mkdir(parents=True, exist_ok=True)
    for kind in ("lab", "cli"):
        package(kind, target, metadata)
