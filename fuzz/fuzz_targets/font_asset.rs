#![no_main]

#[path = "../../tests/cases/font_asset.rs"]
mod case;

libfuzzer_sys::fuzz_target!(|data: &[u8]| case::check(data));
