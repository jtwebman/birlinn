//! The player: one thread that keeps the decoder fed and puts every frame on the screen in time.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use rune::Waker;
use rune::android::video_layer::{FocusChange, VideoLayer, VideoLayerClient};

use super::codec::{Codec, Decoded, Output};
use super::java::{Decoder, find_decoder, hurry, now, property};
use super::sound::Sound;
use crate::clock::{Clock, Pacer, nanos, ticks};
use crate::feed::{Fed, Feed};
use crate::load::Limits;
use crate::{Error, Format, Result, TICKS, Track, Unit};

const MS: i64 = 1_000_000;
/// Full HD. More than that is lost on old TVs, whose apps draw no larger either.
const LARGEST: (u32, u32) = (1920, 1080);
/// The network's speed, from one video to the next.
static SPEED: AtomicU64 = AtomicU64::new(0);
/// Unpacked video and sound to have at hand.
const AT_HAND: i64 = TICKS;
/// Seconds to have downloaded before the video starts, and before it goes on after running dry.
const START: f64 = 3.;
const RESUME: f64 = 6.;
/// Running dry: this little sound is left.
const DRY: i64 = TICKS * 150 / 1000;
/// How far ahead a frame goes to the screen, with the time to show it at.
const EARLY: i64 = 50 * MS;
/// A frame this late is skipped.
const LATE: i64 = 40 * MS;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// The first frame isn't there yet.
    Loading,
    Paused,
    Playing,
    Ended,
    /// Gave up waiting for the connection to come back. Open the video again to go on.
    Lost,
    Failed(String),
}

/// Counts since the video was opened.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub shown: u64,
    /// Skipped, as they came too late.
    pub late: u64,
    /// Times the video had to wait for the network.
    pub waits: u64,
    pub size: (u32, u32),
}

struct Control {
    // What the app wants.
    playing: bool,
    seek: Option<f64>,
    volume: f32,
    muted: bool,
    /// Another app wants to be heard over this one.
    ducked: bool,
    quit: bool,
    waker: Option<Waker>,
    window: Option<NonNull<c_void>>,
    pacer: Pacer,

    // What the thread reports.
    using: Option<NonNull<c_void>>,
    state: State,
    clock: Clock,
    /// Seconds. Counts while the clock stands.
    position: f64,
    duration: Option<f64>,
    seeking: bool,
    waiting: bool,
    stats: Stats,
}

// SAFETY: a window is a reference counted `ANativeWindow`, which any thread may use.
unsafe impl Send for Control {}

struct Shared {
    control: Mutex<Control>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Control> {
        self.control.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn change(&self, change: impl FnOnce(&mut Control)) {
        change(&mut self.lock());
        self.changed.notify_all();
    }

    fn wake_app(&self) {
        let waker = self.lock().waker.clone();
        if let Some(waker) = waker {
            waker();
        }
    }
}

impl VideoLayerClient for Shared {
    fn window(&self, window: Option<NonNull<c_void>>) {
        self.change(|control| control.window = window);
        // The old window may go as soon as this returns.
        let control = self.lock();
        let _ = self
            .changed
            .wait_timeout_while(control, Duration::from_secs(5), |control| {
                control.using.is_some() && control.using != window
            });
    }

    fn focus(&self, change: FocusChange) {
        self.change(|control| match change {
            FocusChange::Gained => control.ducked = false,
            FocusChange::Duck => control.ducked = true,
            FocusChange::Lost => control.playing = false,
        });
        self.wake_app();
    }

    fn refresh(&self, at: i64, rate: f32) {
        self.lock().pacer.refreshed(at, rate);
    }
}

/// Plays one video on Rune's video layer (see `rune::android::video_layer`). Starts paused, and
/// with sound. Dropping it stops the video; no method waits for anything.
pub struct Player(Arc<Shared>);

impl Player {
    /// `url` leads to an HLS playlist.
    pub fn new(url: &str) -> Self {
        let shared = Arc::new(Shared {
            control: Mutex::new(Control {
                playing: false,
                seek: None,
                volume: 1.,
                muted: property(c"debug.rune.mute") == Some(1), // For tests at night.
                ducked: false,
                quit: false,
                waker: None,
                window: None,
                pacer: Pacer::new(property(c"debug.rune.phase").unwrap_or(50)),
                using: None,
                state: State::Loading,
                clock: Clock::default(),
                position: 0.,
                duration: None,
                seeking: false,
                waiting: false,
                stats: Stats::default(),
            }),
            changed: Condvar::new(),
        });
        let thread = shared.clone();
        let url = url.to_owned();
        let started = std::thread::Builder::new()
            .name("rune-player".into())
            .spawn(move || {
                hurry(-8);
                let result = play(&thread, &url);
                thread.change(|control| {
                    control.using = None;
                    control.clock.stop();
                    if let Err(Error(why)) = result {
                        eprintln!("rune-player: {why}");
                        control.playing = false;
                        if control.state != State::Lost {
                            control.state = State::Failed(why);
                        }
                    }
                });
                thread.wake_app();
            });
        if let Err(error) = started {
            shared.lock().state = State::Failed(format!("no thread for the player: {error}"));
        }
        Self(shared)
    }

