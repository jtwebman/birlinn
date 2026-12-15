"""Build an inline Rune app and its static HTML host. Run from any directory."""
import json
import os
from pathlib import Path
from shutil import copyfile
from subprocess import run

root = Path(__file__).resolve().parents[1]
target = root / "target"
site = target / "site"
wasm = target / "wasm32-unknown-unknown/wasm/examples/browser.wasm"

# Keep absolute workspace and dependency paths out of public panic strings.
env = os.environ.copy()
flags = env.get("CARGO_ENCODED_RUSTFLAGS")
if flags is None:
    flags = "\x1f".join(env.get("RUSTFLAGS", env.get(
        "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS", "")).split())
paths = [Path.home(), Path(env.get("CARGO_HOME", Path.home() / ".cargo")), root.parent]
env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(
    ([flags] if flags else []) + [f"--remap-path-prefix={path}=." for path in paths]
)
run([
    "cargo", "build", "--locked", "--profile", "wasm", "--target-dir", str(target),
    "--target", "wasm32-unknown-unknown", "--features", "web", "--example", "browser",
], cwd=root, env=env, check=True)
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
