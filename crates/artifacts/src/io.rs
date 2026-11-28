//! Bounded, owned blocking work. Dropping a caller never drops a started job.
use crate::{Cancellation, Error, RelativePath, Result, SelectedFile, Stamp, limits};
use std::{
    collections::BTreeMap,
    fmt,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::{JoinHandle, JoinSet},
};

#[cfg(test)]
type TestWork = Box<dyn FnOnce(&Cancellation) -> Result<Value> + Send>;
enum Work {
    Open {
        root: PathBuf,
        path: RelativePath,
        expected: Stamp,
    },
    OpenAbsolute {
        logical: PathBuf,
        canonical: PathBuf,
        expected: Stamp,
        ctime: (i64, i64),
    },
    Stat(Arc<SelectedFile>),
    Read {
        file: Arc<SelectedFile>,
        offset: u64,
    },
    #[cfg(test)]
    Test(TestWork),
}
enum Value {
    Opened(Arc<SelectedFile>),
    Stamp(Stamp),
    Bytes(Vec<u8>),
}
#[derive(Default)]
struct Counts {
    pending: AtomicUsize,
    active: AtomicUsize,
}
struct Pending(Arc<Counts>);
impl Pending {
    fn new(counts: Arc<Counts>) -> Self {
        counts.pending.fetch_add(1, Ordering::AcqRel);
        Self(counts)
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.0.pending.fetch_sub(1, Ordering::AcqRel);
    }
}
struct Active(Arc<Counts>);
impl Active {
    fn new(counts: Arc<Counts>) -> Self {
        counts.active.fetch_add(1, Ordering::AcqRel);
        Self(counts)
    }
}
impl Drop for Active {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::AcqRel);
    }
}
struct CancelCaller(Cancellation);
impl Drop for CancelCaller {
    fn drop(&mut self) {
        self.0.cancel();
    }
}
struct Job {
    work: Work,
    cancel: Cancellation,
    reply: oneshot::Sender<Result<Value>>,
    _pending: Pending,
    _hold: Option<Arc<dyn Send + Sync>>,
}
impl Job {
    fn execute(self) {
        let result = (|| {
            self.cancel.check()?;
            let value = match self.work {
                Work::Open {
                    root,
                    path,
                    expected,
                } => Value::Opened(Arc::new(SelectedFile::open(
                    &root,
                    &path,
                    expected,
                    &self.cancel,
                )?)),
                Work::OpenAbsolute {
                    logical,
                    canonical,
                    expected,
                    ctime,
                } => Value::Opened(Arc::new(SelectedFile::open_absolute(
                    &logical,
                    &canonical,
                    expected,
                    ctime,
                    &self.cancel,
                )?)),
                Work::Stat(file) => Value::Stamp(file.stat(&self.cancel)?),
                Work::Read { file, offset } => Value::Bytes(file.read(offset, &self.cancel)?),
                #[cfg(test)]
                Work::Test(work) => work(&self.cancel)?,
            };
            self.cancel.check()?;
            Ok(value)
        })();
        // A vanished caller drops the returned File/buffer here, on this owned job.
        let _ = self.reply.send(result);
    }
}
struct Settlement {
    join: Option<JoinHandle<Result<()>>>,
    result: Option<Result<()>>,
}
pub struct IoOwner {
    send: mpsc::Sender<Job>,
    stopping: Arc<AtomicBool>,
    stop: watch::Sender<bool>,
    counts: Arc<Counts>,
    settlement: tokio::sync::Mutex<Settlement>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resources {
    pub pending: usize,
    pub active: usize,
    pub closed: bool,
}
impl fmt::Debug for IoOwner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IoOwner")
            .field("resources", &self.resources())
            .finish_non_exhaustive()
    }
}
impl IoOwner {
    pub fn new() -> Result<Arc<Self>> {
        let runtime = tokio::runtime::Handle::try_current().map_err(|_| Error::Internal)?;
        let (send, receive) = mpsc::channel(limits::IO_QUEUE);
        let (stop, stopped) = watch::channel(false);
        let counts = Arc::new(Counts::default());
        let stopping = Arc::new(AtomicBool::new(false));
        let join = runtime.spawn(run(receive, stopped, counts.clone(), stopping.clone()));
        Ok(Arc::new(Self {
            send,
            stopping,
            stop,
            counts,
            settlement: tokio::sync::Mutex::new(Settlement {
                join: Some(join),
                result: None,
            }),
        }))
    }
    pub fn resources(&self) -> Resources {
        Resources {
            pending: self.counts.pending.load(Ordering::Acquire),
            active: self.counts.active.load(Ordering::Acquire),
            closed: self.stopping.load(Ordering::Acquire),
        }
    }
    pub fn stop(&self) {
        self.stopping.store(true, Ordering::Release);
        self.stop.send_replace(true);
    }
    pub async fn shutdown(&self) -> Result<()> {
        self.stop();
        let mut settled = self.settlement.lock().await;
        if let Some(result) = settled.result {
            return result;
        }
        let result = settled
            .join
            .as_mut()
            .ok_or(Error::Internal)?
            .await
            .map_err(|_| Error::Internal)
            .and_then(|result| result);
        settled.join.take();
        settled.result = Some(result);
        result
    }
    async fn call(&self, work: Work) -> Result<Value> {
        self.call_owned(work, None).await
    }
    async fn call_owned(&self, work: Work, hold: Option<Arc<dyn Send + Sync>>) -> Result<Value> {
        if self.stopping.load(Ordering::Acquire) {
            return Err(Error::Closed);
        }
        let timeout = Duration::from_millis(limits::IO_TIMEOUT_MS);
        let cancel = Cancellation::new(timeout)?;
        let _caller = CancelCaller(cancel.clone());
        let (reply, receive) = oneshot::channel();
        let job = Job {
            work,
            cancel,
            reply,
            _pending: Pending::new(self.counts.clone()),
            _hold: hold,
        };
        self.send.try_send(job).map_err(|error| match error {
            mpsc::error::TrySendError::Full(_) => Error::Busy,
            mpsc::error::TrySendError::Closed(_) => Error::Closed,
        })?;
        tokio::time::timeout(timeout, receive)
            .await
            .map_err(|_| Error::Cancelled)?
            .map_err(|_| Error::Internal)?
    }
    pub async fn open(
        &self,
        root: PathBuf,
        path: RelativePath,
        expected: Stamp,
    ) -> Result<Arc<SelectedFile>> {
        match self
            .call(Work::Open {
                root,
                path,
                expected,
            })
            .await?
        {
            Value::Opened(file) => Ok(file),
            _ => Err(Error::Internal),
        }
    }
    pub async fn open_absolute(
        &self,
        logical: PathBuf,
        canonical: PathBuf,
        expected: Stamp,
        ctime: (i64, i64),
    ) -> Result<Arc<SelectedFile>> {
        match self
            .call(Work::OpenAbsolute {
                logical,
                canonical,
                expected,
                ctime,
            })
            .await?
        {
            Value::Opened(file) => Ok(file),
            _ => Err(Error::Internal),
        }
    }
    /// Retain caller-owned resources until the blocking open has actually settled.
    pub async fn open_absolute_owned(
        &self,
        logical: PathBuf,
        canonical: PathBuf,
        expected: Stamp,
        ctime: (i64, i64),
        hold: Arc<dyn Send + Sync>,
    ) -> Result<Arc<SelectedFile>> {
        match self
            .call_owned(
                Work::OpenAbsolute {
                    logical,
                    canonical,
                    expected,
                    ctime,
                },
                Some(hold),
            )
            .await?
        {
            Value::Opened(file) => Ok(file),
            _ => Err(Error::Internal),
        }
    }
    /// Retain caller-owned resources until the blocking read has actually settled.
    pub async fn read_owned(
        &self,
        file: Arc<SelectedFile>,
        offset: u64,
        hold: Arc<dyn Send + Sync>,
    ) -> Result<Vec<u8>> {
        match self
            .call_owned(Work::Read { file, offset }, Some(hold))
            .await?
        {
            Value::Bytes(bytes) => Ok(bytes),
            _ => Err(Error::Internal),
        }
    }
    pub async fn stat(&self, file: Arc<SelectedFile>) -> Result<Stamp> {
        match self.call(Work::Stat(file)).await? {
            Value::Stamp(stamp) => Ok(stamp),
            _ => Err(Error::Internal),
        }
    }
    pub async fn read(&self, file: Arc<SelectedFile>, offset: u64) -> Result<Vec<u8>> {
        match self.call(Work::Read { file, offset }).await? {
            Value::Bytes(bytes) => Ok(bytes),
            _ => Err(Error::Internal),
        }
    }
}
impl Drop for IoOwner {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn run(
    mut queue: mpsc::Receiver<Job>,
    mut stop: watch::Receiver<bool>,
    counts: Arc<Counts>,
    stopping: Arc<AtomicBool>,
) -> Result<()> {
    let mut tasks = JoinSet::new();
    let mut active = BTreeMap::new();
    let mut next = 0u64;
    let mut closing = false;
    let mut result = Ok(());
    loop {
        if *stop.borrow() || stopping.load(Ordering::Acquire) {
            closing = true;
        }
        if closing {
            stopping.store(true, Ordering::Release);
            queue.close();
            for cancel in active.values() {
                Cancellation::cancel(cancel);
            }
            while let Ok(job) = queue.try_recv() {
                job.cancel.cancel();
                let _ = job.reply.send(Err(Error::Closed));
            }
            if tasks.is_empty() {
                return result;
            }
        }
        tokio::select! {biased;
            _=stop.changed(),if !closing=>{closing=true;},
            done=tasks.join_next(),if !tasks.is_empty()=>{
                match done {
                    Some(Ok((id,Ok(()))))=>{active.remove(&id);},
                    _=>{result=Err(Error::Internal);closing=true;},
                }
            },
            job=queue.recv(),if !closing && tasks.len()<limits::IO_ACTIVE=>{
                let Some(mut job)=job else {closing=true;continue;};
                if job.cancel.check().is_err(){let _=job.reply.send(Err(Error::Cancelled));continue;}
                let Some(id)=next.checked_add(1) else {result=Err(Error::Internal);closing=true;continue;};next=id;
                active.insert(id,job.cancel.clone());
                let running=Active::new(counts.clone());
                let hold = job._hold.take();
                tasks.spawn(async move {
                    let result=tokio::task::spawn_blocking(move ||job.execute()).await.map_err(|_|Error::Internal);
                    drop(running);
                    drop(hold);
                    (id,result)
                });
            },
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
