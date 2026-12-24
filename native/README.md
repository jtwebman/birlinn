# Birlinn native providers

Each provider uses the public [versioned plugin registry](../docs/plugins.md). The generated app calls `birlinn_native::register` during setup. It starts with no native features. Add only the features you use in `birlinn.toml` or pass `--features` to a target command.

```sh
birlinn permissions android --features photos,location
birlinn tree android --features photos,location
birlinn run android --features photos,location
```

| Feature | V1 contract | Availability and behavior |
| --- | --- | --- |
| `camera` | `CameraV1` | Android Camera2 live preview. No file is captured. Requires `CAMERA`. |
| `location` | `LocationV1` | Android foreground network fix, up to 15 seconds. Requires `ACCESS_COARSE_LOCATION`. Choose `Location::Check` for a signal or `Location::Approximate` for coordinates. |
| `biometrics` | `BiometricsV1` | Android system prompt for a strong biometric. Requires `USE_BIOMETRIC`. `SetupRequired` means no qualifying biometric is enrolled. Only a successful match sends a value. |
| `photos` | `PhotosV1` | Native photo picker on iOS and an image-filtered file picker elsewhere. No blanket Android media permission. |
| `files` | `FilesV1` | Open and save sheets for user-selected file handles. Desktop builds enable Rune dialogs. |
| `sharing` | `SharingV1` | Text chooser on Android, Rune sharing on iOS, macOS and capable browsers. Unsupported on Windows and Linux. Apps share files with Rune's `Tx::share` and `Share::file` directly; the Android host declares Rune's `RuneShareProvider` for it in every build. |
| `secure-storage` | `SecureStorageV1` | Worker for Keychain, Credential Manager, Android Keystore or Linux Secret Service. Unregistered on web. |
| `notifications` | `NotificationsV1` | Requests permission and posts a local message through Rune where available. Requires Android `POST_NOTIFICATIONS`. Remote push is outside this provider. |
| `network` | `NetworkV1` | The current network path as reported by Rune. Requires Android `ACCESS_NETWORK_STATE`. An online path does not guarantee server reachability. |
| `push` | None | Android only. `birlinn_native::push_token(&wake)` gives FCM's token once Firebase hands it over, and `wake` runs on each new one. `birlinn_native::push_tapped()` gives, once, the data of the notification the user tapped to open the app (Firebase's own `google.*`, `from` and `collapse_key` entries left out), and `wake` runs when one arrives; any app can start the activity with such extras, so check the data as a deep link. `birlinn_native::push_received()` gives the data of each push that reached the app while its library was loaded, oldest first, since the last call (at most the last 64), and `wake` runs on each: Firebase hands over a message with a `notification` payload only while the app is in the foreground, a data-only one at any time. The build links `firebase-messaging` and needs `BIRLINN_GOOGLE_SERVICES`, the path to the Firebase project's `google-services.json`, whose Android client for the app id becomes Firebase's string resources. It takes the client's first API key, as Google's gradle plugin does; `BIRLINN_GOOGLE_API_KEY_INDEX`, counted from 0 (`1` for the second), picks another when that one may not call Firebase Installations (a 403 from `firebaseinstallations.googleapis.com` in logcat). The app shows nothing itself: while it is in the background Firebase's own service shows a message with a `notification` payload under the app icon (on Android 13 and later only once `POST_NOTIFICATIONS` is granted, which `push` never asks for), and drops a data-only one. firebase-messaging merges in `INTERNET`, `ACCESS_NETWORK_STATE`, `POST_NOTIFICATIONS`, `WAKE_LOCK`, `com.google.android.c2dm.permission.RECEIVE` and the app's `DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION`, which `birlinn permissions android` lists. It pulls in Google Play services libraries under Google's SDK terms, not an open-source licence, and THIRD-PARTY.txt lists only Rust crates. |
| `web` | None | Android only. `birlinn_native::web_show(url, bridge, close_label, trust, &wake)` shows a page in a full-screen web view over the app, with a close button and the back gesture to close it. The first page and its redirects load in the view; every later link or redirect, and any to a scheme other than http or https, is cancelled and handed to the app by `web_link()`, `wake` running on each, and the view stays open until `web_close()`, the user or the page closes it (the app is not told). Form posts load in the view, as WebView never asks about them, and `javascript:` links run as the page's script. The page's only call is `window.<bridge>.dismiss()`, which closes it. Cookies from other sites, DOM storage and the cache are off and file and content URLs refused; the site's own cookies stay in the app's cookie store. `trust` is a PEM certificate, or empty, accepted beside the system's authorities when it signed the server's certificate directly, for a development server. `web_tab(url)` opens an http or https link in Custom Tabs, or the browser without them. `web_auth(url)` opens a sign-in in Chrome's Auth Tab where the browser keeps one ephemeral (Chrome and Edge 141+, Samsung Internet 28+, Firefox 143+, as flutter_web_auth_2 decides), else the same way as `web_tab`, ephemeral where the browser offers it (no cookies shared with the browser), and its redirect to one of the app's `redirects` (cli/README.md) closes the tab and reaches `on_open_url`; closing the tab tells the app nothing. Elsewhere both answer an error, so open the link in the browser. Needs the `INTERNET` permission the app's network use already declares. |
| `contacts` | None | Android only. `birlinn_native::contacts_access()` reads whether the app may read the address book: `NotAsked`, `Denied` (refused, the system will ask again), `Blocked` (refused for good; only the system settings grant it now) or `Granted`. Android reports never asked and refused for good alike, so the host remembers in its preferences that it asked; a prompt dismissed without an answer on Android 11 and later, or a permission the system reset on an unused app, also reads as `Blocked`. `contacts_request(&wake)` shows the system prompt and runs `wake` once it is answered; read `contacts_access()` again then. `contacts_read()` gives every contact with a phone number, its name and its numbers as saved (unformatted), each marked when saved with a mobile label, empty without access. `open_app_settings()` opens the app's page in the system settings, where a refused permission is granted; read the access again when the app resumes. Elsewhere access reads as `Blocked` and the calls answer an error. Requires Android `READ_CONTACTS`. |
| `app-icons` | None | Android only. Needs `icons` in `[android]` (the CLI's README). `birlinn_native::app_icon()` gives the id of the launcher icon in use, or of the one chosen to replace it, `DEFAULT_APP_ICON` for the app's own; `None` where the icon can't be switched or no activity is shown, so read it while the app is on screen and offer no choice on `None`. `app_icon_set(id)` chooses another; Android switches it when the app next leaves the screen, since disabling the launcher entry the app was opened through closes its task, and the next launch shows the new icon; a picker, chooser or Custom Tab over the app does not count as leaving. Keep every id in later releases (the CLI's README). `app_icon_mask()` gives the outline the launcher cuts icons to, as points on a 100 by 100 canvas, to draw previews in that shape. Elsewhere there is no icon and a switch answers an error. No permission. |
| `media` | None | Android only. `birlinn_native::audio_focus(true)` asks for audio focus for music (`AUDIOFOCUS_GAIN`, media usage) and answers whether it was granted; `audio_focus(false)` gives it up. While it is held, `media_events(&wake)` gives `Focus` changes and `Noisy` (the output went away, as an unplugged headset does), `wake` running on each; the system ducks the app itself on a duckable loss and says nothing, and a `Lost` focus is already given up. `now_playing(Some(&now))` shows a title, artist, picture (encoded bytes), length and play state in a media session and its notification, under a low-importance channel named by `now.channel`, a tap on it opening the app; its play, pause, next, previous, seek and stop, and those of headset and car buttons, come as `media_events`. `now_playing(None)` takes both down. Android 13 and later draw the controls from the session and show its notification without `POST_NOTIFICATIONS`; Android 12 shows the notification without buttons. Nothing keeps playing once the app is gone: there is no foreground service. Elsewhere focus reads as granted and nothing is shown. No permission. |
| `subject-isolation` | None | Android only. `birlinn_native::isolate_subject(encoded)` takes a photo (PNG, JPEG or WebP) and answers a PNG of the same size whose alpha is ML Kit's subject segmentation confidence (Play services' `play-services-mlkit-subject-segmentation`), or why not: `Unavailable`, `Preparing` (the model is still downloading), `NoSubject` or `Failed`. `subject_isolation_available()` answers whether it can run now and starts the model's download when it is missing. Both block: call them off the UI thread. An emulator answers unavailable, since the model's native code dies with SIGILL on an arm64 emulator. Elsewhere it is unavailable. The model comes from Google Play services under Google's terms, not an open-source licence. No permission. |
| `android-context` | None | Android only. Sets [ndk-context](https://crates.io/crates/ndk-context) to the JVM and application context in `onCreate`, before the app starts, for crates such as cpal that call `ndk_context::android_context()`. No permission. |

The table describes what the providers call. Platform services, runtime permissions and hardware determine what is available on a given device. A provider can be missing, unsupported, waiting for permission or unavailable at runtime. Check `services.availability::<C>()` and handle errors and cancellation.

## Request a file

With the `files` feature enabled, call the service from an explicit user action. Present the returned picker with the current Rune transaction. A cancelled selection returns `Ok(None)`.

```rust
use birlinn_native::{FileRequest, FilesV1};

fn choose(services: &birlinn::plugins::Services, tx: &mut rune::Tx) {
    let Some(files) = services.get::<FilesV1>() else { return };
    let request = FileRequest::Open(rune::FileDialogOptions::new());
    if let Ok(picker) = files.call(request) {
        picker.show(tx, |state: &mut crate::app::State, result, _| {
            if let Ok(Some(handle)) = result {
                // Use the selected handle in your app.
                let _ = (state, handle);
            }
        });
    }
}
```

## Keep the UI responsive

Keep receivers for asynchronous operations in app state and check them in `AppSpec::poll`. Treat a disconnected biometric receiver as an unsuccessful request. A successful prompt is a local confirmation, with no server identity assertion or cryptographic proof. Android sharing reports that a chooser was requested. It does not confirm delivery.

With `network` enabled, the starter and Lab forward `Network::Update(cx.network_status())` from the view. Other app code can call `Network::Read`. For the full setup, see [Lab state](../lab/src/app/mod.rs), [requests and polling](../lab/src/services/mod.rs) and [device controls](../lab/src/ui/integrations.rs).

## Replace a provider

Define a local `Provider<C>` for the contract, register it using your own provider name and select it in `Registry` before `start`. New contracts can live in app or third-party crates. Keep the contract type and version shared. A custom platform integration that needs new native source or entitlements still needs corresponding host support. The current CLI knows how to assemble the Android hooks in this package.
