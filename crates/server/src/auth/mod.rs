mod cookies;
mod crypto;
mod data;
mod error;
mod secret;
pub use cookies::CookieName;
pub use crypto::{Verifier, matches_verifier, random_secret, verifier};
pub use data::{AuthData, MAX_AUTH_DATA_BYTES, MAX_SESSIONS};
pub use error::{Error, Result};
pub use secret::Secret;
pub const SESSION_TTL_MS: u64 = 14 * 24 * 60 * 60 * 1000;
pub const TOUCH_PERSIST_INTERVAL_MS: u64 = 5 * 60 * 1000;
pub const MAX_COOKIE_BYTES: usize = 16 * 1024;

mod model;
mod operation;
mod ports;
mod state;
mod worker;
#[cfg(feature = "test-support")]
pub use model::TestEnvironment;
pub use operation::Operation;
pub use ports::{AuthStorage, NoopRevocations, RevocationSink, StorageFuture};
pub use state::{AuthService, Command, Health, LoginSettings, Options, Reply};
pub const MAX_AUTH_INTENTS: usize = 32;
