use birlinn_app::{
    app::State,
    domain::{Filter, Library},
    ui::view,
};
use rune::{Env, Key, KeyEvent, Runtime, rune_a11y::Action};

#[test]
fn filters_follow_completion() {
    let mut library = Library::default();
    library.search(" REED ", Filter::Finished);
    assert_eq!(library.visible.first(), Some(&0));
    library.toggle(0);
    assert!(!library.visible.contains(&0));
    library.search("salt", Filter::Unread);
    assert_eq!(library.visible, [0]);
}

#[test]
fn search_matches_ascii_case_and_preserves_other_characters() {
    let mut library = Library::default();
    library.books[1].title = "Café Mòr";
    library.books[1].author = "李 Ming";
    for query in [" afé m ", "李 mI", "mòR"] {
        library.search(query, Filter::All);
        assert_eq!(library.visible, [1]);
    }
    for query in ["CAFÉ", "longer than any title or author in this library"] {
        library.search(query, Filter::All);
        assert!(library.visible.is_empty());
    }
    library.search("  ", Filter::All);
    assert_eq!(library.visible.len(), library.books.len());
}

#[test]
fn search_and_toggle() {
    let mut ui = Runtime::new(State::default(), view, (390., 844.), Env::new(false, 1.));
    ui.frame(0.);
    assert!(ui.accessibility_action("search", Action::Focus, None));
    ui.frame(0.);
    ui.key(KeyEvent {
        key: Key::Text("Orchard".into()),
        mods: Default::default(),
    });
    ui.frame(1. / 60.);
    assert_eq!(ui.state.library.visible.first(), Some(&5));
    assert!(ui.accessibility_action("book-5", Action::Click, None));
    ui.frame(1. / 60.);
    assert!(ui.state.library.books[5].read);
    assert!(ui.accessibility_action("unread", Action::Click, None));
    ui.frame(1. / 60.);
    assert!(!ui.state.library.visible.contains(&5));
}
