//! Virtualize an equal-column grid by whole rows. Give the grid the width
//! **inside** padding and sidebars, in the same logical units as the gap.
//! Recompute it after a resize. Keep selection keyed by item ID.
//!
//! `auto_fill` uses the track count of CSS
//! `repeat(auto-fill, minmax(min_width, 1fr))`. Pass `columns()` to Rune's
//! `equal_columns` for each mounted row, including a partial last row.
//!
//! ```
//! use birlinn::grid::VirtualGrid;
//! use birlinn::paging::Pager;
//!
//! let grid = VirtualGrid::auto_fill(700., 160., 12., 25);
//! assert_eq!(grid.columns(), 4);
//! assert_eq!(grid.rows(), 7);
//! assert_eq!(grid.row(6), 24..25);
//! let mut pager = Pager::<u64>::default();
//! let visible = grid.items(3..6);
//! assert_eq!(visible, 12..24);
//! assert!(pager.request(visible, 25, 4).is_some());
//! ```

use std::ops::Range;

/// A responsive grid's dimensions, independent of the widget tree and the items.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VirtualGrid {
    columns: usize,
    len: usize,
    width: f32,
    gap: f32,
}

impl VirtualGrid {
    /// Reserve all tracks that fit. A narrow or unmeasured container gets one column.
    pub fn auto_fill(width: f32, min_width: f32, gap: f32, len: usize) -> Self {
        let gap = if gap.is_finite() { gap.max(0.) } else { 0. };
        let width = if width.is_finite() { width.max(0.) } else { 0. };
        let columns = if min_width.is_finite() && min_width > 0.0 {
            let gap = f64::from(gap);
            ((f64::from(width) + gap) / (f64::from(min_width) + gap)).floor() as usize
        } else {
            1
        };
        Self {
            columns: columns.max(1),
            len,
            width,
            gap,
        }
    }

    /// Like CSS `auto-fit`, collapse unused columns across the entire grid.
    pub fn auto_fit(width: f32, min_width: f32, gap: f32, len: usize) -> Self {
        let mut grid = Self::auto_fill(width, min_width, gap, len);
        grid.columns = grid.columns.min(len.max(1));
        grid
    }

    pub fn columns(self) -> usize {
        self.columns
    }

    /// Equal widths that share the entire container after gaps. Use this
    /// with Rune's virtual grid for fractional columns and stable tile keys.
    pub fn cell_width(self) -> f32 {
        (self.width - self.gap * (self.columns - 1) as f32).max(0.) / self.columns as f32
    }

    pub fn rows(self) -> usize {
        self.len.div_ceil(self.columns)
    }

    /// Map one zero-based row to its items. The last row may be incomplete.
    pub fn row(self, index: usize) -> Range<usize> {
        self.items(index..index.saturating_add(1))
    }

    /// Convert a viewport (including overscan) to the loaded item range.
    /// A stale range after a resize or filter change cannot exceed the data.
    pub fn items(self, rows: Range<usize>) -> Range<usize> {
        let offset = |i: usize| i.saturating_mul(self.columns).min(self.len);
        let start = offset(rows.start);
        start..offset(rows.end).max(start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breakpoints_include_gaps_and_partial_rows() {
        let grid = |width| VirtualGrid::auto_fill(width, 150., 12., 7);
        assert_eq!(grid(473.).columns(), 2);
        assert_eq!(grid(474.).columns(), 3);
        assert_eq!(grid(474.).cell_width(), 150.);
        assert_eq!(grid(475.5).cell_width(), 150.5);
        assert_eq!(grid(474.).row(2), 6..7);
        assert_eq!(grid(474.).items(1..20), 3..7);
        assert_eq!(grid(474.).row(usize::MAX), 7..7);
        assert_eq!(grid(f32::NAN).columns(), 1);
        assert_eq!(grid(0.).columns(), 1);
    }

    #[test]
    fn fill_preserves_slots_and_fit_collapses_only_unused_tracks() {
        assert_eq!(VirtualGrid::auto_fill(640., 160., 0., 2).columns(), 4);
        assert_eq!(VirtualGrid::auto_fit(640., 160., 0., 2).columns(), 2);
        assert_eq!(VirtualGrid::auto_fit(640., 160., 0., 5).columns(), 4);
        let empty = VirtualGrid::auto_fit(640., 160., 0., 0);
        assert_eq!(empty.rows(), 0);
        assert_eq!(empty.items(0..2), 0..0);
    }

    #[test]
    fn every_item_occurs_once_at_every_width() {
        for width in [320., 768., 1024., 1440., 1920., 3440.] {
            let grid = VirtualGrid::auto_fill(width, 165., 16., 3000);
            assert!((0..grid.rows()).flat_map(|i| grid.row(i)).eq(0..3000));
        }
    }
}
