//! Fixed IO owners; request cancellation never claims to cancel host work.
use crate::{
    Error, ErrorKind, Result,
    codec::{self, Event, Framer, Hello, Message, RequestLine},
};
use serde_json::Value;
use std::{
    collections::{HashMap, VecDeque},
    fmt,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::{Notify, OwnedSemaphorePermit, Semaphore, mpsc, oneshot, watch},
    task::JoinHandle,
    time::{Instant, sleep_until},
};
use uuid::Uuid;

const SLOTS: usize = 8;
const BYTES: usize = 8 * 1024 * 1024;
const QUEUED: u8 = 0;
const WRITING: u8 = 1;
const SENT: u8 = 2;
const CANCELLED: u8 = 3;
fn err(kind: ErrorKind) -> Error {
    Error::new(kind)
}
fn duration_valid(value: Duration) -> bool {
    (Duration::from_millis(1)..=Duration::from_secs(120)).contains(&value)
}
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub handshake_timeout: Duration,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            handshake_timeout: Duration::from_secs(5),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct CallOptions {
    pub timeout: Duration,
}
impl Default for CallOptions {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(10),
        }
    }
}
#[derive(Clone, Debug)]
pub struct CloseReport {
    pub transport_closed: bool,
    pub reason: Option<ErrorKind>,
    /// Pending count captured before cleanup; None if abnormal exit prevented it.
    pub unresolved: Option<usize>,
}

#[derive(Default)]
struct Events {
    queue: VecDeque<(Event, usize)>,
    bytes: usize,
    terminal: Option<Option<ErrorKind>>,
    discarded: bool,
}
struct Shared {
    ready: AtomicBool,
    cancel: watch::Sender<bool>,
    wake: Notify,
    fault: Mutex<Option<ErrorKind>>,
    events: Mutex<Events>,
    event_wake: Notify,
    closed: watch::Sender<Option<CloseReport>>,
    slots: Arc<Semaphore>,
    write_bytes: Arc<Semaphore>,
}
impl Shared {
    fn new() -> Arc<Self> {
        let (cancel, _) = watch::channel(false);
        let (closed, _) = watch::channel(None);
        Arc::new(Self {
            ready: AtomicBool::new(false),
            cancel,
            wake: Notify::new(),
            fault: Mutex::new(None),
            events: Mutex::new(Events::default()),
            event_wake: Notify::new(),
            closed,
            slots: Arc::new(Semaphore::new(SLOTS)),
            write_bytes: Arc::new(Semaphore::new(BYTES)),
        })
    }

