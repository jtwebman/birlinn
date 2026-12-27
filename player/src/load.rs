//! Downloads segments ahead of playback, and picks their quality.
//!
//! One thread does all the downloads, in order. It shares a queue of finished segments with
//! the player, and stops downloading while the queue is long enough.
//!
//! It never hammers a server: it tries again only a few times with growing waits, waits as long
//! as the server asks for, and doesn't start a download for each of many quick seeks.

use std::collections::VecDeque;
use std::fmt;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ureq::Agent;
use ureq::http::{HeaderMap, Uri};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::hls::{self, Media, Playlist, Variant};
use crate::{Error, Result};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the server may stay silent.
const READ_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_REDIRECTS: usize = 5;
/// How often to try again after a problem that may pass, and after one that likely won't.
const MANY_RETRIES: u32 = 3;
const ONE_RETRY: u32 = 1;
/// Without a connection: the time between two rounds of tries. Doubles with each round.
const FIRST_LOST_WAIT: Duration = Duration::from_secs(4);
const MAX_LOST_WAIT: Duration = Duration::from_secs(16);
/// Doubles with each try.
const FIRST_RETRY_WAIT: Duration = Duration::from_secs(1);
/// How many variants may fail in a row before the video does.
const MAX_FAILURES: u32 = 3;
/// If a busy server asks for a longer wait than this, the video fails.
const MAX_BUSY_WAIT: Duration = Duration::from_secs(30);
/// Seeks that follow each other faster than this are quick.
const QUICK_SEEK: Duration = Duration::from_secs(1);
/// How long to wait for the next one of a row of quick seeks. Grows with each one, up to 4 times.
const SETTLE: Duration = Duration::from_millis(150);
/// A larger file than this can't be right, and could use up the memory.
const MAX_FILE_BYTES: usize = 64 << 20;
/// A quality that failed is left alone for this long.
const FAILED_FOR: Duration = Duration::from_secs(60);
/// Qualities may round their durations differently, so look a little past the last segment.
const ROUNDING: f64 = 0.2;

#[derive(Clone, Debug)]
pub struct Limits {
    /// The largest picture the device can play.
    pub max_size: (u32, u32),
    /// How much to hold in finished segments. One segment may be larger than this.
    pub max_buffer_bytes: usize,
    /// How far to download ahead of what the player has taken.
    pub ahead_seconds: f64,
    /// Where to keep the measured speed from one video to the next, in bits per second. 0 at
    /// first. Without it, every video starts as if nothing was known.
    pub speed: Option<&'static AtomicU64>,
    /// Without a connection: how long to keep trying after the last finished segment was taken.
    pub patience: Duration,
}

/// A finished download.
#[derive(Clone, PartialEq)]
pub struct LoadedSegment {
    pub data: Arc<Vec<u8>>,
    /// Its place in the playlist.
    pub index: usize,
    /// Seconds from the start of the video.
    pub start: f64,
    /// In seconds.
    pub duration: f64,
    /// The timestamps or the format may jump before this segment.
    pub discontinuity: bool,
    /// Tells the qualities of a video apart.
    pub variant: usize,
    /// The size of the picture, if the playlist says.
    pub size: Option<(u32, u32)>,
}

impl fmt::Debug for LoadedSegment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoadedSegment")
            .field("bytes", &self.data.len())
            .field("index", &self.index)
            .field("start", &self.start)
            .field("duration", &self.duration)
            .field("discontinuity", &self.discontinuity)
            .field("variant", &self.variant)
            .field("size", &self.size)
            .finish()
    }
}

/// What [`Loader::next`] found.
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    Segment(LoadedSegment),
    /// Nothing is finished yet.
    Waiting,
    /// The video is over.
    Ended,
    /// The connection is gone, and stayed gone. Seek to try again.
    Lost(Error),
    /// Nothing more will come, unless the player seeks to try again.
    Failed(Error),
}

/// Downloads a video. Dropping it stops the downloads.
pub struct Loader {
    shared: Arc<Shared>,
    patience: Duration,
    /// How much of what the player took stays in memory.
    keep_bytes: usize,
}

impl fmt::Debug for Loader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Loader").finish_non_exhaustive()
    }
}

