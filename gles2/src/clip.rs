//! What limits a shape: hard edges, soft edges and rounded corners, from the instance, its scroll
//! areas and the layers around it.

use rune_paint::{SpatialNode, unpack_clip_radii, unpack_fade};

/// Apple's continuous corner leaves the edge this many radii from the corner (`clip.wgsl`).
const CONTINUOUS: f32 = 1.528_664_8;

/// Rune's clip that clips nothing is ±1e6.
const FAR: f32 = 9e5;

pub type Rect = [f32; 4];

pub fn intersect(a: Rect, b: Rect) -> Rect {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

pub fn union(a: Rect, b: Rect) -> Rect {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

pub fn is_empty(r: Rect) -> bool {
    !(r[2] > r[0] && r[3] > r[1])
}

pub fn translate(r: Rect, by: [f32; 2]) -> Rect {
    [r[0] + by[0], r[1] + by[1], r[2] + by[0], r[3] + by[1]]
}

pub fn round_out(r: Rect) -> Rect {
    [r[0].floor(), r[1].floor(), r[2].ceil(), r[3].ceil()]
}

/// The pixels whose centres are inside `r`.
pub fn round_centres(r: Rect) -> Rect {
    r.map(|v| (v - 0.5).ceil())
}

/// One corner's radius as drawn: how far its curve reaches along the edges, and whether it is the
/// continuous kind. `half` is half the shorter side.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Corner {
    pub reach: f32,
    pub continuous: bool,
}

impl Corner {
    /// Rune gives continuous corners negative radii.
    pub fn new(radius: f32, half: f32) -> Self {
        let r = radius.abs().min(half).max(0.0);
        let continuous = radius < 0.0;
        Self {
            reach: if continuous { r * CONTINUOUS } else { r },
            continuous,
        }
    }

    /// Too small to tell from a square corner.
    pub fn is_square(&self) -> bool {
        self.reach < 0.05
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Clip {
    pub rect: Rect,
    /// Top-left, top-right, bottom-right, bottom-left.
    pub corners: [Corner; 4],
    pub rounded: bool,
    fade: [f32; 4],
    offset: [f32; 4],
    is_stops: [bool; 4],
    stops: [[f32; 2]; 4],
    faded: bool,
}

impl Clip {
    /// `offset` moves the rectangle to window coordinates.
    pub fn new(rect: Rect, words: [u32; 4], stops: [f32; 2], offset: [f32; 2]) -> Self {
        let square = Corner {
            reach: 0.0,
            continuous: false,
        };
        // Moving only the finite edges keeps "no clip" as it is.
        let rect = std::array::from_fn(|e| {
            if rect[e].abs() < FAR {
                rect[e] + offset[e % 2]
            } else {
                rect[e]
            }
        });
        let mut clip = Self {
            rect,
            corners: [square; 4],
            rounded: false,
            fade: [0.0; 4],
            offset: [0.0; 4],
            is_stops: [false; 4],
            stops: [[1.0; 2]; 4],
            faded: false,
        };
        if words == [0; 4] {
            return clip;
        }
        (clip.fade, clip.offset) = unpack_fade(words);
        clip.is_stops = std::array::from_fn(|e| words[2] >> (e * 8) & 0x80 != 0);
        clip.faded = clip.fade != [0.0; 4];
        let (lo, hi) = ((stops[0] + 0.5) as u32, (stops[1] + 0.5) as u32);
        let at = |w: u32, shift: u32| (w >> shift & 0xff) as f32 / 200.0;
        clip.stops = [
            [at(lo, 0), at(lo, 8)],
            [at(lo, 16), at(hi, 0)],
            [at(hi, 8), at(hi, 16)],
            [1.0; 2],
        ];
        if words[3] != 0 {
            let half = (rect[2] - rect[0]).min(rect[3] - rect[1]) * 0.5;
            clip.corners = unpack_clip_radii(words[3]).map(|r| Corner::new(r, half));
            clip.rounded = clip.corners.iter().any(|c| !c.is_square());
        }
        clip
    }

    /// Whether everything in `bounds` shows in full.
    fn spares(&self, bounds: Rect) -> bool {
        let r = self.rect;
        let within = |r: Rect| {
            bounds[0] >= r[0] && bounds[1] >= r[1] && bounds[2] <= r[2] && bounds[3] <= r[3]
        };
        if !within(r) {
            return false;
        }
        if self.faded {
            let f = self.fade.map(f32::abs);
            if !within([r[0] + f[0], r[1] + f[1], r[2] - f[2], r[3] - f[3]]) {
                return false;
            }
        }
        if self.rounded {
            // Clear of the corners if it is inside either bar of the cross between them.
            let most = self.corners.iter().fold(0.0f32, |m, c| m.max(c.reach));
            return within([r[0] + most, r[1], r[2] - most, r[3]])
                || within([r[0], r[1] + most, r[2], r[3] - most]);
        }
        true
    }

    /// How far inside edge `e` (left, top, right, bottom) the coordinate `at` is.
    fn depth(&self, e: usize, at: f32) -> f32 {
        if e < 2 {
            at - self.rect[e]
        } else {
            self.rect[e] - at
        }
    }

    /// Where along an axis (0 for x) the clip's alpha changes how it runs.
    pub fn breaks(&self, axis: usize, out: &mut Vec<f32>) {
        for e in [axis, axis + 2] {
            let (edge, into) = (self.rect[e], if e < 2 { 1.0 } else { -1.0 });
            if edge.abs() >= FAR {
                continue;
            }
            out.extend([edge.floor(), edge.ceil()]);
            if self.fade[e] != 0.0 {
                let width = self.fade[e].abs();
                let start = -self.offset[e] * width;
                if self.is_stops[e] {
                    out.extend(
                        self.stops
                            .iter()
                            .map(|s| edge + into * (start + s[0] * width)),
                    );
                } else if self.fade[e] < 0.0 {
                    out.push(edge + into * (start + width));
                } else {
                    out.extend((1..=8).map(|k| edge + into * (start + width * k as f32 / 8.0)));
                }
            }
        }
        if self.rounded {
            for corner in 0..4 {
                out.push(self.corner_line(corner, axis));
            }
        }
    }

    /// The line that ends corner `corner`'s square along `axis`.
    fn corner_line(&self, corner: usize, axis: usize) -> f32 {
        let far = if axis == 0 {
            corner == 1 || corner == 2
        } else {
            corner >= 2
        };
        let reach = self.corners[corner]
            .reach
            .min((self.rect[axis + 2] - self.rect[axis]) * 0.5);
        if far {
            self.rect[axis + 2] - reach
        } else {
            self.rect[axis] + reach
        }
    }

    /// The alpha of the hard edges for a run of pixels centred on `mid`.
    pub fn hard(&self, axis: usize, mid: f32) -> f32 {
        let one = |e: usize| {
            if self.fade[e] != 0.0 && self.offset[e] <= 0.0 {
                1.0
            } else {
                (self.depth(e, mid) + 0.5).clamp(0.0, 1.0)
            }
        };
        one(axis) * one(axis + 2)
    }

    /// The alpha of the soft edges at `at`.
    pub fn soft(&self, axis: usize, at: f32) -> f32 {
        if !self.faded {
            return 1.0;
        }
        let one = |e: usize| {
            let fade = self.fade[e];
            if fade == 0.0 || self.offset[e] >= 1.0 {
                return 1.0;
            }
            let x = (self.depth(e, at) / fade.abs() + self.offset[e]).clamp(0.0, 1.0);
            if self.is_stops[e] {
                let mut from = [0.0; 2];
                for to in self.stops {
                    if x <= to[0] {
                        let span = to[0] - from[0];
                        return if span > 1e-6 {
                            from[1] + (to[1] - from[1]) * (x - from[0]) / span
                        } else {
                            to[1]
                        };
                    }
                    from = to;
                }
                1.0
            } else if fade < 0.0 {
                x
            } else {
                x * x * (3.0 - 2.0 * x)
            }
        };
        one(axis) * one(axis + 2)
    }

    /// The rounded corner whose square has the point in it.
    pub fn corner_at(&self, x: f32, y: f32) -> Option<usize> {
        if !self.rounded {
            return None;
        }
        (0..4).find(|&c| {
            let (lx, ly) = (self.corner_line(c, 0), self.corner_line(c, 1));
            !self.corners[c].is_square()
                && if c == 1 || c == 2 { x > lx } else { x < lx }
                && if c >= 2 { y > ly } else { y < ly }
        })
    }
}

/// The clips on one shape, from the ones that matter to it.
#[derive(Default)]
pub struct Clips {
    pub list: Vec<Clip>,
    pub opacity: f32,
}

impl Clips {
    /// Collects what clips something with `bounds` in window pixels, and shrinks `bounds` to it.
    /// `outer` is from the layers around it. False if nothing of it shows.
    pub fn collect(
        &mut self,
        own: Clip,
        nodes: &[SpatialNode],
        node: u16,
        stops: [f32; 2],
        outer: &[Clip],
        bounds: &mut Rect,
    ) -> bool {
        self.list.clear();
        self.opacity = 1.0;
        let mut keep = |clip: Clip| {
            if is_empty(clip.rect) {
                return false;
            }
            let shown = intersect(*bounds, round_out(clip.rect));
            if is_empty(shown) {
                return false;
            }
            if !clip.spares(*bounds) {
                self.list.push(clip);
                *bounds = shown;
            }
            true
        };
        if !keep(own) || !outer.iter().all(|c| keep(*c)) {
            return false;
        }
        let mut at = usize::from(node);
        if let Some(first) = nodes.get(at).filter(|_| node != 0) {
            let opacity = first.opacity;
            // NaN hides, as it does in the shader.
            if opacity.is_nan() || opacity <= 0.0 {
                return false;
            }
            for _ in 0..4 {
                let Some(n) = nodes.get(at) else { break };
                if !keep(Clip::new(n.clip, n.fade, stops, [0.0; 2])) {
                    return false;
                }
                at = (n.meta >> 8 & 0xff) as usize;
                if at == 0 {
                    break;
                }
            }
            self.opacity = opacity;
        }
        true
    }
}
