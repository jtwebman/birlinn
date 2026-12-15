# Build your first Birlinn app

Run a small desktop app that calls a Rust service from a Rune button. The starter includes the complete source, two tests, and a lockfile with the same Rune revision as Birlinn Lab.

[Download the starter ZIP](/first-birlinn.zip)

## Prepare your computer

Install [Rust using rustup](https://rustup.rs/) and the development tools for your [desktop platform](/docs/platforms/). The first build fetches dependencies and compiles the renderer, so it takes longer than later builds.

```sh
rustup update stable
cargo +stable --version
```

## Create an app from the command line

Install the [Birlinn CLI](/docs/cli/) and give your project a name. These commands create the same starter as the ZIP. If you already installed the CLI from [Downloads](/downloads/), start with `birlinn doctor`.

```sh
cargo install --locked --git https://github.com/jtwebman/birlinn --tag v0.1.0 birlinn-cli
birlinn doctor
birlinn new reading-list
cd reading-list
birlinn test
birlinn run
```

## Run the starter

Extract the ZIP. Open a terminal in the `first-birlinn` directory containing `Cargo.toml`. Run the tests and start the app.

```sh
cargo +stable test --locked
cargo +stable run --locked
```

You should see a dark window with a counter at zero. Click **Add one**, or focus it with Tab and press Enter. The value increases by one.

## Make a change

Open `src/main.rs`. Find the button handler and change the amount from `1` to `5`.

```rust
.on_press(|s: &mut AppState| {
    s.value = s.service.handle(5).unwrap();
})
```

Change both the visible button text and its accessibility label to **Add five**. Close the running app and run `cargo +stable run --locked` again. Two clicks should give you a count of ten.

## Follow the data

The `CountV1` marker describes the input, output and possible failure. The `Counter` provider owns the value. The view sends an amount to the provider and displays the result. The provider uses saturating addition and cannot fail, so the error type is `Infallible`.

The sample uses a direct provider. When you need more than one implementation, [register a plugin](/docs/plugins/). Keep the Rune dependency patches at the root of your Cargo workspace when moving the source into a larger project.

[Read the starter source](https://github.com/jtwebman/birlinn/tree/main/site/starter)

Browse the [Rust API reference](/api/birlinn/) for the public contracts, feature flags and method signatures.

## Try a larger app

[Birlinn Lab](/docs/lab/) adds validation, keyboard navigation, Arabic layout, storage and a virtual grid. For a browser example that requires no local installation, [try Signal](/examples/).
