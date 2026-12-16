use super::*;
use rune::{Color, Cx, El, Icon, ScrollSpec, TextStyle, col, el, icon, row, text};
#[cfg(any(
    feature = "network",
    feature = "files",
    feature = "photos",
    feature = "sharing",
    feature = "notifications",
    feature = "secure-storage",
    feature = "biometrics"
))]
mod integrations;
mod panels;

#[cfg(test)]
mod contrast;

const INK: &str = "#0C1E38";
const NAVY: &str = "#081535";
const MINT: &str = "#95E1CD";
const TEAL: &str = "#035344";
const DIM: &str = "#516478";
const LIGHT: &str = "#E4F2EE";
const PAPER: &str = "#F2F6F6";
const WHITE: &str = "#FFFFFF";
const LINE: &str = "#D6E2E2";
const RED: &str = "#992F2A";
const FOCUS: &str = "#1554BF";
const FIELD_EDGE: &str = "#657D89";

static PULSE: Icon = Icon {
    name: "lab-checks",
    view: 24.,
    body: r#"<path d="M2 12H7L10 4L14 20L17 12H22" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
static KEYS: Icon = Icon {
    name: "lab-forms",
    view: 24.,
    body: r#"<rect x="2" y="5" width="20" height="14" rx="3" stroke="currentColor" stroke-width="1.8"/><path d="M6 10H7M11.5 10H12.5M17 10H18M8 14H16" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};
static PHONE: Icon = Icon {
    name: "lab-phone",
    view: 24.,
    body: r#"<rect x="5.5" y="2" width="13" height="20" rx="3" stroke="currentColor" stroke-width="1.8"/><path d="M11 18.5H13" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};
static TILES: Icon = Icon {
    name: "lab-grid",
    view: 24.,
    body: r#"<path d="M4 4H10V10H4ZM14 4H20V10H14ZM4 14H10V20H4ZM14 14H20V20H14Z" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/>"#,
};
const PAGES: [(Page, &str, &Icon); 4] = [
    (Page::Checks, "checks", &PULSE),
    (Page::Forms, "forms", &KEYS),
    (Page::Device, "devices", &PHONE),
    (Page::Grid, "grid", &TILES),
];

fn color(value: &str) -> Color {
    rune::color::hex(value).unwrap()
}
fn label(t: impl Into<String>, size: f32, weight: f32, ink: &str) -> El {
    text(t.into())
        .font(TextStyle::new(size, weight))
        .color(color(ink))
}
fn title(name: &str) -> El {
    label(name, 19., 690., INK)
        .role("heading")
        .level(2)
        .w_full()
        .wrap()
}
fn body(name: &str) -> El {
    label(name, 15., 460., DIM).w_full().wrap()
}
fn space() -> El {
    el().grow(1.)
}
fn dot(tint: &str) -> El {
    el().size(8., 8.).radius(4.).fill(color(tint))
}
fn card() -> El {
    col()
        .w_full()
        .padding(18.)
        .gap(14.)
        .radius(19.)
        .fill(color(WHITE))
        .border(1., color(LINE))
}
fn split(wide: bool, first: El, second: El) -> El {
    if wide {
        row()
            .w_full()
            .gap(18.)
            .child(first.w(0.).grow(1.))
            .child(second.w(0.).grow(1.))
    } else {
        col().w_full().gap(14.).child(first).child(second)
    }
}
fn action(
    key: &'static str,
    name: &'static str,
    primary: bool,
    f: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    row()
        .key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .h(48.)
        .px(14.)
        .center()
        .radius(13.)
        .fill(color(if primary { TEAL } else { LIGHT }))
        .hover_fill(color(if primary { "#086D5D" } else { "#C9E8DF" }))
        .focus_ring(2., 2., color(FOCUS))
        .on_press(f)
        .child(label(name, 15., 660., if primary { WHITE } else { TEAL }))
}

fn brand(s: &State) -> El {
    row()
        .items_center()
        .gap(10.)
        .child(el().size(39., 39.).pixels(&s.mark))
        .child(label("Birlinn Lab", 20., 720., WHITE))
}
fn language(s: &State) -> El {
    action("language", s.label("switch"), false, |s, _| s.language())
        .fill(color(MINT))
        .focus_ring(2., 2., color(WHITE))
}
fn navigation(s: &State, rail: bool) -> El {
    let mut nav = if rail {
        col().gap(7.).w_full()
    } else {
        row().w_full().gap(4.).px(8.).py(7.).fill(color(NAVY))
    };
    for (page, id, glyph) in PAGES {
        let selected = s.page == page;
        let fg = if selected { NAVY } else { "#DAE6F4" };
        let tab = if rail {
            row().w_full().h(52.).items_center().gap(14.).px(15.)
        } else {
            col().center().gap(3.).w(0.).grow(1.).h(56.)
        };
        let name = s.label(id);
        let tab = tab
            .key(id)
            .role("button")
            .checked(selected)
            .label(name)
            .focusable(true)
            .press_on_return()
            .focus_ring(2., 1., color(WHITE))
            .radius(13.)
            .fill(color(if selected { MINT } else { NAVY }))
            .hover_fill(color(if selected { MINT } else { "#203857" }))
            .on_press(move |s: &mut State, tx: &mut Tx| s.switch(page, tx))
            .child(icon(glyph, 22.).color(color(fg)))
            .child(label(name, if rail { 16. } else { 13. }, 640., fg));
        nav = nav.child(tab);
    }
    nav
}

pub(super) fn root(s: &State, cx: &mut Cx<State>) -> El {
    #[cfg(feature = "network")]
    if let Some(h) = s.devices.get::<birlinn_native::NetworkV1>() {
        let _ = h.call(birlinn_native::Network::Update(cx.network_status()));
    }
    let (width, height) = cx.window_size();
    let [top, right, bottom, left] = cx.safe_area();
    let keyboard = cx.keyboard_inset();
    let inset = if cx.keyboard_resizes_viewport() {
        bottom
    } else {
        bottom.max(keyboard)
    };
    let w = width - left - right;
    let rail = w >= 850. && height - top - inset >= 448.;
    let rail_width = if rail { 226. } else { 0. };
    let pad = if w >= 760. { 28. } else { 16. };
    let usable = w - rail_width - 2. * pad;
    let wide = usable >= 665.;
    let mut layout = col()
        .w_full()
        .h_full()
        .pt(top)
        .pl(left)
        .pr(right)
        .pb(inset)
        .fill(color(NAVY));
    if !rail && keyboard < 1. {
        layout = layout.child(
            row()
                .w_full()
                .items_center()
                .px(pad)
                .py(9.)
                .child(brand(s))
                .child(space())
                .child(language(s)),
        );
    }
    let heading = s.label(match s.page {
        Page::Checks => "headline",
        Page::Forms => "input",
        Page::Device => "native",
        Page::Grid => "scroll",
    });
    let mut main = col()
        .min_w(0.)
        .grow(1.)
        .h_full()
        .px(pad)
        .pt(if rail { 30. } else { 16. })
        .gap(16.)
        .fill(color(PAPER));
    if keyboard < 1. {
        main = main.child(
            row()
                .w_full()
                .items_center()
                .gap(8.)
                .child(
                    label(heading, if rail { 33. } else { 26. }, 740., INK)
                        .role("heading")
                        .level(1)
                        .grow(1.)
                        .min_w(0.)
                        .wrap(),
                )
                .child(if rail {
                    row()
                        .gap(8.)
                        .items_center()
                        .child(dot("#13856D"))
                        .child(label(std::env::consts::OS, 15., 600., TEAL))
                } else {
                    el()
                }),
        );
    } else {
        main = main.child(action("dismiss", s.label("dismiss"), false, |_, tx| tx.blur()).w_full());
    }
    if s.page == Page::Grid {
        main = main.child(panels::grid(s, usable));
    } else {
        let content = match s.page {
            Page::Checks => summary(s, width, height, wide),
            Page::Forms => panels::forms(s, wide),
            Page::Device => panels::device(s, wide),
            Page::Grid => unreachable!(),
        };
        main = main.child(
            col()
                .key("body")
                .w_full()
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec::default())
                .a11y_clip()
                .child(content.pb(30.)),
        );
    }
    let mut center = row().w_full().grow(1.).min_h(0.);
    if rail {
        center = center.child(
            col()
                .w(rail_width)
                .h_full()
                .px(18.)
                .py(28.)
                .gap(30.)
                .child(brand(s))
                .child(navigation(s, true))
                .child(space())
                .child(language(s).w_full()),
        );
    }
    layout = layout.child(center.child(main));
    if !rail && keyboard < 1. {
        layout = layout.child(navigation(s, false));
    }
    s.lang.root(layout)
}

fn summary(s: &State, w: f32, h: f32, wide: bool) -> El {
    let passed = s.report.tests.iter().filter(|(_, ok)| *ok).count();
    let success = passed == s.report.tests.len();
    let strong = if success { MINT } else { "#FFBCA9" };
    let mut hero = col()
        .gap(16.)
        .padding(20.)
        .w_full()
        .radius(20.)
        .fill(color(if success { TEAL } else { "#60271E" }));
    let mut bars = row().gap(6.).w_full().a11y_hidden();
    for (_, ok) in s.report.tests {
        bars = bars.child(el().grow(1.).h(6.).radius(3.).fill(color(if ok {
            MINT
        } else {
            "#FF987B"
        })));
    }
    hero = hero
        .child(
            row()
                .w_full()
                .items_center()
                .gap(10.)
                .child(icon(&PULSE, 28.).color(color(strong)))
                .child(
                    label(
                        s.label(if success { "passed" } else { "failed" }),
                        21.,
                        690.,
                        WHITE,
                    )
                    .grow(1.)
                    .min_w(0.)
                    .wrap(),
                )
                .child(label(
                    format!("{passed} / {}", s.report.tests.len()),
                    16.,
                    650.,
                    strong,
                )),
        )
        .child(bars)
        .child(
            action("rerun", s.label("run"), false, |s, _| s.rerun())
                .focus_ring(2., 2., color(WHITE))
                .w_full(),
        );
    let mut tests = card().child(title(s.label("auto")));
    for (name, ok) in s.report.tests {
        tests = tests.child(
            row()
                .w_full()
                .gap(10.)
                .items_center()
                .child(dot(if ok { "#13856D" } else { RED }))
                .child(
                    label(s.label(name), 15., 520., INK)
                        .grow(1.)
                        .min_w(0.)
                        .wrap(),
                )
                .child(label(
                    s.label(if ok { "ok" } else { "fail" }),
                    14.,
                    650.,
                    if ok { TEAL } else { RED },
                )),
        );
    }
    let mut info = card().child(title(s.label("details")));
    for (name, value) in [
        ("os", std::env::consts::OS.to_owned()),
        ("screen", format!("\u{2066}{w:.0} × {h:.0}\u{2069}")),
        (
            "providers",
            s.lang
                .messages()
                .integer((s.notes.providers().count() + s.devices.providers().count()) as i64),
        ),
        ("date", s.report.date.clone()),
        ("money", s.report.currency.clone()),
    ] {
        info = info.child(
            row()
                .w_full()
                .gap(8.)
                .items_center()
                .child(
                    label(s.label(name), 15., 490., DIM)
                        .grow(1.)
                        .min_w(0.)
                        .wrap(),
                )
                .child(label(value, 15., 640., INK)),
        );
    }
    let mut manual = card().child(title(s.label("manual")));
    for ((page, _, glyph), name) in
        PAGES
            .into_iter()
            .skip(1)
            .zip(["open_forms", "open_devices", "open_grid"])
    {
        manual = manual.child(
            row()
                .w_full()
                .key(name)
                .role("button")
                .label(s.label(name))
                .focusable(true)
                .press_on_return()
                .focus_ring(2., 2., color(FOCUS))
                .min_h(50.)
                .py(9.)
                .px(12.)
                .items_center()
                .gap(12.)
                .radius(12.)
                .fill(color(PAPER))
                .hover_fill(color(LIGHT))
                .on_press(move |s: &mut State, tx: &mut Tx| s.switch(page, tx))
                .child(icon(glyph, 21.).color(color(TEAL)))
                .child(
                    label(s.label(name), 15., 580., INK)
                        .grow(1.)
                        .min_w(0.)
                        .wrap(),
                ),
        );
    }
    split(
        wide,
        col().gap(16.).w_full().child(hero).child(tests),
        col().gap(16.).w_full().child(info).child(manual),
    )
}
