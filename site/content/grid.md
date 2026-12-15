# Virtual lists and grids

The view owns the items and their IDs. Rune mounts rows near the viewport. Birlinn computes the column geometry and decides when the next request is due.

## Measure available space

Subtract the sidebar, safe areas and padding before passing a width. The minimum cell width and gap use the same logical units.

```rust
use birlinn::grid::VirtualGrid;

let grid = VirtualGrid::auto_fill(700., 160., 12., 25);
assert_eq!(grid.columns(), 4);
assert_eq!(grid.rows(), 7);
assert_eq!(grid.row(6), 24..25);
```

Use `auto_fill` to keep empty tracks or `auto_fit` to collapse unused tracks when the item count is small. Recompute the geometry when the viewport changes. Key selection by a stable item ID.

## Ask for the next page

```rust
use birlinn::paging::Pager;

let mut pager = Pager::<usize>::default();
let ticket = pager.request(12..24, 25, 4).unwrap();
assert!(pager.is_loading());
assert!(pager.finish(ticket, Some(25)));
```

The arguments to `request` are the visible item range, loaded count and prefetch distance. For a list of grouped rows, convert row indices using `grid.items(visible_rows)`. Rune’s virtual grid reports item ranges directly.

Append data only after `finish` accepts the ticket. A next cursor of `None` marks the end. Keep existing items on failure, call `fail` with the ticket, and use `retry` after an explicit retry action. When a query changes, `reset` invalidates stale tickets.

## Connect the viewport

Place the virtual grid inside a scrolling parent. Set the same gap in both the layout and the calculation. Use the calculated width and column count for the cells. Only enable append-only optimization if existing keys retain their order when new rows arrive.

The [Lab implementation](https://github.com/jtwebman/birlinn/blob/main/lab/src/view/panels.rs) loads 100 items per page up to 10,000. Its [interaction tests](https://github.com/jtwebman/birlinn/blob/main/lab/src/tests.rs) select a tile, scroll until another page loads, and reset. Virtualization bounds mounted views. Choose a separate eviction policy if the data itself is large.
