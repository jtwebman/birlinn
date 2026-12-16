#![cfg(feature = "plugins")]
use birlinn::{
    Provider, Service,
    plugins::{Availability, CallError, Contract, Handle, Plugin, Registry, StartError, Status},
};
use std::{cell::RefCell, rc::Rc, sync::mpsc};

macro_rules! contract {
    ($marker:ident, $id:literal, $major:literal) => {
        struct $marker;
        impl Service for $marker {
            type Request = u32;
            type Response = u32;
            type Error = &'static str;
        }
        impl Contract for $marker {
            const ID: &'static str = $id;
            const VERSION: u16 = $major;
        }
    };
}
contract!(Storage, "org.example.storage", 1);
contract!(StorageV2, "org.example.storage", 2);
contract!(Impostor, "org.example.storage", 1);
contract!(Capture, "org.example.capture", 1);
contract!(Editor, "org.example.editor", 1);
contract!(Invalid, "unnamed", 0);

struct Add(u32);
impl<S> Provider<S> for Add
where
    S: Service<Request = u32, Response = u32, Error = &'static str>,
{
    fn handle(&mut self, n: u32) -> Result<u32, &'static str> {
        n.checked_add(self.0).ok_or("overflow")
    }
}

fn storage() -> Plugin {
    Plugin::new::<Storage, _>("file", |_| Ok(Add(1)))
}

fn failure(registry: Registry) -> StartError {
    registry.start().err().expect("startup should fail")
}

#[test]
fn omitted_and_unavailable_are_distinct_and_providers_are_fallible() {
    let mut r = Registry::new();
    r.register(
        Plugin::new::<Storage, _>("file", |ctx| {
            assert!(ctx.optional::<Capture>()?.is_none());
            ctx.status().set(Availability::Starting);
            Ok(Add(2))
        })
        .optional::<Capture>(),
    );
    let running = r.start().unwrap();
    assert!(running.get::<Capture>().is_none());
    assert_eq!(running.availability::<Capture>(), None);
    assert_eq!(
        running.availability::<Storage>(),
        Some(Availability::Starting)
    );
    let handle = running.get::<Storage>().unwrap();
    assert_eq!(handle.call(u32::MAX), Err(CallError::Provider("overflow")));
    drop(running);
    assert_eq!(handle.call(1), Err(CallError::Closed));
}

#[test]
fn dependency_order_and_rollback_release_dependents_before_providers() {
    type Log = Rc<RefCell<Vec<&'static str>>>;
    struct Store(Log);
    impl Provider<Storage> for Store {
        fn handle(&mut self, n: u32) -> Result<u32, &'static str> {
            Ok(n + 1)
        }
    }
    impl Drop for Store {
        fn drop(&mut self) {
            self.0.borrow_mut().push("close store");
        }
    }
    struct Session(Handle<Storage>, Log);
    impl Provider<Editor> for Session {
        fn handle(&mut self, n: u32) -> Result<u32, &'static str> {
            self.0.call(n).map_err(|_| "missing store")
        }
    }
    impl Drop for Session {
        fn drop(&mut self) {
            assert_eq!(self.0.call(3), Ok(4));
            self.1.borrow_mut().push("close editor");
        }
    }
    for fail in [true, false] {
        let events = Log::default();
        let mut r = Registry::new();
        if fail {
            r.register(
                Plugin::new::<Capture, Add>("bad", |_| Err("busy camera".into()))
                    .requires::<Editor>(),
            );
        }
        let log = events.clone();
        r.register(
            Plugin::new::<Editor, _>("editor", move |ctx| {
                log.borrow_mut().push("editor");
                Ok(Session(ctx.get::<Storage>()?, log))
            })
            .requires::<Storage>(),
        );
        let log = events.clone();
        r.register(Plugin::new::<Storage, _>("file", move |_| {
            log.borrow_mut().push("store");
            Ok(Store(log))
        }));
        if fail {
            let err = failure(r);
            assert!(err.to_string().contains("busy camera"));
            assert!(matches!(err, StartError::Factory { name: "bad", .. }));
        } else {
            let running = r.start().unwrap();
            assert_eq!(
                running.providers().map(|(_, p)| p).collect::<Vec<_>>(),
                ["file", "editor"]
            );
            assert_eq!(running.get::<Editor>().unwrap().call(5), Ok(6));
        }
        assert_eq!(
            *events.borrow(),
            ["store", "editor", "close editor", "close store"]
        );
    }
}

#[test]
fn ambiguous_and_missing_choices_have_actionable_errors() {
    let configured = || {
        let mut r = Registry::new();
        r.register(storage());
        r.register(Plugin::new::<Storage, _>("private", |_| Ok(Add(7))));
        r
    };
    assert!(
        matches!(failure(configured()),StartError::Ambiguous{providers,..} if providers==["file","private"])
    );
    let mut r = configured();
    r.select::<Storage>("unknown");
    assert!(matches!(
        failure(r),
        StartError::UnknownProvider {
            name: "unknown",
            ..
        }
    ));
    let mut r = configured();
    r.select::<Storage>("private");
    r.register(
        Plugin::new::<Storage, Add>("unused", |_| panic!("unused factory")).requires::<Capture>(),
    );
    assert_eq!(r.start().unwrap().get::<Storage>().unwrap().call(1), Ok(8));
    let mut r = configured();
    r.register(storage());
    assert!(matches!(
        failure(r),
        StartError::Duplicate { name: "file", .. }
    ));
}

