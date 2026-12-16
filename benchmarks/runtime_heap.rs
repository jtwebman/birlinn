//! Instrument just the calling thread of the reading list, separately from launch timing.
use birlinn_app::{app::State, domain::Filter, ui};
use procwatch::alloc::{Counting, thread_traffic};
use rune::render::cpu_boot::{CpuPainter, Scene, Target, attach_text};
use rune::{Env, Runtime};
use std::hash::{DefaultHasher, Hasher};

#[global_allocator]
static ALLOC: Counting = Counting::system();

fn main() {
    let size = (680, 760);
    let state = State::default();
    assert_eq!(state.library.books.len(), 10_000, "use sample-library");
    let mut rt = Runtime::new(state, ui::view, ui::WINDOW_SIZE, Env::new(false, 1.));
    attach_text(&mut rt.text.atlas);
    let mut painter = CpuPainter::new(1);
    let mut pixels = vec![0; size.0 as usize * size.1 as usize * 4];
    for (label, filter, expected) in [
        ("first", None, 10_000),
        ("read", Some(Filter::Finished), 2_500),
        ("all", Some(Filter::All), 10_000),
        ("unread", Some(Filter::Unread), 7_500),
        ("restore", Some(Filter::All), 10_000),
    ] {
        let before = thread_traffic().unwrap();
        if let Some(filter) = filter {
            rt.update(|s, tx| {
                s.search(filter, tx);
                assert_eq!(s.library.visible.len(), expected);
            });
        }
        rt.frame(1. / 60.);
        let traffic = thread_traffic().unwrap().delta_since(before);
        painter.fill_masks(&mut rt.text.atlas);
        let scene = Scene::new(&rt.instances, &rt.text.atlas, &rt.images, size, [1.; 4]);
        painter
            .paint(&scene, &mut Target::new(&mut pixels, size.0, size.1))
            .expect("CPU painter");
        let mut hash = DefaultHasher::new();
        hash.write(&pixels);
        println!(
            "{label} {} {} {} {:016x}",
            traffic.requests,
            traffic.bytes,
            traffic.dealloc_bytes,
            hash.finish()
        );
    }
}
