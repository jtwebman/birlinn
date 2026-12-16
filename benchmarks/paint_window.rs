//! Time a fixed down-and-back scroll through the live CPU window.
use birlinn_app::{app::State, ui};
use rune::{App, AppSpec};
use std::cell::{Cell, RefCell};
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

static REQUEST: AtomicU32 = AtomicU32::new(0);
const STEPS: u32 = 60;
thread_local! {
    static WAKE: RefCell<Option<rune::Waker>> = const { RefCell::new(None) };
    static STEP: Cell<u32> = const { Cell::new(0) };
    static INC: Cell<u32> = const { Cell::new(0) };
    static START: Cell<Option<Instant>> = const { Cell::new(None) };
    static WORK: RefCell<Vec<(f64, f64)>> = const { RefCell::new(Vec::new()) };
    static SAMPLES: RefCell<Vec<(Instant, u128, f64)>> = const { RefCell::new(Vec::new()) };
}

fn setup(state: &mut State, wake: rune::Waker) {
    state.setup(wake.clone());
    WAKE.set(Some(wake.clone()));
    println!("ready {}", state.library.books.len());
    std::io::stdout().flush().unwrap();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(px) = line.parse::<u32>() else { return };
            REQUEST.store(px, Ordering::Release);
            wake();
        }
    });
}

fn main() {
    let mut spec = AppSpec::new("Reading list", ui::WINDOW_SIZE, State::default, ui::view);
    spec.setup = Some(setup);
    spec.poll = Some(|state, _, tx| {
        let px = REQUEST.swap(0, Ordering::Acquire);
        if px != 0 {
            STEP.set(1);
            INC.set(px);
            SAMPLES.with_borrow_mut(Vec::clear);
            WORK.with_borrow_mut(Vec::clear);
        }
        let step = STEP.get();
        if step > 0 && START.get().is_none() {
            let offset = step.min(STEPS - step) * INC.get();
            START.set(Some(Instant::now()));
            tx.scroll_to_instant("books", 0., offset as f32);
        }
        state.poll()
    });
    App::new(spec)
        .cpu_first(rune::CpuFirst::Only)
        .on_frame_encoded(|frame| {
            if STEP.get() > 0 && frame.outcome() == rune::FrameOutcome::Drawn {
                WORK.with_borrow_mut(|v| {
                    v.push((frame.update_ms().unwrap(), frame.encode_ms().unwrap()))
                });
            }
        })
        .on_frame_drawn(|rt| {
            let now = Instant::now();
            let Some(start) = START.take() else { return };
            let y = rt.scroll_offset_f64("books").unwrap().1;
            assert!(rt.gpu_resource_usage().is_none());
            SAMPLES.with_borrow_mut(|v| {
                v.push((now, now.duration_since(start).as_nanos(), y));
                if STEP.get() < STEPS {
                    STEP.set(STEP.get() + 1);
                    WAKE.with_borrow(|wake| wake.as_ref().unwrap()());
                    return;
                }
                STEP.set(0);
                print!("top");
                WORK.with_borrow(|work| {
                    assert_eq!(work.len(), v.len());
                    for ((t, ns, y), (update, encode)) in v.iter().zip(work) {
                        print!(
                            " {}:{ns}:{y}:{update}:{encode}",
                            t.duration_since(v[0].0).as_nanos()
                        );
                    }
                });
                println!();
                std::io::stdout().flush().unwrap();
            });
        })
        .run();
}
