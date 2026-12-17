# One label on Windows, Linux and Android

We measured the file that ships and checked that it displays **Reading list**.
[Raw samples, hashes and link-map estimates](results/label-platforms.json) use Rust 1.99.1.
These are standalone experiments. Birlinn's generated apps keep their existing features
and panic recovery.

## How much of the desktop runtime does a label need?

Both [GPU builds](gpu_label.rs) use the same view, system text, size optimization,
one code generation unit, full LTO and panic unwinding. We switched one Rune feature
on [dev 3e9501e8a](https://github.com/anomalyco/rune/commit/3e9501e8a2153635e32535eeb63f75ba7a620b14).

| Executable | Full runtime | Flat core | Reduction |
| --- | ---: | ---: | ---: |
| Windows x64, DirectX 12 | 11.83 MiB | 1.31 MiB | 89.0% |
| Linux x64, Vulkan | 11.39 MiB | 1.77 MiB | 84.4% |

On Linux, the label appeared in a median **106.1 ms** with the full runtime and
**65.2 ms** with flat core. Flat core was faster in all six pairs. Docker used Mesa's
software Vulkan driver and Xvfb. These timings include process startup, display polling
and software rendering. They cannot predict native GPU startup.

In the Windows full build, about 4.90 MiB of function spans referenced
`rune::runtime`, 0.93 MiB referenced `rune::window` and 0.43 MiB referenced
`rune_core`. The flat build had no named spans for the first two, handover or
reattachment. It still used `rune_window` and DirectX. Its flat runtime accounted for
about 198 KiB of named spans. We used [the MSVC map reader](sizes.py), counting each
demangled function span under every matching substring. Inlining, aliases and padding
limit attribution. These numbers overlap.

**Trade-offs.** Neither GPU build requests accessibility. At this revision,
[accessibility enables the full runtime](https://github.com/anomalyco/rune/blob/3e9501e8a2153635e32535eeb63f75ba7a620b14/crates/rune/Cargo.toml).
The [flat runner](https://github.com/anomalyco/rune/blob/3e9501e8a2153635e32535eeb63f75ba7a620b14/crates/rune/src/flat_core/mod.rs)
skips setup and polling hooks and has no working Android or iOS window path.
A separate Windows flat build reached **0.89 MiB** with panic abort, which exits the
process on a Rust panic. All three Windows builds showed text at 680 × 760, 960 × 820
and the restored size. The flat builds matched each other. Full and flat rendering
differed at the pixel level on both desktops.

## Keep the full runtime and accessibility

The [CPU fixture](minimal_window.rs) on Linux used the
[earlier experiment revision](https://github.com/jtwebman/rune/commit/a1bfdc2b32ebcc60585eb62e85101b4c6ac777f8).
It retained X11, Wayland window decorations, accessibility and unwinding.
The Windows-only experimental switch was off.

| Linux CPU label | File | Median time to visible text |
| --- | ---: | ---: |
| Embedded fonts, ThinLTO | 22.41 MiB | 99.0 ms |
| System text, ThinLTO | 16.14 MiB | 86.7 ms |
| System text, full LTO | 12.94 MiB | 74.8 ms |

The two system-text builds matched at every measured size. System text uses
Fontconfig and FreeType on Linux. It changes typography and has limited script and
fallback support. This check covers one English label. Compare within each table.

For the previous [Windows CPU experiment](README.md#why-one-windows-label-is-large),
we also combined the compact profile with the second software probe on that revision.
The 10,000-book app kept editing, embedded fonts, accessibility and both paint features.

| Windows compact | GPU fallback | CPU probe |
| --- | ---: | ---: |
| Reading list, unwind | 22.63 MiB | 21.80 MiB |
| Reading list, abort | 17.04 MiB | 16.43 MiB |
| DirectWrite label, abort | 9.50 MiB | 9.23 MiB |

All six passed Windows UI Automation and matched their respective reference frames
at all three sizes. These checks exercise normal operations. They offer no guarantee
that a panic cannot occur. The probe restricts GPU fallback across the build.

## Android

We kept the full runtime, embedded fonts, accessibility and unwinding on
`3e9501e8a`. With the same development signing and single ARM64 ABI, changing ThinLTO
to full LTO reduced the release APK from **16.82 to 14.45 MiB** (14.1%). The native
library fell from 14.36 to 12.00 MiB. The DEX file in each APK measured 2,538,924 bytes.

We tested both ARM64 packages under translation and a native x86-64 ThinLTO control
on an Android 16 emulator at 720 × 1600. All three exposed the same label bounds and
matched in an RGB crop below the status bar. The first fixture placed the label behind
the clock. It now respects the top and left safe-area insets. These are functional
checks. We have no physical-device timing or Apple-platform measurements for this run.

### Android after the next Rune update

Rebuilding the ARM64 full-LTO fixture on
[dev e1dacf0a2](https://github.com/anomalyco/rune/commit/e1dacf0a268d9b3e573eb7aa6a0f219ed8dd3a9c)
removed eight packages from its Cargo lockfile, including `harfrust` and `skrifa`.
The APK shrank by **1,280 bytes**, from 15,154,190 to 15,152,910 bytes.
This comparison spans 11 upstream commits. It cannot isolate the effect of any one
dependency. The accessible label bounds and rendered crop matched the previous build.

## Repeat the tests

Use a fresh output directory per project and a fixed Rune checkout while comparing builds.
The [fixture generator](label_project.py) uses local paths. Run these examples from Birlinn.
Set `RUNE` to the checkout of `3e9501e8a` and `CPU_RUNE` to the earlier experiment above.
Use Python 3.10 or later. The fast checks need no display or Rust toolchain.

```sh
python3 -B -m unittest discover -s benchmarks -p 'test_*.py'
python3 -B benchmarks/label_project.py gpu target/gpu-label --rune "$RUNE"
python3 -B benchmarks/label_project.py cpu target/cpu-label --rune "$CPU_RUNE"
mkdir -p target/label-runs
for runtime in full-runtime flat-core; do
    cargo +1.99.1 build --manifest-path target/gpu-label/Cargo.toml --release --features "rune/$runtime"
    cp target/gpu-label/target/release/labelprobe "target/label-runs/$runtime"
done
for variant in thin-embedded-fonts thin-text-system fat-text-system; do
    CARGO_PROFILE_RELEASE_LTO="${variant%%-*}" cargo +1.99.1 build --release \
        --manifest-path target/cpu-label/Cargo.toml --features "rune/${variant#*-}"
    cp target/cpu-label/target/release/labelprobe "target/label-runs/$variant"
done
```

The Docker test runs the Linux executables in a private X display. Use `--init` so
Xvfb can signal readiness. Each build gets one warmup. Six timed rounds alternate
the pair or rotate the three builds in both directions. The runner polls for a
label-sized patch of pixels, verifies client geometry and checks that the label pixels
survive resize and restore. The first frame of each build is its own reference.
The check does not read the text. Inspect the first frame when changing the fixture.

```sh
cp benchmarks/label_linux.py target/label-runs/
docker build -t birlinn-label:local - < benchmarks/label.Dockerfile
docker run --rm --init --network none -v "$PWD/target/label-runs:/probe:ro" \
    birlinn-label:local full-runtime flat-core
docker run --rm --init --network none -v "$PWD/target/label-runs:/probe:ro" \
    birlinn-label:local thin-embedded-fonts thin-text-system fat-text-system
```

On Windows, generate the GPU fixture with Python and run the following in its
directory for each runtime. Keep each executable beside its own map. To measure
panic abort separately, set `CARGO_PROFILE_RELEASE_PANIC=abort` in a disposable shell.
After building both, use the [map check](label_windows.py) to catch unexpected
runtime feature unification. From the repository root run
`python -B benchmarks/label_windows.py target/gpu-label --rustfilt PATH_TO_RUSTFILT`.
For the earlier CPU combinations, follow the
[Windows probe instructions](build.md#trace-which-crates-ship-in-a-windows-label)
with compact settings and the second probe revision on both sides.

```powershell
foreach ($runtime in 'full-runtime','flat-core') {
    cargo +1.99.1 rustc --release --features "rune/$runtime" -- -C "link-arg=/MAP:$runtime.map"
    if ($LASTEXITCODE) { throw "Build failed for $runtime" }
    Copy-Item -LiteralPath target/release/labelprobe.exe -Destination "$runtime.exe"
}
```

For Android use the [SDK setup](../cli/README.md) and a disposable Android 16
emulator. Select an emulator that supports the ABI under test. The APK uses the development ID `dev.birlinn.labelprobe1612.dev`.
Keep the printed APK for each build before rebuilding. Run the check after each
installation. The check starts only that package and reads the accessible label
and visible status-bar bounds. Set `ANDROID_HOME` or put `adb` on PATH.

```sh
cargo +1.99.1 build --locked --manifest-path cli/Cargo.toml
python3 -B benchmarks/label_project.py android target/android-label --rune "$RUNE"
cd target/android-label
cargo +1.99.1 generate-lockfile
RUSTUP_TOOLCHAIN=1.99.1 CARGO_PROFILE_RELEASE_LTO=thin ../../cli/target/debug/birlinn build android --release --abi arm64-v8a
# Repeat with CARGO_PROFILE_RELEASE_LTO=fat. Use x86_64 for a native x86 emulator.
adb -s SERIAL install -r PATH_TO_APK
python3 -B ../../benchmarks/label_android.py --device SERIAL
```
