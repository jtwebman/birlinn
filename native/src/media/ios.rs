//! The audio session and Now Playing on iOS.
use super::{MediaEvent, NowPlaying, arrived};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, ProtocolObject};
use objc2::{AnyThread, msg_send};
use objc2_avf_audio::{
    AVAudioSession, AVAudioSessionCategoryPlayback, AVAudioSessionInterruptionNotification,
    AVAudioSessionInterruptionOptionKey, AVAudioSessionInterruptionOptions,
    AVAudioSessionInterruptionType, AVAudioSessionInterruptionTypeKey,
    AVAudioSessionMediaServicesWereResetNotification, AVAudioSessionRouteChangeNotification,
    AVAudioSessionRouteChangeReason, AVAudioSessionRouteChangeReasonKey,
};
use objc2_foundation::{
    NSData, NSDictionary, NSNotification, NSNotificationCenter, NSNumber, NSObjectProtocol, NSSize,
    NSString,
};
use objc2_media_player::{
    MPChangePlaybackPositionCommandEvent, MPMediaItemArtwork, MPMediaItemPropertyArtist,
    MPMediaItemPropertyArtwork, MPMediaItemPropertyPlaybackDuration, MPMediaItemPropertyTitle,
    MPNowPlayingInfoCenter, MPNowPlayingInfoPropertyElapsedPlaybackTime,
    MPNowPlayingInfoPropertyPlaybackRate, MPRemoteCommand, MPRemoteCommandCenter,
    MPRemoteCommandEvent, MPRemoteCommandHandlerStatus,
};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Once, OnceLock};

/// Whether the app holds the session, as it last asked.
static HELD: AtomicBool = AtomicBool::new(false);
/// Whether Now Playing last said playing; a headset's play/pause toggles from it.
static PLAYING: AtomicBool = AtomicBool::new(false);

struct Observers(#[allow(dead_code)] Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>);
// SAFETY: the observer tokens are kept only so the observers live as long as the app; nothing
// is read or written through them.
unsafe impl Send for Observers {}
unsafe impl Sync for Observers {}
static OBSERVERS: OnceLock<Observers> = OnceLock::new();

fn playback() {
    // SAFETY: the shared session is thread safe and the category constant is AVFAudio's own.
    unsafe {
        let session = AVAudioSession::sharedInstance();
        if let Some(category) = AVAudioSessionCategoryPlayback {
            let _ = session.setCategory_error(category);
        }
    }
}

fn activate(active: bool) -> bool {
    // SAFETY: as in `playback`.
    unsafe { AVAudioSession::sharedInstance().setActive_error(active) }.is_ok()
}

fn number(notification: &NSNotification, key: Option<&NSString>) -> Option<usize> {
    let value = notification.userInfo()?.objectForKey(key?)?;
    Some(value.downcast::<NSNumber>().ok()?.unsignedIntegerValue())
}

/// Sets `.playback` once, before anything sounds, and listens to the session from then on.
pub(super) fn session() {
    OBSERVERS.get_or_init(|| {
        playback();
        let center = NSNotificationCenter::defaultCenter();
        let mut observers = Vec::new();
        let mut observe =
            |name: Option<&NSString>, block: RcBlock<dyn Fn(NonNull<NSNotification>)>| {
                if let Some(name) = name {
                    // SAFETY: the block takes the notification as given and outlives the observer.
                    observers.push(unsafe {
                        center.addObserverForName_object_queue_usingBlock(
                            Some(name),
                            None,
                            None,
                            &block,
                        )
                    });
                }
            };
        // SAFETY: the notification names and keys are AVFAudio's own constants, and each block
        // reads the notification only while it runs.
        unsafe {
            observe(
                AVAudioSessionInterruptionNotification,
                RcBlock::new(|notification: NonNull<NSNotification>| {
                    let notification = notification.as_ref();
                    let Some(kind) = number(notification, AVAudioSessionInterruptionTypeKey) else {
                        return;
                    };
                    let options = AVAudioSessionInterruptionOptions(
                        number(notification, AVAudioSessionInterruptionOptionKey).unwrap_or(0),
                    );
                    if let Some(event) = super::interruption(
                        AVAudioSessionInterruptionType(kind)
                            == AVAudioSessionInterruptionType::Began,
                        options.contains(AVAudioSessionInterruptionOptions::ShouldResume),
                    ) {
                        // iOS ends an interruption with the session inactive; playing on needs it again.
                        if event == MediaEvent::Focus(super::AudioFocus::Gained)
                            && HELD.load(Ordering::SeqCst)
                        {
                            activate(true);
                        }
                        arrived(event);
                    }
                }),
            );
            observe(
                AVAudioSessionRouteChangeNotification,
                RcBlock::new(|notification: NonNull<NSNotification>| {
                    let reason = number(notification.as_ref(), AVAudioSessionRouteChangeReasonKey);
                    if let Some(event) = super::route_changed(
                        reason.map(AVAudioSessionRouteChangeReason)
                            == Some(AVAudioSessionRouteChangeReason::OldDeviceUnavailable),
                        HELD.load(Ordering::SeqCst),
                    ) {
                        arrived(event);
                    }
                }),
            );
            observe(
                AVAudioSessionMediaServicesWereResetNotification,
                RcBlock::new(|_: NonNull<NSNotification>| {
                    playback();
                    if HELD.load(Ordering::SeqCst) {
                        activate(true);
                    }
                }),
            );
        }
        Observers(observers)
    });
}

pub(super) fn focus(wanted: bool) -> bool {
    session();
    let done = activate(wanted);
    HELD.store(wanted && done, Ordering::SeqCst);
    done || !wanted
}

fn seconds(ms: u64) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let ms = ms as f64;
    ms / 1000.
}