    fn stop(&self) {
        self.ready.store(false, Ordering::Release);
        self.cancel.send_replace(true);
    }
    fn fail(&self, kind: ErrorKind) {
        let mut f = self.fault.lock().expect("fault lock");
        if f.is_none() {
            *f = Some(kind);
        }
        drop(f);
        self.wake.notify_one();
    }
    fn push_event(&self, event: Event, bytes: usize) -> Result<()> {
        let mut events = self.events.lock().expect("event lock");
        if events.discarded {
            return Ok(());
        }
        if event.kind() == "ext.panes"
            && let Some(index) = events
                .queue
                .iter()
                .position(|(e, _)| e.kind() == "ext.panes")
        {
            let (_, size) = events.queue.remove(index).expect("position");
            events.bytes -= size;
        }
        if events.queue.len() >= 32 || bytes > BYTES.saturating_sub(events.bytes) {
            return Err(err(ErrorKind::ObservationLimit));
        }
        events.bytes += bytes;
        events.queue.push_back((event, bytes));
        drop(events);
        self.event_wake.notify_one();
        Ok(())
    }
    fn publish_closed(&self, report: CloseReport) {
        self.events.lock().expect("event lock").terminal = Some(report.reason);
        self.event_wake.notify_one();
        self.closed.send_replace(Some(report));
    }
}
struct CallDrop {
    gate: Arc<AtomicU8>,
    shared: Arc<Shared>,
    armed: bool,
}
impl Drop for CallDrop {
    fn drop(&mut self) {
        if self.armed {
            let _ =
                self.gate
                    .compare_exchange(QUEUED, CANCELLED, Ordering::AcqRel, Ordering::Acquire);
            self.shared.wake.notify_one();
        }
    }
}
struct ConnectDrop(Option<Arc<Shared>>);
impl Drop for ConnectDrop {
    fn drop(&mut self) {
        if let Some(shared) = &self.0 {
            shared.stop();
        }
    }
}
struct Response {
    result: Result<Option<Value>>,
    _slot: Option<OwnedSemaphorePermit>,
    _bytes: Option<OwnedSemaphorePermit>,
}
struct Command {
    id: Uuid,
    text: String,
    gate: Arc<AtomicU8>,
    slot: OwnedSemaphorePermit,
    bytes: OwnedSemaphorePermit,
    deadline: Instant,
    reply: oneshot::Sender<Response>,
}
struct Pending {
    gate: Arc<AtomicU8>,
    slot: OwnedSemaphorePermit,
    deadline: Option<Instant>,
    reply: Option<oneshot::Sender<Response>>,
}
struct Job {
    text: String,
    gate: Arc<AtomicU8>,
    _bytes: OwnedSemaphorePermit,
}
enum Incoming {
    Line {
        message: Box<Message>,
        bytes: OwnedSemaphorePermit,
        size: usize,
    },
    End(Option<ErrorKind>),
}

