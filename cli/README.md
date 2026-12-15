# Birlinn CLI

The v0.1 alpha creates a desktop Rune app with an example service, locked dependencies and two tests. The template is built into the CLI. You can create a project offline. The first build uses Cargo to download dependencies.

## Install

Install [stable Rust](https://rustup.rs/) and the [desktop development tools](https://birlinn.dev/docs/platforms/) for your computer. [Download the CLI](https://birlinn.dev/downloads/) and put the extracted `birlinn` executable on your PATH, or install from GitHub.

```sh
cargo install --locked --git https://github.com/jtwebman/birlinn --tag v0.1.0 birlinn-cli
birlinn doctor
```

From a checkout you can use `cargo install --locked --path cli`. The doctor checks Cargo, Rust and the host linker by compiling a tiny program in a temporary directory. It does not test a graphics driver or mobile SDK.

## Create a project

```sh
birlinn new reading-list
cd reading-list
birlinn test
birlinn run
```

Choose a new directory. Its name becomes the package name and window title. Use ASCII letters, digits, hyphens or underscores, starting with a letter. Close the window before continuing.

## Inspect the UI

```sh
birlinn inspect tree.json
birlinn snap phone.png --size 390x844 --scale 1
birlinn snap desktop.png --size 1200x800 --scale 1
```

These commands enable the app's optional `tooling` feature and ask Rune to settle the view. The image size simulates a viewport on your desktop. Run on a device to test the platform itself. The same commands work inside Lab, where you can add `--scene forms` or `--scene arabic`.

## Use Cargo options

```sh
birlinn check
birlinn tree --depth 1
birlinn build --release
birlinn test --workspace
```

The `check`, `tree`, `build`, `test` and `run` commands pass options to Cargo with `--locked`. Use `birlinn run -- <arguments>` for arguments to the app. Use Cargo directly to change dependencies and update the lockfile. Projects work independently of this CLI.

The starter targets desktop. Browser hosting, mobile packaging and signing still use the individual examples' instructions.
