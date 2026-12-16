//! Alternate Windows reading-list entry point for benchmarks/motion_windows.py.
use birlinn_app::{app::State, ui};
use rune::{App, AppSpec, Cx, El, FrameOutcome, Tx, el};
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

struct Run {
    start: Instant,
    scroll_first: bool,
}

static RUN: OnceLock<Run> = OnceLock::new();

#[derive(Clone, Copy)]
enum Phase {
    Idle,
    Scroll(f32),
    Animate(f32),
    Done,
}

impl Run {
    fn phase(&self) -> Phase {
        let elapsed = self.start.elapsed().as_secs_f32();
        let t = elapsed % 7.;
        match (elapsed / 7.) as u32 {
            0 => Phase::Idle,
            1 | 2 if (elapsed < 14.) == self.scroll_first => Phase::Scroll(t),
            1 | 2 => Phase::Animate(t),
            _ => Phase::Done,
        }
    }
}

fn setup(state: &mut State, wake: rune::Waker) {
    state.setup(wake.clone());
    std::thread::spawn(move || {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).unwrap();
        let scroll_first = match line.trim() {
            "scroll" => true,
            "animate" => false,
            _ => return,
        };
        RUN.get_or_init(|| Run {
            start: Instant::now(),
            scroll_first,
        });
        println!("ready");
        std::io::stdout().flush().unwrap();
        wake();
    });
}

fn poll(state: &mut State, tx: &mut Tx) -> bool {
    thread_local! {
        static ANIMATING: Cell<bool> = const { Cell::new(false) };
    }
    let changed = state.poll();
    let Some(run) = RUN.get() else { return changed };
    match run.phase() {
        Phase::Idle => {
            tx.wake_after(Duration::from_secs(7).saturating_sub(run.start.elapsed()));
            changed
        }
        Phase::Scroll(t) => {
            tx.wake_after(Duration::ZERO);
            let clear_indicator = ANIMATING.replace(false);
            if clear_indicator {
                tx.instant();
            }
            tx.scroll_to_instant("books", 0., t * 1600.);
            changed || clear_indicator
        }
        Phase::Animate(_) => {
            tx.wake_after(Duration::ZERO);
            tx.instant();
            if !ANIMATING.replace(true) {
                tx.scroll_to_instant("books", 0., 0.);
            }
            true
        }
        Phase::Done => changed,
    }
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let page = ui::view(state, cx);
    if let Some(Phase::Animate(t)) = RUN.get().map(Run::phase) {
        // A progress indicator traverses the header once a second.
        let x = 300. - 280. * (t * std::f32::consts::PI).cos();
        page.child(
            el().key("indicator")
                .absolute(x, 5.)
                .size(80., 6.)
                .radius(3.)
                .fill(rune::color::hex("#07594F").unwrap()),
        )
    } else {
        page
    }
}

fn main() {
    rune::orderly_exit();
    let mut spec = AppSpec::new("Reading list", ui::WINDOW_SIZE, State::default, view);
    spec.setup = Some(setup);
    spec.poll = Some(|state, _, tx| poll(state, tx));
    thread_local! {
        static FRAMES: RefCell<Vec<(f64, f64, f32)>> = RefCell::new(Vec::with_capacity(2048));
        static NO_DRAW: RefCell<Vec<(f64, FrameOutcome)>> = const { RefCell::new(Vec::new()) };
    }
    App::new(spec)
        .cpu_first(rune::CpuFirst::Only)
        .on_frame_drawn(|rt| {
            let Some(run) = RUN.get() else { return };
            let t = run.start.elapsed().as_secs_f64();
            let y = rt.scroll_offset_f64("books").map_or(-1., |(_, y)| y);
            let x = rt.presented("indicator").map_or(-1., |(rect, _)| rect[0]);
            FRAMES.with_borrow_mut(|frames| frames.push((t, y, x)));
        })
        .on_frame_encoded(|frame| {
            if let Some(run) = RUN.get()
                && frame.outcome() != FrameOutcome::Drawn
            {
                NO_DRAW.with_borrow_mut(|events| {
                    events.push((run.start.elapsed().as_secs_f64(), frame.outcome()))
                });
            }
        })
        .run();

    let gpu = rune::marks::marks()
        .iter()
        .any(|(k, _)| *k == "gpu.window.handed");
    println!("handoff {gpu}");
    FRAMES.with_borrow(|frames| {
        for (t, y, x) in frames {
            println!("frame {t:.6} {y:.2} {x:.2}");
        }
    });
    NO_DRAW.with_borrow(|events| {
        for (t, outcome) in events {
            println!("{outcome:?} {t:.6}");
        }
    });
}
