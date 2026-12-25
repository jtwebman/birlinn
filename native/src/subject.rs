//! Subject isolation: a photo with its background taken away, through Google ML Kit's subject
//! segmentation on Android (Play services, whose model downloads on first use) and Vision's
//! foreground instance mask on iOS 17 and later (not in the Simulator, whose GPU the model
//! refuses). Elsewhere it is unavailable. Both calls block, so make them off the UI thread.

/// Why a photo was not isolated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unisolated {
    /// Not offered here: another platform, an emulator, iOS before 17, or no model yet.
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

/// `encoded` (PNG, JPEG or WebP), turned upright by its EXIF orientation, as a PNG whose alpha is the subject's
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

#[cfg(target_os = "ios")]
mod ios {
    use objc2::encode::{Encoding, RefEncode};
    use objc2::msg_send;
    use objc2::rc::{Allocated, Retained, autoreleasepool};
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSNumber, NSRect, NSString};
    use std::ptr;

    /// `CGImageRef`'s target.
    #[repr(C)]
    struct CGImage([u8; 0]);
    // SAFETY: the encoding CoreGraphics declares for `CGImageRef`.
    unsafe impl RefEncode for CGImage {
        const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGImage", &[]));
    }

    /// `CVPixelBufferRef`'s target.
    #[repr(C)]
    struct CVBuffer([u8; 0]);
    // SAFETY: the encoding CoreVideo declares for `CVPixelBufferRef`.
    unsafe impl RefEncode for CVBuffer {
        const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CVBuffer", &[]));
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGImageGetWidth(image: *mut CGImage) -> usize;
        fn CGImageGetHeight(image: *mut CGImage) -> usize;
        fn CGImageRelease(image: *mut CGImage);
    }

    #[link(name = "CoreVideo", kind = "framework")]
    unsafe extern "C" {
        fn CVPixelBufferRelease(buffer: *mut CVBuffer);
    }

    #[link(name = "CoreImage", kind = "framework")]
    unsafe extern "C" {
        static kCIImageApplyOrientationProperty: &'static NSString;
    }

    #[link(name = "UIKit", kind = "framework")]
    unsafe extern "C" {
        fn UIImagePNGRepresentation(image: *const AnyObject) -> *mut NSData;
    }

    #[link(name = "Vision", kind = "framework")]
    unsafe extern "C" {}

    /// A `CGImageRef` this code created, released when dropped.
    struct Owned(*mut CGImage);

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: the pointer came from a +1 `createCGImage:fromRect:` and is released once.
            unsafe { CGImageRelease(self.0) };
        }
    }

    /// The mask `generateScaledMaskForImageForInstances:` hands over at +1, released when dropped.
    struct Mask(*mut CVBuffer);

    impl Drop for Mask {
        fn drop(&mut self) {
            // SAFETY: the pointer came from a +1 (`CF_RETURNS_RETAINED`) call and is released once.
            unsafe { CVPixelBufferRelease(self.0) };
        }
    }

    pub(super) fn available() -> bool {
        AnyClass::get(c"VNGenerateForegroundInstanceMaskRequest").is_some()
    }

    pub(super) fn isolate(encoded: &[u8]) -> Vec<u8> {
        if !available() {
            return vec![4];
        }
        // SAFETY: every message below is sent to a live object of the class it names, with the
        // argument types its header declares; the pool drains what they autorelease.
        autoreleasepool(|_| unsafe { cut(encoded) }.unwrap_or_else(|why| vec![why]))
    }

    fn class(name: &std::ffi::CStr) -> Result<&'static AnyClass, u8> {
        AnyClass::get(name).ok_or(4)
    }

    /// Drops' `SubjectIsolationHandler.performIsolation` with `cropToBounds: false`: the image
    /// turned upright, Vision's mask of every instance at its size, feathered by a blur of 0.3%
    /// of its longer side, and the image blended through it onto clear, as a PNG.
    unsafe fn cut(encoded: &[u8]) -> Result<Vec<u8>, u8> {
        const FAILED: u8 = 3;
        let ci_image = class(c"CIImage")?;
        let data = NSData::with_bytes(encoded);
        let upright = NSNumber::new_bool(true);
        // SAFETY: the CoreImage key is an immutable framework constant.
        let key = unsafe { kCIImageApplyOrientationProperty };
        let options = NSDictionary::<NSString, AnyObject>::from_slices(&[key], &[&*upright]);
        let read: Option<Retained<AnyObject>> =
            unsafe { msg_send![ci_image, imageWithData: &*data, options: &*options] };
        let read = read.ok_or(FAILED)?;
        let context: Retained<AnyObject> = unsafe { msg_send![class(c"CIContext")?, context] };
        let extent: NSRect = unsafe { msg_send![&*read, extent] };
        let image: *mut CGImage =
            unsafe { msg_send![&*context, createCGImage: &*read, fromRect: extent] };
        if image.is_null() {
            return Err(FAILED);
        }
        let image = Owned(image);

        let request: Retained<AnyObject> =
            unsafe { msg_send![class(c"VNGenerateForegroundInstanceMaskRequest")?, new] };
        let handler: Allocated<AnyObject> =
            unsafe { msg_send![class(c"VNImageRequestHandler")?, alloc] };
        let none = NSDictionary::<NSString, AnyObject>::new();
        let handler: Retained<AnyObject> =
            unsafe { msg_send![handler, initWithCGImage: image.0, options: &*none] };
        let requests = NSArray::from_slice(&[&*request]);
        let done: Result<(), Retained<NSError>> =
            unsafe { msg_send![&*handler, performRequests: &*requests, error: _] };
        done.map_err(|_| FAILED)?;
        let results: Option<Retained<AnyObject>> = unsafe { msg_send![&*request, results] };
        let observation: Option<Retained<AnyObject>> = match results {
            Some(results) => unsafe { msg_send![&*results, firstObject] },
            None => None,
        };
        let observation = observation.ok_or(1)?;
        let instances: Retained<AnyObject> = unsafe { msg_send![&*observation, allInstances] };
        let mask: *mut CVBuffer = unsafe {
            msg_send![&*observation, generateScaledMaskForImageForInstances: &*instances,
                fromRequestHandler: &*handler, error: ptr::null_mut::<*mut AnyObject>()]
        };
        if mask.is_null() {
            return Err(FAILED);
        }
        let buffer = Mask(mask);

        let mask: Option<Retained<AnyObject>> =
            unsafe { msg_send![ci_image, imageWithCVPixelBuffer: buffer.0] };
        let original: Option<Retained<AnyObject>> =
            unsafe { msg_send![ci_image, imageWithCGImage: image.0] };
        let (mask, original) = (mask.ok_or(FAILED)?, original.ok_or(FAILED)?);
        let (width, height) = unsafe { (CGImageGetWidth(image.0), CGImageGetHeight(image.0)) };
        #[allow(clippy::cast_precision_loss)]
        let feather = width.max(height) as f64 * 0.003;
        let whole: NSRect = unsafe { msg_send![&*original, extent] };
        let blurred: Retained<AnyObject> =
            unsafe { msg_send![&*mask, imageByApplyingGaussianBlurWithSigma: feather] };
        let feathered: Retained<AnyObject> =
            unsafe { msg_send![&*blurred, imageByCroppingToRect: whole] };
        let blend: Option<Retained<AnyObject>> = unsafe {
            msg_send![class(c"CIFilter")?, filterWithName: &*NSString::from_str("CIBlendWithMask")]
        };
        let blend = blend.ok_or(FAILED)?;
        let masked: Option<Retained<AnyObject>> = unsafe {
            let _: () = msg_send![&*blend, setValue: &*original, forKey: &*NSString::from_str("inputImage")];
            let _: () = msg_send![&*blend, setValue: &*feathered, forKey: &*NSString::from_str("inputMaskImage")];
            msg_send![&*blend, outputImage]
        };
        let masked = masked.ok_or(FAILED)?;
        let out: *mut CGImage =
            unsafe { msg_send![&*context, createCGImage: &*masked, fromRect: whole] };
        if out.is_null() {
            return Err(FAILED);
        }
        let out = Owned(out);
        let picture: Option<Retained<AnyObject>> =
            unsafe { msg_send![class(c"UIImage")?, imageWithCGImage: out.0] };
        let picture = picture.ok_or(FAILED)?;
        let png = unsafe { UIImagePNGRepresentation(&*picture) };
        if png.is_null() {
            return Err(FAILED);
        }
        // SAFETY: a non-null autoreleased NSData, alive until the pool drains.
        let png = unsafe { &*png }.to_vec();
        let mut reply = Vec::with_capacity(png.len() + 1);
        reply.push(0);
        reply.extend_from_slice(&png);
        Ok(reply)
    }
}