impl Loader {
    /// Starts to download the video of a master or media playlist, from a time in seconds.
    pub fn new(url: &str, limits: Limits, start: f64) -> Result<Loader> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                ready: VecDeque::new(),
                taken: VecDeque::new(),
                until: start,
                duration: None,
                dry_since: None,
                trouble: None,
                finish: None,
                wanted: Some(start),
                closed: false,
                agent: new_agent(),
                downloading: false,
                last_seek: None,
                quick_seeks: 0,
                blocked_until: None,
            }),
            changed: Condvar::new(),
        });
        let patience = limits.patience;
        let keep_bytes = limits.max_buffer_bytes / 2;
        let known = limits
            .speed
            .map_or(0, |speed| speed.load(Ordering::Relaxed));
        let mut worker = Worker {
            shared: shared.clone(),
            limits,
            url: url.into(),
            variants: Vec::new(),
            media: Vec::new(),
            failed: Vec::new(),
            failures: 0,
            current: None,
            time: start,
            speed: if known > 0 { known as f64 } else { BOLD_GUESS },
            measured: false,
            began: None,
            switched: None,
            downs: 0,
        };
        thread::Builder::new()
            .name("video download".into())
            .spawn(move || worker.run())
            .map_err(|_| Error("The download thread could not start".into()))?;
        Ok(Loader {
            shared,
            patience,
            keep_bytes,
        })
    }

    /// Takes the next segment, and waits for it up to `timeout`.
    pub fn next(&self, timeout: Duration) -> Next {
        let state = self.shared.lock();
        let (mut state, _) = self
            .shared
            .changed
            .wait_timeout_while(state, timeout, |s| s.ready.is_empty() && s.finish.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(segment) = state.ready.pop_front() {
            state.taken.push_back(segment.clone());
            let mut bytes: usize = state.taken.iter().map(|s| s.data.len()).sum();
            while bytes > self.keep_bytes
                && let Some(oldest) = state.taken.pop_front()
            {
                bytes -= oldest.data.len();
            }
            self.shared.changed.notify_all();
            return Next::Segment(segment);
        }
        if let Some(finish) = &state.finish {
            return finish.clone();
        }
        state.dry_since.get_or_insert_with(Instant::now);
        // The thread may still wait for a silent server.
        match &state.trouble {
            Some(error) if state.dry_for() > self.patience.max(Duration::from_secs(1)) => {
                Next::Lost(error.clone())
            }
            _ => Next::Waiting,
        }
    }

    /// Goes on from the segment that holds a time in seconds. If that one is still here, nothing is
    /// downloaded again. Else all segments are dropped, and the download that is going on.
    pub fn seek(&self, seconds: f64) {
        let mut state = self.shared.lock();
        let holds = |s: &LoadedSegment| s.start <= seconds && seconds < s.start + s.duration;
        if !matches!(state.finish, Some(Next::Failed(_) | Next::Lost(_))) {
            if let Some(index) = state.ready.iter().position(holds) {
                let skipped: Vec<_> = state.ready.drain(..index).collect();
                state.taken.extend(skipped);
                self.shared.changed.notify_all();
                return;
            }
            if let Some(index) = state.taken.iter().position(holds) {
                let mut again = state.taken.split_off(index);
                again.append(&mut state.ready);
                state.ready = again;
                state.dry_since = None;
                self.shared.changed.notify_all();
                return;
            }
        }
        state.taken.clear();
        let is_quick = state
            .last_seek
            .is_some_and(|time| time.elapsed() < QUICK_SEEK);
        state.quick_seeks = if is_quick { state.quick_seeks + 1 } else { 0 };
        state.last_seek = Some(Instant::now());
        state.ready.clear();
        state.until = seconds;
        state.finish = None;
        state.dry_since = None;
        state.trouble = None;
        state.wanted = Some(seconds);
        if state.downloading {
            // Closes the connection. The thread may be waiting for a silent server.
            state.downloading = false;
            std::mem::replace(&mut state.agent, new_agent()).shutdown();
        }
        self.shared.changed.notify_all();
    }

    /// The time in seconds up to which everything since the start or the last seek is downloaded.
    pub fn buffered_until(&self) -> f64 {
        self.shared.lock().until
    }

    /// The length of the video in seconds, once it is known.
    pub fn duration(&self) -> Option<f64> {
        self.shared.lock().duration
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.closed = true;
        state.ready.clear();
        state.taken.clear();
        state.agent.clone().shutdown();
        self.shared.changed.notify_all();
    }
}

fn new_agent() -> Agent {
    // Not aws-lc-rs: it can block for many seconds at first use on the old kernels of Fire OS.
    #[expect(deprecated, reason = "only as it has no post-quantum key exchange")]
    static CRYPTO: LazyLock<Arc<rustls::crypto::CryptoProvider>> =
        LazyLock::new(|| Arc::new(rustls::crypto::ring::default_provider()));
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(CRYPTO.clone())
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .proxy(None)
        .http_status_as_error(false)
        // Worker::open follows redirects itself, to check where they lead.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_resolve(Some(CONNECT_TIMEOUT))
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_per_read(Some(READ_TIMEOUT))
        .timeout_per_write(Some(READ_TIMEOUT))
        .build()
        .new_agent()
}

/// What the player and the download thread share.
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    ready: VecDeque<LoadedSegment>,
    /// The last segments that the player took, right before the ready ones. For a short rewind.
    taken: VecDeque<LoadedSegment>,
    until: f64,
    duration: Option<f64>,
    /// When the player first asked for a segment that wasn't there.
    dry_since: Option<Instant>,
    /// What went wrong with the connection since the last finished segment.
    trouble: Option<Error>,
    /// `Ended` or `Failed`, once the thread has nothing more to do.
    finish: Option<Next>,
    /// Where the player wants to go on, until the thread has noticed.
    wanted: Option<f64>,
    closed: bool,
    agent: Agent,
    downloading: bool,
    last_seek: Option<Instant>,
    /// How many quick seeks came in a row, after the first.
    quick_seeks: u32,
    /// Until when the server asked to be left alone.
    blocked_until: Option<Instant>,
}

impl State {
    /// How long the player has been waiting for a segment.
    fn dry_for(&self) -> Duration {
        self.dry_since
            .map_or(Duration::ZERO, |since| since.elapsed())
    }

    /// True if the thread has to stop what it does.
    fn is_stale(&self) -> bool {
        self.closed || self.wanted.is_some()
    }

    fn ready_seconds(&self) -> f64 {
        self.ready.iter().map(|segment| segment.duration).sum()
    }

    fn has_room(&self, bytes: usize, limits: &Limits) -> bool {
        let ready: usize = self.ready.iter().map(|segment| segment.data.len()).sum();
        self.ready.is_empty() || ready.saturating_add(bytes) <= limits.max_buffer_bytes
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Locks the state for the thread, unless it has to stop what it does.
    fn lock_current(&self) -> Attempt<MutexGuard<'_, State>> {
        let state = self.lock();
        if state.is_stale() {
            Err(Problem::Stale)
        } else {
            Ok(state)
        }
    }

    /// Waits until the player has taken enough. Returns whether that took any time.
    fn wait_until(&self, enough: impl Fn(&State) -> bool) -> Attempt<bool> {
        let mut state = self.lock_current()?;
        let mut waited = false;
        while !enough(&state) {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
            if state.is_stale() {
                return Err(Problem::Stale);
            }
            waited = true;
        }
        Ok(waited)
    }

    fn pause(&self, time: Duration) -> Attempt<()> {
        let state = self.lock_current()?;
        let (state, _) = self
            .changed
            .wait_timeout_while(state, time, |state| !state.is_stale())
            .unwrap_or_else(PoisonError::into_inner);
        if state.is_stale() {
            Err(Problem::Stale)
        } else {
            Ok(())
        }
    }
}

