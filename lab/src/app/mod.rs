use super::*;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Checks,
    Forms,
    Device,
    Grid,
}

#[derive(Default)]
pub(super) struct Form {
    pub(super) email: TextEdit,
    pub(super) quantity: TextEdit,
    pub(super) secret: SecretInput,
    pub(super) message: TextEdit,
    pub(super) result: Option<&'static str>,
}
impl Form {
    pub(super) fn validate(&mut self, tx: &mut Tx) {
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

pub(super) struct State {
    pub(super) page: Page,
    pub(super) lang: Localization,
    pub(super) report: Report,
    pub(super) mark: rune::Pixels,
    pub(super) form: Form,
    pub(super) memory: Memory,
    pub(super) notes: Services,
    pub(super) file: bool,
    pub(super) draft: TextEdit,
    pub(super) notice: Option<&'static str>,
    pub(super) devices: Services,
    pub(super) requests: services::Requests,
    pub(super) changed: Arc<AtomicBool>,
    pub(super) received_fix: bool,
    pub(super) fix: Option<std::sync::mpsc::Receiver<Option<birlinn_native::Coordinates>>>,
    pub(super) failed: Option<&'static str>,
    pub(super) grid: Grid,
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
            requests: Default::default(),
            received_fix: false,
            fix: None,
            failed: None,
            grid: Grid::new(),
        }
    }
}

impl State {
    pub(super) fn setup(&mut self, wake: rune::Waker) {
        let dirty = self.changed.clone();
        let mut registry = Registry::new();
        birlinn_native::register(&mut registry, wake.clone());
        registry.on_change(move || {
            dirty.store(true, Ordering::Release);
            wake();
        });
        self.devices = registry.start().expect("valid Lab device contracts");
    }
    pub(super) fn label(&self, key: &str) -> &'static str {
        self.lang.messages().text(Key::named(data::KEYS, key))
    }
    pub(super) fn switch(&mut self, page: Page, tx: &mut Tx) {
        self.form.secret.clear_and_hide();
        self.form.result = None;
        self.page = page;
        tx.blur();
        tx.scroll_to("body", 0., 0.);
    }
    pub(super) fn rerun(&mut self) {
        self.report = Report::run(self.lang.info().tag());
    }
    pub(super) fn language(&mut self) {
        self.lang
            .select(if self.lang.info().rtl() { "en" } else { "ar" });
        self.rerun();
    }
    pub(super) fn storage(&mut self, file: bool) {
        match self.memory.services(file, checks::directory()) {
            Ok(notes) => {
                self.file = file;
                self.notes = notes;
                self.notice = None;
            }
            Err(_) => self.notice = Some("err"),
        }
    }
    pub(super) fn note(&mut self, request: Note) {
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
