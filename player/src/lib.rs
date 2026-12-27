//! Plays HLS video with the device's own video decoder.
//!
//! ```text
//! hls (playlists) -> load (downloads, quality) -> ts (unpacking) -> output (decoder, sound, screen)
//! ```

#[cfg(target_os = "android")]
mod android;
pub mod clock;
pub mod feed;
pub mod hls;
pub mod load;
pub mod ts;

#[cfg(target_os = "android")]
pub use android::{Player, State, Stats};

/// Ticks of the 90 kHz clock that MPEG streams use.
pub const TICKS: i64 = 90_000;

/// One compressed frame of video or packet of sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    pub track: Track,
    /// When to show it, in 90 kHz ticks since the start of the video.
    pub pts: i64,
    /// Decoding can start here. Always true for sound.
    pub key: bool,
    /// Video: one access unit with start codes (Annex B). Sound: one AAC frame without its header.
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Track {
    Video,
    Audio,
}

/// What a decoder has to know before the first sample of a track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Format {
    /// H.264. The parameter sets have start codes.
    Video {
        width: u32,
        height: u32,
        sps: Vec<u8>,
        pps: Vec<u8>,
    },
    /// AAC-LC, with the two or more bytes of its AudioSpecificConfig.
    Audio {
        rate: u32,
        channels: u8,
        config: Vec<u8>,
    },
}

/// What comes out of a segment, in the order of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unit {
    /// Comes before the first sample of its track, and again only when it changes.
    Format(Format),
    Sample(Sample),
}

/// An error that is safe to show: it never holds a URL or a token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
