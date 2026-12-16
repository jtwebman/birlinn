# Birlinn design and implementation plan

Birlinn lets teams share application logic in Rust and call services through
typed interfaces. [Rune UI](https://github.com/jtwebman/rune) powers the
generated apps. The [core also works independently](docs/ui.md) for teams
that maintain their own UI and bindings. A developer should be able to integrate a new
platform API without waiting for a Birlinn release.

**v0.1 alpha.** The [desktop CLI](cli/) checks the toolchain, creates an app,
runs its tests and uses Rune to inspect a view or render a snapshot.
[Releases](https://github.com/jtwebman/birlinn/releases) are [started manually](releases/README.md).

**Development on main.** The [project CLI](cli/) now generates one Rust
project with desktop, browser, Android and iOS entry points. Lab uses the
same target commands and [optional providers](native/). Device support and
signing requirements vary by target. Release publishing remains manual.

The core implements typed services, a versioned plugin registry, an optional
worker, pagination and virtual grids. [Birlinn Lab](lab/) and the
[starter project](site/starter/) exercise the public API. The roadmap below
also includes proposed features. See [platform support](https://birlinn.dev/docs/platforms/)
for the tests completed on each target.
The first release focuses on applications running on existing operating systems.
A standalone OS is outside the current scope.

## Architecture

The application owns the business rules. The platform supplies implementations
of the services those rules need. A small startup module selects the providers
and connects them to the application.

| Layer | Owns | Dependency boundary |
| --- | --- | --- |
| Domain | Models, invariants, validation | Ordinary Rust, independent of Rune and platform SDKs |
| Application | Use cases, state transitions, actions, orchestration | Domain types and service contracts |
| Presentation | Rune views or an app-owned UI, navigation, focus, accessibility | View state and actions exposed by the application |
| Contracts | Service traits, typed events, errors, capability status | Small crates that providers and consumers can share |
| Platform adapters | OS calls, permission requests, native resources | Contracts and target-specific SDKs |
| App startup | Provider selection, configuration, lifecycle | Assembles only the parts selected for the target |

Use crate boundaries to enforce these dependencies. Pass narrow, typed
interfaces to each use case. Keep platform selection at startup and native
interop inside the adapter. An app can still opt into a platform-specific
screen or service when its experience genuinely differs.

### A reading library as the first test

1. A reader adds a book by hand or chooses a search result.
2. The application validates the draft and asks a local provider to save it.
   An unavailable catalog leaves manual entry usable.
3. The reader opens a book, changes the current page, and saves. A failed
   write preserves the draft. Reopening restores the last confirmed page.
4. On a phone, a tap opens the editor. On a wider screen the list and
   editor can sit side by side. The application owns this navigation.

### Virtual lists

In the templates, Rune owns row layout, recycling, scrolling, and overscan. The application
chooses stable row IDs and the content of each row. Birlinn's `Pager` accepts
the range reported by Rune's `on_visible_rows` callback and coordinates the
next read. Return a cursor with each page until the provider reaches the end.

Only apply a response that the pager accepts. Reset it when the query changes,
keep loaded rows visible on a failed page request, and retry explicitly. Row
virtualization bounds the mounted UI. Applications that need to bound retained
data must also define how to evict and reload older pages.

## Localization

Keep locale selection, layout direction and formatting in the presentation layer.
The [Rune adapter](rune/README.md#localization) follows the platform language list
and supports a per-window override. Store stable service IDs, calendar dates,
counts and currency amounts with their ISO codes. Translate validation errors
when rendering so an open form can switch languages without losing a draft.

Test switching between left-to-right and right-to-left languages at runtime.
Check keyboard focus, navigation, progress indicators, safe areas, mixed-script
text, menu labels and virtualized rows. Keep logos and physical artwork in
their original orientation. Exercise longer labels at narrow widths and recheck
plural forms, regional number grouping and currency precision in each backend.

## Build selection and runtime capabilities

**At build time**, use [Cargo target dependencies](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#platform-specific-dependencies),
optional dependencies, and Rust conditional compilation. Keep native providers
opt-in. Generate a registration list for the selected target. A missing required
provider should fail the build with an actionable error. An optional provider
may be absent.

**At runtime**, distinguish an omitted provider from missing hardware, a service
that is still starting, and a permission that can be requested or has been
denied. Report changes while the app is running. Every operation still returns
a result because availability can change after the check.

| Scenario | Expected behavior |
| --- | --- |
| TV build omits capture | No capture action, camera plugin, camera SDK bindings, or camera permission contributed by Birlinn |
| Phone user declines camera access | Keep the draft and offer an available import action |
| Windows laptop has a touchscreen | Accept touch and pointer input, including switching between them |
| An achievement provider is absent | Keep gameplay functional when achievements are optional |
| An on-device model is downloading | Report a temporary state and keep manual editing available |

Inspect the resolved dependency graph, native link inputs, and packaged
permissions in CI. Show which dependency introduced an unexpected feature.
Measure binary size with and without each optional plugin.

## Extension API

Official plugins, community packages, and private app modules use the
[same public registration API](docs/plugins.md) for services. The first
examples are the Rune tray and [Birlinn Lab](lab/). The Lab includes a
separate storage package, an app-local replacement and nine optional
native integrations. Use it to reproduce framework issues independently of any product.

- Let a plugin define a capability using its own Rust type and a namespaced
  identifier. Adding one must never require editing a central enum.
- Allow typed service providers, events, UI components, routes, input handlers,
  and lifecycle subscriptions. Let applications define their own extension points.
- Declare required and optional dependencies. Reject cycles and ambiguous
  providers at startup or earlier. Let the app explicitly choose a provider.
- Start services in dependency order. Cancel outstanding work and release
  subscriptions and native handles when the owning scope ends.
- Support native source files, target dependencies, and explicit platform
  configuration. Report permission and entitlement changes before packaging.

For example, an independent developer could wrap Apple's
[on-device language model](https://developer.apple.com/documentation/foundationmodels/systemlanguagemodel)
in Swift and expose a Rust text-generation contract. A private app could
implement the same contract with a different local model. Any fallback that
sends user data off the device requires an explicit application decision.

## Versioning and package ownership

Version the plugin API, individual service contracts, implementations, and
serialized formats independently. Use semantic versioning for public Rust
interfaces. A new required trait method is a breaking change. Prefer separate
optional contracts when adding capabilities such as zoom or video recording.

Compile native plugins from source with the application. For independently
delivered modules, define a versioned message format and an explicit list of
host operations. Validate the required contracts before loading a module.
Include adapters for older contracts only when the app needs them.

The proposed public package catalog will accept permissively licensed packages
with modifiable source. Start with MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause,
and ISC. Check transitive licenses and preserve required notices. Report native
SDK and asset terms separately. Applications and private plugins can remain
private. Birlinn itself uses the [MIT license](LICENSE).

Support app-owned fixes to abandoned packages. Record the upstream revision,
local changes, license, and tests. Use a direct path dependency for an isolated
provider or a [Cargo override](https://doc.rust-lang.org/cargo/reference/overriding-dependencies.html)
when the whole workspace should share the fix. Verify the resolved source and
make returning to the upstream package straightforward.

## Updates

Keep the updater and WebAssembly interpreter optional. Separate local
development reload from updates distributed to users.

| Change | Proposed delivery |
| --- | --- |
| Copy, theme tokens, layout parameters | Validated data within a schema shipped in the app |
| Selected Rust behavior | Sandboxed WebAssembly only on distribution channels that permit it |
| Native providers, permissions, host APIs | A new application build through the relevant distribution channel |

Keep rendering, scrolling, and animations native. Test a small event handler
before considering larger modules. Limit memory, execution time, and access to
host services. Sign bundles, verify compatibility, stage activation, and retain
a known-good offline version. Reject unsigned or incompatible changes and
test recovery after interrupted updates.

Treat [Google Play policy](https://support.google.com/googleplay/android-developer/answer/16559646)
and [Apple's review guidelines](https://developer.apple.com/app-store/review/guidelines/)
as separate release constraints. Disable remote executable updates by default.
The WebAssembly format alone does not establish store approval.

## Roadmap

Each milestone ends with a demonstration that another developer can reproduce.

| Milestone | Work | Acceptance criteria |
| --- | --- | --- |
| 1. Reading library | Pin Rune, create the Rust workspace, implement one workflow on Windows and Android | Both builds add a book and reopen its progress using shared domain code. Test pagination across multiple viewports. Headless tests cover cancellation, failure, and success. |
| 2. Plugin contracts | Exercise storage and optional capture providers. Exercise optional native dependencies. | An external plugin and a private test provider work through the same API. An incompatible provider fails clearly. A camera-free build passes the artifact checks. |
| 3. Mobile and desktop coverage | Validate iPhone, iPad, macOS, and Linux. Test text input on iOS starting in milestone 1. | Record device results for text editing, accessibility, lifecycle, resizing, packaging, and supported input methods on each target. |
| 4. Developer tools | Add project creation, target selection, dependency reports, and repeatable UI tests. | A clean checkout can reproduce a scripted workflow, inspect its UI tree, and compare screenshots without interactive setup. |
| 5. Web and TV | Test the web backend and Android TV first. Evaluate tvOS, Samsung Tizen, and LG webOS separately. | Browser tests pass on documented engines. A remote can reach and leave every TV screen with visible focus. Document unsupported capabilities per target. |
| 6. Optional updates | Validate remote configuration first. Evaluate sandboxed patches per distribution channel. | Demonstrate a compatible change, rejection of an invalid bundle, offline startup, and rollback. Builds without updates exclude the updater and interpreter. |

## Browser and desktop integration

The [Signal example](rune/README.md) exercises a shared view through two
optional features. Keep the native tray independent of window lifetime.
Expose missing host states, preserve a route back to the window, and test
host loss and restoration. Support standard menus alongside visible actions.

For the web, start with HTML for shared links and public pages. Mount Rune
where an interactive view benefits from it. Allow native forms to validate
and send typed values to Rust. Treat static HTML export as a separate target.
Measure compressed transfer size, time to the first usable control, keyboard
and screen reader behavior, and memory on real phones before recommending a
full browser client.

## Verification and release decisions

Run domain tests without a UI. Use [Rune's headless tools](https://github.com/jtwebman/rune#use-it-with-your-agent)
for deterministic input scripts, element trees, and screenshots. Make failure
reports usable by developers and coding agents. Verify platform behavior on
real hardware before declaring a target supported.

Use the [Lab checklist](lab/README.md) for keyboards, input methods,
hardware availability and permission changes. Extend it with file pickers,
sharing, notifications, secure storage, biometrics, audio, Bluetooth,
sensors, accessibility settings and desktop window management as providers
become available. Keep tests that use personal data opt-in.

### Private device testing near release

Keep local tests independent of a cloud provider. When release testing
starts, evaluate [standard GitHub-hosted runners](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)
for builds and headless tests on Windows, macOS and Ubuntu. Recheck mobile
device coverage and eligibility for the [TestingBot](https://testingbot.com/open-source)
and [BrowserStack](https://www.browserstack.com/open-source) open-source programs.

For a private lab, one approved job would identify a reviewed commit, test
suite and targets. An authenticated agent on each participating computer
would pull jobs, verify the revision and artifact digest, then run a fixed
test command under a dedicated account. Keep credentials and results private.
Never accept arbitrary shell commands or route public pull requests to
[personal runners](https://docs.github.com/en/actions/reference/security/secure-use).

- Run desktop tests locally on each host. Report a missing graphical session
  separately from a failed assertion.
- Let a paired Mac install a development-signed build and drive iOS tests
  through [Xcode over Wi-Fi](https://developer.apple.com/documentation/xcode/managing-your-simulated-and-physical-devices-in-device-hub).
  Use [wireless ADB](https://developer.android.com/tools/adb) for Android.
- Only use devices explicitly marked available. Defer if a device is locked,
  offline or in use. A notification can ask the owner to unlock it or report
  completion. The host controls installation and launch.
- Collect test results and app-scoped diagnostics. Request permission for
  screenshots. Delete temporary builds and expire reports on a schedule.

This is a proposal. No remote runner or push service is required to use the Lab.

### Performance and support

Track cold startup, input latency, frame times, idle CPU, memory, energy use,
and package size. Compare release builds on the same hardware and workloads.
Publish the method and results alongside any performance claim.
The [first Lab measurements](lab/benchmarks.md) cover Android activity
startup, process memory, grid presentation intervals, package size and
headless CPU timings. Input latency, idle CPU and energy remain open.

Before the first release, decide which targets meet the support criteria,
which contracts are stable, and how long deprecated interfaces will be
maintained. Record the answers here and revisit the
[contribution policy](contributors.md).
