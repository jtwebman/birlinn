# Build the reading-list fixtures

These are local comparison builds. Keep the test signing keys and generated dependencies out of source control. We used Windows x64 with Rust 1.98.1, JDK 21, Node 25.8.1, Gradle 9.8.1, Android SDK platforms 36 and 37, build tools 36 and 37, NDK 29.0.14206865 and CMake 4.1.2. Flutter and React Native use their generated Gradle wrappers. Use a short working path on Windows.

Start in the repository root. Each recipe creates a fresh project under the ignored `target` directory. The names determine which packages the [Android harness](android.py) opens. Install only the ARM64 release APKs on an unlocked test phone with `adb -s SERIAL install PATH_TO_APK`. The runner measures existing installations and never signs, installs or uninstalls an app.

## Birlinn

Use the CLI from this checkout. The [template](../cli/reading-list/) includes eight titles. The feature flag repeats them to create 10,000 entries. Keep default native features.

```sh
cargo install --locked --path cli
birlinn new target/benchbooks --template reading-list
cd target/benchbooks
birlinn build android --release --features sample-library
birlinn build desktop --release --features sample-library
```

Use the printed APK path and `target/release/benchbooks.exe` inside the project. The Android application ID is `dev.birlinn.benchbooks.dev`. The generated host uses local test signing.

## Kotlin and Jetpack Compose

Copy the [Compose project](compose/) to `target/compose`. Run `gradle assembleRelease` there and use `build/outputs/apk/release/ReadingList-release.apk`. The fixture uses the Android Gradle plugin 9.4.1, Kotlin Compose compiler plugin 2.4.20, Compose Foundation 1.9.4, a lazy column and R8 shrinking. Package ID `dev.birlinn.compare.compose`.

## Flutter

Use Flutter 3.50.3 stable with Dart 3.14.3. Start from the empty Android and Windows templates.

```sh
flutter create --empty --org dev.birlinn.compare --platforms android,windows --project-name flutterlist target/fl
```

Copy [main.dart](flutter/main.dart) to `target/fl/lib/main.dart`. The measured build resolved `material_ui` 1.14.0. In `android/app/build.gradle.kts` set `minSdk = 32`, `targetSdk = 36` and `ndkVersion = "29.0.14206865"`. Keep the generated local signing option. In `windows/runner/main.cpp` change the initial size to `size(680, 760)`. Run these commands from `target/fl`.

```sh
flutter build apk --release --target-platform android-arm64 --split-per-abi
flutter build windows --release
```

Use `build/app/outputs/flutter-apk/app-arm64-v8a-release.apk` and `build/windows/x64/runner/Release/flutterlist.exe` with its accompanying files. Android package ID `dev.birlinn.compare.flutterlist`.

## React Native

Use the community CLI template with Hermes. The run used React 19.3.0, React Native 0.89.1 and `react-native-safe-area-context` 5.11.1. Keep the template’s release minification setting (off) and the generated debug signing option for local comparison.

```sh
cd target
npx @react-native-community/cli@21.1.2 init ListReact --version 0.89.1 --package-name dev.birlinn.compare.react --directory rn --skip-git-init --pm npm
```

Copy [App.tsx](react/App.tsx) to `target/rn/App.tsx`. In `target/rn/android/build.gradle` set `minSdkVersion = 32`, `targetSdkVersion = 36` and `ndkVersion = "29.0.14206865"`. Keep `compileSdkVersion = 37`. Add `android { externalNativeBuild { cmake { version "4.1.2" } } }` to `android/app/build.gradle`. From `target/rn/android` run `gradlew.bat :app:assembleRelease -PreactNativeArchitectures=arm64-v8a`. Use `app/build/outputs/apk/release/app-release.apk`.

## Electron

Use a clean installation of Electron 45.7.0 and the [plain JavaScript app](electron/). It virtualizes the rows with a scroll viewport and two extra rows on each side. From the repository root on Windows run the following PowerShell commands.

```powershell
npm.cmd install --prefix target/bench-electron --no-fund --no-audit --save-exact electron@45.7.0
node target/bench-electron/node_modules/electron/install.js
Copy-Item -LiteralPath benchmarks/electron -Destination target/bench-electron/node_modules/electron/dist/resources/app -Recurse
```

