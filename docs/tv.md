# TV apps

Birlinn builds apps for Android TV and Fire TV, down to Android 5.1 (Fire OS 5). It was tested on Fire TVs with Fire OS 5, 6 and 7. An app that asks for none of this is built as before.

## Build for a TV

In `birlinn.toml`:

```toml
[android]
min_sdk = 22 # Fire OS 5. Fire OS 6 is 25, 7 is 28, 8 is 30.
tv = true
banner = "assets/banner.png" # 320x180, for the TV's home screen
video_layer = true # If the app plays video
```

Most Fire TVs run 32-bit apps:

```sh
rustup target add thumbv7neon-linux-androideabi
birlinn build android --abi armeabi-v7a --release
```

Raise `version` in `Cargo.toml` for each build you hand out, or the TV may not see it as an update.

Fire TV's app list shows an app from outside the store with its square `icon`, not the banner. It keeps the first picture it saw. To see a new one, clear the cache of Appstore under Settings, Applications, Manage Installed Applications.

## Old versions

`min_sdk` below 26 is only for apps with `tv = true`. Sticks with Fire OS 5 and 6 are still in use, and phones that old hardly are.

Below 26 the CLI refuses the providers in [native](../native/) that only phones need: `app-icons`, `biometrics`, `camera`, `contacts`, `location`, `push` and `subject-isolation`. The others work, with these limits:

- `secure-storage` doesn't work on Fire OS 5.
- On Fire OS 5 and 6, `media`'s controls stay up if the app's process dies while it plays, until the app opens again.
- On Fire OS 5, `web` hands the app a link opened by a frame inside the page as if the page itself had opened it.

After a change to the Android host, a provider or the Rune version, run this with an emulator or stick for each version. `ANDROID_HOME` and `JAVA_HOME` must be set.

```sh
cargo build --manifest-path cli/Cargo.toml
python testing/old_android.py --device emulator-5580 --device emulator-5582
```

It builds a TV app as this page says, looks for calls that Android 5.1 doesn't have, and then uses the app on each device. GitHub runs it on Android 5.1, 7.1 and 9 when a push changes the Android code.

## Draw on new GPUs

Turn on Rune's `uber-shaders` feature. Without it, Rune leaves out pictures and icons wherever it draws with Vulkan, as on newer TVs and phones. Birlinn's app template doesn't turn it on. A desktop build or a TV without Vulkan looks right either way, so check on a device with Vulkan.

## Draw on old GPUs

[gles2](../gles2/) draws with OpenGL ES 2.0 where a TV has no Vulkan. Without it, Rune paints on the CPU, which is slow on a TV.

```toml
[dependencies]
rune-gles2 = { git = "https://github.com/jtwebman/birlinn", rev = "<the same as birlinn>" }
```

Call `rune_gles2::install()` before the app starts. Rune needs its `cpu-boot` feature.

## Play video

[player](../player/) plays HLS video without the gaps that Android's player leaves on old TVs. It is for Android only.

```toml
[target.'cfg(target_os = "android")'.dependencies]
rune-player = { git = "https://github.com/jtwebman/birlinn", rev = "<the same as birlinn>" }
```

## Our changes to Rune

Rune runs on Android 5.1 since `0741974`. `video_layer`, both crates, some of Android 5's fonts and TVs that don't declare their Vulkan driver need changes that Rune doesn't have yet. Until it does, add this to the app's `Cargo.toml`. `rune` itself stays at upstream `6d5395f`, which [these changes](https://github.com/jtwebman/rune/compare/6d5395f...923b12a) are based on.

```toml
[patch."https://github.com/anomalyco/rune"]
rune = { git = "https://github.com/jtwebman/rune", rev = "b0af30907122358ca9353515754b938500309654" }
rune-core = { git = "https://github.com/jtwebman/rune", rev = "b0af30907122358ca9353515754b938500309654" }
rune-cpu-boot = { git = "https://github.com/jtwebman/rune", rev = "b0af30907122358ca9353515754b938500309654" }
rune-image = { git = "https://github.com/jtwebman/rune", rev = "b0af30907122358ca9353515754b938500309654" }
rune-paint = { git = "https://github.com/jtwebman/rune", rev = "b0af30907122358ca9353515754b938500309654" }
rune-text = { git = "https://github.com/jtwebman/rune", rev = "b0af30907122358ca9353515754b938500309654" }
```

Leave out the lines for crates your app doesn't use, or Cargo warns about them.

A remote has only arrow keys, OK and Back, so every control must be reachable by focus.
