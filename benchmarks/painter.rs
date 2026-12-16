//! Headless exercise of the same reading list and Rune's retained CPU painter.
use birlinn_app::{app::State, ui};
use rune::render::cpu_boot::{CpuPainter, Scene, Target, attach_text};
use rune::{Env, Runtime};
use std::hash::{DefaultHasher, Hasher};
use std::time::Instant;

fn main() {
    let args: Vec<usize> = std::env::args()
        .skip(1)
        .map(|s| s.parse().unwrap())
        .collect();
    let [threads, w, h, increment, count, verify] = args[..] else {
        panic!("threads width height step frames verify")
    };
    assert!((1..=12).contains(&threads) && count >= 10);
    let size = (w as u32, h as u32);
    let start = Instant::now();
    let state = State::default();
    assert_eq!(
        state.library.books.len(),
        10_000,
        "build with --features sample-library"
    );
    let mut rt = Runtime::new(state, ui::view, (w as f32, h as f32), Env::new(false, 1.0));
    attach_text(&mut rt.text.atlas);
    let mut painter = CpuPainter::new(threads);
    let mut pixels = vec![0u8; w * h * 4];
    let mut hash = DefaultHasher::new();
    let mut paint = Vec::with_capacity(count);
    let mut whole = Vec::with_capacity(count);
    let mut peak = 0.;
    let mut first = 0;
    for frame in 0..=count {
        let step = frame.min(count - frame);
        let y = (step * increment) as f64;
        let before = Instant::now();
        if frame != 0 {
            // Only the scroll offset changes. Let Rune decide when to rebuild the view.
            rt.update_if(|_, tx| {
                tx.scroll_to_instant("books", 0., y as f32);
                false
            });
        }
        rt.frame(1. / 60.);
        let offset = rt.scroll_offset_f64("books").expect("no list").1;
        assert!((offset - y).abs() < 0.6, "scroll mismatch {offset} {y}");
        if offset > peak {
            peak = offset;
        }
        let drawing = Instant::now();
        painter.fill_masks(&mut rt.text.atlas);
        let scene = Scene::new(
            &rt.instances,
            &rt.text.atlas,
            &rt.images,
            size,
            [1., 1., 1., 1.],
        );
        let painted = painter
            .paint(&scene, &mut Target::new(&mut pixels, size.0, size.1))
            .expect("CPU painter");
        let ns = drawing.elapsed().as_nanos();
        let total = before.elapsed().as_nanos();
        if frame == 0 {
            first = start.elapsed().as_nanos();
            assert!(painted.dirty_tiles > 0 && pixels.chunks_exact(4).any(|p| p[0] != p[2]));
        } else {
            paint.push(ns);
            whole.push(total);
        }
        if verify != 0 || frame == 0 || frame == count / 2 || frame == count {
            hash.write(&pixels);
        }
    }
    paint.sort_unstable();
    whole.sort_unstable();
    let p95 = (count * 95).div_ceil(100) - 1;
    println!(
        "trial {first} {} {} {} {} {} {peak} {:016x}",
        paint[count / 2],
        paint[p95],
        whole[count / 2],
        whole[p95],
        whole.iter().filter(|n| **n > 16_666_667).count(),
        hash.finish()
    );
}
