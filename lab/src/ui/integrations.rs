use super::*;

pub(super) fn panel(s: &State) -> El {
    let panel = card()
        .child(title(s.label("integrations")))
        .child(body(s.label("integrations_help")));
    #[cfg(feature = "network")]
    let panel = {
        use birlinn_native::{Network, NetworkV1};
        let path = s
            .devices
            .get::<NetworkV1>()
            .and_then(|h| h.call(Network::Read).ok());
        let status = match path {
            Some(n) if n.is_online() => "online",
            Some(n) if n.is_offline() => "offline",
            _ => "unknown_path",
        };
        panel.child(body(s.label(status)).role("status"))
    };
    #[cfg(feature = "files")]
    let panel = panel.child(
        action("pick_file", s.label("pick_file"), false, |s, tx| {
            use birlinn_native::{FileRequest, FilesV1};
            let sheet = s.devices.get::<FilesV1>().and_then(|h| {
                h.call(FileRequest::Open(rune::FileDialogOptions::new()))
                    .ok()
            });
            s.pick(sheet, tx);
        })
        .w_full(),
    );
    #[cfg(feature = "photos")]
    let panel = panel.child(
        action("pick_photo", s.label("pick_photo"), false, |s, tx| {
            let sheet = s
                .devices
                .get::<birlinn_native::PhotosV1>()
                .and_then(|h| h.call(()).ok());
            s.pick(sheet, tx);
        })
        .w_full(),
    );
    #[cfg(feature = "sharing")]
    let panel = if s.devices.availability::<birlinn_native::SharingV1>()
        == Some(birlinn::plugins::Availability::Ready)
    {
        panel.child(action("share_sample", s.label("share_sample"), false, State::share).w_full())
    } else {
        panel.child(body(s.label("no_share")))
    };
    #[cfg(feature = "notifications")]
    let panel = panel.child(action("notify", s.label("notify"), false, |s, _| s.post()).w_full());
    #[cfg(feature = "secure-storage")]
    let panel = if s.devices.get::<birlinn_native::SecureStorageV1>().is_some() {
        panel.child(action("vault", s.label("vault"), false, |s, _| s.test_vault()).w_full())
    } else {
        panel.child(body(s.label("no_vault")))
    };
    if let Some(key) = s.requests.result {
        panel.child(body(s.label(key)).role("status"))
    } else {
        panel
    }
}
