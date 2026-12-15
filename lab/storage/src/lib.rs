//! A tiny file-backed note provider. The application chooses the directory.
#![forbid(unsafe_code)]
use birlinn::{Provider, plugins::Plugin};
use lab_contracts::{Note, NoteV1};
use std::{fs, io, path::PathBuf};

struct FileNote(PathBuf);
pub fn plugin(directory: PathBuf) -> Plugin {
    Plugin::new::<NoteV1, _>("file", move |_| Ok(FileNote(directory.join("note.txt"))))
}
impl Provider<NoteV1> for FileNote {
    fn handle(&mut self, request: Note) -> io::Result<Option<String>> {
        match request {
            Note::Save(text) => {
                if let Some(parent) = self.0.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&self.0, &text)?;
                Ok(Some(text))
            }
            Note::Read => match fs::read_to_string(&self.0) {
                Ok(text) => Ok(Some(text)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e),
            },
        }
    }
}
