use super::*;
use sodashitsu_persist::operation::{Cancellation, OperationPool, Outcome};
use std::sync::{
    Weak,
    atomic::{AtomicBool, Ordering},
};
use tokio::{
    sync::{Notify, OwnedSemaphorePermit},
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
    broker: Weak<Broker>,
}
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.complete {
            self.clients.fault();
            let pool = self.pool.clone();
            let files = self.files.clone();
            let broker = self.broker.clone();
            tokio::spawn(async move {
                while pool.in_flight() != 0 {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
                if let Some(broker) = broker.upgrade() {
                    let _ = broker.abandon().await;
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
            broker: Arc::downgrade(broker),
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
    #[cfg(all(test, target_os = "linux"))]
    pub(super) async fn abort_for_test(&self) {
        if let Some(task) = self.join.lock().await.task.as_ref() {
            task.abort();
        }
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
    write: bool,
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
    let mut pending = std::collections::VecDeque::<Job>::new();
    let mut writer: Option<OwnedSemaphorePermit> = None;
    let mut failure = None;
    loop {
        let stopping = stop.load(Ordering::Acquire)
            || *status.borrow() != Status::Running
            || failure.is_some()
            || weak.strong_count() == 0;
        while let Ok(job) = receive.try_recv() {
            pending.push_back(job);
        }
        if stopping {
            receive.close();
            if let Some(broker) = weak.upgrade() {
                broker.records.lock().map_err(|_| Failure::Internal)?.closed = true;
            }
            for current in active.values() {
                current.cancel.cancel();
            }
            while let Ok(job) = receive.try_recv() {
                pending.push_back(job);
            }
        }
        // Pending jobs retain the same admission permits as the channel queue.
        // A queued write never occupies an active IO slot while another commits.
        let now = Instant::now();
        let mut index = 0;
        while index < pending.len() {
            let invalid = if stopping {
                Some(Failure::Cancelled)
            } else if pending[index].deadline <= now {
                Some(Failure::Timeout)
            } else if let Some(broker) = weak.upgrade() {
                let job = &pending[index];
                match broker.with_binding(&job.caller, job.bound.binding(), |_| Ok(())) {
                    Ok(()) | Err(Failure::Busy) => None,
                    Err(
                        Failure::Unauthorized
                        | Failure::Stale
                        | Failure::NotFound
                        | Failure::Cancelled,
                    ) => Some(Failure::Cancelled),
                    Err(error) => Some(error),
                }
            } else {
                Some(Failure::Cancelled)
            };
            if let Some(error) = invalid {
                let job = pending.remove(index).ok_or(Failure::Internal)?;
                if let Some(broker) = weak.upgrade() {
                    broker.reject_job(&job, error)?;
                }
                let _ = job.reply.send(Err(error));
            } else {
                index += 1;
            }
        }
        if stopping && jobs.is_empty() && guard.pool.in_flight() == 0 {
            break;
        }
        if !pending.iter().any(|job| job.write_id().is_some()) {
            writer.take();
        }
        while !stopping
            && jobs.len() < limits::IO_ACTIVE
            && guard.pool.in_flight() < limits::IO_ACTIVE
        {
            let write_active = active.values().any(|a| a.write);
            let Some(index) = pending.iter().position(|job| {
                if job.write_id().is_none() {
                    return true;
                }
                if write_active {
                    return false;
                }
                if writer.is_none() {
                    writer = guard.files.workspace_write.clone().try_acquire_owned().ok();
                }
                writer.is_some()
            }) else {
                break;
            };
            let mut job = pending.remove(index).ok_or(Failure::Internal)?;
            let write_permit = job.write_id().and_then(|_| writer.take());
            drop(job.queue.take());
            let Some(broker) = weak.upgrade() else {
                continue;
            };
            if let Err(error) = broker
                .with_binding(&job.caller, job.bound.binding(), |_| Ok(()))
                .and_then(|_| broker.writing(&job))
            {
                broker.reject_job(&job, error)?;
                let _ = job.reply.send(Err(error));
                continue;
            }
            let input = job.input.clone();
            let bound = job.bound.clone();
            let lease = guard.files.clone();
            let deadline = job.deadline;
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                broker.reject_job(&job, Failure::Timeout)?;
                let _ = job.reply.send(Err(Failure::Timeout));
                continue;
            }
            let cutoff = (Instant::now() + Duration::from_millis(limits::SOFT_TIMEOUT_MS)).min(
                deadline
                    .checked_sub(Duration::from_secs(1))
                    .unwrap_or(deadline),
            );
            let core_broker = broker.clone();
            let core_caller = job.caller.clone();
            #[cfg(all(test, target_os = "linux"))]
            let gate = broker.gate.lock().unwrap().take();
            let operation = guard.pool.start(remaining, move |context| {
                let _write_permit = write_permit;
                let _namespace_lease = lease;
                #[cfg(all(test, target_os = "linux"))]
                if let Some(gate) = gate {
                    gate.enter(context);
                }
                Ok(Job::perform(
                    &input,
                    &bound,
                    context,
                    cutoff,
                    &core_broker,
                    &core_caller,
                    deadline,
                ))
            });
            let operation = match operation {
                Ok(op) => op,
                Err(_) => {
                    broker.reject_job(&job, Failure::Internal)?;
                    let _ = job.reply.send(Err(Failure::Internal));
                    continue;
                }
            };
            let cancel = operation.cancellation();
            if let Some(id) = job.write_id() {
                broker.attach_monitor(id, cancel.clone())?;
            }
            active.insert(
                job.id.as_uuid(),
                Active {
                    caller: job.caller.clone(),
                    binding: job.bound.binding().clone(),
                    cancel: cancel.clone(),
                    write: job.write_id().is_some(),
                },
            );
            jobs.spawn(async move {
                let outcome = operation.wait().await;
                let result = match outcome {
                    Outcome::Finished(result) => map_result(result),
                    Outcome::Cancelled(_) => Err(Failure::Cancelled),
                    Outcome::TimedOut(_) => Err(Failure::Timeout),
                    Outcome::CommitInProgress(pending) => map_result(pending.wait().await),
                };
                let settlement = cancel.settled().await;
                if let Some(id) = job.write_id() {
                    if broker
                        .settle_write(
                            id,
                            result.and_then(|value| match value {
                                Produced::Saved(version) => Ok(version),
                                _ => Err(Failure::Internal),
                            }),
                            settlement,
                        )
                        .is_err()
                    {
                        broker.clients.fault();
                    }
                } else {
                    let result = result.and_then(|value| broker.finish(&job, value));
                    let _ = job.reply.send(result);
                }
                job.id.as_uuid()
            });
        }
        // No idle polling; retry only for the actual worker resource Drop gap.
        let resource_drop = guard.pool.in_flight() > jobs.len();
        let deadline = pending.iter().map(|j| j.deadline).min();
        let wait_for_writer = !stopping
            && writer.is_none()
            && jobs.len() < limits::IO_ACTIVE
            && guard.pool.in_flight() < limits::IO_ACTIVE
            && !active.values().any(|a| a.write)
            && pending.iter().any(|job| job.write_id().is_some());
        tokio::select! {biased;
            _=status.changed(),if !stopping=>{},
            _=wake.notified(),if !stopping=>{},
            _=revocations.changed(),if !stopping=>{
                if let Some(broker)=weak.upgrade() {
                    for current in active.values() {if broker.check(&current.caller).is_err(){current.cancel.cancel();}}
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
            permit=async {guard.files.workspace_write.clone().acquire_owned().await},if wait_for_writer=>{
                writer = Some(permit.map_err(|_| Failure::Internal)?);
            },
            job=receive.recv(),if !stopping=>{
                if let Some(job)=job {pending.push_back(job);} else {stop.store(true,Ordering::Release);}
            },
            _=async {if let Some(deadline)=deadline {tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)).await}else{std::future::pending().await}},if !stopping=>{},
            _=tokio::time::sleep(Duration::from_millis(1)),if resource_drop=>{},
        }
    }
    if let Some(broker) = weak.upgrade() {
        broker.abandon().await?;
    }
    guard.complete = true;
    failure.map_or(Ok(()), Err)
}
fn map_result(result: sodashitsu_persist::Result<core::Result<Produced>>) -> Result<Produced> {
    result
        .map_err(|error| match error.kind {
            sodashitsu_persist::Kind::TimedOut => Failure::Timeout,
            sodashitsu_persist::Kind::Cancelled => Failure::Cancelled,
            sodashitsu_persist::Kind::WorkerPanic | sodashitsu_persist::Kind::WorkerLost => {
                Failure::Internal
            }
            _ => Failure::Io,
        })
        .and_then(|result| result.map_err(core_error))
}
