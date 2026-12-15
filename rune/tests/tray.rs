//! Exercise the shipping adapter from a separate consumer crate.
#![cfg(feature = "tray")]

use birlinn::{
    Provider,
    plugins::{CallError, Plugin, Registry},
};
use birlinn_rune::tray::{Error, NativeTray, Request, Status, TrayV1};

struct Preview;
impl Provider<TrayV1> for Preview {
    fn handle(&mut self, _: Request) -> Result<Status, Error> {
        Ok(Status::WaitingForHost)
    }
}

#[test]
fn application_and_native_trays_use_the_same_public_contract() {
    for (choice, expected) in [
        ("native", Status::Absent),
        ("preview", Status::WaitingForHost),
    ] {
        let mut registry = Registry::new();
        registry.register(NativeTray::plugin(|_| {}));
        registry.register(Plugin::new::<TrayV1, _>("preview", |_| Ok(Preview)));
        registry.select::<TrayV1>(choice);
        let services = registry.start().unwrap();
        let tray = services.get::<TrayV1>().unwrap();
        assert_eq!(tray.call(Request::Status), Ok(expected));
        drop(services);
        assert_eq!(tray.call(Request::Status), Err(CallError::Closed));
    }
}
