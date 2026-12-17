use crate::app::State;
use rune::{Cx, El, TextStyle, col, row, text};

pub const WINDOW_SIZE: (f32, f32) = (480., 360.);

pub fn view(state: &State, cx: &mut Cx<State>) -> El {
    #[cfg(feature = "network")]
    state.update_network(cx.network_status());
    let [top, right, bottom, left] = cx.safe_area();
    let ink = rune::color::hex("#081535").unwrap();
    let label = include_str!("../../i18n/add.en.txt").trim();
    col()
        .w_full()
        .h_full()
        .center()
        .gap(24.)
        .fill(ink)
        .pt(top)
        .pb(bottom.max(cx.keyboard_inset()))
        .pl(left)
        .pr(right)
        .child(
            text(format!("Count · {}", state.value))
                .role("status")
                .font(TextStyle::new(34., 600.))
                .color(rune::color::hex("#ffffff").unwrap()),
        )
        .child(
            row()
                .key("add")
                .role("button")
                .label(label)
                .focusable(true)
                .press_on_return()
                .focus_ring(2., 2., rune::color::hex("#ffffff").unwrap())
                .size(160., 52.)
                .radius(12.)
                .center()
                .fill(rune::color::hex("#95e1cd").unwrap())
                .on_press(State::add)
                .child(text(label).font(TextStyle::new(18., 600.)).color(ink)),
        )
}
