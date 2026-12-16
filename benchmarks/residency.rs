//! Alternate reading-list entry point for benchmarks/residency_windows.py.
use birlinn_app::{app::State, domain::Book, ui};
use rune::{App, AppSpec};
use std::cell::Cell;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static START: AtomicBool = AtomicBool::new(false);
const STEPS: u32 = 150;
thread_local! {
    static STEP: Cell<u32> = const { Cell::new(0) };
    static PEAK: Cell<f64> = const { Cell::new(0.) };
}

fn setup(state: &mut State, wake: rune::Waker) {
    state.setup(wake.clone());
    let library = &state.library;
    let data_bytes = library.books.capacity() * size_of::<Book>()
        + library.visible.capacity() * size_of::<usize>();
    println!("ready {} {data_bytes}", library.books.len());
    std::io::stdout().flush().unwrap();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            if line.as_deref().ok() != Some("scroll") {
                break;
            }
            START.store(true, Ordering::Release);
            wake();
        }
    });
}

fn main() {
    rune::render::set_residency_tracking(true);
    let mut spec = AppSpec::new("Reading list", ui::WINDOW_SIZE, State::default, ui::view);
    spec.setup = Some(setup);
    spec.poll = Some(|state, _, tx| {
        if START.swap(false, Ordering::Acquire) {
            STEP.set(1);
            PEAK.set(0.);
        }
        let step = STEP.get();
        if (1..=STEPS).contains(&step) {
            let offset = step.min(STEPS - step) as f32 * 160.;
            tx.scroll_to_instant("books", 0., offset);
            STEP.set(step + 1);
            if step < STEPS {
                tx.wake_after(Duration::ZERO);
            }
        }
        state.poll()
    });
    App::new(spec)
        .cpu_first(rune::CpuFirst::Only)
        .on_frame_drawn(|rt| {
            if STEP.get() == 0 {
                return;
            }
            let y = rt.scroll_offset_f64("books").unwrap().1;
            PEAK.set(PEAK.get().max(y));
            if STEP.get() <= STEPS || y.abs() > 0.5 {
                return;
            }
            STEP.set(0);
            let cpu = rt.residency_snapshot().cpu_heap_totals();
            let (textures, buffers) = match rt.gpu_resource_usage() {
                Some(gpu) => (gpu.texture_totals().bytes, gpu.buffer_totals().bytes),
                None => (0, 0),
            };
            println!(
                "top {} {} {} {textures} {buffers}",
                PEAK.get(),
                cpu.allocated_bytes,
                cpu.used_bytes
            );
            std::io::stdout().flush().unwrap();
        })
        .run();
}
