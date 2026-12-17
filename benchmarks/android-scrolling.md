# Android scrolling and reading-list checks

The [December 17 follow-up](android-search.md) tests a smaller alternative on the next stock revision.

On December 16, 2026 the 10,000-book list went blank while an Android swipe was in progress.
The toolbar stayed visible. On [stock Rune dev bc839449f](https://github.com/anomalyco/rune/commit/bc839449f56927849409d33b02a6366be169b224),
enabling the Cargo feature `rune/layer-effects` restored the rows. The
[local patch](patches/rune-bc839449f-virtual-drag.patch) keeps them visible with that feature off.
The patch is separate from the stock comparison and is never applied by the runner.

## Pixel 6a results

The phone ran API 37 at 1080 × 2400 and 60 Hz. These were ARM64 release builds of the
[same reading list](stock-dev.md#how-to-reproduce). Each row reports five 850 ms scripted swipes.
The counts cover the last 500 ms of contact, up to about 30 presentations per swipe.

| Rune build | APK | Presentations | p95 interval | Moving covers |
| --- | ---: | --- | ---: | ---: |
| Stock, reduced features | 24.95 MiB | 0, 1, 1, 2, 1 | Insufficient frames | 0/3 |
| Stock, add layer-effects | 28.07 MiB | 30, 30, 30, 24, 30 | 16.81 ms | 3/3 |
| Stock, layer-effects and size settings | 19.06 MiB | 30, 30, 30, 30, 29 | 16.77 ms | 3/3 |
| Local patch, reduced features | 24.81 MiB | 30, 30, 29, 30, 30 | 16.77 ms | 3/3 |

The optimized stock build presented 149 frames across the five contact windows. In the separate
interval run, two of 145 intervals exceeded 25 ms and the longest was 34.88 ms.
The first visible book after five swipes was 34 even in the blank run. A test that only checks the
final position would pass. Frame spacing is from a separate set of five swipes using the
[interval runner](android.py). Small differences in p95 on a single device do not establish a speed
advantage. These results cover Android's scripted input. Finger input and other devices are untested.
See the [measurements](results/android-scrolling-bc839449f.json) for timestamps and APK hashes.

## What happened

On a diagnostic build, touch events advanced the list offset and the logical row coordinates.
The frame's paint instances dropped from 275 to 52 as the drag began. Three samples of the list
body in a separate 2.5-second stock swipe were uniformly blank. The same drop to 52 instances
occurred in the Windows runtime test without an Android surface.

Rune can move a scrolling virtual list into a retained layer. With `layer-effects` off, the
presentation bridge is a stub. Capturing the rows removes them from the base frame, and the
stub never puts them back. The local change skips retained capture in this configuration.
The regression test follows a painted red row on every frame, including the frames before release.
It fails against the original reduced-feature library and passes with the patch.

## Reproduce

Use Rust 1.99.1, Birlinn `9c18134`, the generated `reading-list` app and `sample-library`.
Disable Rune defaults and enable `accessibility`, `embedded-fonts`, `partial-damage`,
`retained-paint`, `text-edit` and `virtual-list`. For the stock workaround add only
`layer-effects` to that list. Keep all paths pinned to the same Rune revision.
Build with `birlinn build android --release --abi arm64-v8a --features sample-library`.

For the optimized stock row, use a disposable Android copy with `crate-type = ["cdylib"]`
under `[lib]`. Set `opt-level = "s"`, `codegen-units = 1` and `lto = "fat"` under
`[profile.release]` and retain panic recovery. Keep the desktop library settings unchanged.

For the local experiment apply the patch in a separate checkout of the pinned Rune revision.
The reduced-feature test command includes `json` for Rune's test dependencies. The APK does
not require that extra feature.

```sh
cargo test-quick -p rune --test virtual_drag_tests --no-default-features --features accessibility,embedded-fonts,partial-damage,retained-paint,text-edit,virtual-list,cpu-boot,json
cargo test-quick -p rune --test virtual_drag_tests
cargo test-quick -p rune --lib runtime::paint::retained::auto_pose_tests
```

The new touch test passed in both configurations. On Windows, ten of the eleven existing
auto-pose tests passed. The wheel test `drawn_rects_and_viewport_scroll_sync_match_half_pixel_floor_rounding`
expected a captured offset of 20.0 and observed 20.5. A smaller reproduction using the public
wheel API gave the same 20.5 on the unmodified revision and with the patch. That discrepancy
remains open.

For the [installed comparison apps](build.md), run the following phases separately. The visual
check uses Pillow. Add `--tauri` to include an installed Tauri build. The measurements above ran
the individual Birlinn probes on temporary app IDs, one installation at a time.

```sh
python benchmarks/android.py --device SERIAL --phase drag
python benchmarks/android.py --device SERIAL --phase visual
python benchmarks/android.py --device SERIAL --phase scroll
```

The [visual check](android_visual.py) samples the left half of the list body during a separate
five-second swipe. It recognizes the four shared cover colors and compares 128 horizontal scan
lines. A sample needs at least two cover colors and changes on at least 12 lines. A capture
that finishes after contact invalidates the run. Screenshots stay in memory. This heuristic is
specific to the portrait reading list and its palette. It does not measure input latency.

## Common app workflows

The first [Birlinn Android workflow](android_workflow.py) reuses the existing screen. Run
`python benchmarks/android_workflow.py --device SERIAL` on the benchmark installation.
It toggles book 1, checks that the read count falls from 2,500 to 2,499, chooses Finished
and verifies books 5, 9 and 13. Entering `June` must then show 5, 13 and 21. Changes are
in memory and a cold launch resets them. Both stock builds with `layer-effects` passed this check
on the Pixel. Accessibility polling is excluded from timing.

Keep the original list unchanged for size and startup comparisons. Add each larger workload
as a separate scenario with the same inputs and an observable result across frameworks.

| Next workload | Check | Measure |
| --- | --- | --- |
| Search and filter | Same result IDs after each query and clear | Keystroke to correct pixels, p50 and p95 |
| Detail and back | Restore query, selected book and scroll position | Time to detail and time to restored list |
| Edit form | Focus, keyboard, validation, save and cancel | Time to usable input and save feedback |
| Local thumbnails | Same files, crop and cache policy | Cold and warm scroll stalls, peak memory |
| Resize or rotate | Retain state across narrow and wide layouts | Time to stable layout and missed frames |
