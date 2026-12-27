//! Draws with the raw GL wrapper, off screen and to a hidden window. Skips
//! itself where there is no OpenGL ES library.

use std::sync::{Mutex, MutexGuard};

use rune_gles2::egl::{self, Context, Swap};
use rune_gles2::gl::{Gl, c};

const VERTEX: &str = "
attribute vec2 position;
attribute vec4 color;
varying vec4 v_color;
varying vec2 v_uv;
void main() {
    gl_Position = vec4(position, 0.0, 1.0);
    v_color = color;
    v_uv = position * 0.5 + 0.5;
}";
const COLOR: &str = "
precision mediump float;
varying vec4 v_color;
void main() { gl_FragColor = v_color; }";
const TEXTURE: &str = "
precision mediump float;
varying vec2 v_uv;
uniform sampler2D image;
uniform vec4 tint;
void main() { gl_FragColor = texture2D(image, v_uv).a * tint; }";

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

/// None if there is no library. Else the test's turn: ANGLE crashes when
/// contexts draw on several threads at once, as they share a D3D11 device.
fn library() -> Option<MutexGuard<'static, ()>> {
    static TURN: Mutex<()> = Mutex::new(());
    match egl::available() {
        Ok(()) => Some(TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())),
        Err(why) => {
            println!("skipped: {why}");
            None
        }
    }
}

fn check(gl: &Gl) {
    assert_eq!(gl.get_error(), c::NO_ERROR);
}

fn program(gl: &Gl, fragment: &str) -> u32 {
    gl.create_program(VERTEX, fragment, &["position", "color"])
        .unwrap()
}

/// Draws a quad between two corners (in clip space) with the current program.
fn quad(gl: &Gl, [x0, y0, x1, y1]: [f32; 4], color: [u8; 4]) {
    let mut vertices = Vec::new();
    for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
        vertices.extend(x.to_ne_bytes());
        vertices.extend(y.to_ne_bytes());
        vertices.extend(color);
    }
    let (array, index) = (gl.gen_buffer(), gl.gen_buffer());
    gl.bind_array_buffer(array);
    gl.array_data(&vertices, c::STREAM_DRAW);
    gl.bind_index_buffer(index);
    // Two unused indices, to draw from an offset.
    gl.index_data(&[0, 0, 0, 1, 2, 0, 2, 3], c::STATIC_DRAW);
    gl.enable_attrib(0, true);
    gl.enable_attrib(1, true);
    gl.attrib_pointer(0, 2, c::FLOAT, false, 12, 0);
    gl.attrib_pointer(1, 4, c::UNSIGNED_BYTE, true, 12, 8);
    // SAFETY: both buffers are bound, and hold six indices after the first two
    // and the four vertices they name.
    unsafe { gl.draw_quads_indexed(6, 4) };
    gl.delete_buffer(array);
    gl.delete_buffer(index);
    check(gl);
}

fn texture(gl: &Gl, format: u32, w: u32, h: u32, data: Option<&[u8]>) -> u32 {
    let texture = gl.gen_texture();
    gl.bind_texture(texture);
    for (name, value) in [
        (c::TEXTURE_MIN_FILTER, c::NEAREST),
        (c::TEXTURE_MAG_FILTER, c::NEAREST),
        (c::TEXTURE_WRAP_S, c::CLAMP_TO_EDGE),
        (c::TEXTURE_WRAP_T, c::CLAMP_TO_EDGE),
    ] {
        gl.tex_param(name, value);
    }
    gl.tex_image(format, w, h, data);
    check(gl);
    texture
}

/// Makes a framebuffer that draws to (and reads from) `texture`, and binds it.
fn draw_to(gl: &Gl, texture: u32) -> u32 {
    let framebuffer = gl.gen_framebuffer();
    gl.bind_framebuffer(framebuffer);
    gl.framebuffer_texture(texture);
    assert!(gl.framebuffer_complete());
    framebuffer
}

