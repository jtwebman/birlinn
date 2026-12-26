//! The size of the pictures in a HEIC or AVIF by their own bitstreams. The size its boxes name is
//! only a claim: Android's decoder makes room for what the bitstream codes, then scales it. A
//! file its extractor (`MPEG4Extractor` and `ItemTable`) could read otherwise than this does fails.

use std::collections::BTreeMap;

use super::MOST_PIXELS;

/// The least a coded picture may have whatever the file claims, so that a small photo stored as
/// one tile passes.
const TILE_PIXELS: u64 = 1 << 20;
/// Encoders round a coded side up to whole blocks, of at most this many pixels.
const BLOCK: u64 = 64;
/// The most of the pictures' data that is read when several share the same bytes, as equal tiles
/// do.
const MOST_READ: usize = 1 << 26;

/// Whether no picture in `encoded` is coded larger than the `claimed` size. A file that is no HEIC
/// or AVIF passes, since its decoder reads one size for both. One this can't follow, or that holds
/// a movie, does not.
pub(super) fn within(encoded: &[u8], claimed: [u32; 2]) -> bool {
    if encoded.get(4..8) != Some(b"ftyp") {
        return true;
    }
    let [width, height] = claimed.map(|side| u64::from(side).next_multiple_of(BLOCK));
    let most = width.saturating_mul(height);
    coded(encoded).is_some_and(|pixels| pixels <= most.clamp(TILE_PIXELS, MOST_PIXELS))
}

/// The pixels of the largest picture any parameter set in the file names, the ones in a picture's
/// own data included, as a decoder follows those too.
fn coded(encoded: &[u8]) -> Option<u64> {
    let mut found = None;
    for (kind, content) in boxes(encoded)? {
        if &kind == b"meta" {
            let (&[0, 0, 0, 0], None) = (content.first_chunk()?, found) else {
                return None;
            };
            found = Some(pictures(encoded, &content[4..])?);
        } else if opened(kind) {
            return None;
        }
    }
    found
}

/// Whether Android looks for pictures in such a box wherever it stands: every one `parseChunk` steps
/// into or hands to `ItemTable`.
fn opened(kind: [u8; 4]) -> bool {
    [
        b"moov", b"trak", b"mdia", b"minf", b"dinf", b"stbl", b"mvex", b"moof", b"traf", b"mfra",
        b"udta", b"ilst", b"sinf", b"schi", b"edts", b"wave", b"meta", b"iloc", b"iinf", b"iprp",
        b"pitm", b"idat", b"iref", b"ipro", b"tref", b"stsd",
    ]
    .contains(&&kind)
}

type Read = fn(&[u8]) -> Option<u64>;

fn pictures(file: &[u8], meta: &[u8]) -> Option<u64> {
    let mut largest = 0;
    let mut read: Option<(Read, [u8; 4])> = None;
    let mut kinds = BTreeMap::new();
    let mut held = None;
    let children = boxes(meta)?;
    for (kind, content) in &children {
        match kind {
            b"iprp" => {
                for (_, container) in boxes(content)?.iter().filter(|(kind, _)| kind == b"ipco") {
                    for (kind, property) in boxes(container)? {
                        let (pixels, reads): (_, Read) = match &kind {
                            b"hvcC" => (hevc_configuration(property)?, hevc),
                            b"av1C" => (av1(property.get(4..)?)?, av1),
                            _ => continue,
                        };
                        // The configuration picks the decoder, whatever an item's type says.
                        if read.is_some_and(|(_, other)| other != kind) {
                            return None;
                        }
                        read = Some((reads, kind));
                        largest = largest.max(pixels);
                    }
                }
            }
            b"iinf" => item_kinds(content, &mut kinds)?,
            b"idat" if held.is_none() => held = Some(*content),
            b"dinf" if boxes(content)?.iter().all(|(kind, _)| kind == b"dref") => {}
            b"iloc" | b"pitm" | b"iref" => {}
            kind if opened(*kind) => return None,
            _ => {}
        }
    }
    let (read, _) = read?;
    let mut left = MOST_READ.max(file.len());
    for (_, locations) in children.iter().filter(|(kind, _)| kind == b"iloc") {
        for (id, data) in item_data(locations, file, held.unwrap_or_default())? {
            if let Some(b"hvc1" | b"hev1" | b"av01") = kinds.get(&id) {
                left = left.checked_sub(data.len())?;
                largest = largest.max(read(data)?);
            }
        }
    }
    (largest > 0).then_some(largest)
}

