//! Independent PTY adoption boundary. Product server/terminal integration is separate.
#![deny(unsafe_op_in_unsafe_fn)]

mod model;
pub use model::*;

#[cfg(all(feature = "process", target_os = "linux"))]
mod linux;
#[cfg(all(feature = "process", target_os = "linux"))]
pub use linux::{ExitObserver, Pty};
#[cfg(not(all(feature = "process", target_os = "linux")))]
mod unsupported;
#[cfg(not(all(feature = "process", target_os = "linux")))]
pub use unsupported::{ExitObserver, Pty};

pub fn capabilities() -> Capabilities {
    let available = cfg!(all(feature = "process", target_os = "linux"));
    Capabilities {
        linux_pty: available,
        pixel_resize: available,
        fd_adoption: false,
        live_handoff: false,
    }
}