fn pixel(gl: &Gl, x: i32, y: i32) -> [u8; 4] {
    gl.read_pixels(x, y, 1, 1).try_into().unwrap()
}

/// Draws red on the left half of blue, and checks it.
fn draw_halves(gl: &Gl) {
    gl.viewport(0, 0, 16, 8);
    gl.clear_color([0.0, 0.0, 1.0, 1.0]);
    gl.clear();
    gl.use_program(program(gl, COLOR));
    quad(gl, [-1.0, -1.0, 0.0, 1.0], RED);
    let pixels = gl.read_pixels(0, 0, 16, 8);
    for (i, pixel) in pixels.chunks(4).enumerate() {
        assert_eq!(pixel, if i % 16 < 8 { RED } else { BLUE }, "pixel {i}");
    }
    check(gl);
}

#[test]
fn draws_off_screen() {
    let Some(_turn) = library() else { return };
    let mut context = Context::offscreen((16, 8)).unwrap();
    let gl = &context.gl;
    println!(
        "{} / {}",
        gl.get_string(c::RENDERER),
        gl.get_string(c::VERSION)
    );
    println!(
        "highp float: {:?}",
        gl.shader_precision(c::FRAGMENT_SHADER, c::HIGH_FLOAT)
    );
    assert!(gl.get_integer(c::MAX_TEXTURE_SIZE) >= 64);

    draw_halves(gl);
    let target = texture(gl, c::RGBA, 16, 8, None);
    let framebuffer = draw_to(gl, target);
    draw_halves(gl);

    gl.enable(c::SCISSOR_TEST, true);
    gl.scissor(0, 0, 1, 1);
    gl.clear();
    gl.enable(c::SCISSOR_TEST, false);
    assert_eq!((pixel(gl, 0, 0), pixel(gl, 1, 0)), (BLUE, RED));

    // Premultiplied half red over blue.
    gl.enable(c::BLEND, true);
    gl.blend_func(c::ONE, c::ONE_MINUS_SRC_ALPHA);
    quad(gl, [0.0, -1.0, 1.0, 1.0], [128, 0, 0, 128]);
    let [r, _, b, a] = pixel(gl, 12, 4);
    assert!(r == 128 && b.abs_diff(127) <= 1 && a == 255, "{r} {b} {a}");
    gl.delete_framebuffer(framebuffer);
    gl.delete_texture(target);
    check(gl);

    assert_eq!(context.swap(), Ok(Swap::Shown));
    assert!(context.resize_window((8, 8)).is_err());
}

#[test]
fn uploads_textures() {
    let Some(_turn) = library() else { return };
    let context = Context::offscreen((5, 4)).unwrap();
    let gl = &context.gl;

    // An odd width, which only works with an UNPACK_ALIGNMENT of 1.
    let mut expected: Vec<u8> = (0..20).map(|i| i * 10).collect();
    let alpha = texture(gl, c::ALPHA, 5, 4, Some(&expected));
    gl.tex_sub_image(c::ALPHA, 1, 1, 3, 2, &[201, 202, 203, 204, 205, 206]);
    expected[6..9].copy_from_slice(&[201, 202, 203]);
    expected[11..14].copy_from_slice(&[204, 205, 206]);
    let shader = program(gl, TEXTURE);
    gl.viewport(0, 0, 5, 4);
    gl.use_program(shader);
    gl.active_texture(1);
    gl.bind_texture(alpha);
    gl.uniform1i(gl.uniform_location(shader, "image"), 1);
    gl.uniform4f(gl.uniform_location(shader, "tint"), [1.0, 0.0, 1.0, 1.0]);
    assert_eq!(gl.uniform_location(shader, "nothing"), -1);
    quad(gl, [-1.0, -1.0, 1.0, 1.0], RED);
    let drawn: Vec<_> = expected.iter().flat_map(|&a| [a, 0, a, a]).collect();
    assert_eq!(gl.read_pixels(0, 0, 5, 4), drawn);

    let mut expected: Vec<u8> = (0..5 * 4 * 4).collect();
    let rgba = texture(gl, c::RGBA, 5, 4, Some(&expected));
    gl.tex_sub_image(c::RGBA, 3, 2, 2, 1, &[250; 8]);
    expected[(2 * 5 + 3) * 4..][..8].fill(250);
    draw_to(gl, rgba);
    assert_eq!(gl.read_pixels(0, 0, 5, 4), expected);
    check(gl);
}

