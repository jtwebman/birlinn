#[path = "cases/grid_pager.rs"]
mod grid_pager;
#[path = "cases/reading_list.rs"]
mod reading_list;

#[test]
fn stale_book_events_are_ignored() {
    reading_list::check(&[16]); // first ID after the eight sample books
    reading_list::check(&[254]);
}

#[test]
fn grid_boundaries_and_late_completions() {
    for mut seed in [[0; 56], [255; 56]] {
        for value in [0., f32::NAN, f32::INFINITY, f32::MAX, f32::MIN_POSITIVE] {
            seed[..4].copy_from_slice(&value.to_le_bytes());
            seed[8..12].copy_from_slice(&f32::MIN_POSITIVE.to_le_bytes());
            seed[16..20].copy_from_slice(&0f32.to_le_bytes());
            let mut input = seed.to_vec();
            input.extend([5, 1, 4, 2, 5, 2, 4, 3, 0, 5, 0, 5, 3]);
            grid_pager::check(&input);
        }
    }
}

#[path = "cases/font_asset.rs"]
mod font_asset;

#[cfg(feature = "plugins")]
#[path = "cases/plugins.rs"]
mod plugins;

#[cfg(feature = "plugins")]
#[test]
fn all_three_plugin_dependency_graphs() {
    for mask in 0..512u16 {
        plugins::check(&[mask as u8, (mask >> 3) as u8, (mask >> 6) as u8]);
    }
}

#[test]
fn replay_boundaries_without_a_fuzz_toolchain() {
    let mut seed = 0x6356_27bd_u32;
    for _ in 0..512 {
        let mut input = [0; 120];
        for b in &mut input {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            *b = seed as u8;
        }
        grid_pager::check(&input);
        reading_list::check(&input);
        font_asset::check(&input);
    }
}
