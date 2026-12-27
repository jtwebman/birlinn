//! Cuts shapes into quads and sorts the quads into as few draw calls as their overlaps allow.

use bytemuck::{Pod, Zeroable};

use crate::clip::{Clips, Corner, Rect, intersect, is_empty, round_out, union};
use crate::shaders::{Paint, Shape};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Texture {
    None,
    Glyphs(usize),
    Images(usize),
    Sprites(usize),
    Layer(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key {
    pub paint: Paint,
    pub shape: Shape,
    pub texture: Texture,
    /// Filtered rather than nearest sampling.
    pub smooth: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [u16; 4],
    pub gamma: f32,
}

/// What a corner's shader needs on top.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Cut {
    pub corner: [f32; 4],
    pub clip: [f32; 3],
}

const _: () = assert!(size_of::<Vertex>() == 28 && size_of::<Cut>() == 28);

/// Where along one axis of a texture a pixel samples, in texels.
#[derive(Clone, Copy, Debug)]
pub struct Along {
    /// The window coordinate that samples `start`.
    pub from: f32,
    pub start: f32,
    pub scale: f32,
    pub lo: f32,
    pub hi: f32,
    /// A nine-slice's stretched middle: from `cut` (texels past `start`) on, this many window
    /// pixels sample the same texel.
    pub cut: f32,
    pub stretch: f32,
}

impl Along {
    /// One texel a pixel.
    pub fn whole(from: f32, start: f32) -> Self {
        Self {
            from,
            start,
            scale: 1.0,
            lo: f32::MIN,
            hi: f32::MAX,
            cut: 0.0,
            stretch: 0.0,
        }
    }

    fn at(&self, p: f32) -> f32 {
        let mut t = (p - self.from) * self.scale;
        if self.stretch > 0.0 && t > self.cut {
            t = (t - self.stretch).max(self.cut);
        }
        (self.start + t).clamp(self.lo, self.hi)
    }

    fn breaks(&self, out: &mut Vec<f32>) {
        for edge in [self.lo, self.hi] {
            if edge.abs() < 1e6 {
                out.push(self.from + (edge - self.start) / self.scale);
            }
        }
        if self.stretch > 0.0 {
            out.extend([self.from + self.cut, self.from + self.cut + self.stretch]);
        }
    }

    fn is_straight(&self) -> bool {
        self.lo == f32::MIN && self.hi == f32::MAX && self.stretch == 0.0
    }
}

/// What a shape is filled with.
#[derive(Clone, Copy, Debug)]
pub struct Fill {
    pub paint: Paint,
    pub texture: Texture,
    pub smooth: bool,
    /// One over the texture's size.
    pub texel: [f32; 2],
    pub u: Along,
    pub v: Along,
    /// Premultiplied, at the top and bottom of `span`.
    pub colors: [[f32; 4]; 2],
    pub span: [f32; 2],
    pub gamma: f32,
}

impl Fill {
    pub fn flat(color: [f32; 4]) -> Self {
        Self::vertical([color; 2], [0.0, 1.0])
    }

    pub fn vertical(colors: [[f32; 4]; 2], span: [f32; 2]) -> Self {
        let none = Along::whole(0.0, 0.0);
        Self {
            paint: Paint::Flat,
            texture: Texture::None,
            smooth: false,
            texel: [0.0; 2],
            u: none,
            v: none,
            colors,
            span,
            gamma: 1.0,
        }
    }

    fn color(&self, y: f32) -> [f32; 4] {
        let [top, bottom] = self.colors;
        if top == bottom {
            return top;
        }
        let t = ((y - self.span[0]) / (self.span[1] - self.span[0]).max(1.0)).clamp(0.0, 1.0);
        std::array::from_fn(|c| top[c] + (bottom[c] - top[c]) * t)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Outline {
    /// Window pixels, which needn't be whole.
    pub rect: Rect,
    pub corners: [Corner; 4],
    /// Only a ring this wide along the edge.
    pub ring: f32,
}

impl Outline {
    pub fn square(rect: Rect) -> Self {
        Self {
            rect,
            corners: [Corner {
                reach: 0.0,
                continuous: false,
            }; 4],
            ring: 0.0,
        }
    }

    /// `radii` are Rune's: negative for continuous corners.
    pub fn rounded(rect: Rect, radii: [f32; 4]) -> Self {
        let half = ((rect[2] - rect[0]).min(rect[3] - rect[1]) * 0.5).max(0.0);
        Self {
            rect,
            corners: radii.map(|r| Corner::new(r, half)),
            ring: 0.0,
        }
    }

    /// The side of the square that corner `c` takes.
    fn tile(&self, c: usize) -> f32 {
        if self.corners[c].is_square() {
            0.0
        } else {
            self.corners[c].reach.max(self.ring)
        }
    }

    fn line(&self, c: usize, axis: usize) -> f32 {
        let far = if axis == 0 { c == 1 || c == 2 } else { c >= 2 };
        // A continuous curve can reach past the middle, where the next corner's takes over.
        let tile = self
            .tile(c)
            .min((self.rect[axis + 2] - self.rect[axis]) * 0.5);
        if far {
            self.rect[axis + 2] - tile
        } else {
            self.rect[axis] + tile
        }
    }

    fn corner_at(&self, x: f32, y: f32) -> Option<usize> {
        (0..4).find(|&c| {
            self.tile(c) > 0.0
                && if c == 1 || c == 2 {
                    x > self.line(c, 0)
                } else {
                    x < self.line(c, 0)
                }
                && if c >= 2 {
                    y > self.line(c, 1)
                } else {
                    y < self.line(c, 1)
                }
        })
    }
}

/// A pixel's place from the middle of corner `c`'s curve, in units of its reach.
fn from_curve(rect: Rect, c: usize, corner: Corner, x: f32, y: f32) -> [f32; 3] {
    let r = corner.reach;
    let qx = if c == 1 || c == 2 {
        x - rect[2]
    } else {
        rect[0] - x
    };
    let qy = if c >= 2 { y - rect[3] } else { rect[1] - y };
    [
        qx / r + 1.0,
        qy / r + 1.0,
        if corner.continuous { -r } else { r },
    ]
}

/// Well inside a curve, for a quad that has only one of the two corners.
const INSIDE: [f32; 3] = [-1.0, -1.0, 1.0];

/// How much of the pixel run centred on `mid` lies between `a` and `b`.
fn cover(a: f32, b: f32, mid: f32) -> f32 {
    ((mid - a).min(b - mid) + 0.5).clamp(0.0, 1.0)
}

#[derive(Default, Clone)]
pub struct Batch {
    pub key: Option<Key>,
    pub vertices: Vec<Vertex>,
    pub cuts: Vec<Cut>,
    /// What it covers, to tell whether something drawn later may join it.
    area: Vec<Rect>,
    all: Rect,
}

/// Past this many, a batch's area is only known as one rectangle.
const AREAS: usize = 48;
const LOOK_BACK: usize = 12;

impl Batch {
    fn touches(&self, r: Rect) -> bool {
        let hit = |a: &Rect| !is_empty(intersect(*a, r));
        hit(&self.all) && (self.area.len() >= AREAS || self.area.iter().any(hit))
    }

    fn cover(&mut self, r: Rect) {
        self.all = if self.area.is_empty() {
            r
        } else {
            union(self.all, r)
        };
        let size = |r: Rect| (r[2] - r[0]) * (r[3] - r[1]);
        // Letters of a line grow one rectangle.
        if let Some(last) = self.area.last_mut() {
            let both = union(*last, r);
            if size(both) <= (size(*last) + size(r)) * 1.3
                || self.key.is_some_and(|k| {
                    k.paint == Paint::Glyph
                        && last[1] < r[3]
                        && r[1] < last[3]
                        && r[0] - last[2] < 24.0
                        && r[0] >= last[0]
                })
            {
                *last = both;
                return;
            }
        }
        if self.area.len() < AREAS {
            self.area.push(r);
        }
    }
}

/// Everything drawn into one target, in order.
#[derive(Default)]
pub struct Mesh {
    pub batches: Vec<Batch>,
    spare: Vec<Batch>,
    xs: Vec<f32>,
    ys: Vec<f32>,
}

struct Cell {
    to: f32,
    mid: f32,
    /// The middle of the whole pixels it lies in.
    pixels: f32,
    cover: f32,
    soft: [f32; 2],
}

impl Mesh {
    pub fn clear(&mut self) {
        for mut b in self.batches.drain(..) {
            b.vertices.clear();
            b.cuts.clear();
            b.area.clear();
            self.spare.push(b);
        }
    }

    fn batch(&mut self, key: Key, area: Rect) -> usize {
        // The earliest it can go without ending up under something: that leaves the later ones
        // to what has to be over it.
        let len = self.batches.len();
        let mut best = None;
        for at in (len.saturating_sub(LOOK_BACK)..len).rev() {
            if self.batches[at].key == Some(key) {
                best = Some(at);
            }
            if self.batches[at].touches(area) {
                break;
            }
        }
        if let Some(at) = best {
            return at;
        }
        let mut b = self.spare.pop().unwrap_or_default();
        b.key = Some(key);
        self.batches.push(b);
        len
    }

    /// Four corners in the order top left, top right, bottom left, bottom right.
    pub fn quad(&mut self, key: Key, area: Rect, vertices: [Vertex; 4]) {
        let at = self.batch(key, area);
        self.batches[at].vertices.extend(vertices);
        self.batches[at].cover(area);
    }

    /// Fills `outline`, as far as it shows inside `bounds` (whole pixels) and `clips`.
    pub fn shape(
        &mut self,
        outline: &Outline,
        fill: &Fill,
        clips: &Clips,
        bounds: Rect,
        opacity: f32,
    ) {
        let area = intersect(round_out(outline.rect), bounds);
        if is_empty(area) {
            return;
        }
        let plain = Key {
            paint: fill.paint,
            shape: Shape::Plain,
            texture: fill.texture,
            smooth: fill.smooth,
        };
        let square = outline.corners.iter().all(Corner::is_square);
        let whole = outline.rect.iter().all(|v| v.fract() == 0.0);
        let straight = fill.u.is_straight() && fill.v.is_straight();
        if square && whole && straight && clips.list.is_empty() && outline.ring == 0.0 {
            let v = corners(area, fill, [opacity; 4]);
            return self.quad(plain, area, v);
        }

        let (mut xs, mut ys) = (std::mem::take(&mut self.xs), std::mem::take(&mut self.ys));
        for (axis, out) in [&mut xs, &mut ys].into_iter().enumerate() {
            out.clear();
            out.extend([area[axis], area[axis + 2]]);
            let (a, b, ring) = (outline.rect[axis], outline.rect[axis + 2], outline.ring);
            out.extend([a.floor(), a.ceil(), b.floor(), b.ceil()]);
            if ring > 0.0 {
                out.extend([
                    (a + ring).floor(),
                    (a + ring).ceil(),
                    (b - ring).floor(),
                    (b - ring).ceil(),
                ]);
            }
            if !square {
                out.extend((0..4).map(|c| outline.line(c, axis)));
            }
            if axis == 0 {
                fill.u.breaks(out)
            } else {
                fill.v.breaks(out)
            }
            for clip in &clips.list {
                clip.breaks(axis, out);
            }
            out.retain(|v| *v >= area[axis] && *v <= area[axis + 2]);
            out.sort_unstable_by(f32::total_cmp);
            out.dedup_by(|a, b| *a - *b < 1e-3);
        }

        let mut slots: [(Shape, usize); 3] = [(Shape::Plain, usize::MAX); 3];
        let cell = |line: &[f32], axis: usize| {
            let (from, to) = (line[0], line[1]);
            // A texture's breaks lie between pixels, but a pixel is covered as a whole.
            let pixels = (from.floor() + to.ceil()) * 0.5;
            Cell {
                to,
                mid: (from + to) * 0.5,
                pixels,
                cover: cover(outline.rect[axis], outline.rect[axis + 2], pixels),
                soft: [from, to].map(|at| clips.list.iter().map(|c| c.soft(axis, at)).product()),
            }
        };
        for row in ys.windows(2) {
            let y = cell(row, 1);
            if y.cover <= 0.0 || y.soft == [0.0; 2] {
                continue;
            }
            // The run of cells so far that can be one quad.
            let mut run: Option<(Rect, f32)> = None;
            for column in xs.windows(2) {
                let x = cell(column, 0);
                let corner = outline.corner_at(x.mid, y.mid);
                let mut alpha = opacity;
                if corner.is_none() {
                    let mut covered = x.cover.min(y.cover);
                    if outline.ring > 0.0 {
                        let (r, w) = (outline.rect, outline.ring);
                        covered -= cover(r[0] + w, r[2] - w, x.pixels).min(cover(
                            r[1] + w,
                            r[3] - w,
                            y.pixels,
                        ));
                    }
                    alpha *= covered;
                }
                let mut cut = None;
                for clip in &clips.list {
                    match clip.corner_at(x.mid, y.mid) {
                        Some(c) if cut.is_none() => cut = Some((clip.rect, c, clip.corners[c])),
                        _ => alpha *= clip.hard(0, x.pixels) * clip.hard(1, y.pixels),
                    }
                }
                let quad = [column[0], row[0], x.to, y.to];
                let even = x.soft == [1.0; 2] && y.soft == [1.0; 2];
                let simple = corner.is_none() && cut.is_none() && even;
                if let Some((r, a)) = run {
                    if simple && a == alpha && straight && r[2] == quad[0] {
                        run = Some(([r[0], r[1], quad[2], r[3]], a));
                        continue;
                    }
                    self.push(plain, &mut slots, area, corners(r, fill, [a; 4]), None);
                    run = None;
                }
                if alpha <= 0.0 {
                    continue;
                }
                if simple {
                    run = Some((quad, alpha));
                    continue;
                }
                let soft = [0, 1, 2, 3].map(|v| alpha * x.soft[v & 1] * y.soft[v >> 1]);
                if soft == [0.0; 4] {
                    continue;
                }
                let vertices = corners(quad, fill, soft);
                if corner.is_none() && cut.is_none() {
                    self.push(plain, &mut slots, area, vertices, None);
                    continue;
                }
                let continuous = corner.is_some_and(|c| outline.corners[c].continuous)
                    || cut.is_some_and(|(_, _, c)| c.continuous);
                let key = Key {
                    shape: if continuous {
                        Shape::Continuous
                    } else {
                        Shape::Rounded
                    },
                    ..plain
                };
                let cuts = vertices.map(|v| {
                    let [px, py] = v.pos;
                    let own = corner.map_or(INSIDE, |c| {
                        from_curve(outline.rect, c, outline.corners[c], px, py)
                    });
                    // Without a ring, the inner curve is out of reach.
                    let ring = if outline.ring > 0.0 && corner.is_some() {
                        outline.ring
                    } else {
                        1e4
                    };
                    Cut {
                        corner: [own[0], own[1], own[2], ring],
                        clip: cut.map_or(INSIDE, |(r, c, corner)| from_curve(r, c, corner, px, py)),
                    }
                });
                self.push(key, &mut slots, area, vertices, Some(cuts));
            }
            if let Some((r, a)) = run {
                self.push(plain, &mut slots, area, corners(r, fill, [a; 4]), None);
            }
        }
        (self.xs, self.ys) = (xs, ys);
    }

    fn push(
        &mut self,
        key: Key,
        slots: &mut [(Shape, usize); 3],
        area: Rect,
        vertices: [Vertex; 4],
        cuts: Option<[Cut; 4]>,
    ) {
        if vertices.iter().all(|v| v.color == [0; 4]) {
            return;
        }
        // One shape's quads don't overlap, so where the first of a kind went the rest can go.
        let slot = &mut slots[key.shape as usize];
        if slot.1 == usize::MAX {
            let at = self.batch(key, area);
            self.batches[at].cover(area);
            slots[key.shape as usize] = (key.shape, at);
        }
        let batch = &mut self.batches[slots[key.shape as usize].1];
        batch.vertices.extend(vertices);
        if let Some(cuts) = cuts {
            batch.cuts.extend(cuts);
        }
    }
}

pub fn color16(color: [f32; 4], alpha: f32) -> [u16; 4] {
    color.map(|c| ((c * alpha).clamp(0.0, 1.0) * 65535.0 + 0.5) as u16)
}

fn corners(r: Rect, fill: &Fill, alpha: [f32; 4]) -> [Vertex; 4] {
    let (u, v) = if fill.texture == Texture::None {
        ([0.0; 2], [0.0; 2])
    } else {
        (
            [r[0], r[2]].map(|x| fill.u.at(x) * fill.texel[0]),
            [r[1], r[3]].map(|y| fill.v.at(y) * fill.texel[1]),
        )
    };
    let colors = [fill.color(r[1]), fill.color(r[3])];
    [0, 1, 2, 3].map(|n: usize| Vertex {
        pos: [r[(n & 1) * 2], r[1 + (n >> 1) * 2]],
        uv: [u[n & 1], v[n >> 1]],
        color: color16(colors[n >> 1], alpha[n]),
        gamma: fill.gamma,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_enlarged_picture_is_solid_up_to_its_edges() {
        let rect = [102.0, 180.0, 504.0, 400.0];
        let along = |axis: usize, texels: f32| Along {
            from: rect[axis],
            start: 0.0,
            scale: texels / (rect[axis + 2] - rect[axis]),
            lo: 0.5,
            hi: texels - 0.5,
            cut: 0.0,
            stretch: 0.0,
        };
        let fill = Fill {
            paint: Paint::Texture,
            texture: Texture::Images(0),
            u: along(0, 396.0),
            v: along(1, 216.0),
            ..Fill::flat([1.0; 4])
        };
        let clips = Clips {
            opacity: 1.0,
            ..Clips::default()
        };
        for outline in [Outline::square(rect), Outline::rounded(rect, [22.0; 4])] {
            let mut mesh = Mesh::default();
            mesh.shape(&outline, &fill, &clips, [0.0, 0.0, 960.0, 540.0], 1.0);
            let vertices = mesh.batches.iter().flat_map(|batch| &batch.vertices);
            let solid = color16([1.0; 4], 1.0);
            assert!(vertices.clone().count() > 0);
            assert!(vertices.clone().all(|vertex| vertex.color == solid));
        }
    }
}
