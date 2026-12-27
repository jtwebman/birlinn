//! The segments in `data/ts` were made with ffmpeg 9 (libx264, aac) from `testsrc2` and `sine`:
//!
//! - `hd0`, `hd1` (1920x1080) and `sd0`, `sd1` (1280x720): one video in two qualities,
//!   30000/1001 pictures a second, 3 B-frames, 48 kHz, split by the hls muxer.
//! - `odd0`, `odd1`: 854x480, 25 pictures a second, 4 slices per picture, 2 B-frames, 44.1 kHz.
//! - `open`: 320x180 without sound, where only the first key frame is an IDR picture.
//!
//! The `.txt` files hold ffprobe's packets: type, pts, size and flags.

use rune_player::ts::Demuxer;
use rune_player::{Format, Sample, Track, Unit};

macro_rules! data {
    ($name:literal) => {
        (
            include_bytes!(concat!("data/ts/", $name, ".ts")).as_slice(),
            include_str!(concat!("data/ts/", $name, ".txt")),
        )
    };
}

const HD0: (&[u8], &str) = data!("hd0");
const HD1: (&[u8], &str) = data!("hd1");
const SD0: (&[u8], &str) = data!("sd0");
const SD1: (&[u8], &str) = data!("sd1");
const ODD0: (&[u8], &str) = data!("odd0");
const ODD1: (&[u8], &str) = data!("odd1");
const OPEN: (&[u8], &str) = data!("open");

/// The length of `hd0` and `sd0`.
const HD_LENGTH: i64 = 360_360;

/// What ffprobe says about a packet.
#[derive(Debug, PartialEq)]
struct Packet {
    pts: i64,
    size: usize,
    key: bool,
}

fn probed(text: &str, track: Track) -> Vec<Packet> {
    let name = if track == Track::Video {
        "video"
    } else {
        "audio"
    };
    text.lines()
        .filter_map(|line| line.strip_prefix(name)?.strip_prefix(','))
        .map(|line| {
            let mut fields = line.split(',');
            Packet {
                pts: fields.next().unwrap().parse().unwrap(),
                size: fields.next().unwrap().parse().unwrap(),
                key: fields.next().unwrap().starts_with('K'),
            }
        })
        .collect()
}

fn segment(demuxer: &mut Demuxer, start: i64, bytes: &[u8]) -> Vec<Unit> {
    let mut out = Vec::new();
    demuxer.start_segment(start);
    demuxer.push(bytes, &mut out).unwrap();
    demuxer.end_segment(&mut out).unwrap();
    out
}

fn samples(units: &[Unit], track: Track) -> Vec<&Sample> {
    let all = units.iter().filter_map(|unit| {
        if let Unit::Sample(s) = unit {
            Some(s)
        } else {
            None
        }
    });
    all.filter(|sample| sample.track == track).collect()
}

fn times(units: &[Unit], track: Track) -> Vec<i64> {
    samples(units, track)
        .iter()
        .map(|sample| sample.pts)
        .collect()
}

fn formats(units: &[Unit]) -> Vec<&Format> {
    units
        .iter()
        .filter_map(|unit| {
            if let Unit::Format(f) = unit {
                Some(f)
            } else {
                None
            }
        })
        .collect()
}

/// Checks everything against ffprobe, where the stream's clock is `offset` ahead of ours.
fn compare(units: &[Unit], text: &str, offset: i64) {
    for track in [Track::Video, Track::Audio] {
        let ours = samples(units, track);
        let theirs = probed(text, track);
        assert_eq!(ours.len(), theirs.len());
        for (ours, theirs) in ours.iter().zip(theirs) {
            // ffprobe counts the header of sound frames, and rounds their times now and then.
            let (header, rounding) = if track == Track::Audio {
                (7, 1)
            } else {
                (0, 0)
            };
            assert_eq!(ours.data.len() + header, theirs.size);
            assert_eq!(ours.key, theirs.key);
            assert!(
                (ours.pts + offset - theirs.pts).abs() <= rounding,
                "{ours:?} {theirs:?}"
            );
        }
    }
}

/// A small random number generator (xorshift).
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % limit
    }
}

/// Writes transport streams in ways that ffmpeg doesn't.
#[derive(Default)]
struct Muxer {
    bytes: Vec<u8>,
    counters: [u8; 2],
}

