use super::*;
use rune::{Env, Key, KeyEvent, Runtime};

mod accessibility;
#[cfg(not(debug_assertions))]
mod performance;

fn ui(w: f32, h: f32) -> Runtime<State> {
    let mut state = State::default();
    state.lang.select("en");
    state.rerun();
    let mut ui = Runtime::new(state, ui::root, (w, h), Env::new(false, 1.));
    ui.frame(0.);
    ui
}
fn settle(ui: &mut Runtime<State>) {
    for _ in 0..12 {
        ui.frame(1. / 60.);
    }
}
fn tap(ui: &mut Runtime<State>, key: &str) {
    let (x, y) = ui.find(key).unwrap_or_else(|| panic!("missing {key}"));
    ui.pointer_down(x, y);
    ui.pointer_up(x, y);
    settle(ui);
}
fn key(ui: &mut Runtime<State>, key: Key) {
    ui.key(KeyEvent {
        key,
        mods: Default::default(),
    });
    settle(ui);
}

#[test]
fn checks_and_direction_switch_on_small_and_large_screens() {
    for (w, h) in [(340., 640.), (1140., 780.)] {
        let mut ui = ui(w, h);
        let en = ui.find("checks").unwrap().0;
        tap(&mut ui, "language");
        assert!(ui.state.lang.info().rtl());
        assert!(ui.find("checks").unwrap().0 > en);
        tap(&mut ui, "rerun");
        assert!(ui.state.report.tests.iter().all(|(_, ok)| *ok));
        tap(&mut ui, "devices");
        assert!(ui.find("preview").is_none() && ui.find("fix").is_none());
    }
}

#[test]
fn submit_moves_focus_validates_and_clears_secrets() {
    let mut ui = ui(412., 900.);
    tap(&mut ui, "forms");
    tap(&mut ui, "submit");
    assert_eq!(ui.state.form.result, Some("invalid_email"));
    key(&mut ui, Key::Text("test@example.org".into()));
    key(&mut ui, Key::Enter);
    key(&mut ui, Key::Text("8".into()));
    assert_eq!(ui.state.form.quantity.text, "8");
    key(&mut ui, Key::Enter);
    key(&mut ui, Key::Text("sample".into()));
    assert!(!ui.state.form.secret.is_empty());
    key(&mut ui, Key::Enter);
    assert!(ui.state.form.secret.is_empty());
    assert_eq!(ui.state.form.result, Some("valid"));
    tap(&mut ui, "clear");
    assert!(ui.state.form.email.text.is_empty());
}

#[test]
fn desktop_tab_and_shift_tab_and_leave_form() {
    let mut ui = ui(1180., 860.);
    tap(&mut ui, "forms");
    tap(&mut ui, "email");
    key(&mut ui, Key::Tab);
    key(&mut ui, Key::Text("5".into()));
    assert_eq!(ui.state.form.quantity.text, "5");
    let mut shift_tab = KeyEvent {
        key: Key::Tab,
        mods: Default::default(),
    };
    shift_tab.mods.shift = true;
    ui.key(shift_tab);
    settle(&mut ui);
    key(&mut ui, Key::Text("a".into()));
    assert_eq!(ui.state.form.email.text, "a");
    tap(&mut ui, "secret");
    key(&mut ui, Key::Text("sample".into()));
    assert!(!ui.state.form.secret.is_empty());
    tap(&mut ui, "grid");
    assert!(ui.state.form.secret.is_empty());
}

#[test]
fn grid_scrolls_and_resets() {
    let mut ui = ui(1100., 800.);
    tap(&mut ui, "grid");
    let (x, y) = ui.find("tiles").unwrap();
    tap(&mut ui, "item-0");
    assert_eq!(ui.state.grid.selected, Some(0));
    for _ in 0..16 {
        ui.wheel(x, y, -300.);
        settle(&mut ui);
    }
    assert!(ui.state.grid.loaded > PAGE);
    tap(&mut ui, "reset");
    assert_eq!(ui.state.grid.loaded, PAGE);
    assert!(ui.find("item-0").is_some());
    assert_eq!(ui.state.grid.selected, None);
}

