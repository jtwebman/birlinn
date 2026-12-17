"""Create a standalone Rune label. Each fixture has its own Cargo feature graph."""
import argparse
import json
from pathlib import Path
import shutil

ROOT = Path(__file__).resolve().parents[1]


def create(directory, checkout, kind):
    crate = (checkout / "crates/rune").resolve()
    if not (crate / "Cargo.toml").is_file():
        raise ValueError("Pass a Rune checkout containing crates/rune/Cargo.toml")
    directory.mkdir(parents=True)

    def dependency(*features):
        path = json.dumps(crate.as_posix(), ensure_ascii=False)
        return f'rune = {{ path = {path}, default-features = false, features = {json.dumps(features)} }}'

    android = kind == "android"
    name = "gpu_label.rs" if kind == "gpu" else "minimal_window.rs"
    shutil.copyfile(ROOT / "benchmarks" / name, directory / name)
    if android:
        entry = f'[lib]\nname = "birlinn_app"\npath = "{name}"\ncrate-type = ["cdylib"]'
        deps = dependency("accessibility", "embedded-fonts")
        (directory / "assets").mkdir()
        shutil.copyfile(ROOT / "assets/birlinn.png", directory / "assets/icon.png")
        config = (ROOT / "cli/template/birlinn.toml").read_text(encoding="utf8")
        config = config.replace("dev.birlinn.example", "dev.birlinn.labelprobe1612")
        config = config.replace("First Birlinn app", "Label probe")
        (directory / "birlinn.toml").write_text(config, encoding="utf8")
    else:
        entry = f'[[bin]]\nname = "labelprobe"\npath = "{name}"'
        if kind == "gpu":
            deps = f"""{dependency("text-system")}

[target.'cfg(windows)'.dependencies]
{dependency("direct-dx12")}

[target.'cfg(target_os = "linux")'.dependencies]
{dependency("direct-vulkan", "x11")}"""
        else:
            deps = f"""{dependency("cpu-boot", "accessibility")}

[target.'cfg(target_os = "linux")'.dependencies]
{dependency("x11", "wayland-csd-title")}"""

    (directory / "Cargo.toml").write_text(f"""[workspace]
resolver = "3"

[package]
name = "labelprobe"
version = "0.1.0"
edition = "2024"

{entry}

[dependencies]
{deps}

[profile.release]
opt-level = "s"
codegen-units = 1
strip = "{'debuginfo' if android else 'symbols'}"
lto = "{'fat' if kind == 'gpu' else 'thin'}"
""", encoding="utf8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=("cpu", "gpu", "android"))
    parser.add_argument("directory", type=Path, help="New output directory")
    parser.add_argument("--rune", type=Path, required=True)
    args = parser.parse_args()
    create(args.directory, args.rune, args.kind)