Run the packaged `dist/electron.exe` directly. Its [resources/app directory](https://www.electronjs.org/docs/latest/tutorial/application-distribution) supplies the app. Use a fresh distribution so a previous app or archive cannot override it.

## Tauri 2

[The Tauri fixture](tauri/) uses the same `index.html` and `app.js` as Electron. The preparer copies
only those two assets, builds the icon resources from the template PNG and creates a new project with
a locked Rust dependency graph. The Android variant adds viewport and system bar spacing. The
[system webview](https://v2.tauri.app/concept/process-model/) is an external runtime. Count the standalone
executable or APK and include the renderer processes when measuring memory.

### Desktop

Run these commands from Birlinn. Use `python3` on Linux. Install WebKitGTK 4.1 development packages
and GTK 3 on Linux or WebView2 and the MSVC build tools on Windows.

```sh
python -B benchmarks/tauri/prepare.py target/tauri-list
cargo +1.99.1 build --locked --release --manifest-path target/tauri-list/Cargo.toml
```

Pass `--tauri target/tauri-list/target/release/tauri-reading-list.exe` to [windows.py](windows.py).
On Linux the executable has no extension. [linux.py](linux.py) starts its own private Xvfb instance
and needs `xvfb` and `xauth`. Supply executable paths for any subset of at least two apps. For example,
set `BOOKS`, `ELECTRON` and `FLUTTER` to the corresponding executable paths and run

```sh
python3 -B benchmarks/linux.py --full "$BOOKS" --electron "$ELECTRON" --flutter "$FLUTTER" \
  --tauri target/tauri-list/target/release/tauri-reading-list --output target/linux.json
```

The runner sums process tree PSS, checks two painted list colors and counts all files in Electron's
and Flutter's deployment folders. Use an isolated Electron distribution. For a Docker check with only
Birlinn variants, use [label.Dockerfile](label.Dockerfile) and override the entry point with `python3`.
Copy executables onto the container filesystem before measuring to avoid timing a Windows bind mount.

### Android

Use JDK 21, Android SDK 37, NDK 29.0.14206865, Node and Rust 1.99.1. Set `ANDROID_HOME`, `JAVA_HOME`,
`NDK_HOME` and `RUSTUP_TOOLCHAIN`. These commands use the local CLI on Windows.

```powershell
python -B benchmarks/tauri/prepare.py --android target/tauri-android
Set-Location target/tauri-android
npm.cmd install --prefix . --save-exact --no-audit --no-fund '@tauri-apps/cli@2.13.1'
& .\node_modules\.bin\tauri.cmd android init --ci
```

In the generated `src-tauri/gen/android/app/build.gradle.kts` set `minSdk = 32` and `targetSdk = 36`.
For local benchmark signing add `signingConfig = signingConfigs.getByName("debug")` inside the release
build type. Leave release optimization enabled. Then run `.\node_modules\.bin\tauri.cmd android build --target aarch64 --apk --ci`.
Check that the APK only contains `arm64-v8a` native libraries. The app ID is `dev.birlinn.compare.tauri`.

After installing all five benchmark apps on a test phone, add `--tauri` to [android.py](android.py) for
`--phase launch` and `--phase drag`. Launch memory includes the isolated WebView renderer. Drag requires
a device exposing per-layer SurfaceFlinger timestamps and Android's last user activity time. It counts
presentations in the final 500 ms before touch release. The older `--phase scroll` interval test requires
enough fresh frames to compute percentiles and will reject a stalled swipe.

## Win32 C++

Use an x64 MSVC developer shell with the Windows SDK. The [Win32 app](win32/main.cpp) uses a native search box and buttons with an owner-drawn, [virtual list box](https://learn.microsoft.com/en-us/windows/win32/controls/lb-setcount). The release build statically links the C runtime. From the repository root with `target` present, run

```bat
cl.exe /nologo /O2 /MT /EHsc /std:c++17 /W4 benchmarks\win32\main.cpp /Fe:target\win32list.exe /Fo:target\win32list.obj /link /SUBSYSTEM:WINDOWS user32.lib gdi32.lib comctl32.lib
```

## WPF C#

Use the .NET 10 SDK and the x64 Windows Desktop Runtime. The [WPF app](wpf/) uses a [recycling ListBox](https://learn.microsoft.com/en-us/dotnet/desktop/wpf/advanced/optimizing-performance-controls). Publish a framework-dependent build to a clean directory.

```powershell
dotnet publish benchmarks/wpf/ReadingList.csproj -c Release -r win-x64 --self-contained false --artifacts-path target/wpf-artifacts -p:DebugType=None -o target/wpf
```

Use `target/wpf/ReadingList.exe` with the other files in that folder.

## macOS and iPhone

We used an Apple M4 Max with macOS 27.2.1, Xcode 27.3, Swift 6.4.4, Rust 1.99.1, Node 24.22.3, CocoaPods 1.17.0 and an iPhone 14 Plus on iOS 27.3. Every app is an arm64 release build. Run the commands from the repository root unless a step says otherwise.

The iPhone apps share one signing step so that signing can't account for differences. Each is built unsigned, then [apple_build.py](apple_build.py) embeds a development profile and signs nested frameworks and the app with `get-task-allow`, so Instruments can attach. Set the same variables as for `birlinn run ios --physical`. A wildcard team profile works for every bundle ID.

```sh
export BIRLINN_IOS_SIGN="Apple Development: NAME (ID)"
export BIRLINN_IOS_PROFILE="PATH_TO.mobileprovision"
```

Install each signed app with `xcrun devicectl device install app --device UDID PATH.app`. The [runner](apple.py) measures installed apps and never installs or removes one.

**Birlinn.** Use `target/benchbooks` from the [Birlinn steps](#birlinn). `birlinn run ios --physical --device UDID --release --features sample-library` builds, signs and installs the app. It also needs `BIRLINN_IOS_ENTITLEMENTS` pointing to a plist with `application-identifier` set to `TEAM.dev.birlinn.benchbooks.dev`, the matching `com.apple.developer.team-identifier` and `get-task-allow`. For macOS run `birlinn build macos --release --features sample-library`. Wrap `target/release/benchbooks` in an `.app` with `mac_bundle` from [apple_smoke.py](../testing/apple_smoke.py) and bundle ID `dev.birlinn.benchbooks.dev`, then sign it with `codesign --force --deep --sign -`.

**SwiftUI.** `python3 -B benchmarks/apple_build.py swiftui target/apple-bench/swiftui` compiles [ReadingList.swift](swiftui/ReadingList.swift) with `swiftc -O` for macOS 14 and iOS 17 and signs the iPhone build. It uses SwiftUI’s lazy `List`. Bundle ID `dev.birlinn.compare.swiftui`.

**Flutter.** Flutter 3.41.6 with Dart 3.11.4. That release predates the `material_ui` package, so replace the [fixture’s](flutter/main.dart) first import with `package:flutter/material.dart`. The widgets are the same.

```sh
flutter create --empty --org dev.birlinn.compare --platforms ios,macos --project-name flutterlist target/apple-bench/flutter
```

Copy the edited `main.dart` to `lib/main.dart`. Xcode 27.3 rejects the template’s deployment targets. In `macos/Runner.xcodeproj/project.pbxproj` set `MACOSX_DEPLOYMENT_TARGET = 12.0` and add `ARCHS = arm64` next to each one. In `ios/Runner.xcodeproj/project.pbxproj` set `IPHONEOS_DEPLOYMENT_TARGET = 15.0`, matching Birlinn. In `macos/Runner/MainFlutterWindow.swift` call `self.setContentSize(NSSize(width: 680, height: 760))` after `setFrame`. Then run `flutter build macos --release` and `flutter build ios --release --no-codesign`, and sign `build/ios/iphoneos/Runner.app` with `apple_build.py sign-ios`. The arm64-only Mac setting also avoids a Flutter 3.41 universal-binary check that misreads current `lipo` output.

**React Native on iPhone.** Use React Native 0.89.1, React 19.3.0 and `react-native-safe-area-context` 5.11.1, as on Android.

```sh
cd target/apple-bench
npx @react-native-community/cli@21.1.2 init ListReact --version 0.89.1 --package-name dev.birlinn.compare.react --directory rn --skip-git-init --pm npm --install-pods false
```

Copy [App.tsx](react/App.tsx) into `rn`, add `react-native-safe-area-context@5.11.1`, run `pod install` in `rn/ios`, then build Hermes release without signing and sign the result.

```sh
xcodebuild -workspace ListReact.xcworkspace -scheme ListReact -configuration Release -sdk iphoneos -destination generic/platform=iOS -derivedDataPath build CODE_SIGNING_ALLOWED=NO PRODUCT_BUNDLE_IDENTIFIER=dev.birlinn.compare.react
```

**React Native on macOS.** [React Native for macOS](https://microsoft.github.io/react-native-macos/) 0.83.2 is the newest release and requires React Native 0.83.10 with React 19.2.0. Leave out `--package-name`. `react-native-macos-init` turns it into a Swift type name.

```sh
cd target/apple-bench
npx @react-native-community/cli@21.1.2 init ListMac --version 0.83.10 --directory rnmac --skip-git-init --pm npm --install-pods false
cd rnmac
npx react-native-macos-init
```

Copy `App.tsx`, add `react-native-safe-area-context@5.11.1`, which supports macOS, and change the window in `macos/ListMac-macOS/AppDelegate.swift` to `.defaultSize(width: 680, height: 760)`. Run `pod install` in `macos`, then build `ListMac-macOS` in Release with `ARCHS=arm64 CODE_SIGNING_ALLOWED=NO PRODUCT_BUNDLE_IDENTIFIER=dev.birlinn.compare.reactmac`. Sign `ListMac.app` ad hoc.

**Tauri.** The macOS build is the standalone Linux and Windows fixture. Wrap the binary like Birlinn’s with bundle ID `dev.birlinn.compare.tauri`.

```sh
python -B benchmarks/tauri/prepare.py target/apple-bench/tauri-mac
cargo build --locked --release --manifest-path target/apple-bench/tauri-mac/Cargo.toml
```

For iPhone, prepare the mobile project and let Tauri CLI 2.13.1 generate and archive the Xcode project. `--mobile` is the same as `--android`. Re-sign `Reading List.app` from `src-tauri/gen/apple/build/tauri-reading-list_iOS.xcarchive/Products/Applications` with `apple_build.py sign-ios`.

```sh
python -B benchmarks/tauri/prepare.py --mobile target/apple-bench/tauri-ios
cd target/apple-bench/tauri-ios
npm install --prefix . --save-exact --no-audit --no-fund @tauri-apps/cli@2.13.1
APPLE_DEVELOPMENT_TEAM=TEAM ./node_modules/.bin/tauri ios init --ci
APPLE_DEVELOPMENT_TEAM=TEAM ./node_modules/.bin/tauri ios build --target aarch64 --ci
```

### Compare Apple compact builds

In `target/benchbooks` run `birlinn build macos --compact --features sample-library` and `birlinn build ios --physical --compact --features sample-library`. The executables are `target/compact/benchbooks` and `target/aarch64-apple-ios/compact/benchbooks`. To measure several builds of one app side by side, copy the signed release `.app` and replace its executable. Give each copy its own `CFBundleIdentifier`, re-sign iPhone copies with `apple_build.py sign-ios`, and wrap Mac executables with `mac_bundle` as above.

For upstream Rune, copy the project without its `target` folder, add `virtual-list` to the shared Rune features and point both Rune packages at a local checkout.

```toml
[patch."https://github.com/anomalyco/rune"]
rune = { path = "../rune-dev/crates/rune" }
rune-notify = { path = "../rune-dev/crates/rune-notify" }
```

To separate the compiler settings, build each variant in its own `--target-dir` with `CARGO_PROFILE_RELEASE_OPT_LEVEL=s`, `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1` and `CARGO_PROFILE_RELEASE_LTO=thin` or `fat`, or with `CARGO_PROFILE_RELEASE_PANIC=abort`. Then compare `strip -x` copies. Run the [runner](apple.py) with the builds as `release=`, `compact=` and so on, and check behavior with `python3 testing/apple_smoke.py --reading-list --compact`.

## Compare release size

From the generated `target/benchbooks` directory, build both versions with the same CLI, lockfile and features. The `--compact` option uses the same native capabilities and keeps its artifacts in a separate profile.

```sh
birlinn build desktop --release --features sample-library
birlinn build desktop --compact --features sample-library
birlinn build android --release --abi arm64-v8a --features sample-library
birlinn build android --compact --abi arm64-v8a --features sample-library
```

Run the [size analyzer](sizes.py) from the repository root. Supply either or both pairs. Each pair takes the regular release first and compact build second. The results go to `target/comparison-sizes.json`.

```sh
python -B benchmarks/sizes.py --windows RELEASE_EXE COMPACT_EXE --android RELEASE_APK COMPACT_APK
python -B benchmarks/windows.py --birlinn RELEASE_EXE --compact COMPACT_EXE
```

For an approximate code breakdown on x64 MSVC, run `cargo rustc --locked --bin benchbooks --release --features sample-library -- -C link-arg=/MAP:benchbooks.map` inside the generated directory. Pass that executable and its matching `--release-map PATH_TO_MAP` to the analyzer. The [link map](https://learn.microsoft.com/en-us/cpp/build/reference/map-generate-mapfile) supplies addresses. We group contributions by archive, crediting the first symbol at each address up to the next address. Padding, folded aliases, inlining and Rust generics limit attribution. Section sizes use exact on-disk lengths. The APK analysis counts actual ZIP entry sizes and checks that only the expected ARM64 library is present.

For target-specific dependencies use `birlinn tree windows` or `birlinn tree android` from the generated project. To inspect the selected graphics backends directly, run

```sh
cargo tree --locked --features sample-library --target x86_64-pc-windows-msvc -e features -i wgpu --depth 1
cargo tree --locked --features sample-library --target aarch64-linux-android -e features -i wgpu --depth 1
```

## Compare compiler settings

To measure search independently of startup or rendering, run `python -B benchmarks/compiler.py` from the repository root. It uses the installed `rustc` and Python’s standard library. The [search benchmark](search.rs) imports the reading-list domain directly and checks every result count. Each process warms up once, then runs 400 searches across 10,000 books. The [runner](compiler.py) rotates six configurations forward and backward. It records the mean nanoseconds per search for each of 12 processes per configuration in `target/compiler/search.json`. The host-specific binary uses instructions supported by the build machine. Keep it local.

To reduce variation on a machine with different kinds of CPU cores, install `psutil==7.2.2` and run `python -B benchmarks/compiler.py --cpu 2` on Windows or Linux. Choose an available logical CPU. The runner pins itself after compilation, and the timed processes inherit that setting. The output for this example is `target/compiler/search-cpu2.json`.

For full Windows app measurements, build the [release and compact fixtures](#compare-release-size) and the [Win32 fixture](#win32-c) first. Use the same generated reading-list project for this additional profile. In its directory, add the following to a local `speed-trials.toml` file.

```toml
[profile.speed-trial]
inherits = "release"
opt-level = 3
lto = "fat"
codegen-units = 1
```

Run the build in that directory. The executable goes under `target/speed-trial`.

```sh
cargo build --config speed-trials.toml --locked --profile speed-trial --bin benchbooks --features sample-library
```

From the repository root, use the same Python environment and display settings as the [Windows comparison](README.md#repeat-the-experiment). Substitute each executable path and leave `RUNE_CPU_FIRST` unset.

```sh
python -B benchmarks/windows.py --birlinn RELEASE_EXE --compact COMPACT_EXE --full-lto SPEED_EXE --win32 WIN32_EXE
```

This compares the ordinary release with two settings changed together, full link-time optimization and one code generation unit per crate. The Windows compact build keeps those settings and changes `opt-level` to `"s"`. The output is `target/comparison-windows.json`.

## Compare CPU painter thread counts

This headless experiment uses Rune’s CPU painter directly on the same 10,000-book screen. It measures how much work to give painting threads before changing any window defaults. Use the CLI from the same checkout. From the repository root on Windows, run

```powershell
birlinn new target/paintbooks --template reading-list
New-Item -ItemType Directory target/paintbooks/src/bin
Copy-Item benchmarks/painter.rs target/paintbooks/src/bin/painter.rs
cargo build --release --locked --manifest-path target/paintbooks/Cargo.toml --features sample-library --bin painter
python -B benchmarks/painter.py target/paintbooks/target/release/painter.exe target/paint-trials --minutes 60
```

Use a fresh output directory per run. Cargo puts the executable in the configured target directory if you have set `CARGO_TARGET_DIR`. The [runner](painter.py) uses Python 3.10 or later. For a smoke test, append `--limit 1`. To stop early, create an empty `STOP` file in the output directory.

- Each group runs one of five window sizes at one of three scroll distances per frame. The [fixture](painter.rs) scrolls down and back, checks its offset, and hashes all the pixels of every frame in a short verification pass. A mismatch rejects the group. The longer pass times 150 frames, checks the first, middle and last images outside the timer, and records nanoseconds.
- The initial sweep uses 1–6, 8, 10 and 12 threads including the caller. Each group shuffles the order. The 12-thread reference matches Rune’s desktop cap on our Windows machine. Compare against an appropriate reference before applying these results to another machine.
- For each thread count the runner divides the median and p95 frame times by their respective reference times within each group. It ranks candidates by the median geometric mean of those two ratios. After three rounds it retests the leaders, nearby counts and a rotating challenger. Regular full sweeps let earlier candidates return.
- Read `report.md` for the paired results and `trials.jsonl` for measurements. `leaders.json` lists candidates with at least three comparisons. Errors go to `errors.jsonl`. The runner stops after four consecutive rejected groups.

Pixel hashes check agreement within a single build. This test excludes OS input, window presentation and physical scanout. A small window can also grow after launch. Validate a promising policy with [windowed motion](#profile-windows-motion), resizing, memory and accessibility checks before changing defaults.

## Compare live Windows paint times

This diagnostic uses a disposable Rune checkout at the revision of the original pool test. The [patch](windows-threads.patch) adds a thread limit and reports the requested pool size. Only the benchmark uses it. The regular CLI and templates keep the upstream pool policy.

Use the `target/paintbooks` project above and a 60 Hz or faster Windows desktop at 100% scaling. The runner expects at least 12 logical CPUs and Python with `psutil==7.2.2`. It raises, resizes and closes its own windows. The largest clients can extend past the display. Let the test finish without switching desktops or covering the windows.

```powershell
git clone --filter=blob:none --no-checkout https://github.com/jtwebman/rune target/paint-rune
git -C target/paint-rune checkout --detach 71a2c486e948dd7645dde1465dab36118a30c6f6
git -C target/paint-rune apply ../../benchmarks/windows-threads.patch
Copy-Item benchmarks/paint_window.rs target/paintbooks/src/bin/paint_window.rs
@'

[patch."https://github.com/anomalyco/rune"]
rune = { path = "../paint-rune/crates/rune" }
rune-notify = { path = "../paint-rune/crates/rune-notify" }
'@ | Add-Content -Encoding ascii target/paintbooks/Cargo.toml
cargo build --release --manifest-path target/paintbooks/Cargo.toml --features sample-library --bin paint_window
python -B benchmarks/paint_window.py target/paintbooks/target/release/paint_window.exe target/window-trials.jsonl
```

Use a new output file for each run. Append `--smoke` for one reference pass. The runner cycles through six pool sizes in rotated order for six rounds. Each size scrolls the list down and back over 60 frames. The test checks each offset, absence of Rune GPU resources, and matching client images at the top before and after scrolling and across runs.

Each JSON line contains one run. Each frame records elapsed nanoseconds since the first draw, nanoseconds from the scroll request to the draw callback, vertical offset, update milliseconds and encode milliseconds. Sum the last two fields to estimate the work Rune reports per frame. Compare the median and nearest-rank p95 within each run. The separate draw intervals include display pacing. None of these values measure physical input-to-display latency.

## Compare scroll copies and full repaints

Use the `target/paintbooks` project from [the headless setup](#compare-cpu-painter-thread-counts). Use the CLI built from this checkout. Build the same fixtures in two revisions with the standard Windows thread policy. Skip the diagnostic patch for this comparison. The commands below use the app's pinned Rune revision as the reference. For the second build, point both Rune packages at a separate local checkout of the candidate via Cargo's `[patch]` section as in the windowed instructions.

```powershell
Copy-Item benchmarks/paint_stages.rs, benchmarks/paint_window.rs target/paintbooks/src/bin/
cargo build --locked --release --manifest-path target/paintbooks/Cargo.toml --features sample-library --bin paint_stages --bin paint_window --target-dir target/reference
# Configure the local candidate in target/paintbooks/Cargo.toml before building the second copy.
cargo build --release --manifest-path target/paintbooks/Cargo.toml --features sample-library --bin paint_stages --bin paint_window --target-dir target/candidate
python -B benchmarks/paint_stages.py target/reference/release/paint_stages.exe target/candidate/release/paint_stages.exe target/stages.jsonl
python -B benchmarks/paint_stages.py target/reference/release/paint_window.exe target/candidate/release/paint_window.exe target/live.jsonl --windowed
```

Use fresh output paths. The live run needs `psutil==7.2.2` and the same desktop conditions as [the pool test](#compare-live-windows-paint-times). It uses Rune's default pool size and alternates which build runs first. Every case scrolls 30 steps down and 30 back. The controller verifies each position and compares the entire client image at the top within and across runs.

Append `--fixed-size` to the live command with a new output file to hold the client at 1366 × 900 and rotate the order of 27, 64, 160 and 192 px steps each round. This puts control and experimental paths in the same process.

The headless run uses 12 threads by default. Set `--reference-threads 4 --candidate-threads 4` for a smaller pool. CPU affinity is separate from the pool size. The runner checks every pixel in a 17-frame verification pass and compares the first, middle and last images in the timed pass. Each scroll case times 100 frames. A zero step alternates between the stated client size and seven eighths of each dimension for 40 frames. The changed stride invalidates the buffer and the fixture asserts that every tile was dirty.

The headless file reports nanoseconds. `first` measures initialization through the first paint in a fresh process. `total` and `p95` exclude that initial frame. The other times are individual stage medians. `update` covers the state change and Rune frame update, `masks` covers glyph mask filling, `bin` groups the scene into tiles, `hash` excludes planning and moving, `plan` identifies reusable regions, `move` copies pixels and `raster` paints dirty tiles. The stage medians need not sum to total frame time.

## Trace runtime work and compare planning

Start with a fresh [reading-list project](#compare-cpu-painter-thread-counts) and the Windows setup above. Use the local Rune `[patch]` entries for both builds, without the thread-limit patch. Check out `b269fa737cd554e9d84cb0799d595f7b6b6879a8` in `target/paint-rune` for the reference and `567c23a9e40ab4f858f04cd12f429bc5b31c97af` for the candidate. For the fixture comparison only, build [the old paint_stages.rs](https://github.com/jtwebman/birlinn/blob/ff609d48193ec519483ed1cb6ab4c5ce766edfa6/benchmarks/paint_stages.rs) and the current one against the reference.

```powershell
Copy-Item benchmarks/paint_stages.rs, benchmarks/paint_window.rs target/paintbooks/src/bin/
cargo build --release --manifest-path target/paintbooks/Cargo.toml --features sample-library --bin paint_window --target-dir target/trace
python -B benchmarks/trace_runtime.py target/trace/release/paint_window.exe target/runtime.txt
```

The [trace runner](trace_runtime.py) rotates four scroll distances in a 1366 ? 900 window over four rounds. Each line contains the scroll step in pixels followed by exclusive view, commit, layout, text, paint, apply and remaining runtime nanoseconds. The runner sets `BIRLINN_RUNTIME_TRACE` to enable Rune's public `on_frame_stage` callback. Keep tracing separate from timing.

For timing, use the [paired commands](#compare-scroll-copies-and-full-repaints) with `--profile perf` in place of `--release` and `perf` in the output paths. Copy this profile from the tested Rune workspace to the generated Cargo.toml first. Let Cargo update the generated lockfile once after changing the local patch. Append `--fixed-size` to the windowed command. For the four-thread comparison use `--rounds 4 --reference-threads 4 --candidate-threads 4` on a process restricted to logical CPUs 0, 2, 4 and 6.

```toml
[profile.perf]
inherits = "release"
opt-level = 3
codegen-units = 16
lto = false
debug = false
strip = "none"
incremental = false
```

## Profile Windows startup

The published cross-framework run used automatic handoff. To reproduce it, remove the desktop-only `let app = app.cpu_first(...)` line and its `#[cfg(...)]` attribute from the disposable project’s `src/lib.rs`. For the original GPU-first baseline, build a second copy that also omits the desktop `rune` dependency containing `cpu-boot`. Keep the shared dependency and lockfile unchanged. Copy that baseline executable to its own folder for `--birlinn-before`. Leave `RUNE_CPU_FIRST` unset. New projects default to CPU painting.

For an independent check of the two rendering paths, generate a separate project with the current CLI. Replace only the desktop entry point in this disposable project with [profile.rs](profile.rs).

```powershell
birlinn new target/tracebooks --template reading-list
Copy-Item benchmarks/profile.rs target/tracebooks/src/main.rs
Push-Location target/tracebooks
birlinn build desktop --release --features sample-library
Pop-Location
python -B benchmarks/profile_windows.py target/tracebooks/target/release/tracebooks.exe
python -B benchmarks/profile_windows.py target/tracebooks/target/release/tracebooks.exe --memory
```

Use the printed executable path if you set `CARGO_TARGET_DIR`. The [profiler](profile_windows.py) sets `RUNE_CPU_FIRST` only on its child processes. It primes both modes and alternates launch order across six pairs. The same binary runs with `off` for the direct GPU path and `auto` for Rune’s automatic selection. The script expects a Windows desktop with a hardware GPU and a CPU-renderable first frame.

The entry point wraps the template’s real state and view functions with Rune’s public launch marks. It uses orderly exit so it can write the marks after closing. The profiler waits three seconds before capturing the window once to verify the list. It writes millisecond timestamps relative to process creation in `target/comparison-profile.json`. For durations, subtract the corresponding marks within each launch before taking the median. A renderer presentation or an input-ready mark does not measure physical display or end-to-end input latency.

The separate `--memory` run compares `only` and `auto` with the same priming and rotation. It samples the single process’s private committed bytes three seconds after the launch call returns, before capturing the list, and saves `target/comparison-memory.json`. It checks that only the automatic runs handed off to the GPU. The cross-framework runner uses a different sampling point, three seconds after list detection.

## Compare Windows footprint and startup

Use the 10,000-book [reading-list setup](#compare-cpu-painter-thread-counts) on a 100% scale Windows desktop, Python 3.10+ with `psutil` and Rust 1.99.1 MSVC. Use a separate Rune worktree and the two Cargo `[patch]` entries from the [windowed setup](#compare-live-windows-paint-times), without the thread-limit patch. Start with Rune `f3c70c408baea7491b595e45acbb6b7d2004daec`. Build each variant in a new output directory. From Birlinn's root, run

```powershell
Copy-Item benchmarks/profile.rs target/paintbooks/src/bin/profile.rs
$dest = Join-Path $PWD target/stock
New-Item -ItemType Directory $dest
cargo rustc --release --manifest-path target/paintbooks/Cargo.toml --features sample-library --bin paintbooks --target-dir $dest -- -C "link-arg=/MAP:$dest/app.map"
Copy-Item "$dest/release/paintbooks.exe" "$dest/currentbooks.exe"
cargo build --locked --release --manifest-path target/paintbooks/Cargo.toml --features sample-library --bin profile --target-dir $dest
Copy-Item "$dest/release/profile.exe" "$dest/profile.exe"
```

Repeat with `$dest` set to `target/variant`. Change one thing at a time.

- For Windows font fallback, replace only `"embedded-fonts"` with `"text-full"` in the generated project's shared Rune dependency. Keep `text-edit` and `accessibility` enabled. For an actual cross-platform project, keep `embedded-fonts` enabled on other platforms using a `[target.'cfg(not(target_os = "windows"))'.dependencies]` entry for the same Rune revision. Verify typography, layout and script coverage on each supported system.
- For the keyboard experiment, keep the original fonts and switch the local Rune checkout to `4b4003e71f1e51b4d546a268ecd6b3e5ff8454d7`. No changes to Birlinn are needed.

```powershell
python -B benchmarks/footprint_windows.py target/stock target/variant target/footprint.json
```

[The runner](footprint_windows.py) measures file size and reports linker-map estimates from the ordinary application. It warms each instrumented app once, alternates the order of eight pairs and checks the renderer and list. Only compare builds within the same run. It samples private committed bytes after three seconds, before asking Windows to capture the client. The marks in milliseconds come from [profile.rs](profile.rs). First presentation and input readiness are Rune events. Disk cold starts, physical scanout and input latency require separate tests.

### Isolate the Win32 layout cache

Apply the following diagnostic only in disposable stock and candidate Rune worktrees. In each, set `$fixture` to the absolute path of [windows_layout.rs](windows_layout.rs) from this checkout. From each Rune root run

```powershell
Add-Content -LiteralPath crates/rune-window/Cargo.toml -Encoding ascii -Value @('', '[dev-dependencies.procwatch]', 'path = "../procwatch"')
Get-Content -Raw $fixture | Add-Content -LiteralPath crates/rune-window/src/win32/keyboard/tests.rs -Encoding ascii
$env:PROFILE_OUTPUT = Join-Path $PWD layout.txt
cargo test -p rune-window --lib --features windows --profile perf measure_layout_cache -- --test-threads=1 --nocapture
Get-FileHash $env:PROFILE_OUTPUT
```

Keep the active keyboard layout unchanged between runs. The test warms it once, rebuilds it 51 times and reports live Rust heap growth before dropping each result. Compare the digests of the sorted modifier and number-pad mappings and the reported AltGr flag. Time includes allocation counting. For the reported pairs, save each test executable printed by Cargo, prime each one, then alternate them for eight rounds with the same test filter and a separate output path for each build. Windows can warm this cache in a background thread, so a shorter build time does not imply an earlier frame.

## Compare Windows runtime builds

Use the [Windows footprint setup](#compare-windows-footprint-and-startup) with Rust 1.99.1 MSVC and Python 3.10+ with `psutil==7.2.2`. Use the CLI from this checkout, a fresh `target/paintbooks` reading list, and both local Rune patch entries from the [window setup](#compare-live-windows-paint-times). Skip the thread-limit patch. Set Windows scaling to 100% and leave the test windows visible. Install `rustfilt` to estimate code by module.

```powershell
cargo install rustfilt --version 0.2.2 --root target/runtime-tools
git -C target/paint-rune checkout --detach 2fec5e60fed9268a594fad2dac4eadf20538c7a8
Add-Content -LiteralPath target/paintbooks/Cargo.toml -Encoding ascii -Value @('', '[dependencies.procwatch]', 'path = "../paint-rune/crates/procwatch"')
foreach ($bin in 'profile','runtime_heap','paint_stages') {
    Copy-Item "benchmarks/$bin.rs" "target/paintbooks/src/bin/$bin.rs"
}
# Use the same uninstrumented live scroll driver as the recorded runs.
Invoke-WebRequest -UseBasicParsing https://raw.githubusercontent.com/jtwebman/birlinn/ff609d48193ec519483ed1cb6ab4c5ce766edfa6/benchmarks/paint_window.rs -OutFile target/paintbooks/src/bin/paint_window.rs
Copy-Item target/paintbooks/src/ui/mod.rs target/keys.rs
Invoke-WebRequest -UseBasicParsing https://raw.githubusercontent.com/jtwebman/birlinn/342c4deebea33b519aac3e28d65f3863df14bc68/cli/reading-list/src/ui/mod.rs -OutFile target/base.rs
Copy-Item target/base.rs target/paintbooks/src/ui/mod.rs
Copy-Item target/paintbooks/Cargo.toml target/base.toml
```

Use `procwatch` only in the benchmark project. Start each variant from `base.rs` and `base.toml`. Keep the same release profile, sample data and local Rune revision except where indicated.

| Directory | Change from base |
| --- | --- |
| `base` | Original `virtual_rows` key callback |
| `direct` | Remove `"partial-damage"` and `"retained-paint"` from the shared Rune features |
| `small` | Set `opt-level = "s"` in both `[profile.release.package.rune]` and `[profile.release.package.rune-core]` |
| `keys` | Copy `target/keys.rs` back to `target/paintbooks/src/ui/mod.rs` |
| `fonts` | Apply the [Inter change](https://github.com/jtwebman/rune/compare/a180f9a0893779fdc76c3125c56f6e316966ecfd...ecc62268c0cae009c3c97ea9883dc4d1978fd6dd) on top of base using `git -C target/paint-rune cherry-pick ecc62268c0cae009c3c97ea9883dc4d1978fd6dd` |
| `latest` | Check out Rune `a180f9a0893779fdc76c3125c56f6e316966ecfd` with no patch to the font code |
| `full` | Use the same Rune revision as `latest` and add `"uber-shaders"` to the shared Rune features. Only file size was measured |

For each build change `$name` and use a separate, empty Cargo target directory. Cargo can reuse stale binaries if projects share a package name and target directory. The runner records SHA-256 hashes and warns about duplicate files. Use the same `paint_stages.rs` in every directory. Check that its scroll path calls `update_if` and returns `false`. An older driver calls `update`, which rebuilds the view during scroll while producing the same images.

```powershell
$name = "base"
$dest = Join-Path $PWD "target/$name"
New-Item -ItemType Directory $dest
cargo rustc --release --manifest-path target/paintbooks/Cargo.toml --features sample-library --bin paintbooks --target-dir $dest -- -C "link-arg=/MAP:$dest/app.map"
Copy-Item "$dest/release/paintbooks.exe" "$dest/currentbooks.exe"
cargo build --release --locked --manifest-path target/paintbooks/Cargo.toml --features sample-library --bin profile --bin runtime_heap --bin paint_stages --bin paint_window --target-dir $dest
foreach ($bin in 'profile','runtime_heap','paint_stages','paint_window') {
    Copy-Item "$dest/release/$bin.exe" $dest
}
```

Use fresh JSON output paths. For paired launch runs, `footprint_windows.py` primes each executable once and alternates eight pairs. For a larger comparison, `runtime_windows.py` rotates build order. Keep the mouse away from the list during live checks.

```powershell
$builds = @('target/base','target/direct','target/small','target/keys')
$demangler = "target/runtime-tools/bin/rustfilt.exe"
python -B benchmarks/runtime_windows.py code target/code.jsonl @builds target/fonts --rustfilt $demangler
python -B benchmarks/runtime_windows.py heap target/heap.jsonl @builds target/fonts
foreach ($mode in 'launch','paint','live') {
    python -B benchmarks/runtime_windows.py $mode "target/$mode.jsonl" @builds
}
python -B benchmarks/paint_stages.py target/base/paint_window.exe target/keys/paint_window.exe target/retest.jsonl --windowed --fixed-size --rounds 6
python -B benchmarks/runtime_windows.py code target/shaders.jsonl target/latest target/full --rustfilt $demangler
foreach ($variant in 'fonts','latest') {
    python -B benchmarks/footprint_windows.py target/base "target/$variant" "target/$variant-pairs.json"
}
python -B benchmarks/footprint_windows.py target/base target/latest target/repeat-pairs.json
foreach ($mode in 'code','heap','paint') {
    python -B benchmarks/runtime_windows.py $mode "target/dev-$mode.jsonl" target/base target/latest --rustfilt $demangler
}
```

`code` reads the release executable and its MSVC map. `--rustfilt` also works with `sizes.py --windows ... --release-map ...`. Module estimates assign each span in the `rune` and `rune_core` archives to its first matching demangled path, including type references and unwind helpers. Inlining and folded symbols make the boundaries approximate.

`heap` measures successful allocations and reallocations on the calling thread. Start after creating the runtime and attaching text. Measure `frame` alone initially, then each filter update through the end of its frame. A reallocation counts its full new size as allocated and its old size as freed. The CPU painter and image hash run after each measurement. `launch` measures the instrumented window separately. For `paint` compare the same viewport, step and repeat across builds. The verification pass hashes every frame. Timed passes hash the beginning, midpoint and end. `live` measures update plus encode time for 60 frames per step and counts gaps above 25 ms.

### Attribute runtime code and test retained region updates

Use [the same release setup](#compare-windows-runtime-builds) with these changes. Start with a fresh reading list from Birlinn `e5249d71e`, **keep its stack keys** and use the current versions of all four benchmark drivers, including `paint_window.rs`. Use `target/paint-rune` for the local Rune [Cargo overrides](#compare-live-windows-paint-times) and `procwatch`. Keep embedded fonts, accessibility, editing, retained paint, partial damage and CPU rendering in every build.

Build a plain release and the four drivers for each row using the commands above. Give each build its own empty target directory. Run the first two on [Rune edb144ea0](https://github.com/anomalyco/rune/commit/edb144ea0e57f5d436500664d5cbbbdef01599b2) and the last two on [the experimental branch](https://github.com/jtwebman/rune/compare/edb144ea0e57f5d436500664d5cbbbdef01599b2...dfee29714965f9d3be06b58fdce8c779a8283258). The Rune feature is available only on that branch.

| Directory | Rune revision | Changes for both the normal app and benchmark drivers |
| --- | --- | --- |
| `base` | `edb144ea0e57f5d436500664d5cbbbdef01599b2` | None |
| `abort` | Same as base | Set `panic = "abort"` in the generated app's existing `[profile.release]` section. Restore the original profile immediately after building this row. |
| `lean` | `dfee29714965f9d3be06b58fdce8c779a8283258` | Keep `default-features = false` and the same features as base |
| `enabled` | Same as lean | Also enable `rune/retained-splice` |

From the Birlinn root, compare the four releases in the same run and check UI Automation after the timed runs. Both Rune revisions have the same method definitions, so they can use a common source index. For other comparisons, pass the checkout that built the executables. `--runtime-source` is optional and requires `code` and `--rustfilt`.

```powershell
$builds = @('target/base','target/lean','target/abort','target/enabled')
python -B benchmarks/runtime_windows.py code target/modules.jsonl @builds --rustfilt target/runtime-tools/bin/rustfilt.exe --runtime-source target/paint-rune
foreach ($mode in 'heap','paint','launch','live') {
    python -B benchmarks/runtime_windows.py $mode "target/modules-$mode.jsonl" @builds
}
foreach ($build in $builds) {
    .\benchmarks\accessibility_windows.ps1 -Exe "$build/currentbooks.exe"
}
python -B -m unittest discover -s benchmarks -p test_runtime_map.py
```

[The source index](runtime_map.py) searches inherent `RuntimeCore` implementations and attributes each method to a runtime subdirectory only when the definitions agree. Other direct symbols use their demangled module paths. Unresolved methods and symbols that only mention a runtime type have their own buckets. MSVC cleanup handlers are charged to their parent and also shown as a separate subtotal. Do not add this subtotal or the largest methods to the subsystem totals.

To exercise the region API itself, run the integration test from the patched Rune checkout. We used `CARGO_PROFILE_TEST_DEBUG=0` for the native tests. On this revision, bare `--no-default-features` leaves the workspace test helpers without `serde_json`. Include `json` in the test commands. The measured reading-list builds omit it.

```powershell
$features = "json,accessibility,embedded-fonts,partial-damage,retained-paint,text-edit,cpu-boot"
cargo test --locked -p rune --test retained_splice --no-default-features --features $features
cargo test --locked -p rune --test retained_splice --no-default-features --features "$features,retained-splice"
```

### Measure automatic retained regions on Windows

Start with the [runtime setup](#compare-windows-runtime-builds) on Rust 1.99.1 MSVC, generating a project named `currentbooks` from the reading-list template at Birlinn `edca9c627`. Keep the template's current keys and CPU settings. Use `crate-type = ["rlib"]` in the disposable project's `[lib]` so the Windows test builds only the Rust library. Keep the same `procwatch` dependency and local overrides for `rune` and `rune-notify`. Use two clean checkouts and separate Cargo targets.

| Source | Binaries |
| --- | --- |
| [Rune dev f5903c6e9](https://github.com/anomalyco/rune/commit/f5903c6e9de3e017960b2485f270ff46881a1cd1) | `currentbooks` and `minimal_window` |
| [Automatic detection 75cc20faf](https://github.com/jtwebman/rune/compare/f5903c6e9de3e017960b2485f270ff46881a1cd1...75cc20faf719552dcf112f954753ec5d0dbb81a4) | Same plus `with_region` |

Copy [minimal_window.rs](minimal_window.rs) into each project's `src/bin`. For the standalone positive control, copy [retained_late.rs](https://github.com/jtwebman/rune/blob/75cc20faf719552dcf112f954753ec5d0dbb81a4/crates/rune/tests/public_api/retained_late.rs) to `src/bin/with_region.rs` and replace `#[test]` and the following function signature with `fn main() {`. Run that binary in a fresh process so another test cannot have set the flag. Require exit code zero.

| Mode | Single label | Reading list | Late region |
| --- | --- | --- | --- |
| Ordinary release | `tiny` | `regular` | |
| ThinLTO | `minimal` | `stock`, `auto` | `with-region` |
| Full LTO | `fat-mini`, `fat-mini-auto` | `fat-base`, `fat-auto` | `fat-active` |
| Compact | `compact-mini`, `compact-mini-auto` | `compact-base`, `compact-auto` | |

Names ending in `auto` and both late-region builds use the patch. Use the same `sample-library` feature and unwinding in every build. The Windows PowerShell 5.1 command below runs from the generated project with a fresh output folder for each case. Set `$bin` and `$case` according to the tables and use `ordinary`, `thin`, `full` or `compact` for `$mode`. For compact, use the Windows CLI settings. The environment variable for the full link keeps dependency bitcode available and the final `-C lto=fat` overrides ThinLTO on the binary.

```powershell
$bin = 'currentbooks'
$case = 'fat-base'
$mode = 'full'
$dest = (New-Item -ItemType Directory "../$case").FullName
$opts = @('--release')
$outputProfile = 'release'
$extra = @()
if ($mode -eq 'compact') {
    $outputProfile = 'compact'
    $opts = @('--profile','compact','--config','profile.compact.inherits=\"release\"',
              '--config','profile.compact.opt-level=\"s\"','--config','profile.compact.lto=\"fat\"',
              '--config','profile.compact.codegen-units=1')
}
if ($mode -eq 'full') { $extra = @('-C','lto=fat') }
$old = $env:CARGO_PROFILE_RELEASE_LTO
try {
    $env:CARGO_PROFILE_RELEASE_LTO = if ($mode -in 'thin','full') { 'thin' } else { $null }
    cargo +1.99.1 rustc @opts --features sample-library --bin $bin --target-dir "$dest/build" -- @extra -C "link-arg=/MAP:$dest/app.map"
    if ($LASTEXITCODE) { throw "Build failed for $case" }
    Copy-Item "$dest/build/$outputProfile/$bin.exe" "$dest/currentbooks.exe"
} finally {
    $env:CARGO_PROFILE_RELEASE_LTO = $old
}
```

The recorded full-LTO label and headless controls invoked `rustc` directly with the corresponding ThinLTO `rune` rlib, `-C opt-level=3 -C lto=fat -C strip=debuginfo` and `-C link-arg=/STACK:16777216`. The example uses Cargo to resolve those dependencies. Match the build type and compare within each pair. Linker layout and exact byte totals can vary.

From Birlinn, use `link` for a symbol-based estimate across all objects, including the merged full-LTO object. Use `code` for archive attribution with ordinary and ThinLTO builds. The two modes have different scopes. For this patch the same method index works for both revisions. Run `visible` on the four reading-list binaries once all compilation and UI checks finish. It primes each, rotates launch order, polls client pixels for the first books and measures private bytes three seconds later.

```powershell
$tools = @('--rustfilt','target/runtime-tools/bin/rustfilt.exe','--runtime-source','target/paint-rune')
python -B benchmarks/runtime_windows.py code target/objects.jsonl target/tiny target/regular target/minimal target/stock target/auto @tools
$apps = @('target/regular','target/fat-base','target/compact-base','target/compact-auto')
$others = @('tiny','minimal','stock','auto','with-region','fat-auto','fat-mini','fat-mini-auto','fat-active','compact-mini','compact-mini-auto') | ForEach-Object { "target/$_" }
python -B benchmarks/runtime_windows.py link target/methods.jsonl @apps @others @tools
foreach ($dir in $apps) {
    .\benchmarks\accessibility_windows.ps1 -Exe "$dir/currentbooks.exe"
}
python -B benchmarks/runtime_windows.py visible target/visible.jsonl @apps
python -B -m unittest discover -s benchmarks -p test_runtime_map.py
```

From each Rune checkout, run `cargo +1.99.1 test --locked -p rune --test public_api --no-default-features --features json,accessibility,embedded-fonts,partial-damage,retained-paint,text-edit,cpu-boot -- --test-threads=1` with `CARGO_PROFILE_TEST_DEBUG=0`. The extra `json` feature supplies the test helpers. The reading-list binaries omit it.

### Trace which crates ship in a Windows label

Use the [Windows runtime setup](#measure-automatic-retained-regions-on-windows) with Rust 1.99.1, Birlinn `f3891ad8e` and the same `minimal_window.rs`. Both test windows use `CpuFirst::Only`. All runs use `default-features = false`. Use Rune commit `023299bd22a950b211a8cdc5b0e0d01779859500` (first probe on `524e234c44cdb0ee55c311e1fdaac713270fbd7f`) with the experimental switch **off** for regular controls. Use that commit with `rune/windows-software-only` for the first software probe, and `a1bfdc2b32ebcc60585eb62e85101b4c6ac777f8` with the same switch for the second. Both commits are on [the experimental branch](https://github.com/jtwebman/rune/compare/524e234c44cdb0ee55c311e1fdaac713270fbd7f...a1bfdc2b32ebcc60585eb62e85101b4c6ac777f8).

Use a fresh generated `currentbooks` for the reading-list settings. Copy its `build.rs` and `src/bin/minimal_window.rs` into separate standalone projects for the other settings. Give each a Cargo manifest like this one, adjusting the local Rune path as needed.

```toml
[workspace]
resolver = "3"

[package]
name = "currentbooks"
version = "0.1.0"
edition = "2024"

[dependencies]
rune = { path = "../paint-rune/crates/rune", default-features = false, features = ["cpu-boot", "accessibility", "text-system"] }

[profile.release]
strip = "debuginfo"
```

| Result directories | Project settings |
| --- | --- |
| `stock`, `software`, `strict`, `abort` | Reading-list project with `sample-library`. Build `minimal_window`, then `currentbooks` in a separate directory with suffix `-list`. Only `abort` and `abort-list` set `panic = "abort"` in the release profile. |
| `no-edit` | Standalone with `embedded-fonts` in place of `text-system` and both `partial-damage` and `retained-paint` enabled |
| `lean-stock`, `lean` | Standalone with `embedded-fonts` in place of `text-system` |
| `os-stock`, `os-text` | Standalone as shown |
| `os-compact-stock`, `os-compact` | Standalone as shown, with Windows compact settings |

Use the preceding Cargo command with `$mode = 'ordinary'` except for the two compact runs. Omit `--features sample-library` on standalone projects. Add `--features rune/windows-software-only` for `software`, `no-edit`, `lean`, `os-text`, `os-compact` and `strict`, including their list counterparts where applicable. Ensure each directory has its own executable and corresponding link map.

```powershell
$dirs = @('stock','software','strict','abort','no-edit','lean-stock','lean','os-stock','os-text','stock-list','software-list','strict-list','abort-list')
$builds = $dirs | ForEach-Object { "target/$_" }
python -B benchmarks/linked_crates.py target/linked.json @builds --rustfilt target/runtime-tools/bin/rustfilt.exe
foreach ($dir in $dirs + @('os-compact-stock','os-compact')) {
    $label = $dir -notlike '*-list'
    .\benchmarks\accessibility_windows.ps1 -Exe "target/$dir/currentbooks.exe" -Label:$label
}
```

The analyzer counts function spans once by object, assigning padding and folded aliases to the first symbol. Cleanup handlers and font-library references are independent, overlapping estimates. The map's `.xdata` is inside the executable's `.rdata`. Full LTO merges objects, so the compact rows report only PE sizes and hashes. We compared `paint_window.sample` client hashes at 680 x 760, after resizing to 960 x 820 and after restoring 680 x 760 at 100% scale.

## Profile Windows motion

Use the same Python environment as for the startup tests. On an interactive desktop at 100% scaling, let the runner place its own app above other windows. Leave the mouse and keyboard alone during the eight runs. Close background jobs and use a 60 Hz primary display to reproduce the timing thresholds.

```powershell
birlinn new target/motionbooks --template reading-list
Copy-Item benchmarks/motion.rs target/motionbooks/src/main.rs
Push-Location target/motionbooks
birlinn build desktop --release --features sample-library
Pop-Location
python -B benchmarks/motion_windows.py target/motionbooks/target/release/motionbooks.exe
```

The [motion app](motion.rs) reports drawn frames and the positions of the actual scroll viewport and animated indicator. The [runner](motion_windows.py) checks these and whether Rune switched to the hardware GPU. It writes trial summaries to `target/comparison-motion.json` and local frame logs to `target/motion-*.txt`. If a screen lock or another app covers the window during the test, repeat it.

Power sensors are optional. On a compatible machine, append `--cpu-package RAPL_Package0_PKG --gpu-pci 0000:06:00.0` to the Python command, substituting the local [Energy Meter](https://learn.microsoft.com/en-us/windows-hardware/drivers/powermeter/energy-meter-interface) channel and the GPU address Rune prints on startup. Find channels with `(Get-Counter -ListSet 'Energy Meter').PathsWithInstances`. The [sensor reader](power_windows.py) converts the Windows counter’s picowatt-hour difference over the interval to average watts. The [NVIDIA NVML power query](https://docs.nvidia.com/deploy/nvml-api/latest/api/group__nvmlDeviceQueries.html) provides one-second average board readings on the tested RTX 3060. The runner averages five samples. Both readings include unrelated activity.

## Profile Windows memory

Use the same Windows setup as the motion test, with a hardware GPU, 100% display scaling and Python’s `psutil`. From the repository root run the following in PowerShell.

```powershell
birlinn new target/membooks --template reading-list
Copy-Item benchmarks/residency.rs target/membooks/src/main.rs
Push-Location target/membooks
birlinn build desktop --release --features sample-library
Pop-Location
python -B benchmarks/residency_windows.py target/membooks/target/release/membooks.exe
```

Pass the printed executable path if using a shared target directory. The [runner](residency_windows.py) launches the [instrumented app](residency.rs) once per policy. It clears the renderer override for the default run, then tests automatic handoff and direct GPU startup. It checks the first rows, requests five scrolls to 12,000 pixels and back, and verifies the peak offset and return to the top. Keep the test window visible.

Rune samples the CPU glyph cache and logical GPU resources on the return frame. The runner waits two seconds before sampling Windows private committed bytes. It saves `target/windows-residency.json`. The two data vectors count allocated capacity only. Other app state, the renderer, allocator and drivers have separate costs. See [the results](README.md#where-memory-increased).

## Check accessibility actions

Use fresh, disposable reading-list builds with `sample-library`. Both checks change the first book’s state in memory, verify **2499 read**, and select **Finished**. Run these outside timed comparisons.

On Windows pass the generated executable to [the UI Automation script](accessibility_windows.ps1). It starts its own process, sets an unmatched query, searches for a title, clears the field and invokes the accessible toggle patterns.

```powershell
.\benchmarks\accessibility_windows.ps1 -Exe target/benchbooks/target/release/benchbooks.exe
```

On Android use an unlocked test device with the development APK installed. [Build the probe](accessibility_android/build.py) with Python, JDK 17, Android SDK platform 36 and Build Tools 36.0.0. Set `JAVA_HOME` and `ANDROID_HOME`. The [instrumentation](accessibility_android/ReaderProbe.java) tests real accessibility actions on the foreground reading list. It has a separate package and temporary signing key. Use a device where `dev.birlinn.benchprobe` is unused.

```sh
python -B benchmarks/accessibility_android/build.py
adb -s SERIAL install target/reader-probe.apk
adb -s SERIAL shell am start -W -S -n dev.birlinn.benchbooks.dev/dev.birlinn.host.BirlinnActivity
adb -s SERIAL shell am instrument -w -e app dev.birlinn.benchbooks.dev dev.birlinn.benchprobe/.ReaderProbe
adb -s SERIAL uninstall dev.birlinn.benchprobe
```

Substitute the device serial and your app’s development ID. Look for `PASS` in the instrumentation result. On our Pixel, `ACTION_CLICK` worked even though the exported toggle nodes reported `clickable=false`. Verify the spoken experience, focus movement and state changes separately with a screen reader. See [Rune UI and the Rust core](../docs/ui.md).

## Verify the workload

On each fresh launch confirm the heading reads **Reading list** and the count is **2500 read**. The first row should be **Salt and Stars**. Select it, verify **2499 read**, then choose **Finished** and check that **North of June** comes first. Search **June** to verify filtering. Restart the app to reset it before [measuring](README.md).

The fixtures share behavior, approximate layout and row heights. They use platform fonts, scrolling defaults and native release conventions. Generated dependency versions can drift, so record resolved versions when repeating the experiment.
