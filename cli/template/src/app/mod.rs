use crate::{domain::Counter, services};
use birlinn::{Provider, plugins::Services};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub const API: Option<&str> = option_env!("BIRLINN_API");
pub const ENVIRONMENT: Option<&str> = option_env!("BIRLINN_ENV");

#[derive(Default)]
pub struct State {
    counter: Counter,
    pub value: u32,
    devices_changed: Arc<AtomicBool>,
    pub devices: Option<Services>,
}

impl State {
    pub fn setup(&mut self, wake: rune::Waker) {
        let changed = self.devices_changed.clone();
        self.devices = Some(services::start(Arc::new(move || {
            changed.store(true, Ordering::Release);
            wake();
        })));
    }
    pub fn poll(&mut self) -> bool {
        self.devices_changed.swap(false, Ordering::AcqRel)
    }
    #[cfg(feature = "network")]
    pub fn update_network(&self, status: rune::NetworkStatus) {
        if let Some(devices) = &self.devices {
            services::update_network(devices, status);
        }
    }
    pub fn add(&mut self) {
        self.value = self.counter.handle(1).unwrap();
    }
}
