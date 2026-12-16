use birlinn::{Provider, Service};
use rune::{App, AppSpec, Cx, El, TextStyle, col, row, text};

// The request and its implementation have no dependency on the UI.
struct CountV1;
impl Service for CountV1 {
    type Request = u32;
    type Response = u32;
    type Error = std::convert::Infallible;
}

#[derive(Default)]
struct Counter(u32);
impl Provider<CountV1> for Counter {
    fn handle(&mut self, amount: u32) -> Result<u32, std::convert::Infallible> {
        self.0 = self.0.saturating_add(amount);
        Ok(self.0)
    }
}

#[derive(Default)]
struct AppState {
    service: Counter,
    value: u32,
}

fn view(state: &AppState, _: &mut Cx<AppState>) -> El {
    let white = rune::color::hex("#ffffff").unwrap();
    col()
        .w_full()
        .h_full()
        .center()
        .gap(24.)
        .fill(rune::color::hex("#081535").unwrap())
        .child(
            text(format!("Count · {}", state.value))
                .font(TextStyle::new(34., 600.))
                .color(white),
        )
        .child(
            row()
                .key("add")
                .role("button")
                .label("Add one")
                .focusable(true)
                .size(160., 52.)
                .radius(12.)
                .center()
                .fill(rune::color::hex("#95e1cd").unwrap())
                .on_press(|s: &mut AppState| {
                    s.value = s.service.handle(1).unwrap();
                })
                .child(
                    text("Add one")
                        .font(TextStyle::new(18., 600.))
                        .color(rune::color::hex("#081535").unwrap()),
                ),
        )
}

fn main() {
    let app = App::new(AppSpec::new(
        "First Birlinn app",
        (480., 360.),
        AppState::default,
        view,
    ));
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    let app = app.cpu_first(rune::CpuFirst::Only);
    app.run();
}

#[test]
fn counts_without_a_window() {
    let mut service = Counter::default();
    assert_eq!(service.handle(1), Ok(1));
    assert_eq!(service.handle(2), Ok(3));
}

#[test]
fn pressing_add_updates_the_counter() {
    let mut ui = rune::Runtime::new(
        AppState::default(),
        view,
        (480., 360.),
        rune::Env::new(false, 1.),
    );
    ui.frame(0.);
    let (x, y) = ui.find("add").expect("Add one button");
    ui.pointer_down(x, y);
    ui.pointer_up(x, y);
    ui.frame(1. / 60.);
    assert_eq!(ui.state.value, 1);
}
