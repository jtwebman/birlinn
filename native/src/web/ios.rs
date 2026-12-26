//! The web view in a page of its own, the Safari view and the sign-in session on iOS.
use super::{WebClosed, closed, stays, tapped};
use crate::uikit::{class, main, present, top};
use block2::{DynBlock, RcBlock};
use objc2::encode::{Encode, Encoding};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, Bool, NSObject};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, extern_class, msg_send, sel,
};
use objc2_foundation::{NSBundle, NSPoint, NSRect, NSSize, NSString, NSURL};
use std::cell::{Cell, RefCell};

#[link(name = "AuthenticationServices", kind = "framework")]
unsafe extern "C" {}
#[link(name = "SafariServices", kind = "framework")]
unsafe extern "C" {}
#[link(name = "WebKit", kind = "framework")]
unsafe extern "C" {}

const FAILED: &str = "could not show the page";
/// The close button's edge and its margin, as the Android page's.
const CLOSE: f64 = 40.;
const MARGIN: f64 = 8.;
/// The script message the page's `dismiss()` posts.
const HANDLER: &str = "birlinn";

/// UIKit's `UIEdgeInsets`.
#[repr(C)]
struct Insets {
    top: f64,
    left: f64,
    bottom: f64,
    right: f64,
}
// SAFETY: four CGFloats, as UIKit declares it.
unsafe impl Encode for Insets {
    const ENCODING: Encoding = Encoding::Struct("UIEdgeInsets", &[const { Encoding::Double }; 4]);
}

extern_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct UIViewController;
);

struct Page {
    web: Retained<AnyObject>,
    button: Retained<AnyObject>,
    loaded: Cell<bool>,
}

thread_local! {
    static PAGE: RefCell<Option<Retained<WebPage>>> = const { RefCell::new(None) };
    /// The sign-in session with the anchor it only holds weakly, and which one it is.
    static SIGN_IN: RefCell<Option<SignIn>> = const { RefCell::new(None) };
    static SIGN_INS: Cell<u64> = const { Cell::new(0) };
}

struct SignIn {
    id: u64,
    session: Retained<AnyObject>,
    _anchor: Retained<Anchor>,
}

