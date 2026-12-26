//! The size of the pictures in a HEIC or AVIF by their own bitstreams. The size its boxes name is
//! only a claim: Android's decoder makes room for what the bitstream codes, then scales it.

/// The least a coded picture may have whatever the file claims, so that a small photo stored as
/// one tile passes.
const TILE_PIXELS: u64 = 1 << 20;
/// Encoders round a coded side up to whole blocks, of at most this many pixels.
const BLOCK: u64 = 64;

/// Whether no picture in `encoded` is coded larger than the `claimed` size. A file that is no HEIC
/// or AVIF passes, since its decoder reads one size for both. One this can't follow, or that holds
/// a movie, does not.
pub(super) fn within(encoded: &[u8], claimed: [u32; 2]) -> bool {
    if encoded.get(4..8) != Some(b"ftyp") {
        return true;
    }
    let [width, height] = claimed.map(|side| u64::from(side).next_multiple_of(BLOCK));
    let most = (width * height).max(TILE_PIXELS);
    coded(encoded).is_some_and(|sizes| {
        !sizes.is_empty() && sizes.iter().all(|[width, height]| width * height <= most)
    })
}

type Size = [u64; 2];

/// Every size a parameter set in the file names, the ones in a picture's own data included, as a
/// decoder follows those too.
fn coded(encoded: &[u8]) -> Option<Vec<Size>> {
    let mut sizes = Vec::new();
    for (kind, meta) in boxes(encoded)? {
        match &kind {
            b"moov" | b"moof" => return None,
            b"meta" => pictures(encoded, meta.get(4..)?, &mut sizes)?,
            _ => {}
        }
    }
    Some(sizes)
}

fn pictures(file: &[u8], meta: &[u8], sizes: &mut Vec<Size>) -> Option<()> {
    let children = boxes(meta)?;
    let all = |wanted: &'static [u8; 4]| {
        let found = children.iter().filter(move |(kind, _)| kind == wanted);
        found.map(|(_, content)| *content)
    };
    for properties in all(b"iprp") {
        for (kind, container) in boxes(properties)? {
            if &kind != b"ipco" {
                continue;
            }
            for (kind, property) in boxes(container)? {
                match &kind {
                    b"hvcC" => hevc_configuration(property, sizes)?,
                    b"av1C" => av1(property.get(4..)?, sizes)?,
                    _ => {}
                }
            }
        }
    }
    let mut kinds = Vec::new();
    for items in all(b"iinf") {
        kinds.extend(item_kinds(items)?);
    }
    let mut held = all(b"idat");
    let (held, None) = (held.next().unwrap_or_default(), held.next()) else {
        return None;
    };
    for locations in all(b"iloc") {
        for (id, data) in item_data(locations, file, held)? {
            for (_, kind) in kinds.iter().filter(|(item, _)| *item == id) {
                match kind {
                    b"hvc1" | b"hev1" => hevc(&data, sizes)?,
                    b"av01" => av1(&data, sizes)?,
                    _ => {}
                }
            }
        }
    }
    Some(())
}

/// The boxes laid end to end in `content`: each one's type and what it holds.
fn boxes(content: &[u8]) -> Option<Vec<([u8; 4], &[u8])>> {
    let mut found = Vec::new();
    let mut rest = Bytes(content);
    while !rest.0.is_empty() {
        let short = rest.number(4)?;
        let kind = rest.take(4)?.try_into().ok()?;
        let length = match short {
            0 => rest.0.len(),
            1 => usize::try_from(rest.number(8)?.checked_sub(16)?).ok()?,
            _ => usize::try_from(short.checked_sub(8)?).ok()?,
        };
        found.push((kind, rest.take(length)?));
    }
    Some(found)
}

fn item_kinds(items: &[u8]) -> Option<Vec<(u64, [u8; 4])>> {
    let mut items = Bytes(items);
    let version = items.number(4)? >> 24;
    items.number(if version == 0 { 2 } else { 4 })?;
    let mut kinds = Vec::new();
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
        kinds.push((id, item.take(4)?.try_into().ok()?));
    }
    Some(kinds)
}

/// Each item's bytes, from the `file` or the meta box's own `held` data.
fn item_data(locations: &[u8], file: &[u8], held: &[u8]) -> Option<Vec<(u64, Vec<u8>)>> {
    let mut at = Bytes(locations);
    let version = at.number(4)? >> 24;
    let widths = at.number(2)?;
    let width = |place: u32| usize::try_from(widths >> place & 15).ok();
    let id_width = if version < 2 { 2 } else { 4 };
    let mut items = Vec::new();
    // Together no more than the file, or a few extents of all of it would be a copy each.
    let mut left = file.len();
    for _ in 0..at.number(id_width)? {
        let id = at.number(id_width)?;
        let source = match if version == 0 { 0 } else { at.number(2)? & 15 } {
            0 => file,
            1 => held,
            _ => return None,
        };
        at.number(2)?;
        let base = at.number(width(4)?)?;
        let mut data = Vec::new();
        for _ in 0..at.number(2)? {
            if version > 0 {
                at.number(width(0)?)?;
            }
            let start = usize::try_from(base.checked_add(at.number(width(12)?)?)?).ok()?;
            let length = usize::try_from(at.number(width(8)?)?).ok()?;
            let from = source.get(start..)?;
            let part = if length == 0 {
                from
            } else {
                from.get(..length)?
            };
            left = left.checked_sub(part.len())?;
            data.extend_from_slice(part);
        }
        items.push((id, data));
    }
    Some(items)
}

