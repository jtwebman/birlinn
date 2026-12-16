use birlinn::plugins::{Registry, Services};

pub fn start(wake: rune::Waker) -> Services {
    let mut registry = Registry::new();
    birlinn_native::register(&mut registry, wake.clone());
    registry.on_change(move || wake());
    registry.start().expect("valid service registrations")
}

#[cfg(feature = "network")]
pub fn update_network(services: &Services, status: rune::NetworkStatus) {
    use birlinn_native::{Network, NetworkV1};
    if let Some(handle) = services.get::<NetworkV1>() {
        let _ = handle.call(Network::Update(status));
    }
}
