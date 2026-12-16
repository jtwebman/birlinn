#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]
// The hot patcher rewrites the running binary's functions. Compile the shared
// entry point into that binary during development so the view can be patched.
#[cfg(all(feature = "hot", not(test)))]
include!("lib.rs");

#[cfg(any(not(feature = "hot"), test))]
use birlinn_lab_app::run;

fn main() {
    run();
}
