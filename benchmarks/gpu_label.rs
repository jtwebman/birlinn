//! One label using the entry point shared by Rune's full and flat desktop runtimes.
use rune::{AppSpec, Cx, El, col, text};

fn view(_: &(), _: &mut Cx<()>) -> El {
    col()
        .w_full()
        .h_full()
        .child(text("Reading list").key("title"))
}

fn main() {
    rune::run(AppSpec::new("currentbooks", (680.0, 760.0), || (), view));
}