fn artwork(bytes: &[u8]) -> Option<Retained<MPMediaItemArtwork>> {
    let class = AnyClass::get(c"UIImage")?;
    let data = NSData::with_bytes(bytes);
    // SAFETY: UIImage's imageWithData: takes NSData and answers a UIImage or nil; the artwork
    // block hands back that image, which it keeps alive, at whatever size is asked.
    unsafe {
        let image: Option<Retained<AnyObject>> = msg_send![class, imageWithData: &*data];
        let image = image?;
        let size: NSSize = msg_send![&*image, size];
        let block = RcBlock::new(move |_: NSSize| -> NonNull<AnyObject> { NonNull::from(&*image) });
        Some(
            msg_send![MPMediaItemArtwork::alloc(), initWithBoundsSize: size, requestHandler: &*block],
        )
    }
}

type Handler = dyn Fn(NonNull<MPRemoteCommandEvent>) -> MPRemoteCommandHandlerStatus;

fn handle(
    command: &MPRemoteCommand,
    handler: impl Fn(&MPRemoteCommandEvent) -> MediaEvent + 'static,
) {
    let block: RcBlock<Handler> = RcBlock::new(move |event: NonNull<MPRemoteCommandEvent>| {
        // SAFETY: the command center hands a live event for the call.
        arrived(handler(unsafe { event.as_ref() }));
        MPRemoteCommandHandlerStatus::Success
    });
    // SAFETY: the target is the block, which the command keeps.
    let _ = unsafe { command.addTargetWithHandler(&block) };
}

fn commands() -> Retained<MPRemoteCommandCenter> {
    static TARGETS: Once = Once::new();
    // SAFETY: the shared command center; its commands take block targets.
    let center = unsafe { MPRemoteCommandCenter::sharedCommandCenter() };
    TARGETS.call_once(|| unsafe {
        handle(&center.playCommand(), |_| MediaEvent::Play);
        handle(&center.pauseCommand(), |_| MediaEvent::Pause);
        handle(&center.togglePlayPauseCommand(), |_| {
            if PLAYING.load(Ordering::SeqCst) {
                MediaEvent::Pause
            } else {
                MediaEvent::Play
            }
        });
        handle(&center.nextTrackCommand(), |_| MediaEvent::Next);
        handle(&center.previousTrackCommand(), |_| MediaEvent::Previous);
        handle(&center.stopCommand(), |_| MediaEvent::Stop);
        handle(&center.changePlaybackPositionCommand(), |event| {
            let at = event
                .downcast_ref::<MPChangePlaybackPositionCommandEvent>()
                .map_or(0., |event| event.positionTime());
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            MediaEvent::Seek((at.max(0.) * 1000.) as u64)
        });
    });
    center
}

pub(super) fn show(now: Option<&NowPlaying>) {
    let center = commands();
    PLAYING.store(now.is_some_and(|now| now.playing), Ordering::SeqCst);
    // SAFETY: the commands and Now Playing's keys are MediaPlayer's own; the dictionary holds
    // only strings, numbers and the artwork, as Now Playing reads them.
    unsafe {
        for command in [
            center.playCommand(),
            center.pauseCommand(),
            center.togglePlayPauseCommand(),
            center.nextTrackCommand(),
            center.previousTrackCommand(),
            center.stopCommand(),
        ] {
            command.setEnabled(now.is_some());
        }
        center
            .changePlaybackPositionCommand()
            .setEnabled(now.is_some_and(|now| now.length_ms.is_some()));
        let info = MPNowPlayingInfoCenter::defaultCenter();
        let Some(now) = now else {
            info.setNowPlayingInfo(None);
            return;
        };
        let title = NSString::from_str(&now.title);
        let artist = NSString::from_str(&now.artist);
        let elapsed = NSNumber::new_f64(seconds(now.position_ms));
        let rate = NSNumber::new_f64(if now.playing { 1. } else { 0. });
        let length = now.length_ms.map(|ms| NSNumber::new_f64(seconds(ms)));
        let art = now.art.as_deref().and_then(artwork);
        let mut keys: Vec<&NSString> = vec![
            MPMediaItemPropertyTitle,
            MPMediaItemPropertyArtist,
            MPNowPlayingInfoPropertyElapsedPlaybackTime,
            MPNowPlayingInfoPropertyPlaybackRate,
        ];
        let mut values: Vec<&AnyObject> = vec![&title, &artist, &elapsed, &rate];
        if let Some(length) = &length {
            keys.push(MPMediaItemPropertyPlaybackDuration);
            values.push(length);
        }
        if let Some(art) = &art {
            keys.push(MPMediaItemPropertyArtwork);
            values.push(art);
        }
        info.setNowPlayingInfo(Some(&NSDictionary::from_slices(&keys, &values)));
    }
}
