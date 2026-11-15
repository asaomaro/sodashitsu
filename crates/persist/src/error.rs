use std::{fmt, io};
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetEffect {
    None,
    Unknown,
    Replaced,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Operation,
    Open,
    Stat,
    Read,
    Prepare,
    Lock,
    Commit,
    Cleanup,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Unsupported,
    NoRuntime,
    InvalidLimit,
    InvalidTimeout,
    InvalidPath,
    PoolFull,
    WriteBusy,
    Cancelled,
    TimedOut,
    Finished,
    AlreadyCommitting,
    WorkerLost,
    WorkerPanic,
    OperationMismatch,
    Symlink,
    NotRegular,
    NotDirectory,
    WrongOwner,
    Permissions,
    TooLarge,
    Allocation,
    Entropy,
    ParentChanged,
    IdentityChanged,
    ConditionChanged,
    LockLost,
    CleanupIncomplete,
    Io(io::ErrorKind),
}
/// Fixed categories only: no input, path, lock mark or original error text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
    pub kind: Kind,
    pub stage: Stage,
    pub os_code: Option<i32>,
    pub effect: TargetEffect,
    pub cleanup_incomplete: bool,
}
impl Error {
    pub const fn new(kind: Kind, stage: Stage) -> Self {
        Self {
            kind,
            stage,
            os_code: None,
            effect: TargetEffect::None,
            cleanup_incomplete: false,
        }
    }
    pub fn from_io(error: io::Error, stage: Stage) -> Self {
        Self {
            os_code: error.raw_os_error(),
            ..Self::new(Kind::Io(error.kind()), stage)
        }
    }
    #[cfg(feature = "runtime")]
    pub(crate) fn with_effect(mut self, effect: TargetEffect) -> Self {
        self.effect = self.effect.max(effect);
        self
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "persistence {:?} failed: {:?} (effect {:?}, cleanup incomplete {})",
            self.stage, self.kind, self.effect, self.cleanup_incomplete
        )
    }
}
impl std::error::Error for Error {}
