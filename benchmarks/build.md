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

## Verify the workload

On each fresh launch confirm the heading reads **Reading list** and the count is **2500 read**. The first row should be **Salt and Stars**. Select it, verify **2499 read**, then choose **Finished** and check that **North of June** comes first. Search **June** to verify filtering. Restart the app to reset it before [measuring](README.md).

The fixtures share behavior, approximate layout and row heights. They use platform fonts, scrolling defaults and native release conventions. Generated dependency versions can drift, so record resolved versions when repeating the experiment.
