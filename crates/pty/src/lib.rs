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

/// Orders revocation with an actual nonblocking tracked write.
#[derive(Default)]
pub struct InputGate(std::sync::Mutex<bool>);

impl InputGate {
    pub fn revoke(&self) {
        if let Ok(mut revoked) = self.0.lock() {
            *revoked = true;
        }
    }

    pub fn is_current(&self) -> bool {
        self.0.lock().is_ok_and(|revoked| !*revoked)
    }
}

pub fn capabilities() -> Capabilities {
    let available = cfg!(all(feature = "process", target_os = "linux"));
    Capabilities {
        linux_pty: available,
        pixel_resize: available,
    }
}
