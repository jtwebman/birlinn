//! Contracts shared by the lab and its separate provider packages.
#![forbid(unsafe_code)]
use birlinn::{Service, plugins::Contract};

pub struct NoteV1;
pub enum Note {
    Save(String),
    Read,
}
impl Service for NoteV1 {
    type Request = Note;
    type Response = Option<String>;
    type Error = std::io::Error;
}
impl Contract for NoteV1 {
    const ID: &'static str = "dev.birlinn.lab.note";
    const VERSION: u16 = 1;
}
