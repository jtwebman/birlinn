//! Audio focus and the media session on Android and iOS. The app asks for focus while it sounds
//! and gives it up when quiet, and is told when another app or a call takes it. The media session
//! shows what plays in the notification shade or Now Playing and the system's media controls, and
//! hands the app their commands and those of headset and car buttons. On iOS focus is the audio
//! session: `.playback` from the first call, active while held; an interruption is a transient
//! loss and its end with `shouldResume` a gain; a route change that loses the output is noisy;
//! after media services reset the category and activation are set again. Activating may block for
//! half a second, so it happens on a thread of its own. Elsewhere nothing is held or shown and no
//! event comes.
use std::sync::Mutex;

/// A change to the app's audio focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioFocus {
    /// Focus came back after a transient loss.
    Gained,
    /// Another app took focus for good, or iOS refused the request; it is already given up.
    Lost,
    /// A call or another app took focus for a while and will give it back.
    LostTransient,
    /// Another app took focus for a while and may play over the app quietly. Android ducks the
    /// app itself and tells it nothing, so this comes only where the system leaves it to the app.
    LostTransientCanDuck,
}

/// What reached the app from the system since it last asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaEvent {
    Focus(AudioFocus),
    /// The output went away while the app held focus, as an unplugged headset does.
    Noisy,
    Play,
    Pause,
    Next,
    Previous,
    /// Seek to this many milliseconds into the track.
    Seek(u64),
    Stop,
}

/// What the media session shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    /// An encoded picture (PNG, JPEG or WebP).
    pub art: Option<Vec<u8>>,
    /// The track's length; with it the controls can seek.
    pub length_ms: Option<u64>,
    pub playing: bool,
    pub position_ms: u64,
    /// The name of the notification channel, which the system settings list.
    pub channel: String,
}

struct Media {
    events: Vec<MediaEvent>,
    wake: Option<rune::Waker>,
}

static MEDIA: Mutex<Media> = Mutex::new(Media {
    events: Vec::new(),
    wake: None,
});

fn media() -> std::sync::MutexGuard<'static, Media> {
    MEDIA
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What reached the app since the last call, oldest first. `wake` of the latest call runs when
/// another arrives, from whichever thread brings it.
pub fn media_events(wake: &rune::Waker) -> Vec<MediaEvent> {
    #[cfg(target_os = "ios")]
    ios::session();
    let mut media = media();
    media.wake = Some(std::sync::Arc::clone(wake));
    std::mem::take(&mut media.events)
}

/// Asks for audio focus, true when granted, or gives it up. While held, the app hears of its
/// loss and of a lost output through [`media_events`]. True where there is no focus to ask for,
/// and on iOS, which answers later: a refusal comes as [`AudioFocus::Lost`]. Stop the app's output
/// within 300 ms of giving focus up: iOS stops one still running and says it was interrupted.
pub fn audio_focus(wanted: bool) -> bool {
    focus(wanted)
}

/// Blocks while focus given up is still going, up to 2 seconds on iOS and not at all elsewhere:
/// iOS stops an output started meanwhile and says it was interrupted. Call it before the app's
/// output starts, off the UI thread.
pub fn audio_settled() {
    #[cfg(target_os = "ios")]
    ios::settled();
}

/// Shows `now` in the media session and its notification, or takes both down with `None`. On
/// Android they also go with the app's last activity, and the notification within a minute when the
/// process dies while playing, and after ten minutes paused, until the next call.
pub fn now_playing(now: Option<&NowPlaying>) {
    show(now);
}

#[cfg(any(target_os = "android", target_os = "ios", test))]
fn arrived(event: MediaEvent) {
    let wake = {
        let mut media = media();
        media.events.push(event);
        media.wake.clone()
    };
    if let Some(wake) = wake {
        wake();
    }
}