define_class!(
    // SAFETY: UIViewController is made to be subclassed, and each override calls or needs no super.
    #[unsafe(super(UIViewController))]
    #[thread_kind = MainThreadOnly]
    #[name = "BirlinnWebPage"]
    #[ivars = Page]
    struct WebPage;

    impl WebPage {
        #[unsafe(method(viewDidLayoutSubviews))]
        fn laid_out(&self) {
            // SAFETY: main thread; the view and its two subviews are live.
            unsafe {
                let _: () = msg_send![super(self), viewDidLayoutSubviews];
                let view: Retained<AnyObject> = msg_send![self, view];
                let bounds: NSRect = msg_send![&*view, bounds];
                let safe: Insets = msg_send![&*view, safeAreaInsets];
                let web = NSRect::new(
                    NSPoint::new(safe.left, safe.top),
                    NSSize::new(
                        bounds.size.width - safe.left - safe.right,
                        bounds.size.height - safe.top - safe.bottom,
                    ),
                );
                let button = NSRect::new(
                    NSPoint::new(
                        bounds.size.width - safe.right - MARGIN - CLOSE,
                        safe.top + MARGIN,
                    ),
                    NSSize::new(CLOSE, CLOSE),
                );
                let _: () = msg_send![&*self.ivars().web, setFrame: web];
                let _: () = msg_send![&*self.ivars().button, setFrame: button];
            }
        }

        // UIKit holds a page back until the one before it has slid away, so one may come up closed.
        #[unsafe(method(viewDidAppear:))]
        fn appeared(&self, animated: Bool) {
            // SAFETY: main thread, UIKit's own call passed on.
            let _: () = unsafe { msg_send![super(self), viewDidAppear: animated] };
            if !self.current() {
                self.put_away(false);
            }
        }

        // UIStatusBarStyleLightContent, over the black behind the page.
        #[unsafe(method(preferredStatusBarStyle))]
        fn status_bar(&self) -> isize {
            1
        }

        #[unsafe(method(accessibilityPerformEscape))]
        fn escaped(&self) -> Bool {
            self.leave();
            Bool::YES
        }

        #[unsafe(method(close))]
        fn pressed(&self) {
            self.leave();
        }

        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn posted(&self, _: &AnyObject, message: &AnyObject) {
            // SAFETY: WebKit hands a live WKScriptMessage on the main thread.
            let asked: bool = unsafe {
                let frame: Retained<AnyObject> = msg_send![message, frameInfo];
                msg_send![&*frame, isMainFrame]
            };
            if asked {
                self.leave();
            }
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, _: &AnyObject, _: Option<&AnyObject>) {
            self.ivars().loaded.set(true);
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn failed(&self, _: &AnyObject, _: Option<&AnyObject>, _: &AnyObject) {
            self.ivars().loaded.set(true);
        }

        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(&self, web: &AnyObject, action: &AnyObject, answer: &DynBlock<dyn Fn(isize)>) {
            // SAFETY: WebKit hands live objects on the main thread and waits for one answer.
            let (window, whole, link, here) = unsafe {
                // A link for a new window has no frame yet, and nothing here opens one.
                let frame: Option<Retained<AnyObject>> = msg_send![action, targetFrame];
                let window = frame.is_none();
                let whole = frame.is_none_or(|frame| msg_send![&*frame, isMainFrame]);
                let request: Retained<AnyObject> = msg_send![action, request];
                let link: Option<Retained<NSURL>> = msg_send![&*request, URL];
                let here: Option<Retained<NSURL>> = msg_send![web, URL];
                (window, whole, address(link), address(here))
            };
            let stays = !window && stays(whole, self.ivars().loaded.get(), &link, &here);
            answer.call((isize::from(stays),));
            if !stays && !link.is_empty() && self.current() {
                tapped(link);
            }
        }
    }
);

define_class!(
    // SAFETY: NSObject has no rules for its subclasses.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "BirlinnSignInAnchor"]
    #[ivars = Retained<AnyObject>]
    struct Anchor;

    impl Anchor {
        #[unsafe(method_id(presentationAnchorForWebAuthenticationSession:))]
        fn window(&self, _: &AnyObject) -> Retained<AnyObject> {
            self.ivars().clone()
        }
    }
);

fn address(url: Option<Retained<NSURL>>) -> String {
    url.and_then(|url| url.absoluteString())
        .map(|url| url.to_string())
        .unwrap_or_default()
}

/// `url` for the views that take only web links, and raise on any other.
fn web_link(url: &str) -> Option<Retained<NSURL>> {
    let url = NSURL::URLWithString(&NSString::from_str(url))?;
    let scheme = url.scheme()?.to_string();
    (scheme == "https" || scheme == "http").then_some(url)
}

impl WebPage {
    /// Whether this is the page shown, not one closed or replaced on its way in or out.
    fn current(&self) -> bool {
        PAGE.with_borrow(|page| page.as_deref().is_some_and(|page| std::ptr::eq(page, self)))
    }

    /// Closes the page for the person or the page itself.
    fn leave(&self) {
        if self.current() {
            close_now(true);
            closed(WebClosed::Page);
        }
    }

    fn put_away(&self, animated: bool) {
        // SAFETY: main thread, as the page is only used on it; the configuration's controller is the
        // one the page was added to, which holds the page until it is taken out.
        unsafe {
            let web = &*self.ivars().web;
            let _: () = msg_send![web, stopLoading];
            let config: Retained<AnyObject> = msg_send![web, configuration];
            let scripts: Retained<AnyObject> = msg_send![&*config, userContentController];
            let _: () = msg_send![&*scripts,
                removeScriptMessageHandlerForName: &*NSString::from_str(HANDLER)];
            let under: Option<Retained<AnyObject>> = msg_send![self, presentingViewController];
            if let Some(under) = under {
                let _: () = msg_send![&*under, dismissViewControllerAnimated: animated,
                    completion: std::ptr::null::<AnyObject>()];
            }
        }
    }
}

fn page(
    url: &NSURL,
    bridge: &str,
    close_label: &str,
    here: MainThreadMarker,
) -> Option<Retained<WebPage>> {
    // SAFETY: main thread; each message goes to a live object of the class it names, with the
    // types its header declares.
    unsafe {
        let config: Retained<AnyObject> = msg_send![class(c"WKWebViewConfiguration")?, new];
        // Nothing the page stores outlives it.
        let store: Retained<AnyObject> =
            msg_send![class(c"WKWebsiteDataStore")?, nonPersistentDataStore];
        let _: () = msg_send![&*config, setWebsiteDataStore: &*store];
        // WKAudiovisualMediaTypeAll: nothing plays before a tap.
        let _: () = msg_send![&*config, setMediaTypesRequiringUserActionForPlayback: usize::MAX];
        let scripts: Retained<AnyObject> = msg_send![&*config, userContentController];
        let source = NSString::from_str(&format!(
            "window.{bridge} = {{ dismiss: function() {{ \
             window.webkit.messageHandlers.{HANDLER}.postMessage(null); }} }};"
        ));
        let script: Allocated<AnyObject> = msg_send![class(c"WKUserScript")?, alloc];
        let script: Retained<AnyObject> = msg_send![script, initWithSource: &*source,
            injectionTime: 0_isize, forMainFrameOnly: true];
        let _: () = msg_send![&*scripts, addUserScript: &*script];
        let web: Allocated<AnyObject> = msg_send![class(c"WKWebView")?, alloc];
        let web: Retained<AnyObject> =
            msg_send![web, initWithFrame: NSRect::ZERO, configuration: &*config];

        let color = class(c"UIColor")?;
        let black: Retained<AnyObject> = msg_send![color, blackColor];
        let shade: Retained<AnyObject> = msg_send![color, colorWithWhite: 0_f64, alpha: 0.5_f64];
        let button: Retained<AnyObject> = msg_send![class(c"UIButton")?, buttonWithType: 0_isize];
        let _: () =
            msg_send![&*button, setTitle: &*NSString::from_str("\u{d7}"), forState: 0_usize];
        let words: Option<Retained<AnyObject>> = msg_send![&*button, titleLabel];
        let font: Retained<AnyObject> = msg_send![class(c"UIFont")?, systemFontOfSize: 24_f64];
        if let Some(words) = words {
            let _: () = msg_send![&*words, setFont: &*font];
        }
        let _: () = msg_send![&*button, setBackgroundColor: &*shade];
        let layer: Retained<AnyObject> = msg_send![&*button, layer];
        let _: () = msg_send![&*layer, setCornerRadius: CLOSE / 2.];
        let _: () = msg_send![&*button, setAccessibilityLabel: &*NSString::from_str(close_label)];

        let page = WebPage::alloc(here).set_ivars(Page {
            web: web.clone(),
            button: button.clone(),
            loaded: Cell::new(false),
        });
        let page: Retained<WebPage> = msg_send![super(page), init];
        // UIControlEventTouchUpInside.
        let _: () = msg_send![&*button, addTarget: &*page, action: sel!(close),
            forControlEvents: 64_usize];
        let _: () = msg_send![&*web, setNavigationDelegate: &*page];
        let _: () = msg_send![&*scripts, addScriptMessageHandler: &*page,
            name: &*NSString::from_str(HANDLER)];
        let view: Retained<AnyObject> = msg_send![&*page, view];
        let _: () = msg_send![&*view, setBackgroundColor: &*black];
        let _: () = msg_send![&*view, addSubview: &*web];
        let _: () = msg_send![&*view, addSubview: &*button];
        let _: () = msg_send![&*view, setAccessibilityViewIsModal: true];
        // UIModalPresentationOverFullScreen: a full-screen page takes the app's view out of the
        // window, and Rune then stops running the app, which has links to hear of.
        let _: () = msg_send![&*page, setModalPresentationStyle: 5_isize];
        let _: () = msg_send![&*page, setModalPresentationCapturesStatusBarAppearance: true];
        let request: Retained<AnyObject> = msg_send![class(c"NSURLRequest")?, requestWithURL: url];
        let _: Option<Retained<AnyObject>> = msg_send![&*web, loadRequest: &*request];
        Some(page)
    }
}

pub(super) fn show(url: &str, bridge: &str, close_label: &str) -> Result<(), &'static str> {
    if bridge.is_empty()
        || !bridge
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err("the bridge must be a plain name");
    }
    let (url, bridge, close_label) = (url.to_owned(), bridge.to_owned(), close_label.to_owned());
    main(move |here| {
        close_now(false);
        let url = web_link(&url).ok_or(FAILED)?;
        let page = page(&url, &bridge, &close_label, here).ok_or(FAILED)?;
        PAGE.set(Some(page.clone()));
        if !present(&page, here) {
            close_now(false);
            return Err(FAILED);
        }
        Ok(())
    })
    .unwrap_or(Ok(()))
}

