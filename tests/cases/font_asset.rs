#[path = "../../cli/src/web/font_asset.rs"]
mod font;

/// A small directory fixture with empty table bodies. It is only used by the
/// packaging check. It is not a display font and never reaches an OS parser.
pub fn fixture() -> [u8; 124] {
    let mut bytes = [0u8; 124];
    bytes[1] = 1;
    bytes[5] = 3;
    for (i, (tag, start, size)) in [
        (b"head", 60u32, 54u32),
        (b"maxp", 114, 6),
        (b"cmap", 120, 4),
    ]
    .iter()
    .enumerate()
    {
        let pos = 12 + i * 16;
        bytes[pos..pos + 4].copy_from_slice(*tag);
        bytes[pos + 8..pos + 12].copy_from_slice(&start.to_be_bytes());
        bytes[pos + 12..pos + 16].copy_from_slice(&size.to_be_bytes());
    }
    bytes
}

pub fn check(data: &[u8]) {
    // Exercise arbitrary input plus mutations past the header signature.
    let _ = font::check(data);
    let mut bytes = fixture();
    for pair in data.chunks_exact(2).take(64) {
        let index = usize::from(pair[0]) % 60;
        bytes[index] ^= pair[1];
    }
    let _ = font::check(&bytes);
    let truncated = usize::from(data.first().copied().unwrap_or(0)) % bytes.len();
    assert!(font::check(&fixture()[..truncated]).is_err());
}

#[cfg(test)]
#[test]
fn reject_bad_font_assets() {
    let bytes = fixture();
    assert_eq!(font::check(&bytes), Ok(()));
    for len in 0..bytes.len() {
        assert!(font::check(&bytes[..len]).is_err(), "accepted length {len}");
    }
    for index in [0, 4, 12, 20, 24, 36, 40, 52, 56] {
        let mut bad = bytes;
        bad[index..index + 4].fill(0xff);
        assert!(font::check(&bad).is_err(), "accepted corruption at {index}");
    }
}
