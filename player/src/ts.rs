//! Unpacks MPEG transport streams into H.264 pictures and AAC frames.
//!
//! For every segment, call [`Demuxer::start_segment`], [`Demuxer::push`] as the bytes come in, and
//! [`Demuxer::end_segment`].
//!
//! # Timestamps
//!
//! The clock in a stream starts anywhere and wraps after 26.5 hours, and the times in a playlist
//! are rounded. So one offset, shared by sound and picture, turns the stream's clock into time since
//! the start of the video. It is looked at only at the first timestamp of a segment:
//!
//! 1. The offset stays if it puts that timestamp within a second of where the last segment ended,
//!    or of the segment's start in the playlist. This is the normal case, also after a change of
//!    quality. No rounding of the playlist gets in, and a skipped segment leaves a gap.
//! 2. Otherwise the clock is a new one, and the segment begins at its start in the playlist.
//! 3. But if the playlist is itself over a second away from where the last segment ended (old
//!    playlists have whole seconds, which add up), the segment begins where the last one ended.
//!
//! After [`Demuxer::reset`] there is no offset, so the first segment begins at its start in the
//! playlist. The first timestamp may be of either track, so the other track can begin a little
//! before that, and `pts` can be slightly negative at the start of a video.

use crate::{Error, Format, Result, Sample, TICKS, Track, Unit};

const PACKET: usize = 188;
const SYNC: u8 = 0x47;
/// Far more than a real picture has. Stops garbage from filling the memory.
const MAX_PICTURE: usize = 8 << 20;

#[derive(Default)]
pub struct Demuxer {
    /// The start of a packet whose end has not arrived.
    carry: Vec<u8>,
    /// The next packet starts right after the last one.
    locked: bool,
    /// The segment had at least one packet.
    found: bool,
    pat: Section,
    pmt: Section,
    pmt_pid: Option<u16>,
    clock: Clock,
    video: Video,
    audio: Audio,
}