const VIDEO: u16 = 0x100;
const AUDIO: u16 = 0x101;

impl Muxer {
    /// Starts with tables that list these stream types.
    fn new(video: u8, audio: u8) -> Self {
        let mut muxer = Self::default();
        muxer.table(0, &[0, 0xB0, 13, 0, 1, 0xC1, 0, 0, 0, 1, 0xF0, 0]);
        let pmt = [2, 0xB0, 23, 0, 1, 0xC1, 0, 0, 0xE1, 0, 0xF0, 0];
        let streams = [video, 0xE1, 0, 0xF0, 0, audio, 0xE1, 1, 0xF0, 0];
        muxer.table(0x1000, &[&pmt[..], &streams].concat());
        muxer
    }

    fn table(&mut self, pid: u16, table: &[u8]) {
        let mut crc = !0u32;
        for bit in table
            .iter()
            .flat_map(|byte| (0..8).rev().map(move |i| byte >> i & 1))
        {
            let carry = crc >> 31 != bit as u32;
            crc = (crc << 1) ^ if carry { 0x04C1_1DB7 } else { 0 };
        }
        let mut packet = vec![0x47, 0x40 | (pid >> 8) as u8, pid as u8, 0x10, 0];
        packet.extend_from_slice(table);
        packet.extend_from_slice(&crc.to_be_bytes());
        packet.resize(188, 0xFF);
        self.bytes.extend(packet);
    }

    /// Adds a PES packet, with at most `most` bytes of it in each transport packet.
    fn pes(&mut self, pid: u16, pts: Option<i64>, data: &[u8], most: usize) {
        let mut pes = vec![0, 0, 1, if pid == VIDEO { 0xE0 } else { 0xC0 }];
        let header = if pts.is_some() { 5 } else { 0 };
        let length = u16::try_from(data.len() + 3 + header).unwrap_or(0);
        pes.extend(length.to_be_bytes());
        pes.extend([0x80, if pts.is_some() { 0x80 } else { 0 }, header as u8]);
        if let Some(pts) = pts {
            let part = |shift: i64| (pts >> shift) as u8;
            let first = 0x21 | (part(30) & 7) << 1;
            pes.extend([first, part(22), part(14) | 1, part(7), part(0) << 1 | 1]);
        }
        pes.extend(data);
        for (i, piece) in pes.chunks(most).enumerate() {
            let counter = &mut self.counters[(pid - VIDEO) as usize];
            let start = if i == 0 { 0x40 } else { 0 };
            let stuffing = 184 - piece.len();
            let flags = if stuffing > 0 { 0x30 } else { 0x10 };
            self.bytes
                .extend([0x47, start | (pid >> 8) as u8, pid as u8, flags | *counter]);
            if stuffing > 0 {
                let mut field = vec![0xFF; stuffing];
                field[0] = stuffing as u8 - 1;
                if stuffing > 1 {
                    field[1] = 0;
                }
                self.bytes.extend(field);
            }
            self.bytes.extend(piece);
            *counter = (*counter + 1) & 15;
        }
    }
}

/// Puts the header of ffmpeg's 44.1 kHz stereo sound back on a frame.
fn with_header(frame: &[u8]) -> Vec<u8> {
    let size = frame.len() + 7;
    let sizes = [
        0x80 | (size >> 11) as u8,
        (size >> 3) as u8,
        (size << 5) as u8 | 0x1F,
        0xFC,
    ];
    [&[0xFF, 0xF1, 0x50][..], &sizes, frame].concat()
}

#[test]
fn matches_ffprobe() {
    for (first, second) in [(HD0, HD1), (SD0, SD1), (ODD0, ODD1)] {
        let mut demuxer = Demuxer::new();
        let offset = probed(first.1, Track::Video)[0].pts;
        let units = segment(&mut demuxer, 0, first.0);
        compare(&units, first.1, offset);
        assert_eq!(formats(&units).len(), 2);
        // The playlist's rounding makes no difference.
        let units = segment(&mut demuxer, 4 * 90_000 + 20_000, second.0);
        compare(&units, second.1, offset);
        assert_eq!(formats(&units).len(), 0);
    }
    let units = segment(&mut Demuxer::new(), 0, OPEN.0);
    compare(&units, OPEN.1, probed(OPEN.1, Track::Video)[0].pts);
}

