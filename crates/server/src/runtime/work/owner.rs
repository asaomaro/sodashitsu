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
    broker: Weak<Broker>,
    complete: bool,
}
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.complete {
            self.clients.fault();
            let pool = self.pool.clone();
            let files = self.files.clone();
            let weak = self.broker.clone();
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn(async move {
                    while pool.in_flight() != 0 {
                        tokio::time::sleep(Duration::from_millis(1)).await;
                    }
                    if let Some(b) = weak.upgrade() {
                        let _ = b.abandon();
                    }
                    drop(files);
                });
            }
            // Actual blocking closures independently own their namespace lease too.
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
            broker: Arc::downgrade(broker),
            complete: false,
        };
        let task = tokio::spawn(run(
            Arc::downgrade(broker),
            receive,
            broker.clients.subscribe(),
            broker.clients.revocations(),
            broker.source.changed(),
            stop.clone(),
            wake.clone(),
            guard,
        ));
        Ok(Self {
            stop,
            wake,
            join: tokio::sync::Mutex::new(Settlement {
                task: Some(task),
                result: None,
            }),
        })
    }
    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    pub async fn shutdown(&self) -> Result<()> {
        self.stop.store(true, Ordering::Release);
        self.wake.notify_one();
        let mut join = self.join.lock().await;
        if let Some(r) = join.result {
            return r;
        }
        let result = match join.task.as_mut() {
            Some(task) => task.await.map_err(|_| Failure::Internal).and_then(|r| r),
            None => Err(Failure::Internal),
        };
        join.task.take();
        join.result = Some(result);
        result
    }
    #[cfg(all(test, target_os = "linux"))]
    pub async fn abort_for_test(&self) {
        if let Some(task) = self.join.lock().await.task.as_ref() {
            task.abort();
        }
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
    binding: InspectionBinding,
    record: Option<Arc<Record>>,
    cancel: Cancellation,
}
async fn run(
    weak: Weak<Broker>,
    mut receive: mpsc::Receiver<Job>,
    mut status: tokio::sync::watch::Receiver<Status>,
    mut revocations: tokio::sync::watch::Receiver<()>,
    mut changed: tokio::sync::watch::Receiver<Arc<sodashitsu_domain::SessionDocument>>,
    stop: Arc<AtomicBool>,
    wake: Arc<Notify>,
    mut guard: Guard,
) -> Result<()> {
    let mut jobs = JoinSet::new();
    let mut active = std::collections::BTreeMap::<uuid::Uuid, Active>::new();
    let mut pending = std::collections::VecDeque::<Job>::new();
    let mut failure = None;
    loop {
        let stopping = stop.load(Ordering::Acquire)
            || *status.borrow() != Status::Running
            || failure.is_some()
            || weak.strong_count() == 0;
        while let Ok(job) = receive.try_recv() {
            pending.push_back(job);
        }
        if let Some(b) = weak.upgrade() {
            b.prune()?;
        }
        if stopping {
            receive.close();
            if let Some(b) = weak.upgrade() {
                b.records.lock().map_err(|_| Failure::Internal)?.closed = true;
            }
            for a in active.values() {
                a.cancel.cancel();
            }
            while let Ok(job) = receive.try_recv() {
                pending.push_back(job);
            }
        }
        let mut index = 0;
        while index < pending.len() {
            let job = &pending[index];
            let invalid = if stopping {
                Some(Failure::Cancelled)
            } else if job.deadline <= Instant::now() {
                Some(Failure::Timeout)
            } else if job.reply.is_closed() {
                Some(Failure::Cancelled)
            } else if let Some(b) = weak.upgrade() {
                match b.current(&job.caller, &job.binding, job.record(), |_| Ok(())) {
                    Ok(()) | Err(Failure::Busy) => None,
                    Err(e) => Some(e),
                }
            } else {
                Some(Failure::Cancelled)
            };
            if let Some(error) = invalid {
                let job = pending.remove(index).ok_or(Failure::Internal)?;
                let _ = job.reply.send(Err(error));
            } else {
                index += 1;
            }
        }
        if let Some(b) = weak.upgrade() {
            b.prune()?;
        }
        for a in active.values() {
            if let Some(b) = weak.upgrade() {
                if let Err(e) = b.current(&a.caller, &a.binding, a.record.as_ref(), |_| Ok(()))
                    && e != Failure::Busy
                {
                    a.cancel.cancel();
                }
            }
        }
        if stopping && jobs.is_empty() && guard.pool.in_flight() == 0 {
            break;
        }
        while !stopping
            && jobs.len() < limits::IO_ACTIVE
            && guard.pool.in_flight() < limits::IO_ACTIVE
        {
            let Some(mut job) = pending.pop_front() else {
                break;
            };
            let Some(broker) = weak.upgrade() else {
                continue;
            };
            if let Err(error) = broker.current(&job.caller, &job.binding, job.record(), |_| Ok(()))
            {
                let _ = job.reply.send(Err(error));
                continue;
            }
            let remaining = job.deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                let _ = job.reply.send(Err(Failure::Timeout));
                continue;
            }
            let cutoff = (Instant::now() + Duration::from_millis(limits::SOFT_TIMEOUT_MS)).min(
                job.deadline
                    .checked_sub(Duration::from_secs(1))
                    .unwrap_or(job.deadline),
            );
            let input = job.input.clone();
            let binding = job.binding.clone();
            let sources = broker.sources.clone();
            let lease = guard.files.clone();
            #[cfg(all(test, target_os = "linux"))]
            let gate = broker.gate.lock().unwrap().take();
            #[cfg(all(test, target_os = "linux"))]
            let after_io = broker.after_io.lock().unwrap().take();
            let operation = guard.pool.start(remaining, move |ctx| {
                let _namespace_lease = lease;
                #[cfg(all(test, target_os = "linux"))]
                if let Some(gate) = gate {
                    gate.enter(ctx);
                }
                Ok(Job::perform(input, binding, sources, ctx, cutoff))
            });
            let operation = match operation {
                Ok(op) => op,
                Err(_) => {
                    let _ = job.reply.send(Err(Failure::Internal));
                    broker.clients.fault();
                    continue;
                }
            };
            drop(job.queue.take());
            let cancel = operation.cancellation();
            active.insert(
                job.id.as_uuid(),
                Active {
                    caller: job.caller.clone(),
                    binding: job.binding.clone(),
                    record: job.record().cloned(),
                    cancel: cancel.clone(),
                },
            );
            jobs.spawn(async move {
                let waiting = operation.wait();
                tokio::pin!(waiting);
                let outcome = tokio::select! {biased;
                    _=job.reply.closed()=>{cancel.cancel();waiting.await},
                    value=&mut waiting=>value,
                };
                let result = match outcome {
                    Outcome::Finished(r) => map_result(r),
                    Outcome::Cancelled(_) => Err(Failure::Cancelled),
                    Outcome::TimedOut(_) => Err(Failure::Timeout),
                    Outcome::CommitInProgress(pending) => {
                        let _ = pending.wait().await;
                        Err(Failure::Internal)
                    }
                };
                cancel.settled().await;
                #[cfg(all(test, target_os = "linux"))]
                if let Some(after) = after_io {
                    after.enter().await;
                }
                let worker_failed = matches!(result, Err(Failure::Internal));
                if worker_failed {
                    broker.clients.fault();
                }
                let result = result.and_then(|produced| broker.finish(&job, produced));
                let _ = job.reply.send(result);
                (job.id.as_uuid(), worker_failed)
            });
        }
        let resource_drop = guard.pool.in_flight() > jobs.len();
        let deadline = pending.iter().map(|j| j.deadline).min();
        let expiry = if let Some(b) = weak.upgrade() {
            b.next_expiry()?
        } else {
            None
        };
        let timer = deadline.into_iter().chain(expiry).min();
        tokio::select! {biased;
            _=status.changed(),if !stopping=>{},
            _=wake.notified(),if !stopping=>{},
            _=revocations.changed(),if !stopping=>{},
            _=changed.changed(),if !stopping=>{},
            _=pending_closed(&mut pending),if !stopping=>{},
            result=jobs.join_next(),if !jobs.is_empty()=>{match result {Some(Ok((id,failed)))=>{active.remove(&id);if failed {failure=Some(Failure::Internal);}},Some(Err(_))=>{guard.clients.fault();failure=Some(Failure::Internal);},None=>{}}},
            job=receive.recv(),if !stopping=>{if let Some(job)=job {pending.push_back(job);}else{stop.store(true,Ordering::Release);}},
            _=async{if let Some(t)=timer{tokio::time::sleep_until(tokio::time::Instant::from_std(t)).await}else{std::future::pending().await}},if !stopping=>{},
            _=tokio::time::sleep(Duration::from_millis(1)),if resource_drop=>{},
        }
    }
    if let Some(b) = weak.upgrade() {
        b.abandon()?;
    }
    guard.complete = true;
    failure.map_or(Ok(()), Err)
}
async fn pending_closed(pending: &mut std::collections::VecDeque<Job>) {
    std::future::poll_fn(|cx| {
        if pending
            .iter_mut()
            .any(|job| job.reply.poll_closed(cx).is_ready())
        {
            std::task::Poll::Ready(())
        } else {
            std::task::Poll::Pending
        }
    })
    .await
}
fn map_result(r: sodashitsu_persist::Result<core::Result<Produced>>) -> Result<Produced> {
    r.map_err(|e| match e.kind {
        sodashitsu_persist::Kind::Cancelled => Failure::Cancelled,
        sodashitsu_persist::Kind::TimedOut => Failure::Timeout,
        _ => Failure::Internal,
    })
    .and_then(|r| r.map_err(files::core_error))
}
