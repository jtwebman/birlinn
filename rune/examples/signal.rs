#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod shared;

use birlinn::plugins::Registry;
use birlinn_rune::tray::{NativeTray, Request, TrayEvent, TrayIcon, TrayItem, TraySpec, TrayV1};
use shared::Signal;

fn menu(live: bool) -> Vec<TrayItem> {
    vec![
        TrayItem::action("open", "Show Signal"),
        TrayItem::check("toggle", "On air", live),
        TrayItem::Separator,
        TrayItem::action("quit", "Quit Signal"),
    ]
}

fn icon() -> TrayIcon {
    #[cfg(target_os = "macos")]
    return TrayIcon::from_png(include_bytes!("../../assets/template.png"))
        .expect("menu bar template")
        .template(true);

    #[cfg(not(target_os = "macos"))]
    TrayIcon::from_png(include_bytes!("../../assets/tray.png"))
        .expect("tray icon")
        .with_representation(
            TrayIcon::from_png(include_bytes!("../../assets/tray-small.png"))
                .expect("small tray icon"),
        )
}

fn main() {
    if let Err(error) = rune::set_app_icon(include_bytes!("../../assets/birlinn.png").to_vec()) {
        eprintln!("{error}");
    }
    let app = shared::app();
    let window = app.handle();
    let mut registry = Registry::new();
    registry.register(NativeTray::plugin(move |event| match event {
        TrayEvent::Activate { token: Some(token) } => window.activate(token),
        TrayEvent::Activate { token: None } => window.open(),
        TrayEvent::Menu(id) => match id.as_str() {
            "open" => window.open(),
            "toggle" => window.update(Signal::toggle),
            "quit" => window.quit(),
            _ => (),
        },
        _ => (),
    }));
    let services = registry.start().expect("valid tray registration");
    let tray = move || services.get::<TrayV1>().expect("registered tray");
    let spec = TraySpec::new("dev.birlinn.signal", "Birlinn Signal", icon())
        .tooltip("Birlinn Signal")
        .menu(menu(true))
        .menu_on_primary_click(cfg!(target_os = "macos"));
    // Always keep the window usable, including on desktops without a tray.
    let state = match tray().call(Request::Install(spec)) {
        Ok(status) => {
            eprintln!("Tray host state {status:?}");
            Signal::new(move |live| {
                if let Err(error) = tray().call(Request::SetMenu(menu(live))) {
                    eprintln!("{error}");
                }
            })
        }
        Err(error) => {
            eprintln!("Continuing without an icon. {error}");
            Signal::new(|_| {})
        }
    };
    app.init(move || state).run();
}
