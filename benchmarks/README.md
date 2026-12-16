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

On an Intel Core i9-12900K with an NVIDIA GeForce RTX 3060, the Windows x64 [runner](windows.py) primed each of the six builds once, then rotated the order across 12 launches per build. Times and memory are medians. [See all 72 samples](results/windows.json).

| App | List detected | Private memory | Unpacked files |
| --- | --- | --- | --- |
| C++ Win32 | 75 ms | 2.1 MiB | 0.13 MiB |
| Birlinn | 106 ms | 142.6 MiB | 39.43 MiB |
| Electron | 478 ms | 142.3 MiB | 357.58 MiB |
| Birlinn before the change | 602 ms | 140.5 MiB | 38.76 MiB |
| C# WPF | 701 ms | 65.0 MiB | 0.17 MiB |
| Flutter | 869 ms | 140.5 MiB | 26.10 MiB |

Win32 displayed the list first. Enabling CPU-first painting reduced Birlinn’s median time to the list by 82%, from 602 ms to 106 ms. The observed range was 555–659 ms before the change and 73–136 ms after. The executable grew by 0.66 MiB. Median private memory increased by about 2 MiB, close to Flutter and Electron, with WPF and Win32 using less.

- The clock starts immediately before process creation. The runner records the first visible window handle separately and stops the main timer when [PrintWindow](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-printwindow) returns the colors of the selected tab and second book cover. Capturing and polling add overhead. The clock and milestone differ from both Android launch time and Rune’s own presentation time.
- Memory sums [private committed bytes](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex) three seconds after detection across the whole process tree, including Electron’s renderer and helpers. Shared runtime pages and GPU allocations can fall outside that number.
- Size counts the standalone Birlinn and statically linked Win32 executables without debug symbols, Flutter’s release folder, Electron’s distribution with the app and WPF’s framework-dependent publish folder. WPF needs a separately installed .NET 10 Windows Desktop Runtime. The table excludes that runtime, OS components, development tools and caches.
- The requested size was 680 × 760 at 100% scaling. Flutter’s runner includes its frame in those dimensions, giving a slightly smaller client area. The Electron runner disables Chromium’s occlusion optimizations so an overlapping window cannot prevent the list from painting.

### What slowed Windows startup

The [original measurement](https://github.com/jtwebman/birlinn/blob/750ca78d871e89e1281f2e31801ba087feb32199/benchmarks/results/windows.json) of 1,358 ms included interference from the runner. It repeatedly asked Windows to paint a window that Rune was still keeping off screen. Skipping captures while [Windows reports the window as cloaked](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute) shortened the wait on the **unchanged executable**. The comparison above retests both builds with the corrected runner.

A second experiment isolated the renderer choice. We enabled Rune’s `cpu-boot` feature and alternated `RUNE_CPU_FIRST=off` and `auto` in the same instrumented release executable. The [profiler](profile_windows.py) leaves the window alone for three seconds before checking the screen. Rune’s own [startup marks](results/windows-profile.json) give the following median times from process creation over six launches per mode.

| Event | GPU first | CPU first |
| --- | --- | --- |
| Native window created | 38 ms | 40 ms |
| Application view entered | 576 ms | 41 ms |
| First frame presented | 588 ms | 63 ms |
| Input ready | 589 ms | 73 ms |
| GPU device created | 304 ms | 306 ms |

On the GPU-first path, setup from `gpu.begin` to `gpu.surface` took 270 ms. Another 262 ms elapsed between `window.created` and entry into the app’s view. The timestamps locate that wait but don’t identify every cause. Creating the 10,000-book state, registering services and building the first view each took less than 0.2 ms at the median. Layout and painting happen separately.

Birlinn’s Windows templates, Lab and the website starter now let Rune paint supported views on the CPU while the GPU starts. In the idle automatic runs the GPU took over at a median 1,349 ms. In three separate interaction checks we selected **To read** before handoff, verified that the active tab and first unread book stayed in place after handoff, then switched back to **All**. The input-ready mark indicates when Rune reports readiness. It doesn’t measure the time from a physical click to a response. [Repeat the profile](build.md#profile-windows-startup).

### Where memory increased

A [separate memory profile](results/windows-memory.json) kept the same instrumented executable and data. Across six launches per mode, median private committed memory three seconds after launch was **17.9 MiB** when the list stayed on the CPU and **141.3 MiB** with automatic GPU handoff. Both modes displayed the list. The 123.4 MiB difference includes everything that changed with the rendering path. These counters cannot isolate driver allocations or measure graphics memory.

Automatic handoff remains the Windows default. The CPU path warrants a scrolling and animation test before choosing it for a whole app. Use `RUNE_CPU_FIRST=only` to skip idle GPU startup for a trial. On Windows, content requiring the GPU can still trigger a switch.

## Repeat the experiment

Use the [build instructions](build.md) to create the apps. Use test hardware with no private data on screen. The Android runner force-stops the named comparison apps and sends gestures after checking the foreground package. Keep the phone awake, unlocked and in portrait orientation. From the repository root with Python 3.10 or newer and `adb` available, replace `SERIAL` with the device ID.

```sh
python -B benchmarks/android.py --device SERIAL --phase launch
python -B benchmarks/android.py --device SERIAL --phase scroll
```

On Windows, use an interactive desktop at 100% scaling. Install `psutil==7.2.2` in a virtual environment. Supply each executable path. The runner opens and closes only the apps that it launches.

```sh
python -B benchmarks/windows.py --birlinn PATH_TO_BENCHBOOKS_EXE --flutter PATH_TO_FLUTTERLIST_EXE --electron PATH_TO_ELECTRON_EXE --win32 PATH_TO_WIN32_EXE --wpf PATH_TO_WPF_EXE --birlinn-before PATH_TO_PREVIOUS_EXE
```

The `--win32`, `--wpf` and `--birlinn-before` arguments are optional. Each included app gets one unmeasured launch and two measured launches per position in the rotation. Clear any renderer overrides for this comparison. Runs write JSON under `target/comparison-*.json`. No hosted device service or release workflow is involved.
