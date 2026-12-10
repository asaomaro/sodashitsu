//! Bounded blocking operations. Requires a Tokio runtime with time enabled.
//! Keep one shared pool for the host. Started syscalls cannot be aborted.
use crate::{Error, Kind, Result, Stage, TargetEffect};
use std::{
    fmt,
    marker::PhantomData,
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicI32, AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore, oneshot, watch},
    time::Instant as AsyncInstant,
};
const PREPARING: u8 = 0;
const COMMITTING: u8 = 1;
const CANCELLED: u8 = 2;
const TIMED_OUT: u8 = 3;
const DONE: u8 = 128;
const BASE: u8 = 127;
fn error(kind: Kind) -> Error {
    Error::new(kind, Stage::Operation)
}
struct State {
    status: AtomicU8,
    effect: AtomicU8,
    cleanup: AtomicI32,
    deadline: Instant,
    wake: Mutex<()>,
    condvar: Condvar,
    changed: watch::Sender<u8>,
}
impl State {
    fn status(&self) -> u8 {
        self.status.load(Ordering::Acquire)
    }
    fn effect(&self) -> TargetEffect {
        match self.effect.load(Ordering::Acquire) {
            0 => TargetEffect::None,
            2 => TargetEffect::Replaced,
            _ => TargetEffect::Unknown,
        }
    }
    fn cause(&self) -> Option<CancelCause> {
        match self.status() & BASE {
            CANCELLED => Some(CancelCause::Explicit),
            TIMED_OUT => Some(CancelCause::Deadline),
            _ => None,
        }
    }
    fn cancel(&self, timeout: bool) -> CancelDecision {
        let _guard = self.wake.lock().unwrap_or_else(|p| p.into_inner());
        let old = match self.status.compare_exchange(
            PREPARING,
            if timeout { TIMED_OUT } else { CANCELLED },
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(old) => {
                self.changed.send_replace(self.status());
                self.condvar.notify_all();
                return {
                    debug_assert_eq!(old, PREPARING);
                    CancelDecision::Cancelled
                };
            }
            Err(old) => old,
        };
        if old & DONE != 0 {
            CancelDecision::Finished
        } else if old & BASE == COMMITTING {
            CancelDecision::CommitInProgress
        } else {
            CancelDecision::AlreadyCancelled
        }
    }
    fn finish(&self) {
        let _guard = self.wake.lock().unwrap_or_else(|p| p.into_inner());
        self.status.fetch_or(DONE, Ordering::AcqRel);
        self.changed.send_replace(self.status());
        self.condvar.notify_all();
    }
    fn merge(&self, mut error: Error) -> Error {
        error = error.with_effect(self.effect());
        let cleanup = self.cleanup.load(Ordering::Acquire);
        if cleanup != 0 {
            error.cleanup_incomplete = true;
        }
        error
    }
    fn settlement(&self) -> Settlement {
        let cleanup = self.cleanup.load(Ordering::Acquire);
        Settlement {
            effect: self.effect(),
            cleanup_incomplete: cleanup != 0,
            cleanup_os_code: (cleanup > 0).then_some(cleanup),
            cancel_cause: self.cause(),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelCause {
    Explicit,
    Deadline,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelDecision {
    Cancelled,
    AlreadyCancelled,
    CommitInProgress,
    Finished,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settlement {
    pub effect: TargetEffect,
    pub cleanup_incomplete: bool,
    pub cleanup_os_code: Option<i32>,
    pub cancel_cause: Option<CancelCause>,
}
#[derive(Clone)]
pub struct Cancellation {
    state: Arc<State>,
}
impl fmt::Debug for Cancellation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cancellation")
            .field("status", &self.state.status())
            .finish()
    }
}
impl Cancellation {
    pub fn cancel(&self) -> CancelDecision {
        self.state.cancel(false)
    }
    pub async fn settled(&self) -> Settlement {
        let mut changed = self.state.changed.subscribe();
        loop {
            if self.state.status() & DONE != 0 {
                return self.state.settlement();
            }
            changed
                .changed()
                .await
                .expect("state sender held by cancellation handle");
        }
    }
    async fn cancelled(&self) -> CancelCause {
        let mut changed = self.state.changed.subscribe();
        loop {
            if let Some(cause) = self.state.cause() {
                return cause;
            }
            changed
                .changed()
                .await
                .expect("state sender held by cancellation handle");
        }
    }
}
/// Exists only for the duration of the worker callback. It cannot be cloned or
/// shared with another thread, and IO guards borrow it.
///
/// ```compile_fail
/// use sodashitsu_persist::operation::OperationPool;
/// use std::time::Duration;
/// let pool = OperationPool::new();
/// let _ = pool.start(Duration::from_secs(1), |ctx| {
///     std::thread::scope(|scope| { scope.spawn(move || { let _ = ctx.ensure_live(); }); });
///     Ok(())
/// });
/// ```
pub struct Context {
    state: Arc<State>,
    _thread_bound: PhantomData<Rc<()>>,
}
impl fmt::Debug for Context {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Context")
            .field("status", &self.state.status())
            .finish()
    }
}
impl Context {
    pub fn deadline(&self) -> Instant {
        self.state.deadline
    }

    pub fn target_effect(&self) -> TargetEffect {
        self.state.effect()
    }

    pub fn ensure_live(&self) -> Result<()> {
        let status = self.state.status();
        if status & DONE != 0 {
            return Err(error(Kind::Finished));
        }
        if status == PREPARING && Instant::now() >= self.state.deadline {
            self.state.cancel(true);
        }
        match self.state.status() & BASE {
            CANCELLED => Err(error(Kind::Cancelled)),
            TIMED_OUT => Err(error(Kind::TimedOut)),
            _ => Ok(()),
        }
    }
    /// Publish a read's in-memory result in order with cancellation. The
    /// callback must finish synchronously without performing IO or using this context.
    pub fn publish_read<T>(&self, publish: impl FnOnce() -> T) -> Result<T> {
        let _guard = self.state.wake.lock().unwrap_or_else(|p| p.into_inner());
        let status = self.state.status();
        if status & DONE != 0 {
            return Err(error(Kind::Finished));
        }
        match status {
            PREPARING if Instant::now() < self.state.deadline => Ok(publish()),
            PREPARING | TIMED_OUT => Err(error(Kind::TimedOut)),
            CANCELLED => Err(error(Kind::Cancelled)),
            _ => Err(error(Kind::AlreadyCommitting)),
        }
    }

    /// Interruptible retry wait, on the blocking worker only.
    pub fn wait(&self, duration: Duration) -> Result<()> {
        self.ensure_live()?;
        let guard = self.state.wake.lock().unwrap_or_else(|p| p.into_inner());
        let status = self.state.status();
        if status & DONE != 0 {
            return Err(error(Kind::Finished));
        }
        if matches!(status & BASE, CANCELLED | TIMED_OUT) {
            drop(guard);
            return self.ensure_live();
        }
        let remaining = self
            .state
            .deadline
            .saturating_duration_since(Instant::now());
        if status == PREPARING && remaining.is_zero() {
            drop(guard);
            return self.ensure_live();
        }
        let duration = if status == PREPARING {
            duration.min(remaining)
        } else {
            duration
        };
        let (guard, _) = self
            .state
            .condvar
            .wait_timeout(guard, duration)
            .unwrap_or_else(|p| p.into_inner());
        drop(guard);
        self.ensure_live()
    }

    #[cfg(feature = "io")]
    pub fn commit_numeric_index<T>(
        &self,
        admit: impl FnOnce(&mut dyn FnMut() -> Result<()>) -> Result<()>,
        work: impl FnOnce() -> Result<(T, TargetEffect)>,
    ) -> Result<T> {
        self.accept_commit(admit)?;
        // SQLite recovery or COMMIT may have affected persistent state even if
        // the backend reports an error; no retry in this Context.
        self.set_effect(TargetEffect::Unknown);
        let (value, effect) = work()?;
        self.set_effect(effect);
        Ok(value)
    }
    // Atomic consumes these private capabilities in T3; they are tested here.
    #[allow(dead_code)]
    pub(crate) fn commit<T>(&self, work: impl FnOnce() -> Result<T>) -> Result<T> {
        self.ensure_live()?;
        self.claim_commit()?;
        work()
    }
    #[cfg(feature = "io")]
    pub(crate) fn accept_commit(
        &self,
        accept: impl FnOnce(&mut dyn FnMut() -> Result<()>) -> Result<()>,
    ) -> Result<()> {
        self.ensure_live()?;
        let mut accepted = false;
        accept(&mut || {
            self.claim_commit()?;
            accepted = true;
            Ok(())
        })?;
        if accepted {
            Ok(())
        } else {
            Err(Error::new(Kind::ConditionChanged, Stage::Commit))
        }
    }

    fn claim_commit(&self) -> Result<()> {
        let _guard = self.state.wake.lock().unwrap_or_else(|p| p.into_inner());
        if self.state.status() == PREPARING && Instant::now() >= self.state.deadline {
            self.state.status.store(TIMED_OUT, Ordering::Release);
            self.state.changed.send_replace(TIMED_OUT);
            self.state.condvar.notify_all();
            return Err(error(Kind::TimedOut));
        }
        if let Err(old) = self.state.status.compare_exchange(
            PREPARING,
            COMMITTING,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            return Err(error(match old & BASE {
                CANCELLED => Kind::Cancelled,
                TIMED_OUT => Kind::TimedOut,
                _ => Kind::AlreadyCommitting,
            }));
        }
        self.state.changed.send_replace(self.state.status());
        Ok(())
    }
    #[allow(dead_code)]
    pub(crate) fn set_effect(&self, effect: TargetEffect) {
        self.state.effect.fetch_max(effect as u8, Ordering::AcqRel);
    }
    /// Records a possible replacement before the syscall, retaining its prior truth.
    #[cfg(feature = "io")]
    pub(crate) fn possible_replacement(&self) -> bool {
        self.state
            .effect
            .fetch_max(TargetEffect::Unknown as u8, Ordering::AcqRel)
            == TargetEffect::None as u8
    }
    /// Only an atomic no-replace conflict can prove this syscall made no change.
    /// Never erases an earlier unknown effect or a replacement recorded elsewhere.
    #[cfg(feature = "io")]
    pub(crate) fn no_replacement(&self, previously_none: bool) {
        if previously_none {
            let _ = self.state.effect.compare_exchange(
                TargetEffect::Unknown as u8,
                TargetEffect::None as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
    }
    #[allow(dead_code)]
    pub(crate) fn cleanup_failed(&self, os_code: Option<i32>) {
        let code = os_code.filter(|&c| c > 0).unwrap_or(-1);
        let _ = self
            .state
            .cleanup
            .compare_exchange(0, code, Ordering::AcqRel, Ordering::Acquire);
    }
}
#[derive(Clone)]
pub struct OperationPool {
    slots: Arc<Semaphore>,
    limit: usize,
}
impl Default for OperationPool {
    fn default() -> Self {
        Self::new()
    }
}
impl OperationPool {
    pub fn new() -> Self {
        Self {
            slots: Arc::new(Semaphore::new(2)),
            limit: 2,
        }
    }
    pub fn with_limit(limit: usize) -> Result<Self> {
        if !(1..=4).contains(&limit) {
            return Err(error(Kind::InvalidLimit));
        }
        Ok(Self {
            slots: Arc::new(Semaphore::new(limit)),
            limit,
        })
    }
    pub fn in_flight(&self) -> usize {
        self.limit - self.slots.available_permits()
    }
    pub fn start<T: Send + 'static, F: FnOnce(&Context) -> Result<T> + Send + 'static>(
        &self,
        timeout: Duration,
        work: F,
    ) -> Result<Operation<T>> {
        self.start_inner(timeout, None, work)
    }
    /// Wait for capacity before starting a previously owned operation.
    /// The caller bounds the number of waiting owners. The timeout covers the
    /// operation after admission, and keeps the same limits as `start`.
    pub async fn start_waiting<
        T: Send + 'static,
        F: FnOnce(&Context) -> Result<T> + Send + 'static,
    >(
        &self,
        timeout: Duration,
        work: F,
    ) -> Result<Operation<T>> {
        let slot = self
            .slots
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| error(Kind::PoolFull))?;
        Self::start_with_slot(timeout, None, work, || Ok(slot))
    }
    fn start_inner<T: Send + 'static, F: FnOnce(&Context) -> Result<T> + Send + 'static>(
        &self,
        timeout: Duration,
        writer: Option<WriterPermit>,
        work: F,
    ) -> Result<Operation<T>> {
        Self::start_with_slot(timeout, writer, work, || {
            self.slots
                .clone()
                .try_acquire_owned()
                .map_err(|_| error(Kind::PoolFull))
        })
    }
    fn start_with_slot<T: Send + 'static, F: FnOnce(&Context) -> Result<T> + Send + 'static>(
        timeout: Duration,
        writer: Option<WriterPermit>,
        work: F,
        slot: impl FnOnce() -> Result<OwnedSemaphorePermit>,
    ) -> Result<Operation<T>> {
        let handle = tokio::runtime::Handle::try_current().map_err(|_| error(Kind::NoRuntime))?;
        if timeout.is_zero() {
            return Err(error(Kind::InvalidTimeout));
        }
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or_else(|| error(Kind::InvalidTimeout))?;
        let async_deadline = AsyncInstant::now()
            .checked_add(timeout)
            .ok_or_else(|| error(Kind::InvalidTimeout))?;
        let slot = slot()?;
        let (changed, _) = watch::channel(PREPARING);
        let state = Arc::new(State {
            status: AtomicU8::new(PREPARING),
            effect: AtomicU8::new(0),
            cleanup: AtomicI32::new(0),
            deadline,
            wake: Mutex::new(()),
            condvar: Condvar::new(),
            changed,
        });
        let resources = Resources {
            slot: Some(slot),
            writer,
            state: state.clone(),
        };
        let (send, receive) = oneshot::channel();
        handle.spawn_blocking(move || {
            let context = Context {
                state: resources.state.clone(),
                _thread_bound: PhantomData,
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                context.ensure_live().and_then(|_| work(&context))
            }))
            .unwrap_or_else(|_| Err(error(Kind::WorkerPanic)));
            let result = if let Some(cause) = context.state.cause() {
                Err(error(match cause {
                    CancelCause::Explicit => Kind::Cancelled,
                    CancelCause::Deadline => Kind::TimedOut,
                }))
            } else {
                result
            };
            let cleanup = context.state.cleanup.load(Ordering::Acquire);
            let result = match result {
                Err(e) => Err(context.state.merge(e)),
                Ok(_) if cleanup != 0 => {
                    let mut e = error(Kind::CleanupIncomplete);
                    e.stage = Stage::Cleanup;
                    e.os_code = (cleanup > 0).then_some(cleanup);
                    Err(context.state.merge(e))
                }
                ok => ok,
            };
            drop(context);
            drop(resources);
            let _ = send.send(result);
        });
        Ok(Operation {
            receive: Some(receive),
            cancellation: Cancellation { state },
            deadline: async_deadline,
            armed: true,
        })
    }
}
struct Resources {
    slot: Option<OwnedSemaphorePermit>,
    writer: Option<WriterPermit>,
    state: Arc<State>,
}
impl Drop for Resources {
    fn drop(&mut self) {
        drop(self.writer.take());
        drop(self.slot.take());
        self.state.finish();
    }
}
#[derive(Clone, Default)]
pub struct WriterGate(Arc<AtomicBool>);
struct WriterPermit(Arc<AtomicBool>);
impl Drop for WriterPermit {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
impl WriterGate {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn is_busy(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
    pub fn start<T: Send + 'static, F: FnOnce(&Context) -> Result<T> + Send + 'static>(
        &self,
        pool: &OperationPool,
        timeout: Duration,
        work: F,
    ) -> Result<Operation<T>> {
        self.0
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| error(Kind::WriteBusy))?;
        pool.start_inner(timeout, Some(WriterPermit(self.0.clone())), work)
    }
}
pub struct Operation<T> {
    receive: Option<oneshot::Receiver<Result<T>>>,
    cancellation: Cancellation,
    deadline: AsyncInstant,
    armed: bool,
}
impl<T> fmt::Debug for Operation<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Operation")
            .field("cancellation", &self.cancellation)
            .finish_non_exhaustive()
    }
}
impl<T> Drop for Operation<T> {
    fn drop(&mut self) {
        if self.armed {
            self.cancellation.cancel();
        }
    }
}
pub enum Outcome<T> {
    Finished(Result<T>),
    TimedOut(Cancellation),
    Cancelled(Cancellation),
    CommitInProgress(PendingWrite<T>),
}
impl<T> fmt::Debug for Outcome<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Finished(Ok(_)) => "Finished(Ok)",
            Self::Finished(Err(_)) => "Finished(Err)",
            Self::TimedOut(_) => "TimedOut",
            Self::Cancelled(_) => "Cancelled",
            Self::CommitInProgress(_) => "CommitInProgress",
        })
    }
}
pub struct PendingWrite<T> {
    receive: oneshot::Receiver<Result<T>>,
    cancellation: Cancellation,
}
impl<T> fmt::Debug for PendingWrite<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PendingWrite")
            .field("cancellation", &self.cancellation)
            .finish_non_exhaustive()
    }
}
fn channel_result<T>(
    result: std::result::Result<Result<T>, oneshot::error::RecvError>,
    cancellation: &Cancellation,
) -> Result<T> {
    result.unwrap_or_else(|_| Err(cancellation.state.merge(error(Kind::WorkerLost))))
}
impl<T> PendingWrite<T> {
    pub fn cancellation(&self) -> Cancellation {
        self.cancellation.clone()
    }
    pub async fn wait(self) -> Result<T> {
        channel_result(self.receive.await, &self.cancellation)
    }
}
impl<T> Operation<T> {
    pub fn cancellation(&self) -> Cancellation {
        self.cancellation.clone()
    }
    pub async fn wait(mut self) -> Outcome<T> {
        let mut receive = self.receive.take().expect("operation receiver owned once");
        let cancellation = self.cancellation.clone();
        let outcome = tokio::select! {biased;
            result=&mut receive=>{
                if let Some(cause)=cancellation.state.cause(){interrupted(cause,cancellation.clone())}else{Outcome::Finished(channel_result(result,&cancellation))}
            },
            cause=cancellation.cancelled()=>interrupted(cause,cancellation.clone()),
            _=tokio::time::sleep_until(self.deadline)=>{
                cancellation.state.cancel(true);
                if let Some(cause)=cancellation.state.cause(){interrupted(cause,cancellation.clone())}
                else if cancellation.state.status()&DONE!=0 {Outcome::Finished(channel_result(receive.await,&cancellation))}
                else {Outcome::CommitInProgress(PendingWrite{receive,cancellation:cancellation.clone()})}
            }
        };
        self.armed = false;
        outcome
    }
}
fn interrupted<T>(cause: CancelCause, cancellation: Cancellation) -> Outcome<T> {
    match cause {
        CancelCause::Explicit => Outcome::Cancelled(cancellation),
        CancelCause::Deadline => Outcome::TimedOut(cancellation),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const LONG: Duration = Duration::from_secs(3600);
    #[derive(Default)]
    struct Gate(Arc<(Mutex<bool>, Condvar)>);
    impl Gate {
        fn worker(&self) -> impl FnOnce() + Send + 'static {
            let state = self.0.clone();
            move || {
                let (lock, changed) = &*state;
                let mut open = lock.lock().unwrap();
                while !*open {
                    open = changed.wait(open).unwrap();
                }
            }
        }
        fn release(&self) {
            let (lock, changed) = &*self.0;
            *lock.lock().unwrap() = true;
            changed.notify_all();
        }
    }
    impl Drop for Gate {
        fn drop(&mut self) {
            self.release();
        }
    }
    #[test]
    fn claim_rechecks_deadline_inside_serialized_transition() {
        let (changed, _) = watch::channel(PREPARING);
        let ctx = Context {
            state: Arc::new(State {
                status: AtomicU8::new(PREPARING),
                effect: AtomicU8::new(0),
                cleanup: AtomicI32::new(0),
                deadline: Instant::now() - Duration::from_secs(1),
                wake: Mutex::new(()),
                condvar: Condvar::new(),
                changed,
            }),
            _thread_bound: PhantomData,
        };
        // Models ensure_live having succeeded before preemption/lock contention.
        assert_eq!(ctx.claim_commit().unwrap_err().kind, Kind::TimedOut);
        assert_eq!(ctx.state.cause(), Some(CancelCause::Deadline));
    }
    #[test]
    fn stopped_runtime_discards_callback_and_releases_guards_before_start() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let handle = runtime.handle().clone();
        runtime.shutdown_background();
        let pool = OperationPool::new();
        let writer = WriterGate::new();
        let called = Arc::new(AtomicBool::new(false));
        let flag = called.clone();
        let op = {
            let _entered = handle.enter();
            writer
                .start(&pool, LONG, move |_| {
                    flag.store(true, Ordering::Release);
                    Ok(())
                })
                .unwrap()
        };
        let monitor = op.cancellation();
        let observer = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        observer.block_on(async {
            let settled = tokio::time::timeout(Duration::from_secs(2), monitor.settled())
                .await
                .unwrap();
            assert_eq!(settled.effect, TargetEffect::None);
            let Outcome::Finished(Err(e)) = op.wait().await else {
                panic!("expected discarded worker")
            };
            assert_eq!(e.kind, Kind::WorkerLost);
        });
        assert!(!called.load(Ordering::Acquire));
        assert!(!writer.is_busy());
        assert_eq!(pool.in_flight(), 0);
    }
    #[test]
    fn validates_admission_without_leaking_writer() {
        assert_eq!(
            OperationPool::with_limit(0).err().unwrap().kind,
            Kind::InvalidLimit
        );
        assert_eq!(
            OperationPool::with_limit(5).err().unwrap().kind,
            Kind::InvalidLimit
        );
        let gate = WriterGate::new();
        assert_eq!(
            gate.start(&OperationPool::new(), LONG, |_| Ok(()))
                .unwrap_err()
                .kind,
            Kind::NoRuntime
        );
        assert!(!gate.is_busy());
    }
    #[tokio::test]
    async fn success_and_invalid_timeout() {
        let pool = OperationPool::new();
        let writer = WriterGate::new();
        assert_eq!(
            writer
                .start(&pool, Duration::ZERO, |_| Ok(()))
                .unwrap_err()
                .kind,
            Kind::InvalidTimeout
        );
        assert!(!writer.is_busy());
        let op = writer.start(&pool, LONG, |_| Ok(42)).unwrap();
        let cancel = op.cancellation();
        assert!(matches!(op.wait().await, Outcome::Finished(Ok(42))));
        assert_eq!(cancel.settled().await.effect, TargetEffect::None);
        assert_eq!(cancel.cancel(), CancelDecision::Finished);
        assert_eq!(pool.in_flight(), 0);
        assert!(!writer.is_busy());
    }
    #[tokio::test]
    async fn cancellation_retains_slot_and_busy_until_actual_completion() {
        let pool = OperationPool::with_limit(1).unwrap();
        let writer = WriterGate::new();
        let gate = Gate::default();
        let block = gate.worker();
        let (tx, rx) = oneshot::channel();
        let op = writer
            .start(&pool, LONG, move |_| {
                tx.send(()).unwrap();
                block();
                Ok(())
            })
            .unwrap();
        rx.await.unwrap();
        let cancel = op.cancellation();
        assert_eq!(cancel.cancel(), CancelDecision::Cancelled);
        let Outcome::Cancelled(monitor) = op.wait().await else {
            panic!("expected cancellation")
        };
        assert_eq!(pool.in_flight(), 1);
        assert!(writer.is_busy());
        assert_eq!(
            pool.start(LONG, |_| Ok(())).unwrap_err().kind,
            Kind::PoolFull
        );
        assert_eq!(
            writer.start(&pool, LONG, |_| Ok(())).unwrap_err().kind,
            Kind::WriteBusy
        );
        gate.release();
        assert_eq!(
            monitor.settled().await.cancel_cause,
            Some(CancelCause::Explicit)
        );
        assert_eq!(pool.in_flight(), 0);
        assert!(!writer.is_busy());
    }
    #[tokio::test(start_paused = true)]
    async fn deadline_prevents_late_commit_and_retains_slot() {
        let pool = OperationPool::new();
        let gate = Gate::default();
        let block = gate.worker();
        let called = Arc::new(AtomicBool::new(false));
        let hit = called.clone();
        let (tx, rx) = oneshot::channel();
        let op = pool
            .start(LONG, move |ctx| {
                tx.send(()).unwrap();
                block();
                ctx.commit(|| {
                    hit.store(true, Ordering::Release);
                    Ok(())
                })
            })
            .unwrap();
        rx.await.unwrap();
        let waiting = tokio::spawn(op.wait());
        tokio::task::yield_now().await;
        tokio::time::advance(LONG).await;
        let Outcome::TimedOut(monitor) = waiting.await.unwrap() else {
            panic!("expected deadline")
        };
        assert_eq!(pool.in_flight(), 1);
        gate.release();
        assert_eq!(
            monitor.settled().await.cancel_cause,
            Some(CancelCause::Deadline)
        );
        assert!(!called.load(Ordering::Acquire));
        assert_eq!(pool.in_flight(), 0);
    }
    #[tokio::test(start_paused = true)]
    async fn commit_wins_deadline_and_explicit_cancel() {
        let pool = OperationPool::new();
        let gate = Gate::default();
        let block = gate.worker();
        let (tx, rx) = oneshot::channel();
        let op = pool
            .start(LONG, move |ctx| {
                ctx.commit(|| {
                    ctx.set_effect(TargetEffect::Unknown);
                    tx.send(()).unwrap();
                    block();
                    ctx.set_effect(TargetEffect::Replaced);
                    Ok(7)
                })
            })
            .unwrap();
        rx.await.unwrap();
        let cancel = op.cancellation();
        assert_eq!(cancel.cancel(), CancelDecision::CommitInProgress);
        let waiting = tokio::spawn(op.wait());
        tokio::task::yield_now().await;
        tokio::time::advance(LONG).await;
        let Outcome::CommitInProgress(pending) = waiting.await.unwrap() else {
            panic!("expected pending write")
        };
        assert_eq!(pool.in_flight(), 1);
        gate.release();
        assert_eq!(pending.wait().await.unwrap(), 7);
        assert_eq!(cancel.settled().await.effect, TargetEffect::Replaced);
    }
    #[tokio::test]
    async fn drop_cancels_and_wakes_retry_wait() {
        let pool = OperationPool::new();
        let (tx, rx) = oneshot::channel();
        let op = pool
            .start(LONG, move |ctx| {
                tx.send(()).unwrap();
                ctx.wait(LONG)
            })
            .unwrap();
        rx.await.unwrap();
        let cancel = op.cancellation();
        drop(op);
        let settled = tokio::time::timeout(Duration::from_secs(2), cancel.settled())
            .await
            .unwrap();
        assert_eq!(settled.cancel_cause, Some(CancelCause::Explicit));
        assert_eq!(pool.in_flight(), 0);
    }
    #[tokio::test]
    async fn panic_and_cleanup_preserve_target_effect() {
        let pool = OperationPool::new();
        let writer = WriterGate::new();
        let op = writer
            .start::<(), _>(&pool, LONG, |ctx| {
                ctx.commit(|| {
                    ctx.set_effect(TargetEffect::Replaced);
                    panic!("fixture panic")
                })
            })
            .unwrap();
        let Outcome::Finished(Err(e)) = op.wait().await else {
            panic!("expected panic error")
        };
        assert_eq!(e.kind, Kind::WorkerPanic);
        assert_eq!(e.effect, TargetEffect::Replaced);
        assert!(!writer.is_busy());
        let op = pool
            .start(LONG, |ctx| {
                ctx.cleanup_failed(Some(5));
                Ok(())
            })
            .unwrap();
        let cancel = op.cancellation();
        let Outcome::Finished(Err(e)) = op.wait().await else {
            panic!("expected cleanup error")
        };
        assert_eq!(e.kind, Kind::CleanupIncomplete);
        assert!(e.cleanup_incomplete);
        assert_eq!(e.os_code, Some(5));
        assert_eq!(cancel.settled().await.cleanup_os_code, Some(5));
    }
}
