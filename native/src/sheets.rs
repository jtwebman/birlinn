use super::*;
use birlinn::{
    Provider,
    plugins::{Plugin, Registry},
};

struct System;

#[cfg(feature = "files")]
contract!(FilesV1, "files", FileRequest, Picker);
#[cfg(feature = "files")]
pub enum FileRequest {
    Open(rune::FileDialogOptions),
    Save(rune::FileDialogOptions),
}
#[cfg(feature = "files")]
impl Provider<FilesV1> for System {
    fn handle(&mut self, request: FileRequest) -> Result<Picker, &'static str> {
        Ok(Picker::File(Box::new(request)))
    }
}
#[cfg(feature = "photos")]
contract!(PhotosV1, "photos", (), Picker);
#[cfg(feature = "photos")]
impl Provider<PhotosV1> for System {
    fn handle(&mut self, _: ()) -> Result<Picker, &'static str> {
        Ok(Picker::Photo)
    }
}

/// Present a user-initiated sheet on the current UI transaction. Cancellation is Ok(None).
#[cfg(any(feature = "photos", feature = "files"))]
pub enum Picker {
    #[cfg(feature = "photos")]
    Photo,
    #[cfg(feature = "files")]
    File(Box<FileRequest>),
}

#[cfg(any(feature = "photos", feature = "files"))]
impl Picker {
    pub fn show<S: 'static>(
        self,
        tx: &mut rune::Tx,
        done: impl FnOnce(&mut S, rune::FileHandleResult, &mut rune::Tx) + 'static,
    ) {
        match self {
            #[cfg(all(feature = "photos", target_os = "ios"))]
            Picker::Photo => {
                tx.pick_photos(rune::PhotoPickerOptions::new(), move |s, result, tx| {
                    done(
                        s,
                        result
                            .map(|items| items.and_then(|mut files| files.pop()))
                            .map_err(|e| rune::FileDialogError(e.to_string())),
                        tx,
                    )
                })
            }
            #[cfg(all(feature = "photos", not(target_os = "ios")))]
            Picker::Photo => tx.pick_file(
                rune::FileDialogOptions::new()
                    .filter("Images", &["png", "jpg", "jpeg", "webp", "heic"]),
                done,
            ),
            #[cfg(feature = "files")]
            Picker::File(request) => match *request {
                FileRequest::Open(options) => tx.pick_file(options, done),
                FileRequest::Save(options) => tx.pick_save_file(options, done),
            },
        }
    }
}

#[cfg(feature = "sharing")]
contract!(SharingV1, "sharing", String, ShareSheet);
#[cfg(feature = "sharing")]
pub struct ShareSheet(pub String);
#[cfg(feature = "sharing")]
impl Provider<SharingV1> for System {
    fn handle(&mut self, text: String) -> Result<ShareSheet, &'static str> {
        if text.is_empty() {
            return Err("nothing to share");
        }
        Ok(ShareSheet(text))
    }
}
#[cfg(feature = "sharing")]
impl ShareSheet {
    pub fn show<S: 'static>(
        self,
        tx: &mut rune::Tx,
        anchor: &'static str,
        done: impl FnOnce(&mut S, rune::ShareResult, &mut rune::Tx) + 'static,
    ) -> Result<(), &'static str> {
        #[cfg(target_os = "android")]
        {
            let _ = (tx, anchor, done);
            // The Android chooser reports dispatch only, never the recipient.
            crate::host::share(&self.0)
        }
        #[cfg(not(target_os = "android"))]
        {
            tx.share(rune::Share::new().text(self.0), anchor, done);
            Ok(())
        }
    }
}

pub(super) fn register(r: &mut Registry) {
    #[cfg(feature = "files")]
    r.register(Plugin::new::<FilesV1, _>("rune", |_| Ok(System)));
    #[cfg(feature = "photos")]
    r.register(Plugin::new::<PhotosV1, _>("rune", |_| Ok(System)));
    #[cfg(feature = "sharing")]
    r.register(Plugin::new::<SharingV1, _>("system", |ctx| {
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        ctx.status()
            .set(birlinn::plugins::Availability::Unsupported);
        let _ = ctx;
        Ok(System)
    }));
}
