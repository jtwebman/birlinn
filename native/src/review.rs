//! The store's own rating dialog: Play's in-app review on Android. The store decides whether
//! the dialog shows and never says, so a request answers only whether it was made. Android only;
//! elsewhere nothing is available.

/// Whether the store's rating dialog can be asked for here: on Android, with the Play Store
/// installed. Play shows nothing to an app it did not install.
#[must_use]
pub fn review_available() -> bool {
    available()
}

/// Asks the store to show its rating dialog over the app. An error when no activity is shown.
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

#[cfg(not(target_os = "android"))]
fn available() -> bool {
    false
}

#[cfg(not(target_os = "android"))]
fn request() -> Result<(), &'static str> {
    Err("unsupported")
}