/// The boxes laid end to end in `content`: each one's type and what it holds. One without a size,
/// which would run to the end, is stepped into by Android and so not followed.
fn boxes(content: &[u8]) -> Option<Vec<([u8; 4], &[u8])>> {
    let mut found = Vec::new();
    let mut rest = Bytes(content);
    while !rest.0.is_empty() {
        let short = rest.number(4)?;
        let kind = rest.take(4)?.try_into().ok()?;
        let length = match short {
            1 => rest.number(8)?.checked_sub(16)?,
            _ => short.checked_sub(8)?,
        };
        found.push((kind, rest.take(usize::try_from(length).ok()?)?));
    }
    Some(found)
}

/// Each item's type by its id. Of two with one id Android takes the first it can show.
fn item_kinds(items: &[u8], kinds: &mut BTreeMap<u64, [u8; 4]>) -> Option<()> {
    let mut items = Bytes(items);
    let version = items.number(4)? >> 24;
    items.number(if version == 0 { 2 } else { 4 })?;
    for (kind, item) in boxes(items.0)? {
        if &kind != b"infe" {
            continue;
        }
        let mut item = Bytes(item);
        let id = match item.number(4)? >> 24 {
            2 => item.number(2)?,
            3 => item.number(4)?,
            _ => return None,
        };
        item.number(2)?;
        let kind = item.take(4)?.try_into().ok()?;
        if kinds.insert(id, kind).is_some() {
            return None;
        }
    }
    Some(())
}

/// Each item's bytes, from the `file` or the meta box's own `held` data. Android reads none in
/// more than one piece.
fn item_data<'a>(locations: &[u8], file: &'a [u8], held: &'a [u8]) -> Option<Vec<(u64, &'a [u8])>> {
    let mut at = Bytes(locations);
    let version = at.number(4)? >> 24;
    let widths = at.number(2)?;
    let width = |place: u32| usize::try_from(widths >> place & 15).ok();
    let id_width = if version < 2 { 2 } else { 4 };
    let mut items = Vec::new();
    for _ in 0..at.number(id_width)? {
        let id = at.number(id_width)?;
        let source = match if version == 0 { 0 } else { at.number(2)? & 15 } {
            0 => file,
            1 => held,
            _ => return None,
        };
        at.number(2)?;
        let base = at.number(width(4)?)?;
        match at.number(2)? {
            0 => continue,
            1 => {}
            _ => return None,
        }
        if version > 0 {
            at.number(width(0)?)?;
        }
        let start = base.checked_add(at.number(width(12)?)?)?;
        let length = usize::try_from(at.number(width(8)?)?).ok()?;
        let from = source.get(usize::try_from(start).ok()?..)?;
        let data = if length == 0 {
            from
        } else {
            from.get(..length)?
        };
        items.push((id, data));
    }
    Some(items)
}

fn hevc_configuration(configuration: &[u8]) -> Option<u64> {
    let mut at = Bytes(configuration.get(21..)?);
    if at.number(1)? & 3 != 3 {
        return None;
    }
    let mut largest = 0;
    for _ in 0..at.number(1)? {
        at.number(1)?;
        for _ in 0..at.number(2)? {
            let length = usize::try_from(at.number(2)?).ok()?;
            largest = largest.max(parameter_set(at.take(length)?)?);
        }
    }
    Some(largest)
}

fn hevc(data: &[u8]) -> Option<u64> {
    let mut at = Bytes(data);
    let mut largest = 0;
    while !at.0.is_empty() {
        let length = usize::try_from(at.number(4)?).ok()?;
        largest = largest.max(parameter_set(at.take(length)?)?);
    }
    Some(largest)
}

