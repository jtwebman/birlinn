//! The device's decoders, through the NDK's `AMediaCodec`.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr::{self, NonNull};

use crate::{Error, Format, Result};

#[repr(C)]
struct Info {
    offset: i32,
    size: i32,
    time_us: i64,
    flags: u32,
}

const END: u32 = 4;
const TRY_LATER: isize = -1;
const NEW_FORMAT: isize = -2;
const NEW_BUFFERS: isize = -3;

type CodecPtr = *mut c_void;
type FormatPtr = *mut c_void;

#[link(name = "mediandk")]
unsafe extern "C" {
    fn AMediaCodec_createCodecByName(name: *const c_char) -> CodecPtr;
    fn AMediaCodec_createDecoderByType(mime: *const c_char) -> CodecPtr;
    fn AMediaCodec_delete(codec: CodecPtr) -> c_int;
    fn AMediaCodec_configure(
        codec: CodecPtr,
        format: FormatPtr,
        window: *mut c_void,
        crypto: *mut c_void,
        flags: u32,
    ) -> c_int;
    fn AMediaCodec_start(codec: CodecPtr) -> c_int;
    fn AMediaCodec_stop(codec: CodecPtr) -> c_int;
    fn AMediaCodec_flush(codec: CodecPtr) -> c_int;
    fn AMediaCodec_dequeueInputBuffer(codec: CodecPtr, timeout_us: i64) -> isize;
    fn AMediaCodec_getInputBuffer(codec: CodecPtr, index: usize, size: *mut usize) -> *mut u8;
    fn AMediaCodec_queueInputBuffer(
        codec: CodecPtr,
        index: usize,
        offset: libc::off_t,
        size: usize,
        time_us: u64,
        flags: u32,
    ) -> c_int;
    fn AMediaCodec_dequeueOutputBuffer(codec: CodecPtr, info: *mut Info, timeout_us: i64) -> isize;
    fn AMediaCodec_getOutputBuffer(codec: CodecPtr, index: usize, size: *mut usize) -> *mut u8;
    fn AMediaCodec_getOutputFormat(codec: CodecPtr) -> FormatPtr;
    fn AMediaCodec_releaseOutputBuffer(codec: CodecPtr, index: usize, render: bool) -> c_int;
    fn AMediaCodec_releaseOutputBufferAtTime(codec: CodecPtr, index: usize, nanos: i64) -> c_int;
    fn AMediaFormat_new() -> FormatPtr;
    fn AMediaFormat_delete(format: FormatPtr) -> c_int;
    fn AMediaFormat_setInt32(format: FormatPtr, name: *const c_char, value: i32);
    fn AMediaFormat_setString(format: FormatPtr, name: *const c_char, value: *const c_char);
    fn AMediaFormat_setBuffer(
        format: FormatPtr,
        name: *const c_char,
        data: *const c_void,
        size: usize,
    );
    fn AMediaFormat_getInt32(format: FormatPtr, name: *const c_char, out: *mut i32) -> bool;
}

/// Owned by one thread at a time.
pub struct Codec {
    codec: NonNull<c_void>,
}

// SAFETY: `AMediaCodec` isn't tied to the thread that made it.
unsafe impl Send for Codec {}

/// One decoded frame or stretch of sound, still inside the decoder.
#[derive(Clone, Copy, Debug)]
pub struct Decoded {
    index: usize,
    offset: usize,
    size: usize,
    pub time_us: i64,
    pub end: bool,
}

pub enum Output {
    Frame(Decoded),
    /// Sound from now on comes at this rate and with this many channels.
    Sound {
        rate: i32,
        channels: i32,
    },
    None,
}

struct MediaFormat(FormatPtr);

impl MediaFormat {
    fn new(mime: &CStr) -> Self {
        // SAFETY: a new format, and strings that end with a zero.
        unsafe {
            let format = Self(AMediaFormat_new());
            AMediaFormat_setString(format.0, c"mime".as_ptr(), mime.as_ptr());
            format
        }
    }

