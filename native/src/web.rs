//! Web pages over the app: a full-screen web view that hands the app the links tapped in it, and
//! the system's in-app browser tab. Android and iOS; elsewhere each call answers an error so the
//! app can open the link in the browser instead.
use std::sync::Mutex;

#[cfg(target_os = "ios")]
mod ios;

/// What [`web_closed`] says closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebClosed {
    /// The web view of [`web_show`].
    Page,
    /// The sign-in of [`web_auth`], with no redirect.
    SignIn,
}

struct Web {
    links: Vec<String>,
    closed: Vec<WebClosed>,
    wake: Option<rune::Waker>,
}

static WEB: Mutex<Web> = Mutex::new(Web {
    links: Vec::new(),
    closed: Vec::new(),
    wake: None,
});

fn web() -> std::sync::MutexGuard<'static, Web> {
    WEB.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Shows `url`, an http or https link, in a full-screen web view over the app, in place of one
/// already shown. The first page and its redirects load in the view. Every later link or redirect,
/// and any to a scheme other than http or https, is cancelled and handed to the app through
/// [`web_link`], with `wake` run each time, and the view stays open. `javascript:` links run as the
/// page's own script. Form posts load in the view on Android, whose WebView never asks about them;
/// on iOS they are handed over as links are.
///
/// The app closes the view with [`web_close`]; the user closes it with the close button, which reads
/// `close_label` to a screen reader, or Android's back gesture, and the page with
/// `window.<bridge>.dismiss()`, the only call it gets (`bridge` is a plain ASCII name). [`web_closed`]
/// says when either of them did.
///
/// On Android DOM storage, the cache and other sites' cookies are off, and the site's own cookies
/// stay in the app's cookie store. On iOS the page has a store of its own that goes with it.
///
/// `trust`, a PEM certificate or empty, is an extra authority for a development server on Android: a
/// certificate it signed directly is accepted beside the system's, from the host of `url` only. iOS
/// doesn't read it: add the authority to the simulator with `xcrun simctl keychain <udid>
/// add-root-cert`.
///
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

/// What the user or the page closed, oldest first; `None` when there is no more. The app's own
/// [`web_close`], or a page shown in place of another, is not told. Android doesn't tell of a
/// sign-in.
pub fn web_closed() -> Option<WebClosed> {
    let mut web = web();
    (!web.closed.is_empty()).then(|| web.closed.remove(0))
}

/// Opens an http or https `url` in the system's in-app browser: Custom Tabs on Android, or the
/// browser when none supports them, and a Safari view on iOS. An error for any other scheme or with
/// no browser.
pub fn web_tab(url: &str) -> Result<(), &'static str> {
    tab(url)
}

/// Opens a sign-in `url` in a private in-app browser, which shares no cookies with the browser: on
/// Android Chrome's Auth Tab where the browser keeps it ephemeral, else Custom Tabs, ephemeral where
/// the browser offers it; on iOS an `ASWebAuthenticationSession`. When the sign-in redirects to a
/// `scheme://host` listed in `redirects` in birlinn.toml, it closes and the redirect URL reaches the
/// app through Rune's `on_open_url`. iOS takes one redirect scheme, and any host of it. Closed with
/// no redirect, iOS says so through [`web_closed`], running `wake`; Android tells the app nothing. An
/// error for a scheme other than http or https, with no browser, or on iOS without a single redirect
/// scheme.
pub fn web_auth(url: &str, wake: &rune::Waker) -> Result<(), &'static str> {
    web().wake = Some(std::sync::Arc::clone(wake));
    auth(url)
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
fn tab(url: &str) -> Result<(), &'static str> {
    open("openTab", url)
}

#[cfg(target_os = "android")]
fn auth(url: &str) -> Result<(), &'static str> {
    open("openAuth", url)
}

#[cfg(target_os = "android")]
fn open(method: &str, url: &str) -> Result<(), &'static str> {
    if crate::host::call(method, "(Ljava/lang/String;)Z", &[url]) {
        Ok(())
    } else {
        Err("could not open the page")
    }
}

#[cfg(target_os = "ios")]
fn show(url: &str, bridge: &str, close_label: &str, _: &str) -> Result<(), &'static str> {
    ios::show(url, bridge, close_label)
}

#[cfg(target_os = "ios")]
use ios::{auth, close, tab};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn show(_: &str, _: &str, _: &str, _: &str) -> Result<(), &'static str> {
    Err("unsupported")
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn close() {}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn tab(_: &str) -> Result<(), &'static str> {
    Err("unsupported")
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn auth(_: &str) -> Result<(), &'static str> {
    Err("unsupported")
}

/// Whether iOS loads `link` in the web view, as Android's does: what a frame loads, the first page
/// and its web redirects, and a jump within the page `here`. Anything else is the app's.
#[cfg(any(target_os = "ios", test))]
fn stays(whole_page: bool, loaded: bool, link: &str, here: &str) -> bool {
    let first = !loaded && (link.starts_with("https:") || link.starts_with("http:"));
    let jump = link
        .split_once('#')
        .is_some_and(|(page, _)| here.split('#').next() == Some(page));
    !whole_page || first || jump
}

#[cfg(any(target_os = "android", target_os = "ios", test))]
fn tapped(url: String) {
    told(|web| web.links.push(url));
}

#[cfg(any(target_os = "android", target_os = "ios", test))]
fn closed(what: WebClosed) {
    told(|web| web.closed.push(what));
}

#[cfg(any(target_os = "android", target_os = "ios", test))]
fn told(add: impl FnOnce(&mut Web)) {
    let wake = {
        let mut web = web();
        add(&mut web);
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

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_host_BirlinnWeb_closed(
    _: jni::JNIEnv,
    _: jni::objects::JClass,
) {
    closed(WebClosed::Page);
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

        assert_eq!(web_closed(), None);
        closed(WebClosed::Page);
        closed(WebClosed::SignIn);
        assert_eq!(woken.load(Ordering::SeqCst), 4);
        assert_eq!(web_closed(), Some(WebClosed::Page));
        assert_eq!(web_closed(), Some(WebClosed::SignIn));
        assert_eq!(web_closed(), None);
    }

    #[test]
    fn the_first_page_its_redirects_and_its_frames_stay_and_the_rest_is_the_apps() {
        let page = "https://a.com/m";
        assert!(stays(true, false, page, ""));
        assert!(stays(true, false, "http://a.com/moved", page));
        assert!(!stays(true, false, "app://home", page));
        assert!(!stays(true, true, "https://a.com/next", page));
        assert!(
            !stays(true, true, page, page),
            "the page's own address again"
        );
        assert!(stays(
            true,
            true,
            "https://a.com/m#end",
            "https://a.com/m#top"
        ));
        assert!(!stays(true, true, "https://b.com/#end", page));
        assert!(stays(false, true, "https://ads.com/frame", page));
        assert!(stays(false, true, "about:blank", page));
    }
}