fn close_now(animated: bool) {
    if let Some(page) = PAGE.take() {
        page.put_away(animated);
    }
}

pub(super) fn close() {
    main(|_| close_now(true));
}

/// The system's in-app browser, which its own button closes.
pub(super) fn tab(url: &str) -> Result<(), &'static str> {
    let url = url.to_owned();
    main(move |here| {
        let url = web_link(&url).ok_or(FAILED)?;
        let safari = class(c"SFSafariViewController").ok_or(FAILED)?;
        // SAFETY: main thread; the URL is a web link, the only kind the class takes.
        let safari: Retained<AnyObject> = unsafe {
            let safari: Allocated<AnyObject> = msg_send![safari, alloc];
            msg_send![safari, initWithURL: &*url]
        };
        present(&safari, here).then_some(()).ok_or(FAILED)
    })
    .unwrap_or(Ok(()))
}

/// The scheme `redirects` in birlinn.toml share, which the CLI puts in Info.plist.
fn redirect_scheme() -> Option<Retained<NSString>> {
    NSBundle::mainBundle()
        .objectForInfoDictionaryKey(&NSString::from_str("BirlinnRedirectScheme"))?
        .downcast::<NSString>()
        .ok()
}

pub(super) fn auth(url: &str) -> Result<(), &'static str> {
    let url = url.to_owned();
    main(move |here| {
        let url = web_link(&url).ok_or(FAILED)?;
        let scheme = redirect_scheme().ok_or("no redirect scheme in birlinn.toml")?;
        let session = class(c"ASWebAuthenticationSession").ok_or(FAILED)?;
        let (window, _) = top(here).ok_or(FAILED)?;
        let id = SIGN_INS.get() + 1;
        SIGN_INS.set(id);
        let done = RcBlock::new(move |url: *mut NSURL, _: *mut AnyObject| {
            // SAFETY: the session hands a live URL, or none when it was closed.
            let link = address(unsafe { Retained::retain(url) });
            main(move |_| answered(id, &link));
        });
        // SAFETY: main thread; the session copies the block, and `SIGN_IN` keeps the anchor it
        // holds weakly for as long as the session.
        let (session, anchor, started) = unsafe {
            let session: Allocated<AnyObject> = msg_send![session, alloc];
            let session: Retained<AnyObject> = msg_send![session, initWithURL: &*url,
                callbackURLScheme: &*scheme, completionHandler: &*done];
            let anchor = Anchor::alloc(here).set_ivars(window);
            let anchor: Retained<Anchor> = msg_send![super(anchor), init];
            let _: () = msg_send![&*session, setPresentationContextProvider: &*anchor];
            let _: () = msg_send![&*session, setPrefersEphemeralWebBrowserSession: true];
            let started: bool = msg_send![&*session, start];
            (session, anchor, started)
        };
        if !started {
            return Err(FAILED);
        }
        let before = SIGN_IN.replace(Some(SignIn {
            id,
            session,
            _anchor: anchor,
        }));
        if let Some(before) = before {
            // SAFETY: main thread; cancelling a finished session does nothing.
            let _: () = unsafe { msg_send![&*before.session, cancel] };
        }
        Ok(())
    })
    .unwrap_or(Ok(()))
}

/// A session's end: its redirect, or none when the person closed it. One a later sign-in replaced
/// says nothing.
fn answered(id: u64, link: &str) {
    let current = SIGN_IN.with_borrow(|open| open.as_ref().is_some_and(|open| open.id == id));
    if !current {
        return;
    }
    SIGN_IN.take();
    if link.is_empty() {
        closed(WebClosed::SignIn);
    } else {
        rune::ios::handle_open_url(link);
    }
}
