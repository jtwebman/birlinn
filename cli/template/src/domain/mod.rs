//! The domain has no UI or native dependencies.
#[derive(Default)]
pub struct Counter(u32);
impl Counter {
    pub fn increment(&mut self, step: u32) -> u32 {
        self.0 = self.0.saturating_add(step);
        self.0
    }
}
