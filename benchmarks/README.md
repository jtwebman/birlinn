# Reading list comparison

The [overnight UI and compact build results](ui-overnight.md) cover 896 Android and Linux
test runs, file sizes on three platforms, and Linux startup and memory measurements.

The [December 17 Pixel comparison](android-search.md) measures search and clearing across
Birlinn, Compose, Flutter, React Native and Tauri. It also compares two stock Rune configurations.

The [macOS](#macos) and [iPhone](#iphone) sections compare Birlinn with SwiftUI, Flutter, React Native and Tauri on December 17.

[Stock Rune dev with Tauri on Windows, Linux and Pixel 6a](stock-dev.md) covers the December 16 rerun.
It includes compiler settings, a smaller Android APK and a pause during scripted dragging.
The [Android scrolling follow-up](android-scrolling.md) compares the stock workaround with a
local Rune fix and adds checks for moving book covers, editing, filters and search.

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

### Android GPU prewarming

A separate [emulator check](results/android-prewarm.json) compared Rune’s default Android startup with `CpuFirst::Only`. Both loaded Vulkan and displayed the 10,000-book list. In the last launch of each block, the process log showed Vulkan initialization on a worker thread with the default and on the main thread with `Only`. The [Android host](https://github.com/jtwebman/rune/blob/3b71da00885acd84768d15678e0b613edb5ddf0a/crates/rune/src/platform/android/prewarm.rs) uses this switch to skip prewarming. Android keeps its GPU renderer.

| API 36 x86_64 emulator | Median launch | Median process PSS |
| --- | --- | --- |
| Default | 696.5 ms | 102.8 MiB |
| Skip prewarming | 732.5 ms | 99.7 MiB |

We built two release APKs with the same source and features, changing only `rune::App::new(spec)` to `rune::App::new(spec).cpu_first(rune::CpuFirst::Only)` for the second. Each of four fresh installations had one warmup and five process-cold launches, in default, skip, skip, default order. We sampled PSS three seconds after `am start -W -S` and checked the first row before and after each block. The ranges overlap. Repeat on physical phones before drawing conclusions on startup or memory.

### Loading optional effects on Android

In a [separate Pixel 6a test](results/android-effects.json) we kept normal GPU startup and added `.prewarm_effects(false)` to the app builder to defer optional effect pipelines. Each release build had a warmup, six alternating process-cold launches and five swipes. The default measured 132.5 ms and 103.7 MiB PSS. The on-demand build measured 121 ms and 105.6 MiB. Each recorded one interval over 25 ms. The launch times overlap, memory did not improve, and this list does not exercise first use of a blur or other expensive effect. We left the default unchanged.

## Windows

On an Intel Core i9-12900K with an NVIDIA GeForce RTX 3060, the Windows x64 [runner](windows.py) primed each of the six builds once, then rotated the order across 12 launches per build. Times and memory are medians. [See all 72 samples](results/windows.json).

| App | List detected | Private memory | Unpacked files |
| --- | --- | --- | --- |
| C++ Win32 | 75 ms | 2.1 MiB | 0.13 MiB |
| Birlinn with automatic handoff | 106 ms | 142.6 MiB | 39.43 MiB |
| Electron | 478 ms | 142.3 MiB | 357.58 MiB |
| Birlinn with GPU startup | 602 ms | 140.5 MiB | 38.76 MiB |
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

The Windows comparison above used automatic handoff. In the idle automatic runs the GPU took over at a median 1,349 ms. In three separate interaction checks we selected **To read** before handoff, verified that the active tab and first unread book stayed in place after handoff, then switched back to **All**. The input-ready mark indicates when Rune reports readiness. It doesn’t measure the time from a physical click to a response. [Repeat the profile](build.md#profile-windows-startup).

### Where memory increased

A [separate memory profile](results/windows-memory.json) kept the same instrumented executable and data. Across six launches per mode, median private committed memory three seconds after launch was **17.9 MiB** when the list stayed on the CPU and **141.3 MiB** with automatic GPU handoff. Both modes displayed the list. The 123.4 MiB difference includes everything that changed with the rendering path. These counters cannot isolate driver allocations or measure graphics memory.

New desktop projects, Lab, Signal and the website starter now **stay on the CPU for ordinary windows**. The executable still contains both renderers. See [Choosing a renderer](../docs/rendering.md) for GPU-only views, exceptions and launch overrides.

In a [follow-up run](results/windows-residency.json) we moved the same list down 12,000 pixels and back five times. Windows private committed memory after each return includes a two-second settling period. Each row is one process.

| Policy | Initial | After 1 trip | After 5 trips |
| --- | --- | --- | --- |
| CPU default | 18.4 MiB | 27.0 MiB | 27.5 MiB |
| Automatic handoff | 159.6 MiB | 157.3 MiB | 159.0 MiB |
| Direct GPU | 140.1 MiB | 153.3 MiB | 153.6 MiB |

The 10,000 book records and visible-index vector occupied 480,000 bytes of capacity. Titles and authors borrow static strings. The tracked CPU glyph cache on the default path held steady at 428,544 bytes across the five trips. The two GPU modes each reported 4.84 MiB of logical textures and buffers on the last return. These figures cover specific allocations and cannot explain the entire process total. Most CPU growth came on the first trip. Five trips cannot establish long-term stability. [Repeat the memory test](build.md#profile-windows-memory).

### Scrolling and animation on Windows

For this 680 × 760 list at 60 Hz, **the CPU kept up with the GPU while using much less memory**. The same release executable ran four times per mode. Each run had an idle phase, a steady scroll at 1,600 pixels per second and a moving progress indicator above the stationary list. We alternated renderer order and varied which motion ran first. The [runner](motion_windows.py) checks actual viewport and indicator positions.

| Workload | Renderer | Draws in 5 s | p95 interval | CPU ms per second | Private memory |
| --- | --- | --- | --- | --- | --- |
| Scroll | CPU | 300 | 17.37 ms | 78.1 | 27.6 MiB |
| Scroll | GPU | 300 | 17.43 ms | 90.6 | 152.3 MiB |
| Indicator | CPU | 295 | 17.45 ms | 51.6 | 27.5 MiB |
| Indicator | GPU | 295 | 17.54 ms | 81.3 | 145.8 MiB |

Each number is the median of four five-second samples. CPU time sums user and kernel time for the app process, so 100 ms per second corresponds to 10% of one logical processor. At idle, median private memory was 18.1 MiB on CPU and 138.4 MiB after GPU handoff.

- **Frame spacing.** Rune’s public `on_frame_drawn` callback measures completed app draws. It cannot verify physical scanout. Each p95 uses the nearest rank within a run. No scroll interval exceeded 25 ms. Each mode had 20 animation intervals over 25 ms across four runs. They occurred at the indicator’s turnarounds. Rune reported unchanged frames around those positions and zero skipped frames. [See the trials](results/windows-motion.json).
- **Power.** The selected RTX 3060 averaged 10.26–10.36 W across the sample windows. CPU package power at idle varied from 69.52 to 79.89 W. The changes between idle and motion varied more than the differences between renderers. These component readings include other processes and don’t establish a power advantage for either mode.
- **Scope.** The list uses programmed offsets. The indicator is a small element. Test large windows, high refresh rates, images and complex effects before choosing a renderer for a whole app. [Repeat the motion test](build.md#profile-windows-motion).

### Compiler settings on Windows

The generated app already uses [Cargo’s release defaults](https://doc.rust-lang.org/cargo/reference/profiles.html#release) for speed. We tested a second speed build with full link-time optimization (LTO) and one code generation unit per crate. **The executable shrank by 12.9%. We saw no clear improvement in launch time or memory.** A fresh build of that profile took 11 minutes 21 seconds on this PC.

| 10,000-book app | Executable | Median time to list | Observed range | Median private memory at 3 s |
| --- | ---: | ---: | ---: | ---: |
| Birlinn release, level 3 | 39.42 MiB | 82.7 ms | 80.2–100.6 ms | 17.9 MiB |
| Birlinn full LTO, level 3 | 34.33 MiB | 82.0 ms | 77.5–97.5 ms | 17.9 MiB |
| Birlinn compact, full LTO, level s | 27.61 MiB | 83.9 ms | 73.4–99.6 ms | 17.8 MiB |
| C++ Win32 reference | 0.13 MiB | 71.6 ms | 62.0–80.7 ms | 2.1 MiB |

This separate run used the current CPU rendering policy on Windows x64. We primed each app once and rotated the order for [eight launches per build](results/windows-compiler.json). Keep comparisons within a run. The Win32 reference uses Windows controls and has different rendering and accessibility implementations.

We also isolated the [Rust search loop](search.rs) from the UI. Across 12 timed processes per configuration on [one logical CPU](results/windows-search-cpu2.json), the median cost per search was **103.5 µs** with `-O` and **106.2 µs** with `-O -C overflow-checks=yes`. Level 2 took 110.4 µs, host-specific code 101.2 µs, full LTO at level 3 took 103.7 µs and full LTO at level s took 115.4 µs. The [unrestricted run](results/windows-search.json) varied considerably, and the ranges still overlap on one CPU. Differences of a few microseconds are small relative to the variation we saw. These measurements exclude input handling, layout and drawing.

Ordinary integer overflow checks and debug assertions are already disabled in both release and compact builds. Explicit operations such as `checked_add` still report overflow. Compiling the domain module alone with `rustc -O` on this machine showed no overflow panic path in `Library::search`. The index in `Library::toggle` still had a bounds check. [Repeat both comparisons](build.md#compare-compiler-settings).

## macOS

On an Apple M4 Max with macOS 27.2.1, the [runner](apple.py) primed each of the five arm64 release apps once, then rotated the order across 12 launches per app, reversing it halfway. Times and memory are medians. SwiftUI is the native comparison. [See all 60 samples](results/macos.json).

| App | Window | List shown | Footprint | Stripped bundle | Stripped zip |
| --- | --- | --- | --- | --- | --- |
| Birlinn | 250 ms | 311 ms | 33.8 MiB | 31.04 MiB | 13.91 MiB |
| Flutter | 271 ms | 325 ms | 53.7 MiB | 18.97 MiB | 7.57 MiB |
| React Native | 258 ms | 336 ms | 48.8 MiB | 9.30 MiB | 3.45 MiB |
| SwiftUI | 335 ms | 389 ms | 43.3 MiB | 0.11 MiB | 0.03 MiB |
| Tauri | 315 ms | 545 ms | 93.8 MiB | 6.27 MiB | 2.15 MiB |

Birlinn showed the list first and used the least memory, but it had the largest bundle. The middle half of Birlinn’s launches took 290–562 ms, overlapping Flutter (312–407 ms) and React Native (296–361 ms), so the order of the first three is inconclusive. Every app had at least one slow launch, the worst a 5.7 s React Native outlier. Medians hide these. Tauri’s window appeared at a similar time to the others, but WebKit drew the list about 230 ms later.

- The clock starts immediately before [NSWorkspace](https://developer.apple.com/documentation/appkit/nsworkspace/openapplication(at:configuration:completionhandler:)) asks LaunchServices to open the bundle, as Finder does. The [probe](mac_probe.swift) records when the app’s first window exists, then captures it until the selected tab’s teal color appears. Capturing adds overhead.
- Footprint is the [physical footprint](https://developer.apple.com/documentation/xcode/gathering-information-about-memory-use) three seconds after the list appears, summed over the app and every process macOS holds it responsible for. Launching through LaunchServices matters. A process started directly by the runner would make the terminal responsible for WebKit’s helpers. Tauri’s total includes WebKit’s page, GPU and network processes, and its app process alone used 29.8 MiB. Each other app had one small extra process, which added about 2.2 MiB to its total.
- Size counts the whole `.app` after `strip -x` on every Mach-O file, and a maximally deflated zip of it as a rough download size. As built, Birlinn was 37.53 MiB and React Native 17.22 MiB. The other bundles changed by less than 0.1 MiB, except Tauri at 9.37 MiB. SwiftUI uses frameworks the OS already ships.
- Each app opened at 680 × 760 points. React Native used [React Native for macOS](https://microsoft.github.io/react-native-macos/) 0.83.2, three versions behind the iPhone app. See the [build notes](build.md#macos-and-iphone).

## iPhone

On an iPhone 14 Plus with iOS 27.3, the runner primed each app once, then rotated five apps through six rounds. The phone stayed unlocked and untouched. Times and memory are medians. [See the samples](results/ios.json).

| App | Launch | Footprint | Stripped bundle | Stripped zip |
| --- | --- | --- | --- | --- |
| Birlinn | 106 ms | 48.6 MiB | 28.06 MiB | 12.75 MiB |
| Flutter | 152 ms | 75.8 MiB | 14.30 MiB | 6.07 MiB |
| React Native | 153 ms | 35.3 MiB | 11.05 MiB | 4.28 MiB |
| Tauri | 176 ms | 74.3 MiB | 4.51 MiB | 1.85 MiB |
| SwiftUI | 191 ms | 15.6 MiB | 0.15 MiB | 0.04 MiB |

Birlinn reached the foreground first. Each app’s launch times were within 25 ms of each other, so the order holds. Native SwiftUI was slowest by this measure but used the least memory, a third of Birlinn’s. Birlinn had the largest bundle. Two of Birlinn’s six memory samples were near 38 MiB instead of 48.6 MiB. We did not find out why.

- Launch is Apple’s [App Launch](https://developer.apple.com/documentation/xcode/reducing-your-app-s-launch-time) trace, from the first life-cycle period until “Foreground - Active”. It misses work after that point, such as Flutter’s first Dart frame, React Native’s JavaScript render or Tauri’s web page. The JSON also records when initial frame rendering began.
- Footprint comes from an Instruments Activity Monitor trace three seconds after a separate launch. iOS names `launchd`, not the app, as responsible for WebKit’s processes, so the runner adds WebKit processes started after the app. Tauri’s web content used 42.3 MiB of its total, and the app process 15.6 MiB. Tauri was measured on its own after this was fixed, with six launches.
- One session lost its connection to the phone after three rounds. The JSON combines those three complete rounds with three from a second session.
- Size is measured as on macOS. Every app is signed the same way with a development profile, so the bundles include `embedded.mobileprovision`. These are not App Store downloads, which Apple thins and encrypts.
- Scroll frame timing is not measured yet. It needs touch injection on the physical phone.

## Build size

The original `--compact` comparison used Rust size optimization, thin link-time optimization and one code generation unit per crate. Both builds have the same features, assets, 10,000 entries and development configuration. The [desktop follow-up](#desktop-compact-builds) below covers the current CLI. The [build instructions](build.md#compare-release-size) and [section sizes](results/sizes.json) let you repeat the comparison.

| Artifact | Release | Compact | Reduction |
| --- | --- | --- | --- |
| Windows x64 EXE | 39.43 MiB | 28.70 MiB | 27.2% |
| Android ARM64 APK | 35.17 MiB | 27.60 MiB | 21.5% |

Cargo selects platform dependencies for each target. In this project the Windows wgpu backend is DirectX 12. Android selects Vulkan and OpenGL ES. Shared Rune code for layout, text, rendering and input still ships on each platform.

- The Windows EXE’s machine code section shrank from 30.93 to 21.92 MiB. The release link map attributes about 24 MiB of code to Rune archives, including 3.82 MiB for text and 2.07 MiB for rendering. Those estimates depend on where generic and inlined functions land. The three compressed Inter fonts together occupy 0.58 MiB.
- The APK contains a single ARM64 native library. It shrank from 32.76 to 25.19 MiB. Android bytecode remained at 2.37 MiB. Both APKs use the same uncompressed library packaging.
- Compact builds cost more compilation time. The first Windows compact build on this machine took 9 minutes 27 seconds. Even with dependencies cached, linking a second generated project took about three minutes. Use the standard build for day-to-day iteration.

### Desktop compact builds

The CLI now uses full link-time optimization (LTO) for Windows `--compact` builds and strips symbols from Linux `--compact` builds. Regular releases and mobile profiles are unchanged. The reading list retained its existing features and CPU rendering. These figures use separate trials from the earlier cross-framework comparison.

| Target and change | Executable | Median time to visible list | Median memory at 3 s |
| --- | --- | --- | --- |
| Windows x64, thin → full LTO | 28.70 → 27.61 MiB | 97.9 → 93.4 ms | 18.0 → 17.9 MiB private |
| Linux x64, retain → strip symbols | 42.24 → 30.73 MiB | 42.1 → 42.1 ms | 31.9 → 32.6 MiB PSS |

Each test primed both executables and alternated their order. On Windows we ran [eight launches per build](results/windows-lto.json). On Ubuntu 24.04 under WSL 2 we ran [six per build](results/linux-strip.json) in a 680 × 760 Xvfb display. The Linux check sampled the same tab and book cover colors as Windows every 5 ms and read `Pss` from `/proc/PID/smaps_rollup`. Launch ranges overlap. These changes save file space. Full LTO can increase link time, and a stripped executable carries less information for debugging.

### Compact build checks

In a [separate Windows run](results/windows-compact.json), the regular build displayed the list in a median **93 ms** and the compact build in **136 ms**. The runner primed both builds, then measured four launches each, rotating the order. This small sample suggests a startup cost for the smaller build. The ordinary release remains the default optimized profile.

On the Pixel 6a, both variants started at book one and reached book 34 after five swipes. The [Android checks](results/android-compact.json) recorded p95 presentation intervals of 16.84 ms for release and 16.78 ms for compact. We ran each build separately and saw launch times fall within each batch. Treat these as functionality checks. The batches don’t establish a startup advantage on Android.

### macOS and iPhone compact builds

On macOS and iOS, `--compact` now also strips the symbol table, as on Linux, and uses full LTO, as on Windows. Before this change, no Apple build was stripped. The executable is almost the whole bundle, and 5.3 MiB (iPhone) to 6.5 MiB (Mac) of it was a symbol table that is unused at run time. Regular releases are unchanged.

| 10,000-book reading list | macOS bundle | macOS zip | iPhone bundle | iPhone zip |
| --- | ---: | ---: | ---: | ---: |
| Release | 37.53 MiB | 14.95 MiB | 33.37 MiB | 13.62 MiB |
| `--compact` | 19.42 MiB | 9.90 MiB | 17.45 MiB | 9.09 MiB |
| `--compact` on Rune `dev` | 17.13 MiB | 8.85 MiB | 15.46 MiB | 8.20 MiB |

The compact builds have about half the bundle size and a third less to download. The third row points the same app at upstream [Rune dev fe288ae75](https://github.com/anomalyco/rune/commit/fe288ae75df835adb6328c0458299d6d9b78db2b) through a Cargo `[patch]`, with `virtual-list` added to the shared Rune features. It built without code changes. Birlinn’s Rune pin is unchanged.

Launch and memory did not change. On the Mac with [12 rotated launches per build](results/macos-compact.json), the median time until the list appeared was 286, 286 and 270 ms, and the median footprint was 33.8, 33.7 and 33.7 MiB. On the iPhone 14 Plus with [six rounds](results/ios-compact.json), the median launch was 108, 107 and 105 ms and each range was within 8 ms. The median footprint was 48.8, 48.9 and 48.7 MiB. The release and current-pin compact builds each had one sample at 38.1 MiB, and the compact build also had one at 59.7 MiB. Counter and reading-list UI tests passed on macOS and the iPhone Simulator with `apple_smoke.py --compact`. We did not measure scrolling. On Windows, size optimization increased scroll work by a few percent.

We then repeated the five-framework comparison with Birlinn’s smallest build, `--compact` on Rune `dev`. The other apps used the release builds from the [macOS](#macos) and [iPhone](#iphone) sections. Medians come from 12 rotated launches per app on the Mac and six on the iPhone. Bundles are stripped.

| App | Mac list shown | Mac footprint | Mac bundle | iPhone launch | iPhone footprint | iPhone bundle |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Birlinn compact on Rune `dev` | 279 ms | 34.2 MiB | 17.13 MiB | 107 ms | 37.8–59.6 MiB | 15.46 MiB |
| React Native | 308 ms | 49.1 MiB | 9.30 MiB | 161 ms | 35.4 MiB | 11.05 MiB |
| Flutter | 312 ms | 53.6 MiB | 18.97 MiB | 152 ms | 75.8 MiB | 14.30 MiB |
| SwiftUI | 369 ms | 43.6 MiB | 0.11 MiB | 191 ms | 15.6 MiB | 0.15 MiB |
| Tauri | 452 ms | 94.4 MiB | 6.27 MiB | 187 ms | 73.7 MiB | 4.51 MiB |

Birlinn showed the Mac list first. The middle half of its launches took 249–306 ms, overlapping React Native at 290–330 ms. It also used the least memory on the Mac. On the iPhone it reached the foreground first in every launch. Its bundle went from the largest to between Flutter and React Native on both platforms. [Mac samples](results/macos-smallest.json), [iPhone samples](results/ios-smallest.json). The iPhone file combines four rounds from one session with two from another, after an empty launch trace stopped the first.

Every Birlinn iPhone footprint in these runs, release or compact, fell at about 37.8, 48.7 or 59.6 MiB. These levels are 10.9 MiB apart. This looks like a whole buffer, probably the number of display buffers in flight, rather than an effect of the build. The table therefore gives the range. Four of six samples in this run landed on the lowest level, so its 37.8 MiB median is not a memory improvement.

We separated the settings using [stripped executables](results/apple-sizes.json) built on Rune `dev`. On macOS, ThinLTO with `opt-level = "s"` and one codegen unit took the stripped executable from 29.42 to 26.53 MiB. Full LTO brought it to 17.23 MiB. On iOS the steps were 25.33, 23.27 and 15.24 MiB. On its own, `panic = "abort"` reached 22.85 MiB on macOS and 20.03 MiB on iOS. We left it out because it would disable Rune’s per-window panic recovery. With full LTO, a clean compact build of the reading list took three to five minutes on an M4 Max.

## Testing Rune dev

The earlier comparison tables describe the builds measured at the time. The integration branch first moved to [1cf081802](https://github.com/anomalyco/rune/commit/1cf0818029f319bd68e300ec8035908f4106e9f8) and removed the retired vendor patches. That revision includes the [Windows jump-list dependency fix](https://github.com/anomalyco/rune/issues/8155). The next comparison used [71a2c486e](https://github.com/anomalyco/rune/commit/71a2c486e948dd7645dde1465dab36118a30c6f6), including Rune's [Windows bitmap change](https://github.com/anomalyco/rune/pull/8163). The [original proposal](https://github.com/anomalyco/rune/issues/8157) saved 6.68 MiB of resident bitmap pages for a 680 × 760 client in a 3840-wide buffer. That specific allocation can grow when a window is enlarged.

We compared the same 10,000-book release app on Windows x64 using Rust 1.99.1. Both builds kept editing, accessibility, retained painting and partial damage available. We primed both apps and rotated four measured launches per build. The [release measurements](results/windows-rune-update.json) compare `birlinn_before` (1cf081802) with `birlinn` (71a2c486e). The executable shrank 3.6%. Private bytes increased slightly. The time ranges overlap, so more samples would be needed to claim a startup improvement.

| Rune | Executable | Median visible list | Range | Median private memory at 3 s |
| --- | ---: | ---: | ---: | ---: |
| 1cf081802 | 37.20 MiB | 95.83 ms | 79.05–96.50 ms | 17.97 MiB |
| 71a2c486e | 35.85 MiB | 89.32 ms | 81.95–98.69 ms | 18.23 MiB |

### CPU painter thread counts

The overnight [headless trials](build.md#compare-cpu-painter-thread-counts) varied the pool size on one Core i9-12900K. Across 506 groups and 487,500 timed frames, all pixel checks passed. At 680 × 760 with 27 px steps, two threads beat twelve in 34 of 34 pairs. At 2560 × 1440 with 160 px steps, two lost in all 11 comparisons. This made a fixed cap risky.

We took the leading count for each of five workloads into [live Windows trials](build.md#compare-live-windows-paint-times) on 71a2c486e. Each round rotated the order of six pool sizes including the 12-thread reference. Each run scrolled down and back for 60 frames. The two largest clients extended beyond the usable area of the 1920 × 1080 desktop. The narrow client is a Windows window. All 10,800 scroll offsets matched and every window returned to its original pixels.

| Client | Step | Overnight candidate, including caller | Median work at 12 | Median work at candidate | Faster rounds | Paired work reduction | Paired p95 reduction |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 390 × 844 | 27 px | 1 | 0.639 ms | 0.586 ms | 6/6 | 11.1% | 8.7% |
| 680 × 760 | 27 px | 2 | 0.681 ms | 0.610 ms | 6/6 | 10.6% | 9.1% |
| 1366 × 900 | 160 px | 3 | 1.343 ms | 0.920 ms | 6/6 | 31.4% | 26.5% |
| 1920 × 1080 | 160 px | 5 | 1.483 ms | 1.144 ms | 6/6 | 23.1% | 16.6% |
| 2560 × 1440 | 160 px | 7 | 1.720 ms | 1.583 ms | 4/6 | 5.2% | 3.9% |

Work is Rune's update plus encode time, measured through `App::on_frame_encoded`. Times are medians of six run medians. Percentages are medians of within-round reductions from twelve threads. The overnight candidates reduced median work in 28 of 30 pairs, with a median reduction of 0.133 ms (14.1%). Draw intervals stayed near 16.6 ms. No interval within a run exceeded 25 ms.

The [per-run data](results/windows-rune-pools.json) include all six thread counts. Three threads also did well across the live tests, but the headless and windowed rankings differed, especially for the largest client. These results cover one desktop, one list and one refresh rate. We left the shipping thread policy unchanged.

### Waking only the requested paint workers

The [experimental Rune diff](https://github.com/jtwebman/rune/compare/71a2c486e948dd7645dde1465dab36118a30c6f6...efec57b5a8f724e9c852b747aa360ec3e27bab85) replaces a broadcast with a condition variable per worker. We kept the pool at 12 in both builds, alternated build order across six pairs per client and reused the five workloads above. The headless check compared every frame of a separate 33-frame pass across all six baseline pool sizes and the experimental build. All checks passed. The live test also verified scroll offsets and matching images at the top.

| Client | Headless work reduction | Live work reduction | Live p95 reduction | Faster live pairs |
| --- | ---: | ---: | ---: | ---: |
| 390 × 844 | 0.9% | 0.0% | −3.1% | 3/6 |
| 680 × 760 | 7.0% | 4.0% | 13.1% | 6/6 |
| 1366 × 900 | 2.0% | −3.3% | −0.3% | 2/6 |
| 1920 × 1080 | −1.7% | −3.0% | −11.7% | 2/6 |
| 2560 × 1440 | −6.4% | 14.4% | 2.9% | 5/6 |

Negative reductions indicate slower frames. The [paired results](results/windows-rune-worker-wake.json) show a median saving of 0.010 ms across the 30 live pairs. This change alone does not explain the larger gains from changing thread counts. It remains a separate experiment. Reproduce it by building the [two fixtures](build.md#compare-cpu-painter-thread-counts) at each linked revision with the same diagnostics, then running the same cases with the 12-thread reference in both builds. In the JSON, `trial` is unmodified scheduling and `wake` is the worker-specific change.

### Small vertical scroll copies on Rune dev

When this was measured, the integration branch pinned [Rune dev ccadc3955](https://github.com/anomalyco/rune/commit/ccadc3955e009a0d3e08c62f49ffe9dc93aadad3). We compared that build with [an experimental change to vertical copying](https://github.com/jtwebman/rune/compare/ccadc3955e009a0d3e08c62f49ffe9dc93aadad3...2a6e75f108c0c200345d89ff4587a463dc61fb26) on a Windows x64 Core i9-12900K. The app, CLI and Lab keep upstream scheduling. See the [reproduction steps](build.md#compare-scroll-copies-and-full-repaints) and [measurements](results/windows-rune-scroll.json).

Rune copies vertically shifted pixels in batches of disjoint rows. Each batch finishes before the next starts. With a 64 px shift, one frame can need many rounds of worker synchronization. The experiment keeps an existing sequential path for Windows when the client is under 8 MiB of visible RGBA pixels and even the widest batch has less than 80 KiB per participating thread. Larger copies keep the original policy. These are trial thresholds chosen from one machine.

Six alternating pairs per case on a 12-thread pool gave the following median frame-time reductions. A negative number indicates a slowdown. Live results measure Rune update plus encode time in a real window on a 60 Hz desktop. The two largest live clients extended beyond the usable display area.

| Client and scroll step | Headless | Live | Live p95 | Faster live pairs |
| --- | ---: | ---: | ---: | ---: |
| 680 × 760, 64 px | 19.5% | 31.2% | 26.1% | 6/6 |
| 1366 × 900, 64 px | 19.8% | 38.8% | 47.2% | 6/6 |
| 1366 × 900, 160 px | 13.4% | −0.2% | −1.5% | 3/6 |
| 1920 × 1080, 96 px | 20.5% | 19.9% | 10.8% | 6/6 |
| 2560 × 1440, 64 px, unchanged path | 1.7% | 19.1% | 18.0% | 4/6 |

The live control varied substantially despite using the same copy path. We repeated six pairs at a fixed 1366 × 900, rotating four scroll steps in each process. The changed 64 px and 160 px paths won all 12 pairs, saving 43.6% and 21.5% respectively. The 27 px control improved by 0.6%. The 192 px control was 2.4% slower in the median and lost all six pairs. The varying 160 px result warrants further testing. None of the 6,480 live frames had an in-run draw interval above 25 ms. These work-time measurements do not establish a higher display frame rate.

The five targeted headless cases, including 680 × 760 at 160 px, were faster in 29 of 30 pairs with a median 17.1% reduction. The median time spent copying pixels at 1366 × 900 with 64 px steps fell from 0.452 to 0.117 ms. The largest remaining stages were updating the app and runtime (0.694 ms) and planning the scroll (0.399 ms). Full resize repaints changed by 0.1% across 12 pairs. The unchanged 3840 × 2160 case changed by 0.3%.

Limiting both processes to four logical CPUs and a four-thread pool on this same PC reduced median frame time by 8.2% at 680 × 760 with 64 px steps (4/4 pairs). This was the only case expected to switch paths with four threads. The 1366 × 900 control at the same step measured 5.0% slower. More hardware and refresh rates are needed to validate the thresholds.

The experimental executable grew by 512 bytes. The median visible launch time went from 88.9 to 95.7 ms and private memory at three seconds went from 18.18 to 18.34 MiB. These four-launch samples overlap. There is no evidence of a launch or memory improvement.

### Runtime and CPU scroll planning

The old headless fixture requested a new view on every scroll, even when the app state was unchanged. Both [the stage fixture](paint_stages.rs) and [the worker fixture](painter.rs) now issue the scroll through `update_if` and leave invalidation to Rune. The live window already did that. On [dev b269fa737](https://github.com/anomalyco/rune/commit/b269fa737cd554e9d84cb0799d595f7b6b6879a8), fixing the fixture reduced median frame time by 19.7% across 54 pairs. That difference belongs to the benchmark alone. Earlier headless tables use the old fixture.

In a separate 1366 × 900 window, Rune's public stage events showed positive commit time on 0, 6, 27 and 86 of 240 frames at steps of 4, 27, 64 and 160 pixels respectively. The runtime's paint stage took 0.20–0.26 ms on average across those cases. It prepares drawing commands before the CPU painter plans which pixels to reuse.

We compared [a change to the scroll keys and exact geometry check](https://github.com/jtwebman/rune/compare/b269fa737cd554e9d84cb0799d595f7b6b6879a8...567c23a9e40ab4f858f04cd12f429bc5b31c97af) with that same dev revision. Both used the original worker and copy policies. The table shows median time saved within alternating pairs. A negative value means the candidate was slower.

| Windows x64, Core i9-12900K | Planning | Frame work | p95 | Faster pairs |
| --- | ---: | ---: | ---: | ---: |
| Headless, 12 threads | 27.8% | 8.6% | 7.4% | 53/54 |
| Headless, 4 threads with CPU affinity | 29.6% | 11.0% | 9.2% | 36/36 |
| Live window, 60 Hz, update plus encode | — | −1.1% | −0.2% | 11/24 |

At 1366 × 900 and 64 px per step, the 12-thread headless median for planning went from 0.408 to 0.286 ms. Full resize repaint time changed by less than 0.3% in both pools. The window benchmark executable grew by 3 KiB. The live results do not establish a user-visible speedup.

In a separate verification pass the combined pixel hashes matched across the old fixture, updated fixture and patched build for all 991 images per build. We rejected an earlier live attempt when the top-of-list image changed between cases before a scroll. Repeating the entire run passed the original checks. See the [measurements](results/windows-rune-planning.json) and [reproduction steps](build.md#trace-runtime-work-and-compare-planning). The integration branch still uses upstream rendering.

### Windows startup and memory on Rune dev

The Windows reading list uses a search field, accessibility, CPU painting and 10,000 rows. On [Rune dev f3c70c408](https://github.com/anomalyco/rune/commit/f3c70c408baea7491b595e45acbb6b7d2004daec) we measured two changes independently with Rust 1.99.1 on a Core i9-12900K. Each comparison primed both builds and alternated eight measured pairs. Sizes come from the normal release executable. Times and private committed bytes come from a separate instrumented release with the same features. See [instructions](build.md#compare-windows-footprint-and-startup) and [paired measurements](results/windows-rune-footprint.json).

#### Optional Windows font fallback

| Median or file size | Bundled Inter | Windows fallback |
| --- | ---: | ---: |
| Executable | 36.53 MiB | 35.92 MiB |
| Start of first frame through layout | 18.42 ms | 5.01 ms |
| Process creation to first presentation | 50.64 ms | 40.11 ms |
| Process creation to input ready | 55.98 ms | 46.98 ms |
| Private memory at three seconds | 18.05 MiB | 16.92 MiB |

Replacing `embedded-fonts` with `text-full` saved 616.5 KiB on disk. Rune spent about 1.85 ms longer setting up fonts initially, then finished first layout sooner in all eight pairs. First presentation was earlier in seven of eight pairs. The link maps still attribute about 4.51 MiB of code to `rune-text` in each release. The full text engine also comes in through `rune-edit`. Switching to `text-system` alone would still pull in `text-full` with this dependency graph.

This changes the typeface. Both windows showed the expected books and passed the [UI Automation checks](accessibility_windows.ps1), including changing and clearing search, toggling a book and filtering. The test covered the sample's English text on one Windows installation. Keep bundled fonts for predictable metrics across machines. Check required scripts, fallback and wrapping before opting into Windows fonts. These times cover warm launches and Rune's own marks. They do not measure disk cold starts or physical display latency.

#### Win32 keyboard layout storage

A separate [experimental Rune patch](https://github.com/jtwebman/rune/compare/f3c70c408baea7491b595e45acbb6b7d2004daec...4b4003e71f1e51b4d546a268ecd6b3e5ff8454d7) keeps Inter and uses the first scan-code pass to size the 16 modifier maps. It avoids 4,096 repeated `MapVirtualKeyExW` calls per prepared layout. On the active layout, total usable modifier capacity fell from 7,168 to 3,584 entries. Live Rust heap per layout went from 406,672 to 205,968 bytes, saving 196 KiB. The [isolated test](windows_layout.rs) produced identical sorted output for all 2,057 modifier and number-pad mappings. AltGr detection was unchanged. The 111 passing Rune window tests included the keyboard tests. Both stock and patched runs failed the same `wm_paint_while_buffering_validates_without_rearming_until_handler_exits` assertion.

Across eight alternating pairs of 51 preparations, median layout preparation time fell from 2.21 to 1.33 ms. Every pair favored the change. The cache can warm off the UI thread. In a separate launch comparison with Inter enabled, the executable grew by 512 bytes, first presentation changed from 63.41 to 61.69 ms and median private memory from 18.03 to 18.00 MiB. The launch and private memory ranges overlap. The isolated cache result is repeatable on this machine. A process-wide improvement remains uncertain.

### Windows runtime size and row allocations

On [Rune dev 2fec5e60f](https://github.com/anomalyco/rune/commit/2fec5e60fed9268a594fad2dac4eadf20538c7a8), the 36.52 MiB Windows reading list contains 28.80 MiB of executable code. The MSVC map attributes about 13.32 MiB to the `rune` archive, including 8.63 MiB associated with `rune::runtime`. The separate `rune-core` archive accounts for 0.44 MiB, with 325,440 of its 464,832 bytes associated with shape math. The map also attributes 4.50 MiB to `rune-text`. These groups include inlined types, generics, padding and unwind helpers. They estimate where to investigate. Removing a module can also change code generated elsewhere.

[Repeat the comparison](build.md#compare-windows-runtime-builds) or inspect the [individual measurements](results/windows-runtime.json). Each row changes one thing in the same 10,000-book app with CPU rendering, text editing, accessibility and bundled Inter enabled. The table shows release file sizes, then medians from eight warm launches per instrumented build on Windows x64, Core i9-12900K, Rust 1.99.1 MSVC.

| Build | Executable | First presentation | Input ready | Private memory at 3 s |
| --- | ---: | ---: | ---: | ---: |
| Reference | 36.52 MiB | 45.10 ms | 51.55 ms | 17.98 MiB |
| Disable retained paint and partial damage | 35.40 MiB | 44.66 ms | 50.73 ms | 17.88 MiB |
| Optimize `rune` and `rune-core` for size | 34.83 MiB | 48.78 ms | 55.60 ms | 18.20 MiB |
| Format row keys on the stack | 36.50 MiB | 45.71 ms | 51.65 ms | 18.10 MiB |

Keep the default paint features and compiler settings. Disabling both paint features saved 1.13 MiB but increased median scroll work by 25.1%, with 35 of 36 pairs slower. Using `opt-level = "s"` on just those two crates saved 1.70 MiB but increased median scroll work by 4.3% and resize work by 18.9%. All four builds passed the [UI Automation checks](accessibility_windows.ps1) and matched pixel hashes across 991 headless frames per build. Changes in scroll work are medians of paired percentage changes across nine cases and four rounds. Resize covers two cases and four rounds.

#### Reading-list row keys

The [template](../cli/reading-list/src/ui/mod.rs) now uses Rune's public `virtual_rows_key_with` callback to emit the same decimal `book-{id}` keys from a stack buffer. The first frame saves just 11 allocations. Changing the filter can visit thousands of keys. On the main thread, `procwatch` counted these allocation and reallocation requests in all five repetitions.

| Transition | Original | Stack keys |
| --- | ---: | ---: |
| First frame | 3,436 | 3,425 |
| All to Finished | 3,408 | 908 |
| Finished to All | 11,274 | 1,266 |
| All to Unread | 8,222 | 714 |
| Unread to All | 10,648 | 640 |

Going from Finished to All avoided 10,008 requests and 100,080 bytes of temporary allocations. All five images matched. Scroll time showed no consistent change. Headless work was within 0.1%. Live update plus encode work increased 13.3% in the first eight pairs, then fell 1.2% in a separate 24-pair comparison. Neither live comparison recorded a gap above 25 ms. This change targets filter allocations.

#### First use of native Inter

The [Rune patch](https://github.com/jtwebman/rune/compare/a180f9a0893779fdc76c3125c56f6e316966ecfd...ecc62268c0cae009c3c97ea9883dc4d1978fd6dd) uses the decoded length known at compile time to reserve each font's buffer on first use. The old estimate of twice the compressed length was just short for all three weights. When the output grew, the inflater doubled capacity. In a separate inflation check the final Regular, Medium and SemiBold buffers fell from 794,240, 811,336 and 814,512 bytes to 411,640, 417,300 and 419,744 bytes, respectively. Each decoded buffer matched the original file.

With the original row keys, the first `Runtime::frame` after setup went from 5,007,595 to 3,405,867 bytes requested and from 3,310,921 to 1,709,193 bytes freed. Two fewer reallocations removed 1.53 MiB of allocation traffic. Net growth stayed at 1,696,674 bytes. The five screen hashes matched. Both 38,299,136-byte executables contained one copy of each packed face and no complete raw face. Eight alternating launch pairs measured 45.08 vs 44.38 ms to first presentation and 18.02 vs 18.09 MiB private at three seconds. Those samples do not establish a startup or steady-state memory benefit.

#### Changes between two Rune dev revisions

[The next 26 upstream commits](https://github.com/anomalyco/rune/compare/2fec5e60fed9268a594fad2dac4eadf20538c7a8...a180f9a0893779fdc76c3125c56f6e316966ecfd) include changes to runtime sorting, host hooks, layout and shader features. With the same manifest and original keys, the release executable went from 38,299,136 to 36,719,616 bytes (35.02 MiB). The map attributed 125.5 KiB less to `rune::runtime` and 7.6 KiB less to `rune-core`. Most of the reduction was in read-only data, which shrank by 1,213.5 KiB.

Birlinn sets `default-features = false`. With [Rune's new shader feature](https://github.com/anomalyco/rune/pull/8716), that now excludes the 624,384-byte `uber_dx12.dxbc` archive. Enabling `uber-shaders` on that same revision brought the release back to 36.40 MiB. That leaves a 125.5 KiB saving relative to the original build with full shaders. The 1.38 MiB difference between the two newer builds includes other code and data linked by the feature. Recheck GPU-rendered images, SVG, text and shadows before changing dependencies in an app. These runs exercised the CPU path.

In a separate headless run with two rounds, both revisions matched across 991 frames. Median paired scroll work fell 0.2% over 18 pairs. Resize work rose 1.1% over four pairs. We excluded an earlier run using different scroll drivers and repeated with the same `update_if` path on both revisions.

The direction of the startup result reversed across two independent sets of eight paired launches. Median first presentation went from 53.19 to 44.55 ms in the first set and from 45.59 to 49.32 ms in the second. The newer build presented sooner in 9 of 16 pairs. Median private memory across both sets went from 18.09 to 18.11 MiB. Neither result supports a reliable improvement. The newer revision also passed the UI Automation checks. The results use disposable Cargo overrides. Birlinn's pinned dependency is unchanged.

### Inside Rune's Windows runtime

[Reproduce these runs](build.md#attribute-runtime-code-and-test-retained-region-updates) or see [individual samples](results/windows-runtime-features.json). We used the 10,000-book reading list at Birlinn `e5249d71e` with [Rune dev edb144ea0](https://github.com/anomalyco/rune/commit/edb144ea0e57f5d436500664d5cbbbdef01599b2) on Windows x64, Core i9-12900K, Rust 1.99.1 MSVC. The app uses stack keys and CPU painting. Compare within this experiment because the app and Rune both changed since the earlier runs.

Of the estimated 8.51 MiB associated with `rune::runtime`, the largest identifiable subsystems were applying view changes (`commit`, 1.87 MiB), painting (1.72 MiB), and input (1.56 MiB). The [link-map analyzer](runtime_map.py) leaves about 1.10 MiB unassigned, including symbols that only mention a runtime type. Another way to group the same code is by cleanup during unwinding. MSVC cleanup handlers accounted for 1.28 MiB **within** the 8.51 MiB. These estimates include padding and generic code. A subsystem's total does not predict how much deleting a feature will save.

| Windows build | Executable | Runtime estimate | First presentation | Input ready | Private memory at 3 s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rune dev | 34.53 MiB | 8.51 MiB | 68.81 ms | 76.50 ms | 18.03 MiB |
| Patch, isolated updates off | 34.36 MiB | 8.34 MiB | 66.53 ms | 74.78 ms | 18.15 MiB |
| Patch, isolated updates on | 34.60 MiB | 8.51 MiB | 64.63 ms | 71.90 ms | 18.11 MiB |
| Rune dev, abort on panic | 25.68 MiB | 7.10 MiB | 67.18 ms | 74.02 ms | 18.06 MiB |

The last three columns are medians of eight warm launches for each instrumented app, rotated across all four builds. Compared with the unmodified build, the two smaller executables presented sooner in five of eight pairs (isolated updates off) and four of eight (abort). The launch ranges overlap. Neither showed a clear improvement in private memory. All four passed UI Automation for search, clear, toggle and filtering. CPU image hashes matched across 991 headless frames per build, including resize. The first frame after setup requested 5,007,549 bytes in 3,426 allocations and reallocations in each build. The four filter transitions also had identical allocation counts and bytes.

Median paired scroll work across 36 headless pairs changed by less than 1% in each comparison with stock. Disabling region splicing increased resize work by 1.8% across eight pairs. All 32 live runs returned to the same screenshot without a gap over 25 ms. We repeated the headless measurements after compilation finished and kept only that pass.

#### Optional retained region updates

[The proposed feature](https://github.com/jtwebman/rune/compare/edb144ea0e57f5d436500664d5cbbbdef01599b2...dfee29714965f9d3be06b58fdce8c779a8283258) controls how Rune updates a `RetainedRegion`. It is enabled by default. In a build with `default-features = false`, leave `retained-splice` off to update through the existing full-view fallback. Keep it on for frequent updates to small regions inside expensive views. This choice is independent of `retained-paint`, which stayed enabled for scrolling in every build.

Turning the shortcut off saved 169.5 KiB compared with unmodified Rune and 240.5 KiB compared with the same patch enabled. The enabled executable grew 71 KiB compared with stock, even though the runtime estimate changed by just 160 bytes. Linking changes affect the whole image. In [a separate integration test](https://github.com/jtwebman/rune/blob/dfee29714965f9d3be06b58fdce8c779a8283258/crates/rune/tests/retained_splice.rs) two invalidations produced the expected children and preserved a sibling with either setting. The root view ran once in total with splicing and three times with the fallback. The reading list itself uses no retained regions.

#### Panic behavior and file size

Changing only the release panic strategy to `abort` saved 8.85 MiB (25.6%) across the **whole executable**. The runtime estimate dropped by 1.40 MiB. Much of the remaining difference was in other code and read-only data. An abort ends the process on a Rust panic. It prevents [Rune's per-window recovery](https://github.com/anomalyco/rune/blob/edb144ea0e57f5d436500664d5cbbbdef01599b2/crates/rune/src/runtime/panic_recovery.rs) and the [Birlinn worker's provider panic handling](../src/worker.rs) from recovering. Keep unwinding when either behavior matters. Birlinn's release defaults and dependency pin are unchanged.

### Automatic retained regions on Windows

A [single label](minimal_window.rs) in a 680 x 760 window makes a useful control for the 10,000-book app. We built both with the same manifest, CPU renderer, embedded fonts, text editing, accessibility, partial damage, retained painting and panic unwinding. The small app never calls the reading-list library. These [Windows x64 results](results/windows-runtime-link.json) use Birlinn `edca9c627`, [Rune dev f5903c6e9](https://github.com/anomalyco/rune/commit/f5903c6e9de3e017960b2485f270ff46881a1cd1) and Rust 1.99.1 MSVC. [Reproduction steps](build.md#measure-automatic-retained-regions-on-windows) include both map analyzers.

In an ordinary release the estimated `rune::runtime` code inside Rune objects differed by just 32 bytes (8,934,785 for the label and 8,934,753 for the list). With ThinLTO the estimates differed by 16 bytes (9,138,953 and 9,138,937). Both apps link much of the same general-purpose runtime. For example, [applying a view update](https://github.com/anomalyco/rune/blob/f5903c6e9de3e017960b2485f270ff46881a1cd1/crates/rune/src/runtime/commit/apply.rs#L30) handles scroll state, growth animations and visual effects based on data available at runtime. A linker needs proof that no reachable code can request a capability, including after startup.

| Windows build | Label | Label with patch | List | List with patch |
| --- | ---: | ---: | ---: | ---: |
| Ordinary release | 32.18 MiB | - | 32.38 MiB | - |
| ThinLTO | 32.50 MiB | - | 32.71 MiB | 32.71 MiB |
| Full LTO | 26.86 MiB | 26.58 MiB | 29.83 MiB | 29.56 MiB |
| Windows `--compact` | 20.22 MiB | 20.02 MiB | 22.56 MiB | 22.37 MiB |

The [automatic patch](https://github.com/jtwebman/rune/compare/f5903c6e9de3e017960b2485f270ff46881a1cd1...75cc20faf719552dcf112f954753ec5d0dbb81a4) records the first construction of a `RetainedRegion`. If no constructor can run, full LTO can discard its expansion and isolated updates. With ordinary speed optimizations and full LTO, the list shrank by **274 KiB** and the label by **293.5 KiB**. The Windows compact profile already uses full LTO, optimizes for size and sets one codegen unit. The patch saved another **195 KiB** for the compact list and 213 KiB for the compact label. Under ThinLTO the list grew by 7.5 KiB and retained both paths. We prefer the automatic approach for full LTO because existing callers keep isolated updates, including with `default-features = false`. The Birlinn pin and build defaults remain unchanged. See [Rune issue #8847](https://github.com/anomalyco/rune/issues/8847) for the tradeoffs.

Full LTO merges objects. The `link` mode therefore counts spans whose demangled symbols mention `rune::runtime::` across **all** objects. These estimates include type references, generics, cleanup and padding, and differ in scope from the archive figures above. In the full-LTO list, spans associated with `Measurement` expansion and splicing went from 103,776 bytes to zero. The executable's total reduction also includes changes in related code, data, layout and inlining. The unpatched full-LTO label still had 7.74 MiB of runtime-associated spans. The largest identifiable groups were commit (1.96 MiB), paint (1.49 MiB) and input (1.31 MiB). Its two largest growth-stack methods together accounted for about 130 KiB. Measuring their actual removal would require another controlled build.

The compact list with the patch still had 7.02 MiB of runtime-associated spans, including 1.70 MiB for commits, 1.49 MiB for paint and 1.31 MiB for input. About 1.07 MiB of the 7.02 MiB came from MSVC cleanup handlers spread across those groups. The profile keeps panic recovery. The patched compact label had 5.86 MiB of runtime-associated spans, including 404 KiB for selection and 89 KiB for virtual lists despite never requesting either. Those paths deserve a closer look.

The [late-creation test](https://github.com/jtwebman/rune/blob/75cc20faf719552dcf112f954753ec5d0dbb81a4/crates/rune/tests/public_api/retained_late.rs) also ran as a standalone binary under ThinLTO and full LTO. It created a region after frame one, updated it twice without rerunning the root view, checked the sibling, then removed the region. Both binaries retained the expected symbols. Initial client pixels matched within each app and all seven list variants passed Windows UI Automation for search, toggle, count and filtering.

We also timed the uninstrumented reading list after compilation. Each executable had one priming run and eight warm launches in rotating order. We polled for the first books in the client area and sampled private committed bytes three seconds after detection.

| Build | Median visible | Range | Median private |
| --- | ---: | ---: | ---: |
| Release | 101.23 ms | 84.62-113.10 ms | 17.90 MiB |
| Full LTO | 85.62 ms | 83.56-102.67 ms | 17.87 MiB |
| Compact | 98.16 ms | 84.81-111.36 ms | 17.89 MiB |
| Compact with patch | 93.64 ms | 85.80-103.44 ms | 17.93 MiB |

The compact patch reached the visible list sooner in four of eight pairs. The median paired difference was 0.40 ms slower. Private memory was lower in three of eight pairs. These measurements support the file-size saving. They do not establish a launch or memory improvement.

The public API suite had one identical failure on both revisions. In `virtual_rows_overscan` the memo key `pane` replaced the child key `viewport` expected by the test helper. In temporary test copies, changing just the wrapper key to `viewport` gave 81/81 passes upstream and 82/82 on the patch. The published patch leaves that fixture unchanged.

### Why one Windows label is large

See [one label on Windows, Linux and Android](labels.md) for the newer flat-core runtime, Linux Docker launch tests, Android ARM64 APK sizes and the combined Windows compact experiments.

We compiled [the same label](minimal_window.rs) with different Cargo features on Windows x64. All variants keep accessibility and the CPU painter. The starting point is a binary in the generated reading-list project with its Cargo features enabled. The label itself does not call the book UI. The lean controls are standalone Cargo projects, so building the unused reading-list library cannot pull features back in. [Full measurements](results/windows-linked-crates.json) and [reproduction steps](build.md#trace-which-crates-ship-in-a-windows-label) use Rust 1.99.1 MSVC and [Rune dev 524e234c4](https://github.com/anomalyco/rune/commit/524e234c44cdb0ee55c311e1fdaac713270fbd7f).

| Single-label executable | Windows release |
| --- | ---: |
| Reading-list features | 32.27 MiB |
| Standalone, embedded Inter and full text, no editor or paint reuse features | 29.91 MiB |
| Same standalone app with DirectWrite system text | 21.65 MiB |
| Same DirectWrite app with Windows compact settings | 13.33 MiB |
| Reading-list features, abort on panic | 24.07 MiB |

**The text stack.** The first binary's 26.53 MiB code section included about 12.98 MiB in `rune` objects, 4.18 MiB in `rune-text`, 1.86 MiB in `rune-render` plus `rune-gpu` and 1.11 MiB in four external font libraries combined. The biggest external archives were `skrifa` (587 KiB) and `harfrust` (415 KiB). They process glyph outlines and shape text. Some font routines are instantiated in Rune's own objects. Counting symbols that mention any of the four libraries across all objects gives about 1.85 MiB. These estimates overlap.

Switching from `embedded-fonts` to `text-system` on the standalone app saved **8.27 MiB**. The change removes bundled font data, most of the Rune text implementation, external font libraries and related code and metadata. It changes typography. The test checks a visible English label only. Validate complex scripts, text selection, fallback fonts and rich content separately. The [editor dependency](https://github.com/anomalyco/rune/blob/524e234c44cdb0ee55c311e1fdaac713270fbd7f/crates/rune-edit/Cargo.toml#L16) requests `rune-text/text-full`, so the reading list cannot realize the same saving by swapping font flags.

**Panic handling.** The original label had about 4.34 MiB of MSVC cleanup handler spans in its code and 3.63 MiB of `.pdata` and `.xdata`, including Windows unwind records. The code overlaps the crate estimates above. The metadata also serves normal Windows stack walking. Changing only the release panic strategy to `abort` saved **8.21 MiB** across the executable. It ends the process on a Rust panic, including in a recoverable worker or view. These savings overlap the text changes. We kept unwinding enabled outside the abort trials.

**Windows GPU fallback.** Rune's Windows CPU windows can still request a GPU when needed. [This experimental diff](https://github.com/jtwebman/rune/compare/524e234c44cdb0ee55c311e1fdaac713270fbd7f...a1bfdc2b32ebcc60585eb62e85101b4c6ac777f8) measures two stages with the same app features as the starting binary. First we guarded GPU window creation, drawing and handover. Then we also guarded device reattachment and GPU drag frames.

| Renderer paths | Label | 10,000-book list |
| --- | ---: | ---: |
| CPU with GPU fallback | 32.27 MiB | 32.48 MiB |
| First probe | 31.40 MiB | 31.61 MiB |
| Second probe | 31.20 MiB | 31.41 MiB |

The second probe saves about 1.08 MiB in each application. The label still links 1.69 MiB of `rune-render` and `rune-gpu` objects. Window creation rejects incompatible configurations. GPU-only content can degrade or fail to render. The experimental feature changes behavior for the entire Cargo build, so it remains a measurement tool on a separate Rune branch.

All 15 binaries passed Windows UI Automation checks. We queried the label name or exercised search, clear, toggle, count and filtering. Client pixels matched within each of the three groups (Inter label, DirectWrite label, reading list) at the initial size, after resizing and after restoring the original size. We also checked that the software probes reject `RUNE_CPU_FIRST=off`. These measurements concern file size only. Birlinn's Rune pin and defaults are unchanged.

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

Supply `--birlinn` and at least one other build. Use `--compact` to include a compact Birlinn executable. Each included app gets one unmeasured launch and two measured launches per position in the rotation. Clear any renderer overrides for this comparison. Runs write JSON under `target/comparison-*.json`. No hosted device service or release workflow is involved.

On macOS and a physical iPhone, pass each `.app` as `NAME=PATH`. The macOS runner opens and force-quits only the bundles it is given. For the iPhone, install the signed apps first, keep the phone unlocked with Auto-Lock off, and don’t touch it while the runner launches and closes them. Use the UDID from `xcrun devicectl list devices`.

```sh
python3 -B benchmarks/apple.py macos --rounds 12 --output benchmarks/results/macos.json birlinn=PATH_TO_BENCHBOOKS_APP swiftui=PATH_TO_READINGLIST_APP
python3 -B benchmarks/apple.py ios --device UDID --rounds 6 --output benchmarks/results/ios.json birlinn=PATH_TO_BENCHBOOKS_APP swiftui=PATH_TO_READINGLIST_APP
```
