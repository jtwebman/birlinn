//! Photos in the formats the system reads and most code does not (HEIC, AVIF, WebP), through
//! `AImageDecoder` on Android and ImageIO on iOS and macOS. Elsewhere none is read. The call
//! blocks for as long as the decode takes, so make it off the UI thread.

#[cfg(any(target_os = "android", test))]
mod coded;

/// The most pixels a photo may claim: a decoder may hold all of them at 3 to 6 bytes each, and a
/// file of a few KB can claim any number.
#[cfg(any(target_os = "android", target_os = "ios", target_os = "macos", test))]
const MOST_PIXELS: u64 = 1 << 26;
/// The same for a baseline JPEG, which is read a few rows at a time: a 200 megapixel camera's.
#[cfg(any(target_os = "android", target_os = "ios", target_os = "macos", test))]
const MOST_BASELINE_PIXELS: u64 = 210_000_000;
#[cfg(any(target_os = "android", target_os = "ios", target_os = "macos"))]
const QUALITY: u8 = 92;

/// `encoded`, in any format the system reads, upright by its own orientation and at most
/// `longest` pixels on its longer side (never enlarged): a JPEG, or a PNG when it has
/// transparency (Android drops a HEIC's). Only the pixels carry over, in sRGB, so no location,
/// date or camera is left. An animation gives its first frame. The system's decoder may hold the
/// whole photo while it reads it: about 60 MB for 12 megapixels and 90 for a phone's HEIC of that
/// size, up to some 400 MB for the largest progressive JPEG taken or a HEIC stored as one 16
/// megapixel picture instead of tiles. `None` when it can't be read,
/// when it claims over 67 megapixels (210 for a baseline JPEG, which is read a few rows at a
/// time), or on another platform. On Android an animated HEIC or AVIF isn't read, nor one that
/// codes a picture larger than it claims, which the decoder would hold whole.
#[must_use]
pub fn photo_fitted(encoded: &[u8], longest: u32) -> Option<Vec<u8>> {
    (!encoded.is_empty() && longest > 0)
        .then(|| fitted(encoded, longest))
        .flatten()
}

#[cfg(any(target_os = "android", target_os = "ios", target_os = "macos", test))]
fn most_pixels(encoded: &[u8]) -> u64 {
    let mut at = 2;
    while let Some([0xff, marker, high, low]) = encoded.get(at..at + 4) {
        match marker {
            0xc0 | 0xc1 if encoded.starts_with(&[0xff, 0xd8]) => return MOST_BASELINE_PIXELS,
            0xc2..=0xcf if *marker != 0xc4 => break,
            0xda => break,
            _ => at += 2 + usize::from(u16::from_be_bytes([*high, *low])),
        }
    }
    MOST_PIXELS
}

#[cfg(any(target_os = "android", test))]
fn scaled([width, height]: [u32; 2], longest: u32, most: u64) -> Option<[u32; 2]> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > most {
        return None;
    }
    let long = width.max(height);
    if long <= longest {
        return Some([width, height]);
    }
    let side = |side: u32| {
        let side = u64::from(side) * u64::from(longest) / u64::from(long);
        u32::try_from(side).map_or(longest, |side| side.max(1))
    };
    Some([side(width), side(height)])
}

#[cfg(target_os = "android")]
mod android {
    use std::ffi::{c_int, c_void};
    use std::ptr;

    #[repr(C)]
    struct Decoder([u8; 0]);
    #[repr(C)]
    struct Header([u8; 0]);
    /// `AndroidBitmapInfo`.
    #[repr(C)]
    struct Info {
        width: u32,
        height: u32,
        stride: u32,
        format: i32,
        flags: u32,
    }

    const RGBA_8888: i32 = 1;
    const SRGB: i32 = 142_671_872;
    const OPAQUE: c_int = 1;
    const JPEG: i32 = 0;
    const PNG: i32 = 1;

    #[link(name = "jnigraphics")]
    unsafe extern "C" {
        fn AImageDecoder_createFromBuffer(
            buffer: *const c_void,
            length: usize,
            decoder: *mut *mut Decoder,
        ) -> c_int;
        fn AImageDecoder_delete(decoder: *mut Decoder);
        fn AImageDecoder_getHeaderInfo(decoder: *const Decoder) -> *const Header;
        fn AImageDecoderHeaderInfo_getWidth(header: *const Header) -> i32;
        fn AImageDecoderHeaderInfo_getHeight(header: *const Header) -> i32;
        fn AImageDecoderHeaderInfo_getAlphaFlags(header: *const Header) -> c_int;
        fn AImageDecoder_setAndroidBitmapFormat(decoder: *mut Decoder, format: i32) -> c_int;
        fn AImageDecoder_setDataSpace(decoder: *mut Decoder, dataspace: i32) -> c_int;
        fn AImageDecoder_setTargetSize(decoder: *mut Decoder, width: i32, height: i32) -> c_int;
        fn AImageDecoder_getMinimumStride(decoder: *mut Decoder) -> usize;
        fn AImageDecoder_decodeImage(
            decoder: *mut Decoder,
            pixels: *mut c_void,
            stride: usize,
            size: usize,
        ) -> c_int;
        fn AndroidBitmap_compress(
            info: *const Info,
            dataspace: i32,
            pixels: *const c_void,
            format: i32,
            quality: i32,
            user: *mut c_void,
            write: unsafe extern "C" fn(*mut c_void, *const c_void, usize) -> bool,
        ) -> c_int;
    }

