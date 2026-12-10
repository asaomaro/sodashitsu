//! Finite byte transport. It issues no authentication or service grants.
use super::{
    super::{Error, Result},
    io::{self, BoxIo},
    stream::MuxStream,
};
use futures_util::task::AtomicWaker;
use sodashitsu_machines::{
    control::{Control, Reason},
    flow::{ControlQueue, Flow},
    wire::{Decoder, Encoder},
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, Weak, atomic::AtomicBool},
    time::Duration,
};
use tokio::{
    sync::{Notify, mpsc, oneshot, watch},
    task::JoinHandle,
    time::Instant,
};
use uuid::Uuid;
mod driver;
const OUT_CONTROLS: usize = 80;
const IN_CONTROLS: usize = 32;
pub(super) const CHANNEL_TIMEOUT: Duration = Duration::from_secs(5);
pub(super) struct Signals {
    pub(super) read: AtomicWaker,
    pub(super) write: AtomicWaker,
    pub(super) peer_end: AtomicWaker,
    pub(super) retirement: AtomicWaker,
    pub(super) data_started: AtomicBool,
}
impl Signals {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            read: AtomicWaker::new(),
            write: AtomicWaker::new(),
            peer_end: AtomicWaker::new(),
            retirement: AtomicWaker::new(),
            data_started: AtomicBool::new(false),
        })
    }
    pub(super) fn wake(&self) {
        self.read.wake();
        self.write.wake();
        self.peer_end.wake();
        self.retirement.wake();
    }
}
pub(in crate::runtime) struct SendFence {
    pub(in crate::runtime) check: Box<dyn Fn() -> bool + Send + Sync>,
    pub(in crate::runtime) run_gate: Option<Arc<crate::runtime::lifecycle::RunSendGate>>,
    pub(in crate::runtime) physical_write: Option<PhysicalWrite>,
    #[cfg(test)]
    pub(in crate::runtime) after_data_check: Option<Box<dyn Fn() + Send + Sync>>,
}

type WritePoll = std::task::Poll<std::io::Result<usize>>;
type WithWrite = dyn Fn(&mut dyn FnMut() -> WritePoll) -> Option<WritePoll> + Send + Sync;

pub(in crate::runtime) struct PhysicalWrite {
    pub(in crate::runtime) deadline: Option<Instant>,
    pub(in crate::runtime) authorize: Box<WithWrite>,
}

