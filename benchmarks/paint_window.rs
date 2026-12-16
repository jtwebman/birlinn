//! Time a fixed down-and-back scroll through the live CPU window.
use birlinn_app::{app::State, ui};
use rune::{App, AppSpec, FrameStage, FrameStageEvent, StageBoundary};
use std::cell::{Cell, RefCell};
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

#[derive(Default)]
struct Trace {
    stack: Vec<FrameStage>,
    last: Option<Instant>,
    current: [u64; 7],
    completed: Vec<[u64; 7]>,
}

impl Trace {
    // Rune's commit and layout stages contain other stages. Attribute each interval to
    // the innermost active one so nested text and view work count only once.
    fn event(&mut self, event: &FrameStageEvent) {
        let t = event.at();
        if let Some(last) = self.last.replace(t) {
            if self.stack.contains(&FrameStage::Runtime) {
                let i = match self.stack.last().unwrap() {
                    FrameStage::View => 0,
                    FrameStage::Commit => 1,
                    FrameStage::Layout => 2,
                    FrameStage::Text => 3,
                    FrameStage::Paint => 4,
                    FrameStage::Apply => 5,
                    _ => 6,
                };
                self.current[i] += t.saturating_duration_since(last).as_nanos() as u64;
            }
        }
        match event.boundary() {
            StageBoundary::Begin => self.stack.push(event.stage()),
            StageBoundary::End => assert_eq!(self.stack.pop(), Some(event.stage())),
        }
    }

    fn frame(&mut self, active: bool) {
        let record = std::mem::take(&mut self.current);
        if active {
            self.completed.push(record);
        }
    }

    fn flush(&mut self, px: u32) {
        let filename = std::env::var_os("BIRLINN_RUNTIME_TRACE").unwrap();
        let mut file = std::io::BufWriter::new(
            std::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(filename)
                .unwrap(),
        );
        assert_eq!(self.completed.len(), STEPS as usize);
        for [view, commit, layout, text, paint, apply, other] in self.completed.drain(..) {
            writeln!(
                file,
                "{px} {view} {commit} {layout} {text} {paint} {apply} {other}"
            )
            .unwrap();
        }
        file.flush().unwrap();
    }
}

static REQUEST: AtomicU32 = AtomicU32::new(0);
const STEPS: u32 = 60;
thread_local! {
    static TRACE: RefCell<Trace> = RefCell::new(Trace::default());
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
    let trace = std::env::var_os("BIRLINN_RUNTIME_TRACE").is_some();
    let app = App::new(spec).cpu_first(rune::CpuFirst::Only);
    let app = if trace {
        app.on_frame_stage(|ev| TRACE.with_borrow_mut(|t| t.event(ev)))
    } else {
        app
    };
    app.on_frame_encoded(|frame| {
        if STEP.get() > 0 && frame.outcome() == rune::FrameOutcome::Drawn {
            WORK.with_borrow_mut(|v| {
                v.push((frame.update_ms().unwrap(), frame.encode_ms().unwrap()))
            });
        }
    })
    .on_frame_drawn(move |rt| {
        let now = Instant::now();
        if trace {
            TRACE.with_borrow_mut(|t| t.frame(START.get().is_some()));
        }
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
            if trace {
                TRACE.with_borrow_mut(|t| t.flush(INC.get()));
            }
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
