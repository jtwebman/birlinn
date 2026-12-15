# Public plugin API

Enable the `plugins` Cargo feature when you want Birlinn to choose providers
and manage their lifetimes. The core still has no third-party dependencies.
A service can also be called directly through `Provider`.

## Write a provider

Put the service marker and its request, response and error types in a
small shared crate. Import that marker in each implementation. A contract's
ID and positive major version identify it in diagnostics. Rust type identity
prevents a different crate from silently impersonating the marker.

The [Lab contracts](../lab/contracts/src/lib.rs) define `NoteV1`. Here is an
app-owned implementation using that public contract.

```rust
use birlinn::{Provider, plugins::{Plugin, Registry}};
use lab_contracts::{Note, NoteV1};

#[derive(Default)]
struct Scratch(Option<String>);

impl Provider<NoteV1> for Scratch {
    fn handle(&mut self, request: Note) -> std::io::Result<Option<String>> {
        if let Note::Save(text) = request {
            self.0 = Some(text);
        }
        Ok(self.0.clone())
    }
}

fn example() -> Result<(), Box<dyn std::error::Error>> {
    let mut registry = Registry::new();
    registry.register(Plugin::new::<NoteV1, _>("scratch", |_| Ok(Scratch::default())));
    registry.register(lab_storage::plugin(std::env::temp_dir().join("lab-example")));
    registry.select::<NoteV1>("scratch");
    let services = registry.start()?;
    let notes = services.get::<NoteV1>().unwrap();
    notes.call(Note::Save("Hello".into()))?;
    assert_eq!(notes.call(Note::Read)?.as_deref(), Some("Hello"));
    Ok(())
}
```

The [file package](../lab/storage/src/lib.rs) and [native tray](../rune/src/tray.rs)
use the same factory API. Providers can keep implementation details private.
To maintain a local fork, depend on the fork by path and keep the shared
contract dependency identical. Run `cargo tree -d` if Cargo resolved two
copies of that dependency.

## Choose a provider and version

- `Registry::require::<S>()` checks that a contract is available at startup.
  `select::<S>("name")` also requires that specific provider. Without a choice,
  two factories for the same contract are ambiguous.
- Declare dependencies on the factory with `.requires::<S>()` and
  `.optional::<T>()`. Inside it, use `ctx.get::<S>()?` or
  `ctx.optional::<T>()?`. Dependency checks, version checks and cycle
  detection run before the first factory.
- Introduce a new marker such as `NoteV2` for an incompatible API. Keep the
  same namespaced ID and increment `VERSION`. Both versions can coexist.
  A V2-only installation leaves a required V1 client with
  `StartError::Incompatible`. A provider can implement both during migration.
- Keep acquisition inside the factory. Only selected factories start.
  Services drop in reverse startup order, including after a failed startup.
  Save a `Handle<S>` in the UI and keep `Services` alive for the owning scope.
  Calling a stopped service returns `Closed`. Reentrant calls return `Busy`.

## React to changes

A provider gets a thread-safe weak publisher from `ctx.status()`. Use
`status.set(Availability::PermissionRequired)` or another state when a native
callback arrives. Register a short `Registry::on_change` callback to wake the
UI. The callback may run on another thread. Handles and the running services
belong on the owning thread.

`services.availability::<S>()` returns `None` for an omitted provider.
A present provider can be starting, unsupported, missing hardware, waiting
for permission, denied permission, temporarily unavailable or ready. The
call can still fail. A permission prompt belongs behind a user action.
For long operations return a channel or use a worker so the UI stays responsive.

Runtime selection only controls construction. Use Cargo features, platform
dependencies and matching native packaging rules to exclude unused code and
permissions. [Birlinn Lab](../lab/) verifies the Android APK after packaging.

Run `cargo test --locked --all-features` for the
[external contract tests](../tests/plugins.rs). The [tray test](../rune/tests/tray.rs)
selects an app-owned replacement alongside Birlinn's native implementation.