    /// Called when the state changes.
    pub fn set_waker(&self, waker: Waker) {
        self.0.change(|control| control.waker = Some(waker));
    }

    /// After the end it plays from the start.
    pub fn play(&self) {
        self.0.change(|control| {
            control.playing = true;
            if control.state == State::Ended {
                control.seek.get_or_insert(0.);
            }
        });
    }

    pub fn pause(&self) {
        self.0.change(|control| control.playing = false);
    }

    /// Seconds from the start.
    pub fn seek(&self, seconds: f64) {
        self.0.change(|control| {
            control.seek = Some(seconds.max(0.));
            control.seeking = true;
        });
    }

    /// From 0 to 1.
    pub fn set_volume(&self, volume: f32) {
        self.0
            .change(|control| control.volume = volume.clamp(0., 1.));
    }

    pub fn set_muted(&self, muted: bool) {
        self.0.change(|control| control.muted = muted);
    }

    pub fn state(&self) -> State {
        self.0.lock().state.clone()
    }

    /// Whether it plays, or will as soon as it can. Turns false by itself when another app takes
    /// over the sound.
    pub fn is_playing(&self) -> bool {
        self.0.lock().playing
    }

    /// Whether it wants to play but has to wait for the network.
    pub fn is_waiting(&self) -> bool {
        self.0.lock().waiting
    }

    pub fn is_seeking(&self) -> bool {
        self.0.lock().seeking
    }

    /// Seconds from the start.
    pub fn time(&self) -> f64 {
        let control = self.0.lock();
        control.seek.unwrap_or_else(|| {
            let time = match control.clock.media(now()) {
                Some(media) => media as f64 / 1e9,
                None => control.position,
            };
            time.clamp(0., control.duration.unwrap_or(f64::MAX))
        })
    }

    pub fn duration(&self) -> Option<f64> {
        self.0.lock().duration
    }

    pub fn stats(&self) -> Stats {
        self.0.lock().stats
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.0.change(|control| {
            control.quit = true;
            control.waker = None;
        });
    }
}

struct Run<'a> {
    shared: &'a Shared,
    layer: VideoLayer,
    decoder: Decoder,
    feed: Feed,
    sound: Sound,
    window: Option<NonNull<c_void>>,
    codec: Option<Codec>,
    /// It was in use when the window went away.
    lost_decoder: bool,
    /// The video size the decoder gets now.
    size: (u32, u32),
    /// The decoder must play out before it can take the next format.
    draining: bool,
    video: VecDeque<Unit>,
    /// Decoded, but not due yet.
    frame: Option<Decoded>,
    /// Frames before this aren't shown, in ticks.
    from: i64,
    /// A frame of the current position is on the screen.
    shown: bool,
    last_shown: i64,
    video_ended: bool,
    /// Sound came since the last seek.
    has_sound: bool,
    fed: Fed,
    running: bool,
    ended: bool,
    /// The clock of a video without sound.
    own: Clock,
    has_focus: bool,
    /// Seconds to have downloaded before the video goes on.
    wanted: f64,
    stats: Stats,
    /// When to log next, if `debug.rune.player` is set.
    log_at: Option<i64>,
}

