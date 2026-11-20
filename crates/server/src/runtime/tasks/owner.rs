use super::*;
use std::sync::{
    Weak,
    atomic::{AtomicBool, Ordering},
};
use tokio::{
    sync::Notify,
    task::{JoinHandle, JoinSet},
};
pub(super) struct Owner {
    stop: Arc<AtomicBool>,
    wake: Arc<Notify>,
    join: tokio::sync::Mutex<Settlement>,
}
struct Settlement {
    join: Option<JoinHandle<Result<()>>>,
    result: Option<Result<()>>,
}
struct Cleanup {
    io: Arc<IoOwner>,
    operator_io: Arc<operator::ProjectIo>,
    #[cfg(target_os = "linux")]
    operator_exec: Arc<operator::ExecJobs>,
    clients: Arc<Clients>,
    _files: Arc<StateFiles>,
}

impl Cleanup {
    async fn settle(&self) -> Result<()> {
        #[cfg(target_os = "linux")]
        let exec = self.operator_exec.drain();
        #[cfg(not(target_os = "linux"))]
        let exec = async { Ok(()) };
        let (core, (), exec) = tokio::join!(self.io.shutdown(), self.operator_io.drain(), exec);
        core.map_err(|_| Error::ShutdownIncomplete).and(exec)
    }
}
struct Guard(Option<Cleanup>);
impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(cleanup) = self.0.take() {
            cleanup.clients.fault();
            // Panic/abort transfers both Core settlement and the server lease.
            tokio::spawn(async move {
                let _ = cleanup.settle().await;
                drop(cleanup);
            });
        }
    }
}
impl Owner {
    pub fn start(broker: &Arc<Broker>, receive: mpsc::Receiver<prepare::QueueJob>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let wake = Arc::new(Notify::new());
        let join = tokio::spawn(run(
            Arc::downgrade(broker),
            receive,
            broker.source.changed(),
            broker.clients.subscribe(),
            stop.clone(),
            wake.clone(),
            Guard(Some(Cleanup {
                io: broker.io.clone(),
                operator_io: broker.operator_io.clone(),
                #[cfg(target_os = "linux")]
                operator_exec: broker.operator_exec.clone(),
                clients: broker.clients.clone(),
                _files: broker.files.clone(),
            })),
        ));
        Self {
            stop,
            wake,
            join: tokio::sync::Mutex::new(Settlement {
                join: Some(join),
                result: None,
            }),
        }
    }
    pub async fn shutdown(&self) -> Result<()> {
        self.stop.store(true, Ordering::Release);
        self.wake.notify_one();
        let mut join = self.join.lock().await;
        if let Some(result) = join.result {
            return result;
        }
        let result = match join.join.as_mut() {
            Some(join) => join
                .await
                .map_err(|_| Error::ShutdownIncomplete)
                .and_then(|result| result),
            None => Err(Error::ShutdownIncomplete),
        };
        join.join.take();
        join.result = Some(result);
        result
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.wake.notify_one();
    }
}
async fn run(
    weak: Weak<Broker>,
    mut receive: mpsc::Receiver<prepare::QueueJob>,
    mut documents: watch::Receiver<Arc<sodashitsu_domain::SessionDocument>>,
    mut status: watch::Receiver<Status>,
    stop: Arc<AtomicBool>,
    wake: Arc<Notify>,
    mut guard: Guard,
) -> Result<()> {
    let mut jobs = JoinSet::new();
    let period = Duration::from_millis(100);
    let mut timer = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut result = Ok(());
    loop {
        let has_references = weak.upgrade().is_some_and(|broker| {
            broker
                .records
                .lock()
                .map(|records| !records.values.is_empty() || !records.operators.is_empty())
                .unwrap_or(true)
        });
        let stopping = stop.load(Ordering::Acquire) || *status.borrow() != Status::Running;
        if stopping {
            receive.close();
            if let Some(broker) = weak.upgrade()
                && broker.cancel_all().is_err()
            {
                broker.clients.fault();
                result = Err(Error::Internal);
            }
            break;
        }
        tokio::select! {biased;
            _=status.changed()=>{},
            _=wake.notified()=>{},
            _=documents.changed()=>{if let Some(broker)=weak.upgrade() && broker.sweep().is_err(){broker.clients.fault();}},
            _=timer.tick(),if has_references=>{if let Some(broker)=weak.upgrade(){if broker.sweep().is_err(){broker.clients.fault();}}else{break;}},
            done=jobs.join_next(),if !jobs.is_empty()=>{if matches!(done,Some(Err(_))){if let Some(broker)=weak.upgrade(){broker.clients.fault();}result=Err(Error::Internal);}},
            job=receive.recv(),if jobs.len()<limits::IO_ACTIVE=>{
                match(job,weak.upgrade()){(Some(job),Some(broker))=>{jobs.spawn(job.run(broker));},_=>break,}
            },
        }
    }
    if let Some(broker) = weak.upgrade()
        && broker.cancel_all().is_err()
    {
        broker.clients.fault();
        result = Err(Error::Internal);
    }
    while let Some(job) = receive.recv().await {
        if let Some(broker) = weak.upgrade() {
            job.run(broker).await;
        }
    }
    while let Some(done) = jobs.join_next().await {
        if done.is_err() {
            result = Err(Error::Internal);
        }
    }
    let io = match guard.0.as_ref() {
        Some(cleanup) => cleanup.settle().await,
        None => Err(Error::Internal),
    };
    if io.is_err()
        && let Some(cleanup) = guard.0.as_ref()
    {
        cleanup.clients.fault();
    }
    guard.0.take();
    result.and(io)
}