#[test]
fn reads_formats() {
    for (data, size, sound) in [
        (HD0, (1920, 1080), (48_000, [0x11, 0x90])),
        (SD0, (1280, 720), (48_000, [0x11, 0x90])),
        (ODD0, (854, 480), (44_100, [0x12, 0x10])),
    ] {
        let units = segment(&mut Demuxer::new(), 0, data.0);
        let first = |track| {
            units
                .iter()
                .position(|u| matches!(u, Unit::Sample(s) if s.track == track))
        };
        for (i, unit) in units.iter().enumerate() {
            match unit {
                Unit::Format(Format::Video {
                    width,
                    height,
                    sps,
                    pps,
                }) => {
                    assert_eq!((*width, *height), size);
                    assert_eq!(sps[..5], [0, 0, 0, 1, 0x67]);
                    assert_eq!(pps[..5], [0, 0, 0, 1, 0x68]);
                    assert!(i < first(Track::Video).unwrap());
                }
                Unit::Format(Format::Audio {
                    rate,
                    channels,
                    config,
                }) => {
                    assert_eq!((*rate, *channels, &config[..]), (sound.0, 2, &sound.1[..]));
                    assert!(i < first(Track::Audio).unwrap());
                }
                Unit::Sample(_) => {}
            }
        }
        assert_eq!(formats(&units).len(), 2);
    }
}

#[test]
fn any_chunk_size_gives_the_same() {
    let mut random = Random(1);
    let mut damaged = ODD0.0.to_vec();
    for _ in 0..200 {
        let at = random.below(damaged.len());
        damaged[at] = random.below(256) as u8;
    }
    damaged.drain(50_000..50_077);
    for bytes in [ODD0.0, &damaged] {
        let whole = segment(&mut Demuxer::new(), 0, bytes);
        for most in [1, 5, 187, 188, 189, 400, 5000, 100_000] {
            let mut demuxer = Demuxer::new();
            let mut out = Vec::new();
            let mut rest = bytes;
            demuxer.start_segment(0);
            while !rest.is_empty() {
                let (piece, after) = rest.split_at(rest.len().min(1 + random.below(most)));
                demuxer.push(piece, &mut out).unwrap();
                rest = after;
            }
            demuxer.end_segment(&mut out).unwrap();
            assert!(out == whole, "chunks up to {most}");
        }
    }
}

#[test]
fn drops_only_what_is_damaged() {
    let whole = segment(&mut Demuxer::new(), 0, ODD0.0);
    // Not in the first key frame, which all others need.
    for lost in (40..ODD0.0.len() / 188).step_by(7) {
        let mut bytes = ODD0.0.to_vec();
        bytes.drain(lost * 188..(lost + 1) * 188);
        let units = segment(&mut Demuxer::new(), 0, &bytes);
        let mut rest = whole.iter();
        // All that is left is unchanged and in order.
        assert!(
            units.iter().all(|unit| rest.any(|u| u == unit)),
            "without packet {lost}"
        );
        let missing = |track| samples(&whole, track).len() - samples(&units, track).len();
        // A lost start of a picture also costs the picture before it. Sound goes on at the next
        // PES packet, and ffmpeg puts about 30 of these small frames in one.
        assert!(missing(Track::Video) <= 2, "without packet {lost}");
        assert!(missing(Track::Audio) <= 64, "without packet {lost}");
    }
}

#[test]
fn ignores_repeated_packets_and_garbage_between_packets() {
    let whole = segment(&mut Demuxer::new(), 0, ODD0.0);
    let mut random = Random(2);
    let mut bytes = vec![0; 1000];
    for (i, packet) in ODD0.0.chunks(188).enumerate() {
        bytes.extend(packet);
        match random.below(10) {
            0 => bytes.extend(packet),
            // A packet between garbage on both sides can't be told from garbage.
            1 if i % 2 == 0 => bytes.extend((0..random.below(500)).map(|i| i as u8 | 0x80)),
            _ => {}
        }
    }
    assert!(segment(&mut Demuxer::new(), 0, &bytes) == whole);
}

