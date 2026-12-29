//! Structural preflight for the three bundled Inter TrueType assets.
//! This checks the directory and required table bounds, not glyph contents.

pub fn check(data: &[u8]) -> Result<(), &'static str> {
    let header = data.get(..12).ok_or("truncated TrueType header")?;
    if header[..4] != [0, 1, 0, 0] {
        return Err("expected a TrueType font");
    }
    let count = usize::from(u16::from_be_bytes([header[4], header[5]]));
    let end = 12 + count * 16;
    let directory = data.get(12..end).ok_or("truncated table directory")?;
    let mut required = [false; 3];
    for entry in directory.chunks_exact(16) {
        let offset = u32::from_be_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let size = u32::from_be_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        if offset < end || offset > data.len() || size > data.len() - offset {
            return Err("table outside font data");
        }
        match &entry[..4] {
            b"head" => required[0] = size >= 54,
            b"maxp" => required[1] = size >= 6,
            b"cmap" => required[2] = size >= 4,
            _ => {}
        }
    }
    if required.contains(&false) {
        return Err("missing or truncated head, maxp or cmap table");
    }
    Ok(())
}
