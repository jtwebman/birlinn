//! An OpenGL ES 2.0 context for a window or for drawing off screen.

use std::ffi::{CStr, c_void};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use crate::gl::{Gl, functions};

type Ptr = *mut c_void;

const SUCCESS: i32 = 0x3000;
const BAD_SURFACE: i32 = 0x300D;
const CONTEXT_LOST: i32 = 0x300E;
const ALPHA_SIZE: i32 = 0x3021;
const BLUE_SIZE: i32 = 0x3022;
const GREEN_SIZE: i32 = 0x3023;
const RED_SIZE: i32 = 0x3024;
const DEPTH_SIZE: i32 = 0x3025;
const STENCIL_SIZE: i32 = 0x3026;
#[cfg(target_os = "android")]
const NATIVE_VISUAL_ID: i32 = 0x302E;
const SAMPLES: i32 = 0x3031;
const SURFACE_TYPE: i32 = 0x3033;
const NONE: i32 = 0x3038;
const RENDERABLE_TYPE: i32 = 0x3040;
const HEIGHT: i32 = 0x3056;
const WIDTH: i32 = 0x3057;
const DRAW: i32 = 0x3059;
const CONTEXT_CLIENT_VERSION: i32 = 0x3098;
const OPENGL_ES_API: u32 = 0x30A0;
const PBUFFER_BIT: i32 = 1;
const WINDOW_BIT: i32 = 4;
const OPENGL_ES2_BIT: i32 = 4;

functions! { Functions {
    bind_api = c"eglBindAPI"(u32) -> u32;
    choose_config = c"eglChooseConfig"(Ptr, *const i32, *mut Ptr, i32, *mut i32) -> u32;
    create_context = c"eglCreateContext"(Ptr, Ptr, Ptr, *const i32) -> Ptr;
    create_pbuffer = c"eglCreatePbufferSurface"(Ptr, Ptr, *const i32) -> Ptr;
    create_window = c"eglCreateWindowSurface"(Ptr, Ptr, Ptr, *const i32) -> Ptr;
    destroy_context = c"eglDestroyContext"(Ptr, Ptr) -> u32;
    destroy_surface = c"eglDestroySurface"(Ptr, Ptr) -> u32;
    get_config = c"eglGetConfigAttrib"(Ptr, Ptr, i32, *mut i32) -> u32;
    get_current_context = c"eglGetCurrentContext"() -> Ptr;
    get_current_surface = c"eglGetCurrentSurface"(i32) -> Ptr;
    get_display = c"eglGetDisplay"(Ptr) -> Ptr;
    get_error = c"eglGetError"() -> i32;
    get_proc_address = c"eglGetProcAddress"(*const std::ffi::c_char) -> *const c_void;
    initialize = c"eglInitialize"(Ptr, *mut i32, *mut i32) -> u32;
    make_current = c"eglMakeCurrent"(Ptr, Ptr, Ptr, Ptr) -> u32;
    swap_buffers = c"eglSwapBuffers"(Ptr, Ptr) -> u32;
    swap_interval = c"eglSwapInterval"(Ptr, i32) -> u32;
} }

/// The EGL functions and the GL library. They are loaded once and never
/// unloaded: drivers keep threads and thread-locals that would outlive them.
struct Driver {
    egl: Functions,
    gles: os::Library,
}

impl Driver {
    fn get() -> Result<&'static Self, String> {
        static DRIVER: OnceLock<Result<Driver, String>> = OnceLock::new();
        let driver = DRIVER.get_or_init(|| {
            let (egl, gles) = os::open()?;
            // SAFETY: the signatures above are those of the EGL 1.4 header.
            let egl = unsafe { Functions::load(|name| egl.symbol(name)) }?;
            Ok(Self { egl, gles })
        });
        driver.as_ref().map_err(Clone::clone)
    }

    fn load_gl(&self) -> Result<Gl, String> {
        // The library first: old drivers return junk for core functions from
        // eglGetProcAddress.
        let find = |name: &CStr| match self.gles.symbol(name) {
            // SAFETY: the name ends with a NUL.
            pointer if pointer.is_null() => unsafe { (self.egl.get_proc_address)(name.as_ptr()) },
            pointer => pointer,
        };
        // SAFETY: both give GL functions by name, from a library kept for good.
        unsafe { Gl::load(find) }
    }

    /// `what` failed: says so with the name of the EGL error.
    fn error(&self, what: &str) -> String {
        // SAFETY: no arguments.
        failed(what, unsafe { (self.egl.get_error)() })
    }
}

