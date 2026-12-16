# Accessibility and performance

[Birlinn Lab](README.md) uses public Birlinn and Rune APIs. These measurements cover one alpha build of a small app. Use them to track changes to Lab. Comparing frameworks would require equivalent workloads on the same hardware.

For the same workload implemented in multiple frameworks, see the [reading-list comparison](../benchmarks/README.md).

The baseline uses [commit 78b20e9](https://github.com/jtwebman/birlinn/commit/78b20e99256f13bcae43b597e832735ebc0e88ef), Rust 1.98.1 and default features on December 15, 2026. Run the commands below from the repository root.

## Accessibility checks

```sh
cargo test --locked --manifest-path lab/Cargo.toml --lib --features device-tests
```

The [interaction tests](src/tests/accessibility.rs) inspect Rune’s accessibility tree in English and Arabic on 340 × 680 and 1140 × 820 layouts. They activate pages by role and name, check heading levels and pressed states, and select a tile with Enter or Space. Blank submissions must associate each invalid field with its localized error. The test password must stay out of the tree while typing.

Visible buttons need a name and a click action. The size check uses a 48 × 48 logical unit minimum for fully visible buttons, following [Android’s touch target guidance](https://developer.android.com/guide/topics/ui/accessibility/apps). Scrolling clips the last row at the viewport edge. Offscreen controls retain their actions with no hit box. The [palette tests](src/ui/contrast.rs) check representative text pairs at 4.5 to 1 and focus rings and input edges at 3 to 1 using [WCAG contrast guidance](https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html).

Automated tests passed on Windows and Ubuntu under WSL. Android UI Automator confirmed the active page and clipped tile bounds on the Pixel. These checks cannot establish what a screen reader announces. Before release, repeat these steps with TalkBack, VoiceOver and a desktop screen reader.

1. Visit every page by keyboard, then by screen reader. Check the focus ring, page heading and active navigation button.
2. Submit a blank form. Listen for the field name and error, correct it and verify the old error clears. Use only a sample password.
3. Switch to Arabic, enlarge text and reopen the keyboard. Check reading order, reachability and clipping.
4. Select a grid tile and scroll through several pages. Verify the selection, focus order and bottom navigation remain understandable.

## Pixel 6a baseline

The phone ran Android API 37 on ARM64 at 60 Hz. The optimized development APK used default features. [View all launch, memory and frame samples](benchmarks/pixel-6a-api37.json).

| Measurement | Result |
| --- | --- |
| Android activity launch, seven process-cold runs | 136 ms median, 125–201 ms range |
| Process memory three seconds after launch | 107.27 MiB median PSS |
| APK size | 36.36 MiB (38,129,674 bytes) |
| Native library, uncompressed | 33.96 MiB |
| Grid presentation intervals across five swipes | 16.67 ms median, 16.70 ms p95, 33.37 ms maximum |
| Intervals over 1.5 refresh periods | 1 of 144 |

The phone advanced from tile 1 to tile 79 and loaded the next page of 100 items. The long interval count describes the sampled windows only. It does not estimate input latency or a dropped-frame percentage.

### Repeat the phone test

Install the [CLI and Android tools](../cli/README.md#android) and Python 3.10 or newer. Put `adb` on your path or set `ANDROID_HOME`. Use an unlocked portrait test phone and keep it awake. The [runner](android/benchmark.py) replaces `dev.birlinn.lab.dev` using `adb install -r`, force-stops it between runs and sends gestures while Lab has focus. Save any in-memory work first. The optimized build stays installed until you change it.

```sh
birlinn devices
python lab/android/benchmark.py --device SERIAL
```

Replace `SERIAL` with the selected device. A successful run writes `lab/target/android-benchmark.json`. The report contains device model, API level, ABI and measurements. It excludes the serial, UI dumps and screenshots. To return to the development build with all integrations, run `birlinn run android --device SERIAL --features device-tests` from `lab/`.

- The runner discards the first launch after installation. It accepts `am start -W -S` results only for the Lab activity with `LaunchState: COLD` and a positive `TotalTime`. Android’s [launch measurement](https://developer.android.com/topic/performance/vitals/launch-time) covers the activity. The first interactive Rune frame may come later. File caches can stay warm.
- Memory uses [`dumpsys meminfo` total proportional set size](https://developer.android.com/tools/dumpsys), which counts a share of shared pages. The APK size is the file on disk before installation.
- Each swipe lasts 850 ms. The runner samples the last 500 ms of new presentations available immediately afterward on Lab’s SurfaceView. It uses the actual presentation column in [Android’s frame tracker](https://android.googlesource.com/platform/frameworks/native/+/refs/heads/main/services/surfaceflinger/FrameTracker.cpp) and excludes idle gaps between swipes. A missing layer, insufficient history, a refresh change during a swipe or a stationary grid fails the test. Some devices do not expose these diagnostics.
- The [parser tests](android/test_benchmark.py) run offline with `python -B -m unittest discover -s lab/android`. The manual release workflow runs those tests without connecting to a phone.

## Windows CPU baseline

On a Windows x64 machine with a Core i9-12900K, the optimized executable measured 40.23 MiB. The table shows the median of each [statistic across five runs](benchmarks/windows-x64.txt). Both viewport sizes ran on this same PC at 1× scale.

| Viewport | CPU work | Median | p95 |
| --- | --- | --- | --- |
| 390 × 844 | Initialize state and build the first frame | 11.470 ms | 14.916 ms |
| 390 × 844 | Wheel event and grid frame | 0.152 ms | 0.510 ms |
| 1440 × 900 | Initialize state and build the first frame | 11.725 ms | 15.397 ms |
| 1440 × 900 | Wheel event and grid frame | 0.612 ms | 1.473 ms |

```sh
cargo build --locked --release --manifest-path lab/Cargo.toml --bin birlinn-lab
cargo test --locked --release --manifest-path lab/Cargo.toml --lib lab_cpu_baseline -- --ignored --nocapture
```

The [portable Rust benchmark](src/tests/performance.rs) discards one warmup per viewport, times 31 new headless runtimes and drives 300 wheel events of 32 logical units each. Every event advances one simulated 60 Hz frame. The test checks that the grid moved and paged. It reports elapsed time for CPU work inside the process. OS process startup, window creation, GPU execution and display presentation are outside this measurement.

Keep device, features, build profile, viewport and workload fixed when comparing revisions. Repeat runs before investigating a change. These initial observations set no pass or fail budget for timing.
