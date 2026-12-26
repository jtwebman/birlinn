//! The store's own rating dialog: Play's in-app review on Android, StoreKit's on iOS. The store
//! decides whether the dialog shows and never says, so a request answers only whether it was made.
//! Elsewhere nothing is available.

/// Whether the store's rating dialog can be asked for here: on Android, with the Play Store
/// installed, and on iOS. Play shows nothing to an app it did not install. StoreKit always shows its
/// dialog to a development build, which can't send a rating, and never to one from TestFlight.
#[must_use]
pub fn review_available() -> bool {
    available()
}

/// Asks the store to show its rating dialog over the app. An error when no activity or scene is shown.
pub fn review_request() -> Result<(), &'static str> {
    request()
}

#[cfg(target_os = "android")]
fn available() -> bool {
    crate::host::call("reviewAvailable", "()Z", &[])
}

#[cfg(target_os = "android")]
fn request() -> Result<(), &'static str> {
    if crate::host::call("requestReview", "()Z", &[]) {
        Ok(())
    } else {
        Err("could not ask for a review")
    }
}

#[cfg(target_os = "ios")]
#[link(name = "StoreKit", kind = "framework")]
unsafe extern "C" {}

#[cfg(target_os = "ios")]
fn available() -> bool {
    crate::uikit::class(c"SKStoreReviewController").is_some()
}

#[cfg(target_os = "ios")]
fn request() -> Result<(), &'static str> {
    use crate::uikit::{class, main, top};
    use objc2::{msg_send, rc::Retained, runtime::AnyObject};
    main(|here| {
        let (window, _) = top(here)?;
        // SAFETY: main thread; the window's own scene, which the class method takes.
        unsafe {
            let scene: Option<Retained<AnyObject>> = msg_send![&*window, windowScene];
            let _: () = msg_send![class(c"SKStoreReviewController")?,
                requestReviewInScene: &*scene?];
        }
        Some(())
    })
    .unwrap_or(Some(()))
    .ok_or("could not ask for a review")
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn available() -> bool {
    false
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn request() -> Result<(), &'static str> {
    Err("unsupported")
}