/// Why the thread could not finish something.
enum Problem {
    /// The player wants to go on elsewhere, or is gone.
    Stale,
    /// The download is so slow that this other variant would be there sooner.
    TooSlow {
        better: usize,
        speed: f64,
    },
    Failed {
        error: Error,
        retries: u32,
    },
    /// The server has too much to do, and asks to be left alone for this long.
    Busy(Duration),
}

type Attempt<T> = std::result::Result<T, Problem>;

fn failed(text: &str, retries: u32) -> Problem {
    Problem::Failed {
        error: Error(text.into()),
        retries,
    }
}

/// Something to download.
struct Request<'a> {
    url: &'a str,
    /// The first byte and the number of bytes.
    byte_range: Option<(u64, u64)>,
    /// The variant and duration of a segment. `None` for a playlist.
    segment: Option<(usize, f64)>,
}

struct Download {
    /// Where it came from in the end.
    url: String,
    data: Vec<u8>,
    /// In bits per second, if it can be told.
    speed: Option<f64>,
}

/// The download thread.
struct Worker {
    shared: Arc<Shared>,
    limits: Limits,
    url: String,
    /// The qualities that this device can play. Empty until the first playlist is there.
    variants: Vec<Variant>,
    /// The playlist of each variant, once it was needed.
    media: Vec<Option<Media>>,
    /// When each variant failed.
    failed: Vec<Option<Instant>>,
    /// How many variants failed since the last finished segment.
    failures: u32,
    current: Option<usize>,
    /// Where to go on, in seconds.
    time: f64,
    /// The measured speed in bits per second.
    speed: f64,
    /// Whether `speed` comes from a finished segment of this video.
    measured: bool,
    /// When the first segment since the start or a seek was there, and where it starts.
    began: Option<(Instant, f64)>,
    /// When the quality last changed.
    switched: Option<Instant>,
    /// How often the quality went down.
    downs: u32,
}

