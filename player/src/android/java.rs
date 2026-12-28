//! The parts of Android that only Java can reach.

use jni::objects::{GlobalRef, JObject, JObjectArray, JString, JValue};
use jni::{JNIEnv, JavaVM};
use std::ffi::{CStr, CString};

use crate::{Error, Result};

/// Runs `f` with Java on this thread, and turns an exception into an error.
pub fn java<T>(f: impl FnOnce(&mut JNIEnv) -> jni::errors::Result<T>) -> Result<T> {
    let run = || {
        let vm = rune::android::java_vm().ok_or(jni::errors::Error::NullPtr("JavaVM"))?;
        // SAFETY: Rune got the pointer from Android when the library was loaded.
        let vm = unsafe { JavaVM::from_raw(vm.as_ptr().cast()) }?;
        let mut env = vm.attach_current_thread_as_daemon()?;
        let result = f(&mut env);
        if env.exception_check()? {
            env.exception_clear()?;
        }
        result
    };
    run().map_err(|e: jni::errors::Error| Error(format!("Android refused: {e}")))
}

/// What this device's H.264 decoder can do.
#[derive(Clone, Debug)]
pub struct Decoder {
    pub name: CString,
    /// The largest picture it can play at 30 frames a second, among the usual sizes.
    pub largest: (u32, u32),
    /// Takes another picture size without a restart.
    pub adaptive: bool,
}

/// Finds the hardware decoder, or else any.
pub fn find_decoder(largest: (u32, u32)) -> Result<Decoder> {
    let found = java(|env| {
        let list = env.new_object("android/media/MediaCodecList", "(I)V", &[JValue::Int(0)])?;
        let infos = env
            .call_method(
                &list,
                "getCodecInfos",
                "()[Landroid/media/MediaCodecInfo;",
                &[],
            )?
            .l()?;
        let infos = JObjectArray::from(infos);
        let mut software = None;
        for n in 0..env.get_array_length(&infos)? {
            let info = env.get_object_array_element(&infos, n)?;
            let decoder = env.with_local_frame(32, |env| read_decoder(env, &info, largest))?;
            env.delete_local_ref(info)?;
            let Some(decoder) = decoder else { continue };
            let name = decoder.name.to_string_lossy();
            if !name.starts_with("OMX.google.") && !name.starts_with("c2.android.") {
                return Ok(Some(decoder));
            }
            software.get_or_insert(decoder);
        }
        Ok(software)
    })?;
    found.ok_or_else(|| Error("this device can't play H.264 video".into()))
}

fn read_decoder(
    env: &mut JNIEnv,
    info: &JObject,
    largest: (u32, u32),
) -> jni::errors::Result<Option<Decoder>> {
    if env.call_method(info, "isEncoder", "()Z", &[])?.z()? {
        return Ok(None);
    }
    let name = env.call_method(info, "getName", "()Ljava/lang/String;", &[])?;
    let name: String = env.get_string(&JString::from(name.l()?))?.into();
    // Decoders for DRM only: they need a license to start.
    if name.ends_with(".secure") {
        return Ok(None);
    }
    let types = env.call_method(info, "getSupportedTypes", "()[Ljava/lang/String;", &[])?;
    let types = JObjectArray::from(types.l()?);
    let mut plays = false;
    for n in 0..env.get_array_length(&types)? {
        let kind = JString::from(env.get_object_array_element(&types, n)?);
        let kind: String = env.get_string(&kind)?.into();
        plays |= kind.eq_ignore_ascii_case("video/avc");
    }
    if !plays {
        return Ok(None);
    }
    let kind = env.new_string("video/avc")?;
    let can = env
        .call_method(
            info,
            "getCapabilitiesForType",
            "(Ljava/lang/String;)Landroid/media/MediaCodecInfo$CodecCapabilities;",
            &[JValue::Object(&kind)],
        )?
        .l()?;
    let feature = env.new_string("adaptive-playback")?;
    let adaptive = env
        .call_method(
            &can,
            "isFeatureSupported",
            "(Ljava/lang/String;)Z",
            &[JValue::Object(&feature)],
        )?
        .z()?;
    let video = env
        .call_method(
            &can,
            "getVideoCapabilities",
            "()Landroid/media/MediaCodecInfo$VideoCapabilities;",
            &[],
        )?
        .l()?;
    // Every Android device has to play at least this.
    let mut best = (640, 360);
    for (width, height) in [(854, 480), (1280, 720), (1920, 1080), (3840, 2160)] {
        let size = [JValue::Int(width), JValue::Int(height), JValue::Double(30.)];
        if (width as u32, height as u32) <= largest
            && env
                .call_method(&video, "areSizeAndRateSupported", "(IID)Z", &size)?
                .z()?
        {
            best = (width as u32, height as u32);
        }
    }
    Ok(CString::new(name).ok().map(|name| Decoder {
        name,
        largest: best,
        adaptive,
    }))
}

