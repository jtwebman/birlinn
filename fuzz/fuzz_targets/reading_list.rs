#![no_main]

#[path = "../../tests/cases/reading_list.rs"]
mod case;

libfuzzer_sys::fuzz_target!(|data: &[u8]| case::check(data));
