//! Turns a frame's instances into draw calls.

use std::time::{Duration, Instant};

use rune_cpu_boot::PresentFrame;
use rune_paint::shader_consts as sc;
use rune_paint::{Instance, Kind, NO_CLIP};

use crate::clip::{
    Clip, Clips, Rect, intersect, is_empty, round_centres, round_out, translate, union,
};
use crate::gl::{Gl, c};
use crate::mesh::{Along, Batch, Cut, Fill, Key, Mesh, Outline, Texture, Vertex, color16};
use crate::shaders::{ATTRIBUTES, Paint, Programs, Shape};
use crate::sprites::Sprites;
use crate::textures::{Pages, texture};

pub type Frame<'a> = PresentFrame<'a>;

/// Why a frame has to be painted by the CPU instead.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unsupported(pub &'static str);

enum Stop {
    Unsupported(Unsupported),
    Failed(String),
}

impl From<String> for Stop {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}

fn unsupported<T>(why: &'static str) -> Result<T, Stop> {
    Err(Stop::Unsupported(Unsupported(why)))
}

/// One draw target: the screen, or a layer that is drawn on its own first.
#[derive(Default)]
struct Pass {
    mesh: Mesh,
    /// The window area a layer's texture holds, and which texture. None for the screen.
    layer: Option<(Rect, usize)>,
}

struct LayerTexture {
    id: u32,
    framebuffer: u32,
    size: [u32; 2],
    smooth: bool,
    taken: bool,
    idle: u32,
}

/// Longest list of quads that 16-bit indices reach.
const QUADS: usize = 16_384;

pub struct Renderer {
    programs: Programs,
    pages: Pages,
    sprites: Sprites,
    layers: Vec<LayerTexture>,
    vertices: u32,
    indices: u32,
    max_texture: f32,
    spare: Vec<Mesh>,
    clips: Clips,
    last: Vec<u8>,
    now: Vec<u8>,
    /// Draw calls in the last frame, for tests and logs.
    pub calls: usize,
    /// Shapes the CPU had to paint for the last frame.
    pub painted: u32,
    /// Bytes of pages sent for the last frame.
    pub sent: usize,
    /// How long the last frame's textures, shapes and draw calls took on the CPU.
    pub times: [Duration; 3],
}

/// What is around the instances being recorded.
#[derive(Clone)]
struct Around {
    clips: Vec<Clip>,
    opacity: f32,
    /// Whole window pixels.
    bounds: Rect,
}

impl Renderer {
    pub fn new(gl: &Gl) -> Self {
        let (vertices, indices) = (gl.gen_buffer(), gl.gen_buffer());
        let list: Vec<u16> = (0..QUADS)
            .flat_map(|q| [0, 1, 2, 2, 1, 3].map(|v| (q * 4 + v) as u16))
            .collect();
        gl.bind_index_buffer(indices);
        gl.index_data(&list, c::STATIC_DRAW);
        Self {
            programs: Programs::default(),
            pages: Pages::default(),
            sprites: Sprites::default(),
            layers: Vec::new(),
            vertices,
            indices,
            max_texture: gl.get_integer(c::MAX_TEXTURE_SIZE).max(2048) as f32,
            spare: Vec::new(),
            clips: Clips::default(),
            last: Vec::new(),
            now: Vec::new(),
            calls: 0,
            painted: 0,
            sent: 0,
            times: [Duration::ZERO; 3],
        }
    }

    /// Makes the next frame draw even if it is the same as the last.
    pub fn forget(&mut self) {
        self.last.clear();
    }

    pub fn delete(&mut self, gl: &Gl) {
        self.pages.delete(gl);
        self.sprites.delete(gl);
        for layer in self.layers.drain(..) {
            gl.delete_framebuffer(layer.framebuffer);
            gl.delete_texture(layer.id);
        }
        self.forget();
    }

    /// Draws `frame` into the bound window or pbuffer. `Ok(Ok(false))` if it would be the same
    /// picture as the last one, and nothing was drawn.
    pub fn draw(
        &mut self,
        gl: &Gl,
        frame: &Frame<'_>,
    ) -> Result<Result<bool, Unsupported>, String> {
        let start = Instant::now();
        gl.active_texture(0);
        self.sent = self.pages.sync(gl, frame.atlas, frame.images);
        self.times[0] = start.elapsed();
        self.sprites.begin();
        for layer in &mut self.layers {
            layer.taken = false;
        }
        let around = Around {
            clips: Vec::new(),
            opacity: 1.0,
            bounds: [0.0, 0.0, frame.size.0 as f32, frame.size.1 as f32],
        };
        let mut passes = Vec::new();
        let mut screen = self.spare.pop().unwrap_or_default();
        screen.clear();
        let recorded = self.record(
            gl,
            frame,
            frame.instances,
            &around,
            &mut screen,
            &mut passes,
        );
        passes.push(Pass {
            mesh: screen,
            layer: None,
        });
        self.painted = self.sprites.painted;
        self.times[1] = start.elapsed() - self.times[0];
        let drawn = match recorded {
            Ok(()) => Ok(self.replay(gl, frame, &passes)?),
            Err(Stop::Unsupported(why)) => {
                self.forget();
                Err(why)
            }
            Err(Stop::Failed(why)) => return Err(why),
        };
        self.times[2] = start.elapsed() - self.times[0] - self.times[1];
        self.spare.extend(passes.into_iter().map(|p| p.mesh));
        self.spare.truncate(8);
        self.drop_idle_layers(gl);
        Ok(drawn)
    }

