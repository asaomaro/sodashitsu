//! A physical link's bounded requests. This transport issues no local grants.
use super::{
    super::{
        Error, Result,
        bridge::{mux, stream::MuxStream},
    },
    ssh,
};
use sodashitsu_machines::{
    ResumeToken,
    control::{ChannelKind, Role},
};
use std::sync::Arc;
use tokio::{
    sync::{Semaphore, mpsc, oneshot, watch},
    task::JoinHandle,
    time::Instant,
};
use uuid::Uuid;
mod driver;
const REQUESTS: usize = 32;
const DEADLINE: std::time::Duration = std::time::Duration::from_secs(5);
#[derive(Clone)]
pub(in crate::runtime) struct Info {
    pub connection: Uuid,
    pub peer: Uuid,
    pub capabilities: Vec<String>,
}
#[derive(Clone)]
pub(in crate::runtime) struct Ready {
    pub peer: Uuid,
    pub role: Role,
    pub realm: Uuid,
    pub token: ResumeToken,
    pub remaining_ms: u64,
    pub started: Instant,
}
enum Wanted {
    Create(Role),
    Resume {
        realm: Uuid,
        role: Role,
        token: ResumeToken,
    },
    Close(Uuid),
    Open {
        realm: Uuid,
        kind: ChannelKind,
    },
}
enum Reply {
    Ready(Delivery),
    Closed,
    Stream(MuxStream),
}
#[derive(Clone)]
struct DeliveryContext {
    queue: mpsc::Sender<Job>,
    stop: watch::Sender<bool>,
    closed: watch::Receiver<bool>,
}
enum Unadopted {
    Close(Job),
    Detach(tokio::sync::OwnedSemaphorePermit),
}
/// An unreceived value retains the realm's cleanup and its original request slot.
/// Only a typed API poll disarms it: oneshot send success is not adoption.
struct Delivery {
    ready: Option<Ready>,
    cleanup: Option<Unadopted>,
    context: DeliveryContext,
    deadline: Instant,
}
impl Delivery {
    fn new(ready: Ready, job: Job, context: DeliveryContext) -> Result<Self> {
        let deadline = job.started + DEADLINE;
        let cleanup = match job.wanted {
            Wanted::Create(_) => Unadopted::Close(Job {
                request: sodashitsu_domain::new_id().map_err(|_| Error::Internal)?,
                wanted: Wanted::Close(ready.realm),
                reply: None,
                started: Instant::now(),
                _permit: job._permit,
            }),
            Wanted::Resume { .. } => Unadopted::Detach(job._permit),
            _ => return Err(Error::Internal),
        };
        Ok(Self {
            ready: Some(ready),
            cleanup: Some(cleanup),
            context,
            deadline,
        })
    }
    fn adopt(mut self) -> Result<Ready> {
        if *self.context.stop.borrow()
            || *self.context.closed.borrow()
            || self.context.closed.has_changed().is_err()
            || Instant::now() >= self.deadline
        {
            return Err(Error::OutcomeUnknown);
        }
        drop(self.cleanup.take());
        self.ready.take().ok_or(Error::Internal)
    }
}
impl Drop for Delivery {
    fn drop(&mut self) {
        match self.cleanup.take() {
            Some(Unadopted::Close(mut job)) => {
                job.started = Instant::now();
                // This slot leaves at most 31 other jobs in the 32-entry queue.
                if self.context.queue.try_send(job).is_err() {
                    self.context.stop.send_replace(true);
                }
            }
            Some(Unadopted::Detach(permit)) => {
                // Resume attached an existing realm. End the physical link so it
                // can detach without invalidating the retained resume capability.
                self.context.stop.send_replace(true);
                drop(permit);
            }
            None => (),
        }
    }
}
struct Job {
    request: Uuid,
    wanted: Wanted,
    reply: Option<oneshot::Sender<Result<Reply>>>,
    started: Instant,
    _permit: tokio::sync::OwnedSemaphorePermit,
}
#[derive(Clone)]
pub(in crate::runtime) struct Handle {
    info: Arc<Info>,
    mux: mux::Handle,
    send: mpsc::Sender<Job>,
    slots: Arc<Semaphore>,
    stop: watch::Sender<bool>,
    closed: watch::Receiver<bool>,
    drained: watch::Receiver<Option<bool>>,
    #[cfg(test)]
    hooks: Arc<std::sync::Mutex<Option<EventPause>>>,
}
#[cfg(test)]
struct EventPause {
    entered: oneshot::Sender<()>,
    release: oneshot::Receiver<()>,
}
impl Handle {
    #[cfg(test)]
    pub(super) fn pause_event(&self) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (entered, ready) = oneshot::channel();
        let (release, wait) = oneshot::channel();
        assert!(
            self.hooks
                .lock()
                .unwrap()
                .replace(EventPause {
                    entered,
                    release: wait
                })
                .is_none()
        );
        (ready, release)
    }
    #[cfg(test)]
    pub(super) fn available_requests(&self) -> usize {
        self.slots.available_permits()
    }
    pub(super) fn same_link(&self, other: &Self) -> bool {
        self.stop.same_channel(&other.stop) && self.closed.same_channel(&other.closed)
    }
    pub fn info(&self) -> &Info {
        &self.info
    }
    pub fn last_response(&self) -> Option<Instant> {
        if *self.stop.borrow() || *self.closed.borrow() || self.closed.has_changed().is_err() {
            None
        } else {
            self.mux.last_response()
        }
    }
    pub fn is_closed(&self) -> bool {
        self.last_response().is_none()
    }
    pub(super) fn while_open<T>(&self, publish: impl FnOnce() -> Option<T>) -> Option<T> {
        let stop = self.stop.borrow();
        let closed = self.closed.borrow();
        if *stop || *closed || self.closed.has_changed().is_err() {
            return None;
        }
        publish()
    }
    pub(super) fn while_mux_connected<T>(&self, publish: impl FnOnce() -> Option<T>) -> Option<T> {
        self.mux.while_connected(publish)
    }
    pub fn closed(&self) -> watch::Receiver<bool> {
        self.closed.clone()
    }
    pub async fn drained(&self) -> bool {
        let mut done = self.drained.clone();
        loop {
            if let Some(complete) = *done.borrow_and_update() {
                return complete;
            }
            if done.changed().await.is_err() {
                return false;
            }
        }
    }
    pub fn stop(&self) {
        self.stop.send_replace(true);
    }
    fn submit(&self, wanted: Wanted) -> Result<oneshot::Receiver<Result<Reply>>> {
        if self.is_closed() || *self.stop.borrow() {
            return Err(Error::Closed);
        }
        let permit = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        self.submit_permitted(wanted, permit, Instant::now())
    }
    fn submit_permitted(
        &self,
        wanted: Wanted,
        permit: tokio::sync::OwnedSemaphorePermit,
        started: Instant,
    ) -> Result<oneshot::Receiver<Result<Reply>>> {
        if self.is_closed() {
            return Err(Error::Closed);
        }
        let request = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
        let (reply, observer) = oneshot::channel();
        self.send
            .try_send(Job {
                request,
                wanted,
                reply: Some(reply),
                started,
                _permit: permit,
            })
            .map_err(|e| match e {
                mpsc::error::TrySendError::Full(_) => Error::Busy,
                mpsc::error::TrySendError::Closed(_) => Error::Closed,
            })?;
        Ok(observer)
    }
    async fn request(&self, wanted: Wanted) -> Result<Reply> {
        self.submit(wanted)?
            .await
            .map_err(|_| Error::OutcomeUnknown)?
    }
    pub async fn realm(&self, role: Role) -> Result<Ready> {
        match self.request(Wanted::Create(role)).await? {
            Reply::Ready(delivery) => delivery.adopt(),
            _ => Err(Error::Internal),
        }
    }
    pub async fn resume(&self, ready: &Ready) -> Result<Ready> {
        if ready.peer != self.info.peer {
            return Err(Error::Conflict);
        }
        match self
            .request(Wanted::Resume {
                realm: ready.realm,
                role: ready.role,
                token: ready.token.clone(),
            })
            .await?
        {
            Reply::Ready(delivery) => delivery.adopt(),
            _ => Err(Error::Internal),
        }
    }
    /// This acknowledges realm admission closure, never cancellation of B jobs.
    pub async fn close_realm(&self, realm: Uuid) -> Result<()> {
        let started = Instant::now();
        let mut closed = self.closed();
        let mut stop = self.stop.subscribe();
        if self.is_closed() {
            return Err(Error::Closed);
        }
        // Cleanup is owned by the scope task while normal request slots are
        // temporarily occupied. Its original absolute deadline is not reset.
        let permit = tokio::select! { biased;
            _ = closed.changed() => return Err(Error::Closed),
            _ = stop.changed() => return Err(Error::Closed),
            permit = tokio::time::timeout_at(started + DEADLINE, self.slots.clone().acquire_owned()) =>
                permit.map_err(|_| Error::Unavailable)?.map_err(|_| Error::Closed)?,
        };
        let reply = self.submit_permitted(Wanted::Close(realm), permit, started)?;
        match reply.await.map_err(|_| Error::OutcomeUnknown)?? {
            Reply::Closed => Ok(()),
            _ => Err(Error::Internal),
        }
    }
    pub async fn open(&self, realm: Uuid, kind: ChannelKind) -> Result<MuxStream> {
        match self.request(Wanted::Open { realm, kind }).await? {
            Reply::Stream(stream) => Ok(stream),
            _ => Err(Error::Internal),
        }
    }
}
#[derive(Clone, Copy)]
pub(in crate::runtime) struct Exit {
    pub complete: bool,
    pub error: Error,
}
pub(in crate::runtime) struct WireOwner {
    handle: Handle,
    task: Option<JoinHandle<Exit>>,
    exit: Option<Exit>,
}
impl WireOwner {
    pub(super) async fn wait(&mut self) -> Exit {
        if let Some(task) = self.task.as_mut() {
            self.exit = Some(task.await.unwrap_or(Exit {
                complete: false,
                error: Error::ShutdownIncomplete,
            }));
            self.task.take();
        }
        self.exit.unwrap_or(Exit {
            complete: false,
            error: Error::ShutdownIncomplete,
        })
    }
}
impl Drop for WireOwner {
    fn drop(&mut self) {
        self.handle.stop();
    }
}
pub(in crate::runtime) struct Owner {
    wire: WireOwner,
    process: Option<ssh::ProcessOwner>,
}
impl Owner {
    pub(super) fn from_wire(wire: WireOwner) -> Self {
        Self {
            wire,
            process: None,
        }
    }
    pub fn stop(&self) {
        self.wire.handle.stop();
        if let Some(process) = &self.process {
            process.stop();
        }
    }
    pub async fn wait(&mut self) -> Exit {
        let mut exit = self.wire.wait().await;
        if let Some(process) = &mut self.process {
            process.stop();
            let child = process.wait().await;
            exit.complete &= child.complete;
            if let Some(error) = child.error {
                exit.error = error;
            }
        }
        if !exit.complete {
            exit.error = Error::ShutdownIncomplete;
        }
        exit
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.stop();
    }
}
pub(super) async fn start_owned(mut transport: ssh::Transport) -> Result<(Handle, Owner)> {
    let connection = match sodashitsu_domain::new_id() {
        Ok(id) => id,
        Err(_) => {
            transport.handle.stop();
            let mux = transport.owner.wait().await;
            transport.process.stop();
            let child = transport.process.wait().await;
            return Err(if mux.physical_joined && child.complete {
                Error::Internal
            } else {
                Error::ShutdownIncomplete
            });
        }
    };
    let ssh::Transport {
        peer,
        capabilities,
        nonce,
        handle,
        owner,
        incoming,
        process,
    } = transport;
    let (handle, wire) = start_wire_id(
        peer,
        capabilities,
        nonce,
        handle,
        owner,
        incoming,
        connection,
    );
    Ok((
        handle,
        Owner {
            wire,
            process: Some(process),
        },
    ))
}
pub(super) fn start_wire(
    peer: Uuid,
    capabilities: Vec<String>,
    nonce: Uuid,
    mux: mux::Handle,
    owner: mux::Owner,
    incoming: mpsc::Receiver<mux::Incoming>,
) -> Result<(Handle, WireOwner)> {
    let connection = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
    Ok(start_wire_id(
        peer,
        capabilities,
        nonce,
        mux,
        owner,
        incoming,
        connection,
    ))
}
fn start_wire_id(
    peer: Uuid,
    capabilities: Vec<String>,
    nonce: Uuid,
    mux: mux::Handle,
    owner: mux::Owner,
    incoming: mpsc::Receiver<mux::Incoming>,
    connection: Uuid,
) -> (Handle, WireOwner) {
    let info = Arc::new(Info {
        connection,
        peer,
        capabilities,
    });
    let (send, queue) = mpsc::channel(REQUESTS);
    let (stop, shutdown) = watch::channel(false);
    let (closed, status) = watch::channel(false);
    let (done, drained) = watch::channel(None);
    let delivery = DeliveryContext {
        queue: send.clone(),
        stop: stop.clone(),
        closed: status.clone(),
    };
    #[cfg(test)]
    let hooks = Arc::new(std::sync::Mutex::new(None));
    let handle = Handle {
        info: info.clone(),
        mux: mux.clone(),
        send,
        slots: Arc::new(Semaphore::new(REQUESTS)),
        stop,
        closed: status,
        drained,
        #[cfg(test)]
        hooks: hooks.clone(),
    };
    let task = tokio::spawn(driver::run(
        info,
        nonce,
        mux,
        owner,
        incoming,
        queue,
        shutdown,
        closed,
        done,
        delivery,
        #[cfg(test)]
        hooks,
    ));
    (
        handle.clone(),
        WireOwner {
            handle,
            task: Some(task),
            exit: None,
        },
    )
}

#[cfg(test)]
mod tests;

#[cfg(all(test, target_os = "linux"))]
pub(in crate::runtime) fn test_pair_link() -> (Handle, WireOwner, tokio::net::UnixStream) {
    use sodashitsu_machines::wire::{Decoder, Encoder};
    let (a, b) = tokio::net::UnixStream::pair().unwrap();
    let nonce = Uuid::new_v4();
    let (h, owner, events) =
        mux::start(Box::new(a), nonce, Decoder::new(), Encoder::new()).unwrap();
    let (h, owner) = start_wire(
        Uuid::new_v4(),
        vec!["graph-agent-v1".into()],
        nonce,
        h,
        owner,
        events,
    )
    .unwrap();
    (h, owner, b)
}
