//! Typed contracts between an application and its providers.
//!
//! Use one marker type per version of a contract. A provider can implement
//! multiple versions during a migration. The app selects the implementation
//! at startup. No registry or platform SDK is required.
//!
//! ```
//! use birlinn::{Provider, Service};
//!
//! struct PageV1;
//! impl Service for PageV1 {
//!     type Request = String;
//!     type Response = Option<u32>;
//!     type Error = std::convert::Infallible;
//! }
//!
//! struct Preview;
//! impl Provider<PageV1> for Preview {
//!     fn handle(&mut self, book: String) -> Result<Option<u32>, std::convert::Infallible> {
//!         Ok((book == "Treasure Island").then_some(12))
//!     }
//! }
//! assert_eq!(Preview.handle("Treasure Island".into()), Ok(Some(12)));
//! ```

#![forbid(unsafe_code)]

/// A versioned request, response and failure contract. Use a distinct type
/// for each incompatible version, even when the wire types happen to match.
pub trait Service {
    type Request;
    type Response;
    type Error;
}

/// A consumer can require a particular version without knowing the provider.
///
/// ```compile_fail
/// use birlinn::{Provider, Service};
/// struct V1;
/// struct V2;
/// impl Service for V1 { type Request = (); type Response = (); type Error = (); }
/// impl Service for V2 { type Request = (); type Response = (); type Error = (); }
/// struct Legacy;
/// impl Provider<V1> for Legacy {
///     fn handle(&mut self, _: ()) -> Result<(), ()> { Ok(()) }
/// }
/// fn install(_: impl Provider<V2>) {}
/// install(Legacy);
/// ```
pub trait Provider<S: Service> {
    fn handle(&mut self, request: S::Request) -> Result<S::Response, S::Error>;
}

pub mod grid;
pub mod paging;

#[cfg(feature = "plugins")]
pub mod plugins;

#[cfg(feature = "worker")]
pub mod worker;
