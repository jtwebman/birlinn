//! Shapes painted by Rune's CPU painter and kept as pictures.

use std::collections::HashMap;

use rune_cpu_boot::{PresentFrame, Scene, Target};
use rune_paint::Instance;

use crate::gl::{Gl, c};
use crate::textures::texture;

const SIDE: u32 = 1024;
const SHARED: usize = 3;
/// How many pixels sprites with a texture of their own may take before unused ones go.
const OWN: u64 = 6 << 20;

struct Page {
    id: u32,
    size: [u32; 2],
    /// Top, height and used width of each row of sprites. None for a sprite with its own texture.
    shelves: Option<Vec<[u32; 3]>>,
    used: u64,
    smooth: bool,
}

#[derive(Clone, Copy)]
pub struct Sprite {
    pub page: usize,
    pub at: [u32; 2],
    pub texel: [f32; 2],
}

#[derive(Default)]
pub struct Sprites {
    pages: Vec<Option<Page>>,
    known: HashMap<Box<[u32]>, Sprite>,
    frame: u64,
    pixels: Vec<u8>,
    pub painted: u32,
}

impl Sprites {
    pub fn begin(&mut self) {
        self.frame += 1;
        self.painted = 0;
    }

    /// A page's texture, and whether it is set to filter.
    pub fn texture(&mut self, page: usize) -> Option<(u32, &mut bool)> {
        self.pages[page].as_mut().map(|p| (p.id, &mut p.smooth))
    }

    /// The picture of `run`, whose instances are in a `size` box at the origin with no clip.
    pub fn get(
        &mut self,
        gl: &Gl,
        frame: &PresentFrame<'_>,
        run: &[Instance],
        size: [u32; 2],
    ) -> Result<Sprite, String> {
        let mut key: Vec<u32> = bytemuck::cast_slice(run).to_vec();
        key.extend(size);
        // Text and pictures are only a place in a page, which may since hold something else.
        for i in run {
            match i.kind() {
                Some(rune_paint::Kind::Glyph) => key.push(frame.atlas.resets() as u32),
                Some(rune_paint::Kind::Image) => {
                    if let Some(p) = frame.images.pages.get(i.params[0] as usize) {
                        key.extend([p.page_id() as u32, p.content_gen() as u32]);
                    }
                }
                _ => {}
            }
        }
        if let Some(sprite) = self.known.get(key.as_slice()) {
            if let Some(page) = &mut self.pages[sprite.page] {
                page.used = self.frame;
            }
            return Ok(*sprite);
        }
        let bytes = size[0] as usize * size[1] as usize * 4;
        self.pixels.clear();
        self.pixels.resize(bytes, 0);
        let scene = Scene::new(run, frame.atlas, frame.images, (size[0], size[1]), [0.0; 4])
            .lcd(false)
            .fade_stops(frame.fade_stops)
            .degraded(true);
        rune_cpu_boot::paint(
            &scene,
            &mut Target::new(&mut self.pixels, size[0], size[1]),
            1,
        )
        .map_err(|why| format!("can't paint a shape ({})", why.name()))?;
        for px in self.pixels.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
        }
        self.painted += 1;
        let (page, at) = self.place(gl, size);
        let target = self.pages[page].as_ref().expect("just placed");
        gl.bind_texture(target.id);
        gl.tex_sub_image(c::RGBA, at[0], at[1], size[0], size[1], &self.pixels);
        let texel = target.size.map(|s| 1.0 / s as f32);
        let sprite = Sprite { page, at, texel };
        self.known.insert(key.into(), sprite);
        Ok(sprite)
    }

    fn place(&mut self, gl: &Gl, size: [u32; 2]) -> (usize, [u32; 2]) {
        if size[0] > SIDE / 2 || size[1] > SIDE / 2 {
            let area = |p: &Page| u64::from(p.size[0]) * u64::from(p.size[1]);
            let own: u64 = self
                .pages
                .iter()
                .flatten()
                .filter(|p| p.shelves.is_none())
                .map(area)
                .sum();
            if own + u64::from(size[0]) * u64::from(size[1]) > OWN {
                self.evict(gl, |p| p.shelves.is_none());
            }
            return (self.add(gl, size, None), [0; 2]);
        }
        if let Some(found) = self.shelf(size) {
            return found;
        }
        if self
            .pages
            .iter()
            .flatten()
            .filter(|p| p.shelves.is_some())
            .count()
            >= SHARED
        {
            self.evict(gl, |p| p.shelves.is_some());
        }
        self.add(gl, [SIDE; 2], Some(Vec::new()));
        self.shelf(size).expect("a new page has room")
    }

    fn shelf(&mut self, size: [u32; 2]) -> Option<(usize, [u32; 2])> {
        for (n, page) in self.pages.iter_mut().enumerate() {
            let Some(page) = page else { continue };
            let Some(shelves) = &mut page.shelves else {
                continue;
            };
            let fits = shelves.iter_mut().find(|s| {
                s[1] >= size[1] && s[1] <= size[1] + size[1] / 4 + 8 && s[2] + size[0] <= SIDE
            });
            let at = if let Some(s) = fits {
                let at = [s[2], s[0]];
                s[2] += size[0];
                at
            } else {
                let top = shelves.last().map_or(0, |s| s[0] + s[1]);
                if top + size[1] > SIDE {
                    continue;
                }
                shelves.push([top, size[1], size[0]]);
                [0, top]
            };
            page.used = self.frame;
            return Some((n, at));
        }
        None
    }

    fn add(&mut self, gl: &Gl, size: [u32; 2], shelves: Option<Vec<[u32; 3]>>) -> usize {
        let id = texture(gl);
        gl.tex_image(c::RGBA, size[0], size[1], None);
        let page = Some(Page {
            id,
            size,
            shelves,
            used: self.frame,
            smooth: false,
        });
        if let Some(n) = self.pages.iter().position(Option::is_none) {
            self.pages[n] = page;
            return n;
        }
        self.pages.push(page);
        self.pages.len() - 1
    }

    /// Drops the pages `which` picks that this frame hasn't drawn from.
    fn evict(&mut self, gl: &Gl, which: impl Fn(&Page) -> bool) {
        for slot in &mut self.pages {
            if slot
                .as_ref()
                .is_some_and(|p| p.used != self.frame && which(p))
            {
                gl.delete_texture(slot.take().expect("checked").id);
            }
        }
        self.known.retain(|_, s| self.pages[s.page].is_some());
    }

    pub fn delete(&mut self, gl: &Gl) {
        for page in self.pages.drain(..).flatten() {
            gl.delete_texture(page.id);
        }
        self.known.clear();
    }
}
