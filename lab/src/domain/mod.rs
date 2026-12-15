use birlinn::paging::Pager;
pub(super) const TOTAL: usize = 10_000;
pub(super) const PAGE: usize = 100;
#[derive(Default)]
pub(super) struct Grid {
    pager: Pager<usize>,
    pub(super) loaded: usize,
    pub(super) selected: Option<usize>,
}
impl Grid {
    pub(super) fn load(&mut self, range: std::ops::Range<usize>) -> bool {
        let Some(ticket) = self.pager.request(range, self.loaded, 30) else {
            return false;
        };
        let end = (*ticket.cursor().unwrap_or(&0) + PAGE).min(TOTAL);
        if !self.pager.finish(ticket, (end < TOTAL).then_some(end)) {
            return false;
        }
        self.loaded = end;
        true
    }
    pub(super) fn new() -> Self {
        let mut g = Self::default();
        g.load(0..0);
        g
    }
}
