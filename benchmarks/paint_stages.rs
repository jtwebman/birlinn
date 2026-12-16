//! Headless exercise of the same reading list and Rune's retained CPU painter.
use birlinn_app::{app::State, ui};
use rune::render::cpu_boot::{CpuPainter, Scene, Target, attach_text};
use rune::{Env, Runtime};
use std::hash::{DefaultHasher, Hasher};
use std::time::Instant;

fn main() {
    let args: Vec<usize> = std::env::args()
        .skip(1)
        .map(|arg| arg.parse().unwrap())
        .collect();
    let [threads, width, height, increment, count, verify] = args[..] else {
        panic!("threads width height step frames verify (step 0 alternates viewport sizes)")
    };
    assert!((1..=12).contains(&threads) && count >= 10 && count % 2 == 0);
    let mut hash = DefaultHasher::new();
    let mut pixels = vec![0u8; width * height * 4];
    let mut records = Vec::with_capacity(count + 1);
    let started = Instant::now();
    let mut rt = Runtime::new(
        State::default(),
        ui::view,
        (width as f32, height as f32),
        Env::new(false, 1.0),
    );
    attach_text(&mut rt.text.atlas);
    let mut painter = CpuPainter::new(threads);
    for i in 0..=count {
        let (w, h) = if increment == 0 && i % 2 == 1 {
            (width * 7 / 8, height * 7 / 8)
        } else {
            (width, height)
        };
        let size = (w as u32, h as u32);
        let y = (i.min(count - i) * increment) as f32;
        let before = if i == 0 { started } else { Instant::now() };
        if i != 0 {
            if increment == 0 {
                rt.set_viewport((w as f32, h as f32), 1.);
            } else {
                // The view reads no changed app state. Match the live poll's scroll-only request.
                rt.update_if(|_, tx| {
                    tx.scroll_to_instant("books", 0., y);
                    false
                });
            }
        }
        rt.frame(1. / 60.);
        let masks = Instant::now();
        painter.fill_masks(&mut rt.text.atlas);
        let raster = Instant::now();
        let scene = Scene::new(
            &rt.instances,
            &rt.text.atlas,
            &rt.images,
            size,
            [1., 1., 1., 1.],
        );
        let view = &mut pixels[..w * h * 4];
        let p = painter
            .paint(&scene, &mut Target::new(view, size.0, size.1))
            .expect("CPU paint");
        let total = before.elapsed().as_nanos();
        assert!((rt.scroll_offset_f64("books").unwrap().1 - y as f64).abs() < 0.6);
        if i == 0 || increment == 0 {
            assert_eq!(p.dirty_tiles, p.tiles, "resize must repaint every tile");
        }
        if verify != 0 || i == 0 || i == count / 2 || i == count {
            assert!(view.chunks_exact(4).any(|p| p[0] != p[2]));
            hash.write(view);
        }
        records.push([
            total,
            (masks - before).as_nanos(),
            (raster - masks).as_nanos(),
            p.report.bin_ns as u128,
            p.hash_ns.saturating_sub(p.plan_ns + p.move_ns) as u128,
            p.plan_ns as u128,
            p.move_ns as u128,
            p.report.raster_ns as u128,
            p.dirty_tiles as u128,
            p.tiles as u128,
            p.report.binned as u128,
            rt.instances.len() as u128,
        ]);
    }
    println!("work {:016x}", hash.finish());
    for record in records {
        for n in record {
            print!("{n} ");
        }
        println!();
    }
}
