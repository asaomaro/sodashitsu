//! Opt-in extension lifecycle controller. Service implementations are supplied
//! by trusted Rust adapters; the transport never grants its own authorization.
pub mod model;
pub mod reconcile;
