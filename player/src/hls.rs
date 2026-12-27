//! Reads HLS playlists. Only parses text: the downloads are in `load`.

use std::fmt;

use crate::{Error, Result};

#[derive(Clone, Debug, PartialEq)]
pub enum Playlist {
    /// The qualities a video comes in, in the order of the playlist.
    Master(Vec<Variant>),
    /// The segments of one quality.
    Media(Media),
}

/// One quality of a video.
#[derive(Clone, PartialEq)]
pub struct Variant {
    pub url: String,
    /// The most bits per second it needs, or 0 if the playlist doesn't say.
    pub bandwidth: u64,
    pub size: Option<(u32, u32)>,
    /// As in the playlist, such as `avc1.640028,mp4a.40.2`. Empty if it doesn't say.
    pub codecs: String,
    pub frame_rate: Option<f64>,
}

/// The segments of one quality. There is always at least one.
#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub segments: Vec<Segment>,
    /// The playlist says that nothing will be added to it.
    pub ended: bool,
}

/// A few seconds of video in a file of its own, or in a part of one.
#[derive(Clone, PartialEq)]
pub struct Segment {
    pub url: String,
    /// Seconds from the start of the video.
    pub start: f64,
    /// In seconds.
    pub duration: f64,
    /// The timestamps or the format may jump before this segment.
    pub discontinuity: bool,
    /// The first byte and the number of bytes, if it isn't the whole file.
    pub byte_range: Option<(u64, u64)>,
}

// URLs can hold tokens, so Debug leaves them out.
impl fmt::Debug for Variant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Variant")
            .field("bandwidth", &self.bandwidth)
            .field("size", &self.size)
            .field("codecs", &self.codecs)
            .field("frame_rate", &self.frame_rate)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Segment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Segment")
            .field("start", &self.start)
            .field("duration", &self.duration)
            .field("discontinuity", &self.discontinuity)
            .field("byte_range", &self.byte_range)
            .finish_non_exhaustive()
    }
}

impl Segment {
    /// When it ends, in seconds from the start of the video.
    pub fn end(&self) -> f64 {
        self.start + self.duration
    }
}

impl Media {
    /// The index of the segment that holds a time in seconds. `None` after the end of the video.
    pub fn segment_at(&self, time: f64) -> Option<usize> {
        let index = self
            .segments
            .partition_point(|segment| segment.end() <= time);
        (index < self.segments.len()).then_some(index)
    }

    /// The length of the video in seconds.
    pub fn duration(&self) -> f64 {
        self.segments.last().map_or(0.0, Segment::end)
    }
}

/// Reads a playlist. `base_url` is where it came from, after any redirects.
pub fn parse(text: &str, base_url: &str) -> Result<Playlist> {
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    if !lines.next().is_some_and(|line| line.starts_with("#EXTM3U")) {
        return Err(error("This is not a video playlist"));
    }

    let mut variants: Vec<Variant> = Vec::new();
    let mut segments: Vec<Segment> = Vec::new();
    let mut ended = false;
    let mut on_demand = false;
    // These tags describe the next address.
    let mut quality: Option<&str> = None;
    let mut duration: Option<f64> = None;
    let mut discontinuity = false;
    let mut range: Option<&str> = None;

    for line in lines {
        if !line.starts_with('#') {
            let url = resolve(base_url, line)?;
            if let Some(list) = quality.take() {
                variants.push(variant(url, list));
            } else if let Some(duration) = duration.take() {
                let byte_range = match range.take() {
                    Some(range) => Some(byte_range(range, &url, segments.last())?),
                    None => None,
                };
                segments.push(Segment {
                    url,
                    start: segments.last().map_or(0.0, Segment::end),
                    duration,
                    discontinuity: std::mem::take(&mut discontinuity),
                    byte_range,
                });
            } else {
                return Err(error("The playlist has a segment without a duration"));
            }
            continue;
        }
        let (tag, value) = line.split_once(':').unwrap_or((line, ""));
        match tag {
            "#EXT-X-STREAM-INF" => quality = Some(value),
            "#EXTINF" => duration = Some(seconds(value)?),
            "#EXT-X-BYTERANGE" => range = Some(value),
            "#EXT-X-DISCONTINUITY" => discontinuity = true,
            "#EXT-X-ENDLIST" => ended = true,
            "#EXT-X-PLAYLIST-TYPE" => on_demand = value == "VOD",
            "#EXT-X-KEY" | "#EXT-X-SESSION-KEY" if attribute(value, "METHOD") != Some("NONE") => {
                return Err(error("Encrypted video can't be played"));
            }
            "#EXT-X-MAP" => return Err(error("Video in fragmented MP4 can't be played")),
            _ => {}
        }
    }

    if !variants.is_empty() {
        if variants.iter().any(has_known_codecs) {
            variants.retain(has_known_codecs);
        }
        return Ok(Playlist::Master(variants));
    }
    if segments.is_empty() {
        return Err(error("The playlist has no video in it"));
    }
    if !ended && !on_demand {
        return Err(error("Live video can't be played"));
    }
    Ok(Playlist::Media(Media { segments, ended }))
}