impl Worker {
    fn run(&mut self) {
        loop {
            let mut state = self.shared.lock();
            while !state.is_stale() {
                state = self
                    .shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            if state.closed {
                return;
            }
            let start = state.wanted.take().unwrap_or_default();
            let quick_seeks = state.quick_seeks;
            drop(state);
            if quick_seeks > 0 && self.shared.pause(SETTLE * quick_seeks.min(4)).is_err() {
                continue;
            }

            self.time = start;
            self.began = None;
            let finish = match self.download() {
                Ok(()) => Next::Ended,
                Err(Problem::Failed { error, retries }) if retries >= MANY_RETRIES => {
                    log::warn!("The connection was lost: {error}");
                    Next::Lost(error)
                }
                Err(Problem::Failed { error, .. }) => {
                    log::warn!("The video stopped loading: {error}");
                    Next::Failed(error)
                }
                Err(Problem::Busy(_)) => {
                    log::warn!("The video stopped loading: the server is too busy");
                    Next::Failed(Error("The server is too busy".into()))
                }
                Err(Problem::Stale | Problem::TooSlow { .. }) => continue,
            };
            if let Ok(mut state) = self.shared.lock_current() {
                state.finish = Some(finish);
                self.shared.changed.notify_all();
            }
        }
    }

    /// Downloads up to the end of the video. Keeps trying for a while if the connection is lost,
    /// as it may be back before the player has shown all it has.
    fn download(&mut self) -> Attempt<()> {
        let mut wait = FIRST_LOST_WAIT;
        loop {
            let place = self.time;
            let problem = match self.download_on() {
                Err(problem @ Problem::Failed { retries, .. }) if retries >= MANY_RETRIES => {
                    problem
                }
                result => return result,
            };
            if self.time > place {
                wait = FIRST_LOST_WAIT;
            }
            if self.shared.lock_current()?.dry_for() + wait > self.limits.patience {
                return Err(problem);
            }
            self.shared.pause(wait)?;
            wait = (wait * 2).min(MAX_LOST_WAIT);
        }
    }

    /// Downloads segments from `self.time` up to the end of the video.
    fn download_on(&mut self) -> Attempt<()> {
        self.load_variants()?;
        self.failed.fill(None);
        self.failures = 0;
        // The variant and index of the segment before.
        let mut last: Option<(usize, usize)> = None;
        loop {
            let ahead = self.limits.ahead_seconds;
            self.shared
                .wait_until(|s| s.ready.is_empty() || s.ready_seconds() < ahead)?;
            let Some(variant) = self.pick()? else {
                return Err(failed("The video has no quality to play", 0));
            };
            let time = self.time;
            let media = match self.load_media(variant) {
                Ok(media) => media,
                Err(problem) => {
                    self.leave(variant, problem)?;
                    continue;
                }
            };
            let index = match last {
                Some((before, index)) if before == variant => Some(index + 1),
                _ => media.segment_at(time),
            };
            let Some(index) = index else { return Ok(()) };
            let Some(segment) = media.segments.get(index).cloned() else {
                return Ok(());
            };

            let Variant {
                bandwidth, size, ..
            } = self.variants[variant];
            let bytes = (bandwidth as f64 / 8.0 * segment.duration) as usize;
            self.shared
                .wait_until(|state| state.has_room(bytes, &self.limits))?;
            let request = Request {
                url: &segment.url,
                byte_range: segment.byte_range,
                segment: Some((variant, segment.duration)),
            };
            match self.fetch(&request) {
                Ok(download) => {
                    self.finished(download.speed);
                    self.began.get_or_insert((Instant::now(), segment.start));
                    self.time = segment.end() + ROUNDING;
                    last = Some((variant, index));
                    let mut state = self.shared.lock_current()?;
                    state.until = segment.end();
                    state.dry_since = None;
                    state.trouble = None;
                    state.ready.push_back(LoadedSegment {
                        data: Arc::new(download.data),
                        index,
                        start: segment.start,
                        duration: segment.duration,
                        discontinuity: segment.discontinuity,
                        variant,
                        size,
                    });
                    self.shared.changed.notify_all();
                }
                Err(Problem::TooSlow { better, speed }) => {
                    self.speed = speed;
                    if self.measured {
                        self.switch_to(better);
                    } else {
                        // Nothing was shown yet, so this is only a better start. The next one is
                        // judged the same way: a slow connection often begins with a quick burst.
                        let (from, to) = (
                            self.variants[variant].bandwidth,
                            self.variants[better].bandwidth,
                        );
                        let (from, to, speed) = (from / 1000, to / 1000, speed / 1e3);
                        log::info!(
                            "Starts at {to}, not {from} kbit/s, at a speed of {speed:.0} kbit/s"
                        );
                        self.current = Some(better);
                    }
                }
                Err(problem) => self.leave(variant, problem)?,
            }
        }
    }

    /// Loads the list of qualities, and keeps those that the device can play.
    fn load_variants(&mut self) -> Attempt<()> {
        if !self.variants.is_empty() {
            return Ok(());
        }
        let (width, height) = self.limits.max_size;
        let fits = |v: &Variant| v.size.is_some_and(|(w, h)| w <= width && h <= height);
        match self.fetch_playlist(&self.url)? {
            Playlist::Master(mut variants) => {
                if variants.iter().any(fits) {
                    variants.retain(fits);
                } else {
                    variants.retain(|variant| variant.size.is_none());
                }
                if variants.is_empty() {
                    return Err(failed("Every quality of the video is too large", 0));
                }
                self.media = vec![None; variants.len()];
                self.variants = variants;
            }
            Playlist::Media(media) => {
                self.shared.lock_current()?.duration = Some(media.duration());
                self.media = vec![Some(media)];
                self.variants = vec![Variant {
                    url: self.url.clone(),
                    bandwidth: 0,
                    size: None,
                    codecs: String::new(),
                    frame_rate: None,
                }];
            }
        }
        self.failed = vec![None; self.variants.len()];
        Ok(())
    }

    /// The segments of a variant. Downloads the list the first time.
    fn load_media(&mut self, variant: usize) -> Attempt<&Media> {
        let media = match self.media[variant].take() {
            Some(media) => media,
            None => match self.fetch_playlist(&self.variants[variant].url)? {
                Playlist::Media(media) => media,
                Playlist::Master(_) => return Err(failed("The video's playlists are mixed up", 0)),
            },
        };
        self.shared.lock_current()?.duration = Some(media.duration());
        Ok(self.media[variant].insert(media))
    }

    fn fetch_playlist(&self, url: &str) -> Attempt<Playlist> {
        let download = self.fetch(&Request {
            url,
            byte_range: None,
            segment: None,
        })?;
        hls::parse(&String::from_utf8_lossy(&download.data), &download.url)
            .map_err(|error| Problem::Failed { error, retries: 0 })
    }

    /// Picks the variant for the next segment. `None` if all have failed.
    fn pick(&mut self) -> Attempt<Option<usize>> {
        let longest = match self
            .current
            .and_then(|current| self.media[current].as_ref())
        {
            Some(media) => media
                .segments
                .iter()
                .map(|s| s.duration)
                .fold(0.1, f64::max),
            None => 6.0,
        };
        let now = Situation {
            current: self.current,
            speed: self.speed,
            most: most(self.limits.max_buffer_bytes, longest),
            buffered: self.shared.lock_current()?.ready_seconds(),
            // The player takes the first segments at once, so the buffer says little at the start.
            segments_ahead: self.began.map_or(0.0, |(since, from)| {
                (self.time - from - since.elapsed().as_secs_f64()) / longest
            }),
            healthy: f64::min(HEALTHY_BUFFER, self.limits.ahead_seconds / 2.0),
            since_switch: self.switched.map(|time| time.elapsed().as_secs_f64()),
            downs: self.downs,
        };
        let choice = choose(&self.qualities(), &now);
        if let Some(variant) = choice {
            self.switch_to(variant);
        }
        Ok(choice)
    }

    fn qualities(&self) -> Vec<Quality> {
        let failed = self.failed.iter().map(Option::is_some);
        let bandwidths = self.variants.iter().map(|variant| variant.bandwidth as f64);
        bandwidths
            .zip(failed)
            .map(|(bandwidth, failed)| Quality { bandwidth, failed })
            .collect()
    }

    fn switch_to(&mut self, variant: usize) {
        if let Some(current) = self.current
            && current != variant
        {
            let (old, new) = (&self.variants[current], &self.variants[variant]);
            if new.bandwidth < old.bandwidth {
                self.downs += 1;
            }
            self.switched = Some(Instant::now());
            let (old, new, speed) = (old.bandwidth / 1000, new.bandwidth / 1000, self.speed / 1e3);
            log::info!("Quality goes from {old} to {new} kbit/s, at a speed of {speed:.0} kbit/s");
        }
        self.current = Some(variant);
    }

    /// Notes that a variant failed, and waits before the next one gets its chance. Passes the
    /// problem on if it isn't about the variant, or if there were too many.
    fn leave(&mut self, variant: usize, problem: Problem) -> Attempt<()> {
        let Problem::Failed { error, .. } = &problem else {
            return Err(problem);
        };
        log::warn!("A quality of the video failed: {error}");
        self.failed[variant] = Some(Instant::now());
        self.failures += 1;
        if self.failures >= MAX_FAILURES || self.failed.iter().all(Option::is_some) {
            return Err(problem);
        }
        self.shared.pause(FIRST_RETRY_WAIT * self.failures)
    }

    /// Notes that a segment is there.
    fn finished(&mut self, speed: Option<f64>) {
        if let Some(speed) = speed {
            // The first one replaces a guess.
            self.speed = if self.measured {
                update_speed(self.speed, speed)
            } else {
                speed
            };
            self.measured = true;
            if let Some(keep) = self.limits.speed {
                keep.store(self.speed as u64, Ordering::Relaxed);
            }
        }
        self.failures = 0;
        for failed in &mut self.failed {
            *failed = failed.filter(|time| time.elapsed() < FAILED_FOR);
        }
    }

    /// Downloads a file, and tries again if it makes sense.
    fn fetch(&self, request: &Request) -> Attempt<Download> {
        let mut tries = 0;
        loop {
            let agent = self.start_request()?;
            let result = self.download_file(&agent, request);
            let mut state = self.shared.lock();
            if let Err(Problem::Busy(wait)) = result {
                state.blocked_until = Some(Instant::now() + wait);
            }
            // If it is stale, seek or drop broke the connection, so the result means nothing.
            if state.is_stale() {
                return Err(Problem::Stale);
            }
            state.downloading = false;
            if let Err(Problem::Failed { error, retries }) = &result
                && *retries >= MANY_RETRIES
            {
                state.trouble = Some(error.clone());
            }
            drop(state);

            let retries = match &result {
                // If the last variant didn't work either, it is likely not the variant.
                Err(Problem::Failed { retries, .. }) if self.failures > 0 => retries / 2,
                Err(Problem::Failed { retries, .. }) => *retries,
                Err(Problem::Busy(_)) => MANY_RETRIES,
                _ => 0,
            };
            if tries >= retries {
                return result;
            }
            match &result {
                Err(Problem::Failed { error, .. }) => log::warn!("Will try again: {error}"),
                _ => log::warn!("Will try again: the server is busy"),
            }
            self.shared.pause(FIRST_RETRY_WAIT * 2u32.pow(tries))?;
            tries += 1;
        }
    }

    /// Waits as long as the server asked for, and gets what is needed for a request.
    fn start_request(&self) -> Attempt<Agent> {
        let blocked_until = self.shared.lock_current()?.blocked_until;
        if let Some(time) = blocked_until {
            let wait = time.saturating_duration_since(Instant::now());
            if wait > MAX_BUSY_WAIT {
                return Err(Problem::Busy(wait));
            }
            self.shared.pause(wait)?;
        }
        let mut state = self.shared.lock_current()?;
        state.downloading = true;
        Ok(state.agent.clone())
    }

    fn download_file(&self, agent: &Agent, request: &Request) -> Attempt<Download> {
        let (url, mut response) = open(agent, request)?;
        let body = response.body_mut();
        let total = body
            .content_length()
            .map(|total| usize::try_from(total).unwrap_or(usize::MAX));
        if total.is_some_and(|total| total > MAX_FILE_BYTES) {
            return Err(failed("The server sent a file that is too large", 0));
        }
        // The size was only a guess until now.
        let waited = match (request.segment, total) {
            (Some(_), Some(total)) => self
                .shared
                .wait_until(|state| state.has_room(total, &self.limits))?,
            _ => false,
        };

        let started = Instant::now();
        let mut data = Vec::new();
        data.try_reserve_exact(total.unwrap_or_default())
            .map_err(|_| failed("There is not enough memory for the video", 0))?;
        let mut buffer = vec![0; 64 << 10];
        let mut reader = body.as_reader();
        loop {
            // Reports an error if the connection ends before the Content-Length.
            let count = reader
                .read(&mut buffer)
                .map_err(|error| network(error.into()))?;
            if count == 0 {
                break;
            }
            data.extend_from_slice(&buffer[..count]);
            if data.len() > MAX_FILE_BYTES {
                return Err(failed("The server sent a file that is too large", 0));
            }
            let buffered = self.shared.lock_current()?.ready_seconds();
            if let (Some((current, duration)), Some(total)) = (request.segment, total) {
                let progress = Progress {
                    bytes: data.len(),
                    total,
                    seconds: started.elapsed().as_secs_f64(),
                };
                let qualities = self.qualities();
                let better = if self.measured {
                    faster_variant(&qualities, current, &progress, duration, buffered)
                } else {
                    better_start(&qualities, current, &progress, duration)
                };
                if let Some(better) = better {
                    return Err(Problem::TooSlow {
                        better,
                        speed: progress.speed(),
                    });
                }
            }
        }
        if request
            .byte_range
            .is_some_and(|(_, length)| length != data.len() as u64)
        {
            return Err(failed(
                "The server sent the wrong part of a file",
                ONE_RETRY,
            ));
        }
        let speed = if waited {
            None
        } else {
            measure(data.len(), started.elapsed())
        };
        Ok(Download { url, data, speed })
    }
}

/// Sends a request and follows redirects. Also returns the last URL.
fn open(agent: &Agent, request: &Request) -> Attempt<(String, ureq::http::Response<ureq::Body>)> {
    let mut url = request.url.to_string();
    let mut was_https = false;
    for _ in 0..=MAX_REDIRECTS {
        was_https = check_address(&url, was_https)?;
        let mut get = agent.get(&url);
        if let Some((first, length)) = request.byte_range {
            get = get.header("Range", format!("bytes={first}-{}", first + length - 1));
        }
        let response = get.call().map_err(network)?;
        let status = response.status().as_u16();
        match status {
            200 if request.byte_range.is_none() => return Ok((url, response)),
            206 if request.byte_range.is_some() => return Ok((url, response)),
            301 | 302 | 303 | 307 | 308 => {
                let location = response
                    .headers()
                    .get("Location")
                    .and_then(|l| l.to_str().ok());
                let location = location.ok_or_else(|| failed("A redirect leads nowhere", 1))?;
                url = hls::resolve(&url, location).map_err(|error| Problem::Failed {
                    error,
                    retries: ONE_RETRY,
                })?;
            }
            429 => {
                return Err(Problem::Busy(
                    retry_after(response.headers()).unwrap_or_default(),
                ));
            }
            503 if let Some(wait) = retry_after(response.headers()) => {
                return Err(Problem::Busy(wait));
            }
            _ => {
                let may_pass = matches!(status, 408 | 500..=599);
                let retries = if may_pass { MANY_RETRIES } else { ONE_RETRY };
                return Err(failed(
                    &format!("The server answered with status {status}"),
                    retries,
                ));
            }
        }
    }
    Err(failed("The server redirects too often", 0))
}

/// How long the server asks to be left alone. It may also name a date, which is rare: that
/// counts as the longest wait.
fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let value = headers.get("Retry-After")?.to_str().unwrap_or_default();
    let day = 24 * 60 * 60;
    let wait = value
        .trim()
        .parse()
        .map(|seconds: u64| Duration::from_secs(seconds.min(day)));
    Some(wait.unwrap_or(MAX_BUSY_WAIT))
}