impl Demuxer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Begins a segment that starts at `start` in the playlist, in 90 kHz ticks since the start of
    /// the video. What is left of an unfinished segment is dropped.
    pub fn start_segment(&mut self, start: i64) {
        self.carry.clear();
        self.locked = false;
        self.found = false;
        self.clock.segment_start = Some(start);
        self.video.pes.restart();
        self.video.drop_picture();
        self.audio.pes.restart();
    }

    /// Say this before `start_segment` if the playlist marks a discontinuity there, or if the
    /// segment has another quality than the last one. Video goes on at the next key frame.
    pub fn discontinuity(&mut self) {
        self.pmt_pid = None;
        self.pat = Section::default();
        self.pmt = Section::default();
        self.video = Video {
            sent: self.video.sent.take(),
            end: self.video.end,
            ..Video::default()
        };
        self.audio = Audio {
            sent: self.audio.sent,
            end: self.audio.end,
            ..Audio::default()
        };
    }

    /// Forgets everything, for a seek. The formats are sent again, as the caller may have thrown
    /// them away with the samples it still had.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Unpacks the next bytes of the segment. Damaged parts are skipped; the only error is a
    /// stream with nothing in it that can be played.
    pub fn push(&mut self, mut bytes: &[u8], out: &mut Vec<Unit>) -> Result<()> {
        // Complete the packet that was cut off, then go on in `bytes` itself.
        while !self.carry.is_empty() && !bytes.is_empty() {
            let mut carry = std::mem::take(&mut self.carry);
            let old = carry.len();
            let added = bytes.len().min(PACKET);
            carry.extend_from_slice(&bytes[..added]);
            let used = self.packets(&carry, false, out)?;
            if used >= old {
                bytes = &bytes[used - old..];
            } else {
                bytes = &bytes[added..];
                carry.drain(..used);
                self.carry = carry;
            }
        }
        let used = self.packets(bytes, false, out)?;
        self.carry.extend_from_slice(&bytes[used..]);
        Ok(())
    }

    /// Hands out the last picture of the segment. Fails if the segment was no transport stream.
    pub fn end_segment(&mut self, out: &mut Vec<Unit>) -> Result<()> {
        let carry = std::mem::take(&mut self.carry);
        self.packets(&carry, true, out)?;
        self.video.finish_picture(self.video.buf.len(), out);
        self.video.drop_picture();
        if !self.found && !carry.is_empty() {
            return Err(Error(
                "The video segment is not an MPEG transport stream.".into(),
            ));
        }
        Ok(())
    }

    /// Unpacks all whole packets and returns how many bytes it is done with. `last` means that no
    /// more bytes follow.
    fn packets(&mut self, data: &[u8], last: bool, out: &mut Vec<Unit>) -> Result<usize> {
        let mut at = 0;
        while let Some(packet) = data.get(at..at + PACKET) {
            if packet[0] != SYNC {
                self.locked = false;
                at += packet.iter().position(|&b| b == SYNC).unwrap_or(PACKET);
                continue;
            }
            if !self.locked {
                // This may be any byte with that value, so look for the next packet too.
                match data.get(at + PACKET) {
                    Some(&SYNC) => {}
                    None if last => {}
                    None => break,
                    Some(_) => {
                        at += 1;
                        continue;
                    }
                }
                self.locked = true;
                self.found = true;
            }
            self.packet(packet, out)?;
            at += PACKET;
        }
        Ok(at)
    }

    fn packet(&mut self, packet: &[u8], out: &mut Vec<Unit>) -> Result<()> {
        let damaged = packet[1] & 0x80 != 0;
        let scrambled = packet[3] & 0xC0 != 0;
        let has_payload = packet[3] & 0x10 != 0;
        if damaged || scrambled || !has_payload {
            return Ok(());
        }
        let mut at = 4;
        let mut jump = false;
        if packet[3] & 0x20 != 0 {
            at += 1 + packet[4] as usize;
            jump = packet[4] > 0 && packet[5] & 0x80 != 0;
        }
        let Some(payload) = packet.get(at..).filter(|p| !p.is_empty()) else {
            return Ok(());
        };
        let start = packet[1] & 0x40 != 0;
        let counter = packet[3] & 0x0F;
        let pid = Some(u16::from_be_bytes([packet[1] & 0x1F, packet[2]]));

        if pid == Some(0) {
            if let Some(table) = self.pat.push(start, payload) {
                self.pmt_pid = pmt_pid(table).or(self.pmt_pid);
            }
        } else if pid == self.pmt_pid {
            if let Some(table) = self.pmt.push(start, payload)
                && let Some([video, audio]) = stream_pids(table)
            {
                if video.or(audio).is_none() {
                    return Err(Error(
                        "The video has no H.264 picture and no AAC sound.".into(),
                    ));
                }
                if video != self.video.pes.pid {
                    self.video.finish_picture(self.video.buf.len(), out);
                    self.video.drop_picture();
                    self.video.pes = Pes {
                        pid: video,
                        ..Pes::default()
                    };
                }
                if audio != self.audio.pes.pid {
                    self.audio.pes = Pes {
                        pid: audio,
                        ..Pes::default()
                    };
                }
            }
        } else if pid == self.video.pes.pid {
            match self.video.pes.check(counter, start, jump) {
                Check::Repeated => return Ok(()),
                Check::Lost => self.video.drop_picture(),
                Check::Good => {}
            }
            self.video.push(start, payload, &mut self.clock, out);
            self.clock.end = self.video.end.max(self.audio.end);
        } else if pid == self.audio.pes.pid {
            match self.audio.pes.check(counter, start, jump) {
                Check::Repeated => return Ok(()),
                Check::Lost => self.audio.drop_frame(),
                Check::Good => {}
            }
            self.audio.push(start, payload, &mut self.clock, out);
            self.clock.end = self.video.end.max(self.audio.end);
        }
        Ok(())
    }
}

/// Turns the stream's clock into time since the start of the video; see the top of this file.
#[derive(Default)]
struct Clock {
    /// A time on the stream's clock and what it is in the video.
    known: Option<(i64, i64)>,
    /// Where the current segment starts in the playlist, until its first timestamp.
    segment_start: Option<i64>,
    /// Where the samples so far end.
    end: i64,
}

