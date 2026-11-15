#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidData,
    LimitExceeded,
    UnsupportedTimestamp,
    InvalidCookieName,
    Busy,
    NoRuntime,
    Crypto,
    Entropy,
    Clock,
    Storage,
    Closed,
    AuthenticationChanged,
    AlreadyCompleted,
    Internal,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "authentication operation failed: {self:?}")
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