    fn record(
        &mut self,
        gl: &Gl,
        frame: &Frame<'_>,
        list: &[Instance],
        around: &Around,
        mesh: &mut Mesh,
        passes: &mut Vec<Pass>,
    ) -> Result<(), Stop> {
        let mut at = 0;
        while at < list.len() {
            let i = &list[at];
            let Some(kind) = i.kind() else {
                return unsupported("an unknown shape");
            };
            match kind {
                Kind::Layer => {
                    let end = layer_end(list, at);
                    self.layer(gl, frame, i, &list[at + 1..end], around, mesh, passes)?;
                    at = end + 1;
                    continue;
                }
                Kind::LayerEnd => {}
                Kind::BackdropBlur => return unsupported("a blurred backdrop"),
                Kind::Effect => {
                    if let Some(rect) = i.effect_fallback_rect() {
                        let rect = rect.with_spatial_id(i.spatial_id());
                        self.instance(gl, frame, &rect, Kind::Rect, around, mesh)?;
                    }
                }
                _ if needs_painter(i, kind) => {
                    let end = at + run_length(&list[at..]);
                    self.painted_run(gl, frame, &list[at..end], around, mesh)?;
                    at = end;
                    continue;
                }
                _ => self.instance(gl, frame, i, kind, around, mesh)?,
            }
            at += 1;
        }
        Ok(())
    }

    /// Works out the clips on something at `bounds` (window pixels). None if it doesn't show.
    fn show(
        &mut self,
        frame: &Frame<'_>,
        i: &Instance,
        around: &Around,
        bounds: Rect,
    ) -> Option<Rect> {
        let mut bounds = intersect(round_out(bounds), around.bounds);
        if is_empty(bounds) {
            return None;
        }
        let node = i.spatial_id();
        let own = Clip::new(i.clip, i.fade, frame.fade_stops, offset(frame, node));
        self.clips
            .collect(
                own,
                frame.spatial_nodes,
                node,
                frame.fade_stops,
                &around.clips,
                &mut bounds,
            )
            .then_some(bounds)
    }