#[test]
fn survives_damage() {
    let good = segment(&mut Demuxer::new(), HD_LENGTH, HD1.0);
    let mut random = Random(3);
    for round in 0..60 {
        let mut bytes = HD0.0.to_vec();
        for _ in 0..1 + random.below(100) {
            // Not in the only key frame.
            let at = 60 * 188 + random.below(bytes.len() - 60 * 188);
            // Every other time in the header of a transport packet.
            let at = if round % 2 == 0 {
                at
            } else {
                at / 188 * 188 + at % 20
            };
            bytes[at] = random.below(256) as u8;
        }
        let mut demuxer = Demuxer::new();
        let mut out = Vec::new();
        demuxer.start_segment(0);
        demuxer.push(&bytes, &mut out).unwrap();
        demuxer.end_segment(&mut out).unwrap();
        assert!(samples(&out, Track::Video).len() > 20);
        // All is well again after a seek.
        demuxer.reset();
        assert!(segment(&mut demuxer, HD_LENGTH, HD1.0) == good);
    }
}

#[test]
fn survives_garbage() {
    let mut random = Random(4);
    for round in 0..300 {
        let mut demuxer = Demuxer::new();
        let mut muxer = Muxer::new(0x1B, 0x0F);
        for i in 0..random.below(60) {
            // Few different values, so that start codes and headers turn up.
            let values = [
                0, 0, 0, 1, 1, 3, 6, 7, 0x65, 0x67, 0x68, 0x41, 0x47, 0x80, 0xFF, 0xF1,
            ];
            let mut data = vec![0; random.below(3000)];
            for byte in &mut data {
                let any = random.below(256) as u8;
                *byte = if any < 40 {
                    any
                } else {
                    values[random.below(values.len())]
                };
            }
            match round % 3 {
                0 => muxer.bytes.extend(data),
                1 => muxer.pes(VIDEO + i as u16 % 2, Some(i as i64 * 3000), &data, 184),
                _ => {
                    // Damaged tables and headers.
                    let mut packet = [0xFF; 188];
                    packet[..5].copy_from_slice(&[0x47, 0x41, i as u8 % 2, 0x10 | i as u8 & 15, 0]);
                    let used = data.len().min(150);
                    packet[5..5 + used].copy_from_slice(&data[..used]);
                    muxer.bytes.extend(packet);
                }
            }
        }
        let mut out = Vec::new();
        for start in [0, 360_000] {
            demuxer.start_segment(start);
            let _ = demuxer.push(&muxer.bytes, &mut out);
            let _ = demuxer.end_segment(&mut out);
        }
    }
}

#[test]
fn refuses_what_it_cannot_play() {
    let mut out = Vec::new();
    let mut demuxer = Demuxer::new();
    demuxer.start_segment(0);
    demuxer.push(b"<html>Not found</html>", &mut out).unwrap();
    assert!(demuxer.end_segment(&mut out).is_err());

    let mut demuxer = Demuxer::new();
    demuxer.start_segment(0);
    let hevc = Muxer::new(0x24, 0x81).bytes;
    let pushed = demuxer.push(&hevc, &mut out);
    assert!(pushed.and_then(|_| demuxer.end_segment(&mut out)).is_err());
}

#[test]
fn starts_in_the_middle() {
    let start = 1000 * 90_000;
    let units = segment(&mut Demuxer::new(), start, HD1.0);
    let offset = probed(HD1.1, Track::Video)[0].pts - start;
    compare(&units, HD1.1, offset);
    assert_eq!(formats(&units).len(), 2);
    // The same after a seek back.
    let mut demuxer = Demuxer::new();
    segment(&mut demuxer, start, HD1.0);
    demuxer.reset();
    let units = segment(&mut demuxer, 0, HD0.0);
    compare(&units, HD0.1, probed(HD0.1, Track::Video)[0].pts);
    assert_eq!(formats(&units).len(), 2);
}

#[test]
fn changes_quality_without_a_gap() {
    let offset = probed(HD0.1, Track::Video)[0].pts;
    let mut demuxer = Demuxer::new();
    segment(&mut demuxer, 0, HD0.0);
    demuxer.discontinuity();
    let units = segment(&mut demuxer, HD_LENGTH + 30_000, SD1.0);
    compare(&units, SD1.1, offset);
    // The sound is the same in both.
    assert!(matches!(
        formats(&units)[..],
        [Format::Video {
            width: 1280,
            height: 720,
            ..
        }]
    ));
}

