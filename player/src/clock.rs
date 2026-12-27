//! Says which moment of the video belongs on the screen now.

use crate::TICKS;

/// A jump, not a drift: follow it at once.
const JUMP: i64 = 80_000_000;

/// Runs on the device's monotonic clock and is steered by the sound, as ears notice a gap sooner
/// than eyes notice a frame. The times that Android reports for sound jitter by some milliseconds,
/// so they only nudge the clock: frames then stay evenly spaced.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    /// A video time in nanoseconds, and the monotonic time it plays at.
    anchor: Option<(i64, i64)>,
}

/// 90 kHz ticks to nanoseconds.
pub fn nanos(ticks: i64) -> i64 {
    (i128::from(ticks) * 1_000_000_000 / i128::from(TICKS)) as i64
}

/// Nanoseconds to 90 kHz ticks.
pub fn ticks(nanos: i64) -> i64 {
    (i128::from(nanos) * i128::from(TICKS) / 1_000_000_000) as i64
}

impl Clock {
    pub fn stop(&mut self) {
        self.anchor = None;
    }

    pub fn is_running(&self) -> bool {
        self.anchor.is_some()
    }

    /// `media` was heard, or will be, at `at`. Both in nanoseconds.
    pub fn heard(&mut self, media: i64, at: i64) {
        let Some((from, start)) = &mut self.anchor else {
            self.anchor = Some((media, at));
            return;
        };
        let off = media - (*from + (at - *start));
        *from += if off.abs() > JUMP { off } else { off / 10 };
    }

    /// The video time at `now`.
    pub fn media(&self, now: i64) -> Option<i64> {
        self.anchor.map(|(from, start)| from + (now - start))
    }

    /// When to show the frame of `media`.
    pub fn due(&self, media: i64) -> Option<i64> {
        self.anchor.map(|(from, start)| start + (media - from))
    }
}

/// Moves each frame to a refresh of the screen, so all stay on screen equally long. Without this,
/// times that fall right between two refreshes go to either one, and the video stutters.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pacer {
    /// When the screen refreshed once, and the time between two refreshes.
    refresh: Option<(i64, f64)>,
    /// The refresh of the last frame, and its video time.
    last: Option<(i64, i64)>,
    /// How long before its refresh to ask for a frame, in percent of the time between two.
    phase: i64,
}

impl Pacer {
    pub fn new(phase: i64) -> Self {
        Self {
            phase,
            ..Self::default()
        }
    }

    /// The screen refreshed at `at`, in nanoseconds, and does so `rate` times a second.
    pub fn refreshed(&mut self, at: i64, rate: f32) {
        if (20. ..=250.).contains(&rate) {
            self.refresh = Some((at, 1e9 / f64::from(rate)));
        }
    }

    pub fn restart(&mut self) {
        self.last = None;
    }

    /// The time to give to Android for the frame of `media` that is due at `due`: half a refresh before the
    /// one that should show it, as far as possible from the wrong ones.
    pub fn pace(&mut self, media: i64, due: i64) -> i64 {
        let Some((at, period)) = self.refresh else {
            return due;
        };
        let nearest = |time: i64| at + (((time - at) as f64 / period).round() * period) as i64;
        let mut refresh = nearest(due);
        if let Some((before, media_before)) = self.last {
            // Frames that last a whole number of refreshes keep that number, until they are
            // clearly off. This stops them from going back and forth.
            let lasts = (media - media_before) as f64 / period;
            if (lasts - lasts.round()).abs() < 0.05 && (1. ..=10.).contains(&lasts.round()) {
                let steady = nearest(before + (lasts.round() * period) as i64);
                if ((steady - due) as f64).abs() < period * 0.8 {
                    refresh = steady;
                }
            }
        }
        self.last = Some((refresh, media));
        refresh - period as i64 * self.phase / 100
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = 1_000_000;

    #[test]
    fn converts_without_loss_at_any_length() {
        assert_eq!(nanos(TICKS), 1_000_000_000);
        assert_eq!(ticks(nanos(TICKS * 3600 * 24)), TICKS * 3600 * 24);
        assert_eq!(nanos(-9), -100_000);
    }

    #[test]
    fn jitter_hardly_moves_frames() {
        let mut clock = Clock::default();
        clock.heard(0, 1000 * MS);
        for n in 1..200 {
            let jitter = if n % 2 == 0 { 8 } else { -8 } * MS;
            clock.heard(n * 100 * MS + jitter, (1000 + n * 100) * MS);
            let off = clock.due(n * 100 * MS).unwrap() - (1000 + n * 100) * MS;
            assert!(off.abs() < MS, "{off}");
        }
    }

    #[test]
    fn follows_a_drift_and_a_jump() {
        let mut clock = Clock::default();
        clock.heard(0, 0);
        // Sound that runs 0.1% fast.
        for n in 1..=600 {
            clock.heard(n * 100_100_000, n * 100 * MS);
        }
        let off = clock.media(60_000 * MS).unwrap() - 60_060 * MS;
        assert!(off.abs() < 2 * MS, "{off}");
        clock.heard(90_000 * MS, 60_100 * MS);
        assert_eq!(clock.media(60_100 * MS), Some(90_000 * MS));
        clock.stop();
        assert_eq!(clock.media(0), None);
        assert!(!clock.is_running());
    }

    /// How many refreshes each frame stays, for due times that jitter around the worst place.
    fn stays(fps: f64, rate: f32) -> Vec<i64> {
        let mut pacer = Pacer::new(50);
        pacer.refreshed(7 * MS, rate);
        let period = 1e9 / f64::from(rate);
        let shown: Vec<_> = (0..300)
            .map(|n| {
                let jitter = [0, 900_000, -800_000, 300_000][n % 4];
                let media = (n as f64 * 1e9 / fps) as i64;
                let due = 7 * MS + (period * 100.5) as i64 + media;
                let at = pacer.pace(media, due + jitter) + (period / 2.) as i64;
                assert!((at - due).abs() < 18 * MS);
                ((at - 7 * MS) as f64 / period).round() as i64
            })
            .collect();
        shown.windows(2).map(|w| w[1] - w[0]).collect()
    }

    #[test]
    fn frames_stay_equally_long() {
        assert!(stays(60., 60.).iter().all(|n| *n == 1));
        assert!(stays(30., 60.).iter().all(|n| *n == 2));
        assert!(stays(25., 50.).iter().all(|n| *n == 2));
        // Film: two and three in turn.
        assert!(stays(24., 60.).iter().all(|n| *n == 2 || *n == 3));
        // A tiny difference costs one step now and then, not a stutter.
        let odd = stays(29.97, 60.).iter().filter(|n| **n != 2).count();
        assert!(odd <= 2, "{odd}");
    }

    #[test]
    fn an_unknown_screen_changes_nothing() {
        assert_eq!(Pacer::default().pace(0, 123), 123);
    }
}
