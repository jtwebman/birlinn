//! Copies of Rune's glyph and image pages on the GPU, brought up to date a few rows at a time.

use rune_image::pixels::ImageAtlas;
use rune_text::Atlas;

use crate::gl::{Gl, c};

/// A new texture, clamped at its edges and with nearest sampling.
pub fn texture(gl: &Gl) -> u32 {
    let id = gl.gen_texture();
    gl.bind_texture(id);
    gl.tex_param(c::TEXTURE_WRAP_S, c::CLAMP_TO_EDGE);
    gl.tex_param(c::TEXTURE_WRAP_T, c::CLAMP_TO_EDGE);
    gl.tex_param(c::TEXTURE_MIN_FILTER, c::NEAREST);
    gl.tex_param(c::TEXTURE_MAG_FILTER, c::NEAREST);
    id
}

pub struct Page {
    pub id: u32,
    pub size: [u32; 2],
    /// What `tex_param` last set.
    pub smooth: bool,
    /// The rows' hashes, for pages that don't say what changed.
    rows: Vec<u64>,
    stamp: [u64; 3],
}

impl Page {
    fn new(gl: &Gl) -> Self {
        Self {
            id: texture(gl),
            size: [0; 2],
            smooth: false,
            rows: Vec::new(),
            stamp: [u64::MAX; 3],
        }
    }
}

const GLYPHS: usize = rune_paint::ATLAS_SIZE as usize;

fn hash(bytes: &[u8]) -> u64 {
    let (words, rest) = bytes.as_chunks::<8>();
    debug_assert!(rest.is_empty());
    words.iter().fold(0x9e37_79b9_7f4a_7c15, |h: u64, w| {
        (h.rotate_left(5) ^ u64::from_le_bytes(*w)).wrapping_mul(0x517c_c1b7_2722_0a95)
    })
}

#[derive(Default)]
pub struct Pages {
    pub glyphs: Vec<Page>,
    pub images: Vec<Option<Page>>,
}

impl Pages {
    /// Returns how many bytes that sent.
    pub fn sync(&mut self, gl: &Gl, atlas: &Atlas, images: &ImageAtlas) -> usize {
        let mut sent = 0;
        for p in 0..atlas.page_count() {
            if self.glyphs.len() == p {
                self.glyphs.push(Page::new(gl));
            }
            sent += glyphs(gl, &mut self.glyphs[p], atlas, p);
        }
        for page in self
            .images
            .drain(images.pages.len().min(self.images.len())..)
            .flatten()
        {
            gl.delete_texture(page.id);
        }
        self.images.resize_with(images.pages.len(), || None);
        for (n, (slot, page)) in self.images.iter_mut().zip(&images.pages).enumerate() {
            if !page.is_active() || page.width == 0 || page.height == 0 {
                if let Some(old) = slot.take() {
                    gl.delete_texture(old.id);
                }
                continue;
            }
            let copy = slot.get_or_insert_with(|| Page::new(gl));
            let (w, h) = (page.width, page.height);
            let stamp = [page.page_id(), page.content_gen(), 0];
            let same = copy.size == [w, h] && copy.stamp[0] == stamp[0];
            let rows = match page.dirty {
                _ if !same => (0, h),
                Some((from, to)) => (from.min(h), to.min(h)),
                // Untracked pages have no stamp to go by.
                None if stamp != copy.stamp => (0, h),
                None => continue,
            };
            let row = w as usize * 4;
            let owned;
            let data = if page.data().is_empty() {
                owned = images.read_page_rgba(n);
                &owned[..]
            } else {
                page.data()
            };
            if data.len() < row * h as usize {
                continue;
            }
            gl.bind_texture(copy.id);
            if !same {
                gl.tex_image(c::RGBA, w, h, Some(&data[..row * h as usize]));
            } else if rows.1 > rows.0 {
                gl.tex_sub_image(
                    c::RGBA,
                    0,
                    rows.0,
                    w,
                    rows.1 - rows.0,
                    &data[row * rows.0 as usize..row * rows.1 as usize],
                );
            }
            (copy.size, copy.stamp) = ([w, h], stamp);
            sent += if same {
                row * (rows.1 - rows.0) as usize
            } else {
                row * h as usize
            };
        }
        sent
    }

    pub fn delete(&mut self, gl: &Gl) {
        for page in self.glyphs.drain(..).chain(self.images.drain(..).flatten()) {
            gl.delete_texture(page.id);
        }
    }
}

fn glyphs(gl: &Gl, copy: &mut Page, atlas: &Atlas, p: usize) -> usize {
    let rev = atlas.page_content_rev(p);
    let stamp = [
        rev,
        atlas.resets(),
        atlas.page_data(p).map_or(0, <[u8]>::len) as u64,
    ];
    if rev != 0 && copy.stamp == stamp {
        return 0;
    }
    let owned;
    let data = match atlas.page_data(p) {
        Some(data) if !data.is_empty() => data,
        _ if atlas.has_sparse_masks(p) => {
            owned = atlas.read_page_alpha(p);
            &owned[..]
        }
        _ => return 0,
    };
    copy.stamp = stamp;
    let used = (data.len() / GLYPHS).min(GLYPHS);
    gl.bind_texture(copy.id);
    // Room for the page to grow without sending all of it again each time.
    let tall = used.next_power_of_two().max(256) as u32;
    if copy.size[1] < tall {
        gl.tex_image(c::ALPHA, GLYPHS as u32, tall, None);
        copy.size = [GLYPHS as u32, tall];
        copy.rows.clear();
    }
    let known = copy.rows.len();
    copy.rows.resize(used.max(known), 0);
    let mut run = 0..0;
    let mut sent = 0;
    let mut send = |rows: std::ops::Range<usize>| {
        if !rows.is_empty() {
            let bytes = &data[rows.start * GLYPHS..rows.end * GLYPHS];
            gl.tex_sub_image(
                c::ALPHA,
                0,
                rows.start as u32,
                GLYPHS as u32,
                rows.len() as u32,
                bytes,
            );
            sent += bytes.len();
        }
    };
    for y in 0..used {
        let now = hash(&data[y * GLYPHS..(y + 1) * GLYPHS]);
        if y < known && copy.rows[y] == now {
            continue;
        }
        copy.rows[y] = now;
        if run.end != y {
            send(std::mem::replace(&mut run, y..y));
        }
        run.end = y + 1;
    }
    send(run);
    sent
}