    struct Owned(*mut Decoder);

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: `createFromBuffer` made it, and it is deleted once.
            unsafe { AImageDecoder_delete(self.0) };
        }
    }

    unsafe extern "C" fn write(user: *mut c_void, data: *const c_void, size: usize) -> bool {
        if size > 0 {
            // SAFETY: `user` is the `Vec` handed to `AndroidBitmap_compress`, which calls this
            // only while it runs, with `size` bytes at `data`.
            unsafe {
                (*user.cast::<Vec<u8>>())
                    .extend_from_slice(std::slice::from_raw_parts(data.cast(), size));
            }
        }
        true
    }

    pub(super) fn fitted(encoded: &[u8], longest: u32) -> Option<Vec<u8>> {
        let done = |code: c_int| (code == 0).then_some(());
        let mut decoder = ptr::null_mut();
        // SAFETY: `encoded` outlives the decoder, which reads it in place, and each call gets
        // the live decoder, its own header and a buffer of the size the decoder asked for.
        unsafe {
            done(AImageDecoder_createFromBuffer(
                encoded.as_ptr().cast(),
                encoded.len(),
                &raw mut decoder,
            ))?;
            let decoder = Owned(decoder);
            let header = AImageDecoder_getHeaderInfo(decoder.0);
            let side = |side: i32| u32::try_from(side).ok();
            let size = [
                side(AImageDecoderHeaderInfo_getWidth(header))?,
                side(AImageDecoderHeaderInfo_getHeight(header))?,
            ];
            let opaque = AImageDecoderHeaderInfo_getAlphaFlags(header) == OPAQUE;
            let [width, height] = super::scaled(size, longest, super::most_pixels(encoded))?;
            if !super::coded::within(encoded, size) {
                return None;
            }
            done(AImageDecoder_setAndroidBitmapFormat(decoder.0, RGBA_8888))?;
            done(AImageDecoder_setDataSpace(decoder.0, SRGB))?;
            if [width, height] != size {
                done(AImageDecoder_setTargetSize(
                    decoder.0,
                    i32::try_from(width).ok()?,
                    i32::try_from(height).ok()?,
                ))?;
            }
            let stride = AImageDecoder_getMinimumStride(decoder.0);
            let mut pixels = vec![0u8; stride.checked_mul(usize::try_from(height).ok()?)?];
            done(AImageDecoder_decodeImage(
                decoder.0,
                pixels.as_mut_ptr().cast(),
                stride,
                pixels.len(),
            ))?;
            drop(decoder);
            let info = Info {
                width,
                height,
                stride: u32::try_from(stride).ok()?,
                format: RGBA_8888,
                flags: u32::from(opaque),
            };
            let mut out: Vec<u8> = Vec::new();
            done(AndroidBitmap_compress(
                &raw const info,
                SRGB,
                pixels.as_ptr().cast(),
                if opaque { JPEG } else { PNG },
                i32::from(super::QUALITY),
                (&raw mut out).cast(),
                write,
            ))?;
            (!out.is_empty()).then_some(out)
        }
    }
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
mod apple {
    use objc2::rc::autoreleasepool;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSData, NSDictionary, NSMutableData, NSNumber, NSString};
    use std::ffi::c_void;
    use std::ptr;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(object: *const c_void);
    }

    #[link(name = "ImageIO", kind = "framework")]
    unsafe extern "C" {
        static kCGImagePropertyPixelWidth: &'static NSString;
        static kCGImagePropertyPixelHeight: &'static NSString;
        static kCGImagePropertyHasAlpha: &'static NSString;
        static kCGImageSourceShouldCache: &'static NSString;
        static kCGImageSourceCreateThumbnailFromImageAlways: &'static NSString;
        static kCGImageSourceCreateThumbnailWithTransform: &'static NSString;
        static kCGImageSourceThumbnailMaxPixelSize: &'static NSString;
        static kCGImageDestinationLossyCompressionQuality: &'static NSString;
        static kCGImageDestinationOptimizeColorForSharing: &'static NSString;
        fn CGImageSourceCreateWithData(
            data: *const NSData,
            options: *const NSDictionary<NSString, AnyObject>,
        ) -> *const c_void;
        fn CGImageSourceGetPrimaryImageIndex(source: *const c_void) -> usize;
        fn CGImageSourceCopyPropertiesAtIndex(
            source: *const c_void,
            index: usize,
            options: *const NSDictionary<NSString, AnyObject>,
        ) -> *const NSDictionary<NSString, AnyObject>;
        fn CGImageSourceCreateThumbnailAtIndex(
            source: *const c_void,
            index: usize,
            options: *const NSDictionary<NSString, AnyObject>,
        ) -> *const c_void;
        fn CGImageDestinationCreateWithData(
            data: *const NSMutableData,
            kind: *const NSString,
            count: usize,
            options: *const c_void,
        ) -> *const c_void;
        fn CGImageDestinationAddImage(
            destination: *const c_void,
            image: *const c_void,
            options: *const NSDictionary<NSString, AnyObject>,
        );
        fn CGImageDestinationFinalize(destination: *const c_void) -> bool;
    }

    /// A Core Foundation object from a `Create` or `Copy` call, released when dropped.
    struct Owned(*const c_void);

    impl Owned {
        fn new(object: *const c_void) -> Option<Self> {
            (!object.is_null()).then(|| Self(object))
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: held at +1 and released once.
            unsafe { CFRelease(self.0) };
        }
    }

    fn options(
        entries: &[(&'static NSString, &NSNumber)],
    ) -> objc2::rc::Retained<NSDictionary<NSString, AnyObject>> {
        let (keys, values): (Vec<&NSString>, Vec<&AnyObject>) = entries
            .iter()
            .map(|(key, value)| (*key, AsRef::<AnyObject>::as_ref(*value)))
            .unzip();
        NSDictionary::from_slices(&keys, &values)
    }

    pub(super) fn fitted(encoded: &[u8], longest: u32) -> Option<Vec<u8>> {
        // SAFETY: the keys are immutable framework constants, `NSData`, `NSDictionary`,
        // `NSString` and `NSNumber` are toll-free bridged to the types the functions name, and
        // everything passed outlives its call.
        autoreleasepool(|_| unsafe {
            let data = NSData::with_bytes(encoded);
            let (yes, no) = (NSNumber::new_bool(true), NSNumber::new_bool(false));
            let uncached = options(&[(kCGImageSourceShouldCache, &no)]);
            let source = Owned::new(CGImageSourceCreateWithData(
                &raw const *data,
                &raw const *uncached,
            ))?;
            let index = CGImageSourceGetPrimaryImageIndex(source.0);
            let properties =
                CGImageSourceCopyPropertiesAtIndex(source.0, index, &raw const *uncached);
            let _properties = Owned::new(properties.cast())?;
            let number = |key: &NSString| {
                (*properties)
                    .objectForKey(key)
                    .and_then(|value| value.downcast::<NSNumber>().ok())
            };
            let side = |key| number(key).and_then(|side| u64::try_from(side.as_i64()).ok());
            // The thumbnail of an opaque HEIC claims an alpha channel, so the photo is asked.
            let clear = number(kCGImagePropertyHasAlpha).is_some_and(|clear| clear.as_bool());
            let pixels = side(kCGImagePropertyPixelWidth)?
                .checked_mul(side(kCGImagePropertyPixelHeight)?)?;
            if pixels == 0 || pixels > super::most_pixels(encoded) {
                return None;
            }
            let fit = options(&[
                (kCGImageSourceShouldCache, &no),
                (kCGImageSourceCreateThumbnailFromImageAlways, &yes),
                (kCGImageSourceCreateThumbnailWithTransform, &yes),
                (
                    kCGImageSourceThumbnailMaxPixelSize,
                    &NSNumber::new_u32(longest),
                ),
            ]);
            let image = Owned::new(CGImageSourceCreateThumbnailAtIndex(
                source.0,
                index,
                &raw const *fit,
            ))?;
            drop(source);
            let kind = if clear { "public.png" } else { "public.jpeg" };
            let out = NSMutableData::new();
            let destination = Owned::new(CGImageDestinationCreateWithData(
                &raw const *out,
                &raw const *NSString::from_str(kind),
                1,
                ptr::null(),
            ))?;
            let quality = NSNumber::new_f64(f64::from(super::QUALITY) / 100.);
            // To sRGB, or the photo's own colour profile goes along, which may name its device.
            let compress = options(&[
                (kCGImageDestinationLossyCompressionQuality, &quality),
                (kCGImageDestinationOptimizeColorForSharing, &yes),
            ]);
            CGImageDestinationAddImage(destination.0, image.0, &raw const *compress);
            CGImageDestinationFinalize(destination.0).then(|| out.to_vec())
        })
    }
}

#[cfg(target_os = "android")]
use android::fitted;

#[cfg(any(target_os = "ios", target_os = "macos"))]
use apple::fitted;

#[cfg(not(any(target_os = "android", target_os = "ios", target_os = "macos")))]
fn fitted(_: &[u8], _: u32) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_shrinks_to_the_longest_side_and_never_grows() {
        assert_eq!(scaled([4032, 3024], 2048, MOST_PIXELS), Some([2048, 1536]));
        assert_eq!(scaled([3024, 4032], 2048, MOST_PIXELS), Some([1536, 2048]));
        assert_eq!(scaled([800, 600], 2048, MOST_PIXELS), Some([800, 600]));
        assert_eq!(scaled([20_000, 1], 2048, MOST_PIXELS), Some([2048, 1]));
        assert_eq!(scaled([0, 10], 2048, MOST_PIXELS), None);
        assert_eq!(scaled([8193, 8192], 2048, MOST_PIXELS), None);
        assert_eq!(scaled([u32::MAX, u32::MAX], 2048, MOST_PIXELS), None);
    }

    #[test]
    fn only_a_baseline_jpeg_may_be_as_large_as_the_largest_cameras() {
        let framed = |marker| [0xff, 0xd8, 0xff, 0xe0, 0, 3, 7, 0xff, marker, 0, 17, 8];
        assert_eq!(most_pixels(&framed(0xc0)), MOST_BASELINE_PIXELS);
        assert_eq!(most_pixels(&framed(0xc2)), MOST_PIXELS, "progressive");
        assert_eq!(most_pixels(b"RIFF\x10\0\0\0WEBPVP8L"), MOST_PIXELS);
        assert_eq!(most_pixels(&[0xff, 0xd8]), MOST_PIXELS);
    }

    // `turned.heic` is 64 by 48, stored a quarter turn off as a phone held upright stores it, with
    // a place, a date and a camera in it; `moving.webp` is two frames of 64 by 48;
    // `profiled.jpg` has a colour profile that names a device.
    #[cfg(any(target_os = "android", target_os = "ios", target_os = "macos"))]
    #[test]
    fn a_heic_comes_out_an_upright_jpeg_that_says_nothing_of_where_or_when() {
        let heic = include_bytes!("photo/turned.heic");
        assert!(holds(heic, b"TestMake") && holds(heic, b"secret place"));
        for (longest, size) in [(1000, [48, 64]), (32, [24, 32])] {
            let jpeg = photo_fitted(heic, longest).unwrap();
            assert_eq!(jpeg_size(&jpeg), Some(size));
            for told in [&b"TestMake"[..], b"secret place", b"2026:12:25"] {
                assert!(!holds(&jpeg, told));
            }
        }
        let profiled = include_bytes!("photo/profiled.jpg");
        assert!(holds(profiled, b"SERIAL-SECRETICC"));
        let jpeg = photo_fitted(profiled, 1000).unwrap();
        for told in [&b"SECRETICC"[..], b"TestMakeICC", b"secret place"] {
            assert!(
                !holds(&jpeg, told),
                "the colour profile's names stay behind"
            );
        }
        let first = photo_fitted(include_bytes!("photo/moving.webp"), 1000).unwrap();
        assert_eq!(jpeg_size(&first), Some([64, 48]));
    }

    #[cfg(any(target_os = "android", target_os = "ios", target_os = "macos"))]
    fn holds(bytes: &[u8], part: &[u8]) -> bool {
        bytes.windows(part.len()).any(|window| window == part)
    }

    /// The width and height in a JPEG's start of frame.
    #[cfg(any(target_os = "android", target_os = "ios", target_os = "macos"))]
    fn jpeg_size(jpeg: &[u8]) -> Option<[u16; 2]> {
        let mut at = 2;
        while let [0xff, marker, high, low, _, h1, h0, w1, w0, ..] = *jpeg.get(at..)? {
            if matches!(marker, 0xc0..=0xc2) {
                return Some([w1, h1].map(u16::from))
                    .map(|[w, h]| [w << 8 | u16::from(w0), h << 8 | u16::from(h0)]);
            }
            at += 2 + usize::from(u16::from_be_bytes([high, low]));
        }
        None
    }

    #[cfg(target_os = "android")]
    #[test]
    fn a_photo_coded_larger_than_it_claims_is_not_decoded() {
        for lying in [
            &include_bytes!("photo/understated.heic")[..],
            include_bytes!("photo/understated.avif"),
        ] {
            assert_eq!(photo_fitted(lying, 1000), None);
        }
    }

    #[test]
    fn what_no_system_reads_is_no_photo() {
        assert_eq!(photo_fitted(b"", 100), None);
        assert_eq!(photo_fitted(b"not a photo", 100), None);
    }
}