/// Allows https, and plain http only to this device itself. Returns whether it is https.
fn check_address(url: &str, was_https: bool) -> Attempt<bool> {
    let uri: Uri = url
        .parse()
        .map_err(|_| failed("The video has an address that is not valid", 0))?;
    match uri.scheme_str() {
        Some("https") => Ok(true),
        Some("http") if uri.host() == Some("127.0.0.1") && !was_https => Ok(false),
        _ => Err(failed("The video has an address that is not https", 0)),
    }
}

/// Describes a network error in our own words, as those of ureq can hold the URL.
fn network(error: ureq::Error) -> Problem {
    use std::io::ErrorKind;
    match error {
        ureq::Error::Timeout(_) => failed("The server took too long", MANY_RETRIES),
        ureq::Error::HostNotFound => failed("The server was not found", MANY_RETRIES),
        ureq::Error::Rustls(_) | ureq::Error::Tls(_) => {
            failed("The connection could not be made secure", ONE_RETRY)
        }
        ureq::Error::Io(error) if error.kind() == ErrorKind::InvalidData => {
            failed("The connection could not be made secure", ONE_RETRY)
        }
        ureq::Error::Io(_) | ureq::Error::ConnectionFailed => {
            failed("The connection was lost", MANY_RETRIES)
        }
        _ => failed("The server sent an answer that makes no sense", ONE_RETRY),
    }
}

