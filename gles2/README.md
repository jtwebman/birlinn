# rune-gles2

Draws [Rune](https://github.com/anomalyco/rune) apps with OpenGL ES 2.0, for devices whose GPU has no Vulkan driver. Without it, Rune paints those screens with the CPU. It was written for a 2016 Fire TV Stick (Mali-450, Fire OS 5).

```rust
pub fn run() {
    rune_gles2::install(); // before the window opens
    rune::App::new(spec()).run();
}
```

Rune still uses Vulkan where it can. If OpenGL fails, it goes back to the CPU.

[docs/tv.md](../docs/tv.md) shows how to add it to an app. It needs a hook in Rune, `install_presenter`, which only our fork has today.

## How it works

- `mesh.rs` cuts each shape into quads on the CPU. The middle of a box is a plain fill, and only its corners run the curve shader. Old GPUs have slow, imprecise fragment shaders, so this is both faster and sharper.
- `sprites.rs` has Rune's CPU painter paint the rest once (shadows, icons, angled gradients), then draws the result as a picture.
- `textures.rs` keeps Rune's glyph and image pages on the GPU and sends only the rows that change.
- A frame with something it can't draw, like a blurred layer or backdrop, is painted by the CPU and shown as one picture.

## Tests

`cargo test` draws scenes with the GPU and with Rune's CPU painter and compares the pixels. On Windows it uses the ANGLE that comes with the Android emulator, or the folder in `RUNE_GLES2_DIR`.

To log each frame's timings on a device: `adb shell setprop debug.rune.gles2 1`, then start the app and watch the `Rune` log tag.
