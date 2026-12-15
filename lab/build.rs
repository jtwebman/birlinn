use std::path::{Path, PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=i18n");
    rune_i18n::codegen::generate(
        Path::new("i18n"),
        &PathBuf::from(std::env::var_os("OUT_DIR").unwrap()),
    )
    .unwrap();
}
