# Birlinn CLI

The development CLI on `main` generates one Rust app for Windows, macOS, Linux, Android, iOS and the browser. The [v0.1 alpha downloads](https://birlinn.dev/downloads/) still use the original desktop CLI. Install from source to try the new commands.

## Install

Install [stable Rust](https://rustup.rs/) and the [desktop build tools](https://birlinn.dev/docs/platforms/) for your computer.

```sh
cargo install --locked --git https://github.com/jtwebman/birlinn --branch main birlinn-cli
birlinn doctor
```

From a checkout use `cargo install --locked --path cli`. If you already have the v0.1 executable, check which `birlinn` your shell runs. The new `birlinn --help` lists `devices` and `dev`. Creation works offline. The first build downloads locked dependencies.

## Create a project

```sh
birlinn new --list
birlinn new my-shelf --template reading-list
cd my-shelf
birlinn check desktop
birlinn test
birlinn dev
```

Omit `--template` for the small `counter` example. The `reading-list` template has eight books, keyboard search, three filters, progress and a virtual list. Select a row to toggle its read state. Edits stay in memory for this session. Use `birlinn dev desktop --features sample-library` to work with 10,000 rows. Both templates include headless tests and the same platform entry points.

Use a new directory named with ASCII letters, digits, hyphens or underscores, starting with a letter. The name becomes the Cargo package and initial window title. Change the default app ID to a namespace you own before distributing an app.

| Path | What to edit |
| --- | --- |
| `birlinn.toml` | Display name, icon, app IDs, API addresses, native features and web port |
| `Cargo.toml` and `Cargo.lock` | Rust dependencies and reproducible versions |
| `src/main.rs` and `src/lib.rs` | Desktop and iOS entry point, shared startup, Android and WebAssembly entry points |
| `src/app/` | State and actions |
| `src/domain/` | Business rules independent of Rune |
| `src/services/` | Typed providers and registration |
| `src/ui/` | View, input and safe area layout |
| `platforms/web/` | Browser host page |
| `assets/`, `i18n/` and `tests/` | Icon, label text, Rust tests and UI properties |

The CLI builds mobile hosts under `target/birlinn/` from your Cargo dependencies. You can discard that build output and regenerate it. Keep customizations in the source project.

## Test a running app

The development CLI includes [`birlinn ui`](../testing/) for Android, Windows and Linux. These commands require Python 3.10+ on the development machine. A new project's `tests/ui.py` defines which actions to try and what to check after each one. Run journeys on disposable data. They restart the app and can change its stored state.

```sh
birlinn run android
birlinn ui observe --state target/screen.json
birlinn ui explore --seed 2 --steps 8 --output target/run.json
birlinn ui replay target/run.json
```

Use `--device SERIAL` with multiple Android devices. On desktop use `--platform windows` or `--platform linux` with `--pid ID` for interactive actions or `--exe PATH` for journeys. Linux requires AT-SPI and an X11 test display. When running a 10,000-book build, add `--spec reading-list` to the journey commands. See the [runner guide](../testing/) for examples, trace reduction and the JSON format.

## Desktop and development builds

```sh
birlinn run windows
birlinn run macos
birlinn run linux
birlinn dev desktop
```

Running `birlinn dev` without a target starts the desktop watcher. A failed Rust build leaves the running desktop app open. A successful build replaces it and resets in-memory state. On Windows the watcher runs a sibling `.dev.exe` to leave Cargo’s executable writable. The web preview shows an error notice after a failed rebuild. Compiler diagnostics stay in your terminal. Save a fix to reload.

On Linux with X11, apps need `libxkbcommon-x11`. Most desktops have it; on Debian and Ubuntu, `sudo apt install libxkbcommon-x11-0` adds it.

New desktop projects prefer CPU painting. Compare the same app with `birlinn run desktop --release --renderer cpu`, then try `--renderer auto` for Rune’s automatic selection or `--renderer gpu` for direct GPU startup. The flag also works with `dev desktop`. It affects only that launch and its watcher restarts. GPU-only content can switch an entire window on Windows and Linux. See [Choosing a renderer](../docs/rendering.md) for existing projects, platform exceptions and measurements.

For desktop debugging, attach to the PID printed by `dev`. Each restart gives the process a new PID. The templates include debug symbols for your app in development builds. The watcher enables Rust backtraces unless you already set `RUST_BACKTRACE`. After a crash it reports the exit status and waits for the next edit.

Run each desktop target on its own OS. `desktop` selects the current host. `dev` watches app sources, assets, translations, platform files, build script and manifests. It restarts desktop apps, redeploys mobile apps or refreshes a browser after a successful build. Restart the command when changing the server port, app ID or destination. Desktop logs appear in the terminal.

For function-body hot patching on macOS or Linux, install the [matching Rune CLI](https://github.com/anomalyco/rune/tree/412e1d66c6bc496e63600c679e0632daaf229f91/crates/rune-cli) and its supported Dioxus CLI, then run `birlinn dev desktop --hot`. Structural edits may still restart the app. Use ordinary `dev` for Windows with stock tools.

```sh
cargo install --git https://github.com/anomalyco/rune --rev 412e1d66c6bc496e63600c679e0632daaf229f91 --locked rune-cli
cargo install --locked --version 0.7.10 dioxus-cli
```

The starter and Lab compile the shared view into the executable for hot builds. To check live patching, increment the counter and change the button fill in `src/ui/mod.rs`. The color should change with the counter intact. For projects generated before this fix, compare [the current entry point](template/src/main.rs) with your `src/main.rs`. Use your own library name.

The [Linux hot patch test](tests/hot-linux.sh) creates an isolated X11 session, changes the button color in a temporary project and checks the window process, counter and next click. With the development CLI, Rune and dx on PATH, run `bash cli/tests/hot-linux.sh` from the repository root. It uses Python 3, Xvfb, xauth, X11 utilities, libXtst, procps and ImageMagick.

## Android

Use Android SDK platform 36, platform-tools, build-tools, NDK 29.0.14206865, JDK 21 and Gradle 9.8.1. The CLI checks common SDK locations, PATH and the Gradle wrapper cache. Override with `ANDROID_HOME`, `ANDROID_NDK_HOME`, `JAVA_HOME` or `GRADLE_HOME`. Use a device running API 32 or later.

```sh
rustup target add aarch64-linux-android x86_64-linux-android
birlinn doctor android
birlinn devices
birlinn run android
birlinn run android --device SERIAL --features camera,location
birlinn dev android --emulator AVD_NAME
birlinn build android --abi arm64-v8a
```

An unqualified run selects a single online device. Specify the serial if several are connected. `--emulator` starts an installed Android Virtual Device or waits for it to boot. `run` detects the device ABI. Standalone builds default to ARM64.

The CLI verifies merged APK permissions against the selected features before installation. After launch it waits for the requested activity to reach the foreground. Keep the test device unlocked. Development APKs use local test signing. `birlinn build android --production --release` produces an unsigned APK for your own signing process. `run android` refuses production installs. A signature mismatch leaves the existing app and data intact.

## Apple targets

Run on a Mac with Xcode and an installed iOS simulator runtime. For Apple silicon use the following commands. On Intel install `x86_64-apple-ios` instead.

```sh
rustup target add aarch64-apple-ios-sim
birlinn doctor ios
birlinn devices
birlinn run ios --device UDID
birlinn dev ios --emulator "SIMULATOR_NAME"
```

A single booted simulator is selected automatically. A name must be unique across runtime versions. The CLI uses the bundler from the exact Rune checkout resolved by Cargo.

For a paired phone, install `aarch64-apple-ios`, set the development bundle ID to match your profile and set `BIRLINN_IOS_SIGN` to your signing identity and `BIRLINN_IOS_PROFILE` to the local provisioning profile path. The app gets the entitlements the profile allows; set `BIRLINN_IOS_ENTITLEMENTS` to a file with others. Run `birlinn run ios --physical --device UDID`. Keep credentials, entitlements containing private information and profiles outside source control. Use Xcode for physical device diagnostics.

## Web

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked --version 0.2.130 wasm-bindgen-cli
birlinn doctor web
birlinn dev web --port 4188
```

Open the printed loopback URL. The browser host loads WebAssembly and renders Rune into a canvas. `birlinn run web` serves without watching. `birlinn build web --production --release` writes a static directory with the HTML, JavaScript bindings, WebAssembly and fonts. Serve that directory over HTTP with the `application/wasm` MIME type. The refresh script is injected only by the development server.

## Environments and permissions

`--production` selects the production ID and public API address. `--release` selects compiler optimizations independently. The default development ID ends in `.dev`. App code can read `option_env!("BIRLINN_APP_ID")`, `option_env!("BIRLINN_ENV")`, `option_env!("BIRLINN_API")` and `option_env!("BIRLINN_APP_NAME")`. These values are compiled into the app. Never place secrets in them.

Set a `features` array in `[app]`, `[development]`, `[production]` or a platform section. Explicit target commands combine those lists with `--features`. For example, edit the existing section to enable only Android photo and network status support.

```toml
[android]
features = ["photos", "network"]
internet = false
```

Network status and internet access are independent. Set `internet = true` to request Android internet access for your own client. Check the resolved graph and the Android permission set before building.

```sh
birlinn tree android
birlinn permissions android
birlinn permissions android --production --features camera,location
```

Set `icons` in `[android]` to a folder of launcher icons the app can switch to, with birlinn-native's `app-icons` feature on. Each icon is a folder named by its id (lowercase letters, digits and `_`) holding its adaptive icon layers: `foreground` and `background`, and optionally `monochrome`, each a PNG or WebP (432 pixels square draws sharp on every density). The app's own icon is `default`. Keep every id in later releases: an update that removes the chosen one leaves the app with no launcher entry until it next starts (by a notification or link), when the app's own comes back. Each icon becomes a launcher entry for the activity, the app's own enabled, and `birlinn_native::app_icon_set` switches between them.

On iOS set `icons` in `[ios]` to a folder of `<id>.png` files, each the finished square icon at 180 pixels with no transparency, with the same ids. The CLI puts each in the bundle at the iPhone's two home-screen sizes and lists it in Info.plist's `CFBundleAlternateIcons`. iPads keep the app's own icon.

Set `min_sdk` in `[android]` to install on Android versions older than API 32, the default. Set `tv = true` and `banner`, a 320x180 PNG, to put the app on Android TV and Fire TV home screens as well as phones. Fire OS 7 is API 28 and Fire OS 8 is API 30. Many Fire TV sticks run 32-bit apps only, so build them with `--abi armeabi-v7a` after `rustup target add thumbv7neon-linux-androideabi`. Fire OS 5 and 6 are API 22 and 25; below 26 needs `tv = true`. [TV apps](../docs/tv.md) lists what works there. On phones the native providers are only tested on API 32 and later.

Set `video_layer = true` to have the device show video itself, behind Rune. Devices without Vulkan need it, because Rune draws on the CPU there and cannot show video frames. It needs a Rune with `RuneVideoLayer`, a transparent window (`transparent(true)`) and no fill behind the video. One video plays at a time, letterboxed over the whole screen.

```toml
[android]
min_sdk = 28
tv = true
banner = "assets/banner.png"
```

Set `notification_icon` in `[android]` to the status-bar icon for the app's notifications: a white silhouette on transparent, as a vector drawable (`.xml`) or a PNG or WebP. The media notification shows it, and with push Firebase's own notifications do too (its `default_notification_icon`). Without it they show the launcher icon, which the status bar draws as a white blob.

Set a `schemes` array in `[app]`, `[development]`, `[production]` or `[android]` for the URL schemes the app opens, such as `schemes = ["myapp"]` in `[development]`. Keep a scheme to one profile when both builds may be installed, or Android asks which should open a link. On Android each scheme gets an intent filter; on iOS they go in Info.plist's `CFBundleURLTypes`, and the bundle is signed after. Either way a link on it reaches Rune's `on_open_url`. A scheme is lowercase and starts with a letter; `http`, `https`, `file`, `content` and `intent` are refused.

Set `strings` in `[ios]` to a folder of `<lang>.lproj` folders (`en.lproj`, `fr.lproj`), each with an `InfoPlist.strings` of the Info.plist texts in that language, such as `"NSContactsUsageDescription" = "Why the app reads contacts.";`. They go in the bundle, and `en.lproj`, which must be there, in Info.plist itself. iOS ends an app that asks for a permission with no reason there. The languages listed are also the ones iOS shows its own screens in over the app.

Set a `redirects` array the same way for where a sign-in opened with `birlinn_native::web_auth` comes back to, each `scheme://host`, such as `redirects = ["myapp://login"]`. On Android they share one small activity, which closes the browser tab and hands the redirect to the running app's `on_open_url`. Only the listed hosts are claimed, so another app may keep other hosts of the same scheme. When every redirect has the same scheme, Chrome's Auth Tab catches any link of that scheme itself and the app gets it the same way. iOS's sign-in session does too, and needs that one scheme (the CLI puts it in Info.plist as `BirlinnRedirectScheme`); the scheme is not registered as the app's own there. A scheme can't be in both `schemes` and `redirects`.

See [provider availability and examples](../native/README.md). A flag enables registration. Your UI chooses when to call a service.

## Inspect the UI

```sh
birlinn inspect tree.json
birlinn snap phone.png --size 390x844 --scale 1
birlinn snap desktop.png --size 1200x800 --scale 1
birlinn inspect android live.xml --device SERIAL
birlinn snap android screen.png --device SERIAL
birlinn logs android --device SERIAL
birlinn snap ios sim.png --device UDID
birlinn logs ios --device UDID
```

Headless inspection and snapshots run the desktop app with Rune tooling and can take `--features` and `--production`. Lab adds scenes like `--scene forms` or `--scene arabic`. Android XML and device screenshots reflect the foreground screen, which can include private data. Logs follow the app process. iOS captures and logs use the simulator.

## Check a target before launching

```sh
birlinn check desktop --production
birlinn check web --features network
birlinn check android --abi arm64-v8a
```

These checks load `birlinn.toml` and use the same environment, feature lists, Cargo lock and Rust targets as the corresponding builds. Mobile and browser checks compile the Rust library. Android needs its SDK and NDK. The check skips device selection, packaging, installation and signing. A later build can still detect linker or host errors.

## Optimize for speed

Use `birlinn build desktop --release` or `birlinn build android --release` when measuring performance. The generated project uses [Cargo’s release defaults](https://doc.rust-lang.org/cargo/reference/profiles.html#release) with `opt-level = 3`, debug assertions off and ordinary integer overflow checks off. The app manifest strips debug information. `--production` controls the app environment separately.

Keep validation of external data and explicit checked arithmetic where correctness depends on them. Use `debug_assert!` for internal consistency checks that are only needed during development. If profiling identifies a hot loop, try iterating over slices so the compiler can prove accesses are in bounds. [Compare compiler settings](../benchmarks/build.md#compare-compiler-settings) on your actual workload before changing a release profile.

The [worker adapter](../src/worker.rs) uses panic unwinding to turn a provider panic into `WorkerError::Stopped`. On targets that support unwinding, keep it if you rely on that behavior. Selecting [`panic = "abort"`](https://doc.rust-lang.org/cargo/reference/profiles.html#panic) terminates the process on panic. This also disables Rune's per-window panic recovery. In a [Windows reading-list comparison](../benchmarks/README.md#panic-behavior-and-file-size), aborting on panic reduced the release executable from 34.53 to 25.68 MiB. Keep unwinding enabled if the app needs to recover from a failed view or worker.

## Build a smaller app

```sh
birlinn build desktop --compact
birlinn build android --compact --abi arm64-v8a
```

`--compact` selects an optimized Rust build with [size optimization](https://doc.rust-lang.org/cargo/reference/profiles.html) and one code generation unit per crate. Windows desktop uses full link-time optimization. Other targets use thin link-time optimization. Linux desktop also strips symbols, so keep a regular build for debugging. It works with an explicit target on `build`, `run`, `dev` and `check`. The CLI supplies the Cargo profile, so existing projects can use it without editing their manifests. Cargo writes to `compact` beside `release`. Android packages it as a release build in a separate staging directory.

This option preserves the selected features, signing rules and app environment. Add `--production` separately when appropriate. Use ordinary development builds for quick iteration. Compact builds can take significantly longer, and compiler choices can affect performance. [Compare the measured files](../benchmarks/README.md#build-size) and test your own app on the intended hardware.

## Use Cargo options

Without a target, `check`, `tree`, `test` and commands with Cargo flags pass through to Cargo with `--locked`. For example, `birlinn tree --depth 1`, `birlinn test --workspace` and `birlinn run -- --help`. Use explicit targets for project configuration. Use Cargo directly to change dependencies and update the lockfile.

[Generated app smoke tests](https://github.com/jtwebman/birlinn/actions/workflows/targets.yml) are manually triggered and do not publish releases.