#[test]
fn required_contracts_and_dependencies_are_checked_before_startup() {
    let mut r = Registry::new();
    r.require::<Storage>();
    assert!(matches!(failure(r), StartError::Missing(_)));
    let mut r = Registry::new();
    r.register(Plugin::new::<Editor, Add>("editor", |_| {
        panic!("early side effect")
    }));
    r.register(storage().requires::<Capture>());
    assert!(matches!(failure(r), StartError::Missing(c) if c.id==Capture::ID));
    let mut r = Registry::new();
    r.register(Plugin::new::<Invalid, _>("bad", |_| Ok(Add(1))));
    assert!(matches!(failure(r), StartError::InvalidContract(_)));
    let mut r = Registry::new();
    r.register(storage());
    r.register(Plugin::new::<Editor, _>("app", |ctx| {
        let _ = ctx.get::<Storage>()?;
        Ok(Add(2))
    }));
    assert!(
        failure(r)
            .to_string()
            .contains("declare org.example.storage")
    );
}

#[test]
fn versions_can_coexist_but_never_substitute_for_each_other() {
    let mut r = Registry::new();
    r.require::<StorageV2>();
    r.register(storage());
    let err = failure(r);
    assert!(err.to_string().contains("org.example.storage v2"));
    assert!(matches!(err,StartError::Incompatible{available,..} if available==[1]));
    let mut r = Registry::new();
    r.register(storage());
    r.register(Plugin::new::<StorageV2, _>("file", |_| Ok(Add(2))));
    let services = r.start().unwrap();
    assert_eq!(services.get::<Storage>().unwrap().call(0), Ok(1));
    assert_eq!(services.get::<StorageV2>().unwrap().call(0), Ok(2));
    assert!(services.get::<Impostor>().is_none());
    let mut r = Registry::new();
    r.register(storage());
    r.register(Plugin::new::<Impostor, _>("other", |_| Ok(Add(2))));
    assert!(matches!(failure(r), StartError::ConflictingTypes(_)));
}

#[test]
fn cycle_path_excludes_other_blocked_providers() {
    let mut r = Registry::new();
    r.register(
        Plugin::new::<Editor, Add>("editor", |_| panic!("early start")).requires::<Storage>(),
    );
    r.register(storage().optional::<Capture>());
    r.register(Plugin::new::<Capture, _>("camera", |_| Ok(Add(3))).requires::<Storage>());
    let StartError::Cycle(path) = failure(r) else {
        panic!("expected a cycle")
    };
    assert_eq!(
        path.iter().map(|k| k.id).collect::<Vec<_>>(),
        [Storage::ID, Capture::ID, Storage::ID]
    );
    let mut r = Registry::new();
    r.register(storage().requires::<Storage>());
    assert!(matches!(failure(r),StartError::Cycle(path) if path.len()==2));
}

#[test]
fn availability_changes_cross_threads_and_stop_with_the_scope() {
    let (send, recv) = mpsc::channel::<Status>();
    let (signal, events) = mpsc::channel();
    let mut r = Registry::new();
    r.on_change(move || signal.send(()).unwrap());
    r.register(Plugin::new::<Capture, _>("camera", move |ctx| {
        send.send(ctx.status()).unwrap();
        Ok(Add(1))
    }));
    let running = r.start().unwrap();
    let status = recv.recv().unwrap();
    assert_eq!(running.availability::<Capture>(), Some(Availability::Ready));
    for state in [
        Availability::MissingHardware,
        Availability::SetupRequired,
        Availability::PermissionRequired,
        Availability::PermissionDenied,
        Availability::TemporarilyUnavailable,
        Availability::Ready,
    ] {
        let writer = status.clone();
        std::thread::spawn(move || {
            assert!(writer.set(state));
            assert!(!writer.set(state));
        })
        .join()
        .unwrap();
        assert_eq!(events.try_iter().count(), 1);
        assert_eq!(running.availability::<Capture>(), Some(state));
    }
    drop(running);
    assert!(!status.set(Availability::Starting));
    assert_eq!(events.try_iter().count(), 0);
}

#[test]
fn recursive_calls_fail_without_panicking() {
    struct Reenter(Rc<RefCell<Option<Handle<Storage>>>>);
    impl Provider<Storage> for Reenter {
        fn handle(&mut self, n: u32) -> Result<u32, &'static str> {
            assert_eq!(
                self.0.borrow().as_ref().unwrap().call(n),
                Err(CallError::Busy)
            );
            Ok(n)
        }
    }
    let slot = Rc::new(RefCell::new(None));
    let hook = slot.clone();
    let mut r = Registry::new();
    r.register(Plugin::new::<Storage, _>("loop", move |_| {
        Ok(Reenter(hook))
    }));
    let running = r.start().unwrap();
    let handle = running.get::<Storage>().unwrap();
    *slot.borrow_mut() = Some(handle.clone());
    assert_eq!(handle.call(2), Ok(2));
}
