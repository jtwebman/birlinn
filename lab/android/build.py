"""Build a single local debug APK from pinned Rust sources and selected Android probes."""
import argparse
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import zipfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
TARGETS = {"arm64-v8a": "aarch64-linux-android", "x86_64": "x86_64-linux-android"}


def run(*args, **kwargs):
    subprocess.run(args, cwd=ROOT, check=True, **kwargs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--abi", choices=TARGETS, default="arm64-v8a")
    parser.add_argument("--camera", action="store_true")
    parser.add_argument("--location", action="store_true")
    args = parser.parse_args()
    features = [k for k in ("camera", "location") if getattr(args, k)]
    target = TARGETS[args.abi]
    stage = ROOT / "target" / "android" / "-".join([args.abi, *features])
    rust = ROOT / "target" / "android-rust"
    host = {"Windows": "windows", "Linux": "linux", "Darwin": "darwin"}[platform.system()]
    ndk = os.environ.get("ANDROID_NDK_HOME")
    ndk = Path(ndk) if ndk else Path(os.environ["ANDROID_HOME"]) / "ndk" / "29.0.14206865"
    tools = ndk / "toolchains/llvm/prebuilt" / (host + "-x86_64") / "bin"
    clang = tools / (target + "32-clang" + (".cmd" if host == "windows" else ""))
    ext = ".exe" if host == "windows" else ""
    gradle = shutil.which("gradle")
    if not clang.exists() or not gradle:
        parser.error("Set ANDROID_HOME, install the NDK and put Gradle on PATH.")

    feature_args = ["--features", ",".join(features)] if features else []
    metadata = json.loads(subprocess.check_output([
        "cargo", "+stable", "metadata", "--format-version", "1", "--locked",
        "--filter-platform", target, *feature_args], cwd=ROOT))
    rune = Path(next(p["manifest_path"] for p in metadata["packages"] if p["name"] == "rune")).parent
    env = os.environ.copy()
    key = target.replace("-", "_")
    env["CC_" + key] = env["CARGO_TARGET_" + key.upper() + "_LINKER"] = str(clang)
    env["AR_" + key] = str(tools / ("llvm-ar" + ext))
    env["CARGO_TARGET_" + key.upper() + "_RUSTFLAGS"] = "-C link-arg=-Wl,-z,max-page-size=16384"
    run("cargo", "+stable", "build", "--lib", "--locked", "--target", target,
        "--target-dir", rust, "--config", "profile.dev.package.wgpu-types.debug-assertions=false",
        *feature_args, env=env)
    lib = stage / "lib" / args.abi / "libbirlinn_lab_app.so"
    lib.parent.mkdir(parents=True, exist_ok=True)
    run(tools / ("llvm-strip" + ext), "--strip-unneeded", "-o", lib, rust / target / "debug" / lib.name)
    resources = stage / "res" / "drawable-nodpi"
    resources.mkdir(parents=True, exist_ok=True)
    shutil.copy(ROOT.parent / "assets/birlinn.png", resources)
    assets = stage / "assets"
    assets.mkdir(exist_ok=True)
    shutil.copy(ROOT.parent / "LICENSE", assets / "LICENSE-Birlinn")
    for path in rune.parents[1].glob("LICENSE*"):
        if path.is_file():
            shutil.copy(path, assets / ("Rune-" + path.name))

    kotlin = stage / "kotlin"
    kotlin.mkdir(exist_ok=True)
    shutil.copy(HERE / "kotlin/Host.kt", kotlin)
    permissions = []
    if args.camera:
        permissions += ['<uses-permission android:name="android.permission.CAMERA" />',
                        '<uses-feature android:name="android.hardware.camera" android:required="false" />',
                        '<uses-feature android:name="android.hardware.camera.autofocus" android:required="false" />']
    if args.location:
        permissions += ['<uses-permission android:name="android.permission.ACCESS_COARSE_LOCATION" />',
                        '<uses-feature android:name="android.hardware.location" android:required="false" />']
    manifest = (HERE / "AndroidManifest.xml").read_text()
    (stage / "AndroidManifest.xml").write_text(
        manifest.replace("<!-- PERMISSIONS -->", "\n    ".join(permissions)), encoding="utf8")
    if features:
        probes = [f.title() + "Probe" for f in features]
        for name in probes:
            shutil.copy(HERE / "kotlin" / (name + ".kt"), kotlin)
        template = (HERE / "kotlin/Probe.kt").read_text(encoding="utf8")
        code = template.replace("/* PROBES */", ", ".join(p + "(this)" for p in probes))
    else:
        code = "package dev.birlinn.lab\nclass LabActivity : Host()\n"
    (kotlin / "LabActivity.kt").write_text(code, encoding="utf8")
    run(gradle, "-p", HERE, "-PlabAbi=" + args.abi, "-PlabStage=" + str(stage),
        "-PruneSource=" + str(rune / "android/src/main/java"), "assembleDebug")
    apk, = (stage / "build/outputs/apk/debug").glob("*.apk")
    with zipfile.ZipFile(apk) as archive:
        dex = b"".join(archive.read(n) for n in archive.namelist() if n.endswith(".dex"))
        for feature in ("camera", "location"):
            if ((feature.title() + "Probe").encode() in dex) != (feature in features):
                raise RuntimeError(f"Unexpected {feature} probe inclusion in APK")
    # Check the packaged manifest after Gradle has merged it with all dependencies.
    tools_dir = Path(os.environ["ANDROID_HOME"]) / "build-tools"
    aapt = shutil.which("aapt") or next(
        (p for p in sorted(tools_dir.glob("*/aapt" + ext), reverse=True) if p.is_file()), None)
    if not aapt:
        raise RuntimeError("Install Android SDK build-tools to inspect the APK")
    report = subprocess.check_output([aapt, "dump", "permissions", apk], text=True)
    actual = set(re.findall(r"uses-permission[^:]*: name='([^']+)'", report))
    expected = {"camera": "android.permission.CAMERA",
                "location": "android.permission.ACCESS_COARSE_LOCATION"}
    if actual != {expected[k] for k in features}:
        raise RuntimeError(f"Unexpected Android permissions {actual}")
    output = stage / "lab.apk"
    shutil.copy(apk, output)
    print(output)


if __name__ == "__main__":
    main()
