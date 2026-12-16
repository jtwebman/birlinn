use crate::domain::Counter;
use birlinn::{
    Provider, Service,
    plugins::{Registry, Services},
};

pub struct CountV1;
impl Service for CountV1 {
    type Request = u32;
    type Response = u32;
    type Error = std::convert::Infallible;
}
impl Provider<CountV1> for Counter {
    fn handle(&mut self, step: u32) -> Result<u32, std::convert::Infallible> {
        Ok(self.increment(step))
    }
}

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
