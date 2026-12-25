//! Web pages over the app: a full-screen web view that hands the app the links tapped in it, and
//! the system's in-app browser tab. Android only; elsewhere each call answers an error so the
//! app can open the link in the browser instead.
use std::sync::Mutex;

struct Web {
    links: Vec<String>,
    wake: Option<rune::Waker>,
}

static WEB: Mutex<Web> = Mutex::new(Web {
    links: Vec::new(),
    wake: None,
});

fn web() -> std::sync::MutexGuard<'static, Web> {
    WEB.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Shows `url` in a full-screen web view over the app, in place of one already shown. The first
/// page and its redirects load in the view. Every later link or redirect, and any to a scheme
/// other than http or https, is cancelled and handed to the app through [`web_link`], with `wake`
/// run each time, and the view stays open. Form posts load in the view: WebView never asks about
/// them, and `javascript:` links run as the page's own script. The app closes the view with
/// [`web_close`]; the user closes it with the back gesture or the close button, which reads
/// `close_label` to a screen reader, and the page with `window.<bridge>.dismiss()`, the only call
/// it gets. The app is not told of those. DOM storage, the cache and other sites' cookies are off,
/// and file and content URLs refused; the site's own cookies stay in the app's cookie store.
/// `trust`, a PEM certificate or empty, is an extra authority for a development server: a
/// certificate it signed directly is accepted beside the system's, from the host of `url` only.
/// The view closes when Android destroys the app's activity; a rotation or a new font size does not.
pub fn web_show(
    url: &str,
    bridge: &str,
    close_label: &str,
    trust: &str,
    wake: &rune::Waker,
) -> Result<(), &'static str> {
    web().wake = Some(std::sync::Arc::clone(wake));
    show(url, bridge, close_label, trust)
}

/// The next link tapped in the web view, oldest first; `None` when there are no more. The page
/// chooses these, so treat each as untrusted input.
pub fn web_link() -> Option<String> {
    let mut web = web();
    (!web.links.is_empty()).then(|| web.links.remove(0))
}

/// Closes the web view, if one is shown.
pub fn web_close() {
    close();
}

/// Opens an http or https `url` in the system's in-app browser tab (Custom Tabs on Android), or
/// in the browser when none supports them; an error for any other scheme or with no browser.
pub fn web_tab(url: &str) -> Result<(), &'static str> {
    tab(url, false)
}

/// Opens a sign-in `url` in a private in-app browser tab: on Android Chrome's Auth Tab where the
/// browser keeps it ephemeral, else Custom Tabs, ephemeral where the browser offers it, so it
/// shares no cookies with the browser. When the sign-in redirects to a `scheme://host` listed in
/// `redirects` in birlinn.toml, the tab closes and the redirect URL reaches the app through Rune's
/// `on_open_url`. Closing the tab tells the app nothing. An error
/// for a scheme other than http or https, or with no browser.
pub fn web_auth(url: &str) -> Result<(), &'static str> {
    tab(url, true)
}

#[cfg(target_os = "android")]
fn show(url: &str, bridge: &str, close_label: &str, trust: &str) -> Result<(), &'static str> {
    let signature = "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Z";
    if crate::host::call("showWeb", signature, &[url, bridge, close_label, trust]) {
        Ok(())
    } else {
        Err("could not show the page")
    }
}

#[cfg(target_os = "android")]
fn close() {
    crate::host::call("closeWeb", "()Z", &[]);
}

#[cfg(target_os = "android")]
fn tab(url: &str, private: bool) -> Result<(), &'static str> {
    let method = if private { "openAuth" } else { "openTab" };
    if crate::host::call(method, "(Ljava/lang/String;)Z", &[url]) {
        Ok(())
    } else {
        Err("could not open the page")
    }
}

#[cfg(not(target_os = "android"))]
fn show(_: &str, _: &str, _: &str, _: &str) -> Result<(), &'static str> {
    Err("unsupported")
}

#[cfg(not(target_os = "android"))]
fn close() {}

#[cfg(not(target_os = "android"))]
fn tab(_: &str, _: bool) -> Result<(), &'static str> {
    Err("unsupported")
}

#[cfg(any(target_os = "android", test))]
fn tapped(url: String) {
    let wake = {
        let mut web = web();
        web.links.push(url);
        web.wake.clone()
    };
    if let Some(wake) = wake {
        wake();
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_host_BirlinnWeb_link(
    mut env: jni::JNIEnv,
    _: jni::objects::JClass,
    url: jni::objects::JString,
) {
    match env.get_string(&url) {
        Ok(url) => tapped(url.into()),
        Err(_) => {
            let _ = env.exception_clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn links_wake_the_app_and_come_out_in_order_once() {
        let woken = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&woken);
        let wake: rune::Waker = Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        assert!(web_show("https://example.com", "app", "Close", "", &wake).is_err());
        assert_eq!(web_link(), None);
        tapped("app://home".into());
        tapped("https://example.com/next".into());
        assert_eq!(woken.load(Ordering::SeqCst), 2);
        assert_eq!(web_link().as_deref(), Some("app://home"));
        assert_eq!(web_link().as_deref(), Some("https://example.com/next"));
        assert_eq!(web_link(), None);
    }
}