#[test]
fn paging_stops_at_ten_thousand_items() {
    let mut grid = Grid::new();
    for i in 1..TOTAL / PAGE {
        assert_eq!(grid.loaded, i * PAGE);
        assert!(grid.load(grid.loaded - 2..grid.loaded));
    }
    assert_eq!(grid.loaded, TOTAL);
    assert!(!grid.load(TOTAL - 2..TOTAL));
}

#[test]
fn local_and_external_providers_are_independent() {
    let temp = std::env::temp_dir().join(format!(
        "birlinn-lab-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&temp).unwrap();
    let mem = Memory::default();
    let services = |file| mem.services(file, Some(temp.clone())).unwrap();
    let call = |file, request| {
        services(file)
            .get::<NoteV1>()
            .unwrap()
            .call(request)
            .unwrap()
    };
    assert_eq!(call(true, Note::Read), None);
    call(false, Note::Save("memory".into()));
    call(true, Note::Save("مرحبًا".into()));
    assert_eq!(call(false, Note::Read).as_deref(), Some("memory"));
    assert_eq!(call(true, Note::Read).as_deref(), Some("مرحبًا"));
    std::fs::remove_file(temp.join("note.txt")).unwrap();
    std::fs::remove_dir(temp).unwrap();
}

#[cfg(feature = "device-tests")]
#[test]
fn device_controls_use_only_public_registrations() {
    let mut app = ui(1180., 1400.);
    app.state.setup(Arc::new(|| {}));
    tap(&mut app, "devices");
    for name in ["pick_file", "pick_photo", "notify", "vault"] {
        assert!(app.find(name).is_some(), "missing {name}");
    }
    assert!(app.state.requests.result.is_none());
    assert!(app.state.requests.auth.is_none());
    assert!(app.state.requests.notification.is_none());
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    assert!(app.find("share_sample").is_none());
}

#[test]
fn biometric_cancellation_cannot_confirm_identity() {
    let mut state = State::default();
    let (tx, rx) = std::sync::mpsc::channel();
    state.requests.auth = Some(rx);
    assert!(!state.poll_requests());
    drop(tx);
    assert!(state.poll_requests());
    assert_eq!(state.requests.result, Some("incomplete"));
    let (tx, rx) = std::sync::mpsc::channel();
    state.requests.auth = Some(rx);
    tx.send(()).unwrap();
    assert!(state.poll_requests());
    assert_eq!(state.requests.result, Some("matched"));
    assert!(state.requests.auth.is_none());
}

#[cfg(feature = "biometrics")]
#[test]
fn biometric_prompt_waits_for_setup_and_tracks_status_changes() {
    use birlinn::{
        Provider,
        plugins::{Availability, Plugin},
    };
    use birlinn_native::BiometricsV1;

    struct Biometric;
    impl Provider<BiometricsV1> for Biometric {
        fn handle(&mut self, _: ()) -> Result<std::sync::mpsc::Receiver<()>, &'static str> {
            panic!("rendering must not start an authentication request")
        }
    }
    let (send, recv) = std::sync::mpsc::channel();
    let mut registry = Registry::new();
    registry.register(Plugin::new::<BiometricsV1, _>("fake", move |ctx| {
        ctx.status().set(Availability::SetupRequired);
        send.send(ctx.status()).unwrap();
        Ok(Biometric)
    }));
    let mut state = State {
        page: Page::Device,
        devices: registry.start().unwrap(),
        ..Default::default()
    };
    state.lang.select("en");
    let status = recv.recv().unwrap();
    let mut app = Runtime::new(state, ui::root, (1160., 1440.), Env::new(false, 1.));
    app.frame(0.);
    assert!(app.find("authenticate").is_none());
    status.set(Availability::Ready);
    app.invalidate();
    app.frame(1. / 60.);
    assert!(app.find("authenticate").is_some());
    status.set(Availability::MissingHardware);
    app.invalidate();
    app.frame(1. / 60.);
    assert!(app.find("authenticate").is_none());
}
