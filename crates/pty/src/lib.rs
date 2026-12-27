//! Bounded native PTY ownership. Product server integration is separate.
#![deny(unsafe_op_in_unsafe_fn)]

mod model;
pub use model::*;

#[cfg(all(feature = "process", target_os = "linux"))]
mod linux;
#[cfg(all(feature = "process", target_os = "linux"))]
pub use linux::{
    ExitObserver, HandoffFd, NativeExecutable, OutputStamp, PendingInput, ProjectDirectoryGuard,
    Pty, ReadyFd,
    observation::{
        ObservationProbe, ObservationSample, PaneEnvironment, ProcessDirectory, ProcessImage,
        ProcessObservation, completion_reporter, muse_reporter_ancestry, posix_shell_name,
        reporter_ancestry,
    },
};
#[cfg(all(feature = "process", target_os = "windows"))]
mod windows;
#[cfg(all(feature = "process", target_os = "windows"))]
pub use windows::{
    ExitObserver, NativeExecutable, ObservationProbe, ObservationSample, OutputStamp, PendingInput,
    ProcessDirectory, ProcessImage, ProcessObservation, ProjectDirectoryGuard, Pty,
    posix_shell_name,
};
#[cfg(all(feature = "process", target_os = "macos"))]
mod macos;
#[cfg(all(feature = "process", target_os = "macos"))]
pub use macos::{
    ExitObserver, NativeExecutable, ObservationProbe, ObservationSample, OutputStamp, PendingInput,
    ProcessDirectory, ProcessImage, ProcessObservation, ProjectDirectoryGuard, Pty,
    posix_shell_name,
};
#[cfg(not(all(
    feature = "process",
    any(target_os = "linux", target_os = "windows", target_os = "macos")
)))]
mod unsupported;
#[cfg(not(all(
    feature = "process",
    any(target_os = "linux", target_os = "windows", target_os = "macos")
)))]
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
    #[cfg(all(
        feature = "process",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    std::sync::OnceLock<WritePreflight>,
);

#[cfg(all(
    feature = "process",
    any(target_os = "linux", target_os = "windows", target_os = "macos")
))]
type WritePreflight = Box<
    dyn Fn() -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Option<std::time::Instant>> + Send>,
        > + Send
        + Sync,
>;

#[derive(Default)]
struct InputState {
    revoked: bool,
    #[cfg(all(
        feature = "process",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    started: bool,
    #[cfg(all(
        feature = "process",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    output_epoch: Option<u64>,
    #[cfg(all(
        feature = "process",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    continuation_epoch: Option<u64>,
}

impl InputGate {
    /// Run an optional bounded proof after readiness and before locking the write.
    #[cfg(all(
        feature = "process",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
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
    #[cfg(all(
        feature = "process",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    pub fn revoke_unwritten_on_screen_change(&self) {
        if let Ok(mut state) = self.0.lock()
            && state.output_epoch.is_some()
            && !state.started
        {
            state.revoked = true;
        }
    }

    /// Run a short synchronous action only while revocation is excluded.
    pub fn while_current<T>(&self, action: impl FnOnce() -> T) -> Option<T> {
        let state = self.0.lock().ok()?;
        if state.revoked {
            return None;
        }
        Some(action())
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
    let available = cfg!(all(
        feature = "process",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ));
    Capabilities {
        linux_pty: available,
        pixel_resize: available,
    }
}

#[cfg(test)]
mod input_gate_start_tests {
    use super::InputGate;
    use std::{
        sync::{Arc, mpsc},
        thread,
    };

    #[test]
    fn start_gate_orders_revocation_after_active_write() {
        let gate = Arc::new(InputGate::default());
        let (entered, entered_rx) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        let writer_gate = gate.clone();
        let writer = thread::spawn(move || {
            writer_gate.while_current(|| {
                entered.send(()).unwrap();
                release_rx.recv().unwrap();
                7
            })
        });
        entered_rx.recv().unwrap();
        let cancel_gate = gate.clone();
        let (cancel_started, started_rx) = mpsc::channel();
        let (cancel_done, done_rx) = mpsc::channel();
        let cancel = thread::spawn(move || {
            let _ = cancel_started.send(());
            cancel_gate.revoke();
            let _ = cancel_done.send(());
        });
        let started = started_rx.recv_timeout(std::time::Duration::from_secs(2));
        let completed_while_writing = done_rx.recv_timeout(std::time::Duration::from_millis(100));
        let released = release.send(());
        let written = writer.join();
        let cancelled = cancel.join();
        assert!(started.is_ok());
        assert!(matches!(
            completed_while_writing,
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        assert!(released.is_ok());
        assert_eq!(written.unwrap(), Some(7));
        assert!(cancelled.is_ok());
        assert_eq!(gate.while_current(|| 8), None);
    }
}
