//! Decodes and plays the sound on its own thread, so a busy moment elsewhere can't be heard. It
//! also sets the clock that the picture follows.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use super::codec::{Codec, Output};
use super::java::{Track, now};
use crate::clock::{Clock, nanos, ticks};
use crate::{Error, Format, Result, TICKS, Unit};

const MS: i64 = 1_000_000;
/// A gap or an overlap this short is rounding, not a hole in the sound.
const EXACT: i64 = TICKS * 30 / 1000;
/// Longer holes than this aren't filled.
const LONGEST_HOLE: i64 = TICKS * 10;
const STANDS: i64 = 300 * MS;
/// From mixing sound to hearing it, in nanoseconds: a usual value until this device was measured.
static DELAY: AtomicI64 = AtomicI64::new(60 * MS);

#[derive(Default)]
struct State {
    queue: VecDeque<Unit>,
    /// No more sound comes after the queue.
    ended: bool,
    /// Sound before this isn't played, in ticks.
    from: i64,
    /// Goes up when everything in the works has to go.
    round: u64,
    playing: bool,
    volume: f32,
    quit: bool,

    // From here on the thread reports.
    clock: Clock,
    /// Enough is decoded to start without a hiccup.
    primed: bool,
    finished: bool,
    /// The end of the sound that is ready to be heard, in ticks.
    until: Option<i64>,
    error: Option<Error>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The player's end. Dropping it stops the thread.
pub struct Sound(Arc<Shared>);

/// What the player needs to know, all from one moment.
pub struct Heard {
    pub clock: Clock,
    pub primed: bool,
    pub finished: bool,
}

impl Sound {
    pub fn new(volume: f32) -> Self {
        let shared = Arc::new(Shared::default());
        shared.lock().volume = volume;
        let thread = shared.clone();
        let started = std::thread::Builder::new()
            .name("rune-sound".into())
            .spawn(move || {
                super::java::hurry(-16);
                if let Err(error) = run(&thread) {
                    thread.lock().error = Some(error);
                }
            });
        if let Err(error) = started {
            shared.lock().error = Some(Error(format!("no thread for the sound: {error}")));
        }
        Self(shared)
    }

    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let result = change(&mut self.0.lock());
        self.0.changed.notify_one();
        result
    }

    pub fn push(&self, unit: Unit) {
        self.change(|state| state.queue.push_back(unit));
    }

    /// Nothing comes after what was pushed.
    pub fn end(&self) {
        self.change(|state| state.ended = true);
    }

    pub fn set_playing(&self, playing: bool) {
        self.change(|state| {
            state.playing = playing;
            if !playing {
                state.clock.stop();
            }
        });
    }

    pub fn set_volume(&self, volume: f32) {
        self.change(|state| state.volume = volume);
    }

    /// Drops everything and starts again at `from`, in ticks.
    pub fn restart(&self, from: i64) {
        self.change(|state| {
            state.queue.clear();
            state.ended = false;
            state.from = from;
            state.round += 1;
            state.clock.stop();
            state.primed = false;
            state.finished = false;
            state.until = None;
        });
    }

    /// The end of the sound that is pushed, in ticks.
    pub fn until(&self) -> Option<i64> {
        let state = self.0.lock();
        let queued = state.queue.iter().rev().find_map(|unit| match unit {
            Unit::Sample(sample) => Some(sample.pts),
            Unit::Format(_) => None,
        });
        queued.or(state.until)
    }

    pub fn heard(&self) -> Result<Heard> {
        let state = self.0.lock();
        match &state.error {
            Some(error) => Err(error.clone()),
            None => Ok(Heard {
                clock: state.clock,
                primed: state.primed,
                finished: state.finished,
            }),
        }
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.change(|state| state.quit = true);
    }
}

/// An `AudioTrack`, and which moment of the video each of its frames belongs to.
struct Speaker {
    track: Track,
    /// The time of its first frame, in ticks.
    base: i64,
    written: i64,
    playing: bool,
    started: i64,
    volume: f32,
    asked: i64,
    last: Option<(i64, i64)>,
    /// It has begun since the last start.
    moving: bool,
    head_at_start: i64,
    /// The last head position, and when it was reached.
    moved: (u32, i64),
}

impl Speaker {
    fn new(rate: i32, channels: i32, base: i64) -> Result<Self> {
        Ok(Self {
            track: Track::new(rate, channels)?,
            base,
            written: 0,
            playing: false,
            started: 0,
            volume: 1.,
            asked: 0,
            last: None,
            moving: false,
            head_at_start: 0,
            moved: (0, 0),
        })
    }

