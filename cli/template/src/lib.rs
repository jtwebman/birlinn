pub mod app;
pub mod domain;
pub mod services;
pub mod ui;

rune::android_main!(run);

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen(start))]
pub fn run() {
    let mut spec = rune::AppSpec::new(
        option_env!("BIRLINN_APP_NAME").unwrap_or("First Birlinn app"),
        ui::WINDOW_SIZE,
        app::State::default,
        ui::view,
    );
    spec.setup = Some(app::State::setup);
    spec.poll = Some(|state, _, _| state.poll());
    let app = rune::App::new(spec);
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    let app = app.cpu_first(rune::CpuFirst::Only);
    #[cfg(target_arch = "wasm32")]
    let app = app.canvas_id("birlinn");
    app.run();
}
