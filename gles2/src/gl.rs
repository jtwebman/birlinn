//! The part of OpenGL ES 2.0 that the renderer uses.
//!
//! GL ignores calls made without a current context, and reports bad enums and
//! handles through [`Gl::get_error`], so those cannot break memory safety. The
//! methods here check what GL can't: that slices are as long as GL will read.

use std::ffi::{CStr, CString, c_char, c_void};

/// GL constants, named as in GL without the `GL_` prefix.
pub mod c {
    macro_rules! constants {
        ($($name:ident = $value:literal;)*) => { $(pub const $name: u32 = $value;)* };
    }
    constants! {
        NO_ERROR = 0;
        INVALID_ENUM = 0x0500;
        INVALID_VALUE = 0x0501;
        INVALID_OPERATION = 0x0502;
        OUT_OF_MEMORY = 0x0505;
        INVALID_FRAMEBUFFER_OPERATION = 0x0506;

        TRIANGLES = 0x0004;

        BYTE = 0x1400;
        UNSIGNED_BYTE = 0x1401;
        SHORT = 0x1402;
        UNSIGNED_SHORT = 0x1403;
        FLOAT = 0x1406;

        BLEND = 0x0BE2;
        CULL_FACE = 0x0B44;
        DEPTH_TEST = 0x0B71;
        DITHER = 0x0BD0;
        SCISSOR_TEST = 0x0C11;
        STENCIL_TEST = 0x0B90;

        ZERO = 0;
        ONE = 1;
        SRC_COLOR = 0x0300;
        ONE_MINUS_SRC_COLOR = 0x0301;
        SRC_ALPHA = 0x0302;
        ONE_MINUS_SRC_ALPHA = 0x0303;
        DST_ALPHA = 0x0304;
        ONE_MINUS_DST_ALPHA = 0x0305;
        DST_COLOR = 0x0306;
        ONE_MINUS_DST_COLOR = 0x0307;

        COLOR_BUFFER_BIT = 0x4000;

        ARRAY_BUFFER = 0x8892;
        ELEMENT_ARRAY_BUFFER = 0x8893;
        STREAM_DRAW = 0x88E0;
        STATIC_DRAW = 0x88E4;
        DYNAMIC_DRAW = 0x88E8;

        TEXTURE_2D = 0x0DE1;
        TEXTURE0 = 0x84C0;
        TEXTURE_MAG_FILTER = 0x2800;
        TEXTURE_MIN_FILTER = 0x2801;
        TEXTURE_WRAP_S = 0x2802;
        TEXTURE_WRAP_T = 0x2803;
        NEAREST = 0x2600;
        LINEAR = 0x2601;
        REPEAT = 0x2901;
        CLAMP_TO_EDGE = 0x812F;
        MIRRORED_REPEAT = 0x8370;
        ALPHA = 0x1906;
        RGBA = 0x1908;
        UNPACK_ALIGNMENT = 0x0CF5;

        FRAMEBUFFER = 0x8D40;
        COLOR_ATTACHMENT0 = 0x8CE0;
        FRAMEBUFFER_COMPLETE = 0x8CD5;

        FRAGMENT_SHADER = 0x8B30;
        VERTEX_SHADER = 0x8B31;
        COMPILE_STATUS = 0x8B81;
        LINK_STATUS = 0x8B82;
        INFO_LOG_LENGTH = 0x8B84;
        LOW_FLOAT = 0x8DF0;
        MEDIUM_FLOAT = 0x8DF1;
        HIGH_FLOAT = 0x8DF2;
        LOW_INT = 0x8DF3;
        MEDIUM_INT = 0x8DF4;
        HIGH_INT = 0x8DF5;

        VENDOR = 0x1F00;
        RENDERER = 0x1F01;
        VERSION = 0x1F02;
        EXTENSIONS = 0x1F03;
        SHADING_LANGUAGE_VERSION = 0x8B8C;

        MAX_TEXTURE_SIZE = 0x0D33;
        MAX_TEXTURE_IMAGE_UNITS = 0x8872;
        MAX_VERTEX_ATTRIBS = 0x8869;
        MAX_VERTEX_UNIFORM_VECTORS = 0x8DFB;
        MAX_VARYING_VECTORS = 0x8DFC;
        MAX_FRAGMENT_UNIFORM_VECTORS = 0x8DFD;
        FRAMEBUFFER_BINDING = 0x8CA6;
    }
}

