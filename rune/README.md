# Birlinn on Rune

[Signal](examples/shared/mod.rs) is a small Rust view shared by a desktop
tray example and a browser page. Edit the station or pause the waveform.
It uses generated motion and never requests microphone access.

Run the commands below from the `rune` directory. This crate has its own
Cargo workspace, lockfile and feature flags. An app using the core crate
alone does not download Rune. A consuming workspace needs to use the same
Rune revision and copy the `[patch.crates-io]` entries in [Cargo.toml](Cargo.toml)
to its workspace root.

## Desktop

```sh
cargo run --locked --release --features tray --example signal
cargo test --locked --features tray --lib
```

[TrayV1](src/tray.rs) follows Birlinn's service and provider contract. Each
`NativeTray` owns one icon. Install it on the main thread and keep the
provider alive. `SetMenu`, `SetTooltip` and `SetIcon` update a live item.
`Remove` and dropping the provider unregister it. The [example](examples/signal.rs)
forwards menu actions through `AppHandle` to the same toggle used by the
window, including the menu checkmark.

- Windows shows a notification area icon that may be in overflow.
- macOS uses a menu bar status item with a monochrome template. Verify it
  on a Mac before shipping.
- Linux uses StatusNotifierItem and D-Bus. The initial status may be
  `Unknown` until the host responds. Keep the window usable when there is
  no host, listen for `HostChanged` and pass on activation tokens.

A missing host does not hide the window. The example leaves normal window
closing behavior intact. For Windows or Linux with a desktop session, run
`cargo test --locked --features tray --lib native_lifecycle -- --ignored --nocapture`
to install, update and remove a temporary test icon.

## Browser

Use stable Rust, Python 3 and the matching version of `wasm-bindgen-cli`.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
python web/build.py
python -m http.server 8080 --bind 127.0.0.1 --directory target/site
```

Open [the landing page](http://127.0.0.1:8080/). It requests HTML, CSS and
the SVG icon. [The interactive page](http://127.0.0.1:8080/play.html) loads
the Wasm module, generated JavaScript bindings and fonts. WebGPU is the
preferred renderer with WebGL 2 as a fallback. Publish the entire
`target/site` directory, including the snippets, with the `application/wasm`
MIME type for Wasm and HTTP compression enabled.

- Rune draws the station editor on a canvas. Its browser bridge focuses a
  real editing element when you type. Station names stay in memory.
- The HTML button calls the same Rust action as the Rune button.
- The native HTML form checks that the speed is between 1 and 5.
  [The browser example](examples/browser.rs) parses the named form value
  and sends a typed Rust update without navigating or sending data to a server.
- [The web integration](src/web.rs) preserves host focus, sizes the canvas
  to the view and removes listeners when their bindings are dropped.

The app author writes a small module loader in HTML. View state and event
handling live in Rust. Rune also has a separate static `--html` export for
previews. A static snapshot does not run interactive actions.

## Optional browser checks

The test tools use Node and Playwright Core. They stay outside the site.
After building, run the following commands from this directory.

```sh
npm install --prefix web --no-save --no-package-lock playwright-core@1.61.1
npx --prefix web playwright-core install chromium
node web/check.cjs
node web/check.cjs --webgl
```

The test serves the built files to Chromium through local request handlers.
It checks the landing page, editing, validation, submission, keyboard input,
pointer input and resizing. Set `CHROME_CHANNEL=chrome` to use installed
Google Chrome. The `--webgl` check disables WebGPU for that page.

## Artwork

The [SVG master](../assets/birlinn.svg) uses a single square sail and three
oars. The small version simplifies the Mackay-inspired check to solid green.
Run `node web/icons.cjs` with the same test tools to refresh the native PNGs.
The web build copies the SVG directly.