impl Clock {
    fn time(&mut self, stamp: i64) -> i64 {
        // The difference, as a signed number of 33 bits, also works across a wrap.
        let mut time = self
            .known
            .map(|(from, to)| to + ((stamp - from) << 31 >> 31));
        if let Some(start) = self.segment_start.take() {
            let near = |a: i64, b: i64| (a - b).abs() < TICKS;
            time = match time {
                Some(time) if near(time, self.end) || near(time, start) => Some(time),
                Some(_) if !near(start, self.end) => Some(self.end),
                _ => Some(start),
            };
        }
        let time = time.unwrap_or(0);
        self.known = Some((stamp, time));
        time
    }
}

/// Collects a table (PAT or PMT), which may take several packets.
#[derive(Default)]
struct Section(Vec<u8>);

impl Section {
    /// Returns the table without its checksum when it is whole and undamaged.
    fn push(&mut self, start: bool, payload: &[u8]) -> Option<&[u8]> {
        const MAX: usize = 4096;
        if start {
            self.0.clear();
            self.0
                .extend_from_slice(payload.get(1 + payload[0] as usize..)?);
        } else if !self.0.is_empty() && self.0.len() < MAX {
            self.0.extend_from_slice(payload);
        }
        let length = u16::from_be_bytes([self.0.get(1)? & 0x0F, *self.0.get(2)?]);
        let table = self.0.get(..3 + length as usize)?;
        if crc(table) != 0 {
            return None;
        }
        table
            .get(..table.len().checked_sub(4)?)
            .filter(|table| !table.is_empty())
    }
}

/// The checksum of MPEG tables. It is 0 for a table with its checksum at the end.
fn crc(data: &[u8]) -> u32 {
    data.iter().fold(!0, |crc, &byte| {
        (0..8).fold(crc ^ (byte as u32) << 24, |crc, _| {
            (crc << 1) ^ if crc >> 31 == 1 { 0x04C1_1DB7 } else { 0 }
        })
    })
}

/// Reads from the PAT where the PMT of the first program is.
fn pmt_pid(pat: &[u8]) -> Option<u16> {
    if pat[0] != 0 {
        return None;
    }
    let program = pat
        .get(8..)?
        .as_chunks::<4>()
        .0
        .iter()
        .find(|p| p[..2] != [0, 0])?;
    Some(u16::from_be_bytes([program[2] & 0x1F, program[3]]))
}

/// Reads from the PMT where the first H.264 and the first AAC stream are.
fn stream_pids(pmt: &[u8]) -> Option<[Option<u16>; 2]> {
    if pmt[0] != 2 {
        return None;
    }
    let length = |at: usize| Some(u16::from_be_bytes([pmt.get(at)? & 0x0F, *pmt.get(at + 1)?]));
    let mut pids = [None; 2];
    let mut at = 12 + length(10)? as usize;
    while let Some(stream) = pmt.get(at..at + 5) {
        let pid = u16::from_be_bytes([stream[1] & 0x1F, stream[2]]);
        match stream[0] {
            0x1B => pids[0] = pids[0].or(Some(pid)),
            0x0F => pids[1] = pids[1].or(Some(pid)),
            _ => {}
        }
        at += 5 + length(at + 3)? as usize;
    }
    Some(pids)
}

/// Takes the PES headers out of the packets of one stream.
#[derive(Default)]
struct Pes {
    pid: Option<u16>,
    /// The continuity counter of the last packet.
    counter: Option<u8>,
    /// The header while it is not whole. It can take several packets.
    header: Vec<u8>,
    state: State,
}

#[derive(Default, PartialEq)]
enum State {
    /// Something is missing. Wait for the next PES packet.
    #[default]
    Skip,
    Header,
    Body,
}

enum Check {
    Good,
    Repeated,
    Lost,
}

/// What a transport packet adds to a stream.
struct Piece<'a> {
    /// A PES packet starts here, with this timestamp if it has one.
    start: Option<Option<i64>>,
    data: &'a [u8],
}

impl Pes {
    fn restart(&mut self) {
        self.counter = None;
        self.state = State::Skip;
    }

    /// Checks that no packet is missing before this one. `jump` says that the counter may jump.
    fn check(&mut self, counter: u8, start: bool, jump: bool) -> Check {
        let last = self.counter.replace(counter);
        if jump || last.is_none_or(|last| (last + 1) & 0x0F == counter) {
            return Check::Good;
        }
        if last == Some(counter) {
            return Check::Repeated;
        }
        if !start {
            self.state = State::Skip;
        }
        Check::Lost
    }

