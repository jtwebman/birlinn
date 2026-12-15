# Platform support

Birlinn is in **v0.1 alpha**. [Download Lab and the CLI](https://github.com/jtwebman/birlinn/releases). These notes describe specific checks. A report from an app does not guarantee the same coverage for every provider or device.

## Windows

The starter builds and the Lab renders on Windows. Headless tests exercise keyboard focus, provider selection, translation and scrolling. Install the Rust MSVC toolchain with the C++ build tools and a Windows SDK. Run the [starter](/docs/) or [Lab](/docs/lab/).

## Linux

The Lab opens an X11 window under Ubuntu in WSL with a virtual display. The six Lab tests pass there. Use a C compiler, standard Linux development headers and an X11 or Wayland session. A dedicated Linux desktop and broader compositor coverage remain to be checked.

## macOS

The first reading app has run on a Mac. The standalone Lab still needs a macOS run. Install the Xcode command line tools and stable Rust, then follow the [desktop steps](/docs/lab/). Check keyboard traversal, resizing, input methods and accessibility with VoiceOver.

## Android

Lab has run on API 36 emulators. The debug host requires API 32 or later. Optional camera preview and approximate location use separate Cargo features and native sources. The APK builder checks their inclusion and permissions. A physical ARM64 Lab run is pending.

[Build the Android variants](/docs/lab/#android)

## iOS

The first reading app has run on an iPhone and in the simulator. Lab includes a [simulator launch script](/docs/lab/#apple-targets) for a Mac with Xcode. The Lab still needs iOS verification. Its camera and location probes are Android-only.

## Web

[Signal](/examples/) shares state between Rune running in WebAssembly and HTML controls. The documentation itself uses static HTML, and search runs locally. Test the browser example with both a mouse and keyboard. Native providers require a web implementation before they can run in a browser.

## TV

TV support is on the [roadmap](/roadmap/). Remote focus, platform input and packaging still need testing.
