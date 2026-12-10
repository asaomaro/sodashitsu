use super::*;
use crate::runtime::{
    lifecycle::{Clients, Status, Window},
    storage::StateFiles,
};
use sodashitsu_persist::operation::{Cancellation, Operation, OperationPool, Outcome};
use sodashitsu_pty::{ObservationError, ObservationProbe, ObservationSample};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

pub(in crate::runtime) struct Resources {
    files: Arc<StateFiles>,
    clients: Arc<Clients>,
    slots: Arc<Semaphore>,
    graph_slot: Arc<Semaphore>,
    pool: OperationPool,
    rate: Mutex<Window>,
    stopped: AtomicBool,
    #[cfg(all(test, target_os = "linux"))]
    gate: Mutex<Option<Arc<super::tests::Gate>>>,
    #[cfg(all(test, target_os = "linux"))]
    pub(super) confirm_before_lookup: Mutex<Option<Arc<super::tests::Gate>>>,
    #[cfg(all(test, target_os = "linux"))]
    after_sample: Mutex<Option<Arc<super::tests::Gate>>>,
    #[cfg(all(test, target_os = "linux"))]
    reads: std::sync::atomic::AtomicUsize,
    #[cfg(all(test, target_os = "linux"))]
    pub(super) adoption: Mutex<Option<Arc<super::tests::AdoptionGate>>>,
    #[cfg(all(test, target_os = "linux"))]
    pub(super) completion_adoption: Mutex<Option<Arc<super::tests::AdoptionGate>>>,
}
pub(super) struct Lease {
    _permit: OwnedSemaphorePermit,
    _graph_permit: Option<OwnedSemaphorePermit>,
    resources: Arc<Resources>,
}
pub(in crate::runtime) struct Admission {
    target: Target,
    lease: Arc<Lease>,
}
impl Resources {
    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn pause_next_read(&self) -> (Arc<super::tests::Gate>, std::sync::mpsc::Sender<()>) {
        let (gate, release) = super::tests::Gate::new();
        assert!(self.gate.lock().unwrap().replace(gate.clone()).is_none());
        (gate, release)
    }
    pub(super) fn new(files: Arc<StateFiles>, clients: Arc<Clients>) -> Result<Arc<Self>> {
        Ok(Arc::new(Self {
            files,
            clients,
            slots: Arc::new(Semaphore::new(MAX_ACTIVE)),
            graph_slot: Arc::new(Semaphore::new(1)),
            pool: OperationPool::with_limit(MAX_ACTIVE).map_err(|_| Failure::Internal)?,
            rate: Mutex::new(Window::new()),
            stopped: AtomicBool::new(false),
            #[cfg(all(test, target_os = "linux"))]
            gate: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            confirm_before_lookup: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            after_sample: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            reads: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(all(test, target_os = "linux"))]
            adoption: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            completion_adoption: Mutex::new(None),
        }))
    }
    pub(in crate::runtime) fn stopping(&self) -> bool {
        self.stopped.load(Ordering::Acquire) || self.clients.status() != Status::Running
    }
    pub(super) fn reserve(self: &Arc<Self>, graph: bool) -> Result<Arc<Lease>> {
        if self.stopping() {
            return Err(Failure::Cancelled);
        }
        let graph_permit = graph
            .then(|| self.graph_slot.clone().try_acquire_owned())
            .transpose()
            .map_err(|_| Failure::Busy)?;
        let permit = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        if !self
            .rate
            .lock()
            .map_err(|_| Failure::Internal)?
            .take(STARTS_PER_SECOND)
        {
            return Err(Failure::Busy);
        }
        if self.stopping() {
            return Err(Failure::Cancelled);
        }
        Ok(Arc::new(Lease {
            _permit: permit,
            _graph_permit: graph_permit,
            resources: self.clone(),
        }))
    }
    #[cfg(target_os = "linux")]
    pub(super) async fn confirm_image(
        self: &Arc<Self>,
        image: sodashitsu_pty::ProcessImage,
        deadline: Instant,
    ) -> Option<Instant> {
        self.confirm_images([image], deadline).await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn confirm_image_once(
        self: &Arc<Self>,
        image: sodashitsu_pty::ProcessImage,
        deadline: Instant,
    ) -> Option<Instant> {
        let Some(timeout) = deadline.checked_duration_since(Instant::now()) else {
            return None;
        };
        let Ok(work) = self.start_image_check([image], timeout) else {
            return None;
        };
        match work.wait().await {
            Outcome::Finished(Ok(Some(at))) if Instant::now() < deadline => Some(at),
            _ => None,
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn completion_image_status(
        self: &Arc<Self>,
        image: sodashitsu_pty::ProcessImage,
        deadline: Instant,
    ) -> Result<Option<Instant>> {
        let timeout = deadline
            .checked_duration_since(Instant::now())
            .ok_or(Failure::Cancelled)?;
        let lease = self.reserve(false)?;
        let files = self.files.clone();
        #[cfg(test)]
        let before_lookup = self
            .confirm_before_lookup
            .lock()
            .map_err(|_| Failure::Internal)?
            .take();
        let work = self
            .pool
            .start(timeout.min(IO_TIMEOUT), move |ctx| {
                let _namespace = files;
                let mut guard = WorkerGuard {
                    resources: lease.resources.clone(),
                    complete: false,
                };
                ctx.ensure_live()?;
                let started = Instant::now();
                #[cfg(test)]
                if let Some(before_lookup) = before_lookup {
                    before_lookup.enter(ctx);
                }
                let status = image.executable_status();
                ctx.ensure_live()?;
                let result = if started.elapsed() >= sodashitsu_pty::INPUT_PROOF_FRESHNESS {
                    Err(())
                } else {
                    match status {
                        Ok(true) => Ok(Some(started)),
                        Ok(false) => Ok(None),
                        Err(_) => Err(()),
                    }
                };
                guard.complete = true;
                drop(lease);
                Ok(result)
            })
            .map_err(operation_error)?;
        match work.wait().await {
            Outcome::Finished(Ok(Ok(value))) if Instant::now() < deadline => Ok(value),
            _ => Err(Failure::Cancelled),
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn confirm_images<const N: usize>(
        self: &Arc<Self>,
        images: [sodashitsu_pty::ProcessImage; N],
        deadline: Instant,
    ) -> Option<Instant> {
        let work = loop {
            let timeout = deadline.checked_duration_since(Instant::now())?;
            match self.start_image_check(images.clone(), timeout) {
                Ok(work) => break work,
                Err(Failure::Busy) => {
                    tokio::time::sleep(timeout.min(Duration::from_millis(25))).await;
                }
                Err(_) => return None,
            }
        };
        match work.wait().await {
            Outcome::Finished(Ok(matched)) => matched,
            _ => None,
        }
    }

    #[cfg(target_os = "linux")]
    fn start_image_check<const N: usize>(
        self: &Arc<Self>,
        images: [sodashitsu_pty::ProcessImage; N],
        timeout: Duration,
    ) -> Result<Operation<Option<Instant>>> {
        let lease = self.reserve(false)?;
        let files = self.files.clone();
        #[cfg(test)]
        let before_lookup = self
            .confirm_before_lookup
            .lock()
            .map_err(|_| Failure::Internal)?
            .take();
        self.pool
            .start(timeout.min(IO_TIMEOUT), move |ctx| {
                let _namespace = files;
                let mut guard = WorkerGuard {
                    resources: lease.resources.clone(),
                    complete: false,
                };
                ctx.ensure_live()?;
                // A slow lookup can have chosen the old image before it blocked.
                let started = Instant::now();
                #[cfg(test)]
                if let Some(before_lookup) = before_lookup {
                    before_lookup.enter(ctx);
                }
                let matched = images
                    .iter()
                    .all(sodashitsu_pty::ProcessImage::executable_matches)
                    && started.elapsed() < sodashitsu_pty::INPUT_PROOF_FRESHNESS;
                ctx.ensure_live()?;
                guard.complete = true;
                drop(lease);
                Ok(matched.then_some(started))
            })
            .map_err(operation_error)
    }

    pub(in crate::runtime) fn in_flight(&self) -> usize {
        self.pool.in_flight()
    }
    pub(in crate::runtime) fn admitted(&self) -> usize {
        MAX_ACTIVE - self.slots.available_permits()
    }
    pub(in crate::runtime) fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        self.slots.close();
    }
    fn fault(&self) {
        self.stop();
        self.clients.fault();
    }
    pub(in crate::runtime) async fn shutdown(&self) -> Result<()> {
        self.stop();
        while self.in_flight() != 0 || self.admitted() != 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        Ok(())
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn gate(&self, gate: Arc<super::tests::Gate>) {
        *self.gate.lock().unwrap() = Some(gate);
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn after_sample_gate(&self, gate: Arc<super::tests::Gate>) {
        *self.after_sample.lock().unwrap() = Some(gate);
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn hold_graph_slot_for_test(&self) -> OwnedSemaphorePermit {
        self.graph_slot.clone().try_acquire_owned().unwrap()
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn graph_slot_in_use_for_test(&self) -> bool {
        self.graph_slot.available_permits() == 0
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn reads(&self) -> usize {
        self.reads.load(Ordering::Acquire)
    }
}
impl Admission {
    pub(super) fn new(target: Target, lease: Arc<Lease>) -> Self {
        Self { target, lease }
    }
    pub(in crate::runtime) fn target(&self) -> &Target {
        &self.target
    }
    pub(in crate::runtime) fn start(
        self,
        probe: ObservationProbe,
        deadline: Instant,
    ) -> Result<Work> {
        self.target.check()?;
        let resources = &self.lease.resources;
        if resources.stopping() {
            return Err(Failure::Cancelled);
        }
        let timeout = deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or(Failure::Changed)?
            .min(IO_TIMEOUT);
        let worker_lease = self.lease.clone();
        let namespace = resources.files.clone();
        let binding = self.target.clone();
        #[cfg(all(test, target_os = "linux"))]
        let gate = resources.gate.lock().map_err(|_| Failure::Internal)?.take();
        #[cfg(all(test, target_os = "linux"))]
        let after_sample = resources
            .after_sample
            .lock()
            .map_err(|_| Failure::Internal)?
            .take();
        let operation = resources
            .pool
            .start(timeout, move |ctx| {
                let _lease = worker_lease;
                let _namespace = namespace;
                let mut guard = WorkerGuard {
                    resources: _lease.resources.clone(),
                    complete: false,
                };
                #[cfg(all(test, target_os = "linux"))]
                if let Some(gate) = gate {
                    gate.enter(ctx);
                }
                ctx.ensure_live()?;
                let result = match binding.check() {
                    Err(error) => Err(error),
                    Ok(()) => {
                        #[cfg(all(test, target_os = "linux"))]
                        guard.resources.reads.fetch_add(1, Ordering::AcqRel);
                        let sample = probe.sample(deadline);
                        #[cfg(target_os = "linux")]
                        let sample = sample.and_then(|mut sample| {
                            if binding.needs_image() {
                                sample.pin_images(deadline)?;
                            }
                            Ok(sample)
                        });
                        let read = match read(sample) {
                            #[cfg(target_os = "linux")]
                            Ok(Read::Snapshot(sample, _)) if !binding.is_completion() && !binding.is_graph_input() => {
                                let candidate = sodashitsu_agent_observation::resume_candidate(&sample, deadline)
                                    .and_then(|selected| match selected {
                                        None => Some(ResumeEvidence::Other),
                                        Some((session, observed, image)) => {
                                            let origin = crate::runtime::pane_invocation::ReportOrigin::from_resume_observation(observed.clone(), deadline, matches!(&session, sodashitsu_agent_observation::ResumeSession::Agy(_) | sodashitsu_agent_observation::ResumeSession::Grok(_) | sodashitsu_agent_observation::ResumeSession::Cursor(_)).then(|| image.clone()))?;
                                            Some(ResumeEvidence::Provider { session, observed, image, origin })
                                        }
                                    });
                                Ok(Read::Snapshot(sample, candidate))
                            }
                            other => other,
                        };
                        #[cfg(all(test, target_os = "linux"))]
                        if let Some(gate) = after_sample {
                            gate.enter(ctx);
                        }
                        ctx.ensure_live()?;
                        match binding.check() {
                            Ok(()) => read,
                            Err(error) => Err(error),
                        }
                    }
                };
                guard.complete = true;
                Ok(result)
            })
            .map_err(operation_error)?;
        Ok(Work {
            operation,
            lease: self.lease,
            target: self.target,
        })
    }
}
struct WorkerGuard {
    resources: Arc<Resources>,
    complete: bool,
}
impl Drop for WorkerGuard {
    fn drop(&mut self) {
        if !self.complete && std::thread::panicking() {
            self.resources.fault();
        }
    }
}
#[cfg(target_os = "linux")]
pub(in crate::runtime) enum ResumeEvidence {
    Other,
    Provider {
        session: sodashitsu_agent_observation::ResumeSession,
        observed: sodashitsu_pty::ProcessObservation,
        image: sodashitsu_pty::ProcessImage,
        origin: Arc<crate::runtime::pane_invocation::ReportOrigin>,
    },
}
#[cfg(not(target_os = "linux"))]
pub(in crate::runtime) struct ResumeEvidence;
pub(in crate::runtime) enum Read {
    Snapshot(ObservationSample, Option<ResumeEvidence>),
    Unknown,
    Stale,
    Unsupported,
}
fn read(result: std::result::Result<ObservationSample, ObservationError>) -> Result<Read> {
    match result {
        Ok(sample) => Ok(Read::Snapshot(sample, None)),
        Err(ObservationError::Closed) => Err(Failure::Cancelled),
        Err(ObservationError::Deadline) => Ok(Read::Stale),
        Err(ObservationError::Unsupported) => Ok(Read::Unsupported),
        Err(
            ObservationError::Changed | ObservationError::Unavailable | ObservationError::Limit,
        ) => Ok(Read::Unknown),
    }
}
pub(in crate::runtime) struct Work {
    operation: Operation<Result<Read>>,
    lease: Arc<Lease>,
    target: Target,
}
/// Keeps admission through the owner's final publication after physical settlement.
pub(in crate::runtime) struct Ticket {
    _lease: Arc<Lease>,
}
impl Work {
    pub(in crate::runtime) fn ticket(&self) -> Ticket {
        Ticket {
            _lease: self.lease.clone(),
        }
    }
    pub(in crate::runtime) fn cancellation(&self) -> Cancellation {
        self.operation.cancellation()
    }
    pub(in crate::runtime) async fn wait(self) -> Result<Read> {
        let Self {
            operation,
            lease,
            target: _target,
        } = self;
        let result = match operation.wait().await {
            Outcome::Finished(result) => result.map_err(operation_error).and_then(|r| r),
            Outcome::TimedOut(cancel) => {
                let settled = cancel.settled().await;
                if settled.cleanup_incomplete {
                    Err(Failure::Internal)
                } else {
                    Ok(Read::Stale)
                }
            }
            Outcome::Cancelled(cancel) => {
                let settled = cancel.settled().await;
                if settled.cleanup_incomplete {
                    Err(Failure::Internal)
                } else {
                    Err(Failure::Cancelled)
                }
            }
            Outcome::CommitInProgress(pending) => {
                let cancel = pending.cancellation();
                let _ = pending.wait().await;
                cancel.settled().await;
                Err(Failure::Internal)
            }
        };
        if matches!(result, Err(Failure::Internal)) {
            lease.resources.fault();
        }
        drop(lease);
        result
    }
}
fn operation_error(error: sodashitsu_persist::Error) -> Failure {
    use sodashitsu_persist::Kind;
    match error.kind {
        Kind::PoolFull => Failure::Busy,
        Kind::Cancelled => Failure::Cancelled,
        Kind::TimedOut => Failure::Changed,
        _ => Failure::Internal,
    }
}