// The rest decides on the quality. It has no side effects, so that it can be tested.

/// The speed to assume before the first download, in bits per second. High, as nobody sees it
/// when this proves wrong: the first segment then starts over in a lower quality. A low guess
/// shows as a poor picture.
const BOLD_GUESS: f64 = 1e12;
/// The longest that the first segment may take, in seconds.
const START_WAIT: f64 = 3.0;
/// How long the first segment should take after a wrong guess.
const RESTART_WAIT: f64 = 2.0;
/// When to judge the speed of the first segment: a connection needs a moment to get going.
const START_CHECK: f64 = 0.7;
/// The part of the speed that a new variant may need.
const SAFE: f64 = 0.7;
/// The same for a switch up, which can wait until it is clearly fine.
const SAFE_UP: f64 = 0.5;
/// The first switch up may take this part of the time for which there is video.
const EARLY: f64 = 0.35;
/// Above this part of the speed, the current variant is too much.
const TOO_MUCH: f64 = 0.9;
/// The buffer should have room for this many seconds, and for two segments.
const MIN_ROOM: f64 = 12.0;
/// With this many seconds in the buffer, a slow moment does no harm.
const HEALTHY_BUFFER: f64 = 15.0;
/// How many seconds to wait with a switch up after any switch.
const UP_WAIT: f64 = 30.0;

struct Quality {
    bandwidth: f64,
    failed: bool,
}

struct Situation {
    current: Option<usize>,
    /// In bits per second, as are all bandwidths.
    speed: f64,
    /// The highest bandwidth that suits the memory.
    most: f64,
    /// Seconds of video that are ready.
    buffered: f64,
    healthy: f64,
    /// How many segments are there that weren't shown yet.
    segments_ahead: f64,
    since_switch: Option<f64>,
    downs: u32,
}

/// Picks the variant for the next segment. `None` if all have failed.
///
/// It goes down as soon as the current one is too much and the buffer is low. It goes up only
/// with a healthy buffer and much speed to spare, all the way in one step. After each time it
/// went down, it waits twice as long before it goes up again.
///
/// The first switch up comes sooner, so that a video doesn't look poor for long: as soon as the
/// next segment takes only a part of the time for which there is video.
fn choose(qualities: &[Quality], now: &Situation) -> Option<usize> {
    let safe = best(qualities, f64::min(now.speed * SAFE, now.most));
    let Some(index) = now.current else {
        return safe;
    };
    let current = &qualities[index];
    if current.failed {
        return best(qualities, f64::min(now.speed * SAFE, current.bandwidth));
    }
    let too_slow = current.bandwidth > now.speed * TOO_MUCH && now.buffered < now.healthy;
    if too_slow || current.bandwidth > now.most {
        return safe;
    }
    let wait = UP_WAIT * f64::from(1u32 << now.downs.min(4));
    if now.buffered >= now.healthy && now.since_switch.is_none_or(|seconds| seconds >= wait) {
        return higher(qualities, index, f64::min(now.speed * SAFE_UP, now.most));
    }
    if now.since_switch.is_none() && now.downs == 0 {
        let quick = f64::min(SAFE_UP, now.segments_ahead * EARLY);
        return higher(qualities, index, f64::min(now.speed * quick, now.most));
    }
    Some(index)
}

/// The highest bandwidth for which the buffer has room for enough video, with segments of up to
/// `longest` seconds.
fn most(buffer_bytes: usize, longest: f64) -> f64 {
    buffer_bytes as f64 * 8.0 / f64::max(MIN_ROOM, 2.0 * longest)
}

/// The best variant that needs at most `limit`, if it is better than the current one.
fn higher(qualities: &[Quality], current: usize, limit: f64) -> Option<usize> {
    best(qualities, limit)
        .filter(|up| qualities[*up].bandwidth > qualities[current].bandwidth)
        .or(Some(current))
}

/// The best variant that needs at most `limit`, or else the one that needs the least.
fn best(qualities: &[Quality], limit: f64) -> Option<usize> {
    let bandwidth = |index: &usize| qualities[*index].bandwidth;
    let compare = |a: &usize, b: &usize| bandwidth(a).total_cmp(&bandwidth(b));
    let working = || (0..qualities.len()).filter(|index| !qualities[*index].failed);
    working()
        .filter(|index| bandwidth(index) <= limit)
        .max_by(compare)
        .or_else(|| working().min_by(compare))
}