fn hevc_configuration(configuration: &[u8], sizes: &mut Vec<Size>) -> Option<()> {
    let mut at = Bytes(configuration.get(21..)?);
    if at.number(1)? & 3 != 3 {
        return None;
    }
    for _ in 0..at.number(1)? {
        at.number(1)?;
        for _ in 0..at.number(2)? {
            let length = usize::try_from(at.number(2)?).ok()?;
            parameter_set(at.take(length)?, sizes)?;
        }
    }
    Some(())
}

fn hevc(data: &[u8], sizes: &mut Vec<Size>) -> Option<()> {
    let mut at = Bytes(data);
    while !at.0.is_empty() {
        let length = usize::try_from(at.number(4)?).ok()?;
        parameter_set(at.take(length)?, sizes)?;
    }
    Some(())
}

fn parameter_set(unit: &[u8], sizes: &mut Vec<Size>) -> Option<()> {
    // A start code can't stand inside a unit, but a decoder given one would start another there.
    if unit.windows(3).any(|three| three == [0, 0, 1]) {
        return None;
    }
    let &[high, low, ref body @ ..] = unit else {
        return None;
    };
    let layer = (high & 1) << 5 | low >> 3;
    if high >> 1 & 63 == 33 && layer == 0 {
        sizes.push(sequence_parameters(body)?);
    }
    Some(())
}

/// The coded size in an HEVC sequence parameter set, before its cropping (H.265, 7.3.2.2).
fn sequence_parameters(escaped: &[u8]) -> Option<Size> {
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
    Some([at.exponential()?, at.exponential()?])
}

fn av1(data: &[u8], sizes: &mut Vec<Size>) -> Option<()> {
    let mut at = Bytes(data);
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
        if header >> 3 & 15 == 1 {
            sizes.push(sequence_header(unit)?);
        }
    }
    Some(())
}

/// The largest frame an AV1 sequence header allows (AV1, 5.5.1). One with a decoder model, which
/// a photo has no use for, isn't followed.
fn sequence_header(unit: &[u8]) -> Option<Size> {
    let mut at = Bits::new(unit);
    at.skip(4)?;
    if at.number(1)? == 1 {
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
    Some([at.number(width)? + 1, at.number(height)? + 1])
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

    #[test]
    fn a_picture_coded_larger_than_the_file_claims_is_told_by_its_bitstream() {
        for file in [HEIC, AVIF] {
            assert!(coded(file).unwrap().contains(&[2048, 1024]));
            assert!(!within(file, CLAIMED));
            assert!(within(file, CODED));
            assert!(within(file, [1024, 2048]), "turned");
        }
        assert!(within(include_bytes!("turned.heic"), [48, 64]));
        assert!(within(include_bytes!("moving.webp"), [1, 1]), "no such box");
        assert!(within(b"not a photo", [1, 1]));
    }

    #[test]
    fn a_size_in_the_pictures_own_data_counts_too() {
        let (_, meta) = boxes(HEIC).unwrap().remove(1);
        let locations = boxes(&meta[4..]).unwrap()[2].1;
        let (id, data) = item_data(locations, HEIC, &[]).unwrap().remove(0);
        assert_eq!(id, 1);
        let mut sizes = Vec::new();
        hevc(&data, &mut sizes).unwrap();
        assert!(sizes.is_empty(), "its only parameter sets are in the hvcC");

        let at = HEIC.windows(3).position(|at| at == [0x42, 1, 1]).unwrap();
        let length = usize::from(HEIC[at - 2]) << 8 | usize::from(HEIC[at - 1]);
        let set = &HEIC[at..at + length];
        let within_data = [&[0, 0, 0, HEIC[at - 1]], set, &data[..]].concat();
        hevc(&within_data, &mut sizes).unwrap();
        assert_eq!(sizes, [[2048, 1024]]);

        let hidden = [&[0x4e, 1, 0, 0, 1], set].concat();
        assert_eq!(parameter_set(&hidden, &mut sizes), None, "a start code");
    }

    #[test]
    fn what_cannot_be_followed_is_not_vouched_for() {
        for file in [HEIC, AVIF] {
            assert!(!within(&file[..file.len() - 1], CODED), "cut short");
            let movie = [file, &[0, 0, 0, 8], b"moov"].concat();
            assert!(!within(&movie, CODED), "a movie has sizes of its own");
        }
        assert!(!within(&HEIC[..20], CODED), "no picture");
    }
}
