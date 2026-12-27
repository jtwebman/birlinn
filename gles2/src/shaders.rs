//! The programs, one per kind of quad, so that no pixel pays for work it doesn't need.

use crate::gl::Gl;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Paint {
    /// The vertex colour.
    Flat,
    /// A premultiplied texture times the vertex colour.
    Texture,
    /// A texture with straight alpha times the vertex colour.
    Straight,
    /// A texture premultiplied in linear light, as Rune's image pages with alpha are.
    Linear,
    /// The vertex colour through a texture's alpha.
    Mask,
    /// Text: `Mask`, with the coverage raised to a power that depends on the text's colour.
    Glyph,
    /// `Texture` from bytes in BGRA order, which the CPU painter writes.
    Swapped,
}

/// Which corners a quad has to be cut by.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Shape {
    Plain,
    Rounded,
    /// As `Rounded`, but either corner may be of the continuous kind.
    Continuous,
}

const VERTEX: &str = "
uniform vec4 u_view;
attribute vec2 a_pos;
attribute vec2 a_uv;
attribute vec4 a_color;
attribute float a_gamma;
varying vec4 v_color;
#ifdef TEXTURED
varying vec2 v_uv;
#endif
#ifdef GLYPH
varying float v_gamma;
#endif
#ifdef ROUNDED
attribute vec4 a_corner;
attribute vec3 a_clip;
varying vec4 v_corner;
varying vec3 v_clip;
#endif
void main() {
    gl_Position = vec4(a_pos * u_view.xy + u_view.zw, 0.0, 1.0);
    v_color = a_color;
#ifdef TEXTURED
    v_uv = a_uv;
#endif
#ifdef GLYPH
    v_gamma = a_gamma;
#endif
#ifdef ROUNDED
    v_corner = a_corner;
    v_clip = a_clip;
#endif
}
";

// A corner comes in as the pixel's place from the middle of the curve in units of its radius, so
// that it stays exact with 16-bit floats. `v_uv` goes to `texture2D` untouched: a Mali-450 keeps
// more precision that way than its arithmetic has.
const FRAGMENT: &str = "
#if defined(GL_FRAGMENT_PRECISION_HIGH) && (defined(ROUNDED) || defined(TEXTURED))
precision highp float;
#else
precision mediump float;
#endif
varying lowp vec4 v_color;
#ifdef TEXTURED
varying vec2 v_uv;
uniform lowp sampler2D u_texture;
#endif
#ifdef GLYPH
varying float v_gamma;
#endif
#ifdef ROUNDED
varying vec4 v_corner;
varying vec3 v_clip;
float curve(vec2 q, float r) {
    float d = min(max(q.x, q.y), 0.0) + length(max(q, vec2(0.0))) - 1.0;
#ifdef CONTINUOUS
    if (r < 0.0) {
        d = max(q.x, q.y) - 1.0;
        if (q.x > 0.0 && q.y > 0.0) {
            float u = atan(q.y, q.x) * 1.27323954 - 1.0;
            u *= u;
            d = length(q) - (1.14602295 + u * (-0.37573161 + u * (0.30796609 - 0.07724354 * u)));
        }
    }
#endif
    return d * abs(r);
}
#endif
void main() {
    lowp vec4 color = v_color;
#ifdef TEXTURE
    color *= texture2D(u_texture, v_uv);
#endif
#ifdef SWAPPED
    color *= texture2D(u_texture, v_uv).bgra;
#endif
#ifdef STRAIGHT
    lowp vec4 t = texture2D(u_texture, v_uv);
    color *= vec4(t.rgb * t.a, t.a);
#endif
#ifdef LINEAR
    vec4 t = texture2D(u_texture, v_uv);
    color *= t.a > 0.0 ? vec4(min(t.rgb * pow(t.a, -0.41666667), vec3(1.0)) * t.a, t.a) : vec4(0.0);
#endif
#ifdef MASK
    color *= texture2D(u_texture, v_uv).a;
#endif
#ifdef GLYPH
    color *= pow(texture2D(u_texture, v_uv).a, v_gamma);
#endif
#ifdef ROUNDED
    float d = curve(v_corner.xy, v_corner.z);
    float cover = clamp(0.5 - d, 0.0, 1.0) - clamp(0.5 - d - v_corner.w, 0.0, 1.0);
    color *= cover * clamp(0.5 - curve(v_clip.xy, v_clip.z), 0.0, 1.0);
#endif
    gl_FragColor = color;
}
";

pub const ATTRIBUTES: [&str; 6] = ["a_pos", "a_uv", "a_color", "a_gamma", "a_corner", "a_clip"];

pub struct Program {
    pub id: u32,
    pub view: i32,
}

/// Programs are built when first needed: old drivers take tens of milliseconds for each.
#[derive(Default)]
pub struct Programs {
    built: Vec<((Paint, Shape), Program)>,
}

impl Programs {
    pub fn get(&mut self, gl: &Gl, paint: Paint, shape: Shape) -> Result<&Program, String> {
        let key = (paint, shape);
        let at = match self.built.iter().position(|(k, _)| *k == key) {
            Some(at) => at,
            None => {
                self.built.push((key, build(gl, paint, shape)?));
                self.built.len() - 1
            }
        };
        Ok(&self.built[at].1)
    }
}

fn build(gl: &Gl, paint: Paint, shape: Shape) -> Result<Program, String> {
    let paint = match paint {
        Paint::Flat => "",
        Paint::Texture => "#define TEXTURED\n#define TEXTURE\n",
        Paint::Straight => "#define TEXTURED\n#define STRAIGHT\n",
        Paint::Linear => "#define TEXTURED\n#define LINEAR\n",
        Paint::Mask => "#define TEXTURED\n#define MASK\n",
        Paint::Glyph => "#define TEXTURED\n#define GLYPH\n",
        Paint::Swapped => "#define TEXTURED\n#define SWAPPED\n",
    };
    let shape = match shape {
        Shape::Plain => "",
        Shape::Rounded => "#define ROUNDED\n",
        Shape::Continuous => "#define ROUNDED\n#define CONTINUOUS\n",
    };
    let source = |body: &str| format!("{paint}{shape}{body}");
    let id = gl.create_program(&source(VERTEX), &source(FRAGMENT), &ATTRIBUTES)?;
    gl.use_program(id);
    let texture = gl.uniform_location(id, "u_texture");
    if texture >= 0 {
        gl.uniform1i(texture, 0);
    }
    Ok(Program {
        id,
        view: gl.uniform_location(id, "u_view"),
    })
}