    fn push<'a>(&'a mut self, start: bool, payload: &'a [u8]) -> Option<Piece<'a>> {
        if start {
            self.header.clear();
            self.state = State::Header;
        }
        match self.state {
            State::Skip => return None,
            State::Body => {
                return Some(Piece {
                    start: None,
                    data: payload,
                });
            }
            State::Header => self.header.extend_from_slice(payload),
        }
        let header = &self.header;
        let data = header.get(9 + *header.get(8)? as usize..)?;
        if header[..3] != [0, 0, 1] {
            self.state = State::Skip;
            return None;
        }
        self.state = State::Body;
        let stamp = match header[7] & 0x80 != 0 && header[8] >= 5 {
            true => read_stamp(&header[9..14]),
            false => None,
        };
        Some(Piece {
            start: Some(stamp),
            data,
        })
    }
}

/// Reads a timestamp of 33 bits, which has a 1 after every part.
fn read_stamp(b: &[u8]) -> Option<i64> {
    let b: [i64; 5] = std::array::from_fn(|i| b[i] as i64);
    let whole = b[0] & b[2] & b[4] & 1 == 1;
    whole.then_some((b[0] >> 1 & 7) << 30 | b[1] << 22 | (b[2] >> 1) << 15 | b[3] << 7 | b[4] >> 1)
}

/// Splits H.264 into pictures.
struct Video {
    pes: Pes,
    /// The current picture, and what of the next one came in the same packet.
    buf: Vec<u8>,
    /// Up to here `buf` was searched for start codes.
    scanned: usize,
    /// Where the NAL units of the current picture are in `buf`, at the 00 00 01.
    nals: Vec<usize>,
    has_slice: bool,
    /// When to show the current picture, if the stream says so.
    time: Option<i64>,
    /// Where the last PES packet starts in `buf`, and its time until a picture takes it.
    pes_start: usize,
    pes_time: Option<i64>,

    /// The last parameter sets, with start codes.
    sps: Vec<u8>,
    pps: Vec<u8>,
    info: Option<Sps>,
    /// The parameter sets of the last format handed out.
    sent: Option<(Vec<u8>, Vec<u8>)>,
    /// No key frame came yet.
    waiting: bool,
    /// Pictures before this time need pictures from before the first key frame.
    first: Option<i64>,
    /// The time and the order count of the last picture, and the latest time so far.
    last: Option<(i64, i64)>,
    latest: i64,
    end: i64,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            pes: Pes::default(),
            buf: Vec::new(),
            scanned: 0,
            nals: Vec::new(),
            has_slice: false,
            time: None,
            pes_start: 0,
            pes_time: None,
            sps: Vec::new(),
            pps: Vec::new(),
            info: None,
            sent: None,
            waiting: true,
            first: None,
            last: None,
            latest: 0,
            end: 0,
        }
    }
}

impl Video {
    fn push(&mut self, start: bool, payload: &[u8], clock: &mut Clock, out: &mut Vec<Unit>) {
        let Some(piece) = self.pes.push(start, payload) else {
            return;
        };
        if let Some(stamp) = piece.start {
            self.pes_start = self.buf.len();
            self.pes_time = stamp.map(|stamp| clock.time(stamp));
        }
        self.buf.extend_from_slice(piece.data);
        self.split(out);
        if self.buf.len() > MAX_PICTURE {
            self.drop_picture();
            self.pes.state = State::Skip;
        }
    }

    fn drop_picture(&mut self) {
        self.buf.clear();
        self.scanned = 0;
        self.nals.clear();
        self.has_slice = false;
        self.pes_start = 0;
        self.pes_time = None;
    }

