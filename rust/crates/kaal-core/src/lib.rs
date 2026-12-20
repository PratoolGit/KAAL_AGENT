//! Core domain types shared by every KAAL crate.
//!
//! This crate contains no platform-specific code; only the HTTP and clock
//! abstractions bridge to the outside world.

pub mod clock;
pub mod error;
pub mod events;
pub mod http;
pub mod ids;
pub mod model;
pub mod paths;
pub mod text;

pub use clock::{Clock, SystemClock, TestClock};
pub use error::{KaalError, Redacted, Result};
pub use events::KaalEvent;
pub use http::{ByteStream, HttpRequest, HttpResponse, HttpTransport, ReqwestTransport};
pub use ids::*;
pub use model::*;
pub use paths::AppPaths;

/// Application-wide user agent string.
pub const APP_NAME: &str = "KAAL";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
