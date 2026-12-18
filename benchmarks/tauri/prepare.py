"""Prepare a standalone Tauri build with the exact Electron list and no Node runtime."""
import argparse
from pathlib import Path
import shutil
import struct


def prepare(target, android=False):
    source = Path(__file__).resolve().parent
    if android:
        target.mkdir(parents=True)
        (target / "package.json").write_text(
            '{"name":"tauri-compare","private":true,"scripts":{"tauri":"tauri"}}\n',
            encoding="utf8",
        )
        target = target / "src-tauri"
    shutil.copytree(source, target, ignore=shutil.ignore_patterns("target", "prepare.py", "__pycache__"))
    (target / "dist").mkdir()
    for name in ("app.js", "index.html"):
        shutil.copyfile(source.parent / "electron" / name, target / "dist" / name)
    icons = target / "icons"
    icons.mkdir()
    png = (source.parents[1] / "assets/template.png").read_bytes()
    width, height = struct.unpack(">II", png[16:24])
    # A single PNG-backed 32-bit icon for the executable resource.
    directory = struct.pack("<HHHBBBBHHII", 0, 1, 1, width, height, 0, 0, 1, 32, len(png), 22)
    (icons / "icon.ico").write_bytes(directory + png)
    (icons / "icon.png").write_bytes(png)
    if android:
        # Keep the desktop binary unchanged. Android loads the same view from a shared library.
        with (target / "Cargo.toml").open("a", encoding="utf8") as manifest:
            manifest.write('\n[lib]\nname = "reading_lib"\ncrate-type = ["staticlib", "cdylib", "rlib"]\n')
        desktop = (target / "src/main.rs").read_text(encoding="utf8")
        body = desktop.split("fn main() {", 1)[1]
        (target / "src/lib.rs").write_text(
            "#[tauri::mobile_entry_point]\npub fn run() {" + body, encoding="utf8"
        )
        index = target / "dist/index.html"
        viewport = '<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">'
        # Leave room for Android system bars even when WebView reports zero insets.
        insets = ("body { padding-top:calc(16px + max(32px, env(safe-area-inset-top, 0px))); "
                  "padding-bottom:max(48px, env(safe-area-inset-bottom, 0px)) }")
        html = index.read_text(encoding="utf8")
        html = html.replace("</style>", insets + "\n</style>")
        index.write_text(html.replace("<title>", viewport + "\n<title>"), encoding="utf8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", type=Path, help="New standalone project directory")
    parser.add_argument("--android", "--mobile", dest="android", action="store_true",
                        help="Add the Android and iOS entry point and safe-area insets")
    args = parser.parse_args()
    prepare(args.target, args.android)