/// The pixels a unit names; 0 for one that is no sequence parameter set.
fn parameter_set(unit: &[u8]) -> Option<u64> {
    // A start code can't stand inside a unit, but a decoder given one would start another there.
    if unit.windows(3).any(|three| three == [0, 0, 1]) {
        return None;
    }
    let &[high, low, ref body @ ..] = unit else {
        return None;
    };
    let layer = (high & 1) << 5 | low >> 3;
    if high >> 1 & 63 == 33 && layer == 0 {
        sequence_parameters(body)
    } else {
        Some(0)
    }
}

/// The coded pixels in an HEVC sequence parameter set, before its cropping (H.265, 7.3.2.2).
fn sequence_parameters(escaped: &[u8]) -> Option<u64> {
    let mut plain = Vec::with_capacity(escaped.len());
    let mut zeros = 0;
    for &byte in escaped {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        plain.push(byte);
    }
    let mut at = Bits::new(&plain);
    at.skip(4)?;
    let layers = at.number(3)?;
    at.skip(1 + 96)?;
    let mut levels = 0;
    for layer in 0..8 {
        if layers > 0 {
            let (profile, level) = (at.number(1)?, at.number(1)?);
            if layer < layers {
                levels += 88 * profile + 8 * level;
            }
        }
    }
    at.skip(levels)?;
    at.exponential()?;
    if at.exponential()? == 3 {
        at.skip(1)?;
    }
    Some(at.exponential()?.saturating_mul(at.exponential()?))
}

/// The largest frame an item's units allow. Each item holds its own sequence header (AV1 Image
/// File Format, 2.1), so a frame before one isn't followed.
fn av1(data: &[u8]) -> Option<u64> {
    let mut at = Bytes(data);
    let mut largest = 0;
    let mut sequence: Option<Sequence> = None;
    while !at.0.is_empty() {
        let header = at.number(1)?;
        if header & 4 != 0 {
            at.number(1)?;
        }
        let length = if header & 2 == 0 {
            at.0.len()
        } else {
            let mut length = 0;
            for place in 0..8 {
                let byte = at.number(1)?;
                length |= (byte & 127) << (7 * place);
                if byte < 128 {
                    break;
                }
            }
            usize::try_from(length).ok()?
        };
        let unit = at.take(length)?;
        match header >> 3 & 15 {
            1 => {
                let next = sequence_header(unit)?;
                largest = largest.max(next.pixels);
                sequence = Some(next);
            }
            3 | 6 | 7 if !whole_frame(unit, sequence.as_ref()?)? => return None,
            _ => {}
        }
    }
    Some(largest)
}

struct Sequence {
    pixels: u64,
    /// What a frame header says before whether it has a size of its own, unless this is a still's
    /// short one, which can't have one.
    frame: Option<FrameStart>,
}

struct FrameStart {
    id_bits: u64,
    screen_content: Choice,
    integer_motion: Choice,
}

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Off,
    On,
    ByFrame,
}

/// What an AV1 sequence header says of its frames (AV1, 5.5.1). One with a decoder model, which a
/// photo has no use for, isn't followed.
fn sequence_header(unit: &[u8]) -> Option<Sequence> {
    let mut at = Bits::new(unit);
    at.skip(4)?;
    let short = at.number(1)? == 1;
    if short {
        at.skip(5)?;
    } else {
        if at.number(1)? == 1 {
            at.skip(64)?;
            if at.number(1)? == 1 {
                at.exponential()?;
            }
            if at.number(1)? == 1 {
                return None;
            }
        }
        let delays = at.number(1)? == 1;
        for _ in 0..=at.number(5)? {
            at.skip(12)?;
            if at.number(5)? > 7 {
                at.skip(1)?;
            }
            if delays && at.number(1)? == 1 {
                at.skip(4)?;
            }
        }
    }
    let (width, height) = (at.number(4)? + 1, at.number(4)? + 1);
    let pixels = (at.number(width)? + 1) * (at.number(height)? + 1);
    if short {
        return Some(Sequence {
            pixels,
            frame: None,
        });
    }
    let id_bits = if at.number(1)? == 1 {
        at.number(4)? + at.number(3)? + 3
    } else {
        0
    };
    at.skip(7)?;
    if at.number(1)? == 1 {
        at.skip(2)?;
    }
    let mut choice = || {
        let by_frame = at.number(1)? == 1;
        Some(if by_frame {
            Choice::ByFrame
        } else if at.number(1)? == 1 {
            Choice::On
        } else {
            Choice::Off
        })
    };
    let screen_content = choice()?;
    let integer_motion = if screen_content == Choice::Off {
        Choice::ByFrame
    } else {
        choice()?
    };
    Some(Sequence {
        pixels,
        frame: Some(FrameStart {
            id_bits,
            screen_content,
            integer_motion,
        }),
    })
}

