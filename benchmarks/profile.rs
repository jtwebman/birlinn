//! Alternate desktop entry point for a generated reading-list app.
//! Keep this in sync with cli/template/src/lib.rs. See benchmarks/build.md.
use birlinn_app::{app, ui};
use rune::marks::mark;

fn main() {
    let start = std::time::Instant::now();
    let age = rune::process_age().expect("Windows process creation time");
    rune::marks::record_spans();
    rune::orderly_exit();
    let mut spec = rune::AppSpec::new(
        "Reading list",
        ui::WINDOW_SIZE,
        || {
            mark("sample.state");
            let state = app::State::default();
            mark("sample.state.done");
            state
        },
        |state, cx| {
            mark("sample.view");
            let view = ui::view(state, cx);
            mark("sample.view.done");
            view
        },
    );
    spec.setup = Some(app::State::setup);
    spec.poll = Some(|state, _, _| state.poll());
    rune::App::new(spec).cpu_first(rune::CpuFirst::Only).run();

    // Report only after the window closes so console I/O doesn't delay startup.
    println!("main {:.3}", age.as_secs_f64() * 1000.);
    for (name, at) in rune::marks::marks() {
        let elapsed = age + at.duration_since(start);
        println!("{name} {:.3}", elapsed.as_secs_f64() * 1000.);
    }
}
