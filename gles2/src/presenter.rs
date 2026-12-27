//! The hook into Rune: draws its frames into a window.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use rune_cpu_boot::{CpuPainter, FramePresenter, PresentFrame, Target};

use crate::egl::{Context, Swap};
use crate::gl::{Gl, c};
use crate::render::{Renderer, Unsupported};
use crate::textures::texture;

/// Draw with OpenGL ES 2.0 wherever Rune would otherwise draw with the CPU. Call it before the
/// app's window opens. Returns false if something else is installed.
pub fn install() -> bool {
    rune_cpu_boot::install_presenter(|| Box::new(Presenter::default()))
}

/// For frames with something the GPU can't draw: the CPU paints them, and the GPU shows them.
struct Canvas {
    painter: CpuPainter,
    pixels: Vec<u8>,
    texture: u32,
    size: (u32, u32),
}

impl Canvas {
    fn new(gl: &Gl) -> Self {
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4));
        Self {
            painter: CpuPainter::new(threads),
            pixels: Vec::new(),
            texture: texture(gl),
            size: (0, 0),
        }
    }

    fn paint(&mut self, gl: &Gl, frame: &PresentFrame<'_>) -> Result<bool, String> {
        let (w, h) = frame.size;
        let fresh = self.size != frame.size;
        if fresh {
            self.pixels.clear();
            self.pixels.resize(w as usize * h as usize * 4, 0);
            self.painter.forget();
            self.size = frame.size;
        }
        let scene = frame.scene.with_cpu_effects(false).degraded(true);
        let painted = self
            .painter
            .paint(&scene, &mut Target::new(&mut self.pixels, w, h))
            .map_err(|why| format!("the CPU can't paint the frame either ({})", why.name()))?;
        gl.bind_texture(self.texture);
        if fresh {
            gl.tex_image(c::RGBA, w, h, Some(&self.pixels));
            return Ok(true);
        }
        // ES 2.0 can't take part of a row out of a wider picture, so whole rows go.
        let rows = painted
            .rects
            .iter()
            .fold(None, |rows: Option<(u32, u32)>, r| {
                let (top, end) = (r[1], (r[1] + r[3]).min(h));
                Some(rows.map_or((top, end), |(a, b)| (a.min(top), b.max(end))))
            });
        let Some((top, end)) = rows.filter(|(a, b)| b > a) else {
            return Ok(false);
        };
        let row = w as usize * 4;
        gl.tex_sub_image(
            c::RGBA,
            0,
            top,
            w,
            end - top,
            &self.pixels[row * top as usize..row * end as usize],
        );
        Ok(true)
    }
}

#[derive(Default)]
struct Presenter {
    // Before the context, which has to outlive what it made.
    canvas: Option<Canvas>,
    renderer: Option<Renderer>,
    context: Option<Context>,
    size: (u32, u32),
    /// Nothing is on screen yet, or the CPU painted what is.
    stale: bool,
    told: Option<Unsupported>,
    /// Whether to log how long each frame takes.
    log: Option<bool>,
    /// When the last frame was done, and how long this thread had been running by then.
    last: Option<(Instant, Duration)>,
}

/// `adb shell setprop debug.rune.gles2 1`, before the app starts, turns the log on.
#[cfg(target_os = "android")]
fn timing() -> bool {
    let mut value = [0u8; libc::PROP_VALUE_MAX as usize];
    // SAFETY: the name ends in a zero, and the value has the room that the call asks for.
    unsafe { libc::__system_property_get(c"debug.rune.gles2".as_ptr(), value.as_mut_ptr().cast()) };
    value[0] == b'1'
}

#[cfg(not(target_os = "android"))]
fn timing() -> bool {
    std::env::var_os("RUNE_GLES2_TIMES").is_some()
}

/// How long this thread has been running, not counting when it waited.
#[cfg(target_os = "android")]
fn busy() -> Duration {
    // SAFETY: all zeros is a valid time, and the call only writes to it.
    let time = unsafe {
        let mut time: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut time);
        time
    };
    Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
}

#[cfg(not(target_os = "android"))]
fn busy() -> Duration {
    Duration::ZERO
}

