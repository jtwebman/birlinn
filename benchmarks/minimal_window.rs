//! The same single label for desktop binaries and an Android cdylib.
use rune::{App, AppSpec, Cx, El, col, text};

#[cfg(target_os = "android")]
rune::android_main!(main);

fn view(_: &(), _cx: &mut Cx<()>) -> El {
    let content = col().w_full().h_full();
    #[cfg(target_os = "android")]
    let content = {
        let [top, _, _, left] = _cx.safe_area();
        content.pt(top + 16.).pl(left + 16.)
    };
    content.child(text("Reading list").key("title"))
}

fn main() {
    let spec = AppSpec::new("currentbooks", (680.0, 760.0), || (), view);
    let app = App::new(spec);
    #[cfg(not(target_os = "android"))]
    let app = app.cpu_first(rune::CpuFirst::Only);
    app.run();
}
