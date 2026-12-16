use super::*;
use birlinn::{
    grid::VirtualGrid,
    plugins::{Availability, Contract},
};
use birlinn_native::{CameraV1, LocationV1};
use rune::{Align, EnterKeyHint, InputMode, secret_input, text_input};

fn field(
    s: &State,
    key: &'static str,
    input: El,
    mode: InputMode,
    next: Option<&'static str>,
) -> El {
    let mut control = input
        .key(key)
        .label(s.label(key))
        .w_full()
        .radius(12.)
        .px(12.)
        .fill(color(PAPER))
        .border(1., color(FIELD_EDGE))
        .color(color(INK))
        .focus_ring(2., 1., color(FOCUS))
        .input_mode(mode);
    if key == "message" {
        control = control.h(110.).py(10.).max_len(512);
    } else {
        control = control
            .single_line()
            .h(50.)
            .align_y(Align::Center)
            .enter_key_hint(if next.is_some() {
                EnterKeyHint::Next
            } else {
                EnterKeyHint::Done
            })
            .on_submit(move |s: &mut State, tx: &mut Tx| {
                if let Some(id) = next {
                    tx.focus(id, false);
                    tx.scroll_into_view(id);
                } else if key == "draft" {
                    tx.blur();
                } else {
                    s.form.validate(tx);
                }
            });
    }
    let error = s
        .form
        .result
        .filter(|e| e.strip_prefix("invalid_") == Some(key));
    if let Some(id) = error {
        control = control.invalid(true).described_by(id);
    }
    let mut group = col()
        .key(format!("field-{key}"))
        .w_full()
        .gap(7.)
        .child(label(s.label(key), 15., 630., INK))
        .child(control);
    if let Some(error) = error {
        group = group.child(
            label(s.label(error), 15., 600., RED)
                .key(error)
                .role("alert")
                .live_region(rune::LiveRegion::Assertive)
                .w_full()
                .wrap(),
        );
    }
    group
}
fn font() -> TextStyle {
    TextStyle::new(17., 480.)
}

pub(super) fn forms(s: &State, wide: bool) -> El {
    let f = &s.form;
    let email = text_input(&f.email, font())
        .max_len(180)
        .on_edit(|s: &mut State| &mut s.form.email)
        .on_input_change(|s: &mut State, _: &mut Tx| s.form.result = None);
    let quantity = text_input(&f.quantity, font())
        .max_len(3)
        .on_edit(|s: &mut State| &mut s.form.quantity)
        .on_input_change(|s: &mut State, _: &mut Tx| s.form.result = None);
    let secret = secret_input(&f.secret, font())
        .max_len(96)
        .on_secret_edit(|s: &mut State| &mut s.form.secret)
        .on_input_change(|s: &mut State, _: &mut Tx| s.form.result = None);
    let message = text_input(&f.message, font()).on_edit(|s: &mut State| &mut s.form.message);
    let fields = col()
        .w_full()
        .gap(15.)
        .child(field(s, "email", email, InputMode::Email, Some("quantity")))
        .child(field(
            s,
            "quantity",
            quantity,
            InputMode::Numeric,
            Some("secret"),
        ))
        .child(field(s, "secret", secret, InputMode::Text, None));
    let mut rest =
        col()
            .w_full()
            .gap(15.)
            .child(field(s, "message", message, InputMode::Text, None));
    if f.result == Some("valid") {
        rest = rest.child(
            label(s.label("valid"), 15., 600., TEAL)
                .key("valid")
                .role("status")
                .live_region(rune::LiveRegion::Polite)
                .w_full()
                .wrap(),
        );
    }
    rest = rest.child(
        row()
            .w_full()
            .gap(10.)
            .child(action("clear", s.label("clear"), false, |s, tx| {
                s.form = Default::default();
                tx.blur();
            }))
            .child(
                action("submit", s.label("submit"), true, |s, tx| {
                    s.form.validate(tx)
                })
                .grow(1.),
            ),
    );
    col().w_full().child(
        card()
            .child(body(s.label("keyboard")))
            .child(split(wide, fields, rest)),
    )
}