#[cfg(target_os = "android")]
use android::{available, isolate};

#[cfg(target_os = "ios")]
use ios::{available, isolate};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn available() -> bool {
    false
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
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
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn elsewhere_it_is_unavailable() {
        assert!(!subject_isolation_available());
        assert_eq!(isolate_subject(b"png"), Err(Unisolated::Unavailable));
    }

    // Run on a booted Simulator: `cargo test --target aarch64-apple-ios-sim --features
    // subject-isolation --no-run`, then `xcrun simctl spawn <udid> <test binary>`.
    #[cfg(target_os = "ios")]
    #[test]
    fn vision_refuses_what_it_cannot_read_and_the_simulator_has_no_model() {
        assert!(subject_isolation_available());
        assert_eq!(isolate_subject(b"png"), Err(Unisolated::Failed));
        // A 2x1 white PNG.
        let png = [
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52,
            0, 0, 0, 2, 0, 0, 0, 1, 8, 0, 0, 0, 0, 0xd1, 0x49, 0x20, 0x56, 0, 0, 0, 0x0b, 0x49,
            0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xff, 0x1f, 0, 0x03, 0, 0x01, 0xff, 0xfc,
            0x25, 0xdc, 0x51, 0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        let answer = isolate_subject(&png);
        eprintln!(
            "vision on a white picture: {:?}",
            answer.as_ref().map(Vec::len)
        );
        assert!(matches!(
            answer,
            Err(Unisolated::Failed | Unisolated::NoSubject)
        ));
    }
}
