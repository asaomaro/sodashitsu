//! Bounded native PTY ownership. Product server integration is separate.
#![deny(unsafe_op_in_unsafe_fn)]

mod model;
pub use model::*;

#[cfg(all(feature = "process", target_os = "linux"))]
mod linux;
#[cfg(all(feature = "process", target_os = "linux"))]
pub use linux::{
    ExitObserver, NativeExecutable, OutputStamp, PendingInput, ProjectDirectoryGuard, Pty, ReadyFd,
    observation::{
        ObservationProbe, ObservationSample, ProcessDirectory, ProcessImage, ProcessObservation,
        completion_reporter, posix_shell_name, reporter_ancestry,
    },
};
#[cfg(not(all(feature = "process", target_os = "linux")))]
mod unsupported;
#[cfg(not(all(feature = "process", target_os = "linux")))]
pub use unsupported::{
    ExitObserver, ObservationProbe, ObservationSample, PendingInput, ProcessImage,
    ProcessObservation, Pty,
};

/// Maximum age of a physical check at the nonblocking write.
pub const INPUT_PROOF_FRESHNESS: std::time::Duration = std::time::Duration::from_millis(100);

/// Orders revocation with an actual nonblocking tracked write.
#[derive(Default)]
pub struct InputGate(
    std::sync::Mutex<InputState>,
    #[cfg(all(feature = "process", target_os = "linux"))] std::sync::OnceLock<WritePreflight>,
);

#[cfg(all(feature = "process", target_os = "linux"))]
type WritePreflight = Box<
    dyn Fn() -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Option<std::time::Instant>> + Send>,
        > + Send
        + Sync,
>;

#[derive(Default)]
struct InputState {
    revoked: bool,
    #[cfg(all(feature = "process", target_os = "linux"))]
    started: bool,
    #[cfg(all(feature = "process", target_os = "linux"))]
    output_epoch: Option<u64>,
    #[cfg(all(feature = "process", target_os = "linux"))]
    continuation_epoch: Option<u64>,
}

impl InputGate {
    /// Run an optional bounded proof after readiness and before locking the write.
    #[cfg(all(feature = "process", target_os = "linux"))]
    pub fn prepare_with<F, T>(&self, prepare: F) -> bool
    where
        F: Fn() -> T + Send + Sync + 'static,
        T: std::future::Future<Output = Option<std::time::Instant>> + Send + 'static,
    {
        self.1.set(Box::new(move || Box::pin(prepare()))).is_ok()
    }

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
