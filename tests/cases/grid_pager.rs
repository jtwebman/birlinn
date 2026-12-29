use birlinn::{grid::VirtualGrid, paging::Pager};

pub fn check(data: &[u8]) {
    let mut bytes = data.iter().copied();
    let mut word = || u64::from_le_bytes(std::array::from_fn(|_| bytes.next().unwrap_or(0)));
    let [width, min, gap] = std::array::from_fn(|_| f32::from_bits(word() as u32));
    let [len, start, end, ahead] = std::array::from_fn(|_| word() as usize);
    let fill = VirtualGrid::auto_fill(width, min, gap, len);
    let fit = VirtualGrid::auto_fit(width, min, gap, len);
    assert_eq!(fit.columns(), fill.columns().min(len.max(1)));
    for grid in [fill, fit] {
        let cols = grid.columns();
        assert_ne!(cols, 0);
        assert!(grid.cell_width().is_finite() && grid.cell_width() >= 0.);
        let offset = |i| ((i as u128 * cols as u128).min(len as u128)) as usize;
        assert_eq!(
            grid.items(start..end),
            offset(start)..offset(start.max(end))
        );
        assert_eq!(grid.items(0..grid.rows()), 0..len);
        assert_eq!(grid.row(grid.rows()), len..len);
    }

    // Keep an old ticket across resets, errors and retries. A late completion
    // must never consume the current request or revive an exhausted pager.
    let mut pager = Pager::<u8>::default();
    let mut active: Option<birlinn::paging::PageRequest<u8>> = None;
    let mut old = None;
    for op in bytes.take(64) {
        match op % 6 {
            0 => {
                old = active.take().or(old);
                pager.reset();
                assert!(!pager.failed() && !pager.is_exhausted());
            }
            1 => {
                if let Some(ticket) = active.take() {
                    assert!(pager.fail(ticket));
                    assert!(pager.failed());
                    old = Some(ticket);
                }
            }
            2 | 3 => {
                if let Some(ticket) = active.take() {
                    let next = (op % 6 == 2).then_some(op >> 4);
                    let repeats = next.is_some() && ticket.cursor().copied() == next;
                    assert_eq!(pager.finish(ticket, next), !repeats);
                    assert_eq!(pager.failed(), repeats);
                    assert_eq!(pager.is_exhausted(), next.is_none());
                    old = Some(ticket);
                }
            }
            4 => {
                let failed = pager.failed();
                let retry = pager.retry();
                assert_eq!(retry.is_some(), failed);
                active = retry.or(active);
            }
            _ => {
                let can_load = active.is_none() && !pager.failed() && !pager.is_exhausted();
                let request = pager.request(0..0, 0, ahead);
                assert_eq!(request.is_some(), can_load);
                active = request.or(active);
            }
        }
        if let Some(stale) = old {
            assert!(!pager.finish(stale, None));
            assert!(!pager.fail(stale));
        }
        assert_eq!(pager.is_loading(), active.is_some());
        if active.is_some() || pager.failed() || pager.is_exhausted() {
            assert!(pager.request(fill.items(start..end), len, ahead).is_none());
        }
    }
}