    fn frame_bytes(&self) -> usize {
        self.track.channels as usize * 2
    }

    fn time(&self, frame: i64) -> i64 {
        self.base + frame * TICKS / i64::from(self.track.rate)
    }

    fn frames(&self, ticks: i64) -> i64 {
        ticks * i64::from(self.track.rate) / TICKS
    }

    fn play(&mut self, playing: bool) -> Result<()> {
        if playing != self.playing {
            self.playing = playing;
            self.last = None;
            self.moving = false;
            if playing {
                self.head_at_start = i64::from(self.track.head()?);
                self.track.play()?;
                self.started = now();
            } else {
                self.track.pause()?;
            }
        }
        Ok(())
    }

    /// Whether all that was written has been heard. Some devices never play the last few frames,
    /// so a track that stands still while it should play counts too.
    fn all_heard(&mut self) -> Result<bool> {
        let (head, time) = (self.track.head()?, now());
        if head != self.moved.0 || !self.playing {
            self.moved = (head, time);
        }
        let stands = self.playing && time - self.moved.1 > STANDS;
        Ok(stands || i64::from(head) >= self.written & 0xffff_ffff)
    }

    /// A moment of the video and when it was heard, both in nanoseconds.
    fn heard(&mut self) -> Result<Option<(i64, i64)>> {
        let time = now();
        // Often at first, as the picture waits for it.
        let every = if self.moving { 200 * MS } else { 5 * MS };
        if !self.playing || time - self.asked < every {
            return Ok(None);
        }
        self.asked = time;
        let head = i64::from(self.track.head()?);
        if let Some((frame, at)) = self.track.heard()?
            && frame > 0
            && at > self.started
        {
            // The first reports after a start can be nonsense: wait for two that agree.
            let time_of = |frames: i64| frames * 1_000_000_000 / i64::from(self.track.rate);
            let before = self.last.replace((frame, at));
            if before
                .is_some_and(|(old, then)| (time_of(frame - old) - (at - then)).abs() < 20 * MS)
            {
                let delay = at + time_of(head - frame) - time;
                DELAY.store(delay.clamp(0, 500 * MS), Ordering::Relaxed);
                return Ok(Some((nanos(self.time(frame)), at)));
            }
        }
        // Not known yet, or never: go by what the mixer has taken.
        self.moving |= head > self.head_at_start;
        let at = time + DELAY.load(Ordering::Relaxed);
        Ok(self.moving.then(|| (nanos(self.time(head)), at)))
    }
}

/// Everything that a seek throws away.
#[derive(Default)]
struct Work {
    codec: Option<(Codec, Format)>,
    /// Waits until the decoder is empty.
    next: Option<Unit>,
    end_sent: bool,
    codec_done: bool,
    output: Option<(i32, i32)>,
    speaker: Option<Speaker>,
    /// Decoded sound that isn't written yet.
    sound: Vec<u8>,
    taken: usize,
}

struct Orders {
    ended: bool,
    from: i64,
    playing: bool,
    volume: f32,
}

impl Work {
    /// Moves the sound one step on. True if there may be more to do at once.
    fn step(&mut self, orders: &Orders) -> Result<bool> {
        let fed = self.feed(orders.ended)?;
        let decoded = self.decode(orders.from)?;
        let wrote = self.write()?;
        if let Some(speaker) = &mut self.speaker {
            if speaker.volume != orders.volume {
                speaker.volume = orders.volume;
                speaker.track.set_volume(orders.volume)?;
            }
            speaker.play(orders.playing)?;
        }
        Ok(fed || decoded || wrote)
    }

    fn feed(&mut self, ended: bool) -> Result<bool> {
        match self.next.take() {
            Some(Unit::Format(format)) => match &self.codec {
                Some((_, now)) if *now == format => {}
                // Another kind of sound: first play what the old decoder still holds.
                Some(_) if !self.codec_done => {
                    self.next = Some(Unit::Format(format));
                    return self.send_end();
                }
                _ => {
                    self.codec = Some((Codec::audio(&format)?, format));
                    self.end_sent = false;
                    self.codec_done = false;
                }
            },
            Some(Unit::Sample(sample)) => {
                let Some((codec, _)) = &mut self.codec else {
                    return Ok(true); // There is no format yet, so it can't be played.
                };
                if !codec.queue(Some(&sample.data), nanos(sample.pts) / 1000)? {
                    self.next = Some(Unit::Sample(sample));
                    return Ok(false);
                }
            }
            None if ended => return self.send_end(),
            None => return Ok(false),
        }
        Ok(true)
    }

