"""Package a Lab test APK through the public CLI and verify the distribution contents."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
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
    parser.add_argument("--alpha", action="store_true", help="Optimized test APK with a separate app ID")
    args = parser.parse_args()
    features = [k for k in ("camera", "location") if getattr(args, k)]
    target = TARGETS[args.abi]
    stage = ROOT / "target" / "android" / ("-".join([args.abi, *features]) + ("-alpha" if args.alpha else ""))
    stage.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env["CARGO_TARGET_DIR"] = str(ROOT / "target/android-rust")
    feature_args = ["--features", ",".join(features)] if features else []
    if args.alpha:
        sys.path.insert(0, str(ROOT))
        from notices import write_notices
        metadata = json.loads(subprocess.check_output([
            "cargo", "metadata", "--format-version", "1", "--locked",
            "--filter-platform", target, *feature_args], cwd=ROOT))
        notices = stage / "THIRD-PARTY.txt"
        write_notices(metadata, notices)
        env["BIRLINN_NOTICES"] = str(notices)

    run("cargo", "build", "--locked", "--manifest-path", "../cli/Cargo.toml",
        "--target-dir", ROOT.parent / "cli/target")
    ext = ".exe" if os.name == "nt" else ""
    cli = ROOT.parent / "cli/target/debug" / ("birlinn" + ext)
    result = subprocess.run([cli, "build", "android", "--abi", args.abi,
                             *(["--alpha"] if args.alpha else []), *feature_args],
                            env=env, cwd=ROOT, check=True, text=True, stdout=subprocess.PIPE)
    print(result.stdout)
    apk = Path(result.stdout.strip().splitlines()[-1])
    with zipfile.ZipFile(apk) as archive:
        if "lib/" + args.abi + "/libbirlinn_lab_app.so" not in archive.namelist():
            raise RuntimeError("APK is missing the Lab native library")
        if args.alpha and "assets/THIRD-PARTY.txt" not in archive.namelist():
            raise RuntimeError("Missing dependency notices")
        dex = b"".join(archive.read(n) for n in archive.namelist() if n.endswith(".dex"))
        for feature in ("camera", "location", "biometrics"):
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
    if args.alpha:
        badging = subprocess.check_output([aapt, "dump", "badging", apk], text=True)
        if "application-debuggable" in badging or "name='dev.birlinn.lab.alpha'" not in badging:
            raise RuntimeError("Expected a non-debuggable alpha APK with its own app ID")
        signer = Path(aapt).with_name("apksigner" + (".bat" if ext else ""))
        run(signer, "verify", apk)
    output = stage / "lab.apk"
    shutil.copy(apk, output)
    print(output)


if __name__ == "__main__":
    main()
