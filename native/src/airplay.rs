//! The system's list of AirPlay screens on iOS. Nothing is available elsewhere.
//!
//! What the app plays with `AVPlayer`, as Rune's `Player` does, moves to the screen that the person
//! picks, and Control Center can move it as well. `Player::is_external_playback` says that it did.

/// Whether the list can be shown here.
#[must_use]
pub fn airplay_available() -> bool {
    available()
}

/// Shows the list over the app. On an iPad it points at `anchor`: the left, top, width and height
/// of the app's button in its window, in points. An error when no scene is shown.
pub fn airplay_pick(anchor: [f32; 4]) -> Result<(), &'static str> {
    pick(anchor)
}

#[cfg(target_os = "ios")]
#[link(name = "AVKit", kind = "framework")]
unsafe extern "C" {}

#[cfg(target_os = "ios")]
fn available() -> bool {
    crate::uikit::class(c"AVRoutePickerView").is_some()
}

#[cfg(target_os = "ios")]
fn pick(anchor: [f32; 4]) -> Result<(), &'static str> {
    use crate::uikit::{class, main, top};
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{MainThreadMarker, msg_send};
    use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize};
    use std::cell::RefCell;

    thread_local! {
        /// Kept: its button only works in a window, and the list points at it.
        static PICKER: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
    }

    fn show(anchor: [f32; 4], here: MainThreadMarker) -> Option<()> {
        let (window, _) = top(here)?;
        let [left, top, width, height] = anchor.map(f64::from);
        let frame = NSRect::new(NSPoint::new(left, top), NSSize::new(width, height));
        let picker = PICKER.with_borrow_mut(|kept| {
            if kept.is_none() {
                // SAFETY: main thread; the class makes its own view, which nothing else holds.
                *kept = unsafe {
                    let picker: Option<Retained<AnyObject>> =
                        msg_send![class(c"AVRoutePickerView")?, new];
                    let picker = picker?;
                    let _: () = msg_send![&*picker, setPrioritizesVideoDevices: true];
                    // The app draws the button and takes its touches.
                    let _: () = msg_send![&*picker, setAlpha: 0.02_f64];
                    let _: () = msg_send![&*picker, setUserInteractionEnabled: false];
                    let _: () = msg_send![&*picker, setAccessibilityElementsHidden: true];
                    Some(picker)
                };
            }
            kept.clone()
        })?;
        // SAFETY: main thread; the picker and the window are live views, and what the subviews are
        // is asked before one is pressed.
        unsafe {
            let _: () = msg_send![&*window, addSubview: &*picker];
            let _: () = msg_send![&*picker, setFrame: frame];
            let _: () = msg_send![&*picker, layoutIfNeeded];
            let inside: Retained<NSArray> = msg_send![&*picker, subviews];
            let control = class(c"UIControl")?;
            let button = inside.iter().find(|view| {
                let presses: bool = msg_send![&**view, isKindOfClass: control];
                presses
            })?;
            const TOUCH_UP_INSIDE: usize = 1 << 6;
            let _: () = msg_send![&*button, sendActionsForControlEvents: TOUCH_UP_INSIDE];
        }
        Some(())
    }

    main(move |here| show(anchor, here))
        .unwrap_or(Some(()))
        .ok_or("could not show the list of screens")
}

#[cfg(not(target_os = "ios"))]
fn available() -> bool {
    false
}

#[cfg(not(target_os = "ios"))]
fn pick(_: [f32; 4]) -> Result<(), &'static str> {
    Err("unsupported")
}
