#![cfg(target_arch = "wasm32")]
mod shared;

use birlinn_rune::web;
use shared::Signal;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    let app = shared::app();
    let control = web::element("control")?;
    let status = web::element("status")?;
    let listener = web::on_click(control, app.handle(), Signal::toggle)?;
    let form = web::on_submit(
        web::element("speed")?,
        app.handle(),
        |data| {
            data.get("rate")
                .as_string()?
                .parse::<u8>()
                .ok()
                .filter(|v| (1..=5).contains(v))
        },
        Signal::set_rate,
    )?;
    let app = app.init(move || {
        let update = move |live| {
            // Keep both bindings alive for exactly the lifetime of the app.
            let _ = &form;
            status.set_text_content(Some(if live { "On air" } else { "Paused" }));
            listener
                .element()
                .set_text_content(Some(if live { "Pause" } else { "Resume" }));
        };
        update(true);
        Signal::new(update)
    });
    web::mount(app, "signal")?;
    web::element("apply")?.remove_attribute("disabled")?;
    web::element("control")?.remove_attribute("disabled")
}
