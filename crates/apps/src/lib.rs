//! Current bounded app values. Parsing is not authorization; this crate has no IO.
mod api;
mod project_reply;
pub use project_reply::{ConfigOperation, ProjectCatalog, ProjectCompletion};
mod selectors;
pub use api::{
    CallRequest, ConfigChange, ConfigRequest, JsonText, PublicOperation, Selection, SourceRevision,
};
pub use selectors::{IdPrefix, Selector, SelectorKind};
mod commands;
mod event;
pub mod limits;
mod target;
mod types;
pub use commands::{AuthorResult, Definition, Register};
pub use event::AppCall;
pub use target::{CallTarget, ExtensionKey};
pub use types::{Id, OperationName};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
    Entropy,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid app input",
            Self::Limit => "app budget exceeded",
            Self::Entropy => "app identity generation failed",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

fn json_error(error: sodashitsu_protocol::json::Error) -> Error {
    use sodashitsu_protocol::json::Error as E;
    match error {
        E::InvalidJson | E::DuplicateKey => Error::Invalid,
        _ => Error::Limit,
    }
}
