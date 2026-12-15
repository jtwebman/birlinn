//! Cursor pagination for a virtual list. The view owns its rows and rendering.
//! Use one [`Pager`] per list and [`Pager::reset`] when the query changes.
//!
//! ```
//! use birlinn::paging::Pager;
//!
//! let mut pages = Pager::<String>::default();
//! let first = pages.request(0..0, 0, 5).unwrap();
//! assert_eq!(first.cursor(), None);
//! // The provider supplies the next cursor with its results. Only append
//! // the rows if finish accepts this response for the current query.
//! assert!(pages.finish(first, Some("next".to_owned())));
//! assert!(pages.request(0..8, 20, 5).is_none());
//! let second = pages.request(8..16, 20, 5).unwrap();
//! assert_eq!(second.cursor().map(String::as_str), Some("next"));
//! assert!(pages.finish(second, None));
//! assert!(pages.is_exhausted());
//! ```

use std::ops::Range;

/// An outstanding read. Return this ticket to the pager that issued it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest<C> {
    id: u64,
    cursor: Option<C>,
}

impl<C> PageRequest<C> {
    /// `None` asks for the first page.
    pub fn cursor(&self) -> Option<&C> {
        self.cursor.as_ref()
    }
}

#[derive(Debug, PartialEq, Eq)]
enum State {
    Ready,
    Loading(u64),
    Failed,
    Exhausted,
}

/// Gates page reads independently of row layout, transport, and storage.
/// A failed read requires an explicit retry. A reset invalidates old tickets.
#[derive(Debug)]
pub struct Pager<C> {
    cursor: Option<C>,
    serial: u64,
    state: State,
}

impl<C> Default for Pager<C> {
    fn default() -> Self {
        Self {
            cursor: None,
            serial: 0,
            state: State::Ready,
        }
    }
}

impl<C> Pager<C> {
    pub fn reset(&mut self) {
        self.cursor = None;
        self.state = State::Ready;
    }

    pub fn is_loading(&self) -> bool {
        matches!(self.state, State::Loading(_))
    }
    pub fn is_exhausted(&self) -> bool {
        self.state == State::Exhausted
    }
    pub fn failed(&self) -> bool {
        self.state == State::Failed
    }

    /// True if the result belongs to the current query. Discard stale rows.
    /// Passing `None` as the next cursor ends the list. A repeated cursor
    /// pauses automatic loading to prevent a request loop.
    #[must_use]
    pub fn finish(&mut self, request: PageRequest<C>, next: Option<C>) -> bool
    where
        C: PartialEq,
    {
        if self.state != State::Loading(request.id) {
            return false;
        }
        if next.is_some() && next == self.cursor {
            self.state = State::Failed;
            return false;
        }
        self.state = if next.is_some() {
            State::Ready
        } else {
            State::Exhausted
        };
        self.cursor = next;
        true
    }

    /// Return true when the failure belongs to this query and should be shown.
    #[must_use]
    pub fn fail(&mut self, request: PageRequest<C>) -> bool {
        if self.state != State::Loading(request.id) {
            return false;
        }
        self.state = State::Failed;
        true
    }
}

impl<C: Clone> Pager<C> {
    /// Request the first page or prefetch when at most `ahead` loaded rows
    /// remain below the visible range. Repeated layout callbacks are safe.
    pub fn request(
        &mut self,
        visible: Range<usize>,
        loaded: usize,
        ahead: usize,
    ) -> Option<PageRequest<C>> {
        if self.state != State::Ready
            || (loaded != 0 && (visible.is_empty() || loaded.saturating_sub(visible.end) > ahead))
        {
            return None;
        }
        Some(self.issue())
    }

    pub fn retry(&mut self) -> Option<PageRequest<C>> {
        (self.state == State::Failed).then(|| self.issue())
    }

    fn issue(&mut self) -> PageRequest<C> {
        self.serial = self.serial.wrapping_add(1);
        self.state = State::Loading(self.serial);
        PageRequest {
            id: self.serial,
            cursor: self.cursor.clone(),
        }
    }
}