    /// Looks through the new bytes and hands out the current picture when the next one starts.
    fn split(&mut self, out: &mut Vec<Unit>) {
        while let Some(mut nal) = find_start_code(&self.buf, self.scanned) {
            self.scanned = nal;
            let Some(&[_, _, _, header, first]) = self.buf[nal..].first_chunk() else {
                return;
            };
            let (slice, starts_picture) = match header & 0x1F {
                // A slice that begins with macroblock 0.
                1 | 2 | 5 => (true, first & 0x80 != 0),
                // These come before the slices of a picture.
                6..=9 | 14..=18 => (false, true),
                _ => (false, false),
            };
            if self.nals.is_empty() || (self.has_slice && starts_picture) {
                // The start code may have one more zero.
                let extra = nal != self.pes_start && nal > 0 && self.buf[nal - 1] == 0;
                let start = nal - extra as usize;
                self.finish_picture(start, out);
                self.time = if start >= self.pes_start {
                    self.pes_time.take()
                } else {
                    None
                };
                self.buf.drain(..start);
                self.pes_start = self.pes_start.saturating_sub(start);
                self.nals.clear();
                self.has_slice = false;
                nal -= start;
            }
            self.nals.push(nal);
            self.has_slice |= slice;
            self.scanned = nal + 3;
        }
        self.scanned = self.scanned.max(self.buf.len().saturating_sub(2));
    }

    /// Hands out the current picture, which ends at `end` in `buf`.
    fn finish_picture(&mut self, end: usize, out: &mut Vec<Unit>) {
        let mut slice: &[u8] = &[];
        let (mut sps, mut pps) = (Vec::new(), Vec::new());
        let (mut idr, mut recovery) = (false, false);
        for (i, &start) in self.nals.iter().enumerate() {
            let nal = &self.buf[start + 3..*self.nals.get(i + 1).unwrap_or(&end)];
            match nal.first().map_or(0, |header| header & 0x1F) {
                kind @ (1 | 2 | 5) => {
                    idr |= kind == 5;
                    if slice.is_empty() {
                        slice = nal;
                    }
                }
                6 => recovery |= has_recovery_point(nal),
                7 => add_nal(&mut sps, nal),
                8 => add_nal(&mut pps, nal),
                _ => {}
            }
        }
        // Without its first slice the picture is damaged.
        if slice.get(1).is_none_or(|first| first & 0x80 == 0) {
            return;
        }
        if let Some(info) = sps.get(4..).and_then(Sps::parse) {
            self.sps = sps;
            self.info = Some(info);
        }
        if !pps.is_empty() {
            self.pps = pps;
        }
        let Some(info) = self.info.as_ref().filter(|_| !self.pps.is_empty()) else {
            return;
        };

        let order = info.order_count(slice);
        let time = self.time.take().or_else(|| match (self.last?, order) {
            // The order count goes up by 2 per picture, in the order of showing.
            ((time, last), Some(order)) if !idr => {
                let half = 1 << (info.order_bits - 1);
                let steps = ((order - last + half) & (2 * half - 1)) - half;
                Some(time + steps * info.frame_ticks / 2)
            }
            _ => Some(self.latest + info.frame_ticks),
        });
        let Some(time) = time else { return };
        self.latest = if idr { time } else { self.latest.max(time) };
        self.last = Some((time, order.unwrap_or(0)));

        let key = idr || recovery;
        if key {
            self.first = self.waiting.then_some(time);
            self.waiting = false;
        }
        if self.waiting || self.first.is_some_and(|first| time < first) {
            return;
        }
        if key
            && self
                .sent
                .as_ref()
                .is_none_or(|(s, p)| *s != self.sps || *p != self.pps)
        {
            self.sent = Some((self.sps.clone(), self.pps.clone()));
            out.push(Unit::Format(Format::Video {
                width: info.width,
                height: info.height,
                sps: self.sps.clone(),
                pps: self.pps.clone(),
            }));
        }
        self.end = time + info.frame_ticks;
        let data = self.buf[..end].to_vec();
        out.push(Unit::Sample(Sample {
            track: Track::Video,
            pts: time,
            key,
            data,
        }));
    }
}

/// Finds the next 00 00 01.
fn find_start_code(data: &[u8], mut at: usize) -> Option<usize> {
    const WORD: usize = size_of::<usize>();
    const ONES: usize = usize::MAX / 255;
    loop {
        // Skip whole words with no zero in them, which are nearly all.
        while let Some(word) = data.get(at..)?.first_chunk::<WORD>() {
            let word = usize::from_ne_bytes(*word);
            if word.wrapping_sub(ONES) & !word & (ONES << 7) != 0 {
                break;
            }
            at += WORD;
        }
        for i in at..at + WORD {
            if data.get(i..i + 3)? == [0, 0, 1] {
                return Some(i);
            }
        }
        at += WORD;
    }
}