/// How far a download is.
struct Progress {
    bytes: usize,
    total: usize,
    seconds: f64,
}

impl Progress {
    fn speed(&self) -> f64 {
        self.bytes as f64 * 8.0 / self.seconds
    }
}

/// Finds a variant to start over with, if the current download will take longer than the buffer
/// lasts and the other would be there sooner.
fn faster_variant(
    qualities: &[Quality],
    current: usize,
    progress: &Progress,
    duration: f64,
    buffered: f64,
) -> Option<usize> {
    if progress.seconds < 1.0 {
        return None;
    }
    let speed = progress.speed();
    let left = progress.total.saturating_sub(progress.bytes) as f64 * 8.0 / speed;
    let other = best(qualities, speed * SAFE)?;
    let needed = qualities[other].bandwidth * duration / speed;
    let is_lower = qualities[other].bandwidth < qualities[current].bandwidth;
    (left > buffered + duration && is_lower && needed < left).then_some(other)
}

/// Finds a variant to start the video with instead, if its first segment would take too long.
fn better_start(
    qualities: &[Quality],
    current: usize,
    progress: &Progress,
    duration: f64,
) -> Option<usize> {
    if progress.seconds < START_CHECK {
        return None;
    }
    let speed = progress.speed();
    let left = progress.total.saturating_sub(progress.bytes) as f64 * 8.0 / speed;
    let other = best(qualities, speed * RESTART_WAIT / duration.max(0.1))?;
    let needed = qualities[other].bandwidth * duration / speed;
    let is_lower = qualities[other].bandwidth < qualities[current].bandwidth;
    (progress.seconds + left > START_WAIT && is_lower && needed < left).then_some(other)
}

/// The speed of a download. `None` if it was too small to tell.
fn measure(bytes: usize, time: Duration) -> Option<f64> {
    if bytes < 100_000 && time < Duration::from_secs(1) {
        return None;
    }
    // Small files can arrive all at once, which looks faster than it is.
    Some(bytes as f64 * 8.0 / (time.as_secs_f64() + 0.1))
}

