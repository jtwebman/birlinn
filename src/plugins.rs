//! Optional, typed registration for plugins compiled into the application.
//!
//! Register factories at startup. Each service contract has its own marker
//! type and major version. A local implementation uses the same API as one
//! from another crate. Drop [`Services`] to release providers in reverse order.
//!
//! ```
//! use birlinn::{Provider, Service};
//! use birlinn::plugins::{Availability, Contract, Plugin, Registry};
//!
//! struct ReadV1;
//! impl Service for ReadV1 {
//!     type Request = ();
//!     type Response = u32;
//!     type Error = std::convert::Infallible;
//! }
//! impl Contract for ReadV1 {
//!     const ID: &'static str = "org.example.read";
//!     const VERSION: u16 = 1;
//! }
//! struct Local;
//! impl Provider<ReadV1> for Local {
//!     fn handle(&mut self, _: ()) -> Result<u32, std::convert::Infallible> { Ok(42) }
//! }
//!
//! let mut registry = Registry::new();
//! registry.require::<ReadV1>();
//! registry.register(Plugin::new::<ReadV1, _>("local", |_| Ok(Local)));
//! let services = registry.start().unwrap();
//! assert_eq!(services.availability::<ReadV1>(), Some(Availability::Ready));
//! assert_eq!(services.get::<ReadV1>().unwrap().call(()), Ok(42));
//! ```

mod plan;
pub use plan::StartError;

use crate::{Provider, Service};
use std::{
    any::{Any, TypeId},
    cell::RefCell,
    error::Error,
    fmt,
    rc::{Rc, Weak},
    sync::{Arc, Mutex, Weak as SyncWeak},
};

/// A public service contract. Use the same ID and a new marker and version
/// for a breaking change. A different implementation can keep the version.
pub trait Contract: Service + 'static {
    /// A dotted, namespaced identifier, for example `org.example.capture`.
    const ID: &'static str;
    /// A positive major version. Versions are matched exactly.
    const VERSION: u16;
}

/// A name and version for reports and diagnostics. Calls also require the
/// exact Rust marker type, even if two packages declare the same ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContractId {
    pub id: &'static str,
    pub version: u16,
}

impl fmt::Display for ContractId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} v{}", self.id, self.version)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    contract: ContractId,
    rust: TypeId,
}

fn key<S: Contract>() -> Key {
    Key {
        contract: ContractId {
            id: S::ID,
            version: S::VERSION,
        },
        rust: TypeId::of::<S>(),
    }
}

/// State of a registered provider. An omitted provider has no state.
/// Check the result of each call even after observing `Ready`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Availability {
    Ready,
    Starting,
    Unsupported,
    MissingHardware,
    /// The user must configure the service in system settings before it can run.
    SetupRequired,
    PermissionRequired,
    PermissionDenied,
    TemporarilyUnavailable,
}

type Wake = Arc<dyn Fn() + Send + Sync>;

struct State {
    current: Mutex<Availability>,
    wake: Option<Wake>,
}

/// A provider can give this weak, thread-safe publisher to native callbacks.
/// A status update never extends the lifetime of the provider.
#[derive(Clone)]
pub struct Status(SyncWeak<State>);

impl Status {
    /// Wake the app once per transition. Returns false for a repeated value
    /// or an update after shutdown. The wake callback runs on the caller's thread.
    pub fn set(&self, state: Availability) -> bool {
        let Some(shared) = self.0.upgrade() else {
            return false;
        };
        {
            let mut current = shared.current.lock().unwrap();
            if *current == state {
                return false;
            }
            *current = state;
        }
        if let Some(wake) = &shared.wake {
            wake();
        }
        true
    }
}

/// A handle has no ownership of the service. It can be stored in a
/// dependent provider and can safely outlive the registry's running scope.
pub struct Handle<S: Contract>(Weak<RefCell<dyn Provider<S>>>);

impl<S: Contract> Clone for Handle<S> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<S: Contract> Handle<S> {
    /// Run on the provider's owning thread. Permission requests and other
    /// recovery operations can still be sent while a service is unavailable.
    pub fn call(&self, request: S::Request) -> Result<S::Response, CallError<S::Error>> {
        let owner = self.0.upgrade().ok_or(CallError::Closed)?;
        let mut provider = owner.try_borrow_mut().map_err(|_| CallError::Busy)?;
        provider.handle(request).map_err(CallError::Provider)
    }
}

/// A recursive call to a busy service is rejected without panicking.
#[derive(Debug, PartialEq, Eq)]
pub enum CallError<E> {
    Closed,
    Busy,
    Provider(E),
}

impl<E: fmt::Display> fmt::Display for CallError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => f.write_str("provider has stopped"),
            Self::Busy => f.write_str("provider is already handling a request"),
            Self::Provider(e) => e.fmt(f),
        }
    }
}

impl<E: Error + 'static> Error for CallError<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Provider(e) => Some(e),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Dependency {
    key: Key,
    required: bool,
}

/// Access to the dependencies declared on this factory.
pub struct Context<'a> {
    dependencies: &'a [Dependency],
    services: &'a Services,
    status: Status,
}

