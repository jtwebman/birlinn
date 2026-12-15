#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]
fn main() {
    birlinn_lab_app::run()
}
