# Test a Birlinn app through its UI

The development CLI can describe the controls a user can reach, act on them and check the
result. It also generates repeatable journeys from the actions your test allows. This approach
was inspired by [Bombadil](https://github.com/antithesishq/bombadil). Birlinn uses its own
runner built into the CLI. The application needs accessible controls and no test server.

## Get started

Install the development CLI with `cargo install --locked --path cli` from this checkout.
UI commands require Python 3.10+ on the host. Set `BIRLINN_PYTHON` to a specific executable
if needed. Normal app builds and `birlinn test` have no Python requirement.

Use an unlocked test device or isolated desktop, a test account and disposable data. Each
exploration, replay and reduction trial restarts the app. Persistent data survives. A test
can change records or send real requests, so only offer actions appropriate to the environment.

```sh
birlinn new my-shelf --template reading-list
cd my-shelf
birlinn run android
birlinn ui observe --state target/screen.json
birlinn ui tap "Search books" --state target/screen.json
birlinn ui type June --state target/screen.json
birlinn ui explore --seed 2 --steps 8 --output target/run.json
birlinn ui replay target/run.json
```

On Android, set `ANDROID_HOME` or put `adb` on PATH. The CLI reads the development app ID
from `birlinn.toml`. Use `--device SERIAL` to select among multiple devices and
`--activity PACKAGE/CLASS` for another test activity. Interactive commands require the
activity to be in the foreground. Journeys open it with `am start -W -S`.

Both templates include a Python test in `tests/ui.py`. The reading-list test expects the
eight-book build by default. For a large, scrollable list run
`birlinn run android --features sample-library` and add `--spec reading-list` to the UI
commands. This uses the [built-in example](reading_list.py) for 10,000 books.
You can also set `SAMPLE_LIBRARY = True` in your copy.

For a focused scrolling test on the same 10,000-book build, use
`birlinn ui explore --spec reading-scroll --seed 24 --steps 18`.
This [test](reading_scroll.py) changes direction and switches filters after scrolling.
It checks that visible book IDs have no gaps within the filter, titles and read states
match their row IDs, and changing the filter returns to the top. It checks accessible
rows after each gesture. Use the separate rendering benchmark for in-flight frames.
Traces remember the built-in preset for replay. Pass `--spec PATH` again when replaying
a custom spec outside the default location.

## Desktop

Build on the target OS with `birlinn build desktop`. For interactive use, start the app and
substitute its process ID. For a journey supply the executable. The runner closes only the
app process it started. Use the actual output path if you changed Cargo's target directory.

```sh
birlinn ui observe --platform windows --pid 1234
birlinn ui explore --platform windows --exe target/debug/my-shelf.exe --steps 8
birlinn ui explore --platform linux --exe target/debug/my-shelf --steps 8
```

| Driver | Input and requirements |
| --- | --- |
| Android | Touch, text, swipe and Back via ADB. Checks the foreground activity before sending input. |
| Windows | Windows PowerShell and UI Automation. Uses Invoke, Toggle, focus, Value and Scroll patterns. Text edits change the end of the field. This exercises accessibility actions and can miss pointer or keyboard bugs. |
| Linux | AT-SPI and X11. Use a dedicated X11 display with `python3-pyatspi`, `python3-gi`, `at-spi2-core` and `xdotool`. The driver checks focus and the window under the pointer. Native Wayland input is untested. |

For headless Linux tests, install `dbus-x11`, `xvfb` and `xauth` too. Run the following
from a project on a test machine or inside a container with its own display and session bus.

```sh
dbus-run-session -- xvfb-run -a -s "-screen 0 1200x980x24 -nolisten tcp -noreset" sh -ec '
  dbus-send --session --print-reply --dest=org.a11y.Bus /org/a11y/bus \
    org.freedesktop.DBus.Properties.Set string:org.a11y.Status string:IsEnabled \
    variant:boolean:true >/dev/null
  birlinn ui explore --platform linux --exe target/debug/my-shelf --seed 2 --steps 8
'
```

## Experimental Apple adapter

Follow the [MacBook test guide](MACBOOK.md) to build and exercise both starters on
macOS and the iPhone Simulator. The helper manages its own Appium sessions.

Only local protocol tests have run for this adapter. Real Mac and iOS behavior still needs
verification, including which controls expose labels, checked values and keyboard focus.

On a Mac, start a native Appium session for a disposable app with an explicit
`appium:bundleId`. Use the [Mac2 driver](https://appium.github.io/appium-mac2-driver/latest/reference/execute-methods/)
for macOS or [XCUITest](https://appium.github.io/appium-xcuitest-driver/latest/reference/execute-methods/)
for iOS. Use an Appium server exposing
[session capabilities and native context](https://appium.io/docs/en/latest/reference/api/appium/).
The CLI connects to the loopback interface at port 4723 by default. To change the port,
pass `--appium-port N`. Supply the ID of the existing session and its bundle ID.

```sh
birlinn ui observe --platform ios --session "$SESSION" --bundle "$BUNDLE"
birlinn ui tap "Add one" --platform macos --session "$MAC_SESSION" --bundle "$MAC_BUNDLE"
```

The CLI checks the session's driver, platform and bundle before use. It reads the native
accessibility hierarchy and targets elements by role and label. Journeys restart the
specified app in the session. The caller manages session creation and cleanup. Test
`observe` and verify the returned controls and states before exploring.

## Drive an app from an agent

Start with `observe`. Choose one action and use the JSON returned by that command for
the next choice. Pass `--spec tests/ui.py` to also list suggested `actions`. Use only
trusted spec files. They are Python programs running on your development machine. Interactive
actions are validated against the controls, while the spec limits generated and replayed actions.

```json
{"screen":[
  {"role":"EditText","name":"Search books","value":"June","focused":true},
  {"role":"ToggleButton","name":"Finished","checked":true},
  {"role":"ToggleButton","name":"5. North of June, Mina Hart","checked":true}
]}
```

For compact responses use the same `--state PATH` for each call on one target. The first
response has a full `screen` and `revision`. Later responses return a new full screen or
a smaller list of edits. They omit the private geometry used for gestures.

```json
{"base":"ed19b84559b1c42a","revision":"873ca12b73cbd712","changes":[
  {"index":2,"remove":1,"insert":[]}
]}
```

Apply changes only when `base` matches the revision you hold. Process them in the
order returned, removing `remove` controls at zero-based `index` and inserting the
`insert` controls there. Empty changes mean the accessible screen is unchanged. If the
app changed since the last observation, the runner refuses the action. Observe again.
Use a fresh state file if the caller lost its copy of the screen or the target changed.
Use one writer per file. The cache holds the full screen locally.

For structured input pipe a JSON action to `birlinn ui act -`.

| Command | JSON |
| --- | --- |
| `tap Finished --role ToggleButton` | `{"action":"tap","role":"ToggleButton","name":"Finished"}` |
| `type "Blue Hour"` | `{"action":"type","text":"Blue Hour"}` |
| `backspace` | `{"action":"backspace"}` |
| `back` | `{"action":"back"}` |
| `swipe up` | `{"action":"swipe","role":"ListView","direction":"up"}` |

Selectors must match one enabled control. Improve the app's accessible labels when a name
and role are ambiguous. Text entry requires one focused text field and accepts 1 to 80 ASCII
letters, digits, spaces, `@`, `.` or `_` per action. Android Back may exit the app.
On Android a password field keeps its label and `"password": true` but never its text, and
takes typed input; desktop and Apple adapters omit password fields. Typed text, a password
included, appears in traces, as do other values and labels. Keep test artifacts private and
use test accounts and synthetic data.

On Android, controls under the soft keyboard are clipped to the part above its top edge and
left out when it covers them, so taps aim above it. Right after a tap on a field the keyboard
may still be sliding in; `wait` before tapping near the bottom. Close it with `back`.

## Write and reproduce properties

Create `tests/ui.py` or choose another file with `--spec PATH`. For a screen with a single
checkable Favorite button, a property can verify that each tap reverses its state.

```python
def favorite(screen):
    matches = [n for n in screen if n["name"] == "Favorite" and "checked" in n]
    if len(matches) != 1:
        raise AssertionError("Expected one Favorite control")
    return matches[0]

def choices(screen):
    yield {"action": "tap", "name": "Favorite", "role": favorite(screen)["role"]}

def check(before, action, screen):
    current = favorite(screen)
    if before is not None and current["checked"] == favorite(before)["checked"]:
        raise AssertionError("Favorite did not toggle")
```

A scripted journey can offer one action per screen. Two actions exist only for journeys:
`{"action": "wait"}` observes again after half a second, for a screen still loading, and
`{"action": "stop"}` ends the journey as passed once its goal is on screen. `--steps` then
bounds the journey, and more than 40 waits in a row fail it. `check` sees each wait like any
other action. A replay runs recorded waits and also waits, as its spec offers, for a slower
screen to offer the next recorded action.

The runner calls `check(None, None, screen)` on launch and `check(before, action, screen)`
after each action. Raise `AssertionError` with a stable message for a broken property.
Keep checks and choices deterministic, with no data retained across launches.
The trace records the initial screen, seed, actions, screens and first failure. A failed run
returns a nonzero exit code. Replay executes the saved actions and checks the properties
again. It stops when an action is no longer offered. Keep starting data and app builds
consistent. A seed alone cannot stabilize asynchronous behavior.

After a property fails, `explore` tries to reproduce it and remove unnecessary actions.
It preserves the original trace. For `target/run.json`, the smaller example goes to
`target/run.min.json`. It must reproduce the same assertion site and message. Keep the
same spec source while reducing. A driver error or a divergent action never qualifies.
Use `--no-shrink` to skip reduction or `--max-runs N` to control its budget, including
the confirmation trial. The default is 24. The CLI can also reduce a saved failure later.

```sh
birlinn ui shrink target/run.json --max-runs 40 --output target/short.json
birlinn ui replay target/short.json
```

Use a fresh output path each time or omit `--output` for a timestamped path under
`target/ui`. A reduction with `minimum_subsequence: true` checked all shorter ordered
subsequences under the test's determinism assumptions. Otherwise it returns the best
reproduction found within the budget. Other actions or orderings could still be shorter.

Accessibility can miss blank rows, overlapping text and incorrect colors. Use separate
[rendering checks](../benchmarks/android_visual.py) for those cases. Keep accessibility
queries outside performance measurements.

## Test the runner itself

Run `python -B -m unittest discover -s testing` from the repository root. For the embedded
CLI test, build with `cargo build --locked --manifest-path cli/Cargo.toml` and set
`BIRLINN_TEST_CLI` to the resulting executable first. This test builds a local ADB fixture
with `rustc` and needs no device.