/// Adds a NAL unit with a start code, without the zeros after it.
fn add_nal(to: &mut Vec<u8>, nal: &[u8]) {
    let end = nal.iter().rposition(|&b| b != 0).map_or(0, |last| last + 1);
    to.extend_from_slice(&[0, 0, 0, 1]);
    to.extend_from_slice(&nal[..end]);
}

/// Takes out the 03 bytes that keep start codes from appearing inside a NAL unit.
fn unescape(nal: &[u8]) -> Vec<u8> {
    let mut data = Vec::with_capacity(nal.len());
    let mut zeros = 0;
    for &byte in nal {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        data.push(byte);
    }
    data
}

/// Whether an SEI unit says that decoding can start at this picture although it is no IDR picture.
fn has_recovery_point(nal: &[u8]) -> bool {
    // Numbers over 254 are written as a row of 255s and the rest.
    fn number(data: &mut &[u8]) -> Option<usize> {
        let count = data.iter().position(|&b| b != 255)?;
        let last = data[count] as usize;
        *data = &data[count + 1..];
        Some(count * 255 + last)
    }
    let data = unescape(nal);
    let mut rest = data.get(1..).unwrap_or(&[]);
    while let (Some(kind), Some(size)) = (number(&mut rest), number(&mut rest)) {
        if kind == 6 {
            // Starts with the number of pictures until all is right, where 0 is a single 1 bit.
            return rest.first().is_some_and(|b| b & 0x80 != 0);
        }
        rest = rest.get(size..).unwrap_or(&[]);
    }
    false
}

/// What we need from a sequence parameter set.
struct Sps {
    width: u32,
    height: u32,
    separate_planes: bool,
    frame_num_bits: u32,
    /// The size of the order count in the slices, or 0 if they have none.
    order_bits: u32,
    frames_only: bool,
    /// How long a picture is shown, in 90 kHz ticks.
    frame_ticks: i64,
}

impl Sps {
    /// Reads the NAL unit, starting with its header byte.
    fn parse(nal: &[u8]) -> Option<Sps> {
        let data = unescape(nal);
        let mut bits = Bits { data: &data, at: 8 };
        let profile = bits.read(8)?;
        bits.read(16)?; // constraints and level
        bits.number()?; // id
        let mut chroma = 1;
        let mut separate_planes = false;
        if [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135].contains(&profile) {
            chroma = bits.number()?;
            if chroma == 3 {
                separate_planes = bits.flag()?;
            }
            bits.number()?; // bit depths
            bits.number()?;
            bits.flag()?;
            if bits.flag()? {
                for i in 0..if chroma == 3 { 12 } else { 8 } {
                    if bits.flag()? {
                        bits.skip_scaling_list(if i < 6 { 16 } else { 64 })?;
                    }
                }
            }
        }
        let frame_num_bits = bits.number()?.checked_add(4).filter(|&n| n <= 16)?;
        let mut order_bits = 0;
        match bits.number()? {
            0 => order_bits = bits.number()?.checked_add(4).filter(|&n| n <= 16)?,
            1 => {
                bits.flag()?;
                bits.number()?;
                bits.number()?;
                for _ in 0..bits.number()? {
                    bits.number()?;
                }
            }
            _ => {}
        }
        bits.number()?; // reference frames
        bits.flag()?;
        // In macroblocks of 16 pixels. 1024 of them are far over any level's limit.
        let columns = bits.number()?.checked_add(1).filter(|&n| n <= 1024)?;
        let rows = bits.number()?.checked_add(1).filter(|&n| n <= 1024)?;
        let frames_only = bits.flag()?;
        let field_rows = if frames_only { 1 } else { 2 };
        if !frames_only {
            bits.flag()?;
        }
        bits.flag()?;
        let mut crop = [0; 4];
        if bits.flag()? {
            for side in &mut crop {
                *side = bits.number()?.min(1 << 15);
            }
        }
        // Cropping counts in chroma samples.
        let step_x = if chroma == 1 || chroma == 2 { 2 } else { 1 };
        let step_y = field_rows * if chroma == 1 { 2 } else { 1 };
        Some(Sps {
            width: (columns * 16)
                .checked_sub((crop[0] + crop[1]) * step_x)
                .filter(|&n| n > 0)?,
            height: (rows * field_rows * 16)
                .checked_sub((crop[2] + crop[3]) * step_y)
                .filter(|&n| n > 0)?,
            separate_planes,
            frame_num_bits,
            order_bits,
            frames_only,
            // 30 pictures a second if it doesn't say.
            frame_ticks: bits.frame_ticks().unwrap_or(TICKS / 30),
        })
    }

