# Reading list comparison

We ran one reading-list workload on a Pixel 6a and a Windows PC on December 15, 2026. The screen has 10,000 in-memory entries, title and author search, three filters, a read count and 80-unit rows. Each book starts with a stable ID. Every fourth book starts as read. The apps use each framework’s usual lazy list or an equivalent windowed DOM list. There is no database or network request.

This is a baseline for these particular apps and build settings. Run more devices, refresh rates and workloads before generalizing. The [Lab benchmark](../lab/benchmarks.md) exercises a different app.

## Android

The ARM64 release builds targeted API 36, with minimum API 32. The Pixel 6a ran API 37 at 1080 × 2400 and 60 Hz. We checked that each app displayed 2,500 completed books. Toggling the first book reduced the count to 2,499 and the Finished filter then started at book five.

| App | Activity launch | Process PSS | APK | Scroll p95 |
| --- | --- | --- | --- | --- |
| Birlinn | 127 ms | 102.1 MiB | 35.17 MiB | 16.82 ms |
| Kotlin and Jetpack Compose | 137 ms | 54.9 MiB | 1.68 MiB | 16.77 ms |
| Flutter | 203 ms | 123.5 MiB | 15.72 MiB | 16.82 ms |
| React Native | 126 ms | 90.6 MiB | 24.84 MiB | 16.85 ms |

**Launch and memory.** The runner primed each installation once, then rotated the four apps through eight rounds with the order reversed halfway. Each cell is the median of eight samples. The Birlinn and React Native ranges overlap, so the 1 ms difference is inconclusive. Android’s [activity launch measurement](https://developer.android.com/topic/performance/vitals/launch-time) can end before content is usable. We accepted only process-cold launches with the expected activity and a positive `am start -W -S` total. The [proportional set size](https://developer.android.com/tools/dumpsys) includes a share of shared memory, measured three seconds later. [See the samples](results/launch.json).

**Scrolling.** Five identical 850 ms upward swipes started at 75% of screen height and ended at 37.5%. The [runner](android.py) checks the first visible row before and after scrolling. It reads each app’s presentation timestamps, using the SurfaceView for Birlinn and Flutter and the window layer for Compose and React Native. It samples the trailing 500 ms of fresh presentations per swipe. The p95 is the nearest-rank percentile of pooled intervals. This measures the spacing between presentations. It misses some work at the start of a gesture, fling tails and input latency.

All four apps were near the display interval. Birlinn had one interval over 25 ms out of 145, React Native one out of 148, Compose zero out of 147 and Flutter zero out of 149. The first visible row after the swipes was 34 for Birlinn and 24 for the others. The scroll physics moved different amounts of content. [See the frame intervals](results/scroll.json).

**Size.** The APK column measures each signed single-ABI file. The release toolchains have different default shrinking, bundled fonts, launch resources and runtimes. Compose had the smallest APK and lowest Android memory use. Birlinn had the largest APK. These file sizes do not predict store downloads.

## Windows

Windows x64 ran on an Intel Core i9-12900K with an NVIDIA GeForce RTX 3060. The [runner](windows.py) primed each app once and rotated the order across six launches per app. Columns show medians and file sizes. [See the Windows samples](results/windows.json).

| App | List detected | Private memory | Unpacked files |
| --- | --- | --- | --- |
| Birlinn | 1,358 ms | 140.2 MiB | 38.76 MiB |
| Flutter | 867 ms | 140.8 MiB | 26.10 MiB |
| Electron | 499 ms | 142.5 MiB | 357.58 MiB |

Electron displayed the list first and shipped the largest runtime. Birlinn’s Windows startup deserves investigation. All three used similar private memory in this run.

- Timing starts immediately before process creation. The harness polls the app’s own window with `PrintWindow` and samples the selected tab and second book cover. The clock stops when both colors appear. Polling and window capture add overhead. Android uses a different clock and milestone.
- Memory is the sum of [private committed bytes](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex) three seconds later, including Electron’s renderer and helper processes. Android PSS uses different accounting.
- Size counts the standalone Birlinn executable without its PDB, Flutter’s release folder and the complete Electron distribution with the app. It excludes shared OS components, caches and development tools.
- The requested size was 680 × 760 at 100% scaling. Flutter’s Windows runner includes its frame in those dimensions, giving a slightly smaller client area. The Electron runner disables Chromium’s occlusion optimizations so an overlapping window cannot prevent the list from painting.

## Repeat the experiment

Use the [build instructions](build.md) to create the apps. Use test hardware with no private data on screen. The Android runner force-stops the named comparison apps and sends gestures after checking the foreground package. Keep the phone awake, unlocked and in portrait orientation. From the repository root with Python 3.10 or newer and `adb` available, replace `SERIAL` with the device ID.

```sh
python -B benchmarks/android.py --device SERIAL --phase launch
python -B benchmarks/android.py --device SERIAL --phase scroll
```

On Windows, use an interactive desktop at 100% scaling. Install `psutil==7.2.2` in a virtual environment. Supply each executable path. The runner opens and closes only the apps that it launches.

```sh
python benchmarks/windows.py --birlinn PATH_TO_BENCHBOOKS_EXE --flutter PATH_TO_FLUTTERLIST_EXE --electron PATH_TO_ELECTRON_EXE
```

Runs write JSON under `target/comparison-*.json`. No hosted device service or release workflow is involved.
