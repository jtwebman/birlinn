# Pixel 6a search and scrolling

On December 17, 2026 we tested the 10,000-book list on a Pixel 6a at 60 Hz, 1080 × 2400,
Android API 37. The two Birlinn builds use unmodified
[Rune dev 3fec80ccf](https://github.com/anomalyco/rune/commit/3fec80ccf24f987dab48a7daf9dae767d163c5b1)
and Birlinn `9c18134`. The [raw results](results/android-search-3fec80ccf.json) include APK hashes,
per-key samples, presentation timestamps and the order of measurement.

## Time to accessible search results

| Android release | Type q median | Type q p95 | Clear median | Clear p95 |
| --- | ---: | ---: | ---: | ---: |
| Birlinn, retained layers | 46.5 ms | 64.9 ms | 47.4 ms | 60.7 ms |
| Birlinn, layer effects | 46.1 ms | 53.4 ms | 45.9 ms | 57.9 ms |
| Jetpack Compose | 59.9 ms | 73.3 ms | 59.2 ms | 72.3 ms |
| Flutter | 51.6 ms | 74.0 ms | 55.5 ms | 78.6 ms |
| React Native | 143.6 ms | 152.0 ms | 129.2 ms | 152.6 ms |
| Tauri | 64.4 ms | 82.4 ms | 62.7 ms | 76.4 ms |

The [Android instrumentation](accessibility_android/SearchProbe.java) taps the search field,
waits for focus and sends the Q key. The first two accessible books must become 3 and 11
(`A Quiet Island`). Backspace must restore books 1 and 2. The harness checks the outgoing
state before each key. After one warmup pair, it alternates the two keys for 20 pairs per build.
The p95 is the 19th fastest of 20 samples. Each build ran in a single block.

Timing starts before key injection and ends when the correct pair is observable in Android's
accessibility tree. It includes input dispatch, the app's response and the probe's own work
clearing the cache and traversing accessible controls. The probe pauses 4 ms between unsuccessful
polls. Frameworks expose different trees. These numbers describe this user interaction on one device.
Physical display latency, soft keyboard suggestions and the time spent filtering alone remain unknown.
The [property runner](../testing/) uses a different, untimed path for longer journeys.

## Size and scrolling

| Birlinn configuration | ARM64 APK | Native library | First five drag counts | Frame interval p95 |
| --- | ---: | ---: | --- | ---: |
| Retained layers | 17.28 MiB | 15,543,928 bytes | 30, 30, 0, 30, 30 | 16.83 ms |
| Layer effects | 19.32 MiB | 17,688,952 bytes | 30, 30, 30, 29, 26 | 16.83 ms |

Enabling only retained composition saved 2,145,020 APK bytes (10.6%) on this revision.
Both builds reached book 34 after five swipes. One interval exceeded 25 ms in each separate
interval run, out of 144 and 145 intervals respectively. The smaller build showed moving
covers in all three samples of a separate [visual check](android_visual.py).

Each contact count covers the final 500 ms of an 850 ms scripted swipe. The third reduced-build
swipe had no recorded presentation until 192 ms after release. We preserved that measurement.
The [drag probe](android.py) now takes an immediate reading in the same device command as the
swipe and combines it with three later reads, deduplicating timestamps.
The reduced build recorded `30, 30, 29, 29, 29` frames on repeat. The later reads alone
also captured those counts in the repeat, so the cause of the original zero remains unresolved.
These were scripted Android swipes. We did not test physical finger input.

## Testing through the UI

We tested the [property runner](../testing/) on the retained-layers build. Seed 2 tapped
search, typed June, pressed Backspace and Back, then selected To read, Finished, To read and
All. The query matched no unread books. Replaying the trace from a fresh launch produced
identical accessible controls and values after each of the eight actions. Seed 17 swiped up,
toggled book 8 and changed filters three times. The read count rose from 2,500 to 2,501.
We also called `observe`, chose Finished from the returned JSON and sent it to `act`.
The next observation showed Finished checked. None of these journeys used screenshots.

## Reproduction

Follow the [fixture instructions](stock-dev.md#how-to-reproduce) with Rust 1.99.1 and the revision
above. Use the same Android-only copy, `sample-library`, `crate-type = ["cdylib"]`, release
`opt-level = "s"`, `lto = "fat"` and `codegen-units = 1` in both builds. Disable Rune
defaults and keep `accessibility`, `embedded-fonts`, `partial-damage`, `retained-paint`,
`text-edit` and `virtual-list` enabled. For the larger build add `layer-effects` to Rune.
For the smaller build keep that feature off and add the following dependency, using the same
checkout for every Rune crate.

```toml
[target.'cfg(target_os = "android")'.dependencies]
rune-present = { path = "../rune-dev/crates/rune-present", default-features = false, features = ["retained-layers"] }
```

This direct dependency enables composition without the effect shader bundles. It depends on
Rune's internal crate layout, so recheck the feature graph on updates. The shipped project
template is unchanged.

Install the [comparison apps](build.md) and use a test device with API 34 or newer and an unused
`dev.birlinn.benchprobe` package. Set `JAVA_HOME` and `ANDROID_HOME` as in the
[accessibility instructions](build.md#check-accessibility-actions). Build and install the separate
test helper, then run the comparison from the repository root. Omit `--tauri` if that app is absent.

```sh
python benchmarks/accessibility_android/build.py
adb -s SERIAL install target/reader-probe.apk
python benchmarks/android_search.py --device SERIAL --tauri
adb -s SERIAL uninstall dev.birlinn.benchprobe
```

The runner writes `target/comparison-search.json`. For these measurements we called the same
`search` function on each test installation separately, using temporary IDs for the two Birlinn
builds. The probe is a separate APK and contributes no bytes to the measured apps.