    /// Reads from a slice where its picture comes in the order of showing.
    fn order_count(&self, slice: &[u8]) -> Option<i64> {
        if self.order_bits == 0 {
            return None;
        }
        let data = unescape(&slice[..slice.len().min(32)]);
        let mut bits = Bits { data: &data, at: 8 };
        bits.number()?; // first macroblock
        bits.number()?; // type
        bits.number()?; // picture parameter set
        if self.separate_planes {
            bits.read(2)?;
        }
        bits.read(self.frame_num_bits)?;
        if !self.frames_only && bits.flag()? {
            bits.flag()?;
        }
        if slice[0] & 0x1F == 5 {
            bits.number()?;
        }
        Some(bits.read(self.order_bits)? as i64)
    }
}

/// Reads bits from the highest to the lowest.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn read(&mut self, count: u32) -> Option<u32> {
        let mut value = 0;
        for _ in 0..count {
            let byte = *self.data.get(self.at / 8)?;
            value = value << 1 | (byte >> (7 - self.at % 8) & 1) as u32;
            self.at += 1;
        }
        Some(value)
    }

    fn flag(&mut self) -> Option<bool> {
        Some(self.read(1)? == 1)
    }

    /// Reads an Exp-Golomb number, which starts with as many zeros as it has bits after the first 1.
    fn number(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while !self.flag()? {
            zeros += 1;
        }
        if zeros > 31 {
            return None;
        }
        Some((1 << zeros) - 1 + self.read(zeros)?)
    }

    fn skip_scaling_list(&mut self, size: u32) -> Option<()> {
        let (mut last, mut next) = (8, 8);
        for _ in 0..size {
            if next != 0 {
                // Even numbers stand for negative ones: 1, -1, 2, -2, ...
                let code = self.number()? as i64;
                let delta = if code % 2 == 1 {
                    (code + 1) / 2
                } else {
                    -code / 2
                };
                next = (last + delta) & 0xFF;
            }
            if next != 0 {
                last = next;
            }
        }
        Some(())
    }

    /// Reads the time per picture from the optional end of a sequence parameter set.
    fn frame_ticks(&mut self) -> Option<i64> {
        if !self.flag()? {
            return None;
        }
        if self.flag()? && self.read(8)? == 255 {
            self.read(32)?; // shape of the pixels
        }
        if self.flag()? {
            self.flag()?; // overscan
        }
        if self.flag()? {
            self.read(4)?; // colors
            if self.flag()? {
                self.read(24)?;
            }
        }
        if self.flag()? {
            self.number()?; // position of the chroma samples
            self.number()?;
        }
        if !self.flag()? {
            return None;
        }
        let (units, scale) = (self.read(32)? as i64, self.read(32)? as i64);
        // Counts fields, so two per picture.
        (2 * TICKS * units)
            .checked_div(scale)
            .filter(|ticks| (1..=TICKS).contains(ticks))
    }
}

/// Splits AAC into frames.
#[derive(Default)]
struct Audio {
    pes: Pes,
    buf: Vec<u8>,
    /// Up to here `buf` was handed out.
    used: usize,
    /// Where the last PES packet starts in `buf`, and its time until a frame takes it.
    pes_time: Option<(usize, i64)>,
    /// The last time from the stream, and the number of frames since then.
    base: Option<(i64, i64)>,
    /// The last format handed out.
    sent: Option<Adts>,
    format: Option<Adts>,
    /// Another format that the last frame had. A single one is taken for damage.
    other: Option<Adts>,
    end: i64,
}