    fn instance(
        &mut self,
        gl: &Gl,
        frame: &Frame<'_>,
        i: &Instance,
        kind: Kind,
        around: &Around,
        mesh: &mut Mesh,
    ) -> Result<(), Stop> {
        let off = offset(frame, i.spatial_id());
        let rect = translate(
            [
                i.rect[0],
                i.rect[1],
                i.rect[0] + i.rect[2],
                i.rect[1] + i.rect[3],
            ],
            off,
        );
        if !rect.iter().all(|v| v.is_finite()) {
            return Ok(());
        }
        let grow = if kind == Kind::Shadow {
            shadow_reach(i)
        } else {
            0.0
        };
        let mut bounds = [
            rect[0] - grow,
            rect[1] - grow,
            rect[2] + grow,
            rect[3] + grow,
        ];
        // One band of a big box or shadow.
        if matches!(kind, Kind::Rect | Kind::Shadow) && i.uv[2] < 0.0 {
            let band = [
                rect[0] + i.uv[0],
                rect[1] + i.uv[1],
                rect[0] - i.uv[2],
                rect[1] + i.uv[3],
            ];
            bounds = round_centres(intersect(bounds, band));
        }
        if kind == Kind::Glyph && i.params[0] != 0.0 {
            let (x, y) = ((rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5);
            let r = (i.rect[2].hypot(i.rect[3])) * 0.5;
            bounds = [x - r, y - r, x + r, y + r];
        }
        let Some(bounds) = self.show(frame, i, around, bounds) else {
            return Ok(());
        };
        let opacity = around.opacity * self.clips.opacity;
        match kind {
            Kind::Rect | Kind::Gradient => self.boxed(i, kind, rect, bounds, opacity, mesh),
            Kind::Shadow => return self.shadow(gl, frame, i, rect, bounds, opacity, mesh),
            Kind::Image => return self.image(gl, frame, i, rect, bounds, opacity, mesh),
            Kind::Glyph => return self.glyph(gl, frame, i, rect, bounds, around, mesh),
            _ => {}
        }
        Ok(())
    }

    fn boxed(
        &mut self,
        i: &Instance,
        kind: Kind,
        rect: Rect,
        bounds: Rect,
        opacity: f32,
        mesh: &mut Mesh,
    ) {
        let outline = Outline::rounded(rect, i.radii);
        let span = [rect[1], rect[3]];
        let gradient = kind == Kind::Gradient;
        let width = i.params[0];
        if width <= 0.0 {
            let to = if gradient { i.uv } else { i.fill };
            return mesh.shape(
                &outline,
                &Fill::vertical([i.fill, to], span),
                &self.clips,
                bounds,
                opacity,
            );
        }
        let edge = Fill::vertical([i.border, if gradient { i.uv } else { i.border }], span);
        // A see-through border shows the fill under it. Under a solid one the fill stops half way,
        // so that none of it shows past the curve.
        let solid = i.border[3].min(edge.colors[1][3]) / i.params[3].clamp(1e-6, 1.0) > 0.999;
        if i.fill[3] > 0.0 {
            let mut under = outline;
            if solid && i.radii != [0.0; 4] {
                let by = width * 0.5;
                under.rect = [rect[0] + by, rect[1] + by, rect[2] - by, rect[3] - by];
                for corner in &mut under.corners {
                    corner.reach = (corner.reach - by).max(0.0);
                }
            }
            mesh.shape(&under, &Fill::flat(i.fill), &self.clips, bounds, opacity);
        }
        let sides = i.uv;
        if !gradient && sides[2] >= 0.0 && sides != [0.0; 4] {
            // Square corners, or `needs_painter` would have taken it: up to four strips.
            let [top, right, bottom, left] = sides;
            let (a, b) = (rect[1] + top, rect[3] - bottom);
            for strip in [
                [rect[0], rect[1], rect[2], a],
                [rect[0], b, rect[2], rect[3]],
                [rect[0], a, rect[0] + left, b],
                [rect[2] - right, a, rect[2], b],
            ] {
                mesh.shape(&Outline::square(strip), &edge, &self.clips, bounds, opacity);
            }
            return;
        }
        mesh.shape(
            &Outline {
                ring: width,
                ..outline
            },
            &edge,
            &self.clips,
            bounds,
            opacity,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn image(
        &mut self,
        gl: &Gl,
        frame: &Frame<'_>,
        i: &Instance,
        rect: Rect,
        bounds: Rect,
        opacity: f32,
        mesh: &mut Mesh,
    ) -> Result<(), Stop> {
        let page = i.params[0] as usize;
        let Some(size) = frame.images.pages.get(page).map(|p| [p.width, p.height]) else {
            return Ok(());
        };
        if !(i.rect[2] > 0.0 && i.rect[3] > 0.0 && i.uv[2] > 0.0 && i.uv[3] > 0.0) {
            return Ok(());
        }
        let flags = (i.params[2].max(0.0) + 0.5) as u32;
        let has = |flag| flags & flag != 0;
        let scale = [i.uv[2] / i.rect[2], i.uv[3] / i.rect[3]];
        // Scrolled pictures land between pixels too, but on the way there nobody sees the
        // difference, and snapping them keeps them sharp.
        let whole = scale == [1.0; 2] && i.rect[0].fract() == 0.0 && i.rect[1].fract() == 0.0;
        let rect = if whole {
            let (x, y) = (rect[0].round(), rect[1].round());
            [x, y, x + i.rect[2], y + i.rect[3]]
        } else {
            rect
        };
        let (mut texture, mut texel) = (Texture::Images(page), size.map(|s| 1.0 / s as f32));
        let mut start = [i.uv[0].floor(), i.uv[1].floor()];
        let (mut paint, color) = if has(sc::IMAGE_FLAG_TINT) {
            (Paint::Mask, i.fill)
        } else if has(sc::IMAGE_FLAG_OPAQUE) {
            (Paint::Texture, [i.fill[3]; 4])
        } else if has(sc::IMAGE_FLAG_PREMULTIPLIED) {
            (Paint::Linear, [i.fill[3]; 4])
        } else {
            (Paint::Straight, [i.fill[3]; 4])
        };
        if !whole && matches!(paint, Paint::Linear | Paint::Straight) {
            // Filtering mixes in the colour of clear texels unless they are premultiplied, so it
            // takes a copy that is.
            let (w, h) = (i.uv[2].trunc().max(1.0), i.uv[3].trunc().max(1.0));
            let mut copy = Instance {
                rect: [0.0, 0.0, w, h],
                uv: [start[0], start[1], w, h],
                radii: [0.0; 4],
                fill: [1.0; 4],
                clip: NO_CLIP,
                fade: [0; 4],
                ..*i
            }
            .with_spatial_id(0);
            copy.params[3] = 0.0;
            let sprite = self.sprites.get(gl, frame, &[copy], [w as u32, h as u32])?;
            (texture, texel, paint) = (Texture::Sprites(sprite.page), sprite.texel, Paint::Texture);
            start = sprite.at.map(|v| v as f32);
        }
        let along = |axis: usize| {
            let start = start[axis];
            if whole {
                return Along::whole(rect[axis], start);
            }
            // Filtering stops half a texel inside, so that neighbours on the page don't show.
            Along {
                from: rect[axis],
                start,
                scale: scale[axis],
                lo: start + 0.5,
                hi: start + (i.uv[axis + 2].trunc() - 0.5).max(0.5),
                cut: 0.0,
                stretch: 0.0,
            }
        };
        let fill = Fill {
            paint,
            texture,
            smooth: !whole,
            texel,
            u: along(0),
            v: along(1),
            ..Fill::flat(color)
        };
        mesh.shape(
            &Outline::rounded(rect, i.radii),
            &fill,
            &self.clips,
            bounds,
            opacity,
        );
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn glyph(
        &mut self,
        gl: &Gl,
        frame: &Frame<'_>,
        i: &Instance,
        rect: Rect,
        bounds: Rect,
        around: &Around,
        mesh: &mut Mesh,
    ) -> Result<(), Stop> {
        let page = i.params[2] as usize;
        let Some(tall) = self
            .pages
            .glyphs
            .get(page)
            .map(|p| p.size[1])
            .filter(|h| *h > 0)
        else {
            return Ok(());
        };
        let texel = [1.0 / rune_paint::ATLAS_SIZE as f32, 1.0 / tall as f32];
        let opacity = around.opacity * self.clips.opacity;
        let turn = i.params[0];
        let scaled = i.uv[2] > 0.0;
        let gamma = i.params[3];
        let paint = if gamma == 1.0 {
            Paint::Mask
        } else {
            Paint::Glyph
        };
        if turn != 0.0 {
            if !self.clips.list.is_empty() {
                return self.painted_run(gl, frame, std::slice::from_ref(i), around, mesh);
            }
            let span = if scaled {
                [i.uv[2], i.uv[3]]
            } else {
                [i.rect[2], i.rect[3]]
            };
            let (sin, cos) = turn.sin_cos();
            let middle = [(rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5];
            let vertices = [0, 1, 2, 3].map(|n: usize| {
                let (fx, fy) = ((n & 1) as f32, (n >> 1) as f32);
                let (x, y) = ((fx - 0.5) * i.rect[2], (fy - 0.5) * i.rect[3]);
                Vertex {
                    pos: [middle[0] + cos * x - sin * y, middle[1] + sin * x + cos * y],
                    uv: [
                        (i.uv[0] + fx * span[0]) * texel[0],
                        (i.uv[1] + fy * span[1]) * texel[1],
                    ],
                    color: color16(i.fill, opacity),
                    gamma,
                }
            });
            let key = Key {
                paint,
                shape: Shape::Plain,
                texture: Texture::Glyphs(page),
                smooth: true,
            };
            mesh.quad(key, bounds, vertices);
            return Ok(());
        }
        let (rect, u, v) = if scaled {
            let along = |axis: usize| Along {
                scale: i.uv[axis + 2] / i.rect[axis + 2],
                ..Along::whole(rect[axis], i.uv[axis])
            };
            (round_centres(rect), along(0), along(1))
        } else {
            let r = round_centres(rect);
            (r, Along::whole(r[0], i.uv[0]), Along::whole(r[1], i.uv[1]))
        };
        let fill = Fill {
            paint,
            texture: Texture::Glyphs(page),
            smooth: scaled,
            texel,
            u,
            v,
            gamma,
            ..Fill::flat(i.fill)
        };
        mesh.shape(&Outline::square(rect), &fill, &self.clips, bounds, opacity);
        Ok(())
    }

    /// A shadow is painted once for a box just big enough to have all its curves, and stretched.
    #[allow(clippy::too_many_arguments)]
    fn shadow(
        &mut self,
        gl: &Gl,
        frame: &Frame<'_>,
        i: &Instance,
        rect: Rect,
        bounds: Rect,
        opacity: f32,
        mesh: &mut Mesh,
    ) -> Result<(), Stop> {
        let reach = shadow_reach(i);
        let most = i.radii.iter().fold(0.0f32, |m, r| m.max(r.abs()));
        // Continuous corners don't matter here: the shadow takes them as round.
        let inner = (reach + most).ceil() + 1.0;
        let mut small = Instance {
            clip: NO_CLIP,
            fade: [0; 4],
            uv: [0.0; 4],
            fill: [1.0; 4],
            ..*i
        }
        .with_spatial_id(0);
        let (mut from, mut stretch, mut size) = ([0.0; 2], [0.0; 2], [0; 2]);
        for axis in 0..2 {
            let start = (rect[axis] - reach).floor();
            stretch[axis] = (i.rect[axis + 2] - 2.0 * inner - 2.0).floor().max(0.0);
            from[axis] = start;
            small.rect[axis] = rect[axis] - start;
            small.rect[axis + 2] = i.rect[axis + 2] - stretch[axis];
            size[axis] = (small.rect[axis] + small.rect[axis + 2] + reach).ceil() as u32 + 1;
        }
        if size[0].max(size[1]) as f32 > self.max_texture {
            return unsupported("a shadow bigger than a texture");
        }
        let sprite = self.sprites.get(gl, frame, &[small], size)?;
        let along = |axis: usize| Along {
            cut: small.rect[axis].floor() + inner + 0.5,
            stretch: stretch[axis],
            ..Along::whole(from[axis], sprite.at[axis] as f32)
        };
        let fill = Fill {
            paint: Paint::Texture,
            texture: Texture::Sprites(sprite.page),
            texel: sprite.texel,
            u: along(0),
            v: along(1),
            ..Fill::flat(i.fill)
        };
        let whole = [0, 1, 2, 3].map(|e: usize| {
            from[e % 2]
                + if e < 2 {
                    0.0
                } else {
                    size[e % 2] as f32 + stretch[e % 2]
                }
        });
        mesh.shape(&Outline::square(whole), &fill, &self.clips, bounds, opacity);
        Ok(())
    }

    /// Draws neighbouring instances with the same clip as one picture.
    fn painted_run(
        &mut self,
        gl: &Gl,
        frame: &Frame<'_>,
        run: &[Instance],
        around: &Around,
        mesh: &mut Mesh,
    ) -> Result<(), Stop> {
        let local = run.iter().map(ink).reduce(union).unwrap_or_default();
        if !local.iter().all(|v| v.is_finite()) || is_empty(local) {
            return Ok(());
        }
        let local = round_out(local);
        // Scrolling moves the picture by whole pixels, so it needn't be painted again.
        let off = offset(frame, run[0].spatial_id()).map(f32::round);
        let Some(bounds) = self.show(frame, &run[0], around, translate(local, off)) else {
            return Ok(());
        };
        let size = [local[2] - local[0], local[3] - local[1]];
        if size[0].max(size[1]) > self.max_texture || size[0] * size[1] > 2560.0 * 1600.0 {
            return unsupported("a shape bigger than a texture");
        }
        let moved: Vec<Instance> = run
            .iter()
            .map(|i| {
                let mut i = Instance {
                    clip: NO_CLIP,
                    fade: [0; 4],
                    ..*i
                }
                .with_spatial_id(0);
                i.translate(-local[0], -local[1]);
                i.clip = NO_CLIP;
                i
            })
            .collect();
        let sprite = self
            .sprites
            .get(gl, frame, &moved, size.map(|s| s as u32))?;
        let at = translate(local, off);
        let fill = Fill {
            paint: Paint::Texture,
            texture: Texture::Sprites(sprite.page),
            texel: sprite.texel,
            u: Along::whole(at[0], sprite.at[0] as f32),
            v: Along::whole(at[1], sprite.at[1] as f32),
            ..Fill::flat([1.0; 4])
        };
        let opacity = around.opacity * self.clips.opacity;
        mesh.shape(&Outline::square(at), &fill, &self.clips, bounds, opacity);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn layer(
        &mut self,
        gl: &Gl,
        frame: &Frame<'_>,
        layer: &Instance,
        inside: &[Instance],
        around: &Around,
        mesh: &mut Mesh,
        passes: &mut Vec<Pass>,
    ) -> Result<(), Stop> {
        let cached = layer.params[3] == 1.0;
        if layer.params[2] != 0.0
            || !(layer.params[3] == 0.0 || cached || layer.layer_fade_stops().is_some())
            || layer.border[1] != 0.0
            || layer.is_affine_layer()
            || layer.is_perspective_layer()
            || layer.layer_blend() != rune_core::Blend::SourceOver
            || !layer.layer_blend_mode().is_normal()
            || (!cached && layer.radii[3] > 0.0)
        {
            return unsupported("a layer with an effect");
        }
        let opacity = layer.fill[3].clamp(0.0, 1.0);
        let ink = |i: &Instance| translate(ink(i), offset(frame, i.spatial_id()));
        let drawn = |i: &&Instance| !matches!(i.kind(), Some(Kind::Layer | Kind::LayerEnd));
        let Some(bounds) = inside.iter().filter(drawn).map(ink).reduce(union) else {
            return Ok(());
        };
        let Some(bounds) = self.show(frame, layer, around, bounds) else {
            return Ok(());
        };
        let opacity = opacity * self.clips.opacity;
        if opacity <= 0.0 {
            return Ok(());
        }
        // Without overlaps, fading each thing in the layer is the same as fading the layer.
        if opacity == 1.0 || apart(inside, ink) {
            let node = layer.spatial_id();
            let stops = layer.layer_fade_stops().unwrap_or(frame.fade_stops);
            let own = Clip::new(layer.clip, layer.fade, stops, offset(frame, node));
            let mut clips = around.clips.clone();
            clips.push(own);
            // The clips `show` found to matter hold the scroll areas' too.
            if node != 0 {
                clips = self.clips.list.clone();
            }
            // Two curves on one corner is as many as the shader takes.
            if !clips.iter().any(|c| c.rounded) || opacity == 1.0 {
                let around = Around {
                    clips,
                    opacity: around.opacity * opacity,
                    bounds,
                };
                return self.record(gl, frame, inside, &around, mesh, passes);
            }
        }
        let clips = std::mem::take(&mut self.clips);
        let within = Around {
            clips: Vec::new(),
            opacity: 1.0,
            bounds,
        };
        let mut own = self.spare.pop().unwrap_or_default();
        own.clear();
        self.record(gl, frame, inside, &within, &mut own, passes)?;
        let slot = self.layer_texture(
            gl,
            [bounds[2] - bounds[0], bounds[3] - bounds[1]].map(|s| s as u32),
        )?;
        passes.push(Pass {
            mesh: own,
            layer: Some((bounds, slot)),
        });
        let fill = Fill {
            paint: Paint::Texture,
            texture: Texture::Layer(slot),
            texel: self.layers[slot].size.map(|s| 1.0 / s as f32),
            u: Along::whole(bounds[0], 0.0),
            v: Along::whole(bounds[1], 0.0),
            ..Fill::flat([1.0; 4])
        };
        mesh.shape(
            &Outline::square(bounds),
            &fill,
            &clips,
            bounds,
            around.opacity * opacity,
        );
        self.clips = clips;
        Ok(())
    }

    fn layer_texture(&mut self, gl: &Gl, size: [u32; 2]) -> Result<usize, String> {
        let size = size.map(|s| s.next_multiple_of(64).min(self.max_texture as u32));
        if let Some(n) = self.layers.iter().position(|l| !l.taken && l.size == size) {
            (self.layers[n].taken, self.layers[n].idle) = (true, 0);
            return Ok(n);
        }
        let id = texture(gl);
        gl.tex_image(c::RGBA, size[0], size[1], None);
        let framebuffer = gl.gen_framebuffer();
        gl.bind_framebuffer(framebuffer);
        gl.framebuffer_texture(id);
        let complete = gl.framebuffer_complete();
        gl.bind_framebuffer(0);
        if !complete {
            return Err(format!("no framebuffer of {}x{}", size[0], size[1]));
        }
        self.layers.push(LayerTexture {
            id,
            framebuffer,
            size,
            smooth: false,
            taken: true,
            idle: 0,
        });
        Ok(self.layers.len() - 1)
    }

    fn drop_idle_layers(&mut self, gl: &Gl) {
        self.layers.retain_mut(|l| {
            l.idle += 1;
            let keep = l.idle < 60;
            if !keep {
                gl.delete_framebuffer(l.framebuffer);
                gl.delete_texture(l.id);
            }
            keep
        });
    }

    /// Sends the recorded quads. False if they are the same as last time.
    fn replay(&mut self, gl: &Gl, frame: &Frame<'_>, passes: &[Pass]) -> Result<bool, String> {
        let mut bytes = std::mem::take(&mut self.now);
        bytes.clear();
        let batches = || passes.iter().flat_map(|p| p.mesh.batches.iter());
        for b in batches() {
            bytes.extend_from_slice(bytemuck::cast_slice(&b.vertices));
            bytes.extend_from_slice(bytemuck::cast_slice(&b.cuts));
        }
        let ends = bytes.len();
        // The rest is only there to compare.
        for b in batches() {
            if let Some(k) = b.key {
                bytes.extend(format!("{k:?}{}", b.vertices.len()).as_bytes());
            }
        }
        bytes.extend_from_slice(bytemuck::cast_slice(&frame.clear));
        bytes.extend(frame.size.0.to_ne_bytes());
        bytes.extend(frame.size.1.to_ne_bytes());
        if self.sent == 0 && self.painted == 0 && bytes == self.last {
            self.now = bytes;
            return Ok(false);
        }

        gl.bind_array_buffer(self.vertices);
        gl.bind_index_buffer(self.indices);
        gl.array_data(&bytes[..ends], c::STREAM_DRAW);
        gl.enable(c::SCISSOR_TEST, false);
        gl.enable(c::BLEND, true);
        gl.blend_func(c::ONE, c::ONE_MINUS_SRC_ALPHA);
        self.calls = 0;
        let mut from = 0;
        for pass in passes {
            let (size, view) = match pass.layer {
                None => {
                    gl.bind_framebuffer(0);
                    gl.clear_color(frame.clear);
                    let (w, h) = (frame.size.0 as f32, frame.size.1 as f32);
                    ([frame.size.0, frame.size.1], [2.0 / w, -2.0 / h, -1.0, 1.0])
                }
                Some((area, slot)) => {
                    let layer = &self.layers[slot];
                    gl.bind_framebuffer(layer.framebuffer);
                    gl.clear_color([0.0; 4]);
                    // Upside down, which makes its first row the top one when it is a texture.
                    let [w, h] = layer.size.map(|s| 2.0 / s as f32);
                    (layer.size, [w, h, -1.0 - area[0] * w, -1.0 - area[1] * h])
                }
            };
            gl.viewport(0, 0, size[0] as i32, size[1] as i32);
            gl.clear();
            for b in &pass.mesh.batches {
                self.batch(gl, b, view, from)?;
                from += size_of_val(&b.vertices[..]) + size_of_val(&b.cuts[..]);
            }
        }
        self.now = std::mem::replace(&mut self.last, bytes);
        Ok(true)
    }

    fn batch(&mut self, gl: &Gl, b: &Batch, view: [f32; 4], from: usize) -> Result<(), String> {
        let Some(key) = b.key.filter(|_| !b.vertices.is_empty()) else {
            return Ok(());
        };
        let program = self.programs.get(gl, key.paint, key.shape)?;
        gl.use_program(program.id);
        gl.uniform4f(program.view, view);
        let found = match key.texture {
            Texture::None => None,
            Texture::Glyphs(n) => self.pages.glyphs.get_mut(n).map(|p| (p.id, &mut p.smooth)),
            Texture::Images(n) => self
                .pages
                .images
                .get_mut(n)
                .and_then(Option::as_mut)
                .map(|p| (p.id, &mut p.smooth)),
            Texture::Sprites(n) => self.sprites.texture(n),
            Texture::Layer(n) => self.layers.get_mut(n).map(|l| (l.id, &mut l.smooth)),
        };
        if key.texture != Texture::None {
            let Some((id, smooth)) = found else {
                return Ok(());
            };
            gl.bind_texture(id);
            if *smooth != key.smooth {
                *smooth = key.smooth;
                let filter = if key.smooth { c::LINEAR } else { c::NEAREST };
                gl.tex_param(c::TEXTURE_MIN_FILTER, filter);
                gl.tex_param(c::TEXTURE_MAG_FILTER, filter);
            }
        }
        let textured = key.paint != Paint::Flat;
        let rounded = key.shape != Shape::Plain;
        for (n, on) in [
            true,
            textured,
            true,
            key.paint == Paint::Glyph,
            rounded,
            rounded,
        ]
        .into_iter()
        .enumerate()
        {
            debug_assert!(n < ATTRIBUTES.len());
            gl.enable_attrib(n as u32, on);
        }
        let quads = b.vertices.len() / 4;
        let cuts = from + size_of_val(&b.vertices[..]);
        for first in (0..quads).step_by(QUADS) {
            let stride = size_of::<Vertex>();
            let at = from + first * 4 * stride;
            gl.attrib_pointer(0, 2, c::FLOAT, false, stride as i32, at);
            if textured {
                gl.attrib_pointer(1, 2, c::FLOAT, false, stride as i32, at + 8);
            }
            gl.attrib_pointer(2, 4, c::UNSIGNED_SHORT, true, stride as i32, at + 16);
            if key.paint == Paint::Glyph {
                gl.attrib_pointer(3, 1, c::FLOAT, false, stride as i32, at + 24);
            }
            if rounded {
                let stride = size_of::<Cut>();
                let at = cuts + first * 4 * stride;
                gl.attrib_pointer(4, 4, c::FLOAT, false, stride as i32, at);
                gl.attrib_pointer(5, 3, c::FLOAT, false, stride as i32, at + 16);
            }
            // SAFETY: `replay` put these vertices in the bound buffer, and the index buffer has QUADS quads.
            unsafe { gl.draw_quads_indexed(((quads - first).min(QUADS) * 6) as i32, 0) };
            self.calls += 1;
        }
        Ok(())
    }

    /// Fills the target with a picture the CPU painted, in its BGRA order.
    pub fn picture(&mut self, gl: &Gl, texture: u32, size: (u32, u32)) -> Result<(), String> {
        self.forget();
        let program = self.programs.get(gl, Paint::Swapped, Shape::Plain)?;
        gl.bind_framebuffer(0);
        gl.viewport(0, 0, size.0 as i32, size.1 as i32);
        gl.enable(c::SCISSOR_TEST, false);
        gl.enable(c::BLEND, false);
        gl.use_program(program.id);
        gl.uniform4f(program.view, [2.0, -2.0, -1.0, 1.0]);
        gl.active_texture(0);
        gl.bind_texture(texture);
        let vertices = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]].map(|at| Vertex {
            pos: at,
            uv: at,
            color: [u16::MAX; 4],
            gamma: 1.0,
        });
        gl.bind_array_buffer(self.vertices);
        gl.bind_index_buffer(self.indices);
        gl.array_data(bytemuck::cast_slice(&vertices), c::STREAM_DRAW);
        for n in 0..6 {
            gl.enable_attrib(n, n < 3);
        }
        gl.attrib_pointer(0, 2, c::FLOAT, false, 28, 0);
        gl.attrib_pointer(1, 2, c::FLOAT, false, 28, 8);
        gl.attrib_pointer(2, 4, c::UNSIGNED_SHORT, true, 28, 16);
        // SAFETY: the four vertices are in the buffer bound above.
        unsafe { gl.draw_quads_indexed(6, 0) };
        Ok(())
    }
}

fn offset(frame: &Frame<'_>, node: u16) -> [f32; 2] {
    if node == 0 {
        return [0.0; 2];
    }
    frame
        .spatial_nodes
        .get(usize::from(node))
        .map_or([0.0; 2], |n| n.offset)
}

fn shadow_reach(i: &Instance) -> f32 {
    (i.params[2].max(sc::SHADOW_MIN_SIGMA) * 3.0 + 1.0).ceil()
}

/// What an instance may colour, before its scroll offset and clip.
fn ink(i: &Instance) -> Rect {
    let r = i.rect;
    let grow = match i.kind() {
        Some(Kind::Shadow) => shadow_reach(i),
        Some(Kind::Glyph) if i.params[0] != 0.0 => r[2].hypot(r[3]) * 0.5,
        Some(Kind::Glyph) if i.radii[3] <= 0.0 => 0.0,
        Some(Kind::Rect | Kind::Gradient | Kind::Dashed | Kind::Radial) => {
            if i.params[2] > sc::SOFT_MIN {
                1.0 + 2.0 * i.params[2]
            } else {
                0.0
            }
        }
        Some(Kind::Image | Kind::Inset) => 0.0,
        _ => 1.0,
    };
    [
        r[0] - grow,
        r[1] - grow,
        r[0] + r[2] + grow,
        r[1] + r[3] + grow,
    ]
}

/// Whether the CPU has to paint it.
fn needs_painter(i: &Instance, kind: Kind) -> bool {
    match kind {
        Kind::Segment | Kind::Triangle | Kind::Inset | Kind::Dashed | Kind::Radial => true,
        Kind::Rect => {
            let slanted = i.uv[2] == 0.0 && i.uv[3] < 0.0;
            let sides = i.params[0] > 0.0 && i.uv[2] >= 0.0 && i.uv != [0.0; 4];
            i.params[2] > sc::SOFT_MIN || slanted || (sides && i.radii != [0.0; 4])
        }
        Kind::Gradient => i.params[2] > sc::SOFT_MIN,
        // A shadow with a hole in it.
        Kind::Shadow => i.uv[2] > 0.0,
        // Drawn from its outline, or with a mask for each colour.
        Kind::Glyph => {
            i.radii[3] > 0.0
                || (i.radii[0] > sc::FLAG_ON_THRESHOLD && i.uv[2] <= 0.0 && i.params[0] == 0.0)
        }
        Kind::Image => {
            let plain = sc::IMAGE_FLAG_PREMULTIPLIED | sc::IMAGE_FLAG_TINT | sc::IMAGE_FLAG_OPAQUE;
            (i.params[2].max(0.0) + 0.5) as u32 & !plain != 0 || i.params[3] > 1.5
        }
        _ => false,
    }
}

/// How many instances from the first on may be painted as one picture.
fn run_length(list: &[Instance]) -> usize {
    let first = &list[0];
    let area = |r: Rect| (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0);
    let mut all = ink(first);
    let mut sum = area(all);
    1 + list[1..]
        .iter()
        .take_while(|i| {
            let same = i.kind().is_some_and(|k| needs_painter(i, k))
                && i.clip == first.clip
                && i.fade == first.fade
                && i.spatial_id() == first.spatial_id();
            if !same {
                return false;
            }
            // Things far apart would make a big, mostly empty picture.
            let (own, both) = (ink(i), union(all, ink(i)));
            if area(both) > (sum + area(own)) * 4.0 + 16_384.0 {
                return false;
            }
            all = both;
            sum += area(own);
            true
        })
        .count()
}

fn layer_end(list: &[Instance], begin: usize) -> usize {
    let mut depth = 0;
    for (n, i) in list.iter().enumerate().skip(begin) {
        match i.kind() {
            Some(Kind::Layer) => depth += 1,
            Some(Kind::LayerEnd) => {
                depth -= 1;
                if depth == 0 {
                    return n;
                }
            }
            _ => {}
        }
    }
    list.len()
}

/// Whether nothing in the list lies over something else in it. Letters of a line may touch.
fn apart(list: &[Instance], ink: impl Fn(&Instance) -> Rect) -> bool {
    if list.len() > 64 || list.iter().any(|i| matches!(i.kind(), Some(Kind::Layer))) {
        return false;
    }
    let glyph = |i: &Instance| i.kind() == Some(Kind::Glyph);
    list.iter().enumerate().all(|(n, a)| {
        list[..n]
            .iter()
            .all(|b| (glyph(a) && glyph(b)) || is_empty(intersect(ink(a), ink(b))))
    })
}
