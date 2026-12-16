# First Birlinn app

Run `birlinn test` and `birlinn dev desktop`. Search by title or author, mark books by pressing a row and switch between All, To read and Finished. This starter keeps changes in memory for the session.

Edit the sample library and filters in `src/domain/mod.rs`, app state in `src/app/mod.rs` and layout in `src/ui/mod.rs`. Native providers live in `src/services/mod.rs`. For 10,000 items run `birlinn run desktop --features sample-library`. The list builds visible rows on demand.

Run `birlinn inspect tree.json` for a UI tree or `birlinn snap phone.png --size 390x844 --scale 1` for a phone preview. See the [development CLI guide](https://github.com/jtwebman/birlinn/tree/main/cli) for mobile and web setup.

Desktop windows prefer CPU painting. Run `birlinn run desktop --release --renderer gpu` to compare with direct GPU startup. See [Choosing a renderer](https://github.com/jtwebman/birlinn/blob/main/docs/rendering.md) for frame timing and memory checks.
