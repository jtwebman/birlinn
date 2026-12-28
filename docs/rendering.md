# Choosing a renderer

This guide covers CPU and GPU rendering within Rune. For an app that already has its own interface, see [Rune UI and the Rust core](ui.md).

Start with the CPU for a desktop app built mostly from text, forms and lists. Try the GPU when a visual effect requires it, when the app misses frames during continuous motion, or when CPU work competes with the rest of the app. Test a maximized window on a high-density display. A small window can hide the cost of painting many pixels.

## Try one build three ways

New Windows, Linux and macOS projects request Rune’s CPU renderer for ordinary windows. From an app directory, run each command separately and close the window between trials.

```sh
birlinn run desktop --release --renderer cpu
birlinn run desktop --release --renderer auto
birlinn run desktop --release --renderer gpu
```

| Flag | What it requests | Rune setting |
| --- | --- | --- |
| `cpu` | Paint on the CPU and skip idle GPU startup. | `CpuFirst::Only`, `RUNE_CPU_FIRST=only` |
| `auto` | Let Rune decide. Windows and Linux can start on the CPU and switch to a hardware GPU while idle. Macs with Metal normally start on it. | `CpuFirst::Auto`, `RUNE_CPU_FIRST=auto` |
| `gpu` | Start directly on the GPU. The window can fail to open without a suitable device. | `CpuFirst::Off`, `RUNE_CPU_FIRST=off` |

The flag applies to `run` and `dev` on desktop, including watcher restarts. It sets the environment for that launch only. Without the flag, Rune honors an existing `RUNE_CPU_FIRST` override, then the app setting. Rune’s raw `RUNE_CPU_FIRST=gpu` has a different meaning. It allows CPU startup followed by handoff even to a software GPU on Windows and Linux.

## Can one view use the GPU?

Rune chooses a renderer **per window**. You can request CPU painting for an editor window and GPU rendering for a separate preview window. A shader on a single element does not create a GPU region inside a CPU-painted tree. A process-wide environment override affects all windows. Test mixed policies with that override unset.

- **Windows and Linux** can switch the entire window to the GPU for a shader, native surface or other required GPU feature. Transparent windows, a device already in use or a pinned adapter can also affect selection. Some effects, including blur and rotated layers, can lose visual detail on the CPU. Check the result visually and budget for the whole window to stay on the GPU after a switch.
- **macOS** stays on the CPU with `Only`. Choose `auto` or `gpu` up front for a window that needs Metal effects.
- **Android and iOS** keep their mobile GPU paths. On Android, `Only` skips automatic GPU prewarming. The surface still needs a GPU renderer. iOS ignores this desktop choice.
- **The Android activity window** draws in software; Rune's own surface still uses the GPU. The generated activity sets `android:hardwareAccelerated="false"` because a hardware window renders a frame for each step of the soft keyboard animation and then keeps two extra full-screen buffers, about 20 MB on a 1080x2400 phone. Dialogs and popups opened from the activity draw in software too. The camera preview dialog turns hardware drawing back on for its own window with `window?.addFlags(WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED)` before `show()`, since a `TextureView` needs it. Do the same for any dialog you add that hosts a `TextureView`, `WebView` or another view that needs hardware drawing.
- **Web** keeps its own configuration. Separate canvases can select different policies when created. A canvas with an established rendering context has separate constraints from a desktop window.

Set `RUNE_GPU_LOG=1` for a diagnostic launch. Check for a GPU selection and the reason a frame needed it. Rune’s `marks::notes()` can identify `cpu_first.needs_gpu` and the keyed element. On Windows, look for `frame.first.cpu` and `gpu.window.handed` in `rune::marks::marks()`. A CPU-painted window can still use the OS compositor.

