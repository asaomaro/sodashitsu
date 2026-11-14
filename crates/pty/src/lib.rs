//! Independent PTY adoption boundary. Product server/terminal integration is separate.
#![deny(unsafe_op_in_unsafe_fn)]

mod model;
pub use model::*;

// Stage the OS ownership core independently before activating the public handle.
#[cfg(all(test, feature = "process", target_os = "linux"))]
#[path = "linux/owned.rs"]
mod owned;
