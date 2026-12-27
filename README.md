<img src="assets/birlinn.svg" width="104" alt="Birlinn galley with a tartan sail">

# Birlinn

*One codebase. Every shore.*

[Website](https://birlinn.dev/) · [Getting started](https://birlinn.dev/docs/) · [Live demo](https://birlinn.dev/examples/) · [Platform support](https://birlinn.dev/docs/platforms/)

Birlinn is an experimental cross-platform application framework for Rust.
Build one adaptive app with [Rune UI](https://github.com/jtwebman/rune),
or use the standalone Rust core behind your own interface.
See [Rune UI and the Rust core](docs/ui.md) for the trade-offs, integration
boundaries and accessibility checks.

**v0.1 alpha** · [Downloads](https://birlinn.dev/downloads/) · [Release notes](https://github.com/jtwebman/birlinn/releases)

APIs and packaging can change during the alpha. The Rust crate implements typed services, cursor
pagination, virtual grids, and an optional worker for native applications.
The [Rune integration](rune/) adds localization, a desktop tray and a browser example.
The optional [plugin registry](docs/plugins.md) and [Birlinn Lab](lab/) are
ready to try. The [CLI on main](cli/) generates a shared project for Windows,
macOS, Linux, Android, iOS and the browser. It also runs Lab. Android apps can
run on [Android TV and Fire TV](docs/tv.md) too. See the
[optional native providers](native/) and [implementation plan](plan.md).
The v0.1 downloads still ship the original desktop CLI.

Try `birlinn new my-shelf --template reading-list` with the development CLI.
See the [reading-list comparison](benchmarks/) for Android and Windows
measurements with Compose, Flutter, React Native and Electron.
New desktop apps prefer CPU rendering. See [Choosing a renderer](docs/rendering.md)
to compare frame timing, memory and visual results with the GPU.

## Try the core

With stable Rust installed, run these commands from the checkout.

```sh
cargo test
cargo test --all-features
cargo doc --open --all-features --no-deps
```

- [Service and Provider](src/lib.rs) let an application choose a concrete
  implementation of a versioned contract. Both the contract and implementation
  can live outside Birlinn.
- [Plugins](docs/plugins.md) let an app register, select and check providers
  across crates. Enable `plugins` to validate versions, dependencies and
  startup order. Both the native tray and the Lab use this public interface.
- [VirtualGrid](src/grid.rs) pairs Rune's CSS-style columns with virtual
  rows. Use `auto_fill` for stable widths or `auto_fit` to collapse empty
  columns. It maps visible rows to items for paging, including partial rows.
- [Pager](src/paging.rs) turns visible row ranges into page requests. It ignores
  stale replies after a new search, suppresses duplicate reads, and provides
  an explicit retry after failure.
- [Worker](src/worker.rs) runs a blocking provider on a native thread. Enable the
  `worker` feature to use it. The default crate has no dependencies.

## Try Birlinn Lab

[Download a Lab build](https://birlinn.dev/downloads/) or run
`cargo run --locked --manifest-path lab/Cargo.toml` on a desktop.
[The Lab](lab/) exercises keyboard navigation, forms, English and Arabic,
provider selection, the clipboard and virtual scrolling through 10,000 items.
On Android you can include a camera preview and an approximate location check
independently. The default APK requests no permissions.
See [Lab accessibility tests and performance measurements](lab/benchmarks.md)
for the Pixel and Windows results and instructions to reproduce them.

## Try the platform integrations

[Signal](rune/README.md) shares one Rust view between a desktop app and a
browser. The desktop example has a native tray menu. The web example combines
an embedded Rune canvas with an HTML button and a validated form. Both call
Rust directly. Each integration has its own feature in a separate crate so
the core keeps its dependency-free default.

[Localization](rune/README.md#localization) follows system languages or an app
override. It supports translated messages, plurals, right-to-left layouts,
and localized numbers. Enable dates and currency independently.

## What building an app should feel like

A reading app owns the look of each book, the layout of its library, and where
a tap takes the reader. Rune builds only the rows near the viewport. The view
passes its visible range to `Pager`, which tells the app when to fetch more
books. The same code works with a local database or a remote catalog.

## Design principles

- **Keep the boundaries clear.** Rune views display state and send actions.
  Business rules stay in ordinary Rust that can be tested without a window or device.
- **Build only what the app uses.** Select plugins per target. Report why each
  dependency and platform permission is present in the final build.
- **Give everyone the same extension API.** Official packages, community plugins,
  and private app modules use the same versioned contracts and lifecycle hooks.
- **Keep dependencies maintainable.** Developers can inspect, patch, test, and
  pin a plugin locally while an upstream fix is pending.
- **Make behavior easy to verify.** Deterministic input, UI trees, screenshots,
  and device tests should let people and coding agents check the same results.

## Build your first app

With stable Rust and your desktop build tools installed, try the [CLI](cli/).

```sh
cargo install --git https://github.com/jtwebman/birlinn --branch main --locked birlinn-cli
birlinn doctor
birlinn new harbor
cd harbor
birlinn test
birlinn run
```

You can also download the [desktop starter](https://birlinn.dev/first-birlinn.zip), extract
it, and run `cargo test --locked` and `cargo run --locked` in the
`first-birlinn` folder. The [starter source](site/starter/) includes the
workspace patches and a provider test. See [site development](site/) to
build the documentation and the interactive example locally.

Use [`birlinn ui`](testing/) on Android, Windows or Linux to inspect accessible controls
as JSON, take user actions and replay property tests. Coding agents can request only the
changes between screens. Both starter projects include an editable `tests/ui.py`.

See the [roadmap and acceptance criteria](plan.md#roadmap) for the other targets
and the proposed approach to updates.

## Contributing

[Issues are welcome](https://github.com/jtwebman/birlinn/issues). Please hold
off on pull requests while the framework is in early development. We plan to
start accepting them closer to release. See [contributors.md](contributors.md)
for ways to help shape Birlinn today.

## License

[MIT](LICENSE) © 2026 JT Turner