fn probe<C: Contract<Request: Default>>(
    s: &State,
    key: &'static str,
    help: &'static str,
    button: &'static str,
    accept: fn(&mut State, C::Response),
) -> El {
    use Availability::*;
    let status = s.devices.availability::<C>();
    let message = match status {
        #[cfg(feature = "camera")]
        None if key == "camera" => "unsupported",
        #[cfg(feature = "location")]
        None if key == "location" => "unsupported",
        #[cfg(feature = "biometrics")]
        None if key == "biometrics" => "unsupported",
        None => "missing",
        Some(Ready) if key == "location" && s.received_fix => "granted",
        Some(Ready) => "ready",
        Some(Starting) => "waiting",
        Some(PermissionRequired) => "permission",
        Some(PermissionDenied) => "denied",
        Some(Unsupported) => "unsupported",
        Some(MissingHardware) => "hardware",
        Some(SetupRequired) => "setup_required",
        _ => "unavailable",
    };
    let mut panel = card()
        .child(title(s.label(key)))
        .child(body(s.label(help)))
        .child(
            row()
                .items_center()
                .gap(8.)
                .child(dot(if status == Some(Ready) { TEAL } else { DIM }))
                .child(label(s.label(message), 15., 600., DIM).role("status")),
        );
    if !matches!(
        status,
        None | Some(Unsupported | Starting | MissingHardware | SetupRequired)
    ) {
        panel = panel.child(
            action(button, s.label(button), true, move |s, tx| {
                tx.blur();
                if let Some(result) = s
                    .devices
                    .get::<C>()
                    .and_then(|h| h.call(C::Request::default()).ok())
                {
                    accept(s, result);
                    s.failed = None;
                } else {
                    s.failed = Some(key);
                }
            })
            .w_full(),
        );
    }
    if s.failed == Some(key) {
        panel = panel.child(body(s.label("err")));
    }
    panel
}
pub(super) fn device(s: &State, wide: bool) -> El {
    let mut choices = row().w_full().gap(8.).child(
        action("memory", s.label("memory"), !s.file, |s, _| {
            s.storage(false)
        })
        .checked(!s.file)
        .grow(1.),
    );
    if checks::directory().is_some() {
        choices = choices.child(
            action("file", s.label("file"), s.file, |s, _| s.storage(true))
                .checked(s.file)
                .grow(1.),
        );
    }
    let draft = text_input(&s.draft, font())
        .max_len(256)
        .on_edit(|s: &mut State| &mut s.draft)
        .on_input_change(|s: &mut State, _: &mut Tx| s.notice = None);
    let mut store = card()
        .child(title(s.label("note")))
        .child(body(s.label("storage_help")))
        .child(choices)
        .child(field(s, "draft", draft, InputMode::Text, None))
        .child(
            row()
                .gap(8.)
                .w_full()
                .child(
                    action("save", s.label("save"), true, |s, tx| {
                        tx.blur();
                        s.note(Note::Save(s.draft.text.clone()));
                    })
                    .grow(1.),
                )
                .child(
                    action("read", s.label("read"), false, |s, tx| {
                        tx.blur();
                        s.note(Note::Read);
                    })
                    .grow(1.),
                )
                .child(
                    action("copy", s.label("copy"), false, |s, tx| {
                        tx.copy(s.draft.text.clone());
                        s.notice = Some("copied");
                    })
                    .grow(1.),
                ),
        );
    if let Some(message) = s.notice {
        store = store.child(body(s.label(message)).role("status"));
    }
    let sensors = col()
        .w_full()
        .gap(14.)
        .child(probe::<CameraV1>(
            s,
            "camera",
            "preview_help",
            "preview",
            |_, _| {},
        ))
        .child(probe::<LocationV1>(
            s,
            "location",
            "fix_help",
            "fix",
            |s, rx| {
                s.received_fix = false;
                s.fix = Some(rx);
            },
        ));
    #[cfg(feature = "biometrics")]
    let sensors = sensors.child(probe::<birlinn_native::BiometricsV1>(
        s,
        "biometrics",
        "auth_help",
        "authenticate",
        |s, rx| {
            s.requests.auth = Some(rx);
            s.requests.result = Some("waiting");
        },
    ));
    #[cfg(any(
        feature = "network",
        feature = "files",
        feature = "photos",
        feature = "sharing",
        feature = "notifications",
        feature = "secure-storage",
        feature = "biometrics"
    ))]
    let store = col()
        .gap(14.)
        .w_full()
        .child(store)
        .child(integrations::panel(s));
    split(wide, sensors, store)
}

pub(super) fn grid(s: &State, width: f32) -> El {
    let grid = VirtualGrid::auto_fill(width, 116., 10., s.grid.loaded);
    let count = grid.columns();
    let size = (grid.cell_width(), 88.);
    let selected = s
        .grid
        .selected
        .map(|i| s.lang.messages().integer(i as i64 + 1))
        .unwrap_or_else(|| s.label("none").into());
    let loaded = format!(
        "{}  {} / {}",
        s.label("items"),
        s.lang.messages().integer(s.grid.loaded as i64),
        s.lang.messages().integer(TOTAL as i64)
    );
    let subtitle = format!(
        "{}  {}     {}  {}",
        s.label("columns"),
        count,
        s.label("selected"),
        selected
    );
    let list = col()
        .w_full()
        .gap(10.)
        .virtual_grid(
            s.grid.loaded,
            size,
            |_: &State, i| format!("item-{i}").into(),
            move |s: &State, i| {
                let active = s.grid.selected == Some(i);
                let number = s.lang.messages().integer(i as i64 + 1);
                col()
                    .size(size.0, size.1)
                    .radius(15.)
                    .center()
                    .gap(6.)
                    .role("button")
                    .label(number.clone())
                    .checked(active)
                    .focusable(true)
                    .press_on_return()
                    .focus_ring(2., 1., color(FOCUS))
                    .fill(color(if active { TEAL } else { WHITE }))
                    .border(1., color(if active { MINT } else { LINE }))
                    .hover_fill(color(if active { TEAL } else { LIGHT }))
                    .on_press(move |s: &mut State| s.grid.selected = Some(i))
                    .child(label(number, 22., 660., if active { WHITE } else { INK }))
                    .child(el().size(28., 4.).radius(2.).fill(color(if active {
                        MINT
                    } else {
                        ["#8AD1BC", "#F6BD8B", "#95B5E6", "#B9ACE2"][i % 4]
                    })))
            },
        )
        .virtual_grid_cols(count)
        .virtual_rows_version((count, s.grid.selected, s.lang.info().rtl()))
        .virtual_rows_append_only()
        .on_visible_rows(|s: &mut State, range| s.grid.load(range));
    col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .gap(14.)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.)
                .child(
                    col()
                        .gap(4.)
                        .grow(1.)
                        .min_w(0.)
                        .child(label(loaded, 17., 660., TEAL).w_full().wrap())
                        .child(body(&subtitle)),
                )
                .child(action("reset", s.label("reset"), false, |s, tx| {
                    s.grid = Grid::new();
                    tx.instant();
                    tx.scroll_to("tiles", 0., 0.);
                })),
        )
        .child(
            col()
                .key("tiles")
                .w_full()
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec::default())
                .a11y_clip()
                .child(list),
        )
}
