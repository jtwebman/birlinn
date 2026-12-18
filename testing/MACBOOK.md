# Test Birlinn on a MacBook

Run the counter and the 10,000-book reading list on **macOS and an iPhone Simulator**.
The Apple adapter is experimental. The main things to verify are native controls,
scrolling, text entry, and whether replay reaches the same state. No physical iPhone
or signing credentials are required.

If the tools and local Appium server are already set up, run this from the repository root.

```sh
python3 testing/apple_smoke.py --reading-list
```

## 1. Prepare the Mac

Use a fresh checkout or update a clean checkout of `main` with `git pull --ff-only`.

```sh
git clone --branch main https://github.com/jtwebman/birlinn.git birlinn-apple-check
cd birlinn-apple-check
git rev-parse --short HEAD
```

Install full Xcode, open it once to finish setup, and install an iOS Simulator runtime.
Use Python 3.10 or newer and a current stable Rust toolchain with rustup.
Check that Xcode is selected and that at least one iPhone simulator is available.

```sh
xcode-select -p
xcodebuild -version
xcrun simctl list devices available
python3 --version
rustc -Vv
if [ "$(uname -m)" = arm64 ]; then
  rustup target add aarch64-apple-ios-sim
else
  rustup target add x86_64-apple-ios
fi
```

## 2. Check builds without launching apps

These checks can run before installing Appium. The first build downloads dependencies.
The helper builds the CLI from this checkout, then generates new starter projects with
the dependencies pinned in the templates. It leaves existing projects alone.

```sh
cargo test --locked --manifest-path cli/Cargo.toml
python3 testing/apple_smoke.py --reading-list --build-only
BIRLINN_TEST_CLI="$PWD/cli/target/debug/birlinn" python3 -B -m unittest discover -s testing
```

Expect four `built` results. The Python suite uses simulated Apple sessions.
Continue below to test native input and accessibility.

## 3. Start Appium in the first terminal

Use Node and npm versions that meet the [Appium requirements](https://appium.io/docs/en/latest/quickstart/requirements/).
The following commands keep Appium and its drivers under the ignored `target` directory.
Run each driver install once. On later runs, set the two variables again and start the server.

```sh
export APPIUM_HOME="$PWD/target/apple-drivers"
APPIUM="$PWD/target/apple-tools/node_modules/.bin/appium"
npm install --prefix "$PWD/target/apple-tools" appium
"$APPIUM" driver install mac2
"$APPIUM" driver install xcuitest
"$APPIUM" driver list --installed
"$APPIUM" --address 127.0.0.1 --port 4723
```

Keep the server running. Follow the [Mac2 accessibility instructions](https://appium.github.io/appium-mac2-driver/latest/guides/accessibility-permission/)
if macOS prompts for permission or the driver cannot interact with the app.
If Appium reports `Timed out while enabling automation mode`, run
`sudo automationmodetool enable-automationmode-without-authentication` in a terminal, or
watch for the password prompt each time the Mac driver starts.
The helper creates and closes a [Mac2](https://appium.github.io/appium-mac2-driver/latest/reference/capabilities/)
or [XCUITest](https://appium.github.io/appium-xcuitest-driver/latest/reference/capabilities/)
session for each app. It uses the local server's default base path.

## 4. Exercise both platforms in a second terminal

From the same repository root, keep the Mac unlocked and leave the test apps in
the foreground while the tests run.

```sh
python3 testing/apple_smoke.py --reading-list
```

The Mac app is packaged and signed locally with an ad hoc signature. For iOS the helper
prefers a booted iPhone simulator, otherwise it boots the first available iPhone simulator.
To select one, append `--simulator <UDID>` using the ID from `xcrun simctl list devices available`.
To isolate a failure, append `--platform macos` or `--platform ios`. Omit `--reading-list`
for a quick counter check. Append `--compact` to test the stripped, full-LTO builds from
`birlinn build --compact` instead of debug builds. Stop the Appium server with Ctrl+C when finished.

If a Mac case waits four minutes and then reports HTTP 500, the Mac2 helper from an earlier session
has stopped responding. Restart the Appium server and run the Mac cases again.

| Expected result | What runs on each platform |
| --- | --- |
| `macos-counter` and `ios-counter` pass | Observe the app, tap Add one three times, then replay from zero and reach three again. |
| `macos-reading-list` and `ios-reading-list` pass | Run and replay the scrolling test with seed 24 for 10 steps and the reading-list test with seed 2 for 8 steps. |

## 5. Report the results

The helper prints its output directory under `target/apple-smoke/<run>/`. Each run
gets its own folder. App builds share a cache. A failed case leaves a nonzero exit
status and the helper tries the remaining cases.

- Send `results.json` from the native run and the output of `git rev-parse --short HEAD`.
  All four entries should say `passed`. Identify any build-only results separately.
- Include the Mac chip, macOS, Xcode, simulator model and iOS version, Rust, Python,
  Node, Appium and driver versions.
- For a failure, include the first relevant terminal or Appium error and any
  `screen.json`, failing trace and replay JSON from that case's folder. For a build
  failure, include the first compiler error. Remove personal paths, device IDs and
  session IDs before sharing. Screenshots and the build directory are unnecessary.

See the [UI runner guide](README.md) for manual inspection and replay commands.
