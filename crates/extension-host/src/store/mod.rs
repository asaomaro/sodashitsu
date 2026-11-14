//! Domain IO over a host-shared bounded persistence pool. Does not spawn extensions.
pub mod config;
pub mod root;
use sodashitsu_persist::{Error, Kind};
pub(crate) fn interrupted(error: Error) -> bool {
    matches!(
        error.kind,
        Kind::Cancelled
            | Kind::TimedOut
            | Kind::Finished
            | Kind::Unsupported
            | Kind::OperationMismatch
            | Kind::WorkerPanic
            | Kind::WorkerLost
    )
}
pub(crate) fn code(error: Error) -> String {
    #[cfg(target_os = "linux")]
    if let Some(code) = error.os_code {
        let errno = nix::errno::Errno::from_raw(code);
        if errno != nix::errno::Errno::UnknownErrno {
            return format!("{errno:?}");
        }
    }
    "不明なエラー".to_owned()
}