fn play(shared: &Arc<Shared>, url: &str) -> Result<()> {
    let decoder = find_decoder(LARGEST)?;
    eprintln!("rune-player: {decoder:?}");
    let feed = Feed::new(
        url,
        Limits {
            max_size: decoder.largest,
            max_buffer_bytes: 16 << 20,
            ahead_seconds: 30.,
            speed: Some(&SPEED),
            patience: Duration::from_secs(45),
        },
    )?;
    let layer = VideoLayer::claim(shared.clone())
        .ok_or_else(|| Error("this app has no video layer".into()))?;
    let mut run = Run {
        shared,
        layer,
        decoder,
        feed,
        sound: Sound::new(1.),
        window: None,
        codec: None,
        lost_decoder: false,
        size: (0, 0),
        draining: false,
        video: VecDeque::new(),
        frame: None,
        from: 0,
        shown: false,
        last_shown: 0,
        video_ended: false,
        has_sound: false,
        fed: Fed::Waiting,
        running: false,
        ended: false,
        own: Clock::default(),
        has_focus: false,
        wanted: START,
        stats: Stats::default(),
        log_at: (property(c"debug.rune.player") == Some(1)).then_some(0),
    };
    let result = run.play();
    let lost = run.feed.lost();
    // First the decoder, then the window it draws in.
    run.codec = None;
    shared.change(|control| {
        control.using = None;
        if lost {
            control.state = State::Lost;
        }
    });
    result
}

