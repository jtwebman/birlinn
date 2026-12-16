# Platform support

Birlinn is in **v0.1 alpha**. [Download Lab and the CLI](/downloads/). The [release checks](https://github.com/jtwebman/birlinn/actions/runs/49659160988) cover the builds listed here. Each app and provider needs its own device tests.

## Development builds

The [CLI on main](/docs/cli/) can build a shared project for the six targets below. The [native provider guide](/docs/native/) lists the feature flags, permission requirements and limitations per platform. The published v0.1 CLI generates a desktop starter.

| Generated app | Checks completed on December 15, 2026 |
| --- | --- |
| [Windows](https://github.com/jtwebman/birlinn/actions/runs/49666703973/job/152979586159) | Build, tests and UI tree on the runner. Live window and automatic restart on a local Windows machine. |
| [Linux](https://github.com/jtwebman/birlinn/actions/runs/49666703973/job/152979585843) | Build, tests and UI tree on Ubuntu. Live hot patch under WSL with X11 and Xvfb. A button color change preserved the window process and counter. |
| [macOS](https://github.com/jtwebman/birlinn/actions/runs/49666703973/job/152979586271) | Build, tests and UI tree on Apple silicon. |
| [iOS](https://github.com/jtwebman/birlinn/actions/runs/49668707983/job/152986731095) | Build, simulator installation, launch, running process and screenshot on a Mac runner. |
| Android | Installed on an API 36 x86_64 emulator. A tap incremented the counter. The CLI captured the screen and read the live UI tree. |
| Browser | Chrome ran the WebAssembly app, updated its counter and refreshed after a label edit. |

These checks cover the generated app. They do not establish device or provider parity for every target.

## Windows

The Windows x64 alpha ZIP opened a Lab window. The packaged CLI passed its linker check. Headless tests exercise keyboard focus, provider selection, translation and scrolling. Install the Rust MSVC toolchain with the C++ build tools and a Windows SDK. Run the [starter](/docs/) or [Lab](/docs/lab/).

## Linux

The Linux x64 alpha archive opened a Lab window on Ubuntu 24.04 under WSL with a virtual X11 display. All six headless Lab tests and both starter tests passed on the Ubuntu runner. Use a C compiler, standard Linux development headers and an X11 or Wayland session. A dedicated Linux desktop and broader compositor coverage remain to be checked.

## macOS

All six headless Lab tests passed on an Apple silicon macOS 15 runner. The workflow verified the app bundle’s ad hoc signature. Interactive Lab testing on a Mac is still pending. Install the Xcode command line tools and stable Rust, then follow the [desktop steps](/docs/lab/). Check keyboard traversal, resizing, input methods and accessibility with VoiceOver.

## Android

Both ARM64 alpha APKs opened on an API 36 emulator with ARM translation and passed all five in-app checks. Lab requires API 32 or later. Optional camera preview and approximate location use separate Cargo features and native sources. The standard APK requests no permissions. The APK builder checks the signature, included probes and manifest permissions for both alpha builds. The development Lab build passed all five checks on a physical Pixel 6a running API 37. Form validation, keyboard traversal and biometric setup status were verified. A successful biometric match still needs a device configured for it.

[Build the Android variants](/docs/lab/#android)

## iOS

The first reading app has run on an iPhone and in the simulator. The generated starter still needs a signed physical iPhone test. Lab uses the [shared simulator commands](/docs/lab/#apple-targets) for a Mac with Xcode. Lab still needs iOS verification. Its camera and location probes are Android-only.

## Web

[Signal](/examples/) shares state between Rune running in WebAssembly and HTML controls. The documentation itself uses static HTML, and search runs locally. Test the browser example with both a mouse and keyboard. Native providers require a web implementation before they can run in a browser.

## TV

TV support is on the [roadmap](/roadmap/). Remote focus, platform input and packaging still need testing.