#[cfg(any(target_os = "android", test))]
fn focus_change(change: i32) -> Option<AudioFocus> {
    match change {
        1 => Some(AudioFocus::Gained),
        -1 => Some(AudioFocus::Lost),
        -2 => Some(AudioFocus::LostTransient),
        -3 => Some(AudioFocus::LostTransientCanDuck),
        _ => None,
    }
}

#[cfg(any(target_os = "android", test))]
fn command(command: i32, position_ms: i64) -> Option<MediaEvent> {
    match command {
        1 => Some(MediaEvent::Play),
        2 => Some(MediaEvent::Pause),
        3 => Some(MediaEvent::Next),
        4 => Some(MediaEvent::Previous),
        5 => Some(MediaEvent::Seek(u64::try_from(position_ms).unwrap_or(0))),
        6 => Some(MediaEvent::Stop),
        _ => None,
    }
}

#[cfg(target_os = "android")]
mod android {
    use jni::objects::{GlobalRef, JClass, JValue, JValueOwned};
    use jni::{JNIEnv, JavaVM};

    static CLASS: std::sync::OnceLock<(JavaVM, GlobalRef)> = std::sync::OnceLock::new();

    #[unsafe(no_mangle)]
    extern "system" fn Java_dev_birlinn_host_BirlinnMedia_bind(env: JNIEnv, class: JClass) {
        if let (Ok(vm), Ok(class)) = (env.get_java_vm(), env.new_global_ref(class)) {
            let _ = CLASS.set((vm, class));
        }
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_dev_birlinn_host_BirlinnMedia_focusChanged(
        _: JNIEnv,
        _: JClass,
        change: jni::sys::jint,
    ) {
        if let Some(change) = super::focus_change(change) {
            super::arrived(super::MediaEvent::Focus(change));
        }
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_dev_birlinn_host_BirlinnMedia_noisy(_: JNIEnv, _: JClass) {
        super::arrived(super::MediaEvent::Noisy);
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_dev_birlinn_host_BirlinnMedia_command(
        _: JNIEnv,
        _: JClass,
        command: jni::sys::jint,
        position_ms: jni::sys::jlong,
    ) {
        if let Some(event) = super::command(command, position_ms) {
            super::arrived(event);
        }
    }

    /// Calls a static method of `BirlinnMedia` with the arguments `args` makes; `None` before
    /// the activity bound it, or when the call threw.
    pub(super) fn call<T>(
        method: &str,
        signature: &str,
        args: impl for<'local> FnOnce(
            &mut JNIEnv<'local>,
        ) -> jni::errors::Result<Vec<JValueOwned<'local>>>,
        answer: impl FnOnce(JValueOwned) -> jni::errors::Result<T>,
    ) -> Option<T> {
        let (vm, class) = CLASS.get()?;
        let mut env = vm.attach_current_thread().ok()?;
        let result = env.with_local_frame(8, |env| -> jni::errors::Result<T> {
            let owned = args(env)?;
            let values: Vec<JValue> = owned.iter().map(JValueOwned::borrow).collect();
            let class: &JClass = class.as_obj().into();
            answer(env.call_static_method(class, method, signature, &values)?)
        });
        result.map_err(|_| env.exception_clear()).ok()
    }
}

#[cfg(target_os = "android")]
fn focus(wanted: bool) -> bool {
    android::call(
        "focus",
        "(Z)Z",
        |_| Ok(vec![jni::objects::JValueOwned::Bool(wanted.into())]),
        |value| value.z(),
    )
    .unwrap_or(false)
}

#[cfg(target_os = "android")]
fn show(now: Option<&NowPlaying>) {
    use jni::objects::{JObject, JValueOwned};
    let ms = |ms: u64| i64::try_from(ms).unwrap_or(i64::MAX);
    android::call(
        "nowPlaying",
        "(Ljava/lang/String;Ljava/lang/String;[BJZJLjava/lang/String;)V",
        |env| {
            let Some(now) = now else {
                return Ok(vec![
                    JValueOwned::Object(JObject::null()),
                    JValueOwned::Object(env.new_string("")?.into()),
                    JValueOwned::Object(JObject::null()),
                    JValueOwned::Long(-1),
                    JValueOwned::Bool(0),
                    JValueOwned::Long(0),
                    JValueOwned::Object(env.new_string("")?.into()),
                ]);
            };
            let art = match &now.art {
                Some(bytes) => env.byte_array_from_slice(bytes)?.into(),
                None => JObject::null(),
            };
            Ok(vec![
                JValueOwned::Object(env.new_string(&now.title)?.into()),
                JValueOwned::Object(env.new_string(&now.artist)?.into()),
                JValueOwned::Object(art),
                JValueOwned::Long(now.length_ms.map_or(-1, ms)),
                JValueOwned::Bool(now.playing.into()),
                JValueOwned::Long(ms(now.position_ms)),
                JValueOwned::Object(env.new_string(&now.channel)?.into()),
            ])
        },
        |_| Ok(()),
    );
}

/// What an audio session interruption means as focus: its start a transient loss, its end a gain
/// only when the system says playback may resume.
#[cfg(any(target_os = "ios", test))]
fn interruption(began: bool, should_resume: bool) -> Option<MediaEvent> {
    if began {
        Some(MediaEvent::Focus(AudioFocus::LostTransient))
    } else {
        should_resume.then_some(MediaEvent::Focus(AudioFocus::Gained))
    }
}

/// A route change that took away the output the app played to, while it held the session.
#[cfg(any(target_os = "ios", test))]
fn route_changed(old_device_unavailable: bool, held: bool) -> Option<MediaEvent> {
    (old_device_unavailable && held).then_some(MediaEvent::Noisy)
}

#[cfg(any(target_os = "ios", test))]
mod session;

#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
use ios::{focus, show};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn focus(_: bool) -> bool {
    true
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn show(_: Option<&NowPlaying>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn events_wake_the_app_and_are_taken_once_in_order() {
        let woken = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&woken);
        let wake: rune::Waker = Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        assert!(media_events(&wake).is_empty());
        for change in [-2, 1, -3, -1, 7] {
            if let Some(change) = focus_change(change) {
                arrived(MediaEvent::Focus(change));
            }
        }
        for (code, at) in [(1, 0), (5, 61_000), (5, -4), (3, 0), (9, 0)] {
            if let Some(event) = command(code, at) {
                arrived(event);
            }
        }
        arrived(MediaEvent::Noisy);
        assert_eq!(woken.load(Ordering::SeqCst), 9);
        assert_eq!(
            media_events(&wake),
            [
                MediaEvent::Focus(AudioFocus::LostTransient),
                MediaEvent::Focus(AudioFocus::Gained),
                MediaEvent::Focus(AudioFocus::LostTransientCanDuck),
                MediaEvent::Focus(AudioFocus::Lost),
                MediaEvent::Play,
                MediaEvent::Seek(61_000),
                MediaEvent::Seek(0),
                MediaEvent::Next,
                MediaEvent::Noisy,
            ]
        );
        assert!(media_events(&wake).is_empty(), "taken once");
        assert!(audio_focus(true));
        now_playing(None);
    }

    #[test]
    fn an_interruption_pauses_and_its_end_plays_on_only_when_it_may() {
        assert_eq!(
            interruption(true, false),
            Some(MediaEvent::Focus(AudioFocus::LostTransient))
        );
        assert_eq!(
            interruption(false, true),
            Some(MediaEvent::Focus(AudioFocus::Gained))
        );
        assert_eq!(interruption(false, false), None);
        assert_eq!(route_changed(true, true), Some(MediaEvent::Noisy));
        assert_eq!(route_changed(true, false), None, "not held: nothing plays");
        assert_eq!(
            route_changed(false, true),
            None,
            "a new device keeps playing"
        );
    }
}
