use super::{
    DiskRead, StoreError, StoreResult, WriteOperation, WriteReport, disk_read, disk_read_at, lift,
};
use crate::state::{self, DisabledKeys, StateError, StateLoad};
use sodashitsu_persist::{
    Result,
    atomic::PreparedWrite,
    file::ParentDir,
    operation::{Context, Operation, OperationPool, WriterGate},
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
pub const FILE_NAME: &str = "extension-state.json";
/// Requires exclusive session ownership. Clones share busy; separate instances
/// for the same state path are not a substitute for the session lock.
#[derive(Clone)]
pub struct StateStore {
    directory: PathBuf,
    pool: OperationPool,
    writer: WriterGate,
    timeout: Duration,
}
impl std::fmt::Debug for StateStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StateStore")
            .field("busy", &self.writer.is_busy())
            .finish_non_exhaustive()
    }
}
enum Snapshot {
    Loaded(DisabledKeys),
    Missing,
    Corrupt(String),
    Unreadable(String),
}
fn snapshot(read: DiskRead) -> Snapshot {
    match read {
        DiskRead::Missing => Snapshot::Missing,
        DiskRead::Corrupt(reason) => Snapshot::Corrupt(format!("{FILE_NAME}: {reason}")),
        DiskRead::Unreadable(reason) => Snapshot::Unreadable(format!("{FILE_NAME}: {reason}")),
        DiskRead::Bytes(bytes) => match std::str::from_utf8(&bytes)
            .ok()
            .map(state::parse_state_json)
        {
            Some(StateLoad::Ok(keys)) => Snapshot::Loaded(keys),
            Some(StateLoad::Fail(problem)) => Snapshot::Corrupt(problem),
            None => Snapshot::Corrupt(format!("{FILE_NAME}: JSON として読めません")),
        },
    }
}
impl StateStore {
    pub fn new(directory: PathBuf, pool: OperationPool) -> Self {
        Self {
            directory,
            pool,
            writer: WriterGate::new(),
            timeout: Duration::from_secs(2),
        }
    }
    pub fn with_timeout(directory: PathBuf, pool: OperationPool, timeout: Duration) -> Self {
        Self {
            directory,
            pool,
            writer: WriterGate::new(),
            timeout,
        }
    }
    pub fn is_writing(&self) -> bool {
        self.writer.is_busy()
    }
    pub fn load(&self) -> Result<Operation<StateLoad>> {
        let path = self.directory.join(FILE_NAME);
        self.pool.start(self.timeout, move |ctx| {
            Ok(match snapshot(disk_read(ctx, &path, state::FILE_BYTES)?) {
                Snapshot::Loaded(keys) => StateLoad::Ok(keys),
                Snapshot::Missing => StateLoad::Ok(DisabledKeys::default()),
                Snapshot::Corrupt(problem) | Snapshot::Unreadable(problem) => {
                    StateLoad::Fail(problem)
                }
            })
        })
    }
    pub fn set_disabled(
        &self,
        key: String,
        disabled: bool,
        known: Vec<String>,
    ) -> StoreResult<WriteOperation> {
        state::validate_input(&key, &known).map_err(state_error)?;
        let directory = self.directory.clone();
        let op = self
            .writer
            .start(&self.pool, self.timeout, move |ctx| {
                lift(write(ctx, &directory, key, disabled, known))
            })
            .map_err(StoreError::from)?;
        Ok(WriteOperation::new(op))
    }
}
fn write(
    context: &Context,
    directory: &Path,
    key: String,
    disabled: bool,
    known: Vec<String>,
) -> StoreResult<WriteReport> {
    let parent = ParentDir::create_private(context, directory)?;
    let current = snapshot(disk_read_at(
        context,
        &parent,
        Path::new(FILE_NAME),
        state::FILE_BYTES,
    )?);
    let keys = match current {
        Snapshot::Loaded(keys) => keys,
        Snapshot::Missing => DisabledKeys::default(),
        Snapshot::Corrupt(_) => return Err(StoreError::StateInvalid),
        Snapshot::Unreadable(_) => return Err(StoreError::StateUnreadable),
    };
    let next = keys.plan_set(&key, disabled, &known).map_err(state_error)?;
    let bytes = next.to_json();
    if bytes.len() > state::FILE_BYTES {
        return Err(StoreError::TooLarge);
    }
    PreparedWrite::prepare(context, &parent, Path::new(FILE_NAME), bytes.as_bytes())?
        .commit(context, None)?;
    Ok(WriteReport { changed: true })
}

fn state_error(error: StateError) -> StoreError {
    match error {
        StateError::Limit => StoreError::StateLimit,
        StateError::InvalidKey => StoreError::InvalidInput,
    }
}
