//! Opt-in CPU measurements with the same view and event path as the interaction tests.
use super::*;
use std::time::{Duration, Instant};

fn report(name: &str, mut samples: Vec<Duration>) {
    samples.sort_unstable();
    let percentile =
        |p: usize| samples[(samples.len() * p).div_ceil(100) - 1].as_secs_f64() * 1000.;
    println!(
        "{name} (n={}) p50 {:.3} ms, p95 {:.3} ms, max {:.3} ms",
        samples.len(),
        percentile(50),
        percentile(95),
        percentile(100)
    );
}

#[test]
#[ignore = "timing run, use --release --ignored --nocapture"]
fn lab_cpu_baseline() {
    for size in [(390., 844.), (1440., 900.)] {
        println!("{} {}x{} 1x", std::env::consts::OS, size.0, size.1);
        let mut starts = Vec::with_capacity(31);
        for i in 0..=31 {
            let start = Instant::now();
            let mut app = Runtime::new(State::default(), ui::root, size, Env::new(false, 1.));
            app.frame(0.);
            let elapsed = start.elapsed();
            assert!(app.find("grid").is_some());
            if i > 0 {
                starts.push(elapsed);
            }
        }
        report("State + first headless frame", starts);

        let mut app = ui(size.0, size.1);
        tap(&mut app, "grid");
        let (x, y) = app.find("tiles").unwrap();
        let mut scrolls = Vec::with_capacity(300);
        let before = app.state.grid.loaded;
        for _ in 0..300 {
            let start = Instant::now();
            app.wheel(x, y, -32.);
            app.frame(1. / 60.);
            scrolls.push(start.elapsed());
        }
        assert!(app.state.grid.loaded > before, "no new page loaded");
        assert!(app.find("item-0").is_none(), "grid never moved");
        println!("Grid loaded {before} -> {} items", app.state.grid.loaded);
        report("Wheel + headless frame", scrolls);
    }
}
