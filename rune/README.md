# Birlinn on Rune

[Signal](examples/shared/mod.rs) is a small Rust view shared by a desktop
tray example and a browser page. Edit the station or pause the waveform.
It uses generated motion and never requests microphone access.

Run the commands below from the `rune` directory. This crate has its own
Cargo workspace, lockfile and feature flags. An app using the core crate
alone does not download Rune. A consuming workspace needs to use the same
Rune revision and copy the `[patch.crates-io]` entries in [Cargo.toml](Cargo.toml)
to its workspace root.

## Localization

Enable `i18n` on `birlinn-rune` to use [Localization](src/i18n.rs), Rune's
message catalogs, plural rules, list formatting and localized numbers. `dates`
and `currency` each include `i18n`. The core crate stays dependency-free.

### Messages and direction

Use the same pinned `rune-i18n` as this crate for the generated code. Add it
to the application's build dependencies with `default-features = false` and
`features = ["codegen"]`, and to its runtime dependencies with default features.
For example, create `i18n/locales.json` with the source locale first.

```json
{
  "layers": ["app"],
  "locales": [
    {"id": "en", "label": "English"},
    {"id": "ar", "label": "العربية", "rtl": true}
  ]
}
```

Give `i18n/app/en.json` and `i18n/app/ar.json` matching message keys, such
as `{"library": "Library"}` and `{"library": "المكتبة"}`. Use `{{name}}` for
a named argument and `pages.one`, `pages.other` and the locale's additional
plural categories for counts. In `build.rs`, watch the input directory and
call the compiler.

```rust
fn main() {
    println!("cargo::rerun-if-changed=i18n");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    rune_i18n::codegen::generate(std::path::Path::new("i18n"), &out).unwrap();
}
```

Keep one `Localization::new(&messages::CATALOG)` per window. The view can
read the preferred languages from Rune on every frame.

```rust
use birlinn_rune::i18n::{Key, Localization};

mod messages {
    include!(concat!(env!("OUT_DIR"), "/i18n.rs"));
}

fn library(ui: &Localization, languages: &[String]) -> rune::El {
    const TITLE: Key = Key::named(messages::KEYS, "library");
    ui.follow(languages);
    ui.root(rune::text(ui.messages().text(TITLE)))
}
```

Pass `cx.system_languages()` to the view. `select("ar")` pins a supported
language. `use_system(languages)` resumes automatic selection. If every
window shares one language, call `apply_app_defaults()` at startup and on
changes for Rune labels and text. With `web` this also sets HTML `lang` and
`dir`. Skip those global defaults for a widget embedded in a multilingual page.

Rune mirrors logical positions and progress fills. Use `rune::icon(...).mirror_in_rtl()`
for arrows, `.dir(rune::Direction::Auto)` for user text, and an explicit LTR
subtree around artwork. `isolate` surrounds interpolated names with Unicode
directional isolates. Include the locale in the cache key for virtual rows.

### Dates, numbers and currency

Use `ui.messages().integer(count)` for the catalog locale or
`LocaleFormats::new("fr-CA")` for a region-specific number formatter.
With both `dates` and `currency` enabled, one formatter covers all three.

```rust
use birlinn_rune::i18n::{Formats, FormatError};

fn receipt() -> Result<(), FormatError> {
    let f = Formats::new("de-DE")?;
    let quantity = f.numbers.decimal(12345.5, 2);
    let day = f.date(2024, 2, 29)?;
    let price = f.currency(123456, "EUR")?;
    println!("{day} · {quantity} · {price}");
    Ok(())
}
```

`date` validates a Gregorian date in years 1 through 9999 without shifting
it through a time zone. `currency` takes signed integer minor units. An input
of 1234 represents USD 12.34, JPY 1234 or KWD 1.234. Changing language keeps
the amount and currency intact. Unknown currency scales return an error.
Native builds use ICU4X, including its experimental currency formatter.
WebAssembly uses the browser's Intl APIs. Exact spacing and symbols can vary
with the locale data on the platform.

```sh
cargo test --locked --features dates,currency --lib
cargo check --locked --target wasm32-unknown-unknown --features web,dates,currency --lib
```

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
