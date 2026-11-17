use super::*;
use sodashitsu_persist::operation::{Cancellation, OperationPool, Outcome};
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
    task: Option<JoinHandle<Result<()>>>,
    result: Option<Result<()>>,
}
struct Guard {
    pool: OperationPool,
    files: Arc<StateFiles>,
    clients: Arc<Clients>,
    complete: bool,
}
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.complete {
            self.clients.fault();
            let pool = self.pool.clone();
            let files = self.files.clone();
            tokio::spawn(async move {
                while pool.in_flight() != 0 {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
                drop(files);
            });
        }
    }
}
impl Owner {
    pub fn start(broker: &Arc<Broker>, receive: mpsc::Receiver<Job>) -> Result<Self> {
        let pool = OperationPool::with_limit(limits::IO_ACTIVE).map_err(|_| Failure::Internal)?;
        let stop = Arc::new(AtomicBool::new(false));
        let wake = Arc::new(Notify::new());
        let guard = Guard {
            pool,
            files: broker.files.clone(),
            clients: broker.clients.clone(),
            complete: false,
        };
        let join = tokio::spawn(run(
            Arc::downgrade(broker),
            receive,
            broker.clients.subscribe(),
            broker.source.changed(),
            stop.clone(),
            wake.clone(),
            guard,
        ));
        Ok(Self {
            stop,
            wake,
            join: tokio::sync::Mutex::new(Settlement {
                task: Some(join),
                result: None,
            }),
        })
    }
    pub async fn shutdown(&self) -> Result<()> {
        self.stop.store(true, Ordering::Release);
        self.wake.notify_one();
        let mut join = self.join.lock().await;
        if let Some(result) = join.result {
            return result;
        }
        let result = match join.task.as_mut() {
            Some(task) => task.await.map_err(|_| Failure::Internal).and_then(|r| r),
            None => Err(Failure::Internal),
        };
        join.task.take();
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
struct Active {
    caller: CallerGrant,
    binding: Binding,
    cancel: Cancellation,
}
async fn run(
    weak: Weak<Broker>,
    mut receive: mpsc::Receiver<Job>,
    mut status: tokio::sync::watch::Receiver<Status>,
    mut changed: tokio::sync::watch::Receiver<Arc<sodashitsu_domain::SessionDocument>>,
    stop: Arc<AtomicBool>,
    wake: Arc<Notify>,
    mut guard: Guard,
) -> Result<()> {
    let mut revocations = guard.clients.revocations();
    let mut jobs = JoinSet::new();
    let mut active = std::collections::BTreeMap::<uuid::Uuid, Active>::new();
    let mut failure = None;
    loop {
        let stopping = stop.load(Ordering::Acquire)
            || *status.borrow() != Status::Running
            || failure.is_some()
            || weak.strong_count() == 0;
        if stopping {
            receive.close();
            if let Some(broker) = weak.upgrade() {
                broker.records.lock().map_err(|_| Failure::Internal)?.closed = true;
            }
            for current in active.values() {
                current.cancel.cancel();
            }
            while let Ok(job) = receive.try_recv() {
                let _ = job.reply.send(Err(Failure::Cancelled));
            }
        }
        if stopping && jobs.is_empty() && guard.pool.in_flight() == 0 {
            break;
        }
        // No idle polling. The tiny retry exists only during actual resource Drop.
        let resource_drop = guard.pool.in_flight() > jobs.len();
        tokio::select! {biased;
            _=status.changed(),if !stopping=>{},
            _=wake.notified(),if !stopping=>{},
            _=revocations.changed(),if !stopping=>{
                if let Some(broker)=weak.upgrade() {
                    for current in active.values() {
                        if broker.check(&current.caller).is_err() {current.cancel.cancel();}
                    }
                }
            },
            _=changed.changed(),if !stopping=>{
                if let Some(broker)=weak.upgrade() {
                    broker.prune()?;
                    for current in active.values(){
                        if let Err(error)=broker.with_binding(&current.caller,&current.binding,|_|Ok(()))
                            && error!=Failure::Busy {current.cancel.cancel();}
                    }
                }
            },
            done=jobs.join_next(),if !jobs.is_empty()=>{
                match done {Some(Ok(id))=>{active.remove(&id);},Some(Err(_))=>{guard.clients.fault();failure=Some(Failure::Internal);},None=>{}}
            },
            job=receive.recv(),if !stopping&&jobs.len()<limits::IO_ACTIVE&&guard.pool.in_flight()<limits::IO_ACTIVE=>{
                let Some(job)=job else {stop.store(true,Ordering::Release);continue;};
                let Some(broker)=weak.upgrade() else {continue;};
                if Instant::now()>=job.deadline {let _=job.reply.send(Err(Failure::Timeout));continue;}
                if let Err(error)=broker.with_binding(&job.caller,job.bound.binding(),|_|Ok(())) {let _=job.reply.send(Err(error));continue;}
                let input=job.input.clone();let bound=job.bound.clone();let lease=guard.files.clone();
                let remaining=job.deadline.saturating_duration_since(Instant::now());
                let cutoff=(Instant::now()+Duration::from_millis(limits::SOFT_TIMEOUT_MS)).min(job.deadline.checked_sub(Duration::from_secs(1)).unwrap_or(job.deadline));
                #[cfg(all(test,target_os="linux"))]
                let gate=broker.gate.lock().unwrap().take();
                let operation=guard.pool.start(remaining,move|context| {
                    let _namespace_lease=lease;
                    #[cfg(all(test,target_os="linux"))]
                    if let Some(gate)=gate {gate.enter(context);}
                    Ok(Job::perform(&input,&bound,context,cutoff))
                });
                let operation=match operation {Ok(op)=>op,Err(_)=>{let _=job.reply.send(Err(Failure::Busy));continue;}};
                let cancel=operation.cancellation();
                active.insert(job.id.as_uuid(),Active{caller:job.caller.clone(),binding:job.bound.binding().clone(),cancel:cancel.clone()});
                jobs.spawn(async move {
                    let outcome=operation.wait().await;
                    let produced=match outcome {
                        Outcome::Finished(Ok(result))=>result.map_err(core_error),
                        Outcome::Finished(Err(error))=>Err(match error.kind{sodashitsu_persist::Kind::TimedOut=>Failure::Timeout,sodashitsu_persist::Kind::Cancelled=>Failure::Cancelled,_=>Failure::Internal}),
                        Outcome::Cancelled(_)=>Err(Failure::Cancelled),
                        Outcome::TimedOut(_)=>Err(Failure::Timeout),
                        Outcome::CommitInProgress(pending)=>{let _=pending.wait().await;Err(Failure::Internal)}
                    };
                    cancel.settled().await;
                    let result=produced.and_then(|value|broker.finish(&job,value));
                    let _=job.reply.send(result);job.id.as_uuid()
                });
            },
            _=tokio::time::sleep(Duration::from_millis(1)),if resource_drop=>{},
        }
    }
    guard.complete = true;
    failure.map_or(Ok(()), Err)
}
