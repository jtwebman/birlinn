use rune::{App, AppSpec, Color, Cx, El, TextStyle, Tx, col, el, row, text};

/// One view and one action shared by a desktop icon and an HTML button.
#[derive(Default)]
pub struct Signal {
    live: bool,
    station: rune::TextEdit,
    rate: u8,
    changed: Option<Box<dyn FnMut(bool)>>,
}

impl Signal {
    pub fn new(changed: impl FnMut(bool) + 'static) -> Self {
        Self {
            live: true,
            station: rune::TextEdit::new("North Channel"),
            rate: 1,
            changed: Some(Box::new(changed)),
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn set_rate(&mut self, rate: u8, _: &mut Tx) {
        self.rate = rate.clamp(1, 5);
    }

    pub fn toggle(&mut self, _: &mut Tx) {
        self.live = !self.live;
        if let Some(changed) = &mut self.changed {
            changed(self.live);
        }
    }
}

pub fn app() -> App<Signal> {
    let mut spec = AppSpec::new("Birlinn Signal", (550., 300.), Signal::default, view);
    spec.min_size = Some((284., 300.));
    let app = App::new(spec);
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    let app = app.cpu_first(rune::CpuFirst::Only);
    app
}

fn color(value: &str) -> Color {
    rune::color::hex(value).unwrap()
}

fn label(value: &str, size: f32, ink: Color) -> El {
    text(value.to_owned())
        .font(TextStyle::new(size, 600.))
        .color(ink)
}

fn view(s: &Signal, cx: &mut Cx<Signal>) -> El {
    let paper = color("#F4F5EA");
    let base = color("#081535");
    let accent = color(if s.live { "#95E1CD" } else { "#FFBA80" });
    let width = cx.layout_size("signal").map_or(300., |[w, _]| w);
    let bars = ((width - 48.) / 8.).clamp(10., 96.) as u32;
    // Wake only while playing, and respect the system motion preference.
    let phase = if s.live && !cx.is_reduced_motion() {
        let now = cx.unix_ms();
        cx.wake_at_unix(now + 40);
        (now % 4000) as f32 * std::f32::consts::TAU * s.rate as f32 / 4000.
    } else {
        0.
    };
    let mut wave = row().h(100.).items_center().gap(4.).a11y_hidden();
    for i in 0..bars {
        let x = i as f32 / bars as f32;
        let envelope = 0.5 + 0.5 * (x * 18. - 2.2 - phase).sin();
        let level = 0.25 + 0.75 * (i as f32 * 2.4 + phase).sin().abs();
        let height = if s.live {
            8. + 84. * envelope * level
        } else {
            4.
        };
        wave = wave.child(el().w(4.).h(height).radius(2.).fill(accent));
    }
    let button = if s.live {
        "Pause signal"
    } else {
        "Resume signal"
    };
    let panel = col()
        .key("signal")
        .w_full()
        .h(300.)
        .center()
        .gap(12.)
        .fill(base)
        .child(
            row()
                .items_center()
                .gap(10.)
                .child(el().size(10., 10.).radius(5.).fill(accent))
                .child(label(if s.live { "On air" } else { "Paused" }, 16., paper))
                .child(label(&format!("{}×", s.rate), 14., accent)),
        )
        .child(
            row()
                .items_center()
                .gap(8.)
                .child(label("Station", 14., accent))
                .child(
                    rune::text_input(&s.station, TextStyle::new(16., 500.))
                        .key("station")
                        .label("Station name")
                        .single_line()
                        .max_len(32)
                        .w(178.)
                        .h(40.)
                        .px(10.)
                        .radius(9.)
                        .color(paper)
                        .align_y(rune::Align::Center)
                        .fill(color("#035344"))
                        .on_edit(|s: &mut Signal| &mut s.station),
                ),
        )
        .child(wave)
        .child(
            row()
                .key("toggle")
                .role("button")
                .label(button)
                .focusable(true)
                .size(174., 48.)
                .radius(24.)
                .center()
                .fill(paper)
                .hover_fill(accent)
                .on_press(Signal::toggle)
                .child(label(button, 16., base)),
        );
    #[cfg(target_arch = "wasm32")]
    return panel;
    #[cfg(not(target_arch = "wasm32"))]
    col().w_full().h_full().center().fill(base).child(panel)
}
