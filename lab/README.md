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

## Run the development version

The Lab uses the same project configuration, public APIs and build commands as a generated app. From a checkout, install the [development CLI](../cli/README.md) and choose your target.

```sh
cargo install --locked --path cli
cd lab
birlinn devices
birlinn run desktop
birlinn dev web
birlinn run android --features device-tests
birlinn run ios --features files,photos,sharing
```

Use `--features device-tests` to enable all nine integrations, or use individual [provider flags](../native/README.md). The default build requests no Android permissions. On the Device page, Lab discards file and photo selections, uses sample text for sharing and local notifications, and checks a temporary credential by writing, reading and deleting it. An interrupted test may leave a sample behind. Only an explicit button press requests a permission. Network status reflects the current path.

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

See [Accessibility and performance](benchmarks.md) for the keyboard and screen reader
checklist, automated tests, Pixel results and repeatable grid benchmarks.

## Android

The development ID is `dev.birlinn.lab.dev`. Follow [Android setup](../cli/README.md#android) and run from `lab/`. Specify a serial if multiple devices are connected.

```sh
birlinn doctor android
birlinn permissions android --features device-tests
birlinn run android --device SERIAL --features camera,location
birlinn snap android device.png --device SERIAL
birlinn inspect android tree.xml --device SERIAL
birlinn logs android --device SERIAL
```

Each build verifies the merged APK permissions. The distribution wrapper `android/build.py` also checks the selected probe classes and includes dependency notices in the alpha APK. Android camera access opens a preview without capturing a photo. Lab requests a foreground location check without receiving coordinates.

A successful permission grant can still leave location unavailable. Check
whether the device has a network location provider and location services
are enabled. A GPS-only emulator may need a simulated network provider.
Lab requests no background location, precise location or internet access.

## Apple targets

Run the desktop commands on macOS. For an Apple Silicon Mac with Xcode
and a booted iOS simulator, use the bundler from the pinned Rune checkout.

```sh
rustup target add aarch64-apple-ios-sim
birlinn run ios
```

For a physical iPhone see the [CLI signing instructions](../cli/README.md#apple-targets). The low-level `ios.sh` wrapper is still available for custom bundle options. Camera preview, approximate location and biometrics currently have Android providers only.

## Where to extend it

- [Contracts](contracts/src/lib.rs) defines the shared versioned types.
- [Checks](src/checks.rs) includes the app-owned memory provider. The
  [file provider](storage/src/lib.rs) is a separate crate.
- [Android providers](../native/src/probes.rs) bridge to opt-in Kotlin probes.
  The host holds a single Lab activity. Rust uses weak JNI references.
- [View code](src/ui/mod.rs) uses the public Rune API. [Interaction tests](src/tests.rs)
  drive that same view. [Plugin design](../docs/plugins.md) explains how
  to substitute an implementation without modifying Birlinn.

## Verification

Development checks include the generated app, the Lab with default features and the Lab with `device-tests`. The Android emulator exercised file and image pickers, the share chooser, notification denial and approval, and a credential round trip. Chrome ran all five built-in checks.

The initial Lab ran on Windows and Ubuntu under WSL with an X11 virtual
display. Six Lab tests passed on each. Android verification used API 36
x86_64 emulators with a virtual camera, a missing camera, permission denial
and a simulated approximate fix. Both ARM64 alpha APKs opened on an API 36
emulator with ARM translation and passed the five in-app checks. The Windows
alpha ZIP opened a Lab window. All six headless Lab tests passed on a macOS
15 Apple silicon runner. Interactive macOS and iOS Lab runs remain to be verified.

A Pixel 6a on Android API 37 ran the ARM64 development build with
`device-tests`. All five in-app checks passed. Blank submission focused
the email field, Enter advanced through the fields and validation cleared
the test password. Lab also reported `SetupRequired` separately from
`MissingHardware`. No biometric match was attempted.
