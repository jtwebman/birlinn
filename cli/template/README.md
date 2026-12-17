# First Birlinn app

Run `birlinn doctor`, `birlinn check desktop`, `birlinn test` and `birlinn dev`. Use `birlinn dev web` for a local browser build. List phones and simulators with `birlinn devices`. Use `birlinn run android` or `birlinn run ios` for mobile. Apple targets require a Mac.

The desktop watcher prints a PID for debugger attachment. Save to rebuild after editing. If the compiler reports an error the running desktop app remains available until the next successful build.

Change the increment in `src/app/mod.rs`, the layout in `src/ui/mod.rs` and the label in `i18n/add.en.txt`. Keep platform services in `src/services` and business rules in `src/domain`. Production and development API addresses live in `birlinn.toml`. Never put secrets in them. The CLI compiles these values into the app.

With the Android development app installed, run `birlinn ui explore --steps 5` to press the button five times and check the count after each tap. The developer machine needs Python 3.10+. Update `tests/ui.py` when you change the label or the increment. Run `birlinn ui --help` for desktop options.

[Developer guide](https://github.com/jtwebman/birlinn/tree/main/cli)

Desktop windows prefer CPU painting. Run `birlinn run desktop --release --renderer gpu` to compare with direct GPU startup. See [Choosing a renderer](https://github.com/jtwebman/birlinn/blob/main/docs/rendering.md) for frame timing and memory checks.
