mod native;
pub use native::*;

use crate::domain::Counter;
use birlinn::{Provider, Service};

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