fn error(text: &str) -> Error {
    Error(text.into())
}

/// Reads the duration in `4.000,title`.
fn seconds(value: &str) -> Result<f64> {
    let number = value.split(',').next().unwrap_or_default().trim();
    match number.parse() {
        Ok(seconds) if (0.0..=86_400.0).contains(&seconds) => Ok(seconds),
        _ => Err(error("The playlist has a segment with a wrong duration")),
    }
}

/// Reads `length@first`. Without `@first`, it goes on where the last segment ended.
fn byte_range(value: &str, url: &str, last: Option<&Segment>) -> Result<(u64, u64)> {
    let (length, first) = match value.split_once('@') {
        Some((length, first)) => (length, first.trim().parse().ok()),
        None => {
            let range = last
                .filter(|last| last.url == url)
                .and_then(|last| last.byte_range);
            (value, range.map(|(first, length)| first + length))
        }
    };
    let length = length.trim().parse().ok().filter(|length| *length > 0);
    match (first, length) {
        (Some(first), Some(length)) if u64::checked_add(first, length).is_some() => {
            Ok((first, length))
        }
        _ => Err(error("The playlist has a segment with a wrong byte range")),
    }
}

fn variant(url: String, list: &str) -> Variant {
    let size = attribute(list, "RESOLUTION").and_then(|size| {
        let (width, height) = size.split_once('x')?;
        Some((width.parse().ok()?, height.parse().ok()?))
    });
    Variant {
        url,
        bandwidth: attribute(list, "BANDWIDTH")
            .and_then(|n| n.parse().ok())
            .unwrap_or(0),
        size,
        codecs: attribute(list, "CODECS").unwrap_or_default().into(),
        frame_rate: attribute(list, "FRAME-RATE").and_then(|n| n.parse().ok()),
    }
}

/// True for H.264 video, with or without AAC sound, and if the playlist doesn't say.
fn has_known_codecs(variant: &Variant) -> bool {
    let mut codecs = variant.codecs.split(',').map(str::trim);
    variant.codecs.is_empty()
        || (variant.codecs.contains("avc1")
            && codecs.all(|codec| codec.starts_with("avc1") || codec.starts_with("mp4a")))
}

/// Finds a value in a list like `BANDWIDTH=467000,CODECS="avc1.42c01e,mp4a.40.2"`.
fn attribute<'a>(mut list: &'a str, name: &str) -> Option<&'a str> {
    while let Some((key, rest)) = list.split_once('=') {
        let (value, rest) = match rest.strip_prefix('"') {
            Some(quoted) => {
                let (value, rest) = quoted.split_once('"').unwrap_or((quoted, ""));
                (value, rest.trim_start().trim_start_matches(','))
            }
            None => rest.split_once(',').unwrap_or((rest, "")),
        };
        if key.trim() == name {
            return Some(value.trim());
        }
        list = rest;
    }
    None
}

