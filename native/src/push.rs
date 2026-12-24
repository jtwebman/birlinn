//! The platform's push token, FCM's on Android, the data of a tapped push and of each push
//! that reached the running app, all handed over by BirlinnPush, and whether the app may show
//! notifications: the system prompt that asks and the app's notification settings.
use std::sync::Mutex;

/// Where the app stands with showing notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushPermission {
    /// Never refused: [`push_permission_request`] shows the system prompt.
    NotAsked,
    /// Refused once, and the system will still ask again.
    Denied,
    /// Refused for good, turned off in the settings, or not offered here: only the system
    /// settings can turn notifications on now.
    Blocked,
    Granted,
}

static ASKED: Mutex<Option<rune::Waker>> = Mutex::new(None);

/// Whether the app may show notifications now; `None` while no activity is shown to ask, as
/// before the first resume. Android cannot tell "never asked" from "refused for good" without
/// asking, so the host remembers a refusal; a prompt dismissed without an answer leaves it
/// [`PushPermission::NotAsked`].
#[must_use]
pub fn push_permission() -> Option<PushPermission> {
    permission()
}

/// Shows the system prompt for notifications (Android 13 and later); `wake` runs once it is
/// answered, when [`push_permission`] reads the answer. An error when no activity is shown or
/// the system has no prompt.
pub fn push_permission_request(wake: &rune::Waker) -> Result<(), &'static str> {
    let mut slot = ASKED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *slot = Some(std::sync::Arc::clone(wake));
    let asked = request();
    if asked.is_err() {
        *slot = None;
    }
    asked
}

/// Opens the app's notification settings, where notifications refused for good can be turned on.
pub fn push_settings() -> Result<(), &'static str> {
    settings()
}

#[cfg(target_os = "android")]
fn permission() -> Option<PushPermission> {
    Some(
        match crate::host::call_string("pushPermission", "()Ljava/lang/String;", &[])?.as_str() {
            "granted" => PushPermission::Granted,
            "not_asked" => PushPermission::NotAsked,
            "denied" => PushPermission::Denied,
            _ => PushPermission::Blocked,
        },
    )
}

#[cfg(target_os = "android")]
fn request() -> Result<(), &'static str> {
    if crate::host::call("requestPush", "()Z", &[]) {
        Ok(())
    } else {
        Err("could not ask for notifications")
    }
}

#[cfg(target_os = "android")]
fn settings() -> Result<(), &'static str> {
    if crate::host::call("openPushSettings", "()Z", &[]) {
        Ok(())
    } else {
        Err("could not open the notification settings")
    }
}

#[cfg(not(target_os = "android"))]
fn permission() -> Option<PushPermission> {
    Some(PushPermission::Blocked)
}

#[cfg(not(target_os = "android"))]
fn request() -> Result<(), &'static str> {
    Err("unsupported")
}

#[cfg(not(target_os = "android"))]
fn settings() -> Result<(), &'static str> {
    Err("unsupported")
}

#[cfg(any(target_os = "android", test))]
fn answered() {
    let wake = ASKED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    if let Some(wake) = wake {
        wake();
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_host_BirlinnActivity_pushAnswered(
    _: jni::JNIEnv,
    _: jni::objects::JObject,
) {
    answered();
}

type Data = Vec<(String, String)>;

struct Push {
    token: Option<String>,
    tapped: Option<Data>,
    received: Vec<Data>,
    wake: Option<rune::Waker>,
}

static PUSH: Mutex<Push> = Mutex::new(Push {
    token: None,
    tapped: None,
    received: Vec::new(),
    wake: None,
});

/// How many received pushes wait for the app at most; older ones go first.
#[cfg(any(target_os = "android", test))]
const RECEIVED_HELD: usize = 64;

fn push() -> std::sync::MutexGuard<'static, Push> {
    PUSH.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The latest push token, `None` until the platform gives one. The `wake` of the latest call
/// runs each time a new token, a tapped push or a received one arrives, from whichever thread
/// brings it.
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

/// The data of each push that reached the app, oldest first, since the last call: FCM hands over
/// a message with a `notification` payload only while the app is in the foreground (in the
/// background Firebase shows it instead), and a data-only one at any time, one that started the
/// process before the app's library loaded included. At most the last 64 are held. Firebase's own entries are not part of `RemoteMessage.data`.
/// Read on each wake of `push_token`.
pub fn push_received() -> Vec<Vec<(String, String)>> {
    std::mem::take(&mut push().received)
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
fn tapped(data: Data) {
    let wake = {
        let mut push = push();
        push.tapped = Some(data);
        push.wake.clone()
    };
    if let Some(wake) = wake {
        wake();
    }
}

#[cfg(any(target_os = "android", test))]
fn received(data: Data) {
    let wake = {
        let mut push = push();
        if push.received.len() == RECEIVED_HELD {
            push.received.remove(0);
        }
        push.received.push(data);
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
fn pairs(
    env: &mut jni::JNIEnv,
    keys: &jni::objects::JObjectArray,
    values: &jni::objects::JObjectArray,
) -> Option<Data> {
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
    let data = strings(keys).and_then(|keys| {
        let values = strings(values)?;
        Some(keys.into_iter().zip(values).collect())
    });
    if data.is_none() {
        let _ = env.exception_clear();
    }
    data
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_host_BirlinnPush_tap(
    mut env: jni::JNIEnv,
    _: jni::objects::JClass,
    keys: jni::objects::JObjectArray,
    values: jni::objects::JObjectArray,
) {
    if let Some(data) = pairs(&mut env, &keys, &values) {
        tapped(data);
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_host_BirlinnPush_received(
    mut env: jni::JNIEnv,
    _: jni::objects::JClass,
    keys: jni::objects::JObjectArray,
    values: jni::objects::JObjectArray,
) {
    if let Some(data) = pairs(&mut env, &keys, &values) {
        received(data);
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

        assert!(push_received().is_empty());
        received(vec![("type".into(), "first".into())]);
        received(vec![("type".into(), "second".into())]);
        assert_eq!(woken.load(Ordering::SeqCst), 5);
        assert_eq!(
            push_received(),
            vec![
                vec![("type".into(), "first".into())],
                vec![("type".into(), "second".into())],
            ]
        );
        assert!(push_received().is_empty(), "taken once");
        assert!(push_permission_request(&wake).is_err());
        assert_eq!(push_permission(), Some(PushPermission::Blocked));
        answered();
        assert_eq!(woken.load(Ordering::SeqCst), 5, "a failed request wakes nobody");
        *ASKED.lock().unwrap() = Some(Arc::clone(&wake));
        answered();
        answered();
        assert_eq!(woken.load(Ordering::SeqCst), 6, "an answer wakes once");
        for at in 0..=RECEIVED_HELD {
            received(vec![("at".into(), at.to_string())]);
        }
        let held = push_received();
        assert_eq!(held.len(), RECEIVED_HELD);
        assert_eq!(held[0], vec![("at".into(), "1".into())], "the oldest went");
    }
}
