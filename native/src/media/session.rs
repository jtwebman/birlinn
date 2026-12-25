//! The order in which the audio session goes active and inactive, on one thread.
use super::{AudioFocus, MediaEvent, interruption};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// The longest an output waits for a release: a media server that hangs must not hold it forever.
const PATIENCE: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Default, PartialEq)]
enum Release {
    #[default]
    None,
    Asked,
    Going,
}

#[derive(Default)]
struct Asked {
    held: bool,
    turn: u64,
    release: Release,
}

#[derive(Default)]
struct Shared {
    asked: Mutex<Asked>,
    released: Condvar,
}

impl Shared {
    fn asked(&self) -> MutexGuard<'_, Asked> {
        lock(&self.asked)
    }
}

enum Job {
    Focus { wanted: bool, turn: u64 },
    Interruption { began: bool, should_resume: bool },
    Reset,
}

/// What the app last asked of the session, and the thread that carries it out.
pub(super) struct Session {
    shared: Arc<Shared>,
    jobs: Mutex<Sender<Job>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Session {
    /// A release waits for `settle`. `activate` sets the session active or not and says whether it
    /// did; `tell` hands the app an event. Both run on the session's thread.
    pub(super) fn new(
        settle: Duration,
        activate: impl Fn(bool) -> bool + Send + 'static,
        tell: impl Fn(MediaEvent) + Send + 'static,
    ) -> Self {
        let (jobs, work) = channel();
        let shared = Arc::new(Shared::default());
        let session = Self {
            shared: Arc::clone(&shared),
            jobs: Mutex::new(jobs),
        };
        std::thread::spawn(move || run(&work, &shared, settle, activate, tell));
        session
    }

    /// Whether the app holds the session, as it last asked and was not refused.
    pub(super) fn held(&self) -> bool {
        self.shared.asked().held
    }

    pub(super) fn focus(&self, wanted: bool) {
        let mut asked = self.shared.asked();
        asked.held = wanted;
        asked.turn += 1;
        if asked.release != Release::Going {
            asked.release = if wanted {
                Release::None
            } else {
                Release::Asked
            };
            self.shared.released.notify_all();
        }
        self.send(Job::Focus {
            wanted,
            turn: asked.turn,
        });
    }

    /// Blocks until a release has gone through or been taken back.
    pub(super) fn settled(&self) {
        let _ = self
            .shared
            .released
            .wait_timeout_while(self.shared.asked(), PATIENCE, |asked| {
                asked.release != Release::None
            });
    }

    pub(super) fn interrupted(&self, began: bool, should_resume: bool) {
        self.send(Job::Interruption {
            began,
            should_resume,
        });
    }

    pub(super) fn reset(&self) {
        self.send(Job::Reset);
    }

    fn send(&self, job: Job) {
        let _ = lock(&self.jobs).send(job);
    }
}

fn run(
    work: &Receiver<Job>,
    shared: &Shared,
    settle: Duration,
    activate: impl Fn(bool) -> bool,
    tell: impl Fn(MediaEvent),
) {
    for job in work {
        match job {
            Job::Focus { wanted, turn } => {
                if !wanted && shared.asked().turn == turn {
                    std::thread::sleep(settle);
                }
                let mut asked = shared.asked();
                if asked.turn != turn {
                    // A later request is behind this one in the channel and decides.
                    continue;
                }
                if !wanted {
                    asked.release = Release::Going;
                }
                drop(asked);
                let done = activate(wanted);
                let mut asked = shared.asked();
                if !wanted {
                    asked.release = if asked.held || asked.turn == turn {
                        Release::None
                    } else {
                        Release::Asked
                    };
                    shared.released.notify_all();
                } else if !done && asked.turn == turn {
                    asked.held = false;
                    drop(asked);
                    tell(MediaEvent::Focus(AudioFocus::Lost));
                }
            }
            Job::Interruption {
                began,
                should_resume,
            } => {
                if let Some(event) = interruption(began, should_resume) {
                    // iOS ends an interruption with the session inactive; playing on needs it again.
                    if event == MediaEvent::Focus(AudioFocus::Gained) && shared.asked().held {
                        activate(true);
                    }
                    tell(event);
                }
            }
            Job::Reset => {
                if shared.asked().held {
                    activate(true);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    enum Seen {
        Set(bool),
        Told(MediaEvent),
    }

    /// A session whose every activation is seen at its start and waits for its answer.
    fn scripted(settle: Duration) -> (Session, Receiver<Seen>, Sender<bool>) {
        let (seen, saw) = channel();
        let (answer, answers) = channel();
        let told = seen.clone();
        let session = Session::new(
            settle,
            move |active| {
                seen.send(Seen::Set(active)).expect("watched");
                answers.recv().expect("answered")
            },
            move |event| told.send(Seen::Told(event)).expect("watched"),
        );
        (session, saw, answer)
    }

    fn next(saw: &Receiver<Seen>) -> Seen {
        saw.recv_timeout(Duration::from_secs(30)).expect("seen")
    }

    const LOST: Seen = Seen::Told(MediaEvent::Focus(AudioFocus::Lost));
    const TAKEN: Seen = Seen::Told(MediaEvent::Focus(AudioFocus::LostTransient));
    const GAINED: Seen = Seen::Told(MediaEvent::Focus(AudioFocus::Gained));

    #[test]
    fn asking_never_waits_and_the_last_of_quick_changes_wins() {
        let (session, saw, answer) = scripted(Duration::ZERO);
        session.focus(true);
        assert_eq!(next(&saw), Seen::Set(true));
        assert!(session.held(), "held while iOS still answers");
        session.focus(false);
        session.focus(true);
        session.focus(false);
        assert!(!session.held());
        answer.send(true).expect("answer");
        assert_eq!(next(&saw), Seen::Set(false), "what came between is skipped");
        session.focus(true);
        answer.send(true).expect("answer");
        assert_eq!(next(&saw), Seen::Set(true));
        assert!(session.held());
    }

    #[test]
    fn focus_asked_back_as_a_release_settles_never_goes_inactive() {
        let (session, saw, answer) = scripted(Duration::from_secs(1));
        let asked = std::time::Instant::now();
        for _ in 0..8 {
            session.focus(false);
            session.focus(true);
        }
        assert_eq!(next(&saw), Seen::Set(true));
        assert!(
            asked.elapsed() < Duration::from_secs(4),
            "a release taken back does not settle"
        );
        answer.send(true).expect("answer");
    }

    #[test]
    fn an_output_starts_once_a_release_went_through_or_was_taken_back() {
        let (session, saw, answer) = scripted(Duration::ZERO);
        session.settled();
        session.focus(false);
        assert_eq!(next(&saw), Seen::Set(false));
        session.focus(true);
        std::thread::scope(|scope| {
            let (started, start) = channel();
            let session = &session;
            scope.spawn(move || {
                session.settled();
                started.send(()).expect("started");
            });
            assert!(
                start.recv_timeout(Duration::from_millis(100)).is_err(),
                "still going inactive"
            );
            answer.send(true).expect("answer");
            start.recv_timeout(PATIENCE / 2).expect("gone through");
        });
        assert_eq!(next(&saw), Seen::Set(true));
        answer.send(true).expect("answer");

        let (session, _saw, _answer) = scripted(Duration::from_secs(3600));
        session.focus(false);
        session.focus(true);
        let asked = std::time::Instant::now();
        session.settled();
        assert!(asked.elapsed() < PATIENCE, "taken back");
    }

    #[test]
    fn a_refusal_is_a_loss_unless_the_app_asked_again() {
        let (session, saw, answer) = scripted(Duration::ZERO);
        session.focus(true);
        assert_eq!(next(&saw), Seen::Set(true));
        answer.send(false).expect("answer");
        assert_eq!(next(&saw), LOST);
        assert!(!session.held());

        session.focus(true);
        assert_eq!(next(&saw), Seen::Set(true));
        session.focus(false);
        answer.send(false).expect("answer");
        assert_eq!(next(&saw), Seen::Set(false), "no loss of what was given up");
        answer.send(false).expect("answer");

        session.interrupted(true, false);
        assert_eq!(next(&saw), TAKEN, "a refused release is no loss either");
    }

    #[test]
    fn an_interruption_and_a_reset_activate_again_only_what_is_held() {
        let (session, saw, answer) = scripted(Duration::ZERO);
        session.reset();
        session.interrupted(false, true);
        assert_eq!(next(&saw), GAINED, "nothing held, nothing activated");
        session.focus(true);
        assert_eq!(next(&saw), Seen::Set(true));
        session.interrupted(true, false);
        session.interrupted(false, true);
        session.reset();
        for _ in 0..3 {
            answer.send(true).expect("answer");
        }
        assert_eq!(next(&saw), TAKEN);
        assert_eq!(next(&saw), Seen::Set(true));
        assert_eq!(next(&saw), GAINED, "told once the session is active");
        assert_eq!(next(&saw), Seen::Set(true), "after the reset");
    }
}
