//! Uses the plugins whose Android code differs by version. `old_android.py` adds this to the app it
//! makes, and reads the answers from the log.

use birlinn_native as native;
use std::ffi::{CString, c_char, c_int};
use std::time::{Duration, Instant};

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

fn say(text: String) {
    let text = CString::new(text).unwrap();
    // SAFETY: both strings end in a zero and outlive the call.
    unsafe { __android_log_write(4, c"birlinn-check".as_ptr(), text.as_ptr()) };
}

/// Asks until there is an answer, for up to 20 seconds: an old emulator's first web page is slow.
fn wait<T>(mut ask: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        if let Some(answer) = ask() {
            return Some(answer);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

pub fn start() {
    // Once: the page would cover the app when a journey through it starts it again.
    let marker = std::path::Path::new(&std::env::var_os("BIRLINN_FILES").unwrap()).join("checked");
    if std::fs::File::create_new(marker).is_err() {
        return;
    }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(4));
        say(format!(
            "focus {} {}",
            native::audio_focus(true),
            native::audio_focus(true)
        ));
        let mut now = native::NowPlaying {
            title: "Title".into(),
            artist: "Artist".into(),
            art: None,
            length_ms: Some(60_000),
            playing: true,
            position_ms: 0,
            channel: "Playback".into(),
        };
        native::now_playing(Some(&now));
        now.playing = false;
        native::now_playing(Some(&now));
        // The page opens a link of its own, then closes itself.
        let page = "data:text/html,<script>setTimeout(function(){location.href='check:link'},500);\
                    setTimeout(function(){host.dismiss()},2500)</script>";
        let wake: rune::Waker = std::sync::Arc::new(|| {});
        let shown = native::web_show(page, "host", "Close", "", &wake);
        say(format!("page {shown:?} {:?}", wait(native::web_link)));
        say(format!("closed {}", wait(native::web_closed).is_some()));
        say(format!("release {}", native::audio_focus(false)));
        let store = rune::credentials::Credentials::system();
        let kept = store.write_account("birlinn-check", "user", b"secret");
        say(format!("secret {} {kept:?}", kept.is_ok()));
        say("done".into());
    });
}