See the pinned [Rune window policy](https://github.com/anomalyco/rune/blob/947f29f1830b3cbe9ac3ce450c071ee974880bd3/crates/rune-host/src/window/cpu_first.rs) and [Android prewarming code](https://github.com/anomalyco/rune/blob/947f29f1830b3cbe9ac3ce450c071ee974880bd3/crates/rune/src/platform/android/prewarm.rs) for exceptions.

## Keep the features your app uses

Birlinn opts into Rune features explicitly. The app templates keep `retained-paint` and `partial-damage` for reuse between frames, `text-edit` for editable fields, and `accessibility` for platform assistive tools. Disabling those features can change behavior even when a project still compiles. Rune also gates virtual lists (`virtual-list`), CSS grid layout (`css-grid`), SVG icons (`icons`), animated images (`animated`) and drag previews (`app-drag`) behind features that `default-features = false` turns off; their APIs still compile and do nothing. `desktop-shell` turns on `css-grid`, `icons` and `app-drag`, so a view can work on a desktop target and not on Android. Text hinting (`autohint`, `tt-hinting`) and Apple shaping (`aat`) are off too. So is the GPU on Windows (`dx12-backend`). The templates and Lab turn it on there. An app that always paints on the CPU can leave it out for a smaller executable, but then `auto` and `gpu` have no GPU to use. The templates and Lab turn on `aat` on Apple targets, since Apple Color Emoji joins ZWJ sequences, skin tones and flags only through it. The reading-list template adds `virtual-list`, and Lab adds `virtual-list` and `icons`. The tray, file picker, sharing and secure storage integrations enable `desktop-shell` where needed. If you use Rune's native menus or other shell services directly, include `desktop-shell` on the Rune dependency for that target.

## Measure when to switch

1. Use the same release binary, data, display scale, refresh rate and power mode. Run on the slowest supported hardware as well as your development machine. Warm up once and alternate modes for at least three pairs of runs.
2. Measure launch to usable content separately. Then exercise a repeatable scroll, resize, animation or drawing task for at least 10 seconds. Try both normal and maximum window sizes. Include first use of any effects. Check text, clipping, blur and input responsiveness.
3. For continuous motion the target interval is `1000 / refresh rate` milliseconds. That gives **16.7 ms at 60 Hz**, **11.1 ms at 90 Hz** and **8.3 ms at 120 Hz**. Record the 95th and 99th percentile intervals and the share longer than 1.5 intervals. At 60 Hz that cutoff is 25 ms. Separate idle periods and intentionally unchanged frames.
4. As a starting rule, investigate when more than 1% of active intervals exceed that cutoff across repeated runs. Prefer the GPU if it consistently fixes the misses, improves input latency or supplies needed visual fidelity at an acceptable memory and energy cost. If both paths stall, check layout, image decoding and work on the UI thread. Keep CPU painting when both meet the target and it saves resources.

Use `App::on_frame_encoded` to count `Drawn`, `Skipped` and `Unchanged` outcomes. Buffer timestamps without printing during motion. Compare consecutive drawn frames using `FrameEncoded::at()`. Use `App::on_frame_drawn` to check that the list or animation actually moved. These are app timings. Use `on_frame_presented` where Rune exposes presentation timestamps or an OS trace to measure what reached the display. Windows CPU painting lacks that presentation callback.

The [Windows motion test](../benchmarks/build.md#profile-windows-motion) includes a working example of both frame hooks. The [reading-list results](../benchmarks/README.md#scrolling-and-animation-on-windows) cover one 680 × 760 window at 60 Hz. Repeat the test with your own views and devices.

## Account for memory

Compare idle memory after startup, the peak during interaction and settled memory after returning to the same screen several times. Record Windows private bytes or Android process PSS consistently within one platform. A one-time increase can be a cache. Repeated growth after identical work merits a heap trace. Also check CPU time and energy on battery power.

The [Windows memory test](../benchmarks/build.md#profile-windows-memory) uses `rune::render::set_residency_tracking(true)` in a diagnostic executable. In `on_frame_drawn` it reads `rt.residency_snapshot().cpu_heap_totals()` for Rune’s tracked CPU cache and `rt.gpu_resource_usage()` for logical texture and buffer sizes. A missing GPU snapshot can mean the renderer has yet to publish one. These counters cover only part of the process. Never add them to process memory or interpret the difference as driver memory.

A virtual list limits mounted rows. The data model can still keep every record, search index and decoded image in memory. Page large data sets, bound image caches and measure again. Changing the runtime renderer leaves both paths compiled into the executable. For download size, see [compact builds](../cli/README.md).

## Set the shipping policy

For an older project, merge the desktop `cpu-boot` dependency from the [template manifest](../cli/template/Cargo.toml) using your existing Rune revision. Apply the policy when building the app, as in the [starter](../cli/template/src/lib.rs).

```rust
let app = rune::App::new(spec);
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
let app = app.cpu_first(rune::CpuFirst::Only);
```

Keep any platform-specific setup and the final `app.run()`. For a particular window use `WindowSpec::cpu_first`. Substitute `CpuFirst::Auto` or `CpuFirst::Off` to ship the corresponding policy. Launch the finished app without an environment override to verify it.
