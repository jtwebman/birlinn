//! One native window and a single label, with the reading list's Cargo features.
use rune::{App, AppSpec, CpuFirst, Cx, El, col, text};

fn view(_: &(), _: &mut Cx<()>) -> El {
    col()
        .w_full()
        .h_full()
        .child(text("Reading list").key("title"))
}

fn main() {
    let spec = AppSpec::new("currentbooks", (680.0, 760.0), || (), view);
    App::new(spec).cpu_first(CpuFirst::Only).run();
}
