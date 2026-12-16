# How an app fits together

Birlinn connects Rust business logic to platform services. In generated apps, [Rune](https://github.com/jtwebman/rune) draws the interface and handles layout, focus and input. You can also [use the core behind your own UI](/docs/ui/).

## Start with the operation

Consider a draft that can be saved locally. A request can be either a read or a write. The type system makes each possible response and error explicit.

```rust
use birlinn::Service;

pub struct NoteV1;

pub enum Note {
    Save(String),
    Read,
}

impl Service for NoteV1 {
    type Request = Note;
    type Response = Option<String>;
    type Error = std::io::Error;
}
```

A successful read that finds no prior note returns `Ok(None)`. A storage failure returns `Err`. Keep the draft intact after a failed write so the user can retry. This contract is shared by [two implementations in Lab](/docs/plugins/).

## Choose where code lives

| Area | Responsibility |
| --- | --- |
| Domain | Validate inputs and enforce the rules of the app in ordinary Rust. |
| View | Display application state and send actions from input handlers. |
| Services | Define typed requests and results shared by callers and providers. |
| Adapters | Call the operating system, translate failures and release resources. |
| Startup | Select providers, connect events and set platform-specific configuration. |

A wider window might show a list and editor side by side. A phone can present the editor separately. The save operation stays the same in both layouts.

## Keep the UI responsive

Direct `Provider::handle` and plugin `Handle::call` calls execute on the caller's thread. For a blocking provider on a native platform, enable the `worker` feature and construct a [Worker](https://github.com/jtwebman/birlinn/blob/main/src/worker.rs) with the provider and a wake callback.

The worker accepts a single outstanding request. Handle a busy submission by keeping the request or disabling the relevant action until the reply arrives. A failed worker may have finished a write. Reload before retrying. For operations delivered through callbacks, a provider can return a channel, as the Lab's [Android location adapter](https://github.com/jtwebman/birlinn/blob/main/native/src/probes.rs) does.

## Test at each boundary

Test domain rules in Rust without a window. Exercise a provider against the same contract as its replacement. For Rune views, use the headless runtime to send key, pointer and wheel events to the production view. Finish by checking platform behavior such as the system keyboard or a permission dialog on a device.
