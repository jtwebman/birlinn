# First Birlinn app

Run `birlinn doctor`, `birlinn test` and `birlinn run`. Use `birlinn dev web` for a local browser build. List phones and simulators with `birlinn devices`. Use `birlinn run android` or `birlinn run ios` for mobile. Apple targets require a Mac.

Change the increment in `src/app/mod.rs`, the layout in `src/ui/mod.rs` and the label in `i18n/add.en.txt`. Keep platform services in `src/services` and business rules in `src/domain`. Production and development API addresses live in `birlinn.toml`. Never put secrets in them. The CLI compiles these values into the app.

[Developer guide](https://github.com/jtwebman/birlinn/tree/main/cli)