impl Presenter {
    fn draw(&mut self, frame: &PresentFrame<'_>) -> Result<bool, String> {
        let (Some(context), Some(renderer)) = (&mut self.context, &mut self.renderer) else {
            return Err("no window".into());
        };
        context.make_current()?;
        let log = *self.log.get_or_insert_with(timing);
        // What Rune and the app did since the last frame.
        let since = if log {
            self.last
                .map(|(at, ran)| (at.elapsed(), busy().saturating_sub(ran)))
        } else {
            None
        };
        if self.size != frame.size {
            context.resize_window(frame.size)?;
            self.size = frame.size;
            self.stale = true;
        }
        if self.stale {
            renderer.forget();
        }
        let shown = match renderer.draw(&context.gl, frame)? {
            Ok(drawn) => {
                // Forget the picture, so that a later one doesn't build on an old frame.
                if let Some(canvas) = &mut self.canvas {
                    canvas.painter.forget();
                }
                drawn
            }
            Err(why) => {
                if self.told != Some(why) {
                    self.told = Some(why);
                    eprintln!("rune-gles2: the CPU paints this frame, for {}", why.0);
                }
                let canvas = self.canvas.get_or_insert_with(|| Canvas::new(&context.gl));
                let changed = canvas.paint(&context.gl, frame)?;
                if changed || self.stale {
                    renderer.picture(&context.gl, canvas.texture, frame.size)?;
                }
                changed || self.stale
            }
        };
        if !shown {
            return Ok(false);
        }
        let drawn = Instant::now();
        let swapped = context.swap()?;
        if log {
            let ms = |d: Duration| d.as_secs_f32() * 1000.0;
            let [textures, shapes, send] = renderer.times.map(ms);
            let (gap, app) = since.unwrap_or_default();
            eprintln!(
                "rune-gles2: app busy {:.1} of {:.1}, textures {textures:.1} shapes {shapes:.1} send {send:.1} swap {:.1} ms, {} calls, {} painted, {} KB",
                ms(app),
                ms(gap),
                ms(drawn.elapsed()),
                renderer.calls,
                renderer.painted,
                renderer.sent / 1024
            );
            self.last = Some((Instant::now(), busy()));
        }
        match swapped {
            Swap::Shown => {
                self.stale = false;
                Ok(true)
            }
            Swap::ContextLost => Err("the GPU lost its context".into()),
        }
    }
}

impl FramePresenter for Presenter {
    unsafe fn attach(
        &mut self,
        window: *mut c_void,
        size: (u32, u32),
        transparent: bool,
    ) -> Result<(), String> {
        (self.size, self.stale) = (size, true);
        if let Some(context) = &mut self.context {
            // SAFETY: the caller keeps the window alive until `detach`.
            return unsafe { context.attach_window(window, size, transparent) };
        }
        // SAFETY: as above.
        let context = unsafe { Context::for_window(window, size, transparent)? };
        eprintln!(
            "rune-gles2: {} ({})",
            context.gl.get_string(c::RENDERER),
            context.gl.get_string(c::VERSION)
        );
        self.renderer = Some(Renderer::new(&context.gl));
        self.context = Some(context);
        Ok(())
    }

    fn resize(&mut self, _size: (u32, u32)) {
        // `draw` compares with the size of the frame it gets.
    }

    fn detach(&mut self) {
        if let Some(context) = &mut self.context
            && let Err(why) = context.release_window()
        {
            eprintln!("rune-gles2: {why}");
            (self.canvas, self.renderer, self.context) = (None, None, None);
        }
    }

    fn present(&mut self, frame: &PresentFrame<'_>) -> Result<bool, String> {
        self.draw(frame)
    }

    fn trim(&mut self) {
        let (Some(context), Some(renderer)) = (&self.context, &mut self.renderer) else {
            return;
        };
        if context.make_current().is_ok() {
            renderer.delete(&context.gl);
            if let Some(canvas) = self.canvas.take() {
                context.gl.delete_texture(canvas.texture);
            }
            self.stale = true;
        }
    }
}