impl Audio {
    fn push(&mut self, start: bool, payload: &[u8], clock: &mut Clock, out: &mut Vec<Unit>) {
        let Some(piece) = self.pes.push(start, payload) else {
            return;
        };
        if self.used > 4096 {
            self.buf.drain(..self.used);
            self.pes_time = self
                .pes_time
                .map(|(at, time)| (at.saturating_sub(self.used), time));
            self.used = 0;
        }
        if let Some(Some(stamp)) = piece.start {
            self.pes_time = Some((self.buf.len(), clock.time(stamp)));
        }
        self.buf.extend_from_slice(piece.data);
        self.split(out);
    }

    fn drop_frame(&mut self) {
        self.buf.clear();
        self.used = 0;
        self.pes_time = None;
        self.base = None;
    }

    fn split(&mut self, out: &mut Vec<Unit>) {
        while let Some(header) = self.buf[self.used..].first_chunk() {
            let rest = &self.buf[self.used..];
            let parsed = Adts::parse(header);
            if let Some((_, _, size)) = parsed
                && rest.len() < size
            {
                return;
            }
            // If the next frame doesn't start right after it, this isn't a frame.
            let parsed = parsed.filter(|&(_, _, size)| {
                rest.get(size..size + 2)
                    .is_none_or(|next| next[0] == 0xFF && next[1] & 0xF6 == 0xF0)
            });
            let Some((format, header, size)) = parsed else {
                let next = rest[1..].iter().position(|&b| b == 0xFF);
                self.used += next.map_or(rest.len(), |next| next + 1);
                continue;
            };
            let data = &rest[header..size];
            if let Some((at, time)) = self.pes_time
                && self.used >= at
            {
                self.base = Some((time, 0));
                self.pes_time = None;
            }
            self.used += size;
            let Some((time, frames)) = &mut self.base else {
                continue;
            };
            let pts = *time + *frames * 1024 * TICKS / format.rate() as i64;
            *frames += 1;
            self.end = *time + *frames * 1024 * TICKS / format.rate() as i64;

            if self.format != Some(format) {
                if self.format.is_some() && self.other.replace(format) != Some(format) {
                    continue;
                }
                self.format = Some(format);
                if self.sent != Some(format) {
                    self.sent = Some(format);
                    out.push(Unit::Format(format.format()));
                }
            }
            self.other = None;
            let data = data.to_vec();
            out.push(Unit::Sample(Sample {
                track: Track::Audio,
                pts,
                key: true,
                data,
            }));
        }
    }
}

/// The format in the header of an AAC frame.
#[derive(Clone, Copy, PartialEq)]
struct Adts {
    rate_index: u8,
    channels: u8,
}

const RATES: [u32; 13] = [
    96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
];

impl Adts {
    /// Returns the format, the size of the header and the size of the frame with its header.
    fn parse(h: &[u8; 7]) -> Option<(Adts, usize, usize)> {
        let rate_index = h[2] >> 2 & 0x0F;
        let channels = (h[2] & 1) << 2 | h[3] >> 6;
        let header = if h[1] & 1 == 1 { 7 } else { 9 };
        let size = (h[3] as usize & 3) << 11 | (h[4] as usize) << 3 | h[5] as usize >> 5;
        let one_block = h[6] & 3 == 0;
        let good = h[0] == 0xFF
            && h[1] & 0xF6 == 0xF0
            && (rate_index as usize) < RATES.len()
            && channels != 0
            && size > header
            && one_block;
        good.then_some((
            Adts {
                rate_index,
                channels,
            },
            header,
            size,
        ))
    }

    fn rate(self) -> u32 {
        RATES[self.rate_index as usize]
    }

    fn format(self) -> Format {
        // Always says AAC-LC (2). HE-AAC then plays as its AAC-LC part, at half the rate.
        let config = 2u16 << 11 | (self.rate_index as u16) << 7 | (self.channels as u16) << 3;
        Format::Audio {
            rate: self.rate(),
            channels: if self.channels == 7 { 8 } else { self.channels },
            config: config.to_be_bytes().to_vec(),
        }
    }
}
