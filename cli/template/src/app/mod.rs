use crate::{domain::Counter, services};
use birlinn::{Provider, plugins::Services};

pub const API: Option<&str> = option_env!("BIRLINN_API");
pub const ENVIRONMENT: Option<&str> = option_env!("BIRLINN_ENV");

#[derive(Default)]
pub struct State {
    counter: Counter,
    pub value: u32,
    pub devices: Option<Services>,
}

impl State {
    pub fn setup(&mut self, wake: rune::Waker) {
        self.devices = Some(services::start(wake));
    }
    pub fn add(&mut self) {
        self.value = self.counter.handle(1).unwrap();
    }
}
