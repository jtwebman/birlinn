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

The providers in [native](../native/) are only tested from API 32. Below that, use one only after trying it on such a device: `web`, `biometrics` and `media` call newer Android functions without a check.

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

`min_sdk` below 26, `video_layer` and both crates need changes that Rune doesn't have yet. Until it does, add this to the app's `Cargo.toml`. `rune` itself stays at upstream `fe9b5cf`, which these changes are based on.

```toml
[patch."https://github.com/anomalyco/rune"]
rune = { git = "https://github.com/jtwebman/rune", rev = "5f034b78f3f83314489a1fedcd218e41a72c55cf" }
rune-core = { git = "https://github.com/jtwebman/rune", rev = "5f034b78f3f83314489a1fedcd218e41a72c55cf" }
rune-cpu-boot = { git = "https://github.com/jtwebman/rune", rev = "5f034b78f3f83314489a1fedcd218e41a72c55cf" }
rune-image = { git = "https://github.com/jtwebman/rune", rev = "5f034b78f3f83314489a1fedcd218e41a72c55cf" }
rune-paint = { git = "https://github.com/jtwebman/rune", rev = "5f034b78f3f83314489a1fedcd218e41a72c55cf" }
rune-text = { git = "https://github.com/jtwebman/rune", rev = "5f034b78f3f83314489a1fedcd218e41a72c55cf" }
```

Leave out the lines for crates your app doesn't use, or Cargo warns about them.

A remote has only arrow keys, OK and Back, so every control must be reachable by focus.