#[derive(Clone)]
pub struct Client {
    shared: Arc<Shared>,
    commands: mpsc::Sender<Command>,
    hello: Arc<Hello>,
}
impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("ready", &self.shared.ready.load(Ordering::Acquire))
            .finish()
    }
}
impl Client {
    /// First polling this future admits the request. No retry or caller-supplied ID.
    pub async fn call(
        &self,
        method: &str,
        params: Option<Value>,
        options: CallOptions,
    ) -> Result<Option<Value>> {
        if !duration_valid(options.timeout) {
            return Err(err(ErrorKind::InvalidInput));
        }
        if !self.shared.ready.load(Ordering::Acquire) {
            return Err(err(ErrorKind::ClosedBeforeSend));
        }
        let slot = self
            .shared
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| err(ErrorKind::Busy))?;
        let request = RequestLine::new(method, params)?;
        let bytes = self
            .shared
            .write_bytes
            .clone()
            .try_acquire_many_owned((request.as_str().len() + 1) as u32)
            .map_err(|_| err(ErrorKind::Busy))?;
        let id = request.id();
        let gate = Arc::new(AtomicU8::new(QUEUED));
        let (reply, receive) = oneshot::channel();
        let mut guard = CallDrop {
            gate: gate.clone(),
            shared: self.shared.clone(),
            armed: true,
        };
        let command = Command {
            id,
            text: request.into_string(),
            gate: gate.clone(),
            slot,
            bytes,
            deadline: Instant::now() + options.timeout,
            reply,
        };
        if let Err(error) = self.commands.try_send(command) {
            guard.armed = false;
            return Err(err(match error {
                mpsc::error::TrySendError::Full(_) => ErrorKind::Busy,
                mpsc::error::TrySendError::Closed(_) => ErrorKind::ClosedBeforeSend,
            }));
        }
        let response = receive.await;
        guard.armed = false;
        match response {
            Ok(response) => response.result,
            Err(_) => Err(err(before_send(&gate, ErrorKind::ClosedBeforeSend))),
        }
    }
    pub fn hello(&self) -> &Hello {
        &self.hello
    }
}
pub struct Session {
    client: Client,
    event_error_seen: bool,
}
impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("client", &self.client)
            .finish()
    }
}
impl Session {
    /// Requires a Tokio runtime with IO and time enabled and cancel-safe transports.
    pub async fn connect<R, W>(reader: R, writer: W, options: Options) -> Result<Self>
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        if !duration_valid(options.handshake_timeout) {
            return Err(err(ErrorKind::InvalidInput));
        }
        let shared = Shared::new();
        let mut guard = ConnectDrop(Some(shared.clone()));
        let (commands, receive) = mpsc::channel(SLOTS);
        let (write, write_rx) = mpsc::channel(SLOTS);
        let (incoming, incoming_rx) = mpsc::channel(2);
        let (hello, hello_rx) = oneshot::channel();
        let read_handle = tokio::spawn(read_loop(reader, incoming, shared.clone()));
        let write_handle = tokio::spawn(write_loop(writer, write_rx, shared.clone()));
        let cleanup = Cleanup {
            shared: shared.clone(),
            handles: Some(vec![read_handle, write_handle]),
            unresolved: None,
        };
        tokio::spawn(coordinate(receive, write, incoming_rx, hello, cleanup));
        let hello = match tokio::time::timeout(options.handshake_timeout, hello_rx).await {
            Ok(Ok(result)) => result?,
            Ok(Err(_)) => return Err(err(ErrorKind::Internal)),
            Err(_) => return Err(err(ErrorKind::TimedOutBeforeSend)),
        };
        guard.0 = None;
        Ok(Self {
            client: Client {
                shared,
                commands,
                hello,
            },
            event_error_seen: false,
        })
    }
    pub fn client(&self) -> Client {
        self.client.clone()
    }
    pub fn hello(&self) -> &Hello {
        &self.client.hello
    }
    pub async fn next_event(&mut self) -> Result<Option<Event>> {
        loop {
            let notified = self.client.shared.event_wake.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let mut state = self.client.shared.events.lock().expect("event lock");
                if let Some((event, bytes)) = state.queue.pop_front() {
                    state.bytes -= bytes;
                    return Ok(Some(event));
                }
                if let Some(reason) = state.terminal {
                    if !self.event_error_seen {
                        self.event_error_seen = true;
                        if let Some(kind) = reason {
                            return Err(err(kind));
                        }
                    }
                    return Ok(None);
                }
            }
            notified.await;
        }
    }
    pub async fn closed(&self) -> CloseReport {
        let mut closed = self.client.shared.closed.subscribe();
        loop {
            if let Some(report) = closed.borrow().clone() {
                return report;
            }
            let _ = closed.changed().await;
        }
    }
    pub async fn close(self) -> Result<CloseReport> {
        self.client.shared.stop();
        tokio::time::timeout(Duration::from_secs(5), self.closed())
            .await
            .map_err(|_| err(ErrorKind::ShutdownIncomplete))
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.client.shared.stop();
        let mut events = self.client.shared.events.lock().expect("event lock");
        events.queue.clear();
        events.bytes = 0;
        events.discarded = true;
    }
}
fn before_send(gate: &AtomicU8, unsent: ErrorKind) -> ErrorKind {
    if gate
        .compare_exchange(QUEUED, CANCELLED, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
        || gate.load(Ordering::Acquire) == CANCELLED
    {
        unsent
    } else {
        ErrorKind::OutcomeUnknown
    }
}
fn response_error(sender: Option<oneshot::Sender<Response>>, kind: ErrorKind) {
    if let Some(sender) = sender {
        let _ = sender.send(Response {
            result: Err(err(kind)),
            _slot: None,
            _bytes: None,
        });
    }
}
struct Cleanup {
    shared: Arc<Shared>,
    handles: Option<Vec<JoinHandle<()>>>,
    unresolved: Option<usize>,
}
impl Cleanup {
    fn finish(mut self, mut report: CloseReport) -> impl std::future::Future<Output = ()> {
        // Capture before creating the future, so even an unpolled finish owns it.
        self.unresolved = report.unresolved;
        async move {
            self.shared.stop();
            while !self.handles.as_ref().expect("IO owners").is_empty() {
                if (&mut self.handles.as_mut().expect("IO owners")[0])
                    .await
                    .is_err()
                {
                    report.reason = Some(ErrorKind::Internal);
                }
                self.handles.as_mut().expect("IO owners").remove(0);
            }
            self.handles = None;
            self.shared.publish_closed(report);
        }
    }
}
impl Drop for Cleanup {
    fn drop(&mut self) {
        if let Some(handles) = self.handles.take() {
            self.shared.stop();
            let shared = self.shared.clone();
            let unresolved = self.unresolved;
            tokio::spawn(async move {
                for handle in handles {
                    let _ = handle.await;
                }
                shared.publish_closed(CloseReport {
                    transport_closed: true,
                    reason: Some(ErrorKind::Internal),
                    unresolved,
                });
            });
        }
    }
}
struct IoGuard {
    shared: Arc<Shared>,
    done: bool,
}
impl Drop for IoGuard {
    fn drop(&mut self) {
        if !self.done && !*self.shared.cancel.borrow() {
            self.shared.fail(ErrorKind::Internal);
        }
    }
}
async fn cancelled(cancel: &mut watch::Receiver<bool>) {
    if *cancel.borrow() {
        return;
    }
    let _ = cancel.changed().await;
}
async fn read_loop<R: AsyncRead + Unpin>(
    mut reader: R,
    tx: mpsc::Sender<Incoming>,
    shared: Arc<Shared>,
) {
    let mut guard = IoGuard {
        shared: shared.clone(),
        done: false,
    };
    let mut cancel = shared.cancel.subscribe();
    let budget = Arc::new(Semaphore::new(BYTES));
    let mut framer = Framer::new();
    let mut chunk = [0; codec::CHUNK_BYTES];
    let result:Result<()>=async {
        loop {
            let count=tokio::select! {biased; _=cancelled(&mut cancel)=>return Ok(()),result=reader.read(&mut chunk)=>result.map_err(|_|err(ErrorKind::Transport))?};
            if count==0 {framer.finish()?;return Ok(());}
            for line in framer.feed(&chunk[..count])? {
                let size=line.len()+1;
                let bytes=tokio::select! {biased; _=cancelled(&mut cancel)=>return Ok(()),result=budget.clone().acquire_many_owned(size as u32)=>result.map_err(|_|err(ErrorKind::Internal))?};
                let message=Box::new(codec::decode(line.as_bytes())?);
                tokio::select! {biased; _=cancelled(&mut cancel)=>return Ok(()),result=tx.send(Incoming::Line {message,bytes,size})=>if result.is_err(){return Ok(());}};
            }
            tokio::task::yield_now().await;
        }
    }.await;
    if !*cancel.borrow() {
        tokio::select! {biased; _=cancelled(&mut cancel)=>{},_=tx.send(Incoming::End(result.err().map(|e|e.kind())))=>{}};
    }
    guard.done = true;
}
async fn write_loop<W: AsyncWrite + Unpin>(
    mut writer: W,
    mut rx: mpsc::Receiver<Job>,
    shared: Arc<Shared>,
) {
    let mut guard = IoGuard {
        shared: shared.clone(),
        done: false,
    };
    let mut cancel = shared.cancel.subscribe();
    let result:Result<()>=async {
        loop {
            let job=tokio::select! {biased; _=cancelled(&mut cancel)=>return Ok(()),job=rx.recv()=>match job {Some(job)=>job,None=>return Ok(())}};
            if job.gate.compare_exchange(QUEUED,WRITING,Ordering::AcqRel,Ordering::Acquire).is_err(){continue;}
            for bytes in job.text.as_bytes().chunks(codec::CHUNK_BYTES).chain(std::iter::once(b"\n".as_slice())) {
                tokio::select! {biased; _=cancelled(&mut cancel)=>return Ok(()),result=writer.write_all(bytes)=>result.map_err(|_|err(ErrorKind::Transport))?};
                tokio::task::yield_now().await;
            }
            tokio::select! {biased; _=cancelled(&mut cancel)=>return Ok(()),result=writer.flush()=>result.map_err(|_|err(ErrorKind::Transport))?};
            job.gate.store(SENT,Ordering::Release);
        }
    }.await;
    if let Err(error) = result {
        shared.fail(error.kind());
    }
    guard.done = true;
}
async fn coordinate(
    mut commands: mpsc::Receiver<Command>,
    writer: mpsc::Sender<Job>,
    mut incoming: mpsc::Receiver<Incoming>,
    hello: oneshot::Sender<Result<Arc<Hello>>>,
    cleanup: Cleanup,
) {
    let shared = cleanup.shared.clone();
    let mut cancel = shared.cancel.subscribe();
    let mut handshake = Some(hello);
    let mut metadata: Option<Arc<Hello>> = None;
    let mut pending: HashMap<Uuid, Pending> = HashMap::new();
    let reason = loop {
        let next = pending.values().filter_map(|p| p.deadline).min();
        let deadline = async {
            match next {
                Some(time) => sleep_until(time).await,
                None => std::future::pending::<()>().await,
            }
        };
        tokio::select! {
            _=cancelled(&mut cancel)=>break None,
            _=shared.wake.notified()=>{
                if let Some(kind)=*shared.fault.lock().expect("fault lock") {break Some(kind);}
                pending.retain(|_,p|{
                    if p.gate.load(Ordering::Acquire)==CANCELLED {return false;}
                    if p.reply.as_ref().is_some_and(oneshot::Sender::is_closed) {p.reply=None;p.deadline=None;}
                    true
                });
            },
            _=deadline=>{
                let now=Instant::now();
                pending.retain(|_,p|{
                    if p.deadline.is_none_or(|deadline|deadline>now) {return true;}
                    let kind=before_send(&p.gate,ErrorKind::TimedOutBeforeSend);
                    response_error(p.reply.take(),kind);p.deadline=None;
                    kind==ErrorKind::OutcomeUnknown
                });
            },
            packet=incoming.recv()=>match packet {
                Some(Incoming::End(reason))=>break reason,
                None=>break Some(ErrorKind::Internal),
                Some(Incoming::Line {message,bytes,size})=>match *message {
                    Message::Hello(hello)=>{
                        if metadata.is_some(){break Some(ErrorKind::Protocol);}
                        let hello=Arc::new(hello);metadata=Some(hello.clone());
                        shared.ready.store(true,Ordering::Release);
                        if handshake.take().expect("initial hello").send(Ok(hello)).is_err(){break None;}
                    },
                    Message::Reply(reply)=>{
                        if metadata.is_none(){break Some(ErrorKind::Protocol);}
                        let Some(p)=pending.remove(&reply.id()) else {break Some(ErrorKind::Protocol);};
                        if !matches!(p.gate.load(Ordering::Acquire),WRITING|SENT) {break Some(ErrorKind::Protocol);}
                        if let Some(sender)=p.reply {let _=sender.send(Response {result:reply.into_result(),_slot:Some(p.slot),_bytes:Some(bytes)});}
                    },
                    Message::Event(event)=>{
                        if metadata.as_ref().is_none_or(|hello|!hello.advertises(event.kind())){break Some(ErrorKind::Protocol);}
                        if let Err(error)=shared.push_event(event,size){break Some(error.kind());}
                    },
                }
            },
            command=commands.recv()=>{
                let Some(command)=command else {break None;};
                if command.gate.load(Ordering::Acquire)==CANCELLED {continue;}
                if command.deadline<=Instant::now() {
                    response_error(Some(command.reply),before_send(&command.gate,ErrorKind::TimedOutBeforeSend));
                    continue;
                }
                let Command {id,text,gate,slot,bytes,deadline,reply}=command;
                pending.insert(id,Pending {gate:gate.clone(),slot,deadline:Some(deadline),reply:Some(reply)});
                if let Err(error)=writer.try_send(Job {text,gate:gate.clone(),_bytes:bytes}) {
                    let mut p=pending.remove(&id).expect("inserted");
                    let kind=match error {mpsc::error::TrySendError::Full(_)=>ErrorKind::Busy,mpsc::error::TrySendError::Closed(_)=>ErrorKind::ClosedBeforeSend};
                    response_error(p.reply.take(),before_send(&gate,kind));
                }
            },
        }
    };
    shared.stop();
    commands.close();
    if let Some(hello) = handshake {
        let _ = hello.send(Err(err(reason.unwrap_or(ErrorKind::ClosedBeforeSend))));
    }
    let unresolved = pending.len();
    for (_, mut p) in pending.drain() {
        response_error(
            p.reply.take(),
            before_send(&p.gate, ErrorKind::ClosedBeforeSend),
        );
    }
    while let Ok(command) = commands.try_recv() {
        response_error(
            Some(command.reply),
            before_send(&command.gate, ErrorKind::ClosedBeforeSend),
        );
    }
    drop(writer);
    drop(incoming);
    drop(commands);
    cleanup
        .finish(CloseReport {
            transport_closed: true,
            reason,
            unresolved: Some(unresolved),
        })
        .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn closed_writer_is_known_closed_before_send() {
        let shared = Shared::new();
        let (commands, rx) = mpsc::channel(SLOTS);
        let (writer, writer_rx) = mpsc::channel(SLOTS);
        drop(writer_rx);
        let (_input, incoming) = mpsc::channel(2);
        let (hello, _hello_rx) = oneshot::channel();
        let task = tokio::spawn(coordinate(
            rx,
            writer,
            incoming,
            hello,
            Cleanup {
                shared: shared.clone(),
                handles: Some(Vec::new()),
                unresolved: None,
            },
        ));
        let request = RequestLine::new("ext.features", None).unwrap();
        let (reply, result) = oneshot::channel();
        let gate = Arc::new(AtomicU8::new(QUEUED));
        commands
            .send(Command {
                id: request.id(),
                text: request.into_string(),
                gate: gate.clone(),
                slot: shared.slots.clone().acquire_owned().await.unwrap(),
                bytes: shared.write_bytes.clone().acquire_owned().await.unwrap(),
                deadline: Instant::now() + Duration::from_secs(5),
                reply,
            })
            .await
            .unwrap_or_else(|_| panic!("test command channel"));
        assert_eq!(
            result.await.unwrap().result.unwrap_err().kind(),
            ErrorKind::ClosedBeforeSend
        );
        assert_eq!(gate.load(Ordering::Acquire), CANCELLED);
        shared.stop();
        task.await.unwrap();
    }
    #[tokio::test]
    async fn dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end() {
        for mode in 0..3 {
            let shared = Shared::new();
            let mut closed = shared.closed.subscribe();
            let (release, wait) = oneshot::channel();
            let (ended, observed) = oneshot::channel();
            let handle = tokio::spawn(async move {
                let _ = wait.await;
                let _ = ended.send(());
            });
            let cleanup = Cleanup {
                shared: shared.clone(),
                handles: Some(vec![handle]),
                unresolved: None,
            };
            if mode != 0 {
                let mut finish = Box::pin(cleanup.finish(CloseReport {
                    transport_closed: true,
                    reason: None,
                    unresolved: Some(1),
                }));
                if mode == 2 {
                    assert!(
                        std::future::poll_fn(|cx| Poll::Ready(finish.as_mut().poll(cx)))
                            .await
                            .is_pending()
                    );
                }
                drop(finish);
            } else {
                let task = tokio::spawn(async move {
                    let _cleanup = cleanup;
                    panic!("injected coordinator panic");
                });
                assert!(task.await.is_err());
            }
            assert!(*shared.cancel.borrow());
            assert!(closed.borrow().is_none());
            release.send(()).unwrap();
            observed.await.unwrap();
            tokio::time::timeout(Duration::from_secs(2), closed.changed())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                closed.borrow().as_ref().unwrap().reason,
                Some(ErrorKind::Internal)
            );
            assert_eq!(
                closed.borrow().as_ref().unwrap().unresolved,
                if mode == 0 { None } else { Some(1) }
            );
        }
    }
    use std::task::Poll;
}