#[test]
fn reports_shader_errors() {
    let Some(_turn) = library() else { return };
    let context = Context::offscreen((1, 1)).unwrap();
    let gl = &context.gl;
    let error = gl
        .create_program(VERTEX, "void main() { nonsense; }", &[])
        .unwrap_err();
    assert!(
        error.contains("fragment") && error.contains("nonsense"),
        "{error}"
    );
    let missing = "varying mediump vec4 other; void main() { gl_FragColor = other; }";
    let error = gl.create_program(VERTEX, missing, &[]).unwrap_err();
    assert!(
        error.contains("linking") && error.contains("other"),
        "{error}"
    );
}

#[test]
#[should_panic(expected = "bytes for 2x2 pixels")]
fn refuses_short_data() {
    let Some(_turn) = library() else {
        panic!("bytes for 2x2 pixels (skipped)")
    };
    let context = Context::offscreen((1, 1)).unwrap();
    texture(&context.gl, c::RGBA, 2, 2, Some(&[0; 15]));
}

#[cfg(windows)]
#[test]
fn hands_the_window_over() {
    use std::ffi::{c_char, c_void};
    use std::ptr::{null, null_mut};

    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateWindowExA(
            ex_style: u32,
            class: *const c_char,
            name: *const c_char,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: *mut c_void,
            menu: *mut c_void,
            instance: *mut c_void,
            param: *const c_void,
        ) -> *mut c_void;
        fn DestroyWindow(window: *mut c_void) -> i32;
    }
    const WS_POPUP: u32 = 0x8000_0000;

    let Some(_turn) = library() else { return };
    // SAFETY: a hidden window of a built-in class.
    let window = unsafe {
        let class = c"STATIC".as_ptr();
        let none = null_mut();
        CreateWindowExA(
            0,
            class,
            null(),
            WS_POPUP,
            0,
            0,
            16,
            8,
            none,
            none,
            none,
            null(),
        )
    };
    assert!(!window.is_null());

    // SAFETY: the window is destroyed after the contexts.
    let mut context = unsafe { Context::for_window(window, (16, 8), false) }.unwrap();
    let kept = texture(&context.gl, c::RGBA, 1, 1, Some(&RED));
    draw_halves(&context.gl);
    assert_eq!(context.swap(), Ok(Swap::Shown));

    context.release_window().unwrap();
    // SAFETY: as above.
    let mut other = unsafe { Context::for_window(window, (16, 8), true) }.unwrap();
    draw_halves(&other.gl);
    assert_eq!(other.swap(), Ok(Swap::Shown));
    // The window is taken, and a failure leaves a context that can recover.
    // SAFETY: as above.
    assert!(unsafe { context.attach_window(window, (16, 8), false) }.is_err());
    assert!(context.make_current().is_err());
    context.release_window().unwrap();
    drop(other);

    // SAFETY: as above.
    unsafe { context.attach_window(window, (16, 8), false) }.unwrap();
    draw_halves(&context.gl);
    context.resize_window((8, 8)).unwrap();
    draw_to(&context.gl, kept);
    assert_eq!(pixel(&context.gl, 0, 0), RED);
    assert_eq!(context.swap(), Ok(Swap::Shown));
    drop(context);
    // SAFETY: made above, on this thread.
    unsafe { DestroyWindow(window) };
}
