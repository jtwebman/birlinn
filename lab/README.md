# Birlinn Lab

A small standalone Rune app for testing Birlinn through its public APIs.
There is no backend, account, product database or device service to set up.
Use sample data. The only persistent note is the one you explicitly save
with **Local file**. **Copy** writes the draft to the system clipboard.

## Try the alpha

[Download Birlinn Lab](https://birlinn.dev/downloads/) to try the
app without installing Rust. Extract the archive and open `birlinn-lab.exe`
on Windows, `birlinn-lab` on Linux or `Birlinn Lab.app` on Apple silicon.
Windows builds are unsigned. The Mac app is ad hoc signed without notarization.

On an ARM64 Android device running API 32 or later, choose the standard APK
for no permissions or the `-probes.apk` to test camera and approximate location.
Both use `dev.birlinn.lab.alpha`, separate from the local debug app.
The test key changes between releases. Reinstalling can erase the local note.
See [what to try](#what-to-try) and [report issues](https://github.com/jtwebman/birlinn/issues).

## Desktop and headless tests

From the repository root, with stable Rust and the native build tools for
your platform installed, run the following.

```sh
cd lab
cargo +stable run --locked
cargo +stable test --workspace --locked
```

The tests drive Rune through pointer and keyboard events without opening a
window. They also check the page limit and exercise the external file
provider in an isolated temporary directory. For rendered snapshots, enable
Rune tooling and choose `forms`, `device`, `grid` or `arabic`. Omit `--scene`
for the initial checks screen.

```sh
cargo +stable run --locked --features tooling -- --scene forms --size 390x844 --scale 1 --settle --snap forms.png
```

## What to try

| Screen | Action | Expected result |
| --- | --- | --- |
| Checks | Run again | Five local checks cover storage, version rejection, shutdown, stale pages and locale formatting. These checks never request hardware permissions. |
| Any | Toggle English and Arabic, then resize | The rail becomes bottom navigation on narrow windows. Reading order and navigation mirror in Arabic. |
| Forms | Submit a blank form, then try `test@example.org`, `4` and a fake password | Errors focus the affected field. Next or Enter advances. A valid submission clears the secret. |
| Forms | Try Tab, Shift+Tab, Escape, paste and a multiline message | Focus moves in order. Escape ends editing. On mobile, fields remain reachable with the keyboard open. Leaving the page clears the secret. |
| Device | Save different text in Memory and Local file, switch and read | Each provider keeps its own value. A process restart clears memory and preserves the file. |
| Device | Try excluded, missing, denied and granted states | Excluded providers expose no access action. A permission prompt appears only after a tap. An Android device can require a visit to Settings after repeated denial. |
| Grid | Select a tile, resize, scroll and reset | Pages of 100 load near the end, up to 10,000. Reset clears selection and returns to the first page. |

The keyboard hints and validation demonstrate input behavior. The sample
email check is deliberately small. This app does not authenticate users.

## Android

The debug application ID is `dev.birlinn.lab`. Install Android SDK platform
36, build tools and NDK 29.0.14206865. Set `ANDROID_HOME` and optionally
`ANDROID_NDK_HOME`. Add JDK 21, Gradle 9.8.1, Python 3 and Rustup to your
path. Run from `lab/`.

```sh
rustup target add --toolchain stable x86_64-linux-android aarch64-linux-android
python android/build.py --abi x86_64
python android/build.py --abi x86_64 --camera
python android/build.py --abi x86_64 --location
python android/build.py --abi x86_64 --camera --location
python android/build.py --abi arm64-v8a --camera --location
```

Choose the matching APK and explicitly target the desired emulator or phone.
Replacing another Lab build with the same signature keeps its saved note.
Use a test device running Android API 32 or later.

```sh
adb devices
adb -s SERIAL install -r target/android/x86_64-camera-location/lab.apk
adb -s SERIAL shell am start -S -n dev.birlinn.lab/.LabActivity
```

Each build checks the packaged manifest permissions and the presence or
absence of the selected Kotlin classes in the APK. Cargo features control
the matching Rust adapters. The default build omits the Android provider
dependency and requests no permissions.

| Flag | Permission | Behavior |
| --- | --- | --- |
| `--camera` | `CAMERA` | Opens a Camera2 preview. Check the privacy indicator while open. Close the dialog or leave the activity to release it. No photos are captured. |
| `--location` | `ACCESS_COARSE_LOCATION` | Requests a single foreground network fix. Only success crosses the native boundary. No coordinates are displayed, logged or stored by the Lab. The request stops after 15 seconds or on pause. |

A successful permission grant can still leave location unavailable. Check
whether the device has a network location provider and location services
are enabled. A GPS-only emulator may need a simulated network provider.
No background location, precise location or internet permission is requested.

## Apple targets

Run the desktop commands on macOS. For an Apple Silicon Mac with Xcode
and a booted iOS simulator, use the bundler from the pinned Rune checkout.

```sh
rustup target add aarch64-apple-ios-sim
bash ios.sh --target sim --install
```

For a physical iPhone install `aarch64-apple-ios` and use `bash ios.sh --help`
for signing, entitlements and provisioning options. Supply the development
team's bundle identifier and signing material locally. Keep profiles and
keys out of Git. The Lab has no iOS camera or location provider yet.

## Where to extend it

- [Contracts](contracts/src/lib.rs) defines the shared versioned types.
- [Checks](src/checks.rs) includes the app-owned memory provider. The
  [file provider](storage/src/lib.rs) is a separate crate.
- [Android providers](android/src/lib.rs) bridge to opt-in Kotlin probes.
  The host holds a single Lab activity. Rust uses weak JNI references.
- [View code](src/view.rs) uses the public Rune API. [Interaction tests](src/tests.rs)
  drive that same view. [Plugin design](../docs/plugins.md) explains how
  to substitute an implementation without modifying Birlinn.

## Verification

The initial Lab ran on Windows and Ubuntu under WSL with an X11 virtual
display. Six Lab tests passed on each. Android verification used API 36
x86_64 emulators with a virtual camera, a missing camera, permission denial
and a simulated approximate fix. Both ARM64 alpha APKs opened on an API 36
emulator with ARM translation and passed the five in-app checks. The Windows
alpha ZIP opened a Lab window. All six headless Lab tests passed on a macOS
15 Apple silicon runner. Interactive macOS, physical Android and iOS Lab runs
remain to be verified.
