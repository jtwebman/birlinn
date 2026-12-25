//! Android-specific activity lifecycle for notifications, ACTION_SEND, web pages, contacts and
//! launcher icons.
use jni::{JNIEnv, objects::JObject};
#[cfg(any(
    feature = "sharing",
    feature = "web",
    feature = "contacts",
    feature = "app-icons",
    feature = "push",
    feature = "review"
))]
static ACTIVITY: std::sync::Mutex<Option<std::sync::Arc<Bound>>> = std::sync::Mutex::new(None);

#[cfg(any(
    feature = "sharing",
    feature = "web",
    feature = "contacts",
    feature = "app-icons",
    feature = "push",
    feature = "review"
))]
struct Bound {
    vm: jni::JavaVM,
    activity: jni::objects::WeakRef,
    resumed: bool,
}

#[cfg(any(
    feature = "sharing",
    feature = "notifications",
    feature = "web",
    feature = "contacts",
    feature = "app-icons",
    feature = "push",
    feature = "review"
))]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_host_BirlinnActivity_bindHost(
    env: JNIEnv,
    activity: JObject,
    active: jni::sys::jboolean,
) {
    let Ok(vm) = env.get_java_vm() else { return };
    #[cfg(feature = "notifications")]
    // SAFETY: this is an instance method called by BirlinnActivity on the JVM UI thread.
    unsafe {
        if active != 0 {
            rune_notify::android::init(vm.get_java_vm_pointer().cast(), activity.as_raw().cast());
        } else {
            rune_notify::android::set_activity(std::ptr::null_mut());
        }
    }
    #[cfg(any(
        feature = "sharing",
        feature = "web",
        feature = "contacts",
        feature = "app-icons",
        feature = "push",
        feature = "review"
    ))]
    if let Ok(mut slot) = ACTIVITY.lock() {
        let weak = env.new_weak_ref(activity).ok().flatten();
        *slot = weak.map(|activity| {
            std::sync::Arc::new(Bound {
                vm,
                activity,
                resumed: active != 0,
            })
        });
    }
}

/// Gives ndk-context the JVM and the application context, which outlives every activity, once.
/// BirlinnActivity calls this from onCreate before Rune starts the app.
#[cfg(feature = "android-context")]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_host_BirlinnActivity_bindContext(
    mut env: JNIEnv,
    activity: JObject,
) {
    static APPLICATION: std::sync::OnceLock<Option<jni::objects::GlobalRef>> =
        std::sync::OnceLock::new();
    APPLICATION.get_or_init(|| {
        let vm = env.get_java_vm().ok()?;
        let context = env
            .call_method(
                &activity,
                "getApplicationContext",
                "()Landroid/content/Context;",
                &[],
            )
            .and_then(|value| value.l())
            .and_then(|context| env.new_global_ref(context));
        let Ok(context) = context else {
            // Never return to Java with the exception still pending.
            let _ = env.exception_clear();
            return None;
        };
        // SAFETY: the JavaVM pointer lives for the process, and the global reference is kept in
        // APPLICATION for the process, so both stay valid as ndk-context requires. OnceLock runs
        // this at most once, and a second initialization would panic.
        unsafe {
            ndk_context::initialize_android_context(
                vm.get_java_vm_pointer().cast(),
                context.as_obj().as_raw().cast(),
            );
        }
        Some(context)
    });
}

#[cfg(feature = "notifications")]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_host_BirlinnActivity_notificationPermission(
    _: JNIEnv,
    _: JObject,
    code: i32,
    result: i32,
) {
    let values = if result == 1 {
        &[][..]
    } else {
        std::slice::from_ref(&result)
    };
    rune_notify::android::on_request_permissions_result(
        code,
        &["android.permission.POST_NOTIFICATIONS"],
        values,
    );
}

/// Calls a method of the resumed activity that takes strings and returns a boolean; false when
/// none is resumed or the call threw.
#[cfg(any(
    feature = "sharing",
    feature = "web",
    feature = "contacts",
    feature = "app-icons",
    feature = "push",
    feature = "review"
))]
pub fn call(method: &str, signature: &str, args: &[&str]) -> bool {
    with_activity(bound(true), method, signature, args, |_, value| value.z()) == Some(true)
}

/// Calls a method of the resumed activity that takes strings and returns a string; `None` when
/// none is resumed, the call threw or it returned null.
#[cfg(any(feature = "app-icons", feature = "push"))]
pub fn call_string(method: &str, signature: &str, args: &[&str]) -> Option<String> {
    with_activity(bound(true), method, signature, args, string).flatten()
}

/// As [`call_string`], on a paused activity too, for what needs no window: `None` only before the
/// first activity's `onCreate` or after the last is gone, or as `call_string` when one is there.
#[cfg(feature = "contacts")]
pub fn call_string_paused(method: &str, signature: &str, args: &[&str]) -> Option<String> {
    with_activity(bound(false), method, signature, args, string).flatten()
}

#[cfg(any(feature = "contacts", feature = "app-icons", feature = "push"))]
fn string(
    env: &mut JNIEnv,
    value: jni::objects::JValueOwned,
) -> jni::errors::Result<Option<String>> {
    let text = jni::objects::JString::from(value.l()?);
    if text.is_null() {
        return Ok(None);
    }
    Ok(Some(env.get_string(&text)?.into()))
}

// Taken out of the lock, so a slow call holds up neither the other calls nor the activity's pause.
#[cfg(any(
    feature = "sharing",
    feature = "web",
    feature = "contacts",
    feature = "app-icons",
    feature = "push",
    feature = "review"
))]
fn bound(resumed: bool) -> Option<std::sync::Arc<Bound>> {
    let slot = ACTIVITY.lock().ok()?;
    slot.clone().filter(|bound| bound.resumed || !resumed)
}

#[cfg(any(
    feature = "sharing",
    feature = "web",
    feature = "contacts",
    feature = "app-icons",
    feature = "push",
    feature = "review"
))]
fn with_activity<T>(
    bound: Option<std::sync::Arc<Bound>>,
    method: &str,
    signature: &str,
    args: &[&str],
    answer: impl FnOnce(&mut JNIEnv, jni::objects::JValueOwned) -> jni::errors::Result<T>,
) -> Option<T> {
    let bound = bound?;
    let mut env = bound.vm.attach_current_thread().ok()?;
    let result = env.with_local_frame(8, |env| -> jni::errors::Result<Option<T>> {
        let Some(activity) = bound.activity.upgrade_local(env)? else {
            return Ok(None);
        };
        let mut values = vec![];
        for arg in args {
            values.push(JObject::from(env.new_string(arg)?));
        }
        let args: Vec<_> = values.iter().map(jni::objects::JValue::Object).collect();
        let value = env.call_method(activity, method, signature, &args)?;
        answer(env, value).map(Some)
    });
    match result {
        Ok(Some(value)) => Some(value),
        Ok(None) | Err(_) => {
            let _ = env.exception_clear();
            None
        }
    }
}

#[cfg(feature = "sharing")]
pub fn share(text: &str) -> Result<(), &'static str> {
    if call("shareText", "(Ljava/lang/String;)Z", &[text]) {
        Ok(())
    } else {
        Err("could not open share chooser")
    }
}