impl Run<'_> {
    fn play(&mut self) -> Result<()> {
        let mut last_retry: Option<Instant> = None;
        loop {
            match self.step() {
                Ok(true) => {}
                Ok(false) => return Ok(()),
                Err(error) => {
                    // Another app can take the decoder or the speakers away. Try once more.
                    let again = !self.feed.failed()
                        && last_retry.is_none_or(|at| at.elapsed() > Duration::from_secs(10));
                    if !again {
                        return Err(error);
                    }
                    eprintln!("rune-player: starting again: {error}");
                    last_retry = Some(Instant::now());
                    let at = self.position();
                    self.sound = Sound::new(1.);
                    self.codec = None;
                    self.restart(at);
                }
            }
        }
    }

    /// False when the player is gone.
    fn step(&mut self) -> Result<bool> {
        let (window, seek, wants, volume) = {
            let mut control = self.shared.lock();
            if control.quit {
                return Ok(false);
            }
            let volume = if control.muted { 0. } else { control.volume };
            let volume = if control.ducked { volume * 0.2 } else { volume };
            let window = control.window;
            (window, control.seek.take(), control.playing, volume)
        };
        if window != self.window {
            self.change_window(window);
        }
        if let Some(seconds) = seek {
            let end = self.feed.duration().unwrap_or(f64::MAX);
            let at = (seconds.min(end) * TICKS as f64) as i64;
            self.wanted = START;
            self.restart(at);
        }
        self.sound.set_volume(volume);
        self.fill()?;
        let mut busy = self.decode()?;
        let heard = self.sound.heard()?;
        let clock = if self.has_sound {
            heard.clock
        } else {
            self.own
        };
        busy |= self.show(&clock)?;
        let sound_ended = heard.finished || !self.has_sound;
        if self.video_ended && self.frame.is_none() && sound_ended && !self.ended {
            self.ended = true;
            self.shared.lock().playing = false;
        }
        let ready = heard.primed || !self.has_sound;
        self.start_or_stop(wants && !self.ended, ready, &clock);
        self.report(&clock);
        if self.log_at.is_some_and(|at| at < now()) {
            self.log_at = Some(now() + 2000 * MS);
            eprintln!(
                "rune-player: at {:.2}, loaded {:.1?}, {} frames queued, {:?}, running {}",
                self.position() as f64 / TICKS as f64,
                self.feed.loaded_until(),
                self.video.len(),
                self.stats,
                self.running,
            );
        }
        if !busy {
            self.wait(&clock);
        }
        Ok(true)
    }

    /// The current time in ticks.
    fn position(&self) -> i64 {
        (self.shared.lock().position * TICKS as f64) as i64
    }

    fn change_window(&mut self, window: Option<NonNull<c_void>>) {
        self.halt();
        let had_decoder = self.codec.take().is_some();
        self.lost_decoder |= had_decoder;
        self.frame = None;
        self.window = window;
        self.shared.change(|control| control.using = window);
        if window.is_some() && std::mem::take(&mut self.lost_decoder) {
            // The next decoder has to start at a key frame.
            self.restart(self.position());
        }
    }

    fn restart(&mut self, at: i64) {
        self.halt();
        self.feed.seek(at);
        self.sound.restart(at);
        self.video.clear();
        self.frame = None;
        if self
            .codec
            .as_mut()
            .is_some_and(|codec| codec.flush().is_err())
        {
            self.codec = None;
        }
        self.draining = false;
        self.from = at;
        self.shown = false;
        self.video_ended = false;
        self.has_sound = false;
        self.fed = Fed::Waiting;
        self.ended = false;
        let mut control = self.shared.lock();
        control.clock.stop();
        control.position = at as f64 / TICKS as f64;
    }

    fn halt(&mut self) {
        self.running = false;
        self.sound.set_playing(false);
        self.own.stop();
        self.shared.lock().pacer.restart();
    }

    /// Unpacks more when less than a second of video or sound is at hand.
    fn fill(&mut self) -> Result<()> {
        loop {
            if !self.is_low() {
                return Ok(());
            }
            let mut units = Vec::new();
            self.fed = self.feed.pull(&mut units)?;
            for unit in units {
                self.take(unit);
            }
            match self.fed {
                Fed::Units => {}
                Fed::Waiting => return Ok(()),
                Fed::Ended => {
                    self.sound.end();
                    return Ok(());
                }
            }
        }
    }

    fn is_low(&self) -> bool {
        if self.fed == Fed::Ended {
            return false;
        }
        let mut times = self.video.iter().filter_map(|unit| match unit {
            Unit::Sample(sample) => Some(sample.pts),
            Unit::Format(_) => None,
        });
        let first = times.next();
        let last = times.next_back().or(first);
        let video = match (first, last) {
            (Some(first), Some(last)) => last - first,
            _ => 0,
        };
        // After a seek, all frames up to the wanted one are there first: see `take`.
        if video < AT_HAND || last < Some(self.from) {
            return true;
        }
        let now = self.position().max(self.from);
        self.has_sound && self.sound.until().is_none_or(|end| end - now < AT_HAND)
    }

    fn take(&mut self, unit: Unit) {
        let track = match &unit {
            Unit::Sample(sample) => sample.track,
            Unit::Format(Format::Video { .. }) => Track::Video,
            Unit::Format(Format::Audio { .. }) => Track::Audio,
        };
        if track == Track::Audio {
            self.has_sound = true;
            return self.sound.push(unit);
        }
        if let Unit::Sample(sample) = &unit
            && sample.key
            && sample.pts <= self.from
            && !self.shown
        {
            // Decoding can start here, so nothing before it is needed.
            self.video.retain(|unit| matches!(unit, Unit::Format(_)));
        }
        self.video.push_back(unit);
    }

    /// Feeds the decoder and takes what it has ready.
    fn decode(&mut self) -> Result<bool> {
        let Some(window) = self.window else {
            return Ok(false);
        };
        let reached = self.video.iter().any(|unit| match unit {
            Unit::Sample(sample) => sample.pts >= self.from,
            Unit::Format(_) => false,
        });
        if !self.shown && !reached && self.fed != Fed::Ended {
            return Ok(false);
        }
        let mut busy = false;
        loop {
            match self.video.front() {
                Some(Unit::Format(format)) => {
                    let Format::Video { width, height, .. } = format else {
                        self.video.pop_front();
                        continue;
                    };
                    let size = (*width, *height);
                    if self.codec.is_some() && size != self.size && !self.decoder.adaptive {
                        // It gets a new decoder, once this one has played out.
                        if !self.draining {
                            self.draining = self.end_decoder()?;
                        }
                        break;
                    }
                    if self.codec.is_none() {
                        let (name, largest) = (&self.decoder.name, self.decoder.largest);
                        self.codec = Some(Codec::video(name, format, largest, window)?);
                    }
                    self.size = size;
                    self.stats.size = size;
                    self.layer.resize(size.0, size.1);
                    self.video.pop_front();
                }
                Some(Unit::Sample(sample)) => {
                    let Some(codec) = &mut self.codec else {
                        // The decoder went away between two key frames.
                        self.restart(self.position());
                        return Ok(true);
                    };
                    if !codec.queue(Some(&sample.data), nanos(sample.pts) / 1000)? {
                        break;
                    }
                    self.video.pop_front();
                }
                None => {
                    if self.fed == Fed::Ended && !self.draining && !self.video_ended {
                        self.draining = self.end_decoder()?;
                    }
                    break;
                }
            }
            busy = true;
        }
        if self.frame.is_none()
            && let Some(codec) = &mut self.codec
            && let Output::Frame(frame) = codec.output(0)?
        {
            busy = true;
            if frame.end {
                codec.drop_frame(frame)?;
                self.draining = false;
                self.codec = None;
                self.video_ended = self.video.is_empty();
            } else {
                self.frame = Some(frame);
            }
        }
        Ok(busy)
    }

    /// True once the decoder knows that nothing more comes.
    fn end_decoder(&mut self) -> Result<bool> {
        match &mut self.codec {
            Some(codec) => codec.queue(None, 0),
            None => {
                self.video_ended = true;
                Ok(true)
            }
        }
    }

    /// Passes the decoded frame to the screen, or skips it, when it is time.
    fn show(&mut self, clock: &Clock) -> Result<bool> {
        let (Some(frame), Some(codec)) = (self.frame, &mut self.codec) else {
            return Ok(false);
        };
        let time = frame.time_us * 1000;
        // Rounding to microseconds must not cost the frame at `from` itself.
        if time + MS < nanos(self.from) {
            self.frame = None;
            codec.drop_frame(frame)?;
            return Ok(true);
        }
        let now = now();
        let at = if !self.shown {
            now
        } else {
            let Some(due) = clock.due(time).filter(|_| self.running) else {
                return Ok(false);
            };
            if due - now > EARLY {
                return Ok(false);
            }
            // Show at least a few frames a second, however late.
            if now - due > LATE && now - self.last_shown < 250 * MS {
                self.stats.late += 1;
                self.frame = None;
                codec.drop_frame(frame)?;
                return Ok(true);
            }
            self.shared.lock().pacer.pace(time, due)
        };
        self.frame = None;
        codec.show_at(frame, at)?;
        self.stats.shown += 1;
        self.last_shown = now;
        self.shown = true;
        Ok(true)
    }

    fn start_or_stop(&mut self, wants: bool, ready: bool, clock: &Clock) {
        if wants != self.has_focus {
            self.has_focus = wants && self.layer.request_focus();
            if !wants {
                self.layer.abandon_focus();
            } else if !self.has_focus {
                self.shared.lock().playing = false;
                return self.shared.wake_app();
            }
            self.layer.set_playing(wants);
        }
        let position = self.position();
        let loaded = self.feed.loaded_until();
        let ahead = loaded.map_or(f64::MAX, |end| end - position as f64 / TICKS as f64);
        if self.running {
            let time = clock.media(now()).map(ticks);
            let dry = self.fed == Fed::Waiting
                && if self.has_sound {
                    let left = self.sound.until().zip(time).map(|(end, now)| end - now);
                    left.is_some_and(|left| left < DRY)
                } else {
                    self.video.is_empty() && self.frame.is_none()
                };
            if dry {
                self.stats.waits += 1;
                self.wanted = RESUME;
            }
            if dry || !wants || self.window.is_none() {
                if let Some(time) = time {
                    self.shared.lock().position = time as f64 / TICKS as f64;
                }
                self.halt();
            }
        } else if wants && self.window.is_some() && self.shown && ready && ahead >= self.wanted {
            self.running = true;
            if self.has_sound {
                self.sound.set_playing(true);
            } else {
                self.own.heard(nanos(position), now());
            }
        }
    }

    fn report(&mut self, clock: &Clock) {
        let duration = self.feed.duration();
        let mut control = self.shared.lock();
        let state = if self.ended {
            State::Ended
        } else if !self.shown && control.state == State::Loading {
            State::Loading
        } else if control.playing {
            State::Playing
        } else {
            State::Paused
        };
        let seeking = control.seek.is_some() || !self.shown && !self.ended;
        let waiting = control.playing && !self.running && !self.ended;
        let changed = (&state, seeking, waiting, duration)
            != (
                &control.state,
                control.seeking,
                control.waiting,
                control.duration,
            );
        control.state = state;
        control.seeking = seeking;
        control.waiting = waiting;
        control.duration = duration;
        control.stats = self.stats;
        control.clock = if self.running {
            *clock
        } else {
            Clock::default()
        };
        if let Some(media) = control.clock.media(now()) {
            control.position = media as f64 / 1e9;
        }
        if self.ended {
            control.position = duration.unwrap_or(control.position);
        }
        drop(control);
        if changed {
            self.shared.wake_app();
        }
    }

    /// Nothing to do: sleep until the next frame is due or the app wants something.
    fn wait(&mut self, clock: &Clock) {
        let due = self.frame.and_then(|frame| clock.due(frame.time_us * 1000));
        let nap = match due {
            Some(due) if self.running => (due - EARLY - now()).clamp(MS, 10 * MS),
            _ if self.running || !self.shown => 5 * MS,
            _ => 30 * MS,
        };
        let control = self.shared.lock();
        if control.quit || control.seek.is_some() || control.window != self.window {
            return;
        }
        let nap = Duration::from_nanos(nap as u64);
        let _ = self.shared.changed.wait_timeout(control, nap);
    }
}