/// Makes a struct of function pointers, and a `load` that fills it by name.
macro_rules! functions {
    ($table:ident { $($name:ident = $symbol:literal ($($arg:ty),*) $(-> $ret:ty)?;)* }) => {
        struct $table { $($name: unsafe extern "system" fn($($arg),*) $(-> $ret)?,)* }

        impl $table {
            /// # Safety
            /// `find` returns null or the function of that name, which must
            /// have the C signature given here and stay loaded for good.
            unsafe fn load(find: impl Fn(&CStr) -> *const c_void) -> Result<Self, String> {
                Ok(Self { $($name: {
                    let pointer = find($symbol);
                    if pointer.is_null() {
                        return Err(format!("the driver has no {}", $symbol.to_string_lossy()));
                    }
                    // SAFETY: not null, and the caller vouches for the signature.
                    unsafe {
                        std::mem::transmute::<
                            *const c_void,
                            unsafe extern "system" fn($($arg),*) $(-> $ret)?,
                        >(pointer)
                    }
                },)* })
            }
        }
    };
}
pub(crate) use functions;

functions! { Functions {
    active_texture = c"glActiveTexture"(u32);
    attach_shader = c"glAttachShader"(u32, u32);
    bind_attrib_location = c"glBindAttribLocation"(u32, u32, *const c_char);
    bind_buffer = c"glBindBuffer"(u32, u32);
    bind_framebuffer = c"glBindFramebuffer"(u32, u32);
    bind_texture = c"glBindTexture"(u32, u32);
    blend_func = c"glBlendFunc"(u32, u32);
    buffer_data = c"glBufferData"(u32, isize, *const c_void, u32);
    check_framebuffer_status = c"glCheckFramebufferStatus"(u32) -> u32;
    clear = c"glClear"(u32);
    clear_color = c"glClearColor"(f32, f32, f32, f32);
    compile_shader = c"glCompileShader"(u32);
    create_program = c"glCreateProgram"() -> u32;
    create_shader = c"glCreateShader"(u32) -> u32;
    delete_buffers = c"glDeleteBuffers"(i32, *const u32);
    delete_framebuffers = c"glDeleteFramebuffers"(i32, *const u32);
    delete_program = c"glDeleteProgram"(u32);
    delete_shader = c"glDeleteShader"(u32);
    delete_textures = c"glDeleteTextures"(i32, *const u32);
    disable = c"glDisable"(u32);
    disable_attrib = c"glDisableVertexAttribArray"(u32);
    draw_elements = c"glDrawElements"(u32, i32, u32, *const c_void);
    enable = c"glEnable"(u32);
    enable_attrib = c"glEnableVertexAttribArray"(u32);
    finish = c"glFinish"();
    flush = c"glFlush"();
    framebuffer_texture = c"glFramebufferTexture2D"(u32, u32, u32, u32, i32);
    gen_buffers = c"glGenBuffers"(i32, *mut u32);
    gen_framebuffers = c"glGenFramebuffers"(i32, *mut u32);
    gen_textures = c"glGenTextures"(i32, *mut u32);
    get_error = c"glGetError"() -> u32;
    get_integer = c"glGetIntegerv"(u32, *mut i32);
    get_program = c"glGetProgramiv"(u32, u32, *mut i32);
    get_program_log = c"glGetProgramInfoLog"(u32, i32, *mut i32, *mut c_char);
    get_shader = c"glGetShaderiv"(u32, u32, *mut i32);
    get_shader_log = c"glGetShaderInfoLog"(u32, i32, *mut i32, *mut c_char);
    get_shader_precision = c"glGetShaderPrecisionFormat"(u32, u32, *mut i32, *mut i32);
    get_string = c"glGetString"(u32) -> *const c_char;
    get_uniform_location = c"glGetUniformLocation"(u32, *const c_char) -> i32;
    link_program = c"glLinkProgram"(u32);
    pixel_store = c"glPixelStorei"(u32, i32);
    read_pixels = c"glReadPixels"(i32, i32, i32, i32, u32, u32, *mut c_void);
    scissor = c"glScissor"(i32, i32, i32, i32);
    shader_source = c"glShaderSource"(u32, i32, *const *const c_char, *const i32);
    tex_image = c"glTexImage2D"(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
    tex_parameter = c"glTexParameteri"(u32, u32, i32);
    tex_sub_image = c"glTexSubImage2D"(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
    uniform1f = c"glUniform1f"(i32, f32);
    uniform1i = c"glUniform1i"(i32, i32);
    uniform2f = c"glUniform2f"(i32, f32, f32);
    uniform4f = c"glUniform4f"(i32, f32, f32, f32, f32);
    use_program = c"glUseProgram"(u32);
    vertex_attrib_pointer = c"glVertexAttribPointer"(u32, i32, u32, u8, i32, *const c_void);
    viewport = c"glViewport"(i32, i32, i32, i32);
} }

/// The GL functions, for whichever context is current on the calling thread.
pub struct Gl(Functions);

/// Methods that only pass plain values on to the GL function named first.
macro_rules! forward {
    ($($(#[$doc:meta])* $method:ident($($arg:ident: $ty:ty),*) => $function:ident($($value:expr),*);)*) => {
        $($(#[$doc])* pub fn $method(&self, $($arg: $ty),*) {
            // SAFETY: only plain values, and GL checks those itself.
            unsafe { (self.0.$function)($($value),*) }
        })*
    };
}

type Gen = unsafe extern "system" fn(i32, *mut u32);
type GetInteger = unsafe extern "system" fn(u32, u32, *mut i32);
type GetLog = unsafe extern "system" fn(u32, i32, *mut i32, *mut c_char);

impl Gl {
    /// # Safety
    /// `find` returns null or the GL function of that name, loaded for good.
    pub(crate) unsafe fn load(find: impl Fn(&CStr) -> *const c_void) -> Result<Self, String> {
        // SAFETY: the signatures above are those of the ES 2.0 header.
        unsafe { Functions::load(find) }.map(Self)
    }

    /// Sets up a new context, which must be current.
    pub(crate) fn init(&self) {
        // SAFETY: plain values. Rows of ALPHA textures have no padding.
        unsafe { (self.0.pixel_store)(c::UNPACK_ALIGNMENT, 1) }
    }

    forward! {
        use_program(program: u32) => use_program(program);
        delete_program(program: u32) => delete_program(program);
        uniform1i(location: i32, x: i32) => uniform1i(location, x);
        uniform1f(location: i32, x: f32) => uniform1f(location, x);
        uniform2f(location: i32, x: f32, y: f32) => uniform2f(location, x, y);
        uniform4f(location: i32, v: [f32; 4]) => uniform4f(location, v[0], v[1], v[2], v[3]);

        bind_array_buffer(buffer: u32) => bind_buffer(c::ARRAY_BUFFER, buffer);
        bind_index_buffer(buffer: u32) => bind_buffer(c::ELEMENT_ARRAY_BUFFER, buffer);
        delete_buffer(buffer: u32) => delete_buffers(1, &buffer);
        /// `offset` is into the array buffer that is bound now.
        attrib_pointer(index: u32, size: i32, ty: u32, normalized: bool, stride: i32, offset: usize)
            => vertex_attrib_pointer(index, size, ty, normalized.into(), stride, offset as *const c_void);

        /// Makes unit `unit` (from 0) the one that `bind_texture` changes.
        active_texture(unit: u32) => active_texture(c::TEXTURE0.wrapping_add(unit));
        bind_texture(texture: u32) => bind_texture(c::TEXTURE_2D, texture);
        tex_param(pname: u32, value: u32) => tex_parameter(c::TEXTURE_2D, pname, value as i32);
        delete_texture(texture: u32) => delete_textures(1, &texture);

        bind_framebuffer(framebuffer: u32) => bind_framebuffer(c::FRAMEBUFFER, framebuffer);
        /// Makes the bound framebuffer draw to `texture`.
        framebuffer_texture(texture: u32)
            => framebuffer_texture(c::FRAMEBUFFER, c::COLOR_ATTACHMENT0, c::TEXTURE_2D, texture, 0);
        delete_framebuffer(framebuffer: u32) => delete_framebuffers(1, &framebuffer);

        viewport(x: i32, y: i32, w: i32, h: i32) => viewport(x, y, w, h);
        scissor(x: i32, y: i32, w: i32, h: i32) => scissor(x, y, w, h);
        blend_func(source: u32, destination: u32) => blend_func(source, destination);
        clear_color(color: [f32; 4]) => clear_color(color[0], color[1], color[2], color[3]);
        /// Clears the colour buffer, within the scissor if that is enabled.
        clear() => clear(c::COLOR_BUFFER_BIT);
        flush() => flush();
        finish() => finish();
    }

    /// Compiles and links a program where attribute `i` has location `i`.
    pub fn create_program(&self, vs: &str, fs: &str, attribs: &[&str]) -> Result<u32, String> {
        let gl = &self.0;
        let vs = self.compile(c::VERTEX_SHADER, vs)?;
        let fs = self.compile(c::FRAGMENT_SHADER, fs).inspect_err(|_| {
            // SAFETY: plain value.
            unsafe { (gl.delete_shader)(vs) }
        })?;
        // SAFETY: plain values, and names that end with a NUL.
        let program = unsafe {
            let program = (gl.create_program)();
            for shader in [vs, fs] {
                (gl.attach_shader)(program, shader);
                // Only marks it: the program keeps it for as long as needed.
                (gl.delete_shader)(shader);
            }
            for (location, name) in (0..).zip(attribs) {
                let name = CString::new(*name).expect("a NUL in an attribute's name");
                (gl.bind_attrib_location)(program, location, name.as_ptr());
            }
            (gl.link_program)(program);
            program
        };
        if get(gl.get_program, program, c::LINK_STATUS) != 0 {
            return Ok(program);
        }
        let log = info_log(gl.get_program, gl.get_program_log, program);
        self.delete_program(program);
        Err(format!("linking failed: {log}"))
    }

    fn compile(&self, ty: u32, source: &str) -> Result<u32, String> {
        let gl = &self.0;
        let length = i32::try_from(source.len()).expect("a shader over 2 GiB");
        // SAFETY: one source, given with its length.
        let shader = unsafe {
            let shader = (gl.create_shader)(ty);
            (gl.shader_source)(shader, 1, &source.as_ptr().cast(), &length);
            (gl.compile_shader)(shader);
            shader
        };
        if get(gl.get_shader, shader, c::COMPILE_STATUS) != 0 {
            return Ok(shader);
        }
        let log = info_log(gl.get_shader, gl.get_shader_log, shader);
        // SAFETY: plain value.
        unsafe { (gl.delete_shader)(shader) };
        let kind = if ty == c::VERTEX_SHADER {
            "vertex"
        } else {
            "fragment"
        };
        Err(format!("compiling the {kind} shader failed: {log}"))
    }

    /// -1, which the uniform calls ignore, if the program has no such uniform.
    pub fn uniform_location(&self, program: u32, name: &str) -> i32 {
        let name = CString::new(name).expect("a NUL in a uniform's name");
        // SAFETY: the name ends with a NUL.
        unsafe { (self.0.get_uniform_location)(program, name.as_ptr()) }
    }

    pub fn gen_buffer(&self) -> u32 {
        generate(self.0.gen_buffers)
    }

    pub fn gen_texture(&self) -> u32 {
        generate(self.0.gen_textures)
    }

    pub fn gen_framebuffer(&self) -> u32 {
        generate(self.0.gen_framebuffers)
    }

    /// Replaces the contents of the bound array buffer.
    pub fn array_data(&self, data: &[u8], usage: u32) {
        self.buffer_data(c::ARRAY_BUFFER, data, usage);
    }

    /// Replaces the contents of the bound index buffer.
    pub fn index_data(&self, data: &[u16], usage: u32) {
        self.buffer_data(c::ELEMENT_ARRAY_BUFFER, data, usage);
    }

    fn buffer_data<T: Copy>(&self, target: u32, data: &[T], usage: u32) {
        // SAFETY: GL copies exactly the slice (whose size fits an isize).
        unsafe {
            let size = size_of_val(data) as isize;
            (self.0.buffer_data)(target, size, data.as_ptr().cast(), usage);
        }
    }

    pub fn enable_attrib(&self, index: u32, on: bool) {
        let set = if on {
            self.0.enable_attrib
        } else {
            self.0.disable_attrib
        };
        // SAFETY: plain value.
        unsafe { set(index) }
    }

    /// Draws triangles from the bound index buffer.
    ///
    /// # Safety
    /// GL doesn't check these: an index buffer is bound and holds the range,
    /// and each enabled attribute points into a buffer (not deleted since) that
    /// holds every vertex the indices name.
    pub unsafe fn draw_quads_indexed(&self, index_count: i32, first_index_byte: usize) {
        let first = first_index_byte as *const c_void;
        // SAFETY: the caller's promise.
        unsafe { (self.0.draw_elements)(c::TRIANGLES, index_count, c::UNSIGNED_SHORT, first) }
    }

    /// Gives the bound texture a new size, and contents (undefined if `None`).
    /// Panics if `data` isn't `w * h` pixels of `format` (`ALPHA` or `RGBA`).
    pub fn tex_image(&self, format: u32, w: u32, h: u32, data: Option<&[u8]>) {
        let (width, height) = (signed(w), signed(h));
        let pixels = data.map_or(std::ptr::null(), |data| {
            check_pixels(format, w, h, data);
            data.as_ptr()
        });
        // SAFETY: null, or as long as GL reads with an UNPACK_ALIGNMENT of 1.
        unsafe {
            (self.0.tex_image)(
                c::TEXTURE_2D,
                0,
                format as i32,
                width,
                height,
                0,
                format,
                c::UNSIGNED_BYTE,
                pixels.cast(),
            );
        }
    }

    /// Replaces a part of the bound texture, whose format must be `format`.
    /// Panics if `data` isn't `w * h` pixels of `format` (`ALPHA` or `RGBA`).
    pub fn tex_sub_image(&self, format: u32, x: u32, y: u32, w: u32, h: u32, data: &[u8]) {
        check_pixels(format, w, h, data);
        // SAFETY: as long as GL reads with an UNPACK_ALIGNMENT of 1.
        unsafe {
            (self.0.tex_sub_image)(
                c::TEXTURE_2D,
                0,
                signed(x),
                signed(y),
                signed(w),
                signed(h),
                format,
                c::UNSIGNED_BYTE,
                data.as_ptr().cast(),
            );
        }
    }

    pub fn framebuffer_complete(&self) -> bool {
        // SAFETY: plain value.
        let status = unsafe { (self.0.check_framebuffer_status)(c::FRAMEBUFFER) };
        status == c::FRAMEBUFFER_COMPLETE
    }

    pub fn enable(&self, cap: u32, on: bool) {
        let set = if on { self.0.enable } else { self.0.disable };
        // SAFETY: plain value.
        unsafe { set(cap) }
    }

    pub fn get_error(&self) -> u32 {
        // SAFETY: no arguments.
        unsafe { (self.0.get_error)() }
    }

    /// The first value, for those that are lists.
    pub fn get_integer(&self, pname: u32) -> i32 {
        // Room for the longest list (compressed formats), whatever the pname.
        let mut values = [0; 256];
        // SAFETY: GL writes no more than that.
        unsafe { (self.0.get_integer)(pname, values.as_mut_ptr()) };
        values[0]
    }

    /// Empty if GL doesn't know the name.
    pub fn get_string(&self, name: u32) -> String {
        // SAFETY: null, or a string that ends with a NUL and is never freed.
        unsafe {
            let string = (self.0.get_string)(name);
            if string.is_null() {
                return String::new();
            }
            CStr::from_ptr(string).to_string_lossy().into_owned()
        }
    }

    /// Log2 of the smallest and largest magnitude, and the bits of precision.
    pub fn shader_precision(&self, shader_type: u32, precision: u32) -> [i32; 3] {
        let (mut range, mut bits) = ([0; 2], 0);
        // SAFETY: GL writes two range values and one precision.
        unsafe {
            (self.0.get_shader_precision)(shader_type, precision, range.as_mut_ptr(), &mut bits);
        }
        [range[0], range[1], bits]
    }

    /// RGBA pixels of the bound framebuffer, bottom row first.
    pub fn read_pixels(&self, x: i32, y: i32, w: i32, h: i32) -> Vec<u8> {
        let side = |v: i32| usize::try_from(v).expect("a negative size");
        let bytes = side(w).checked_mul(side(h)).and_then(|n| n.checked_mul(4));
        let mut pixels = vec![0; bytes.expect("too many pixels")];
        // SAFETY: room for all of it; RGBA rows need no padding.
        unsafe {
            let out = pixels.as_mut_ptr().cast();
            (self.0.read_pixels)(x, y, w, h, c::RGBA, c::UNSIGNED_BYTE, out);
        }
        pixels
    }
}

fn generate(function: Gen) -> u32 {
    let mut name = 0;
    // SAFETY: room for the one name asked for.
    unsafe { function(1, &mut name) };
    name
}

fn get(function: GetInteger, object: u32, pname: u32) -> i32 {
    let mut value = 0;
    // SAFETY: the shader and program values are all single integers.
    unsafe { function(object, pname, &mut value) };
    value
}

fn info_log(get_integer: GetInteger, get_log: GetLog, object: u32) -> String {
    // Some drivers say 0 but have a log.
    let mut log = vec![0u8; get(get_integer, object, c::INFO_LOG_LENGTH).max(1024) as usize];
    let mut length = 0;
    // SAFETY: GL is told how much room there is.
    unsafe {
        get_log(
            object,
            log.len() as i32,
            &mut length,
            log.as_mut_ptr().cast(),
        )
    };
    log.truncate(length.max(0) as usize);
    String::from_utf8_lossy(&log).trim_end().to_owned()
}

fn signed(value: u32) -> i32 {
    i32::try_from(value).expect("a size or position over i32::MAX")
}

fn check_pixels(format: u32, w: u32, h: u32, data: &[u8]) {
    let bytes = match format {
        c::ALPHA => 1,
        c::RGBA => 4,
        _ => panic!("texture format {format:#x} is not ALPHA or RGBA"),
    };
    // Sides under 2^31 can't overflow this.
    let expected = signed(w) as u64 * signed(h) as u64 * bytes;
    assert_eq!(data.len() as u64, expected, "bytes for {w}x{h} pixels");
}
