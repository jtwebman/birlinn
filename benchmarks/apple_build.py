"""Build the SwiftUI reading list and sign unsigned iPhone builds of the comparison apps.

Signing uses the CLI's BIRLINN_IOS_SIGN identity and BIRLINN_IOS_PROFILE development profile.
"""
import argparse
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent


def run(*args, **kw):
    return subprocess.run([str(a) for a in args], check=True, **kw)


def sdk(name):
    return subprocess.check_output(["xcrun", "--sdk", name, "--show-sdk-path"], text=True).strip()


def swiftui(out, bundle_id):
    source = HERE / "swiftui/ReadingList.swift"
    info = dict(CFBundleIdentifier=bundle_id, CFBundleExecutable="ReadingList",
                CFBundleName="ReadingList", CFBundleDisplayName="Reading list",
                CFBundlePackageType="APPL", CFBundleVersion="1", CFBundleShortVersionString="1.0")
    mac = out / "macos/ReadingList.app/Contents"
    (mac / "MacOS").mkdir(parents=True)
    run("xcrun", "--sdk", "macosx", "swiftc", "-O", "-parse-as-library", "-target", "arm64-apple-macos14.0",
        "-sdk", sdk("macosx"), source, "-o", mac / "MacOS/ReadingList")
    (mac / "Info.plist").write_bytes(plistlib.dumps(dict(info, LSMinimumSystemVersion="14.0")))
    run("codesign", "--sign", "-", "--force", mac.parent)
    ios = out / "ios/ReadingList.app"
    ios.mkdir(parents=True)
    run("xcrun", "--sdk", "iphoneos", "swiftc", "-O", "-parse-as-library", "-target", "arm64-apple-ios17.0",
        "-sdk", sdk("iphoneos"), source, "-o", ios / "ReadingList")
    (ios / "Info.plist").write_bytes(plistlib.dumps(dict(
        info, MinimumOSVersion="17.0", LSRequiresIPhoneOS=True, UIDeviceFamily=[1],
        CFBundleSupportedPlatforms=["iPhoneOS"], UILaunchScreen={},
        UIApplicationSupportsIndirectInputEvents=True,
        UIApplicationSceneManifest=dict(UIApplicationSupportsMultipleScenes=False),
        UISupportedInterfaceOrientations=["UIInterfaceOrientationPortrait"])))
    return mac.parent, ios


def sign_ios(app):
    identity, profile = os.environ.get("BIRLINN_IOS_SIGN"), os.environ.get("BIRLINN_IOS_PROFILE")
    if not identity or not profile:
        raise SystemExit("Set BIRLINN_IOS_SIGN and BIRLINN_IOS_PROFILE, as for birlinn run ios --physical")
    decoded = subprocess.check_output(["security", "cms", "-D", "-i", profile])
    team = plistlib.loads(decoded)["TeamIdentifier"][0]
    bundle_id = plistlib.loads((app / "Info.plist").read_bytes())["CFBundleIdentifier"]
    shutil.copyfile(profile, app / "embedded.mobileprovision")
    # Sign nested code first, deepest paths first, then the app with its own entitlements.
    nested = [p for p in app.rglob("*") if p.suffix in (".framework", ".dylib", ".appex")]
    for path in sorted(nested, key=lambda p: -len(p.parts)):
        run("codesign", "--force", "--sign", identity, "--timestamp=none", path)
    with TemporaryDirectory() as tmp:
        entitlements = Path(tmp) / "app.entitlements"
        entitlements.write_bytes(plistlib.dumps({
            "application-identifier": f"{team}.{bundle_id}",
            "com.apple.developer.team-identifier": team, "get-task-allow": True}))
        run("codesign", "--force", "--sign", identity, "--timestamp=none",
            "--entitlements", entitlements, app)
    run("codesign", "--verify", "--strict", "--deep", app)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    build = sub.add_parser("swiftui", help="Build macOS and signed iPhone apps into OUT")
    build.add_argument("out", type=Path)
    build.add_argument("--bundle-id", default="dev.birlinn.compare.swiftui")
    sign = sub.add_parser("sign-ios", help="Sign an unsigned iPhone .app in place")
    sign.add_argument("app", type=Path)
    args = parser.parse_args()
    if args.command == "swiftui":
        if args.out.exists():
            shutil.rmtree(args.out)
        mac, ios = swiftui(args.out, args.bundle_id)
        sign_ios(ios)
        print(mac, ios, sep="\n")
    else:
        sign_ios(args.app)


if __name__ == "__main__":
    main()
