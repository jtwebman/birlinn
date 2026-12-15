use birlinn::{
    Provider, Service,
    paging::Pager,
    plugins::{CallError, Contract, Plugin, Registry, Services, StartError},
};
use birlinn_rune::i18n::Formats;
use lab_contracts::{Note, NoteV1};
use std::{cell::RefCell, io, path::PathBuf, rc::Rc};

#[derive(Clone, Default)]
pub struct Memory(Rc<RefCell<Option<String>>>);
impl Provider<NoteV1> for Memory {
    fn handle(&mut self, request: Note) -> io::Result<Option<String>> {
        if let Note::Save(text) = request {
            self.0.replace(Some(text));
        }
        Ok(self.0.borrow().clone())
    }
}

impl Memory {
    fn plugin(&self) -> Plugin {
        let store = self.clone();
        Plugin::new::<NoteV1, _>("memory", move |_| Ok(store))
    }

    pub fn services(&self, file: bool, directory: Option<PathBuf>) -> Result<Services, StartError> {
        let mut r = Registry::new();
        r.require::<NoteV1>();
        r.register(self.plugin());
        if let Some(dir) = directory {
            r.register(lab_storage::plugin(dir));
        }
        r.select::<NoteV1>(if file { "file" } else { "memory" });
        r.start()
    }
}

pub fn directory() -> Option<PathBuf> {
    let (key, path) = match std::env::consts::OS {
        "android" => ("BIRLINN_LAB_FILES", ""),
        "windows" => ("LOCALAPPDATA", "BirlinnLab"),
        "macos" | "ios" => ("HOME", "Library/Application Support/BirlinnLab"),
        _ => ("HOME", ".local/share/birlinn-lab"),
    };
    std::env::var_os(key)
        .filter(|s| !s.is_empty())
        .map(|root| PathBuf::from(root).join(path))
}

// A deliberately incompatible client exercises validation without starting a provider.
struct NoteV2;
impl Service for NoteV2 {
    type Request = ();
    type Response = ();
    type Error = ();
}
impl Contract for NoteV2 {
    const ID: &'static str = NoteV1::ID;
    const VERSION: u16 = 2;
}

pub struct Report {
    pub tests: [(&'static str, bool); 5],
    pub date: String,
    pub currency: String,
}
impl Report {
    pub fn run(tag: &str) -> Self {
        let mut r = Registry::new();
        r.register(Memory::default().plugin());
        r.require::<NoteV2>();
        let mismatch = matches!(r.start(), Err(StartError::Incompatible { .. }));
        let services = Memory::default().services(false, None).ok();
        let note = services.as_ref().and_then(Services::get::<NoteV1>);
        let saved = note.as_ref().is_some_and(|h| {
            h.call(Note::Save("Birlinn".into())).is_ok()
                && h.call(Note::Read).ok().flatten().as_deref() == Some("Birlinn")
        });
        drop(services);
        let closed = note.is_some_and(|h| matches!(h.call(Note::Read), Err(CallError::Closed)));
        let mut pager = Pager::<usize>::default();
        let stale = pager.request(0..0, 0, 10).is_some_and(|old| {
            pager.reset();
            !pager.finish(old, Some(1))
        });
        let formats = Formats::new(tag).ok();
        let date = formats
            .as_ref()
            .and_then(|f| f.date(2026, 12, 15).ok())
            .unwrap_or_default();
        let currency = formats
            .as_ref()
            .and_then(|f| f.currency(123456, "USD").ok())
            .unwrap_or_default();
        let formatted = !date.is_empty() && !currency.is_empty();
        Self {
            tests: [
                ("roundtrip", saved),
                ("version", mismatch),
                ("drop", closed),
                ("cancel", stale),
                ("locale", formatted),
            ],
            date,
            currency,
        }
    }
}
