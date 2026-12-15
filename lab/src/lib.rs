//! A consumer of the same public Birlinn APIs available to any app.
mod checks;
#[cfg(test)]
mod tests;
mod view;
use birlinn::{
    paging::Pager,
    plugins::{Registry, Services},
};
use birlinn_rune::i18n::{Key, Localization};
use checks::{Memory, Report};
use lab_contracts::{Note, NoteV1};
use rune::{SecretInput, TextEdit, Tx};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

mod data {
    include!(concat!(env!("OUT_DIR"), "/i18n.rs"));
}

const ICON: &[u8] = include_bytes!("../../assets/birlinn.png");
const TOTAL: usize = 10_000;
const PAGE: usize = 100;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Checks,
    Forms,
    Device,
    Grid,
}

#[derive(Default)]
struct Form {
    email: TextEdit,
    quantity: TextEdit,
    secret: SecretInput,
    message: TextEdit,
    result: Option<&'static str>,
}
impl Form {
    fn validate(&mut self, tx: &mut Tx) {
        let addr = self.email.text.trim();
        let valid_email = addr.split_once('@').is_some_and(|(name, host)| {
            !name.is_empty()
                && !host.contains('@')
                && host.split('.').count() > 1
                && host.split('.').all(|s| !s.is_empty())
        }) && !addr.contains(char::is_whitespace);
        let (result, key) = if !valid_email {
            ("invalid_email", "email")
        } else if !matches!(self.quantity.text.trim().parse::<u8>(), Ok(1..=99)) {
            ("invalid_quantity", "quantity")
        } else if self.secret.is_empty() {
            ("invalid_secret", "secret")
        } else {
            self.secret.clear_and_hide();
            self.result = Some("valid");
            tx.blur();
            return;
        };
        self.result = Some(result);
        tx.focus(key, false);
        tx.scroll_into_view(key);
    }
}

#[derive(Default)]
struct Grid {
    pager: Pager<usize>,
    loaded: usize,
    selected: Option<usize>,
}
impl Grid {
    fn load(&mut self, range: std::ops::Range<usize>) -> bool {
        let Some(ticket) = self.pager.request(range, self.loaded, 30) else {
            return false;
        };
        let end = (*ticket.cursor().unwrap_or(&0) + PAGE).min(TOTAL);
        if !self.pager.finish(ticket, (end < TOTAL).then_some(end)) {
            return false;
        }
        self.loaded = end;
        true
    }
    fn new() -> Self {
        let mut g = Self::default();
        g.load(0..0);
        g
    }
}

struct State {
    page: Page,
    lang: Localization,
    report: Report,
    mark: rune::Pixels,
    form: Form,
    memory: Memory,
    notes: Services,
    file: bool,
    draft: TextEdit,
    notice: Option<&'static str>,
    devices: Services,
    changed: Arc<AtomicBool>,
    received_fix: bool,
    fix: Option<std::sync::mpsc::Receiver<()>>,
    failed: Option<&'static str>,
    grid: Grid,
}

impl Default for State {
    fn default() -> Self {
        let mut reader = png::Decoder::new(std::io::Cursor::new(ICON))
            .read_info()
            .unwrap();
        let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
        let shape = reader.next_frame(&mut rgba).unwrap();
        let mark = rune::Pixels::from_rgba(shape.width, shape.height, rgba);
        let memory = Memory::default();
        let mut lang = Localization::new(&data::CATALOG);
        lang.use_system(&rune::system_languages());
        Self {
            page: Page::Checks,
            mark,
            report: Report::run(lang.info().tag()),
            lang,
            form: Form::default(),
            notes: memory.services(false, checks::directory()).unwrap(),
            memory,
            file: false,
            draft: TextEdit::default(),
            notice: None,
            devices: Registry::new().start().unwrap(),
            changed: Arc::default(),
            received_fix: false,
            fix: None,
            failed: None,
            grid: Grid::new(),
        }
    }
}

impl State {
    fn setup(&mut self, wake: rune::Waker) {
        let dirty = self.changed.clone();
        let mut registry = Registry::new();
        registry.on_change(move || {
            dirty.store(true, Ordering::Release);
            wake();
        });
        #[cfg(all(target_os = "android", any(feature = "camera", feature = "location")))]
        lab_android::register(&mut registry);
        self.devices = registry.start().expect("valid Lab device contracts");
    }
    fn label(&self, key: &str) -> &'static str {
        self.lang.messages().text(Key::named(data::KEYS, key))
    }
    fn switch(&mut self, page: Page, tx: &mut Tx) {
        self.form.secret.clear_and_hide();
        self.form.result = None;
        self.page = page;
        tx.blur();
        tx.scroll_to("body", 0., 0.);
    }
    fn rerun(&mut self) {
        self.report = Report::run(self.lang.info().tag());
    }
    fn language(&mut self) {
        self.lang
            .select(if self.lang.info().rtl() { "en" } else { "ar" });
        self.rerun();
    }
    fn storage(&mut self, file: bool) {
        match self.memory.services(file, checks::directory()) {
            Ok(notes) => {
                self.file = file;
                self.notes = notes;
                self.notice = None;
            }
            Err(_) => self.notice = Some("err"),
        }
    }
    fn note(&mut self, request: Note) {
        let read = matches!(request, Note::Read);
        let result = self.notes.get::<NoteV1>().unwrap().call(request);
        self.notice = Some(match result {
            Ok(Some(text)) if read => {
                self.draft = TextEdit::new(text);
                "loaded"
            }
            Ok(None) => "empty",
            Ok(_) => "saved",
            Err(_) => "err",
        });
    }
}

rune::android_main!(run);
pub fn run() {
    let _ = rune::set_app_icon(ICON);
    let mut spec = rune::AppSpec::new("Birlinn Lab", (1140., 780.), State::default, view::root);
    spec.min_size = Some((330., 420.));
    spec.setup = Some(State::setup);
    spec.poll = Some(|s, _, _| {
        let changed = s.changed.swap(false, Ordering::AcqRel);
        if let Some(rx) = &s.fix {
            match rx.try_recv() {
                Ok(()) => {
                    s.received_fix = true;
                    s.fix = None;
                    return true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => s.fix = None,
                Err(_) => {}
            }
        }
        changed
    });
    spec.on_key = Some(|s, key, tx| {
        if matches!(key.key, rune::Key::Escape) && matches!(s.page, Page::Device | Page::Forms) {
            tx.blur();
            return true;
        }
        false
    });
    #[cfg(feature = "tooling")]
    {
        spec.scenes = &[
            ("forms", |s| s.page = Page::Forms),
            ("device", |s| s.page = Page::Device),
            ("grid", |s| s.page = Page::Grid),
            ("arabic", State::language),
        ];
    }
    rune::App::new(spec).run();
}
