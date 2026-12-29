"""Check that TV apps still run on Fire OS 5 and later.

Makes a TV app with every plugin a TV can use, set up as docs/tv.md says, and builds it for
Android 5.1 (Fire OS 5). Then it looks for calls that Android 5.1 doesn't have, and uses the app on
each device given.

    python testing/old_android.py --device emulator-5580 --device emulator-5582
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import zlib

ROOT = Path(__file__).resolve().parent.parent
RUNE_CALLS = ROOT / "testing/old_android_rune.txt"
# The others are for phones, and the CLI refuses them below Android 8.
FEATURES = ["network", "files", "photos", "notifications", "secure-storage", "sharing", "review",
            "web", "media"]
ID = "dev.birlinn.oldandroid.dev"
ACTIVITY = f"{ID}/dev.birlinn.host.BirlinnActivity"
LINT = """
allprojects { plugins.withId('com.android.application') {
    android.lint { checkOnly 'NewApi', 'InlinedApi'; abortOnError false; textReport true }
} }
"""


def run(*args, timeout=900, **options):
    command = " ".join(map(str, args))
    # Files, as Gradle's daemon keeps a pipe open on Windows long after the build is done.
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        def said(file):
            file.seek(0)
            # Android 5.1 ends lines with \r\r\n.
            return file.read().decode("utf-8", "replace").replace("\r\n", "\n").replace("\r", "\n")
        try:
            code = subprocess.run([str(a) for a in args], stdin=subprocess.DEVNULL, stdout=out, stderr=err,
                                  timeout=timeout, **options).returncode
        except subprocess.TimeoutExpired:
            raise SystemExit(f"{command} hung for {timeout} seconds\n{said(out)[-3000:]}") from None
        if code:
            raise SystemExit(f"{command} failed\n{(said(out) + said(err))[-6000:]}")
        return said(out)


def png(width, height):
    """A plain picture, for the TV banner."""
    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))
    rows = (b"\0" + b"\x20\x60\xa0" * width) * height
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows))
            + chunk(b"IEND", b""))


def create(cli, app):
    """The starter app with the plugins, and the changes docs/tv.md asks for."""
    if app.exists():
        shutil.rmtree(app)
    run(cli, "new", app)
    path = lambda name: json.dumps((ROOT / name).as_posix())
    cargo = (app / "Cargo.toml").read_text("utf-8")
    cargo = re.sub(r"(?m)^birlinn = .*$",
                   f'birlinn = {{ path = {path(".")}, features = ["plugins"] }}', cargo)
    cargo = re.sub(r"(?m)^birlinn-native = .*$",
                   f'birlinn-native = {{ path = {path("native")}, features = {json.dumps(FEATURES)} }}\n'
                   f'rune-gles2 = {{ path = {path("gles2")} }}', cargo)
    # Only to see that it builds.
    cargo += f'\n[target.\'cfg(target_os = "android")\'.dependencies]\nrune-player = {{ path = {path("player")} }}\n'
    cargo = cargo.replace('"embedded-fonts"', '"embedded-fonts", "cpu-boot", "uber-shaders"', 1)
    patch = re.search(r"```toml\n(\[patch\..*?)```", (ROOT / "docs/tv.md").read_text("utf-8"), re.S)
    (app / "Cargo.toml").write_text(cargo + "\n" + patch[1], "utf-8")
    config = (app / "birlinn.toml").read_text("utf-8")
    config = re.sub(r'(?m)^id = "dev\.birlinn\.[\w-]+?(\.dev)?"$',
                    lambda m: f'id = "{ID if m[1] else ID.removesuffix(".dev")}"', config)
    config = config.replace("[android]\n", '[android]\nmin_sdk = 22\ntv = true\nvideo_layer = true\n'
                            'banner = "assets/banner.png"\n')
    (app / "birlinn.toml").write_text(config, "utf-8")
    (app / "assets/banner.png").write_bytes(png(320, 180))
    shutil.copy(ROOT / "testing/old_android.rs", app / "src/check.rs")
    lib = (app / "src/lib.rs").read_text("utf-8")
    lib = lib.replace("pub mod app;", '#[cfg(target_os = "android")]\nmod check;\npub mod app;', 1)
    lib = lib.replace("pub fn run() {\n", 'pub fn run() {\n    #[cfg(target_os = "android")]\n'
                      "    {\n        rune_gles2::install();\n        check::start();\n    }\n", 1)
    (app / "src/lib.rs").write_text(lib, "utf-8")
    run("cargo", "metadata", "--format-version", "1", cwd=app)


def gradle():
    name = "gradle.bat" if os.name == "nt" else "gradle"
    places = [Path(os.environ["GRADLE_HOME"]) / "bin" / name] if "GRADLE_HOME" in os.environ else []
    places += [Path(found)] if (found := shutil.which("gradle")) else []
    home = Path(os.environ.get("GRADLE_USER_HOME", Path.home() / ".gradle"))
    places += (home / "wrapper/dists/gradle-9.8.1-bin").glob(f"*/gradle-9.8.1/bin/{name}")
    return next(p for p in places if p.exists())


def calls(app, stage, abi):
    """Every call the app makes that Android 5.1 lacks, unless a version check is around it."""
    packages = json.loads(run("cargo", "metadata", "--format-version", "1", cwd=app))["packages"]
    rune = Path(next(p["manifest_path"] for p in packages if p["name"] == "rune")).parent
    script = stage / "lint.init.gradle"
    script.write_text(LINT, "utf-8")
    run(gradle(), "-I", script, "-p", stage, f"-PabiName={abi}", f"-PappId={ID}", "-PminSdk=22",
        "-PappVersion=0.1.0", "-PappVersionCode=1", f"-PruneSource={rune / 'android/src/main/java'}", "lintDebug")
    report = (stage / "build/reports/lint-results-debug.txt").read_text("utf-8")
    found = re.findall(r"([\w.]+\.kt):(\d+): (?:Error|Warning): (.*?) \[(?:NewApi|InlinedApi)\]", report)
    own = [f"{file}:{line}: {text}" for file, line, text in found if not file.startswith("Rune")]
    # Lint can't see a check in the caller, so Rune's are compared with a list that was looked through.
    theirs = sorted({f"{file} {text.split(': ', 1)[-1]}" for file, _, text in found
                     if file.startswith("Rune")})
    return own, theirs


class Device:
    def __init__(self, serial):
        self.serial = serial
        self.marker = ""
        sdk = os.environ.get("ANDROID_HOME") or os.environ.get("ANDROID_SDK_ROOT")
        self.adb_path = str(Path(sdk) / "platform-tools" / ("adb.exe" if os.name == "nt" else "adb")) if sdk else "adb"
        self.level = int(self.shell("getprop", "ro.build.version.sdk"))

    def adb(self, *args):
        for wait in (1, 2, 4):
            try:
                return run(self.adb_path, "-s", self.serial, *args, timeout=120)
            except SystemExit as problem:
                # It never reached the device, so asking again can't do anything twice.
                if "cannot connect to daemon" not in str(problem):
                    raise
                time.sleep(wait)
        return run(self.adb_path, "-s", self.serial, *args, timeout=120)

    def shell(self, *args):
        return self.adb("shell", *args).strip()

    def log(self):
        """What came after mark(). Android 5.1 keeps the old log even when told to clear it."""
        log = self.adb("logcat", "-d", "-v", "brief", "AndroidRuntime:E", "DEBUG:F", "libc:F",
                       "birlinn-check:I", "birlinn-mark:I", "*:S")
        return log.rpartition(self.marker)[2]

    def mark(self):
        self.marker = f"run-{time.time_ns()}"
        self.shell("log", "-p", "i", "-t", "birlinn-mark", self.marker)
        self.expect("the log doesn't work", self.marker in self.adb("logcat", "-d", "birlinn-mark:I", "*:S"))

    def alive(self):
        return any(line.split()[-1:] == [ID] for line in self.shell("ps").splitlines()) or \
            self.level > 25 and ID in self.shell("ps", "-A")

    def expect(self, what, holds):
        if not holds:
            raise AssertionError(f"{what}\n{self.log()[-3000:]}")

    def start(self):
        self.shell("am", "start", "-W", "-n", ACTIVITY)

    def checks(self):
        end = time.monotonic() + 90
        while time.monotonic() < end:
            said = dict(re.findall(r"birlinn-check\(\s*\d+\): (\w+) ?(.*)", self.log()))
            if "done" in said or not self.alive():
                return said
            time.sleep(1)
        return said


def exercise(serial, apk, cli, app):
    device = Device(serial)
    out = app.with_name(serial.replace(":", "_"))
    for old in out.parent.glob(f"{out.name}-*.json"):
        old.unlink()
    subprocess.run([device.adb_path, "-s", serial, "uninstall", ID], capture_output=True, timeout=120)
    # Android 7.1 has dropped a streamed install partway, which then hangs.
    device.adb("install", "--no-streaming", apk)
    device.mark()
    device.start()
    said = device.checks()
    device.expect(f"the plugins never finished: {said}", "done" in said)
    device.expect(f"wrong answers: {said}",
                  said["focus"] == "true true" and said["release"] == "true"
                  and said["page"] == 'Ok(()) Some("check:link")' and said["closed"] == "true"
                  # Android 5 has no keystore for it. An error is fine, a crash isn't.
                  and said["secret"].split()[0] == str(device.level >= 23).lower())
    device.expect("no media controls", ID in device.shell("dumpsys", "notification"))
    # Twice: the second start finds what the first left behind.
    for round in range(2):
        run(cli, "ui", "explore", "--device", serial, "--activity", ACTIVITY, "--steps", "3",
            "--no-shrink", "--output", f"{out}-{round}.json", cwd=app, timeout=180)
        device.shell("input", "keyevent", "3")
        device.start()
        time.sleep(1)
        device.expect("the app is gone", device.alive())
    picture = subprocess.run([device.adb_path, "-s", serial, "exec-out", "screencap", "-p"],
                             capture_output=True, check=True, timeout=60).stdout
    # One flat colour packs to almost nothing.
    device.expect(f"the screen looks empty ({len(picture)} bytes)", len(picture) > 6000)
    Path(f"{out}.png").write_bytes(picture)
    log = device.log()
    device.expect("something crashed", ID not in log or "FATAL" not in log)
    device.adb("uninstall", ID)
    return f"Android API {device.level}: fine"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("--device", action="append", default=[], help="serial from adb devices")
    parser.add_argument("--abi", default="x86_64")
    parser.add_argument("--accept-rune", action="store_true",
                        help="write Rune's calls to old_android_rune.txt after looking through them")
    options = parser.parse_args()
    exe = ".exe" if os.name == "nt" else ""
    cli = ROOT / f"cli/target/debug/birlinn{exe}"
    app = ROOT / "target/old_android/app"
    # Beside the app, which is made anew each time.
    os.environ["CARGO_TARGET_DIR"] = str(app.with_name("build"))
    app.parent.mkdir(parents=True, exist_ok=True)
    create(cli, app)
    apk = Path(run(cli, "build", "android", "--abi", options.abi, cwd=app).strip().splitlines()[-1])
    print(f"built {apk}", flush=True)
    failed = False
    with ThreadPoolExecutor() as pool:
        lint = pool.submit(calls, app, apk.parent, options.abi)
        runs = {serial: pool.submit(exercise, serial, apk, cli, app) for serial in options.device}
        for serial, result in runs.items():
            try:
                print(result.result(), flush=True)
            except (AssertionError, SystemExit) as problem:
                failed = True
                print(f"{serial}: {problem}", flush=True)
        own, theirs = lint.result()
    if own:
        failed = True
        print("Birlinn calls what Android 5.1 doesn't have, with no check of the version:", *own, sep="\n  ")
    if options.accept_rune:
        RUNE_CALLS.write_text("\n".join(theirs) + "\n", "utf-8", newline="\n")
    new = sorted(set(theirs) - set(RUNE_CALLS.read_text("utf-8").splitlines()))
    if new:
        failed = True
        print("Rune makes new calls that Android 5.1 may not have. See that each has a check of the "
              "version, then run with --accept-rune:", *new, sep="\n  ")
    if not failed:
        print("No unchecked calls in Birlinn, and none new in Rune.")
    sys.exit(failed)


if __name__ == "__main__":
    main()