/// Makes a full URL of an address found in the document at `base` (RFC 3986, section 5.2).
pub(crate) fn resolve(base: &str, address: &str) -> Result<String> {
    let wrong = || error("The video has an address that is not valid");
    let (origin, base_path, base_query) = split(base).ok_or_else(wrong)?;
    let address = address.split('#').next().unwrap_or_default().trim();

    if has_scheme(address) {
        let (origin, path, query) = split(address).ok_or_else(wrong)?;
        return Ok(join(origin, path, query));
    }
    if address.starts_with("//") {
        let scheme = origin.split("//").next().unwrap_or_default();
        let full = format!("{scheme}{address}");
        let (origin, path, query) = split(&full).ok_or_else(wrong)?;
        return Ok(join(origin, path, query));
    }
    let (path, query) = split_query(address);
    if path.is_empty() {
        return Ok(join(origin, base_path, query.or(base_query)));
    }
    if path.starts_with('/') {
        return Ok(join(origin, path, query));
    }
    let folder = base_path
        .rfind('/')
        .map_or("/", |slash| &base_path[..=slash]);
    Ok(join(origin, &format!("{folder}{path}"), query))
}

fn has_scheme(address: &str) -> bool {
    address.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    })
}

/// Splits a full URL into `https://host`, the path, and the query.
fn split(url: &str) -> Option<(&str, &str, Option<&str>)> {
    let url = url.split('#').next()?.trim();
    let host = url.find("://")? + 3;
    let length = url[host..].find(['/', '?']).unwrap_or(url.len() - host);
    if !has_scheme(url) || length == 0 {
        return None;
    }
    let (origin, rest) = url.split_at(host + length);
    let (path, query) = split_query(rest);
    Some((origin, path, query))
}

fn split_query(address: &str) -> (&str, Option<&str>) {
    match address.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (address, None),
    }
}

