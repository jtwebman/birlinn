//! The platform's push token: FCM's on Android, handed over by BirlinnPushService.
use std::sync::Mutex;

static TOKEN: Mutex<(Option<String>, Option<rune::Waker>)> = Mutex::new((None, None));

/// The latest push token, `None` until the platform gives one. The `wake` of the latest call
/// runs each time a new one arrives, from whichever thread brings it.
pub fn push_token(wake: &rune::Waker) -> Option<String> {
    let mut slot = TOKEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    slot.1 = Some(std::sync::Arc::clone(wake));
    slot.0.clone()
}

#[cfg(any(target_os = "android", test))]
fn arrived(token: String) {
    let wake = {
        let mut slot = TOKEN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if slot.0.as_deref() == Some(token.as_str()) {
            return;
        }
        slot.0 = Some(token);
        slot.1.clone()
    };
    if let Some(wake) = wake {
        wake();
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_host_BirlinnPush_token(
    mut env: jni::JNIEnv,
    _: jni::objects::JClass,
    token: jni::objects::JString,
) {
    match env.get_string(&token) {
        Ok(token) => arrived(token.into()),
        Err(_) => {
            let _ = env.exception_clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn a_new_token_wakes_the_app_and_the_same_one_again_does_not() {
        let woken = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&woken);
        let wake: rune::Waker = Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(push_token(&wake), None);
        arrived("first".into());
        arrived("first".into());
        assert_eq!(push_token(&wake).as_deref(), Some("first"));
        arrived("second".into());
        assert_eq!(push_token(&wake).as_deref(), Some("second"));
        assert_eq!(woken.load(Ordering::SeqCst), 2);
    }
}
