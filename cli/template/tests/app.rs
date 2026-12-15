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