/// Puts a URL together, without the `.` and `..` in its path.
fn join(origin: &str, path: &str, query: Option<&str>) -> String {
    let mut parts = Vec::new();
    let mut rest = path.strip_prefix('/').unwrap_or(path).split('/').peekable();
    while let Some(part) = rest.next() {
        let dots = part == "." || part == "..";
        if part == ".." {
            parts.pop();
        }
        if !dots {
            parts.push(part);
        } else if rest.peek().is_none() {
            parts.push(""); // The path ends in a folder.
        }
    }
    let mut url = format!("{origin}/{}", parts.join("/"));
    if let Some(query) = query {
        url.push('?');
        url.push_str(query);
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://a.example/v/one/list.m3u8?token=secret";

    fn master(text: &str) -> Vec<Variant> {
        match parse(text, BASE) {
            Ok(Playlist::Master(variants)) => variants,
            other => panic!("not a master playlist: {other:?}"),
        }
    }

    fn media(text: &str) -> Media {
        match parse(text, BASE) {
            Ok(Playlist::Media(media)) => media,
            other => panic!("not a media playlist: {other:?}"),
        }
    }

    fn refusal(text: &str) -> String {
        parse(text, BASE).expect_err("should be refused").0
    }

    #[test]
    fn reads_a_master_playlist() {
        let variants = master(include_str!("../tests/data/hls/master.m3u8"));
        assert_eq!(variants.len(), 7);
        assert_eq!(variants[0].size, Some((1280, 720)));
        assert_eq!(variants[0].bandwidth, 3_100_000);
        assert_eq!(variants[0].codecs, "avc1.64001f,mp4a.40.2");
        assert_eq!(variants[0].frame_rate, None);
        assert_eq!(
            variants[0].url,
            "https://a.example/v/one/720/list.m3u8?sig=a%2Fb&e=1"
        );
        assert_eq!(variants[1].size, Some((426, 240)));
        assert_eq!(variants[1].url, "https://cdn.example/240/list.m3u8?sig=x");
        assert_eq!(variants[6].size, Some((3840, 2160)));
    }

    #[test]
    fn reads_a_media_playlist() {
        let media = media(include_str!("../tests/data/hls/media.m3u8"));
        assert!(media.ended);
        assert_eq!(media.segments.len(), 4);
        assert_eq!(
            media.segments[1].url,
            "https://a.example/v/one/seg-1.ts?sig=b"
        );
        assert_eq!(media.segments[1].start, 4.0);
        assert_eq!(media.segments[2].start, 8.004);
        let jumps: Vec<bool> = media.segments.iter().map(|s| s.discontinuity).collect();
        assert_eq!(jumps, [false, false, true, false]);
        assert!((media.duration() - 13.504).abs() < 1e-9);
    }

    #[test]
    fn finds_the_segment_for_a_time() {
        let media = media("#EXTM3U\n#EXTINF:4,\na\n#EXTINF:4,\nb\n#EXTINF:2,\nc\n#EXT-X-ENDLIST");
        let at = |time| media.segment_at(time);
        assert_eq!(at(-5.0), Some(0));
        assert_eq!(at(0.0), Some(0));
        assert_eq!(at(3.999), Some(0));
        assert_eq!(at(4.0), Some(1));
        assert_eq!(at(9.9), Some(2));
        assert_eq!(at(10.0), None);
        assert_eq!(at(f64::INFINITY), None);
        assert_eq!(at(f64::NAN), Some(0));
    }

    #[test]
    fn tolerates_odd_text() {
        let media = media(
            "\u{feff}#EXTM3U\r\n#EXT-X-NEW-TAG:1\r\n# note\r\n\r\n#EXT-X-KEY:METHOD=NONE\r\n\
             #EXT-X-PLAYLIST-TYPE:VOD\r\n#EXTINF:4\r\n#EXT-X-WHAT\r\n  a.ts  ",
        );
        assert!(!media.ended);
        assert_eq!(media.segments.len(), 1);
        assert_eq!(media.segments[0].url, "https://a.example/v/one/a.ts");
    }

    #[test]
    fn reads_byte_ranges() {
        let text = "#EXTM3U\n#EXTINF:4,\n#EXT-X-BYTERANGE:100@50\na\n#EXTINF:4,\n\
                    #EXT-X-BYTERANGE:30\na\n#EXTINF:4,\nb\n#EXT-X-ENDLIST\n";
        let ranges: Vec<_> = media(text).segments.iter().map(|s| s.byte_range).collect();
        assert_eq!(ranges, [Some((50, 100)), Some((150, 30)), None]);

        for range in ["5", "0@1", "x@1", "1@x", "", "18446744073709551615@2"] {
            let text = format!("#EXTM3U\n#EXTINF:4,\n#EXT-X-BYTERANGE:{range}\na\n#EXT-X-ENDLIST");
            assert!(refusal(&text).contains("byte range"), "{range}");
        }
    }

    #[test]
    fn refuses_what_it_cannot_play() {
        let end = "#EXTINF:4,\na.ts\n#EXT-X-ENDLIST\n";
        let key = "#EXT-X-KEY:METHOD=AES-128,URI=\"https://k.example/?token=secret\"";
        assert!(refusal(&format!("#EXTM3U\n{key}\n{end}")).contains("Encrypted"));
        assert!(refusal(&format!("#EXTM3U\n#EXT-X-KEY\n{end}")).contains("Encrypted"));
        assert!(refusal(&format!("#EXTM3U\n#EXT-X-MAP:URI=\"i.mp4\"\n{end}")).contains("MP4"));
        assert!(refusal("#EXTM3U\n#EXTINF:4,\na.ts\n").contains("Live"));
        assert!(refusal("#EXTM3U\n#EXT-X-PLAYLIST-TYPE:EVENT\n#EXTINF:4,\na\n").contains("Live"));
    }

    #[test]
    fn refuses_nonsense_without_panicking() {
        let bad = [
            "",
            "\u{feff}",
            "<html>",
            "#EXTM3U",
            "#EXTM3U\n#EXT-X-ENDLIST",
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1",
            "#EXTM3U\na.ts\n#EXT-X-ENDLIST",
            "#EXTM3U\n#EXTINF:\na.ts\n#EXT-X-ENDLIST",
            "#EXTM3U\n#EXTINF:-1,\na.ts\n#EXT-X-ENDLIST",
            "#EXTM3U\n#EXTINF:NaN,\na.ts\n#EXT-X-ENDLIST",
            "#EXTM3U\n#EXTINF:inf,\na.ts\n#EXT-X-ENDLIST",
            "#EXTM3U\n#EXTINF:4,\nhttps://\n#EXT-X-ENDLIST",
            "#EXTM3U\n#EXTINF:4,\ndata:abc\n#EXT-X-ENDLIST",
        ];
        for text in bad {
            assert!(parse(text, BASE).is_err(), "{text:?}");
        }
        assert!(parse("#EXTM3U\n#EXTINF:4,\na\n#EXT-X-ENDLIST", "nonsense").is_err());

        // Cut real playlists off at every place.
        for text in [
            include_str!("../tests/data/hls/master.m3u8"),
            include_str!("../tests/data/hls/media.m3u8"),
        ] {
            for (end, _) in text.char_indices() {
                let _ = parse(&text[..end], BASE);
                let _ = parse(&format!("#EXTM3U\n{}", &text[end..]), BASE);
            }
        }
    }

    #[test]
    fn skips_other_codecs_only_if_some_remain() {
        let line = |codecs: &str| format!("#EXT-X-STREAM-INF:BANDWIDTH=1{codecs}\nv.m3u8\n");
        let hevc = line(",CODECS=\"hvc1.1.6.L93,mp4a.40.2\"");
        let sound = line(",CODECS=\"mp4a.40.2\"");
        let surround = line(",CODECS=\"avc1.64001f,ec-3\"");
        let good = line(",CODECS=\"avc1.64001f, mp4a.40.2\"");
        let unknown = line("");
        let all = format!("#EXTM3U\n{hevc}{good}{sound}{unknown}{surround}");
        let codecs: Vec<_> = master(&all).into_iter().map(|v| v.codecs).collect();
        assert_eq!(codecs, ["avc1.64001f, mp4a.40.2", ""]);
        assert_eq!(master(&format!("#EXTM3U\n{hevc}")).len(), 1);
    }

    #[test]
    fn reads_attributes() {
        let list = "A=1,NAME=\"x,B=2\",B=3, C=4,D=\"open";
        assert_eq!(attribute(list, "A"), Some("1"));
        assert_eq!(attribute(list, "NAME"), Some("x,B=2"));
        assert_eq!(attribute(list, "B"), Some("3"));
        assert_eq!(attribute(list, "C"), Some("4"));
        assert_eq!(attribute(list, "D"), Some("open"));
        assert_eq!(attribute(list, "E"), None);
        assert_eq!(
            attribute("AVERAGE-BANDWIDTH=1,BANDWIDTH=2", "BANDWIDTH"),
            Some("2")
        );
    }

    #[test]
    fn resolves_addresses() {
        // Most of these are the examples of RFC 3986, section 5.4.
        let base = "http://a/b/c/d;p?q";
        for (address, expected) in [
            ("g", "http://a/b/c/g"),
            ("./g", "http://a/b/c/g"),
            ("g/", "http://a/b/c/g/"),
            ("/g", "http://a/g"),
            ("//g", "http://g/"),
            ("//g/x?y", "http://g/x?y"),
            ("?y", "http://a/b/c/d;p?y"),
            ("g?y", "http://a/b/c/g?y"),
            ("g?y/../x", "http://a/b/c/g?y/../x"),
            ("g#s", "http://a/b/c/g"),
            ("", "http://a/b/c/d;p?q"),
            (".", "http://a/b/c/"),
            ("..", "http://a/b/"),
            ("../g", "http://a/b/g"),
            ("../../g", "http://a/g"),
            ("../../../g", "http://a/g"),
            ("/./g", "http://a/g"),
            ("/../g", "http://a/g"),
            ("g.", "http://a/b/c/g."),
            ("..g", "http://a/b/c/..g"),
            ("./g/.", "http://a/b/c/g/"),
            ("g/../h", "http://a/b/c/h"),
            ("g;x=1/../y", "http://a/b/c/y"),
            ("https://h/x/../y?z=http://k/", "https://h/y?z=http://k/"),
            ("https://h?z", "https://h/?z"),
            ("g?u=https://h/", "http://a/b/c/g?u=https://h/"),
        ] {
            assert_eq!(resolve(base, address).as_deref(), Ok(expected), "{address}");
        }
        assert_eq!(resolve("https://h", "g").as_deref(), Ok("https://h/g"));
        assert_eq!(
            resolve("https://h?a=/b/c", "g").as_deref(),
            Ok("https://h/g")
        );
    }

    #[test]
    fn debug_and_errors_hold_no_address() {
        for text in [
            include_str!("../tests/data/hls/master.m3u8"),
            include_str!("../tests/data/hls/media.m3u8"),
            "#EXTM3U\n#EXTINF:4,\nsecret:example?sig=1",
        ] {
            let shown = format!("{:?}", parse(text, BASE));
            for word in ["example", "sig", "secret", "list.m3u8", "seg-"] {
                assert!(!shown.contains(word), "{shown}");
            }
        }
    }
}