pub(super) struct Meta {
    pub(super) signals: Arc<Signals>,
    pub(super) dropped: bool,
    pub(super) window: Option<u64>,
    pub(super) send_fence: Option<Weak<SendFence>>,
    pub(super) data_partial: bool,
    pub(super) reason: Reason,
    pub(super) deadline: Option<Instant>,
    open_deadline: Instant,
}
pub(super) struct State {
    pub(super) flow: Flow,
    pub(super) metas: BTreeMap<Uuid, Meta>,
    controls: ControlQueue,
    out_controls: usize,
    control_cursor: usize,
    pub(super) closed: Option<Error>,
    last_response: Instant,
    ping_at: Instant,
    ping: Option<Uuid>,
}
pub(super) struct Shared {
    pub(super) state: Mutex<State>,
    pub(super) changed: Notify,
    pub(super) timer: Notify,
    status: watch::Sender<Option<Error>>,
    pub(super) physical_drained: watch::Sender<bool>,
    events: mpsc::Sender<Incoming>,
    nonce: Uuid,
}
impl Shared {
    pub(super) fn lock(&self) -> Result<std::sync::MutexGuard<'_, State>> {
        self.state.lock().map_err(|_| Error::Internal)
    }
    pub(super) fn wake_readers(&self) {
        let signals = self
            .state
            .lock()
            .map(|state| {
                state
                    .metas
                    .values()
                    .map(|meta| meta.signals.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for signal in signals {
            signal.wake();
        }
    }
    pub(super) fn wake(&self) {
        self.wake_readers();
        self.changed.notify_one();
    }
    pub(super) fn close(&self, error: Error) {
        let first = {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if state.closed.is_some() {
                false
            } else {
                state.closed = Some(error);
                true
            }
        };
        if first {
            self.status.send_replace(Some(error));
        }
        self.wake();
        self.timer.notify_one();
    }
    fn send(&self, channel: Uuid, control: &Control) -> Result<()> {
        if matches!(
            control,
            Control::Connect { .. } | Control::Attach { .. } | Control::Hello { .. }
        ) {
            return Err(Error::InvalidInput);
        }
        let mut state = self.lock()?;
        if state.closed.is_some() {
            return Err(Error::Closed);
        }
        if state.out_controls >= OUT_CONTROLS {
            return Err(Error::Busy);
        }
        state
            .controls
            .push(channel, control)
            .map_err(|_| Error::Busy)?;
        state.out_controls += 1;
        drop(state);
        self.changed.notify_one();
        Ok(())
    }
    pub(super) fn drop_stream(&self, id: Uuid) {
        if let Ok(mut state) = self.lock() {
            if state.closed.is_some() {
                return;
            }
            if let Some(meta) = state.metas.get_mut(&id) {
                meta.dropped = true;
                meta.deadline = Some(Instant::now() + CHANNEL_TIMEOUT);
            }
            if let Ok(status) = state.flow.status(id) {
                if status.opened && !status.closing && !status.finish_send {
                    let _ = state.flow.finish_send(id);
                }
            }
        }
        self.wake();
        self.timer.notify_one();
    }
}
pub(in crate::runtime) struct Completion(Option<oneshot::Sender<Result<()>>>);
impl Completion {
    pub fn finish(mut self, result: Result<()>) {
        if let Some(sender) = self.0.take() {
            let _ = sender.send(result);
        }
    }
}
pub(in crate::runtime) struct Incoming {
    pub channel_id: Uuid,
    pub control: Control,
    pub completion: Completion,
}
#[derive(Clone)]
pub(in crate::runtime) struct Handle(pub(super) Arc<Shared>);
impl Handle {
    pub fn status(&self) -> watch::Receiver<Option<Error>> {
        self.0.status.subscribe()
    }
    pub(in crate::runtime) fn last_response(&self) -> Option<Instant> {
        let state = self.0.lock().ok()?;
        state.closed.is_none().then_some(state.last_response)
    }
    pub(in crate::runtime) fn while_connected<T>(
        &self,
        publish: impl FnOnce() -> Option<T>,
    ) -> Option<T> {
        let state = self.0.lock().ok()?;
        if state.closed.is_some() {
            return None;
        }
        publish()
    }
    pub fn is_closed(&self) -> bool {
        self.0.status.borrow().is_some()
    }
    pub fn send(&self, channel_id: Uuid, control: &Control) -> Result<()> {
        if matches!(
            control,
            Control::HalfClose
                | Control::Close { .. }
                | Control::Closed
                | Control::Window { .. }
                | Control::Ping { .. }
                | Control::Pong { .. }
        ) {
            return Err(Error::InvalidInput);
        }
        self.0.send(channel_id, control)
    }
    pub fn send_link(&self, control: &Control) -> Result<()> {
        self.send(self.0.nonce, control)
    }
    pub fn reserve(&self, id: Uuid) -> Result<MuxStream> {
        if id == self.0.nonce {
            return Err(Error::InvalidInput);
        }
        let signals = Signals::new();
        let mut state = self.0.lock()?;
        if state.closed.is_some() {
            return Err(Error::Closed);
        }
        state.flow.open(id).map_err(|_| Error::Busy)?;
        state.metas.insert(
            id,
            Meta {
                signals: signals.clone(),
                dropped: false,
                window: None,
                send_fence: None,
                data_partial: false,
                reason: Reason::Closed,
                deadline: None,
                open_deadline: Instant::now() + CHANNEL_TIMEOUT,
            },
        );
        drop(state);
        self.0.changed.notify_one();
        self.0.timer.notify_one();
        Ok(MuxStream::new(self.0.clone(), id, signals))
    }
    /// Host calls only after matching actual role/current request and real resource admission.
    pub fn opened(&self, id: Uuid) -> Result<()> {
        let mut state = self.0.lock()?;
        if state.closed.is_some() {
            return Err(Error::Closed);
        }
        state.flow.opened(id).map_err(|_| Error::Conflict)?;
        drop(state);
        self.0.wake();
        self.0.timer.notify_one();
        Ok(())
    }
    /// Inbound Open was definitively rejected before allocating any stream.
    /// Its correlated Error is sent by the service host, without a fake ACK.
    pub fn reject_incoming(&self, id: Uuid) -> Result<()> {
        let mut state = self.0.lock()?;
        if state.closed.is_some() || id == self.0.nonce {
            return Err(Error::Closed);
        }
        state
            .flow
            .remember_rejected(id)
            .map_err(|_| Error::InvalidInput)
    }
    /// Called only for a host-correlated definitive Error of an outbound Open.
    pub fn rejected(&self, id: Uuid) -> Result<()> {
        let mut state = self.0.lock()?;
        if state.closed.is_some() {
            return Err(Error::Closed);
        }
        state.flow.open_rejected(id).map_err(|_| Error::Conflict)?;
        drop(state);
        self.0.wake();
        self.0.timer.notify_one();
        Ok(())
    }
    pub fn abort_channel(&self, id: Uuid, reason: Reason) -> Result<()> {
        let mut state = self.0.lock()?;
        if state.closed.is_some() {
            return Err(Error::Closed);
        }
        let meta = state.metas.get_mut(&id).ok_or(Error::NotFound)?;
        meta.reason = reason;
        meta.deadline = Some(Instant::now() + CHANNEL_TIMEOUT);
        state.flow.begin_close(id).map_err(|_| Error::Conflict)?;
        drop(state);
        self.0.wake();
        self.0.timer.notify_one();
        Ok(())
    }
    pub fn stop(&self) {
        self.0.close(Error::Closed);
    }
}
/// This report covers physical IO tasks only. The service host separately joins
/// virtual HTTP/WS jobs, accepted broker IO and its transport/resource permits.
#[derive(Clone, Copy)]
pub(in crate::runtime) struct Exit {
    pub reason: Error,
    pub physical_joined: bool,
}
pub(in crate::runtime) struct Owner {
    shared: Arc<Shared>,
    task: Option<JoinHandle<Exit>>,
    outcome: Option<Exit>,
}
impl Owner {
    pub fn stop(&self) {
        self.shared.close(Error::Closed);
    }
    pub async fn wait(&mut self) -> Exit {
        if let Some(task) = self.task.as_mut() {
            let result = task.await;
            self.task.take();
            self.outcome = Some(result.unwrap_or(Exit {
                reason: Error::Internal,
                physical_joined: false,
            }));
        }
        self.outcome.unwrap_or(Exit {
            reason: Error::Internal,
            physical_joined: false,
        })
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.stop();
    }
}
/// Decoder/encoder already consumed Attach-or-Connect/Hello at seq1. Moving
/// those exact objects here keeps both global sequences; never reset them.
pub(in crate::runtime) fn start(
    socket: BoxIo,
    nonce: Uuid,
    decoder: Decoder,
    encoder: Encoder,
) -> Result<(Handle, Owner, mpsc::Receiver<Incoming>)> {
    if nonce.is_nil() {
        return Err(Error::InvalidInput);
    }
    let (events, receiver) = mpsc::channel(IN_CONTROLS);
    let (status, _) = watch::channel(None);
    let (physical_drained, _) = watch::channel(false);
    let now = Instant::now();
    let shared = Arc::new(Shared {
        state: Mutex::new(State {
            flow: Flow::new(),
            metas: BTreeMap::new(),
            controls: ControlQueue::new(),
            out_controls: 0,
            control_cursor: 0,
            closed: None,
            last_response: now,
            ping_at: now + Duration::from_secs(15),
            ping: None,
        }),
        changed: Notify::new(),
        timer: Notify::new(),
        status,
        physical_drained,
        events,
        nonce,
    });
    let driver_shared = shared.clone();
    let task = tokio::spawn(async move {
        let result = driver::run(socket, driver_shared.clone(), decoder, encoder).await;
        if result.physical_joined {
            driver_shared.physical_drained.send_replace(true);
        }
        result
    });
    Ok((
        Handle(shared.clone()),
        Owner {
            shared,
            task: Some(task),
            outcome: None,
        },
        receiver,
    ))
}

#[cfg(test)]
mod tests;