#[test]
fn follows_a_new_clock() {
    // The clock of `odd0` starts at 1.4 s like that of `hd0`, so it jumps back 4 s here.
    let first = probed(ODD0.1, Track::Video)[0].pts;
    let mut demuxer = Demuxer::new();
    segment(&mut demuxer, 0, HD0.0);
    demuxer.discontinuity();
    let units = segment(&mut demuxer, HD_LENGTH, ODD0.0);
    let start = times(&units, Track::Video)[0];
    assert!((start - HD_LENGTH).abs() < 9000, "{start}");
    assert_eq!(formats(&units).len(), 2);
    let sound = times(&units, Track::Audio)[0] - start;
    assert_eq!(sound, probed(ODD0.1, Track::Audio)[0].pts - first);
    // And then it goes on without a gap.
    let units = segment(&mut demuxer, HD_LENGTH + 4 * 90_000 + 5000, ODD1.0);
    assert_eq!(times(&units, Track::Video)[0], start + 4 * 90_000);
}

#[test]
fn does_not_trust_a_playlist_that_is_far_off() {
    // The same clock goes on, whatever the playlist says.
    let mut demuxer = Demuxer::new();
    segment(&mut demuxer, 0, HD0.0);
    let units = segment(&mut demuxer, 40 * 90_000, HD1.0);
    assert_eq!(times(&units, Track::Video)[0], HD_LENGTH);
    // A new clock begins where the last segment ended.
    let units = segment(&mut demuxer, 80 * 90_000, HD0.0);
    assert!((times(&units, Track::Video)[0] - 2 * HD_LENGTH).abs() < 9000);
}

#[test]
fn leaves_a_gap_for_a_skipped_segment() {
    let mut demuxer = Demuxer::new();
    let [zero, one] = [HD0, HD1].map(|data| {
        let units = segment(&mut Demuxer::new(), 0, data.0);
        samples(&units, Track::Video)
            .into_iter()
            .cloned()
            .collect::<Vec<_>>()
    });
    let mut last = Vec::new();
    for (start, pictures) in [(0, &zero), (2 * HD_LENGTH, &one)] {
        let mut muxer = Muxer::new(0x1B, 0);
        for picture in pictures {
            muxer.pes(
                VIDEO,
                Some(picture.pts + start + 126_000),
                &picture.data,
                184,
            );
        }
        last = segment(&mut demuxer, start, &muxer.bytes);
    }
    assert_eq!(times(&last, Track::Video)[0], 2 * HD_LENGTH);
}

#[test]
fn timestamps_wrap() {
    let units = segment(&mut Demuxer::new(), 0, ODD0.0);
    let mut muxer = Muxer::new(0x1B, 0x0F);
    // The clock wraps after 2 seconds.
    let clock = |pts: i64| (pts - 2 * 90_000) & ((1 << 33) - 1);
    for unit in &units {
        match unit {
            Unit::Sample(s) if s.track == Track::Video => {
                muxer.pes(VIDEO, Some(clock(s.pts)), &s.data, 184);
            }
            Unit::Sample(s) => muxer.pes(AUDIO, Some(clock(s.pts)), &with_header(&s.data), 184),
            Unit::Format(_) => {}
        }
    }
    assert!(sorted(&segment(&mut Demuxer::new(), 0, &muxer.bytes)) == sorted(&units));
}

/// The samples by track, as some tests change how the two are mixed.
fn sorted(units: &[Unit]) -> [Vec<&Sample>; 2] {
    [samples(units, Track::Video), samples(units, Track::Audio)]
}

