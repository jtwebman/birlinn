use super::*;
use rune::rune_a11y::{Action, Invalid, Live, Node, Role, Toggled, TreeUpdate};

fn named<'a>(tree: &'a TreeUpdate, name: &str) -> &'a Node {
    let mut matches = tree
        .nodes
        .iter()
        .map(|(_, n)| n)
        .filter(|n| n.label() == Some(name));
    let node = matches.next().unwrap_or_else(|| panic!("missing {name:?}"));
    assert!(matches.next().is_none(), "duplicate {name:?}");
    node
}

fn check_buttons(tree: &TreeUpdate, bottom: f64) {
    let mut count = 0;
    for (_, n) in &tree.nodes {
        if n.role() == Role::Button {
            let name = n.label().unwrap();
            assert!(!name.trim().is_empty());
            assert!(n.supports_action(Action::Click), "{name} is inert");
            // Fully scrolled-out controls retain actions but have no hit box.
            let Some(r) = n.bounds() else { continue };
            // At the top of a page the last row can be partially visible.
            assert!(
                r.y0 >= bottom || r.y1 <= bottom,
                "{name} overlaps navigation"
            );
            assert!(
                r.width() >= 48. && (r.height() >= 48. || r.y1 == bottom),
                "small target {name}: {r:?}"
            );
            count += 1;
        }
    }
    assert!(count >= 4);
}

#[test]
fn accessible_navigation_and_selection_in_both_directions() {
    for (w, h) in [(340., 680.), (1140., 820.)] {
        for rtl in [false, true] {
            let mut app = ui(w, h);
            if rtl {
                tap(&mut app, "language");
            }
            for (key, title) in [
                ("checks", "headline"),
                ("forms", "input"),
                ("devices", "native"),
                ("grid", "scroll"),
            ] {
                let name = app.state.label(key);
                assert!(
                    app.accessibility_action_by_role("button", name, Action::Click, None)
                        .unwrap()
                );
                settle(&mut app);
                let tree = app.accessibility_tree();
                let bottom = if w < 850. { h - 70. } else { h };
                check_buttons(&tree, bottom.into());
                let heading = named(&tree, app.state.label(title));
                assert_eq!(heading.role(), Role::Heading);
                assert_eq!(heading.level(), Some(0)); // Rune stores zero-based heading levels.
                for tab in ["checks", "forms", "devices", "grid"] {
                    let active = if key == tab {
                        Toggled::True
                    } else {
                        Toggled::False
                    };
                    assert_eq!(named(&tree, app.state.label(tab)).toggled(), Some(active));
                }
                if key == "devices" {
                    assert_eq!(
                        named(&tree, app.state.label("memory")).toggled(),
                        Some(Toggled::True)
                    );
                }
            }
            let one = app.state.lang.messages().integer(1);
            assert_eq!(
                named(&app.accessibility_tree(), &one).toggled(),
                Some(Toggled::False)
            );
            assert!(app.accessibility_action("item-0", Action::Focus, None));
            settle(&mut app);
            key(
                &mut app,
                if rtl {
                    Key::Text(" ".into())
                } else {
                    Key::Enter
                },
            );
            assert_eq!(app.state.grid.selected, Some(0));
            assert_eq!(
                named(&app.accessibility_tree(), &one).toggled(),
                Some(Toggled::True)
            );
        }
    }
}

#[test]
fn invalid_fields_reference_their_errors_and_passwords_stay_private() {
    let mut app = ui(1140., 840.);
    tap(&mut app, "forms");
    for (id, value) in [
        ("email", "reader@example.org"),
        ("quantity", "7"),
        ("secret", "sample-secret-41"),
    ] {
        tap(&mut app, "submit");
        let tree = app.accessibility_tree();
        let input = named(&tree, app.state.label(id));
        assert_eq!(input.invalid(), Some(Invalid::True));
        let (_, error) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::Alert)
            .unwrap();
        assert_eq!(error.live(), Some(Live::Assertive));
        // Rune resolves described_by to the target's localized text.
        assert_eq!(
            input.description(),
            Some(app.state.label(app.state.form.result.unwrap()))
        );
        key(&mut app, Key::Text(value.into()));
        let tree = app.accessibility_tree();
        let input = named(&tree, app.state.label(id));
        assert!(input.invalid().is_none() && input.description().is_none());
        if id == "secret" {
            assert_eq!(input.role(), Role::PasswordInput);
            assert!(!format!("{tree:?}").contains(value));
        }
    }
    key(&mut app, Key::Enter);
    let tree = app.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(_, n)| n.role() == Role::Status && n.live() == Some(Live::Polite))
    );
    assert!(app.state.form.secret.is_empty());
}
