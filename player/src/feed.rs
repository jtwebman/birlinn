//! Joins the loader and the unpacker: frames and packets in order, across segments and qualities.

use std::time::Duration;

use crate::load::{Limits, LoadedSegment, Loader, Next};
use crate::ts::Demuxer;
use crate::{Result, TICKS, Unit};

/// How much to unpack at a time, so no step takes long on a slow device.
const PIECE: usize = 64 << 10;

pub struct Feed {
    loader: Loader,
    demuxer: Demuxer,
    /// The segment being unpacked, and how much of it is done.
    segment: Option<(LoadedSegment, usize)>,
    variant: Option<usize>,
    failed: bool,
    lost: bool,
}

/// What [`Feed::pull`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fed {
    /// There may be more.
    Units,
    /// The network has to deliver first.
    Waiting,
    Ended,
}

impl Feed {
    pub fn new(url: &str, limits: Limits) -> Result<Self> {
        Ok(Self {
            loader: Loader::new(url, limits, 0.)?,
            demuxer: Demuxer::new(),
            segment: None,
            variant: None,
            failed: false,
            lost: false,
        })
    }

    /// Adds the next few units to `out`. Doesn't wait.
    pub fn pull(&mut self, out: &mut Vec<Unit>) -> Result<Fed> {
        let (segment, done) = match &mut self.segment {
            Some(segment) => segment,
            none => {
                let segment = match self.loader.next(Duration::ZERO) {
                    Next::Segment(segment) => segment,
                    Next::Waiting => return Ok(Fed::Waiting),
                    Next::Ended => return Ok(Fed::Ended),
                    Next::Lost(error) => {
                        self.failed = true;
                        self.lost = true;
                        return Err(error);
                    }
                    Next::Failed(error) => {
                        self.failed = true;
                        return Err(error);
                    }
                };
                let switched = self.variant.replace(segment.variant) != Some(segment.variant);
                if switched || segment.discontinuity {
                    self.demuxer.discontinuity();
                }
                let start = segment.start * TICKS as f64;
                self.demuxer.start_segment(start.round() as i64);
                none.insert((segment, 0))
            }
        };
        let end = (*done + PIECE).min(segment.data.len());
        self.demuxer.push(&segment.data[*done..end], out)?;
        *done = end;
        if end == segment.data.len() {
            self.segment = None;
            self.demuxer.end_segment(out)?;
        }
        Ok(Fed::Units)
    }

    /// Goes on from the segment that holds `at`, in ticks. What comes starts before that.
    pub fn seek(&mut self, at: i64) {
        self.loader.seek(at as f64 / TICKS as f64);
        self.demuxer.reset();
        self.segment = None;
        self.variant = None;
        self.failed = false;
        self.lost = false;
    }

    /// Whether the download gave up. Only a seek gets it going again.
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// Whether it gave up as there is no connection.
    pub fn lost(&self) -> bool {
        self.lost
    }

    /// Seconds from the start of the video. `None` when all of it is there.
    pub fn loaded_until(&self) -> Option<f64> {
        let until = self.loader.buffered_until();
        let all = self.duration().is_some_and(|end| until >= end - 0.5);
        (!all).then_some(until)
    }

    /// In seconds, once it is known.
    pub fn duration(&self) -> Option<f64> {
        self.loader.duration()
    }
}
