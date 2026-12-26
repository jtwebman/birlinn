//! UIKit for the iOS providers: work on the main thread, and the screen to present over.
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{MainThreadMarker, msg_send};
use objc2_foundation::{NSArray, NSOperationQueue};
use std::cell::Cell;

/// Runs `work` on the main thread: now when this is it, else once it is free, answering `None`.
pub fn main<T>(work: impl FnOnce(MainThreadMarker) -> T + Send + 'static) -> Option<T> {
    if let Some(here) = MainThreadMarker::new() {
        return Some(work(here));
    }
    let work = Cell::new(Some(work));
    let block = RcBlock::new(move || {
        if let (Some(work), Some(here)) = (work.take(), MainThreadMarker::new()) {
            work(here);
        }
    });
    // SAFETY: the block is run once, on the main queue, and what it holds is `Send`.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
    None
}

/// The class `name`, `None` where this iOS or its framework hasn't it.
pub fn class(name: &std::ffi::CStr) -> Option<&'static AnyClass> {
    AnyClass::get(name)
}

/// The app's window and the view controller shown on top in it, `None` with no scene connected.
pub fn top(_: MainThreadMarker) -> Option<(Retained<AnyObject>, Retained<AnyObject>)> {
    // SAFETY: main thread; each message goes to a live object of the class it names.
    unsafe {
        let app: Retained<AnyObject> = msg_send![class(c"UIApplication")?, sharedApplication];
        let scenes: Retained<AnyObject> = msg_send![&*app, connectedScenes];
        let scenes: Retained<NSArray> = msg_send![&*scenes, allObjects];
        let windowed = class(c"UIWindowScene")?;
        let window = scenes
            .iter()
            .find_map(|scene| -> Option<Retained<AnyObject>> {
                let has_windows: bool = msg_send![&*scene, isKindOfClass: windowed];
                if has_windows {
                    msg_send![&*scene, keyWindow]
                } else {
                    None
                }
            })?;
        let root: Option<Retained<AnyObject>> = msg_send![&*window, rootViewController];
        let mut shown = root?;
        while let Some(over) = presented(&shown) {
            shown = over;
        }
        Some((window, shown))
    }
}

/// What `shown` presents, unless it is on its way out.
unsafe fn presented(shown: &AnyObject) -> Option<Retained<AnyObject>> {
    // SAFETY: as in `top`.
    unsafe {
        let over: Option<Retained<AnyObject>> = msg_send![shown, presentedViewController];
        over.filter(|over| {
            let leaving: bool = msg_send![&**over, isBeingDismissed];
            !leaving
        })
    }
}

/// Presents `page` over whatever is shown on top; false with nothing to present over.
pub fn present(page: &AnyObject, here: MainThreadMarker) -> bool {
    let Some((_, top)) = top(here) else {
        return false;
    };
    // SAFETY: main thread, both live view controllers.
    unsafe {
        let _: () = msg_send![&*top, presentViewController: page, animated: true,
            completion: std::ptr::null::<AnyObject>()];
    }
    true
}
