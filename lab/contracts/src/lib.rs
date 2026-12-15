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

/// Open a preview with explicit user interaction. The host owns its lifetime.
pub struct CameraV1;
impl Service for CameraV1 {
    type Request = ();
    type Response = ();
    type Error = &'static str;
}
impl Contract for CameraV1 {
    const ID: &'static str = "dev.birlinn.lab.camera";
    const VERSION: u16 = 1;
}

/// Request a single approximate fix. The Lab reports success without saving coordinates.
pub struct LocationV1;
impl Service for LocationV1 {
    type Request = ();
    /// A single completion for a successful fix. Closes on cancellation or failure.
    type Response = std::sync::mpsc::Receiver<()>;
    type Error = &'static str;
}
impl Contract for LocationV1 {
    const ID: &'static str = "dev.birlinn.lab.location";
    const VERSION: u16 = 1;
}