#[test]
fn splits_pictures_without_delimiters() {
    for data in [HD0, ODD0] {
        let units = segment(&mut Demuxer::new(), 0, data.0);
        let mut pictures: Vec<Sample> =
            samples(&units, Track::Video).into_iter().cloned().collect();
        for picture in &mut pictures {
            assert_eq!(picture.data[..5], [0, 0, 0, 1, 9]);
            picture.data.drain(..6);
        }
        let want: Vec<&Sample> = pictures.iter().collect();

        // Several PES packets per picture, cut anywhere, and headers cut over transport packets.
        let mut muxer = Muxer::new(0x1B, 0);
        for picture in &pictures {
            for (i, piece) in picture.data.chunks(1000).enumerate() {
                let pts = (i == 0).then_some(picture.pts);
                muxer.pes(VIDEO, pts, piece, if i == 0 { 5 } else { 184 });
            }
        }
        assert!(samples(&segment(&mut Demuxer::new(), 0, &muxer.bytes), Track::Video) == want);

        // Several pictures per PES packet, where only the first has a timestamp.
        for count in [2, 3, 7, pictures.len()] {
            let mut muxer = Muxer::new(0x1B, 0);
            for group in pictures.chunks(count) {
                let data: Vec<&[u8]> = group.iter().map(|p| &p.data[..]).collect();
                muxer.pes(VIDEO, Some(group[0].pts), &data.concat(), 184);
            }
            let units = segment(&mut Demuxer::new(), 0, &muxer.bytes);
            assert_eq!(
                times(&units, Track::Video),
                want.iter().map(|p| p.pts).collect::<Vec<_>>()
            );
            assert!(samples(&units, Track::Video) == want);
        }
    }
}

#[test]
fn sound_frames_cross_pes_packets() {
    let units = segment(&mut Demuxer::new(), 0, ODD0.0);
    let frames = samples(&units, Track::Audio);
    let time = |frame: usize| frame as i64 * 1024 * 90_000 / 44_100;
    let bytes: Vec<u8> = frames
        .iter()
        .flat_map(|frame| with_header(&frame.data))
        .collect();
    let mut starts = vec![0];
    for frame in &frames {
        starts.push(starts.last().unwrap() + frame.data.len() + 7);
    }
    let mut muxer = Muxer::new(0, 0x0F);
    for (i, piece) in bytes.chunks(700).enumerate() {
        // The timestamp belongs to the first frame that starts in the packet.
        let first = starts.iter().position(|&start| start >= i * 700).unwrap();
        muxer.pes(AUDIO, Some(126_000 + time(first)), piece, 184);
    }
    let units = segment(&mut Demuxer::new(), 0, &muxer.bytes);
    let ours = samples(&units, Track::Audio);
    assert_eq!(ours.len(), frames.len());
    for (i, (ours, theirs)) in ours.iter().zip(&frames).enumerate() {
        assert_eq!(ours.data, theirs.data);
        assert!((ours.pts - time(i)).abs() <= 1);
    }
}

#[test]
fn starts_at_a_recovery_point() {
    let units = segment(&mut Demuxer::new(), 0, OPEN.0);
    let pictures = samples(&units, Track::Video);
    // Start a few pictures before the second key frame.
    let second = pictures
        .iter()
        .skip(1)
        .position(|picture| picture.key)
        .unwrap()
        + 1;
    let mut muxer = Muxer::new(0x1B, 0);
    for picture in &pictures[second - 3..] {
        muxer.pes(VIDEO, Some(picture.pts), &picture.data, 184);
    }
    let units = segment(&mut Demuxer::new(), pictures[second - 3].pts, &muxer.bytes);
    let ours = samples(&units, Track::Video);
    assert!(ours[0].key && ours[0].data == pictures[second].data);
    // The B-frames before it need the pictures that are missing.
    let leading = |picture: &&&Sample| picture.pts < pictures[second].pts;
    let count = pictures[second..].iter().filter(leading).count();
    assert!(count > 0);
    assert_eq!(ours.len(), pictures.len() - second - count);
    assert_eq!(ours.iter().filter(leading).count(), 0);
}

/// Run with `cargo test --release --test ts -- --ignored --nocapture speed`. `TS` names another
/// segment.
#[test]
#[ignore]
fn speed() {
    let file = std::env::var("TS").map(|path| std::fs::read(path).unwrap());
    let bytes = file.unwrap_or(HD0.0.to_vec());
    let mut out = Vec::new();
    let mut demuxer = Demuxer::new();
    let rounds = 1 + (500 << 20) / bytes.len();
    let started = std::time::Instant::now();
    for _ in 0..rounds {
        out.clear();
        demuxer.start_segment(0);
        for piece in bytes.chunks(16 << 10) {
            demuxer.push(piece, &mut out).unwrap();
        }
        demuxer.end_segment(&mut out).unwrap();
    }
    let speed = (rounds * bytes.len()) as f64 / 1e6 / started.elapsed().as_secs_f64();
    println!("{speed:.0} MB/s, {} units", out.len());
}
