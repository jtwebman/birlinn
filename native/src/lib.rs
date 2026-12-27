//! Opt-in providers, registered with the same API as an app-owned implementation.
use birlinn::{Service, plugins::Contract};

macro_rules! contract {
    ($name:ident, $id:literal, $request:ty, $response:ty) => {
        pub struct $name;
        impl Service for $name {
            type Request = $request;
            type Response = $response;
            type Error = &'static str;
        }
        impl Contract for $name {
            const ID: &'static str = concat!("dev.birlinn.", $id);
            const VERSION: u16 = 1;
        }
    };
}

contract!(CameraV1, "camera", (), ());
/// A check reports success without passing coordinates to the caller.
#[derive(Default, Copy, Clone)]
pub enum Location {
    #[default]
    Check,
    Approximate,
}
pub struct Coordinates {
    pub latitude: f64,
    pub longitude: f64,
}
contract!(
    LocationV1,
    "location",
    Location,
    std::sync::mpsc::Receiver<Option<Coordinates>>
);
contract!(
    BiometricsV1,
    "biometrics",
    (),
    std::sync::mpsc::Receiver<()>
);
#[cfg(all(
    target_os = "android",
    any(feature = "camera", feature = "location", feature = "biometrics")
))]
mod probes;

#[cfg(any(feature = "files", feature = "photos", feature = "sharing"))]
mod sheets;
#[cfg(any(feature = "files", feature = "photos", feature = "sharing"))]
pub use sheets::*;

#[cfg(any(
    feature = "secure-storage",
    feature = "notifications",
    feature = "network"
))]
mod system;
#[cfg(any(
    feature = "secure-storage",
    feature = "notifications",
    feature = "network"
))]
pub use system::*;

#[cfg(feature = "push")]
mod push;
#[cfg(feature = "push")]
pub use push::{
    PushPermission, push_permission, push_permission_request, push_received, push_settings,
    push_tapped, push_token,
};

#[cfg(feature = "web")]
mod web;
#[cfg(feature = "web")]
pub use web::{WebClosed, web_auth, web_close, web_closed, web_link, web_show, web_tab};

#[cfg(feature = "contacts")]
mod contacts;
#[cfg(feature = "contacts")]
pub use contacts::{
    Contact, ContactsAccess, Phone, contacts_access, contacts_load, contacts_read,
    contacts_request, open_app_settings,
};

#[cfg(feature = "review")]
mod review;
#[cfg(feature = "review")]
pub use review::{review_available, review_request};

#[cfg(feature = "airplay")]
mod airplay;
#[cfg(feature = "airplay")]
pub use airplay::{airplay_available, airplay_pick};

#[cfg(feature = "app-icons")]
mod app_icons;
#[cfg(feature = "app-icons")]
pub use app_icons::{DEFAULT_APP_ICON, app_icon, app_icon_mask, app_icon_set};

#[cfg(feature = "photo-decode")]
mod photo;
#[cfg(feature = "photo-decode")]
pub use photo::photo_fitted;

#[cfg(feature = "subject-isolation")]
mod subject;
#[cfg(feature = "subject-isolation")]
pub use subject::{Unisolated, isolate_subject, subject_isolation_available};

#[cfg(feature = "media")]
mod media;
#[cfg(feature = "media")]
pub use media::{
    AudioFocus, MediaEvent, NowPlaying, audio_focus, audio_settled, media_events, now_playing,
};

#[cfg(all(
    target_os = "android",
    any(
        feature = "sharing",
        feature = "notifications",
        feature = "android-context",
        feature = "web",
        feature = "contacts",
        feature = "app-icons",
        feature = "push",
        feature = "review"
    )
))]
mod host;

#[cfg(all(
    target_os = "ios",
    any(
        feature = "airplay",
        feature = "web",
        feature = "contacts",
        feature = "app-icons",
        feature = "review"
    )
))]
#[cfg_attr(not(feature = "web"), allow(dead_code, reason = "each uses some of it"))]
mod uikit;

/// Register only providers compiled for the current target. No prompts are opened here.
pub fn register(registry: &mut birlinn::plugins::Registry, wake: rune::Waker) {
    let _ = (&registry, &wake);
    #[cfg(all(
        target_os = "android",
        any(feature = "camera", feature = "location", feature = "biometrics")
    ))]
    probes::register(registry);
    #[cfg(any(feature = "files", feature = "photos", feature = "sharing"))]
    sheets::register(registry);
    #[cfg(any(
        feature = "secure-storage",
        feature = "notifications",
        feature = "network"
    ))]
    system::register(registry, wake);
}
