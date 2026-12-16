// Disposable rune-window test module addition. See build.md for the procwatch dependency.

#[global_allocator]
static TRACK: procwatch::alloc::Counting = procwatch::alloc::Counting::system();

#[test]
fn measure_layout_cache() {
    let hkl = LayoutCache::current_layout().hkl;
    let mut times = Vec::with_capacity(51);
    let mut live = Vec::with_capacity(51);
    for _ in 0..51 {
        let before = procwatch::alloc::live_bytes().unwrap();
        let start = std::time::Instant::now();
        let value = LayoutCache::prepare_layout(hkl);
        times.push(start.elapsed().as_micros());
        live.push(procwatch::alloc::live_bytes().unwrap() - before);
        drop(value);
    }
    live.sort();
    times.sort();
    let layout = LayoutCache::prepare_layout(hkl);
    let mut all = Vec::new();
    for (modifier, map) in &layout.keys {
        for (key, value) in map {
            all.push(format!("{} {key:?} {value:?}", modifier.bits()));
        }
    }
    for (i, map) in [&layout.numlock_off_keys, &layout.numlock_on_keys]
        .iter()
        .enumerate()
    {
        for (key, value) in *map {
            all.push(format!("num {i} {key} {value:?}"));
        }
    }
    all.sort();
    let path = std::env::var("PROFILE_OUTPUT").unwrap();
    std::fs::write(path, all.join("\n")).unwrap();
    println!(
        "slots={} plain={} all={} altgr={} live_bytes={} median_us={} range={}..{}",
        layout.keys.values().map(|k| k.capacity()).sum::<usize>(),
        layout.keys[&WindowsModifiers::empty()].len(),
        all.len(),
        layout.has_alt_graph,
        live[25],
        times[25],
        times[0],
        times[50]
    );
}
