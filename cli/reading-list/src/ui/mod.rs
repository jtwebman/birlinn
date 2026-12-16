use crate::{app::State, domain::Filter};
use rune::{Align, Color, Cx, El, ScrollSpec, TextStyle, Tx, col, el, row, text, text_input};

pub const WINDOW_SIZE: (f32, f32) = (680., 760.);
const INK: &str = "#112F39";
const TEAL: &str = "#07594F";
const MUTED: &str = "#536872";
const PAPER: &str = "#F8FAF9";
const COVERS: [&str; 4] = ["#1B645B", "#934839", "#344B79", "#6E426D"];

fn color(s: &str) -> Color {
    rune::color::hex(s).unwrap()
}
fn label(s: impl Into<String>, size: f32, weight: f32, ink: &str) -> El {
    text(s.into())
        .font(TextStyle::new(size, weight))
        .color(color(ink))
}

// A filter change can visit every row ID. Format into a stack buffer and let
// virtual_rows_key_with copy the short key before this call returns.
fn book_key(id: usize, emit: &mut dyn FnMut(&str)) {
    use std::io::Write;

    const CAPACITY: usize = b"book-".len() + usize::MAX.ilog10() as usize + 1;
    let mut bytes = [0; CAPACITY];
    let mut rest = &mut bytes[..];
    write!(rest, "book-{id}").expect("buffer fits every book ID");
    let len = CAPACITY - rest.len();
    emit(std::str::from_utf8(&bytes[..len]).expect("ASCII book key"));
}

fn book(state: &State, index: usize) -> El {
    let id = state.library.visible[index];
    let item = &state.library.books[id];
    let number = id + 1;
    row()
        .w_full()
        .h(80.)
        .items_center()
        .gap(14.)
        .px(4.)
        .role("button")
        .label(format!("{number}. {}, {}", item.title, item.author))
        .checked(item.read)
        .focusable(true)
        .press_on_return()
        .focus_ring(2., 0., color(TEAL))
        .radius(8.)
        .hover_fill(color("#E5F1EC"))
        .on_press(move |s: &mut State| s.library.toggle(id))
        .child(
            row()
                .size(46., 58.)
                .radius(6.)
                .fill(color(COVERS[id % 4]))
                .child(el().w(5.).h_full().fill(color("#102F3B")))
                .child(col().grow(1.).h_full().center().child(label(
                    number.to_string(),
                    12.,
                    650.,
                    "#FFFFFF",
                ))),
        )
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(4.)
                .child(label(item.title, 17., 670., INK).w_full().wrap())
                .child(label(item.author, 14., 450., MUTED)),
        )
        .child(label(
            if item.read { "Read" } else { "To read" },
            14.,
            600.,
            if item.read { TEAL } else { MUTED },
        ))
}

pub fn view(state: &State, cx: &mut Cx<State>) -> El {
    #[cfg(feature = "network")]
    state.update_network(cx.network_status());
    let [top, right, bottom, left] = cx.safe_area();
    let inset = if cx.keyboard_resizes_viewport() {
        bottom
    } else {
        bottom.max(cx.keyboard_inset())
    };
    let pad = ((cx.window_size().0 - left - right - 680.) / 2.).max(20.);
    let library = &state.library;
    let mut page = col()
        .w_full()
        .h_full()
        .fill(color(PAPER))
        .pl(left + pad)
        .pr(right + pad)
        .pt(top + 16.)
        .pb(inset)
        .gap(12.);
    if cx.keyboard_inset() < 1. {
        page = page.child(
            row()
                .w_full()
                .h(40.)
                .items_center()
                .child(
                    label("Reading list", 28., 740., INK)
                        .role("heading")
                        .level(1),
                )
                .child(el().grow(1.))
                .child(label(format!("{} read", library.finished), 15., 600., TEAL).role("status")),
        );
    }
    let search = text_input(&state.query, TextStyle::new(16., 450.))
        .key("search")
        .label("Search books")
        .single_line()
        .align_y(Align::Center)
        .w_full()
        .h(50.)
        .px(14.)
        .radius(12.)
        .fill(color("#FFFFFF"))
        .border(1., color("#74868A"))
        .color(color(INK))
        .focus_ring(2., 1., color(TEAL))
        .placeholder("Search books", color(MUTED))
        .on_edit(|s: &mut State| &mut s.query)
        .on_input_change(|s: &mut State, tx: &mut Tx| s.search(s.library.filter, tx))
        .on_submit(|_: &mut State, tx: &mut Tx| tx.blur());
    let mut bar = row().w_full().gap(8.);
    for (key, title, filter) in [
        ("all", "All", Filter::All),
        ("unread", "To read", Filter::Unread),
        ("finished", "Finished", Filter::Finished),
    ] {
        let active = library.filter == filter;
        bar = bar.child(
            row()
                .w(0.)
                .grow(1.)
                .h(48.)
                .radius(12.)
                .center()
                .key(key)
                .role("button")
                .label(title)
                .checked(active)
                .focusable(true)
                .press_on_return()
                .focus_ring(2., 1., color(TEAL))
                .fill(color(if active { TEAL } else { "#E2EEE9" }))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    tx.blur();
                    s.search(filter, tx);
                })
                .child(label(
                    title,
                    15.,
                    650.,
                    if active { "#FFFFFF" } else { TEAL },
                )),
        );
    }
    let list = if library.visible.is_empty() {
        col()
            .w_full()
            .pt(28.)
            .items_center()
            .child(label("No matching books", 16., 550., MUTED).role("status"))
    } else {
        col()
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows_key_with(
                library.visible.len(),
                80.,
                |s: &State, i, emit| book_key(s.library.visible[i], emit),
                book,
            )
            .virtual_rows_version(library.revision)
    };
    page.child(search).child(bar).child(
        col()
            .key("books")
            .w_full()
            .grow(1.)
            .min_h(0.)
            .scroll(ScrollSpec::default())
            .a11y_clip()
            .child(list),
    )
}

#[test]
fn row_keys_match_the_original_ids() {
    for id in (0..10_000).chain([10_000, usize::MAX]) {
        let mut calls = 0;
        book_key(id, &mut |value| {
            assert_eq!(value, format!("book-{id}"));
            calls += 1;
        });
        assert_eq!(calls, 1);
    }
}
