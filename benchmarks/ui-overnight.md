# Reading-list UI tests and compact builds

On December 17, 2026, we verified 896 combinations of platform and seed across four
stock Rune revisions. The compact Linux binary was 43.3% smaller and used 5.38 MiB
less proportional memory at idle. Its median time to visible content was 1.95 ms
longer in the 1 ms polling run. The [measurements](results/ui-overnight.json) include
action counts, file sizes, hashes, launch order and individual Linux samples.

## UI checks

[UI tests](../testing/README.md) ran on a dedicated Android x86_64 emulator and Linux
X11 under Xvfb. The same seed may choose different actions on each platform because
the controls and input methods differ. The counts exclude Windows checks and injected
failures. These tests check app state through accessibility. They do not measure frame timing.

| Platform | Verified journeys | Actions | Swipes | Scroll journeys | JSON saving |
| --- | ---: | ---: | ---: | ---: | ---: |
| android | 450 | 5,400 | 1,533 | 92 | 43.9% |
| linux | 446 | 5,346 | 1,681 | 92 | 42.8% |
| Total | 896 | 10,746 | 3,214 | 184 | 43.4% |

One result per platform and seed. The last column compares full revision-tagged JSON with the smaller of the full screen or its edits for each action. Every reconstructed screen was checked against the original. This is a byte count. It excludes optional action suggestions and the initial screen.

| Stock Rune and profile | Android emulator | Linux X11 |
| --- | ---: | ---: |
| 3fec80ccf release | 144 | 64 |
| 41fc16083 release | 0 | 79 |
| f9df866a8 release | 67 | 67 |
| f9df866a8 compact | 132 | 130 |
| fa48f6bf9 release | 65 | 65 |
| fa48f6bf9 compact | 42 | 41 |

## Retests

Six initial runs failed. Three encountered Android transport errors, two encountered
stale Linux accessibility bounds and one expected a short filtered list to scroll.
A stronger check of which book disappeared flagged another 34 actions across 29 Linux
runs. A click during row removal could select the next book while the accessibility
tree still reported the previous layout.

The Linux driver now waits for stable bounds and the tests check which item changed.
The scrolling test accounts for short filtered lists. All 35 affected combinations
passed when rerun on the original builds. The counts above include each replacement once.

## File size

We used [stock Rune fa48f6bf9](https://github.com/anomalyco/rune/commit/fa48f6bf94b299625b0103e145d3c1835aecb2ce),
Rust 1.99.1 and a 10,000-book sample. Both profiles used the same reduced feature set.
Rune defaults were disabled. Shared features included accessibility, embedded fonts,
partial damage, retained paint, text editing and virtual lists, plus retained layers
in rune-present. Desktop builds used CPU startup and the Linux runs used X11.
The desktop figures count the executable. Android counts the x86_64 emulator APK.

| Target | Release, MiB | Compact, MiB | Smaller |
| --- | ---: | ---: | ---: |
| android | 30.02 | 22.60 | 24.7% |
| linux | 42.16 | 23.92 | 43.3% |
| windows | 32.04 | 22.03 | 31.2% |

Compact uses size optimization, one codegen unit, fat LTO on Windows and thin LTO on Android and Linux. It strips Linux symbols. The Windows PDB is excluded. Android sizes do not predict an ARM phone download. No frame timing or launch speed is inferred from file size.
The Linux release executable after stripping alone is 33.39 MiB.

## Linux startup and memory

The 10,000-book app ran under Xvfb on Docker Desktop. Each series used a 680 by 760 display and balanced launch order. One warm-up per binary was excluded. Each row summarizes 12 subsequent launches. Startup runs from process creation to the first observation of the filter and book cover colors. Memory is proportional set size three seconds later. Android emulator and other test activity continued in the background. Treat small timing differences cautiously.

### 1 ms polling interval

| Build | MiB | Visible median, ms | Middle 50%, ms | PSS median, MiB |
| --- | ---: | ---: | ---: | ---: |
| f9df866a8 release | 41.95 | 31.65 | 30.41 to 32.81 | 35.64 |
| fa48f6bf9 release | 42.16 | 30.97 | 29.88 to 31.59 | 35.49 |
| fa48f6bf9 thin LTO with opt-level 2 | 28.62 | 29.20 | 28.88 to 31.11 | 33.02 |
| fa48f6bf9 compact | 23.92 | 32.92 | 31.79 to 34.47 | 30.11 |

### 5 ms polling interval

| Build | MiB | Visible median, ms | Middle 50%, ms | PSS median, MiB |
| --- | ---: | ---: | ---: | ---: |
| f9df866a8 release | 41.95 | 31.96 | 31.73 to 32.72 | 35.71 |
| fa48f6bf9 release | 42.16 | 32.14 | 31.71 to 33.54 | 35.57 |
| fa48f6bf9 release with symbols stripped | 33.39 | 32.22 | 31.72 to 33.63 | 35.45 |
| fa48f6bf9 compact | 23.92 | 37.18 | 31.88 to 37.43 | 30.19 |

The opt-level 2 experiment uses thin LTO, one codegen unit and symbol stripping. The development CLI defaults are unchanged. The build inputs were locked and the tests used CPU rendering.

Windows passed ten scrolling steps with seed 24 in release, compact. Release and compact traces matched after each action.

Linux passed ten scrolling steps with seed 24 in release, compact, opt2. Release and compact traces matched after each action.