    fn send_end(&mut self) -> Result<bool> {
        match &mut self.codec {
            Some((codec, _)) if !self.end_sent => {
                self.end_sent = codec.queue(None, 0)?;
                Ok(self.end_sent)
            }
            Some(_) => Ok(false),
            None => {
                self.codec_done = true;
                Ok(false)
            }
        }
    }

    fn decode(&mut self, from: i64) -> Result<bool> {
        let Some((codec, _)) = &mut self.codec else {
            return Ok(false);
        };
        if self.taken < self.sound.len() || self.codec_done {
            return Ok(false);
        }
        self.sound.clear();
        self.taken = 0;
        // A change of rate or channels needs another track, after this one has played out.
        if let (Some(speaker), Some(output)) = (&mut self.speaker, self.output)
            && (speaker.track.rate, speaker.track.channels) != output
        {
            if !speaker.all_heard()? {
                return Ok(false);
            }
            self.speaker = None;
        }
        match codec.output(0)? {
            Output::Sound { rate, channels } => self.output = Some((rate, channels)),
            Output::None => return Ok(false),
            Output::Frame(frame) => {
                self.codec_done = frame.end;
                if let Some((rate, channels)) = self.output {
                    let sound = codec.sound(&frame);
                    let time = ticks(frame.time_us * 1000);
                    if self.speaker.is_none() && !sound.is_empty() {
                        self.speaker = Some(Speaker::new(rate, channels, time.max(from))?);
                    }
                    if let Some(speaker) = &self.speaker {
                        fit(speaker, sound, time, &mut self.sound);
                    }
                }
                codec.drop_frame(frame)?;
            }
        }
        Ok(true)
    }

    fn write(&mut self) -> Result<bool> {
        let (Some(speaker), true) = (&mut self.speaker, self.taken < self.sound.len()) else {
            return Ok(false);
        };
        let wrote = speaker.track.write(&mut self.sound[self.taken..])?;
        self.taken += wrote;
        speaker.written += (wrote / speaker.frame_bytes()) as i64;
        Ok(wrote > 0)
    }

    /// Whether the last sound was heard, after the end.
    fn finished(&mut self) -> Result<bool> {
        if !self.codec_done || self.next.is_some() || self.taken < self.sound.len() {
            return Ok(false);
        }
        let Some(speaker) = &mut self.speaker else {
            return Ok(true);
        };
        speaker.all_heard()
    }
}

/// Copies `sound`, which starts at `time`, so that it lands at the right place in the track: fills
/// a hole with silence and cuts what overlaps.
fn fit(speaker: &Speaker, sound: &[u8], time: i64, out: &mut Vec<u8>) {
    let off = time - speaker.time(speaker.written);
    let bytes = |ticks: i64| speaker.frames(ticks) as usize * speaker.frame_bytes();
    if off > EXACT {
        out.resize(bytes(off.min(LONGEST_HOLE)), 0);
        out.extend_from_slice(sound);
    } else if off < -EXACT || speaker.written == 0 {
        out.extend_from_slice(&sound[bytes(-off.min(0)).min(sound.len())..]);
    } else {
        out.extend_from_slice(sound);
    }
}

fn run(shared: &Shared) -> Result<()> {
    let mut work = Work::default();
    let mut round = 0;
    loop {
        let orders = {
            let mut state = shared.lock();
            if state.quit {
                return Ok(());
            }
            if state.round != round {
                round = state.round;
                drop(state);
                work = Work::default();
                continue;
            }
            if work.next.is_none() {
                work.next = state.queue.pop_front();
            }
            Orders {
                ended: state.ended && state.queue.is_empty(),
                from: state.from,
                playing: state.playing,
                volume: state.volume,
            }
        };
        let busy = work.step(&orders)?;
        let finished = !busy && orders.ended && work.finished()?;
        let heard = match &mut work.speaker {
            Some(speaker) => speaker.heard()?,
            None => None,
        };

        let mut state = shared.lock();
        if state.round != round {
            continue;
        }
        if let (Some((media, at)), true) = (heard, state.playing) {
            state.clock.heard(media, at);
        }
        state.finished = finished;
        // The track takes no more, or there is no more.
        state.primed |= work.taken < work.sound.len() && !busy || finished || work.codec_done;
        state.until = work.speaker.as_ref().map(|s| s.time(s.written));
        if !busy {
            let _ = shared
                .changed
                .wait_timeout(state, Duration::from_millis(10));
        }
    }
}
