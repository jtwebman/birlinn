//! Android-specific activity lifecycle for notifications and ACTION_SEND.
use jni::{JNIEnv, objects::JObject};
#[cfg(feature = "sharing")]
static ACTIVITY: std::sync::Mutex<Option<(jni::JavaVM, jni::objects::WeakRef)>> =
    std::sync::Mutex::new(None);

#[cfg(any(feature = "sharing", feature = "notifications"))]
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
    #[cfg(feature = "sharing")]
    if let Ok(mut slot) = ACTIVITY.lock() {
        *slot = if active == 0 {
            None
        } else {
            env.new_weak_ref(activity)
                .ok()
                .flatten()
                .map(|weak| (vm, weak))
        };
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

#[cfg(feature = "sharing")]
pub fn share(text: &str) -> Result<(), &'static str> {
    let slot = ACTIVITY.lock().map_err(|_| "activity unavailable")?;
    let (vm, weak) = slot.as_ref().ok_or("activity paused")?;
    let mut env = vm.attach_current_thread().map_err(|_| "JVM unavailable")?;
    let result = env.with_local_frame(4, |env| -> jni::errors::Result<bool> {
        let Some(activity) = weak.upgrade_local(env)? else {
            return Ok(false);
        };
        let value = env.new_string(text)?;
        env.call_method(
            activity,
            "shareText",
            "(Ljava/lang/String;)Z",
            &[jni::objects::JValue::Object(&value)],
        )?
        .z()
    });
    if !matches!(result, Ok(true)) {
        let _ = env.exception_clear();
        return Err("could not open share chooser");
    }
    Ok(())
}
