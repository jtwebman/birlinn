//! Subject isolation: a photo with its background taken away, through Google ML Kit's subject
//! segmentation on Android (Play services, whose model downloads on first use). Elsewhere it is
//! unavailable. Both calls block, so make them off the UI thread.

/// Why a photo was not isolated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unisolated {
    /// Not offered here: another platform, an emulator, or no Play services.
    Unavailable,
    /// The model is still downloading; try again in a moment.
    Preparing,
    /// The photo holds no subject to keep.
    NoSubject,
    /// The photo could not be read or the segmentation failed.
    Failed,
}

/// Whether isolation can run now. On Android a missing model starts downloading in the
/// background, so a later call may answer true.
#[must_use]
pub fn subject_isolation_available() -> bool {
    available()
}

/// `encoded` (PNG, JPEG or WebP) as a PNG of the same size whose alpha is the subject's
/// confidence: opaque on the subject, clear on the background, soft at its edge.
pub fn isolate_subject(encoded: &[u8]) -> Result<Vec<u8>, Unisolated> {
    answer(&isolate(encoded))
}

fn answer(reply: &[u8]) -> Result<Vec<u8>, Unisolated> {
    match reply.split_first() {
        Some((0, png)) if !png.is_empty() => Ok(png.to_vec()),
        Some((1, _)) => Err(Unisolated::NoSubject),
        Some((2, _)) => Err(Unisolated::Preparing),
        Some((4, _)) | None => Err(Unisolated::Unavailable),
        Some(_) => Err(Unisolated::Failed),
    }
}

#[cfg(target_os = "android")]
mod android {
    use jni::objects::{GlobalRef, JClass, JValue};
    use jni::{JNIEnv, JavaVM};

    static CLASS: std::sync::OnceLock<(JavaVM, GlobalRef)> = std::sync::OnceLock::new();

    #[unsafe(no_mangle)]
    extern "system" fn Java_dev_birlinn_host_BirlinnSubject_bind(env: JNIEnv, class: JClass) {
        if let (Ok(vm), Ok(class)) = (env.get_java_vm(), env.new_global_ref(class)) {
            let _ = CLASS.set((vm, class));
        }
    }

    pub(super) fn available() -> bool {
        let Some((vm, class)) = CLASS.get() else {
            return false;
        };
        let Ok(mut env) = vm.attach_current_thread() else {
            return false;
        };
        let class: &JClass = class.as_obj().into();
        let answer = env
            .call_static_method(class, "available", "()Z", &[])
            .and_then(|value| value.z());
        answer.unwrap_or_else(|_| {
            let _ = env.exception_clear();
            false
        })
    }

    pub(super) fn isolate(encoded: &[u8]) -> Vec<u8> {
        let Some((vm, class)) = CLASS.get() else {
            return Vec::new();
        };
        let Ok(mut env) = vm.attach_current_thread() else {
            return Vec::new();
        };
        let reply = env.with_local_frame(4, |env| -> jni::errors::Result<Vec<u8>> {
            let bytes = env.byte_array_from_slice(encoded)?;
            let class: &JClass = class.as_obj().into();
            let reply = env
                .call_static_method(class, "isolate", "([B)[B", &[JValue::Object(&bytes)])?
                .l()?;
            env.convert_byte_array(jni::objects::JByteArray::from(reply))
        });
        reply.unwrap_or_else(|_| {
            let _ = env.exception_clear();
            vec![3]
        })
    }
}

#[cfg(target_os = "android")]
use android::{available, isolate};

#[cfg(not(target_os = "android"))]
fn available() -> bool {
    false
}

#[cfg(not(target_os = "android"))]
fn isolate(_: &[u8]) -> Vec<u8> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_reply_reads_as_a_png_or_why_not() {
        assert_eq!(answer(&[0, 0x89, b'P']), Ok(vec![0x89, b'P']));
        assert_eq!(answer(&[0]), Err(Unisolated::Failed));
        assert_eq!(answer(&[1]), Err(Unisolated::NoSubject));
        assert_eq!(answer(&[2]), Err(Unisolated::Preparing));
        assert_eq!(answer(&[3]), Err(Unisolated::Failed));
        assert_eq!(answer(&[4]), Err(Unisolated::Unavailable));
        assert_eq!(answer(&[]), Err(Unisolated::Unavailable));
        assert!(!subject_isolation_available());
        assert_eq!(isolate_subject(b"png"), Err(Unisolated::Unavailable));
    }
}
