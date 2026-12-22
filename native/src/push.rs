//! The platform's push token, FCM's on Android, and the data of a tapped push, both handed over
//! by BirlinnPush.
use std::sync::Mutex;

struct Push {
    token: Option<String>,
    tapped: Option<Vec<(String, String)>>,
    wake: Option<rune::Waker>,
}

static PUSH: Mutex<Push> = Mutex::new(Push {
    token: None,
    tapped: None,
    wake: None,
});

fn push() -> std::sync::MutexGuard<'static, Push> {
    PUSH.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The latest push token, `None` until the platform gives one. The `wake` of the latest call
/// runs each time a new token or a tapped push arrives, from whichever thread brings it.
pub fn push_token(wake: &rune::Waker) -> Option<String> {
    let mut push = push();
    push.wake = Some(std::sync::Arc::clone(wake));
    push.token.clone()
}

/// The data of the push notification the user tapped to open the app, as key and value pairs,
/// once: a second call answers `None` until another tap. Firebase's own `google.*`, `from` and
/// `collapse_key` entries are left out. A cold start's tap arrives before the app runs, so read
/// it at startup and on each wake of `push_token`. Any app can start the launcher activity with
/// these extras, so treat the data as a deep link: untrusted input to check.
pub fn push_tapped() -> Option<Vec<(String, String)>> {
    push().tapped.take()
}

#[cfg(any(target_os = "android", test))]
fn arrived(token: String) {
    let wake = {
        let mut push = push();
        if push.token.as_deref() == Some(token.as_str()) {
            return;
        }
        push.token = Some(token);
        push.wake.clone()
    };
    if let Some(wake) = wake {
        wake();
    }
}

#[cfg(any(target_os = "android", test))]
fn tapped(data: Vec<(String, String)>) {
    let wake = {
        let mut push = push();
        push.tapped = Some(data);
        push.wake.clone()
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

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_host_BirlinnPush_tap(
    mut env: jni::JNIEnv,
    _: jni::objects::JClass,
    keys: jni::objects::JObjectArray,
    values: jni::objects::JObjectArray,
) {
    let mut strings = |array: &jni::objects::JObjectArray| -> Option<Vec<String>> {
        let length = env.get_array_length(array).ok()?;
        (0..length)
            .map(|at| {
                let item =
                    jni::objects::JString::from(env.get_object_array_element(array, at).ok()?);
                env.get_string(&item).ok().map(Into::into)
            })
            .collect()
    };
    match (strings(&keys), strings(&values)) {
        (Some(keys), Some(values)) => tapped(keys.into_iter().zip(values).collect()),
        _ => {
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
    fn a_new_token_or_a_tap_wakes_the_app_and_a_tap_is_taken_once() {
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

        assert_eq!(push_tapped(), None);
        tapped(vec![("type".into(), "drops.dropLike".into())]);
        assert_eq!(woken.load(Ordering::SeqCst), 3);
        assert_eq!(
            push_tapped(),
            Some(vec![("type".into(), "drops.dropLike".into())])
        );
        assert_eq!(push_tapped(), None, "taken once");
    }
}
