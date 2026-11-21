//! Current project file values and operation-bound IO. A ticket is not authority.
mod codec;
mod fs;
pub mod git_worktree;
pub mod limits;
pub mod operator_search;
pub mod pane_edit;
pub mod pane_exec;
pub mod pane_git_commit_diff;
pub mod pane_git_history;
pub mod pane_git_status;
pub mod pane_git_worktree_diff;
pub mod pane_listing;
pub mod pane_search;
mod replies;
mod requests;
mod status;
mod ticket;
mod values;
pub use fs::{
    ReadData, ScopedReadData, list, list_scoped, managed_edit_path, open_project,
    open_project_exact, pinned_project_instance, project, project_instance, read, read_bounded,
    read_pinned_bounded, read_scoped_bounded, save, save_scoped, search, search_scoped,
    with_scoped_project, with_scoped_project_spec,
};
pub use replies::{Entry, EntryKind, ListReply, Match, ReadReply, ScopeReply, SearchReply};
pub use requests::{
    GitCommitDiffRequest, GitDiffMode, GitWorktreeDiffRequest, ListRequest, ReadRequest,
    SaveRequest, ScopeRequest, SearchMode, SearchRequest, StatusRequest,
};
pub use status::{Effect, ErrorCode, State, WriteStatus};
pub use ticket::{ProjectInstance, ProjectSpec, ReadTicket, ScopedReadTicket};
pub use values::{
    Expiry, FilePath, GitObjectId, Id, Name, ProjectDirectory, Query, RelativePath, Snippet, Text,
    Version,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
    Unsupported,
    Changed,
    Stale,
    NotFound,
    Busy,
    Cancelled,
    TimedOut,
    Io,
    Internal,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid file value",
            Self::Limit => "file budget exceeded",
            Self::Unsupported => "file operation unsupported",
            Self::Changed => "file changed",
            Self::Stale => "file scope changed",
            Self::NotFound => "file target not found",
            Self::Busy => "file service busy",
            Self::Cancelled => "file operation cancelled",
            Self::TimedOut => "file operation timed out",
            Self::Io => "file IO failed",
            Self::Internal => "file worker failed",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
