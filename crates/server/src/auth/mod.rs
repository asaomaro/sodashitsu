mod cookies;
mod crypto;
mod data;
mod error;
mod secret;
pub use cookies::CookieName;
pub use crypto::{
    CryptoPool, Derivation, DerivedKey, hex_prefix, hex_string, random_salt, random_secret,
    session_hash, verify_derived,
};
pub use data::{AuthData, MAX_AUTH_DATA_BYTES, MAX_SESSIONS, canonical_millis, iso_millis};
pub use error::{Error, Result};
pub use secret::Secret;
pub const SESSION_TTL_MS: i64 = 14 * 24 * 60 * 60 * 1000;
pub const TOUCH_PERSIST_INTERVAL_MS: i64 = 5 * 60 * 1000;
pub const MAX_AUTH_INPUT_BYTES: usize = 64 * 1024;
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
pub use state::{AuthService, Command, Health, Options, Reply};
pub const MAX_AUTH_INTENTS: usize = 32;
pub const MAX_LIVE_ID_BYTES: usize = 1024 * 1024;
