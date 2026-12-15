#!/usr/bin/env bash
# Use the iOS bundler from the same pinned Rune checkout that Cargo built.
set -euo pipefail
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="$PWD/target"
rune_root="$(cargo metadata --locked --format-version 1 --filter-platform aarch64-apple-ios-sim |
    python3 -c 'import json, pathlib, sys
manifest = next(p["manifest_path"] for p in json.load(sys.stdin)["packages"] if p["name"] == "rune")
print(pathlib.Path(manifest).parents[2])')"
exec bash "$rune_root/scripts/ios-app" --manifest-path "$PWD/Cargo.toml" \
    --package birlinn-lab --bin birlinn-lab --name BirlinnLab --display-name "Birlinn Lab" \
    --bundle-id dev.birlinn.lab --icon "$PWD/../assets/birlinn.png" "$@"
