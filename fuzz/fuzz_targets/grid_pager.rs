#![no_main]

#[path = "../../tests/cases/grid_pager.rs"]
mod case;

libfuzzer_sys::fuzz_target!(|data: &[u8]| case::check(data));
