use birlinn::{Provider, Service};

struct CounterV1;

impl Service for CounterV1 {
    type Request = i32;
    type Response = i32;
    type Error = &'static str;
}

#[derive(Default)]
struct Counter(i32);

impl Provider<CounterV1> for Counter {
    fn handle(&mut self, increment: i32) -> Result<i32, &'static str> {
        self.0 = self.0.checked_add(increment).ok_or("overflow")?;
        Ok(self.0)
    }
}

#[test]
fn consumer_can_swap_providers() {
    struct Preview;
    impl Provider<CounterV1> for Preview {
        fn handle(&mut self, _: i32) -> Result<i32, &'static str> {
            Ok(42)
        }
    }
    fn next(provider: &mut impl Provider<CounterV1>) -> Result<i32, &'static str> {
        provider.handle(1)
    }
    assert_eq!(next(&mut Counter::default()), Ok(1));
    assert_eq!(next(&mut Preview), Ok(42));
}

#[cfg(feature = "worker")]
mod threaded {
    use super::*;
    use birlinn::worker::{SubmitError, Worker, WorkerError};
    use std::sync::mpsc;
    use std::time::Duration;

    const TIMEOUT: Duration = Duration::from_secs(5);

    #[test]
    fn wakes_after_reply_and_rejects_duplicates_until_polled() {
        let (tx, rx) = mpsc::channel();
        let mut worker =
            Worker::<CounterV1>::spawn(Counter::default(), move || tx.send(()).unwrap()).unwrap();
        assert_eq!(worker.poll(), None);
        worker.submit(5).unwrap();
        rx.recv_timeout(TIMEOUT).unwrap();
        assert!(worker.is_busy());
        assert_eq!(worker.submit(7), Err(SubmitError::Busy(7)));
        assert_eq!(worker.poll(), Some(Ok(5)));
        assert!(!worker.is_busy());
        assert_eq!(worker.poll(), None);

        worker.submit(i32::MAX).unwrap();
        rx.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(worker.poll(), Some(Err(WorkerError::Provider("overflow"))));
        worker.submit(7).unwrap();
        rx.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(worker.poll(), Some(Ok(12)));
    }

    #[test]
    fn provider_panic_wakes_the_caller_and_ends_the_worker() {
        struct Broken;
        impl Provider<CounterV1> for Broken {
            fn handle(&mut self, _: i32) -> Result<i32, &'static str> {
                panic!("provider failed")
            }
        }
        let (tx, rx) = mpsc::channel();
        let mut worker = Worker::<CounterV1>::spawn(Broken, move || tx.send(()).unwrap()).unwrap();
        worker.submit(1).unwrap();
        rx.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(worker.poll(), Some(Err(WorkerError::Stopped)));
        assert_eq!(worker.poll(), None);
        assert_eq!(worker.submit(2), Err(SubmitError::Stopped(2)));
    }

    #[test]
    fn dropping_handle_allows_accepted_work_to_complete() {
        struct Delayed(mpsc::Receiver<()>, mpsc::Sender<i32>);
        impl Provider<CounterV1> for Delayed {
            fn handle(&mut self, n: i32) -> Result<i32, &'static str> {
                self.0.recv_timeout(TIMEOUT).unwrap();
                self.1.send(n).unwrap();
                Ok(n)
            }
        }
        let (release, wait) = mpsc::channel();
        let (sent, received) = mpsc::channel();
        let mut worker = Worker::<CounterV1>::spawn(Delayed(wait, sent), || {}).unwrap();
        worker.submit(42).unwrap();
        assert_eq!(worker.poll(), None);
        drop(worker);
        release.send(()).unwrap();
        assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), 42);
        assert_eq!(
            received.recv_timeout(TIMEOUT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }
}
