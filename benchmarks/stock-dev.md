# Reading list on stock Rune dev

On December 16, 2026 we built the 10,000-book Birlinn app against
[Rune dev 41fc16083](https://github.com/anomalyco/rune/commit/41fc16083b44366fd5b565b261e6a0a25911f6f1).
The [samples and checks](results/stock-41fc16083.json) include launch order, binary hashes, memory,
frame timestamps relative to touch release, and paint measurements. The build kept search, editing,
accessibility, embedded fonts, virtualization and both desktop renderers. It uses the full Rune runtime. The tracking checkout moved to
[80828344a](https://github.com/anomalyco/rune/commit/80828344afc4844e59e01c5c5c0bb12275e3f68f)
after the measurements. All tables use the original frozen revision.

**Desktop.** Birlinn showed the list second to Win32 on Windows and GTK on Linux. Full LTO with size
optimization reduced the release executable by 30.8% on Windows and 49.1% on Linux. It kept panic
recovery. Tauri shipped a smaller file on both desktops and used more memory including its webview.

**Pixel 6a.** An Android-only build with full LTO and just the shared library reduced the APK from
24.95 to 16.59 MiB. The main issue was scrolling. All five Birlinn builds presented at most two
frames during the last half-second of each scripted drag. The other apps presented 29 or 30.

## Windows x64

| App | List visible | Private memory | Files |
| --- | ---: | ---: | ---: |
| Win32 C++ | 75.4 ms | 2.1 MiB | 0.13 MiB |
| Birlinn release | 95.9 ms | 17.9 MiB | 30.39 MiB |
| Birlinn full LTO | 99.2 ms | 17.7 MiB | 21.04 MiB |
| Birlinn full LTO with panic abort | 107.7 ms | 17.8 MiB | 15.75 MiB |
| Tauri | 417.9 ms | 164.9 MiB | 7.93 MiB |
| Electron | 437.3 ms | 142.9 MiB | 357.58 MiB |
| WPF | 571.7 ms | 64.3 MiB | 0.17 MiB |
| Flutter | 669.3 ms | 140.3 MiB | 26.10 MiB |

Eight measured launches per app on a Core i9-12900K with a GeForce RTX 3060. The [Windows probe](windows.py)
uses PrintWindow, checks the selected tab and second book cover at 100% scaling, then sums private committed
bytes across each process tree. Tauri 2.13.1 used WebView2 159.0.4402.55 and seven processes. Electron
used four. WPF requires .NET 10 Desktop. Shared runtimes are excluded from app files. Only the panic-abort
experiment exits the process on a Rust panic instead of unwinding.

The three Birlinn executables passed [UI Automation](accessibility_windows.ps1) for search, empty results,
read counts, book toggling and the Finished filter. The generated app also passed its three Rust tests
with the default small fixture. The separate label in this same release project measured
30.17 MiB. The [earlier 32.48 MiB list](results/windows-linked-crates.json) was built on different
revisions. The 6.4% decrease to 30.39 MiB spans changes in both projects.

### CPU painting

Smaller code came with a cost in the [headless paint test](paint_stages.py). Relative to release, full
LTO with size optimization took 8.2% more time per frame across 36 paired scroll runs and 12.3% more
across eight paired resize runs. We took the median of paired percentage changes using 12 threads.
All verification hashes and sampled timed hashes matched across the 11 scenarios.

In the [live 1366 × 900 test](paint_window.py) the render loop kept roughly 16.4–16.8 ms mean intervals
in both builds. Median update plus encode time at 64 pixels per frame increased from 1.46 to 1.75 ms.
At 160 pixels it shifted from 1.44 to 1.42 ms. Each step had four runs of 60 frames per build. The
scroll offsets and return-to-top images matched. These workloads measure different parts of a frame.

## Linux x64

| App | List visible | Process tree PSS | Files |
| --- | ---: | ---: | ---: |
| GTK | 36.9 ms | 19.3 MiB | 0.03 MiB |
| Birlinn release | 42.0 ms | 33.1 MiB | 39.09 MiB |
| Birlinn ThinLTO | 42.1 ms | 27.9 MiB | 22.55 MiB |
| Birlinn full LTO | 42.4 ms | 26.1 MiB | 19.91 MiB |
| Electron | 134.2 ms | 257.7 MiB | 274.13 MiB |
| Flutter | 189.8 ms | 232.4 MiB | 22.32 MiB |
| Tauri | 731.3 ms | 318.5 MiB | 10.74 MiB |

Seven measured launches per app under Ubuntu 24.04 in WSL 2 with four logical CPUs. The [Linux probe](linux.py)
uses a private 680 × 760 Xvfb screen, the same two colors and proportional set size from `smaps_rollup`.
The GTK executable depends on system libraries. Tauri used WebKitGTK 2.52.6 across three processes.
WebKit reported that Xvfb lacked accelerated DRI3 rendering. These timings are specific to this virtual
display. A separate Ubuntu 24.04 Docker run copied the three identical Birlinn executables into the
container and measured 41.9, 42.2 and 42.0 ms respectively, with three launches each.

## Pixel 6a

All apps were ARM64 releases at 1080 × 2400 and 60 Hz on API 37. [Android launch](android.py) is
`am start -W -S` TotalTime for a verified cold activity. Android can report this before the list is
visible. Each row is the median of six launches after priming. Compare within each group. The second
and third groups reused the full-LTO control. The same 16.59 MiB build varied by 46 ms between groups.

| Group | App | Activity launch | PSS | APK |
| --- | --- | ---: | ---: | ---: |
| 1 | React Native | 112.5 ms | 90.0 MiB | 24.84 MiB |
| 1 | Birlinn release | 119 ms | 96.9 MiB | 24.95 MiB |
| 1 | Birlinn ThinLTO | 128.5 ms | 96.3 MiB | 18.97 MiB |
| 1 | Birlinn full LTO | 131 ms | 96.0 MiB | 18.97 MiB |
| 1 | Jetpack Compose | 132 ms | 53.7 MiB | 1.68 MiB |
| 1 | Flutter | 201 ms | 122.4 MiB | 15.72 MiB |
| 2 | Birlinn full LTO, cdylib only | 116.5 ms | 92.6 MiB | 16.59 MiB |
| 2 | Birlinn full LTO | 129.5 ms | 94.7 MiB | 18.97 MiB |
| 2 | Birlinn ThinLTO, cdylib only | 142 ms | 94.9 MiB | 18.22 MiB |
| 3 | Tauri | 97.5 ms | 157.7 MiB | 11.24 MiB |
| 3 | Birlinn full LTO | 129.5 ms | 97.2 MiB | 18.97 MiB |
| 3 | Birlinn full LTO, cdylib only | 162.5 ms | 97.4 MiB | 16.59 MiB |

Tauri used Android WebView 158.0.8127.92. Its PSS includes both the app process and the isolated renderer
bound to it. The APK excludes system WebView. The Tauri interface exposed the first row and 2,500 read
books, updated to 2,499 and showed book five first under Finished. We verified the header cleared the
status bar. The previous [35.17 MiB Android release](results/launch.json) used an earlier toolchain
and sources, so only the 24.95 to 16.59 MiB change measures the settings used here.

### Presentations during touch

The original interval test rejected several Rune swipes with too little frame history. Computing
a percentile only on surviving frames could conceal a pause. We counted all new presentations in the
500 ms ending at Android's last user-activity timestamp immediately after each 850 ms upward swipe.
The [drag probe](android.py) reads the app layer again after 200 and 500 ms to catch late reports.
It deduplicates timestamps, excludes the fling and retains zero-frame windows.

| App | Frames per swipe in that window | First visible book after five swipes |
| --- | --- | ---: |
| Birlinn release | 0, 1, 1, 2, 1 | 34 |
| Birlinn ThinLTO | 0, 1, 2, 2, 1 | 34 |
| Birlinn full LTO | 0, 1, 1, 2, 1 | 34 |
| Birlinn ThinLTO, cdylib only | 0, 1, 1, 2, 1 | 34 |
| Birlinn full LTO, cdylib only | 0, 1, 1, 2, 0 | 34 |
| Compose | 30, 30, 30, 30, 30 | 24 |
| Flutter | 30, 30, 29, 30, 30 | 24 |
| React Native | 30, 30, 30, 30, 30 | 24 |
| Tauri | 30, 30, 30, 30, 30 | 22 |

In a separate 2.5-second scripted swipe the list region had identical pixels across three mid-drag
captures on both Birlinn release and full LTO, followed by a changed image after release. Compose changed
in each capture. This is reproducible with Android's `input swipe` on this phone. Physical finger input
and other devices remain unverified. Different fling distances affect work per app.
The [follow-up on bc839449f](android-scrolling.md) isolates why the list went blank and checks
both a stock feature configuration and a separate local fix.

## How to reproduce

Use [the fixtures and Tauri instructions](build.md) with Rust 1.99.1. The Birlinn code came from
[9c18134](https://github.com/jtwebman/birlinn/commit/9c18134ccf7b4e5833713f57608ed8c29846520e).
Use a generated `reading-list` project with `sample-library`. Point its dependencies and Birlinn's native
dependencies to one frozen checkout of upstream Rune. With default features off, add `virtual-list` to
the shared Rune features as required by [the upstream change](https://github.com/anomalyco/rune/pull/8983).
Keep the desktop CPU-first policy and GPU fallback. No changes to Rune or experimental renderer switches
are needed. The [flat-core label comparison](labels.md) is a separate workload.

- Keep the generated release profile as the control. The desktop executable links the app as an `rlib`.
- For size tests set `opt-level = "s"`, `codegen-units = 1` and `lto = "thin"` or `"fat"` on a profile
  inheriting release. Linux size profiles add `strip = "symbols"`. The CLI's `--compact` uses full LTO on
  Windows and ThinLTO on Android and Linux. Only the Windows abort trial adds `panic = "abort"`.
- For Android, use the same settings through `CARGO_PROFILE_RELEASE_OPT_LEVEL`, `CARGO_PROFILE_RELEASE_CODEGEN_UNITS`
  and `CARGO_PROFILE_RELEASE_LTO`. In a disposable mobile copy change `[lib]` to `crate-type = ["cdylib"]`
  for the last two variants. The generated default also requests `rlib` for desktop consumers. After stripping,
  the native library in the full-LTO APK dropped from 17,313,864 to 14,824,008 bytes. Each APK carried only
  one native library. Its bytes matched before and after assigning separate install IDs.
- Each platform primed installations and rotated measured order. Memory was sampled after three seconds.
  Sizes use 1 MiB = 1,048,576 bytes and exclude cached data. The other frameworks used existing release
  builds of the same workload. Tauri was built for this comparison with its default release optimizations.
  Background builds during some runs and normal host activity can affect the timings.
