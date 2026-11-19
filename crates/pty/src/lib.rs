//! Bounded native PTY ownership. Product server integration is separate.
#![deny(unsafe_op_in_unsafe_fn)]

mod model;
pub use model::*;

#[cfg(all(feature = "process", target_os = "linux"))]
mod linux;
#[cfg(all(feature = "process", target_os = "linux"))]
pub use linux::{
    ExitObserver, PendingInput, ProjectDirectoryGuard, Pty,
    observation::{ObservationProbe, ObservationSample, ProcessObservation},
};
#[cfg(not(all(feature = "process", target_os = "linux")))]
mod unsupported;
#[cfg(not(all(feature = "process", target_os = "linux")))]
pub use unsupported::{
    ExitObserver, ObservationProbe, ObservationSample, PendingInput, ProcessObservation, Pty,
};

pub fn capabilities() -> Capabilities {
    let available = cfg!(all(feature = "process", target_os = "linux"));
    Capabilities {
        linux_pty: available,
        pixel_resize: available,
    }
}
