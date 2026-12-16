use birlinn_app::{app::State, ui::view};

#[test]
fn increments_without_a_window() {
    let mut app = State::default();
    app.add();
    app.add();
    assert_eq!(app.value, 2);
}
#[test]
fn button_dispatches_an_action() {
    let mut ui = rune::Runtime::new(
        State::default(),
        view,
        (390., 844.),
        rune::Env::new(false, 1.),
    );
    ui.frame(0.);
    let (x, y) = ui.find("add").unwrap();
    ui.pointer_down(x, y);
    ui.pointer_up(x, y);
    ui.frame(1. / 60.);
    assert_eq!(ui.state.value, 1);
}

#[cfg(feature = "network")]
#[test]
fn network_provider_reports_the_most_recent_path() {
    use birlinn_native::{Network, NetworkV1};
    let mut state = State::default();
    state.setup(std::sync::Arc::new(|| {}));
    state.update_network(rune::NetworkStatus::OFFLINE);
    let monitor = state.devices.as_ref().unwrap().get::<NetworkV1>().unwrap();
    assert!(monitor.call(Network::Read).unwrap().is_offline());
}
