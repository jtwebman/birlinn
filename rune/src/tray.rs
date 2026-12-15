//! One optional status icon per provider. Keep the provider alive for as
//! long as the icon is needed. Dropping it also unregisters the icon.
use birlinn::{
    Provider, Service,
    plugins::{Contract, Plugin},
};
use rune::Tray;
pub use rune::{TrayError, TrayEvent, TrayIcon, TrayItem, TraySpec};
use std::sync::Arc;

/// A tray is independent of the window. Closing a window never implicitly
/// means "hide to tray". An app must have another way back if a host exits.
pub struct TrayV1;

impl Contract for TrayV1 {
    const ID: &'static str = "dev.birlinn.tray";
    const VERSION: u16 = 1;
}

impl Service for TrayV1 {
    type Request = Request;
    type Response = Status;
    type Error = Error;
}

pub enum Request {
    Install(TraySpec),
    SetMenu(Vec<TrayItem>),
    SetTooltip(String),
    SetIcon(TrayIcon),
    Status,
    Remove,
}

/// Registered means the desktop accepted the icon. It may be in overflow.
#[derive(Debug, Eq, PartialEq, Clone, Copy)]
pub enum Status {
    Absent,
    WaitingForHost,
    Registered,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    AlreadyInstalled,
    NotInstalled,
    Platform(TrayError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyInstalled => f.write_str("tray icon already installed"),
            Self::NotInstalled => f.write_str("tray icon not installed"),
            Self::Platform(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for Error {}

/// Install on the main thread on macOS. Callbacks can arrive on a platform
/// thread. Send work to the window with an `AppHandle`.
pub struct NativeTray {
    icon: Option<Tray>,
    events: Arc<dyn Fn(TrayEvent) + Send + Sync>,
}

impl NativeTray {
    /// Register the native implementation in an application-owned registry.
    /// Starting the provider does not create an icon until the first install.
    pub fn plugin(events: impl Fn(TrayEvent) + Send + Sync + 'static) -> Plugin {
        Plugin::new::<TrayV1, _>("native", move |_| Ok(Self::new(events)))
    }

    pub fn new(events: impl Fn(TrayEvent) + Send + Sync + 'static) -> Self {
        Self {
            icon: None,
            events: Arc::new(events),
        }
    }

    fn installed(&self) -> Result<&Tray, Error> {
        self.icon.as_ref().ok_or(Error::NotInstalled)
    }

    fn status(&self) -> Status {
        match &self.icon {
            None => Status::Absent,
            Some(icon) => match icon.host_shown() {
                Some(true) => Status::Registered,
                Some(false) => Status::WaitingForHost,
                None => Status::Unknown,
            },
        }
    }
}

impl Provider<TrayV1> for NativeTray {
    fn handle(&mut self, request: Request) -> Result<Status, Error> {
        match request {
            Request::Install(spec) => {
                if self.icon.is_some() {
                    return Err(Error::AlreadyInstalled);
                }
                let events = self.events.clone();
                self.icon =
                    Some(Tray::new(spec, move |event| events(event)).map_err(Error::Platform)?);
            }
            Request::SetMenu(menu) => self.installed()?.set_menu(menu),
            Request::SetTooltip(label) => self.installed()?.set_tooltip(label),
            Request::SetIcon(icon) => self.installed()?.set_icon(icon).map_err(Error::Platform)?,
            Request::Status => (),
            Request::Remove => self.icon = None,
        }
        Ok(self.status())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install(icon: TrayIcon) -> Request {
        Request::Install(TraySpec::new("dev.birlinn.test", "Birlinn tray test", icon))
    }

    #[test]
    fn failed_install_and_repeated_removal_leave_no_icon() {
        let mut tray = NativeTray::new(|_| {});
        assert_eq!(tray.handle(Request::Status), Ok(Status::Absent));
        assert_eq!(
            tray.handle(Request::SetMenu(vec![])),
            Err(Error::NotInstalled)
        );
        assert!(matches!(
            tray.handle(install(TrayIcon::rgba(8, 8, vec![]))),
            Err(Error::Platform(_))
        ));
        assert_eq!(tray.handle(Request::Status), Ok(Status::Absent));
        for _ in 0..2 {
            assert_eq!(tray.handle(Request::Remove), Ok(Status::Absent));
        }
    }

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    #[test]
    #[ignore = "needs a running desktop or a Linux session bus"]
    fn native_lifecycle() {
        let mut tray = NativeTray::new(|_| {});
        let icon = || TrayIcon::rgba(16, 16, [40, 155, 144, 255].repeat(256));
        // Linux resolves the initial StatusNotifierWatcher query asynchronously.
        let mut initial = tray.handle(install(icon())).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while initial == Status::Unknown && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
            initial = tray.handle(Request::Status).unwrap();
        }
        eprintln!("Tray host state {initial:?}");
        assert!(matches!(
            initial,
            Status::WaitingForHost | Status::Registered
        ));
        assert_eq!(tray.handle(install(icon())), Err(Error::AlreadyInstalled));
        tray.handle(Request::SetTooltip("Preview".into())).unwrap();
        tray.handle(Request::SetIcon(icon())).unwrap();
        tray.handle(Request::SetMenu(vec![TrayItem::check(
            "active", "Active", true,
        )]))
        .unwrap();
        assert_eq!(tray.handle(Request::Remove), Ok(Status::Absent));
    }
}
