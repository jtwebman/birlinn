// A consumer of the same public Birlinn APIs available to any app.
mod app;
mod checks;
mod domain;
mod services;
#[cfg(test)]
mod tests;
mod ui;
use app::{Page, State};
use birlinn::plugins::{Registry, Services};
use birlinn_rune::i18n::{Key, Localization};
use checks::{Memory, Report};
#[cfg(test)]
use domain::PAGE;
use domain::{Grid, TOTAL};
use lab_contracts::{Note, NoteV1};
use rune::{SecretInput, TextEdit, Tx};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

mod data {
    include!(concat!(env!("OUT_DIR"), "/i18n.rs"));
}

const ICON: &[u8] = include_bytes!("../../assets/birlinn.png");
rune::android_main!(run);
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen(start))]
pub fn run() {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = rune::set_app_icon(ICON);
    let mut spec = rune::AppSpec::new("Birlinn Lab", (1140., 780.), State::default, ui::root);
    spec.min_size = Some((330., 420.));
    spec.setup = Some(State::setup);
    spec.poll = Some(|s, _, _| {
        let changed = s.changed.swap(false, Ordering::AcqRel) | s.poll_requests();
        if let Some(rx) = &s.fix {
            match rx.try_recv() {
                Ok(_) => {
                    s.received_fix = true;
                    s.fix = None;
                    return true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => s.fix = None,
                Err(_) => {}
            }
        }
        changed
    });
    spec.on_key = Some(|s, key, tx| {
        if matches!(key.key, rune::Key::Escape) && matches!(s.page, Page::Device | Page::Forms) {
            tx.blur();
            return true;
        }
        false
    });
    #[cfg(feature = "tooling")]
    {
        spec.scenes = &[
            ("forms", |s| s.page = Page::Forms),
            ("device", |s| s.page = Page::Device),
            ("grid", |s| s.page = Page::Grid),
            ("arabic", State::language),
        ];
    }
    let app = rune::App::new(spec);
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    let app = app.cpu_first(rune::CpuFirst::Only);
    #[cfg(target_arch = "wasm32")]
    let app = app.canvas_id("birlinn");
    app.run();
}
