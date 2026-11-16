use std::fmt;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Json,
    Shape,
    Version,
    Value,
    Path,
    Limit,
    UnsupportedTarget,
    Integrity,
    Truncated,
    Poisoned,
    Allocation,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Json => "invalid package JSON",
            Self::Shape => "invalid package shape",
            Self::Version => "unsupported package schema",
            Self::Value => "invalid package value",
            Self::Path => "invalid package path",
            Self::Limit => "package exceeds resource limits",
            Self::UnsupportedTarget => "unsupported package target",
            Self::Integrity => "package integrity check failed",
            Self::Truncated => "truncated package",
            Self::Poisoned => "package builder has failed",
            Self::Allocation => "package allocation failed",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