/// Whether a frame has the sequence's size (AV1, 5.9.2). It may name another, up to 65536 each
/// way, and not every decoder holds that to the sequence's. Only a photo's one key frame, shown as
/// it is, is followed.
fn whole_frame(unit: &[u8], sequence: &Sequence) -> Option<bool> {
    let Some(start) = &sequence.frame else {
        return Some(true);
    };
    let mut at = Bits::new(unit);
    if at.number(4)? != 1 {
        return None;
    }
    at.skip(1)?;
    let screen_content = match start.screen_content {
        Choice::ByFrame => at.number(1)? == 1,
        fixed => fixed == Choice::On,
    };
    if screen_content && start.integer_motion == Choice::ByFrame {
        at.skip(1)?;
    }
    at.skip(start.id_bits)?;
    Some(at.number(1)? == 0)
}

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    /// A big-endian number of up to 8 bytes; 0 for none.
    fn number(&mut self, bytes: usize) -> Option<u64> {
        if bytes > 8 {
            return None;
        }
        let taken = self.take(bytes)?;
        Some(
            taken
                .iter()
                .fold(0, |number, byte| number << 8 | u64::from(*byte)),
        )
    }
}

struct Bits<'a> {
    bytes: &'a [u8],
    at: u64,
}

impl<'a> Bits<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn skip(&mut self, count: u64) -> Option<()> {
        self.at = self.at.checked_add(count)?;
        Some(())
    }

    fn number(&mut self, count: u64) -> Option<u64> {
        let mut number = 0;
        for _ in 0..count {
            let byte = self.bytes.get(usize::try_from(self.at / 8).ok()?)?;
            number = number << 1 | u64::from(byte >> (7 - self.at % 8) & 1);
            self.at += 1;
        }
        Some(number)
    }

    /// An Exp-Golomb number, as H.265's `ue(v)` and AV1's `uvlc()`.
    fn exponential(&mut self) -> Option<u64> {
        let mut zeros = 0;
        while self.number(1)? == 0 {
            zeros += 1;
            if zeros > 32 {
                return None;
            }
        }
        Some((1 << zeros) - 1 + self.number(zeros)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Both are 2048 by 1024 in one flat colour, with 64 by 48 written in their `ispe`.
    const HEIC: &[u8] = include_bytes!("understated.heic");
    const AVIF: &[u8] = include_bytes!("understated.avif");
    const CLAIMED: [u32; 2] = [64, 48];
    const CODED: [u32; 2] = [2048, 1024];

    fn boxed(kind: &[u8], content: &[u8]) -> Vec<u8> {
        let size = u32::try_from(content.len() + 8).unwrap().to_be_bytes();
        [&size, kind, content].concat()
    }

    fn at(file: &[u8], bytes: &[u8]) -> usize {
        let found = file.windows(bytes.len()).position(|here| here == bytes);
        found.unwrap()
    }

    #[test]
    fn a_picture_coded_larger_than_the_file_claims_is_told_by_its_bitstream() {
        for file in [HEIC, AVIF] {
            assert_eq!(coded(file), Some(2048 * 1024));
            assert!(!within(file, CLAIMED));
            assert!(within(file, CODED));
            assert!(within(file, [1024, 2048]), "turned");
        }
        assert!(within(include_bytes!("turned.heic"), [48, 64]));
        assert!(within(include_bytes!("moving.webp"), [1, 1]), "no such box");
        assert!(within(b"not a photo", [1, 1]));
        // 64 by 48 in its hvcC and 8192 by 8192 in its data, with an AV1 item's type.
        let hidden = include_bytes!("inband.heic");
        assert_eq!(coded(hidden), Some(8192 * 8192));
        assert!(!within(hidden, CLAIMED));
    }

    #[test]
    fn a_frame_with_a_size_of_its_own_is_not_vouched_for() {
        const WHOLE: &[u8] = include_bytes!("full.avif");
        assert_eq!(coded(WHOLE), Some(64 * 48));
        let start = |unit: u16| {
            let sequence = Sequence {
                pixels: 1,
                frame: Some(FrameStart {
                    id_bits: 2,
                    screen_content: Choice::ByFrame,
                    integer_motion: Choice::ByFrame,
                }),
            };
            whole_frame(&unit.to_be_bytes(), &sequence)
        };
        assert_eq!(start(0b0001_0011_0111_1111), Some(true));
        assert_eq!(start(0b0001_0000_1000_0000), Some(false));
        assert_eq!(start(0b0001_0111_1011_1111), Some(true), "screen content");
        assert_eq!(start(0b0001_0100_0100_0000), Some(false), "screen content");
        assert_eq!(start(0b0011_0000_0000_0000), None, "no key frame");
        let frame = |unit: &[u8]| av1(&[&[0x32, 2], unit].concat());
        assert_eq!(frame(&[0x10, 0]), None, "before any sequence header");
    }

    #[test]
    fn what_android_could_read_otherwise_is_not_vouched_for() {
        let changed = |from: usize, to: &[u8]| {
            let mut file = HEIC.to_vec();
            file[from..from + to.len()].copy_from_slice(to);
            within(&file, CODED)
        };
        let meta = at(HEIC, b"meta");
        assert!(changed(meta + 4, &[0]));
        assert!(!changed(meta + 7, &[1]), "a meta box Android skips");
        assert!(!changed(at(HEIC, b"hdlr") - 4, &[0; 4]), "without a size");
        assert!(!changed(at(HEIC, b"hdlr"), b"udta"), "opened in there");
        assert!(!changed(at(HEIC, b"hvcC"), b"free"), "no size at all");
        let (_, held) = boxes(HEIC).unwrap().remove(1);
        for file in [HEIC, AVIF] {
            assert!(!within(&file[..file.len() - 1], CODED), "cut short");
            for kind in [b"moov", b"udta", b"iprp", b"tref", b"stsd"] {
                assert!(!within(&[file, &boxed(kind, &[])].concat(), CODED));
            }
            assert!(!within(&[file, &boxed(b"meta", held)].concat(), CODED));
            assert!(within(&[file, &boxed(b"mpvd", &[])].concat(), CODED));
        }
        assert!(!within(&HEIC[..at(HEIC, b"meta") - 4], CODED), "no picture");

        let item = boxed(b"infe", b"\x02\0\0\0\0\x01\0\0hvc1\0");
        let twice = [&[0; 6][..], &item, &item].concat();
        assert_eq!(
            item_kinds(&twice[..6 + item.len()], &mut BTreeMap::new()),
            Some(())
        );
        assert_eq!(
            item_kinds(&twice, &mut BTreeMap::new()),
            None,
            "one id twice"
        );
        let pieces = |count: u8| [&[0; 7][..], &[1, 0, 1, 0, 0, 0, count]].concat();
        assert_eq!(item_data(&pieces(1), HEIC, &[]), Some(vec![(1, HEIC)]));
        assert_eq!(item_data(&pieces(2), HEIC, &[]), None);
        assert_eq!(
            parameter_set(&[0x4e, 1, 0, 0, 1, 0x42, 1]),
            None,
            "a start code"
        );
    }
}
