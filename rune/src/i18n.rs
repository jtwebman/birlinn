//! Catalog selection, logical layout and locale-aware formatting.
//! Keep one instance per window. Stable IDs and stored values stay language-neutral.
use rune::{Direction, El};
pub use rune_i18n::{
    Catalog, Decimal, I18n, Key, LocaleFormats, LocaleInfo, Messages, PluralCategory, PluralKey,
    negotiate, render,
};
use std::cell::RefCell;

pub struct Localization {
    messages: I18n,
    preferred: RefCell<Vec<String>>,
    fixed: bool,
}

impl Localization {
    /// Start in the source language. Call `follow` from the view for live OS changes.
    pub fn new(catalog: &'static Catalog) -> Self {
        Self {
            messages: I18n::new(catalog),
            preferred: RefCell::default(),
            fixed: false,
        }
    }

    /// Return false without changing the current preference for unsupported tags.
    pub fn select(&mut self, tag: &str) -> bool {
        let tags: Vec<_> = self
            .messages
            .locales()
            .iter()
            .map(LocaleInfo::tag)
            .collect();
        let Some(index) = negotiate([tag], &tags) else {
            return false;
        };
        self.fixed = true;
        self.messages.set_locale(index);
        true
    }

    pub fn use_system(&mut self, preferred: &[String]) {
        self.fixed = false;
        *self.preferred.get_mut() = preferred.to_vec();
        self.messages.set_locale(
            self.messages
                .negotiate(preferred.iter().map(String::as_str)),
        );
    }

    /// No allocation on a frame where preferences have not changed.
    pub fn follow(&self, preferred: &[String]) -> bool {
        if self.fixed || self.preferred.borrow().as_slice() == preferred {
            return false;
        }
        *self.preferred.borrow_mut() = preferred.to_vec();
        self.messages.set_locale(
            self.messages
                .negotiate(preferred.iter().map(String::as_str)),
        )
    }

    pub fn messages(&self) -> &I18n {
        &self.messages
    }
    pub fn info(&self) -> LocaleInfo {
        self.messages.info()
    }

    pub fn direction(&self) -> Direction {
        if self.info().rtl() {
            Direction::Rtl
        } else {
            Direction::Ltr
        }
    }

    /// Mirror logical layout once, at the root. Mark directional icons with
    /// `mirror_in_rtl` and give physical artwork its own LTR subtree.
    pub fn root(&self, view: El) -> El {
        view.dir(self.direction())
    }

    /// Optional process-wide defaults for apps sharing one UI language across
    /// all windows. Call at startup and after a change, before installing menus.
    pub fn apply_app_defaults(&self) {
        rune::labels::set_direction(self.direction());
        rune::labels::set_locale(self.info().tag());
        rune::text::set_language(Some(self.info().tag()));
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        if let Some(html) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.document_element())
        {
            let _ = html.set_attribute("lang", self.info().tag());
            let _ = html.set_attribute("dir", if self.info().rtl() { "rtl" } else { "ltr" });
        }
    }
}

/// Isolate user content, such as a book title, inside a translated sentence.
pub fn isolate(value: &str) -> String {
    format!("\u{2068}{value}\u{2069}")
}

#[cfg(any(feature = "dates", feature = "currency"))]
mod formatting;
#[cfg(any(feature = "dates", feature = "currency"))]
pub use formatting::*;

#[cfg(test)]
mod tests {
    use super::*;

    static MESSAGES: [Messages; 2] = [Messages::new("", &[]), Messages::new("", &[])];
    static CATALOG: Catalog = Catalog::new(
        &[],
        &[],
        &[],
        &[
            LocaleInfo::new("en", "en", "English", false),
            LocaleInfo::new("ar", "ar", "العربية", true),
        ],
        &MESSAGES,
    );

    #[test]
    fn follows_preferences_until_overridden_then_resumes() {
        let mut ui = Localization::new(&CATALOG);
        let preferred = ["de".into(), "ar-EG".into()];
        assert!(ui.follow(&preferred));
        assert_eq!(ui.direction(), Direction::Rtl);
        assert!(!ui.follow(&preferred));
        assert!(ui.select("en-GB"));
        assert!(!ui.select("fr-FR"));
        assert!(!ui.follow(&["ar".into()]));
        assert_eq!(ui.direction(), Direction::Ltr);
        ui.use_system(&preferred);
        assert_eq!(ui.info().tag(), "ar");
        assert!(ui.follow(&[]));
        assert_eq!(ui.info().tag(), "en");
    }
}
