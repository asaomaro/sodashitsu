//! Bounded native PTY ownership. Product server integration is separate.
#![deny(unsafe_op_in_unsafe_fn)]

mod model;
pub use model::*;

#[cfg(all(feature = "process", target_os = "linux"))]
mod linux;
#[cfg(all(feature = "process", target_os = "linux"))]
pub use linux::{
    ExitObserver, PendingInput, ProjectDirectoryGuard, Pty,
    observation::{ObservationProbe, ObservationSample, ProcessImage, ProcessObservation},
};
#[cfg(not(all(feature = "process", target_os = "linux")))]
mod unsupported;
#[cfg(not(all(feature = "process", target_os = "linux")))]
pub use unsupported::{
    ExitObserver, ObservationProbe, ObservationSample, PendingInput, ProcessImage,
    ProcessObservation, Pty,
};

/// Orders revocation with an actual nonblocking tracked write.
#[derive(Default)]
pub struct InputGate(std::sync::Mutex<InputState>);

#[derive(Default)]
struct InputState {
    revoked: bool,
    #[cfg(all(feature = "process", target_os = "linux"))]
    started: bool,
    #[cfg(all(feature = "process", target_os = "linux"))]
    output_epoch: Option<u64>,
}

impl InputGate {
    pub fn revoke(&self) {
        if let Ok(mut state) = self.0.lock() {
            state.revoked = true;
        }
    }

    /// An output or geometry change only invalidates an input that has not started.
    #[cfg(all(feature = "process", target_os = "linux"))]
    pub fn revoke_unwritten_on_screen_change(&self) {
        if let Ok(mut state) = self.0.lock()
            && state.output_epoch.is_some()
            && !state.started
        {
            state.revoked = true;
        }
    }

    pub fn is_current(&self) -> bool {
        self.0.lock().is_ok_and(|state| !state.revoked)
    }
}

/// A single nonblocking write that may be performed under the caller's current authority.
pub struct InputWriteStep<'a>(&'a mut dyn FnMut() -> std::io::Result<Option<usize>>);

impl InputWriteStep<'_> {
    pub fn perform(self) -> std::io::Result<Option<usize>> {
        (self.0)()
    }
}

pub fn capabilities() -> Capabilities {
    let available = cfg!(all(feature = "process", target_os = "linux"));
    Capabilities {
        linux_pty: available,
        pixel_resize: available,
    }
}