/// An `AudioTrack`: 16-bit sound on its way to the speakers.
pub struct Track {
    track: GlobalRef,
    timestamp: GlobalRef,
    pub rate: i32,
    pub channels: i32,
}

impl Track {
    /// Starts paused.
    pub fn new(rate: i32, channels: i32) -> Result<Self> {
        java(|env| {
            const PCM_16: i32 = 2;
            const MUSIC: i32 = 3;
            const STREAM: i32 = 1;
            let layout = match channels {
                1 => 0x4,
                2 => 0xc,
                6 => 0xfc,
                _ => 0x18fc,
            };
            let class = "android/media/AudioTrack";
            let args = [JValue::Int(rate), JValue::Int(layout), JValue::Int(PCM_16)];
            let least = env
                .call_static_method(class, "getMinBufferSize", "(III)I", &args)?
                .i()?;
            // A third of a second, so a busy moment on a slow device can't be heard.
            let bytes = least.max(rate / 3 * channels * 2);
            let args = [
                JValue::Int(MUSIC),
                JValue::Int(rate),
                JValue::Int(layout),
                JValue::Int(PCM_16),
                JValue::Int(bytes),
                JValue::Int(STREAM),
            ];
            let track = env.new_object(class, "(IIIIII)V", &args)?;
            let timestamp = env.new_object("android/media/AudioTimestamp", "()V", &[])?;
            Ok(Self {
                track: env.new_global_ref(track)?,
                timestamp: env.new_global_ref(timestamp)?,
                rate,
                channels,
            })
        })
    }

    fn call(&self, name: &str) -> Result<()> {
        java(|env| env.call_method(&self.track, name, "()V", &[])?.v())
    }

    pub fn play(&self) -> Result<()> {
        self.call("play")
    }

    pub fn pause(&self) -> Result<()> {
        self.call("pause")
    }

    pub fn set_volume(&self, volume: f32) -> Result<()> {
        let volume = [JValue::Float(volume)];
        java(|env| {
            env.call_method(&self.track, "setVolume", "(F)I", &volume)?;
            Ok(())
        })
    }

    /// Writes what fits and returns the number of bytes taken.
    pub fn write(&self, sound: &mut [u8]) -> Result<usize> {
        const NON_BLOCKING: i32 = 1;
        let written = java(|env| {
            env.with_local_frame(4, |env| {
                // SAFETY: Java doesn't keep the buffer after `write`, and `sound` outlives that.
                let buffer =
                    unsafe { env.new_direct_byte_buffer(sound.as_mut_ptr(), sound.len()) }?;
                let args = [
                    JValue::Object(&buffer),
                    JValue::Int(sound.len() as i32),
                    JValue::Int(NON_BLOCKING),
                ];
                env.call_method(&self.track, "write", "(Ljava/nio/ByteBuffer;II)I", &args)?
                    .i()
            })
        })?;
        usize::try_from(written).map_err(|_| Error(format!("the sound stopped ({written})")))
    }

    /// Frames heard since the start. Wraps after 2^32.
    pub fn head(&self) -> Result<u32> {
        java(|env| {
            env.call_method(&self.track, "getPlaybackHeadPosition", "()I", &[])?
                .i()
        })
        .map(|frames| frames as u32)
    }

    /// A frame, and the monotonic nanoseconds at which it was or will be heard. Not known until
    /// the sound has started.
    pub fn heard(&self) -> Result<Option<(i64, i64)>> {
        java(|env| {
            let known = env
                .call_method(
                    &self.track,
                    "getTimestamp",
                    "(Landroid/media/AudioTimestamp;)Z",
                    &[JValue::Object(self.timestamp.as_obj())],
                )?
                .z()?;
            if !known {
                return Ok(None);
            }
            let frame = env.get_field(&self.timestamp, "framePosition", "J")?.j()?;
            let at = env.get_field(&self.timestamp, "nanoTime", "J")?.j()?;
            Ok(Some((frame, at)))
        })
    }
}

impl Drop for Track {
    fn drop(&mut self) {
        let _ = self.call("release");
    }
}

/// The monotonic clock that Android's sound and screen times use.
pub fn now() -> i64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `time` outlives the call.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut time) };
    time.tv_sec as i64 * 1_000_000_000 + time.tv_nsec as i64
}

/// Puts this thread before others: -16 is what Android uses for sound, and -4 for the screen.
pub fn hurry(nice: i32) {
    // SAFETY: only changes this thread's own priority. If Android refuses, it runs as before.
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, nice) };
}

/// The number in an Android property, for tests: `adb shell setprop <name> <number>`.
pub fn property(name: &CStr) -> Option<i64> {
    let mut value = [0u8; 92];
    // SAFETY: Android writes at most 92 bytes, zero included.
    let length = unsafe { libc::__system_property_get(name.as_ptr(), value.as_mut_ptr().cast()) };
    std::str::from_utf8(value.get(..length as usize)?)
        .ok()?
        .parse()
        .ok()
}