/// Whether the OpenGL ES libraries are there, or why not.
pub fn available() -> Result<(), String> {
    Driver::get().map(|_| ())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swap {
    Shown,
    /// The GPU was reset or powered off: every GL object is gone, and only a
    /// new `Context` will draw again.
    ContextLost,
}

/// An OpenGL ES 2.0 context, current on the thread that made it, with an RGBA
/// surface without depth, stencil or multisampling.
pub struct Context {
    pub gl: Gl,
    driver: &'static Driver,
    display: Ptr,
    config: Ptr,
    context: Ptr,
    /// Null only after a failure to make one.
    surface: Ptr,
    window: Option<Ptr>,
    size: (u32, u32),
}

impl Context {
    /// A context that draws to `window`: an `ANativeWindow` or an `HWND`. On
    /// Android its buffers get `size`, which the system scales to the window.
    ///
    /// `transparent` changes nothing in EGL. The surface always has alpha, and
    /// the window's own format says whether the system blends it, so an opaque
    /// window should be drawn with alpha 1.
    ///
    /// # Safety
    /// `window` must be valid until it is released, replaced, or the context
    /// is dropped.
    pub unsafe fn for_window(
        window: *mut c_void,
        size: (u32, u32),
        transparent: bool,
    ) -> Result<Self, String> {
        let mut context = Self::without_surface()?;
        // SAFETY: the caller's promise.
        unsafe { context.attach_window(window, size, transparent) }?;
        context.gl.init();
        Ok(context)
    }

    pub fn offscreen(size: (u32, u32)) -> Result<Self, String> {
        let mut context = Self::without_surface()?;
        context.connect(None, size)?;
        context.gl.init();
        Ok(context)
    }

    fn without_surface() -> Result<Self, String> {
        let driver = Driver::get()?;
        let egl = &driver.egl;
        // SAFETY: a null display type is the default display, attribute lists
        // end with NONE, and out-pointers have room for what EGL writes.
        unsafe {
            let display = (egl.get_display)(null_mut());
            // Harmless if another user of the display did this already.
            if display.is_null() || (egl.initialize)(display, null_mut(), null_mut()) == 0 {
                return Err(driver.error("eglInitialize"));
            }
            if (egl.bind_api)(OPENGL_ES_API) == 0 {
                return Err(driver.error("eglBindAPI"));
            }
            let config = choose_config(driver, display)?;
            let gl = driver.load_gl()?;
            let attributes = [CONTEXT_CLIENT_VERSION, 2, NONE];
            let context = (egl.create_context)(display, config, null_mut(), attributes.as_ptr());
            if context.is_null() {
                return Err(driver.error("eglCreateContext"));
            }
            Ok(Self {
                gl,
                driver,
                display,
                config,
                context,
                surface: null_mut(),
                window: None,
                size: (0, 0),
            })
        }
    }

    /// Connects to `window` in place of the current surface. All GL objects
    /// stay. After an error there is no surface, and GL calls do nothing until
    /// `attach_window` or `release_window` succeeds.
    ///
    /// # Safety
    /// As for [`Context::for_window`].
    pub unsafe fn attach_window(
        &mut self,
        window: *mut c_void,
        size: (u32, u32),
        _transparent: bool,
    ) -> Result<(), String> {
        self.connect(Some(window), size)
    }

    /// Lets go of the window so that another API can connect to it, and keeps
    /// the context current with all its GL objects.
    pub fn release_window(&mut self) -> Result<(), String> {
        if self.window.is_none() && !self.surface.is_null() {
            return Ok(());
        }
        // A tiny pbuffer, as drivers without EGL_KHR_surfaceless_context can't
        // be current with no surface (and some that claim it get it wrong).
        self.connect(None, (1, 1))
    }

    /// Changes the size of the window's buffers.
    ///
    /// This makes a new EGL surface. A surface should take on a new geometry at
    /// the next swap, but old drivers can't be trusted to, and some keep the
    /// size they saw when it was made.
    pub fn resize_window(&mut self, size: (u32, u32)) -> Result<(), String> {
        if self.window.is_none() {
            return Err("there is no window to resize".into());
        }
        if size == self.size && !self.surface.is_null() {
            return Ok(());
        }
        self.connect(self.window, size)
    }

    /// Replaces the surface with one for `window`, which must be valid, or with
    /// a pbuffer, and makes it current.
    fn connect(&mut self, window: Option<Ptr>, size: (u32, u32)) -> Result<(), String> {
        // First, as a window can only have one surface at a time.
        self.destroy_surface();
        (self.window, self.size) = (window, size);
        let egl = &self.driver.egl;
        if let Some(window) = window {
            self.set_geometry(window)?;
            // SAFETY: `for_window` and `attach_window` have the caller promise
            // that the window is valid; no attributes.
            self.surface =
                unsafe { (egl.create_window)(self.display, self.config, window, null()) };
        } else {
            let side = |v: u32| i32::try_from(v).map_err(|_| "a size over i32::MAX");
            let attributes = [WIDTH, side(size.0)?, HEIGHT, side(size.1)?, NONE];
            // SAFETY: the attributes end with NONE.
            self.surface =
                unsafe { (egl.create_pbuffer)(self.display, self.config, attributes.as_ptr()) };
        }
        if self.surface.is_null() {
            return Err(self.driver.error("making the EGL surface"));
        }
        self.make_current()?;
        if window.is_some() {
            // SAFETY: plain values. It is 1 by default, so failing is harmless.
            unsafe { (egl.swap_interval)(self.display, 1) };
        }
        Ok(())
    }

    #[cfg(target_os = "android")]
    fn set_geometry(&self, window: Ptr) -> Result<(), String> {
        #[link(name = "android")]
        unsafe extern "C" {
            fn ANativeWindow_setBuffersGeometry(
                w: Ptr,
                width: i32,
                height: i32,
                format: i32,
            ) -> i32;
        }
        let format = config_value(self.driver, self.display, self.config, NATIVE_VISUAL_ID);
        let (width, height) = (self.size.0 as i32, self.size.1 as i32);
        // SAFETY: the window is valid (see `connect`).
        match unsafe { ANativeWindow_setBuffersGeometry(window, width, height, format) } {
            0 => Ok(()),
            code => Err(format!("ANativeWindow_setBuffersGeometry failed: {code}")),
        }
    }

    /// Elsewhere the surface follows the window's size.
    #[cfg(not(target_os = "android"))]
    fn set_geometry(&self, _window: Ptr) -> Result<(), String> {
        Ok(())
    }

    /// Makes the context current on this thread, which is cheap if it already
    /// is. Needed after other code may have used EGL here.
    pub fn make_current(&self) -> Result<(), String> {
        self.bind().map_err(|code| failed("eglMakeCurrent", code))
    }

    /// `make_current` with the EGL error as it is.
    fn bind(&self) -> Result<(), i32> {
        let egl = &self.driver.egl;
        if self.surface.is_null() {
            return Err(BAD_SURFACE);
        }
        // SAFETY: our own live handles.
        unsafe {
            let current = (egl.get_current_context)() == self.context
                && (egl.get_current_surface)(DRAW) == self.surface;
            if current
                || (egl.make_current)(self.display, self.surface, self.surface, self.context) != 0
            {
                return Ok(());
            }
            Err((egl.get_error)())
        }
    }

    /// Shows what was drawn (which does nothing off screen). The surface's
    /// contents are undefined afterwards.
    pub fn swap(&mut self) -> Result<Swap, String> {
        let egl = &self.driver.egl;
        let swapped = self.bind().and_then(|()| {
            // SAFETY: our own live handles.
            unsafe {
                match (egl.swap_buffers)(self.display, self.surface) {
                    0 => Err((egl.get_error)()),
                    _ => Ok(()),
                }
            }
        });
        match swapped {
            Ok(()) => Ok(Swap::Shown),
            Err(CONTEXT_LOST) => Ok(Swap::ContextLost),
            Err(code) => Err(failed("showing the frame", code)),
        }
    }

    fn destroy_surface(&mut self) {
        let egl = &self.driver.egl;
        // SAFETY: our own live handles, not used again.
        unsafe {
            // EGL would keep a surface that is still current. If another
            // context is current here, leave that alone.
            if (egl.get_current_context)() == self.context {
                (egl.make_current)(self.display, null_mut(), null_mut(), null_mut());
            }
            if !self.surface.is_null() {
                (egl.destroy_surface)(self.display, self.surface);
                self.surface = null_mut();
            }
        }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        self.destroy_surface();
        // No eglTerminate: Android's UI toolkit shares this display, and unless
        // EGL counts its users, that would end the toolkit's contexts too.
        // SAFETY: our own live context, not used again.
        unsafe { (self.driver.egl.destroy_context)(self.display, self.context) };
    }
}

/// An RGBA8888 config, with the least depth, stencil and samples there is.
fn choose_config(driver: &Driver, display: Ptr) -> Result<Ptr, String> {
    #[rustfmt::skip]
    let attributes = [
        SURFACE_TYPE, WINDOW_BIT | PBUFFER_BIT,
        RENDERABLE_TYPE, OPENGL_ES2_BIT,
        RED_SIZE, 8, GREEN_SIZE, 8, BLUE_SIZE, 8, ALPHA_SIZE, 8,
        NONE,
    ];
    let mut configs = [null_mut(); 128];
    let mut count = 0;
    // SAFETY: the attributes end with NONE, and EGL is told how much room there is.
    let ok = unsafe {
        let room = configs.len() as i32;
        let (attributes, configs) = (attributes.as_ptr(), configs.as_mut_ptr());
        (driver.egl.choose_config)(display, attributes, configs, room, &mut count)
    };
    if ok == 0 {
        return Err(driver.error("eglChooseConfig"));
    }
    let value = |config, attribute| config_value(driver, display, config, attribute);
    // The sizes asked for are minimums, and EGL puts deeper colours first.
    let exact = |config: &Ptr| {
        [RED_SIZE, GREEN_SIZE, BLUE_SIZE, ALPHA_SIZE]
            .iter()
            .all(|&size| value(*config, size) == 8)
    };
    let extras = |config: &Ptr| {
        [DEPTH_SIZE, STENCIL_SIZE, SAMPLES]
            .iter()
            .map(|&size| value(*config, size))
            .sum::<i32>()
    };
    let configs = configs.into_iter().take(count as usize);
    configs
        .filter(exact)
        .min_by_key(extras)
        .ok_or("no RGBA8888 EGL config for OpenGL ES 2".into())
}

fn config_value(driver: &Driver, display: Ptr, config: Ptr, attribute: i32) -> i32 {
    let mut value = 0;
    // SAFETY: a config of this display, and room for the one value.
    unsafe { (driver.egl.get_config)(display, config, attribute, &mut value) };
    value
}

fn failed(what: &str, code: i32) -> String {
    const NAMES: [&str; 15] = [
        "EGL_SUCCESS",
        "EGL_NOT_INITIALIZED",
        "EGL_BAD_ACCESS",
        "EGL_BAD_ALLOC",
        "EGL_BAD_ATTRIBUTE",
        "EGL_BAD_CONFIG",
        "EGL_BAD_CONTEXT",
        "EGL_BAD_CURRENT_SURFACE",
        "EGL_BAD_DISPLAY",
        "EGL_BAD_MATCH",
        "EGL_BAD_NATIVE_PIXMAP",
        "EGL_BAD_NATIVE_WINDOW",
        "EGL_BAD_PARAMETER",
        "EGL_BAD_SURFACE",
        "EGL_CONTEXT_LOST",
    ];
    let name = usize::try_from(code - SUCCESS)
        .ok()
        .and_then(|index| NAMES.get(index));
    match name {
        Some(name) => format!("{what} failed: {name}"),
        None => format!("{what} failed: {code:#x}"),
    }
}

#[cfg(unix)]
mod os {
    use std::ffi::{CStr, c_char, c_int, c_void};

    #[cfg_attr(any(target_os = "android", target_os = "linux"), link(name = "dl"))]
    unsafe extern "C" {
        fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *const c_void;
    }

    pub struct Library(*mut c_void);

    // SAFETY: a handle that any thread may use, and that is never closed.
    unsafe impl Send for Library {}
    // SAFETY: as above.
    unsafe impl Sync for Library {}

    impl Library {
        pub fn symbol(&self, name: &CStr) -> *const c_void {
            // SAFETY: an open library and a name that ends with a NUL.
            unsafe { dlsym(self.0, name.as_ptr()) }
        }
    }

    /// Opens EGL and GLES.
    pub fn open() -> Result<(Library, Library), String> {
        // Desktop systems only have the numbered names without -dev packages.
        Ok((
            load(&[c"libEGL.so", c"libEGL.so.1"])?,
            load(&[c"libGLESv2.so", c"libGLESv2.so.2"])?,
        ))
    }

    fn load(names: &[&CStr]) -> Result<Library, String> {
        // The one flag that has the same value on every system.
        const RTLD_LAZY: c_int = 1;
        for name in names {
            // SAFETY: a system library, by a name that ends with a NUL.
            let library = unsafe { dlopen(name.as_ptr(), RTLD_LAZY) };
            if !library.is_null() {
                return Ok(Library(library));
            }
        }
        Err(format!("can't load {}", names[0].to_string_lossy()))
    }
}

#[cfg(windows)]
mod os {
    use std::ffi::{CStr, c_char, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::{env, io, path};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(path: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *const c_void;
    }

    pub struct Library(*mut c_void);

    // SAFETY: a handle that any thread may use, and that is never closed.
    unsafe impl Send for Library {}
    // SAFETY: as above.
    unsafe impl Sync for Library {}

    impl Library {
        pub fn symbol(&self, name: &CStr) -> *const c_void {
            // SAFETY: an open library and a name that ends with a NUL.
            unsafe { GetProcAddress(self.0, name.as_ptr()) }
        }
    }

    /// Opens EGL and GLES from `RUNE_GLES2_DIR`, or else from the Android
    /// emulator, which comes with ANGLE.
    pub fn open() -> Result<(Library, Library), String> {
        let folder = match env::var_os("RUNE_GLES2_DIR") {
            Some(folder) => PathBuf::from(folder),
            None => {
                let local = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default());
                let emulator = local.join(r"Android\Sdk\emulator\lib64");
                ["gles_angle", "gles_swiftshader"]
                    .map(|name| emulator.join(name))
                    .into_iter()
                    .find(|folder| folder.join("libEGL.dll").exists())
                    .ok_or("no libEGL.dll: set RUNE_GLES2_DIR to a folder with ANGLE")?
            }
        };
        // GLES first: EGL loads it by name, and then gets this one.
        let gles = load(&folder.join("libGLESv2.dll"))?;
        Ok((load(&folder.join("libEGL.dll"))?, gles))
    }

    fn load(file: &Path) -> Result<Library, String> {
        // Looks for other libraries beside this one; needs an absolute path.
        const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 8;
        let error = |error: io::Error| format!("can't load {}: {error}", file.display());
        let path = path::absolute(file).map_err(error)?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: a path that ends with a NUL.
        let library = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                LOAD_WITH_ALTERED_SEARCH_PATH,
            )
        };
        if library.is_null() {
            Err(error(io::Error::last_os_error()))
        } else {
            Ok(Library(library))
        }
    }
}