impl Context<'_> {
    /// Publish status changes from this provider. The initial state is `Ready`.
    pub fn status(&self) -> Status {
        self.status.clone()
    }

    /// Look up a declared dependency. An absent optional dependency is
    /// `Ok(None)`. Undeclared dependencies always produce an error.
    pub fn optional<S: Contract>(&self) -> Result<Option<Handle<S>>, StartError> {
        if !self.dependencies.iter().any(|d| d.key == key::<S>()) {
            return Err(StartError::Undeclared(key::<S>().contract));
        }
        Ok(self.services.get::<S>())
    }

    /// Obtain a dependency guaranteed by [`Plugin::requires`].
    pub fn get<S: Contract>(&self) -> Result<Handle<S>, StartError> {
        self.optional::<S>()?
            .ok_or(StartError::Missing(key::<S>().contract))
    }
}

type Factory = Box<dyn FnOnce(&Context<'_>) -> Result<Box<dyn Any>, Box<dyn Error>>>;

/// A single provider factory. A package can register several factories.
/// Only the selected implementations are constructed.
pub struct Plugin {
    key: Key,
    name: &'static str,
    dependencies: Vec<Dependency>,
    start: Factory,
}

impl Plugin {
    /// `name` identifies a provider within this contract and version.
    /// Keep resource acquisition inside `start` so validation runs first.
    pub fn new<S: Contract, P: Provider<S> + 'static>(
        name: &'static str,
        start: impl FnOnce(&Context<'_>) -> Result<P, Box<dyn Error>> + 'static,
    ) -> Self {
        Self {
            key: key::<S>(),
            name,
            dependencies: Vec::new(),
            start: Box::new(move |ctx| {
                let provider: Rc<RefCell<dyn Provider<S>>> = Rc::new(RefCell::new(start(ctx)?));
                Ok(Box::new(provider))
            }),
        }
    }

    /// The dependency must start before this provider.
    pub fn requires<S: Contract>(mut self) -> Self {
        self.dependencies.push(Dependency {
            key: key::<S>(),
            required: true,
        });
        self
    }

    /// Start this dependency first when present. Its absence is allowed.
    pub fn optional<S: Contract>(mut self) -> Self {
        self.dependencies.push(Dependency {
            key: key::<S>(),
            required: false,
        });
        self
    }
}

/// Collect declarations, choose providers and start a single application scope.
#[derive(Default)]
pub struct Registry {
    plugins: Vec<Plugin>,
    required: Vec<Key>,
    choices: Vec<(Key, &'static str)>,
    wake: Option<Wake>,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, plugin: Plugin) {
        self.plugins.push(plugin);
    }

    /// Declare a service that the application needs at startup.
    pub fn require<S: Contract>(&mut self) {
        self.required.push(key::<S>());
    }

    /// Require this provider by name. A later selection replaces an earlier one.
    pub fn select<S: Contract>(&mut self, name: &'static str) {
        self.choices.retain(|(k, _)| *k != key::<S>());
        self.choices.push((key::<S>(), name));
    }

    /// Schedule a UI refresh when any provider changes availability.
    /// The callback may run during startup or on a native callback thread.
    pub fn on_change(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        self.wake = Some(Arc::new(wake));
    }

    /// Validate the full graph before calling any factory. A failed factory
    /// rolls back all earlier providers in reverse start order.
    pub fn start(self) -> Result<Services, StartError> {
        let wake = self.wake.clone();
        let mut services = Services(Vec::new());
        for plugin in self.resolve()? {
            let state = Arc::new(State {
                current: Mutex::new(Availability::Ready),
                wake: wake.clone(),
            });
            let ctx = Context {
                dependencies: &plugin.dependencies,
                services: &services,
                status: Status(Arc::downgrade(&state)),
            };
            let provider = (plugin.start)(&ctx).map_err(|source| StartError::Factory {
                contract: plugin.key.contract,
                name: plugin.name,
                source,
            })?;
            services.0.push(Instance {
                key: plugin.key,
                name: plugin.name,
                state,
                provider,
            });
        }
        Ok(services)
    }
}

struct Instance {
    key: Key,
    name: &'static str,
    state: Arc<State>,
    provider: Box<dyn Any>,
}

/// The running providers on the owning thread. Use a provider's `Drop`
/// implementation to release native handles and detach callbacks.
pub struct Services(Vec<Instance>);

impl Services {
    fn find<S: Contract>(&self) -> Option<&Instance> {
        self.0.iter().find(|i| i.key == key::<S>())
    }

    /// A missing service returns `None`. Handles are cheap to clone.
    pub fn get<S: Contract>(&self) -> Option<Handle<S>> {
        let provider = self
            .find::<S>()?
            .provider
            .downcast_ref::<Rc<RefCell<dyn Provider<S>>>>()?;
        Some(Handle(Rc::downgrade(provider)))
    }

    /// `None` means this contract was omitted from this scope.
    pub fn availability<S: Contract>(&self) -> Option<Availability> {
        Some(*self.find::<S>()?.state.current.lock().unwrap())
    }

    /// Report the selected provider for each contract in startup order.
    pub fn providers(&self) -> impl Iterator<Item = (ContractId, &'static str)> + '_ {
        self.0.iter().map(|i| (i.key.contract, i.name))
    }
}

impl Drop for Services {
    fn drop(&mut self) {
        while self.0.pop().is_some() {}
    }
}
