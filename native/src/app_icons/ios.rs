//! iOS's alternate icons, from `icons` in `[ios]`: the CLI lists them in Info.plist by id.
use super::DEFAULT_APP_ICON;
use crate::uikit::{class, main};
use block2::RcBlock;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSBundle, NSDictionary, NSError, NSString};
use std::sync::Mutex;

/// The choice iOS is still switching to.
static CHOSEN: Mutex<Option<String>> = Mutex::new(None);

fn chosen() -> std::sync::MutexGuard<'static, Option<String>> {
    CHOSEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The application, where icons can be switched.
fn app() -> Option<Retained<AnyObject>> {
    // SAFETY: called on the main thread; the shared application lives as long as the app.
    unsafe {
        let app: Option<Retained<AnyObject>> =
            msg_send![class(c"UIApplication")?, sharedApplication];
        app.filter(|app| msg_send![&**app, supportsAlternateIcons])
    }
}

pub(super) fn current() -> Option<String> {
    main(|_| {
        let app = app()?;
        // SAFETY: main thread, a live UIApplication.
        let name: Option<Retained<NSString>> = unsafe { msg_send![&*app, alternateIconName] };
        let shown = || name.map_or(DEFAULT_APP_ICON.to_owned(), |name| name.to_string());
        Some(chosen().clone().unwrap_or_else(shown))
    })?
}

/// Whether Info.plist lists the alternate icon `name`.
fn listed(name: &NSString) -> bool {
    let entry = |dictionary: &AnyObject, key: &str| -> Option<Retained<AnyObject>> {
        dictionary
            .downcast_ref::<NSDictionary>()?
            .objectForKey(&NSString::from_str(key))
    };
    NSBundle::mainBundle()
        .objectForInfoDictionaryKey(&NSString::from_str("CFBundleIcons"))
        .and_then(|icons| entry(&icons, "CFBundleAlternateIcons"))
        .and_then(|icons| entry(&icons, &name.to_string()))
        .is_some()
}

pub(super) fn set(id: &str) -> Result<(), &'static str> {
    let id = id.to_owned();
    main(move |_| {
        let app = app().ok_or("this device can't switch icons")?;
        let name = (id != DEFAULT_APP_ICON).then(|| NSString::from_str(&id));
        if name.as_deref().is_some_and(|name| !listed(name)) {
            return Err("the app has no such icon");
        }
        *chosen() = Some(id);
        let done = RcBlock::new(|error: *mut NSError| {
            // SAFETY: the completion's error is live, or null when the icon changed.
            if let Some(error) = unsafe { error.as_ref() } {
                eprintln!(
                    "the app icon did not change: {}",
                    error.localizedDescription()
                );
            }
            *chosen() = None;
        });
        // SAFETY: main thread; UIKit copies the block and calls it once.
        let _: () = unsafe {
            msg_send![&*app, setAlternateIconName: name.as_deref(), completionHandler: &*done]
        };
        Ok(())
    })
    .unwrap_or(Ok(()))
}