    fn int(self, name: &CStr, value: u32) -> Self {
        // SAFETY: `self.0` is live, and `name` ends with a zero.
        unsafe { AMediaFormat_setInt32(self.0, name.as_ptr(), value as i32) };
        self
    }

    fn bytes(self, name: &CStr, data: &[u8]) -> Self {
        // SAFETY: as above, and `AMediaFormat` copies `data`.
        unsafe {
            AMediaFormat_setBuffer(self.0, name.as_ptr(), data.as_ptr().cast(), data.len());
        }
        self
    }

    fn get(&self, name: &CStr) -> Option<i32> {
        let mut value = 0;
        // SAFETY: as above, and `value` outlives the call.
        unsafe { AMediaFormat_getInt32(self.0, name.as_ptr(), &mut value) }.then_some(value)
    }
}

impl Drop for MediaFormat {
    fn drop(&mut self) {
        // SAFETY: this value owns the format.
        unsafe { AMediaFormat_delete(self.0) };
    }
}

fn check(what: &str, status: c_int) -> Result<()> {
    match status {
        0 => Ok(()),
        status => Err(Error(format!("the decoder failed to {what} ({status})"))),
    }
}

impl Codec {
    /// `window` must stay live for as long as this decoder. `largest` is the biggest picture that
    /// may follow without a new decoder.
    pub fn video(
        name: &CStr,
        format: &Format,
        largest: (u32, u32),
        window: NonNull<c_void>,
    ) -> Result<Self> {
        let Format::Video {
            width,
            height,
            sps,
            pps,
        } = format
        else {
            return Err(Error("not a video format".into()));
        };
        let media = MediaFormat::new(c"video/avc")
            .int(c"width", *width)
            .int(c"height", *height)
            .int(c"max-width", largest.0.max(*width))
            .int(c"max-height", largest.1.max(*height))
            .bytes(c"csd-0", sps)
            .bytes(c"csd-1", pps);
        // SAFETY: `name` ends with a zero.
        let codec = unsafe { AMediaCodec_createCodecByName(name.as_ptr()) };
        Self::start(codec, &media, window.as_ptr())
    }

    pub fn audio(format: &Format) -> Result<Self> {
        let Format::Audio {
            rate,
            channels,
            config,
        } = format
        else {
            return Err(Error("not a sound format".into()));
        };
        let mime = c"audio/mp4a-latm";
        let media = MediaFormat::new(mime)
            .int(c"sample-rate", *rate)
            .int(c"channel-count", u32::from(*channels))
            .bytes(c"csd-0", config);
        // SAFETY: `mime` ends with a zero.
        let codec = unsafe { AMediaCodec_createDecoderByType(mime.as_ptr()) };
        Self::start(codec, &media, ptr::null_mut())
    }

    fn start(codec: CodecPtr, format: &MediaFormat, window: *mut c_void) -> Result<Self> {
        let codec = NonNull::new(codec).ok_or_else(|| Error("there is no decoder".into()))?;
        // From here on a failure deletes the decoder.
        let codec = Self { codec };
        // SAFETY: both are live, and `window` is null or a live `ANativeWindow`.
        unsafe {
            let status = AMediaCodec_configure(codec.ptr(), format.0, window, ptr::null_mut(), 0);
            check("open", status)?;
            check("start", AMediaCodec_start(codec.ptr()))?;
        }
        Ok(codec)
    }

    fn ptr(&self) -> CodecPtr {
        self.codec.as_ptr()
    }

