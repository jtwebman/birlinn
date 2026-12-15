fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Debug builds of the graphics backend can exhaust the Windows main stack
    // while initializing a real surface. Restrict this to the executable.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let flag = if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            "/STACK:16777216"
        } else {
            "-Wl,--stack,16777216"
        };
        println!("cargo:rustc-link-arg-bins={flag}");
    }
}
