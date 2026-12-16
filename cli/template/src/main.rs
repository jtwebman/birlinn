//! First Birlinn app starts here on desktop and iOS.
// The hot patcher rewrites the running binary's functions. Compile the shared
// entry point into that binary during development so the view can be patched.
#[cfg(all(feature = "hot", not(test)))]
include!("lib.rs");

#[cfg(any(not(feature = "hot"), test))]
use birlinn_app::run;

fn main() {
    run();
}