    /// Hands over one frame or packet. False if the decoder has no room yet. No `data` ends the
    /// stream.
    pub fn queue(&mut self, data: Option<&[u8]>, time_us: i64) -> Result<bool> {
        // SAFETY: `self` owns the decoder, and `index` is ours until it is queued.
        unsafe {
            let index = match AMediaCodec_dequeueInputBuffer(self.ptr(), 0) {
                index @ 0.. => index as usize,
                TRY_LATER => return Ok(false),
                status => return Err(Error(format!("the decoder stopped ({status})"))),
            };
            let mut room = 0;
            let buffer = AMediaCodec_getInputBuffer(self.ptr(), index, &mut room);
            let bytes = data.unwrap_or_default();
            if buffer.is_null() || room < bytes.len() {
                return Err(Error("a frame is too large for the decoder".into()));
            }
            ptr::copy_nonoverlapping(bytes.as_ptr(), buffer, bytes.len());
            let flags = if data.is_none() { END } else { 0 };
            let status = AMediaCodec_queueInputBuffer(
                self.ptr(),
                index,
                0,
                bytes.len(),
                time_us.max(0) as u64,
                flags,
            );
            check("take a frame", status)?;
        }
        Ok(true)
    }

    /// Waits up to `wait_us` for something decoded.
    pub fn output(&mut self, wait_us: i64) -> Result<Output> {
        let mut info = Info {
            offset: 0,
            size: 0,
            time_us: 0,
            flags: 0,
        };
        // SAFETY: `self` owns the decoder, and `info` outlives the call.
        match unsafe { AMediaCodec_dequeueOutputBuffer(self.ptr(), &mut info, wait_us) } {
            index @ 0.. => Ok(Output::Frame(Decoded {
                index: index as usize,
                offset: info.offset.max(0) as usize,
                size: info.size.max(0) as usize,
                time_us: info.time_us,
                end: info.flags & END != 0,
            })),
            NEW_FORMAT => {
                // SAFETY: returns a new format, which is ours to delete.
                let format = MediaFormat(unsafe { AMediaCodec_getOutputFormat(self.ptr()) });
                let get = |name| format.get(name);
                Ok(match (get(c"sample-rate"), get(c"channel-count")) {
                    (Some(rate), Some(channels)) => Output::Sound { rate, channels },
                    _ => Output::None,
                })
            }
            TRY_LATER | NEW_BUFFERS => Ok(Output::None),
            status => Err(Error(format!("the decoder stopped ({status})"))),
        }
    }

    /// Decoded sound, as 16-bit samples. Call `drop_frame` when done with it.
    pub fn sound(&self, frame: &Decoded) -> &[u8] {
        let mut room = 0;
        // SAFETY: `frame` is ours until it is released, and the range stays inside its buffer.
        unsafe {
            let buffer = AMediaCodec_getOutputBuffer(self.ptr(), frame.index, &mut room);
            // Some old devices report the size of the data here, others that of the buffer.
            if buffer.is_null() || frame.size == 0 || frame.offset + frame.size > room {
                return &[];
            }
            std::slice::from_raw_parts(buffer.add(frame.offset), frame.size)
        }
    }

    /// Shows a frame at this monotonic time.
    pub fn show_at(&mut self, frame: Decoded, nanos: i64) -> Result<()> {
        // SAFETY: `self` owns the decoder. A stale index only returns an error.
        check("show a frame", unsafe {
            AMediaCodec_releaseOutputBufferAtTime(self.ptr(), frame.index, nanos)
        })
    }

    pub fn drop_frame(&mut self, frame: Decoded) -> Result<()> {
        // SAFETY: as above.
        check("skip a frame", unsafe {
            AMediaCodec_releaseOutputBuffer(self.ptr(), frame.index, false)
        })
    }

    /// Forgets everything queued and decoded.
    pub fn flush(&mut self) -> Result<()> {
        // SAFETY: `self` owns the decoder.
        check("flush", unsafe { AMediaCodec_flush(self.ptr()) })
    }
}

impl Drop for Codec {
    fn drop(&mut self) {
        // SAFETY: `self` owns the decoder, and nothing uses it after this.
        unsafe {
            AMediaCodec_stop(self.ptr());
            AMediaCodec_delete(self.ptr());
        }
    }
}
