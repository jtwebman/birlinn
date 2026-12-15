"""Build an inline Rune app and its static HTML host. Run from any directory."""
import json
from pathlib import Path
from shutil import copyfile
from subprocess import run

root = Path(__file__).resolve().parents[1]
target = root / "target"
site = target / "site"
wasm = target / "wasm32-unknown-unknown/wasm/examples/browser.wasm"

run([
    "cargo", "build", "--locked", "--profile", "wasm", "--target-dir", str(target),
    "--target", "wasm32-unknown-unknown", "--features", "web", "--example", "browser",
], cwd=root, check=True)
run([
    "wasm-bindgen", "--target", "web", "--no-typescript", "--out-dir", str(site), str(wasm),
], cwd=root, check=True)
copyfile(root.parent / "assets/birlinn.svg", site / "birlinn.svg")
for filename in ("index.html", "play.html", "signal.css"):
    copyfile(root / "web" / filename, site / filename)
# Rune uses small embedded fonts for the first frame, then requests full faces.
metadata = run([
    "cargo", "metadata", "--format-version", "1", "--locked", "--features", "web",
    "--filter-platform", "wasm32-unknown-unknown",
], cwd=root, capture_output=True, check=True)
packages = json.loads(metadata.stdout)["packages"]
rune = Path(next(p["manifest_path"] for p in packages if p["name"] == "rune")).parent
for filename in ("Inter-Regular.ttf", "Inter-Medium.ttf", "Inter-SemiBold.ttf",
                 "Inter-LICENSE.txt", "IBMPlexMono-LICENSE.txt"):
    copyfile(rune / "assets" / filename, site / filename)
copyfile(rune.parents[1] / "LICENSE", site / "Rune-LICENSE.txt")
copyfile(root.parent / "LICENSE", site / "Birlinn-LICENSE.txt")
print(f"Built {site}")