/// Believes a lower speed at once, and a higher one only slowly.
fn update_speed(old: f64, new: f64) -> f64 {
    if new < old {
        new
    } else {
        old + (new - old) / 4.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The qualities of the real streams, in Mbit/s, in no order.
    const MBIT: [f64; 7] = [3.1, 0.467, 5.9, 1.7, 0.95, 12.8, 26.6];

    fn qualities() -> Vec<Quality> {
        MBIT.iter()
            .map(|mbit| Quality {
                bandwidth: mbit * 1e6,
                failed: false,
            })
            .collect()
    }

    /// Playing 3.1 Mbit/s with a good buffer, and no switch so far.
    fn playing(speed: f64) -> Situation {
        Situation {
            current: Some(0),
            speed: speed * 1e6,
            most: f64::INFINITY,
            buffered: 20.0,
            healthy: 15.0,
            segments_ahead: 5.0,
            since_switch: None,
            downs: 0,
        }
    }

    fn chosen(now: Situation) -> f64 {
        MBIT[choose(&qualities(), &now).expect("a quality")]
    }

    #[test]
    fn starts_with_the_best_that_fits() {
        let start = |speed| Situation {
            current: None,
            buffered: 0.0,
            ..playing(speed)
        };
        assert_eq!(chosen(start(BOLD_GUESS / 1e6)), 26.6);
        // The speed of the last video.
        assert_eq!(chosen(start(5.0)), 3.1);
        assert_eq!(chosen(start(100.0)), 26.6);
        assert_eq!(chosen(start(0.1)), 0.467);
        assert_eq!(
            chosen(Situation {
                most: 1e6,
                ..start(100.0)
            }),
            0.95
        );
    }

    #[test]
    fn goes_up_only_when_it_is_safe() {
        assert_eq!(chosen(playing(11.0)), 3.1);
        assert_eq!(chosen(playing(12.0)), 5.9);
        assert_eq!(chosen(playing(60.0)), 26.6);
        assert_eq!(
            chosen(Situation {
                buffered: 14.0,
                since_switch: Some(100.0),
                ..playing(60.0)
            }),
            3.1
        );
        assert_eq!(
            chosen(Situation {
                most: 13e6,
                ..playing(60.0)
            }),
            12.8
        );
        assert_eq!(
            chosen(Situation {
                since_switch: Some(29.0),
                ..playing(60.0)
            }),
            3.1
        );
        assert_eq!(
            chosen(Situation {
                since_switch: Some(30.0),
                ..playing(60.0)
            }),
            26.6
        );
    }

    #[test]
    fn keeps_1080p_with_long_segments() {
        let buffer = 16 << 20;
        assert_eq!(most(buffer, 4.0), most(buffer, 6.0));
        for longest in [2.0, 4.0, 6.0, 10.0] {
            let long = Situation {
                current: Some(2),
                most: most(buffer, longest),
                ..playing(60.0)
            };
            assert_eq!(chosen(long), 5.9);
        }
    }

    #[test]
    fn leaves_a_low_start_soon() {
        let after = |segments_ahead, speed| Situation {
            current: Some(1),
            buffered: 0.0,
            segments_ahead,
            ..playing(speed)
        };
        assert_eq!(chosen(after(0.0, 60.0)), 0.467);
        assert_eq!(chosen(after(1.0, 20.0)), 5.9);
        assert_eq!(chosen(after(1.0, 5.0)), 1.7);
        assert_eq!(chosen(after(1.0, 1.0)), 0.467);
        // More of a reserve doesn't make it bolder than usual.
        assert_eq!(chosen(after(9.0, 11.0)), 3.1);
        let again = Situation {
            downs: 1,
            ..after(1.0, 60.0)
        };
        assert_eq!(chosen(again), 0.467);
    }

    #[test]
    fn starts_over_if_the_first_segment_takes_too_long() {
        // 4 seconds of 5.9 Mbit/s, at a speed in Mbit/s.
        let at = |speed: f64, seconds: f64| {
            let progress = Progress {
                bytes: (speed * 1e6 / 8.0 * seconds) as usize,
                total: 2_950_000,
                seconds,
            };
            better_start(&qualities(), 2, &progress, 4.0).map(|i| MBIT[i])
        };
        assert_eq!(at(50.0, 0.4), None);
        assert_eq!(at(8.0, 1.0), None);
        assert_eq!(at(7.5, 0.5), None);
        assert_eq!(at(7.5, 0.7), Some(3.1));
        assert_eq!(at(3.5, 0.7), Some(1.7));
        assert_eq!(at(0.3, 0.7), Some(0.467));
        // Almost done: what is left takes less than a new start.
        assert_eq!(at(7.0, 3.2), None);
    }

    #[test]
    fn waits_longer_after_each_time_it_went_down() {
        let after = |downs, seconds| Situation {
            since_switch: Some(seconds),
            downs,
            ..playing(60.0)
        };
        assert_eq!(chosen(after(1, 59.0)), 3.1);
        assert_eq!(chosen(after(1, 60.0)), 26.6);
        assert_eq!(chosen(after(2, 119.0)), 3.1);
        assert_eq!(chosen(after(100, 479.0)), 3.1);
        assert_eq!(chosen(after(100, 480.0)), 26.6);
    }

    #[test]
    fn goes_down_when_the_buffer_is_low() {
        assert_eq!(chosen(playing(1.0)), 3.1);
        let low = |speed| Situation {
            buffered: 5.0,
            since_switch: Some(0.0),
            ..playing(speed)
        };
        assert_eq!(chosen(low(3.5)), 3.1);
        assert_eq!(chosen(low(3.0)), 1.7);
        assert_eq!(chosen(low(1.0)), 0.467);
        assert_eq!(chosen(low(0.01)), 0.467);
        assert_eq!(
            chosen(Situation {
                most: 2e6,
                ..playing(60.0)
            }),
            1.7
        );
    }

    #[test]
    fn avoids_what_failed() {
        let mut all = qualities();
        all[0].failed = true;
        assert_eq!(choose(&all, &playing(60.0)).map(|i| MBIT[i]), Some(1.7));
        for lower in [1, 3, 4] {
            all[lower].failed = true;
        }
        assert_eq!(choose(&all, &playing(60.0)).map(|i| MBIT[i]), Some(5.9));
        for quality in &mut all {
            quality.failed = true;
        }
        assert_eq!(choose(&all, &playing(60.0)), None);
    }

    #[test]
    fn does_not_swing_when_the_speed_does() {
        // An hour in which the speed changes between 4 and 60 Mbit/s every 20 seconds.
        let all = qualities();
        let (mut current, mut speed, mut buffered) = (3, 3e6, 0.0);
        let (mut switches, mut downs, mut last) = (0, 0, None);
        let mut clock = 0.0;
        while clock < 3600.0 {
            let now = Situation {
                current: Some(current),
                speed,
                buffered,
                since_switch: last.map(|last| clock - last),
                downs,
                ..playing(0.0)
            };
            let next = choose(&all, &now).expect("a quality");
            if next != current {
                switches += 1;
                downs += u32::from(all[next].bandwidth < all[current].bandwidth);
                last = Some(clock);
                current = next;
            }
            let real = if clock as u64 / 20 % 2 == 0 {
                60e6
            } else {
                4e6
            };
            let took = all[current].bandwidth * 4.0 / real;
            speed = update_speed(speed, real);
            buffered = f64::max(buffered - took, 0.0) + 4.0;
            clock += took;
            if buffered > 30.0 {
                clock += buffered - 30.0;
                buffered = 30.0;
            }
        }
        assert!(switches <= 20, "{switches} switches");
    }

    #[test]
    fn leaves_a_download_that_is_too_slow() {
        // 4 seconds of 3.1 Mbit/s.
        let at = |bytes, seconds, buffered| {
            let progress = Progress {
                bytes,
                total: 1_550_000,
                seconds,
            };
            faster_variant(&qualities(), 0, &progress, 4.0, buffered).map(|i| MBIT[i])
        };
        assert_eq!(at(100_000, 1.0, 0.0), Some(0.467));
        assert_eq!(at(200_000, 1.0, 0.0), Some(0.95));
        assert_eq!(at(200_000, 1.0, 20.0), None);
        assert_eq!(at(100_000, 0.9, 0.0), None);
        assert_eq!(at(400_000, 1.0, 0.0), None);
        assert_eq!(at(1_500_000, 10.0, 0.0), None);
        let progress = Progress {
            bytes: 1,
            total: 1_000_000,
            seconds: 1.0,
        };
        assert_eq!(faster_variant(&qualities(), 1, &progress, 4.0, 0.0), None);
    }

    #[test]
    fn measures_the_speed() {
        assert_eq!(measure(99_999, Duration::from_millis(5)), None);
        assert_eq!(measure(10_000, Duration::from_millis(1900)), Some(40_000.0));
        assert_eq!(
            measure(1_000_000, Duration::from_millis(900)),
            Some(8_000_000.0)
        );
        assert_eq!(update_speed(8.0, 2.0), 2.0);
        assert_eq!(update_speed(8.0, 16.0), 10.0);
    }

    #[test]
    fn allows_only_https_or_this_device() {
        let allowed = |url, was_https| check_address(url, was_https).ok();
        assert_eq!(allowed("https://a.example/x?y", false), Some(true));
        assert_eq!(allowed("http://127.0.0.1:80/x", false), Some(false));
        assert_eq!(allowed("http://127.0.0.1:80/x", true), None);
        for url in [
            "http://a.example/",
            "http://127.0.0.1@a.example/",
            "http://127.0.0.1.a.example/",
            "http://localhost/",
            "file:///etc/hosts",
            "nonsense",
            "",
        ] {
            assert_eq!(allowed(url, false), None, "{url}");
        }
    }
}
