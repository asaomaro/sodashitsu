//! Domain IO over a host-shared bounded persistence pool. Does not spawn extensions.
pub mod config;
pub mod edit;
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

pub mod approval;
pub mod state;
use sodashitsu_persist::{
    Result as IoResult,
    file::{self, BoundedFile, ParentDir, ReadPolicy},
    operation::{Cancellation, Context, Operation, Outcome},
};
use std::path::Path;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError {
    Persistence(Error),
    Busy,
    ApprovalUnreadable,
    ApprovalInvalid,
    ApprovalChanged,
    StateUnreadable,
    StateInvalid,
    InvalidInput,
    TooLarge,
    StateLimit,
    ConfigurationInvalid,
    ConfigurationUnreadable,
    ConfigurationUnsafe,
    ConfigurationChanged,
    EntryExists,
    EntryMissing,
}
impl From<Error> for StoreError {
    fn from(error: Error) -> Self {
        if error.kind == Kind::WriteBusy {
            Self::Busy
        } else {
            Self::Persistence(error)
        }
    }
}
impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Persistence(error) => write!(f, "保存処理を完了できませんでした: {error}"),
            other => f.write_str(match other {
                Self::Busy => "記録を書いている途中です。しばらくしてからもう一度試してください",
                Self::ApprovalUnreadable => "承認の記録を読めないので、書き換えませんでした",
                Self::ApprovalInvalid => "承認の記録が不正なので、書き換えませんでした",
                Self::ApprovalChanged => "承認の記録が変更されています。読み直してください",
                Self::StateInvalid => "拡張の無効の記録が不正なので、書き換えませんでした",
                Self::StateUnreadable => "拡張の無効の記録を読めないので、書き換えませんでした",
                Self::InvalidInput => "記録する値の形が正しくありません",
                Self::TooLarge => "記録が保存できる大きさを超えるので、書き換えませんでした",
                Self::StateLimit => "拡張の無効の記録が件数の上限を超えています",
                Self::ConfigurationInvalid => "現在の登録設定が不正なので、書き換えませんでした",
                Self::ConfigurationUnreadable => {
                    "現在の登録設定を読めないので、書き換えませんでした"
                }
                Self::ConfigurationUnsafe => "現在の登録設定を安全に編集できません",
                Self::ConfigurationChanged => "登録設定が変更されています。読み直してください",
                Self::EntryExists => "登録するIDは既に存在します",
                Self::EntryMissing => "変更するIDは存在しません",
                Self::Persistence(_) => unreachable!(),
            }),
        }
    }
}
impl std::error::Error for StoreError {}
pub type StoreResult<T> = std::result::Result<T, StoreError>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteReport {
    pub changed: bool,
}
/// Flattened domain result, retaining the common operation's cancellation monitor.
#[derive(Debug)]
pub struct WriteOperation {
    inner: Operation<StoreResult<WriteReport>>,
}
#[derive(Debug)]
pub enum WriteOutcome {
    Finished(StoreResult<WriteReport>),
    Cancelled(Cancellation),
    TimedOut(Cancellation),
    CommitInProgress(PendingWrite),
}
#[derive(Debug)]
pub struct PendingWrite {
    inner: sodashitsu_persist::operation::PendingWrite<StoreResult<WriteReport>>,
}
impl WriteOperation {
    /// Wrap one operation from a trusted Rust caller in the controller's IO pool.
    /// The caller must preserve persistence errors and their target effects.
    pub fn from_trusted_operation(inner: Operation<StoreResult<WriteReport>>) -> Self {
        Self { inner }
    }
    #[cfg(test)]
    pub(crate) fn from_test_operation(inner: Operation<StoreResult<WriteReport>>) -> Self {
        Self { inner }
    }
    fn new(inner: Operation<StoreResult<WriteReport>>) -> Self {
        Self { inner }
    }
    pub fn cancellation(&self) -> Cancellation {
        self.inner.cancellation()
    }
    pub async fn wait(self) -> WriteOutcome {
        match self.inner.wait().await {
            Outcome::Finished(result) => {
                WriteOutcome::Finished(result.map_err(StoreError::from).and_then(|r| r))
            }
            Outcome::Cancelled(monitor) => WriteOutcome::Cancelled(monitor),
            Outcome::TimedOut(monitor) => WriteOutcome::TimedOut(monitor),
            Outcome::CommitInProgress(inner) => {
                WriteOutcome::CommitInProgress(PendingWrite { inner })
            }
        }
    }
}
impl PendingWrite {
    pub fn cancellation(&self) -> Cancellation {
        self.inner.cancellation()
    }
    pub async fn wait(self) -> StoreResult<WriteReport> {
        self.inner.wait().await.map_err(StoreError::from)?
    }
}
// Keep IO errors in the outer operation result so its target-effect/cleanup
// tracker annotates them before conversion to a domain-facing error.
fn lift(result: StoreResult<WriteReport>) -> IoResult<StoreResult<WriteReport>> {
    match result {
        Err(StoreError::Persistence(error)) => Err(error),
        other => Ok(other),
    }
}
pub(crate) enum DiskRead {
    Bytes(Vec<u8>),
    Missing,
    Corrupt(&'static str),
    Unreadable(String),
}
fn read_opened(context: &Context, result: IoResult<BoundedFile<'_>>) -> IoResult<DiskRead> {
    let file = match result {
        Ok(file) => file,
        Err(error) if interrupted(error) => return Err(error),
        Err(error) if error.os_code == Some(2) => return Ok(DiskRead::Missing),
        Err(error) => return Ok(classify_disk_error(error)),
    };
    match file.read(context) {
        Ok(bytes) => Ok(DiskRead::Bytes(bytes)),
        Err(error) if interrupted(error) => Err(error),
        Err(error) => Ok(classify_disk_error(error)),
    }
}
fn classify_disk_error(error: Error) -> DiskRead {
    use sodashitsu_persist::Stage;
    match error.kind {
        Kind::Symlink => DiskRead::Corrupt("リンクです"),
        Kind::NotRegular => DiskRead::Corrupt("通常のファイルではありません"),
        Kind::WrongOwner => DiskRead::Corrupt("持ち主が違います"),
        Kind::Permissions => DiskRead::Corrupt("ほかの利用者が書き込めます"),
        Kind::TooLarge => DiskRead::Corrupt("大きすぎます"),
        _ => DiskRead::Unreadable(format!(
            "{}（{}）",
            if error.stage == Stage::Open {
                "開けません"
            } else {
                "読めません"
            },
            code(error)
        )),
    }
}
fn disk_read(context: &Context, path: &Path, max: usize) -> IoResult<DiskRead> {
    read_opened(
        context,
        BoundedFile::open(context, path, ReadPolicy::private(max)?),
    )
}
fn disk_read_at(
    context: &Context,
    parent: &ParentDir<'_>,
    name: &Path,
    max: usize,
) -> IoResult<DiskRead> {
    read_opened(
        context,
        BoundedFile::open_at(context, parent, name, ReadPolicy::private(max)?),
    )
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signature {
    Missing,
    Unreadable,
    Present(file::Metadata),
}
fn signature(context: &Context, path: &Path) -> IoResult<Signature> {
    let result = file::canonicalize(context, path).and_then(|real| file::metadata(context, &real));
    match result {
        Ok(meta) => Ok(Signature::Present(meta)),
        Err(e) if interrupted(e) => Err(e),
        Err(e) if e.os_code == Some(2) => Ok(Signature::Missing),
        Err(_) => Ok(Signature::Unreadable),
    }
}
