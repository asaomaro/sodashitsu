//! Fixed-per-run pumps. Packets and worker permits remain owned until actual
//! work finishes, even if the caller has timed out or revoked the run.
use super::{
    model::{ExitReason, RunId},
    ports::{ActionDelivery, BusinessError, Features, OwnedEvent, OwnedKind, Ports, RunContext},
    runtime::{Run, Shared},
};
use crate::{
    flow::{Delivery, Enqueued, OUT_QUEUE_BYTES, TaggedOutbox},
    process::{OutputPacket, SendError, StderrPacket},
    reply,
    request::{Decoded, RequestDecoder, RequestId},
};
use serde_json::Value;
#[cfg(test)]
use serde_json::json;
use sodashitsu_persist::operation::Outcome;
use sodashitsu_protocol::json::{self as native, Limits};
use std::{
    collections::{BTreeMap, VecDeque},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::{Notify, mpsc},
    time::{Instant, sleep},
};

#[derive(Clone, Debug)]
pub(super) enum ScopeMeta {
    Panes(u64),
    PanesReply {
        revision: u64,
        id: RequestId,
    },
    PaneReply {
        pane: String,
        id: RequestId,
    },
    Owned {
        pane: String,
        target: sodashitsu_display::Target,
        reason: Option<String>,
    },
    AppCall {
        call_id: sodashitsu_apps::Id,
        target: sodashitsu_apps::CallTarget,
    },
}
pub(super) struct Item {
    pub text: String,
    pub delivery: Delivery,
    pub metadata: Option<ScopeMeta>,
}
impl Item {
    pub(super) fn owned(event: OwnedEvent) -> Self {
        let metadata = match event.kind {
            OwnedKind::Display {
                pane,
                target,
                reason,
            } => ScopeMeta::Owned {
                pane,
                target,
                reason,
            },
            OwnedKind::AppCall { call_id, target } => ScopeMeta::AppCall { call_id, target },
        };
        Self {
            text: event.text,
            delivery: Delivery::Droppable,
            metadata: Some(metadata),
        }
    }
}
#[derive(Default)]
struct Queue {
    items: VecDeque<Item>,
    drops: u64,
    panes: bool,
    notify: Arc<Notify>,
}
#[derive(Default)]
struct MailState {
    runs: BTreeMap<RunId, Queue>,
    bytes: usize,
}
#[derive(Default)]
pub(super) struct Mailbox(Mutex<MailState>);
impl Mailbox {
    pub fn register(&self, id: RunId, notify: Arc<Notify>) {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .runs
            .insert(
                id,
                Queue {
                    notify,
                    ..Queue::default()
                },
            );
    }
    pub fn remove(&self, id: &RunId) {
        let mut s = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(q) = s.runs.remove(id) {
            s.bytes -= q.items.iter().map(|i| i.text.len() + 1).sum::<usize>();
        }
    }
    pub fn post(&self, id: &RunId, item: Item) -> bool {
        let (accepted, notify) = self.post_deferred(id, item);
        if let Some(notify) = notify {
            notify.notify_one();
        }
        accepted
    }
    pub fn post_deferred(&self, id: &RunId, item: Item) -> (bool, Option<Arc<Notify>>) {
        let size = item.text.len().saturating_add(1);
        let mut s = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let bytes = s.bytes;
        let Some(q) = s.runs.get_mut(id) else {
            return (false, None);
        };
        if q.items.len() >= 32 || size > OUT_QUEUE_BYTES.saturating_sub(bytes) {
            if item.delivery == Delivery::Droppable {
                q.drops = q.drops.saturating_add(1);
                return (false, Some(q.notify.clone()));
            }
            return (false, None);
        }
        q.items.push_back(item);
        let notify = q.notify.clone();
        s.bytes += size;
        (true, Some(notify))
    }
    pub fn panes(&self, id: &RunId) {
        if let Some(q) = self
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .runs
            .get_mut(id)
        {
            q.panes = true;
            q.notify.notify_one();
        }
    }
    fn take(&self, id: &RunId) -> (Option<Item>, u64, bool) {
        let mut s = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let Some(q) = s.runs.get_mut(id) else {
            return (None, 0, false);
        };
        let item = q.items.pop_front();
        let drops = std::mem::take(&mut q.drops);
        let panes = std::mem::take(&mut q.panes);
        if let Some(i) = &item {
            s.bytes -= i.text.len() + 1;
        }
        (item, drops, panes)
    }
}
fn panes(context: &RunContext) -> Result<(Value, u64), BusinessError> {
    let (snapshot, indices, revision) = context
        .authority
        .panes()
        .map_err(|_| BusinessError::internal())?;
    // Registry validates aggregate nodes/bytes before these bounded clones.
    let values = indices
        .into_iter()
        .map(|i| snapshot.panes[i].value.clone())
        .collect();
    Ok((Value::Array(values), revision))
}
async fn build_panes(shared: &Shared, run: &Run) -> Result<(Value, u64), ()> {
    loop {
        if !run.context.authority.is_current() {
            return Err(());
        }
        let context = run.context.clone();
        let operation = match shared.work.start(Duration::from_secs(2), move |ctx| {
            ctx.ensure_live()?;
            Ok(panes(&context))
        }) {
            Ok(operation) => operation,
            Err(e) if e.kind == sodashitsu_persist::Kind::PoolFull => {
                tokio::select! {biased;_=run.context.authority.revoked()=>return Err(()),_=shared.work_notify.notified()=>{},_=sleep(Duration::from_millis(10))=>{}}
                continue;
            }
            Err(_) => return Err(()),
        };
        let result = tokio::select! {biased;_=run.context.authority.revoked()=>return Err(()),result=operation.wait()=>result};
        shared.work_notify.notify_waiters();
        return match result {
            Outcome::Finished(Ok(Ok(value))) => Ok(value),
            _ => Err(()),
        };
    }
}
struct Processed {
    line: Option<reply::ReplyLine>,
    stop: bool,
    metadata: Option<ScopeMeta>,
}
fn process(
    packet: OutputPacket,
    decoder: &Mutex<RequestDecoder>,
    context: &RunContext,
    features: &Features,
    ports: &dyn Ports,
    runtime: &tokio::runtime::Handle,
) -> Result<Processed, ()> {
    let mut decoder = decoder.lock().unwrap_or_else(|p| p.into_inner());
    match decoder.decode_line(packet.item()) {
        Decoded::Fault(f) => Ok(Processed {
            line: Some(reply::bad_line(f.error).map_err(|_| ())?),
            stop: f.stop_required,
            metadata: None,
        }),
        Decoded::Stopped => Ok(Processed {
            line: None,
            stop: true,
            metadata: None,
        }),
        Decoded::Request(request) => {
            let mut metadata = None;
            let result = if request.method() == "ext.features" {
                ports.features(context).and_then(|f| f.result()).map(Some)
            } else if request.method() == "ext.panes" {
                let (value, revision) = panes(context).map_err(|_| ())?;
                metadata = request
                    .id()
                    .cloned()
                    .map(|id| ScopeMeta::PanesReply { revision, id });
                Ok(Some(value))
            } else if !features.supports(request.method()) {
                Err(BusinessError::unsupported(request.method()))
            } else {
                let attempt = catch_unwind(AssertUnwindSafe(|| {
                    runtime.block_on(async {
                    tokio::select!{biased;_=context.authority.revoked()=>Err(BusinessError::internal()),result=ports.handle(context,&request)=>result}
                })
                }));
                match attempt {
                    Ok(result) => result,
                    Err(_) => {
                        let f = decoder.handler_failed();
                        return Ok(Processed {
                            line: Some(reply::bad_line(f.error).map_err(|_| ())?),
                            stop: f.stop_required,
                            metadata: None,
                        });
                    }
                }
            };
            if result.is_ok()
                && metadata.is_none()
                && let (Some(id), Some(params)) = (request.id(), request.params())
            {
                let pane = params
                    .get("paneId")
                    .and_then(Value::as_str)
                    .filter(|s| super::model::is_uuid(s))
                    .map(str::to_owned);
                metadata = pane.map(|pane| ScopeMeta::PaneReply {
                    pane,
                    id: id.clone(),
                });
            }
            let line = match result {
                Ok(value) => reply::success(request.id(), value),
                Err(e) => reply::failure(request.id(), &e.code, &e.message),
            }
            .map_err(|_| ())?;
            Ok(Processed {
                line,
                stop: false,
                metadata,
            })
        }
    }
}
enum SendStep {
    Sent,
    Empty,
    Full,
    Changed,
    Rebuild,
    Close(String),
    Stop,
}
// One production entry point for all queue insertions after the initial hello.
fn enqueue_outgoing(
    ports: &dyn Ports,
    context: &RunContext,
    outbox: &mut TaggedOutbox<ScopeMeta>,
    text: String,
    delivery: Delivery,
    metadata: Option<ScopeMeta>,
) -> Result<Enqueued, crate::flow::InvalidLine> {
    outbox.enqueue_tagged_observed(text, delivery, metadata, |metadata| {
        app_not_sent(ports, context, &metadata);
    })
}
fn stale_reply(
    ports: &dyn Ports,
    context: &RunContext,
    outbox: &mut TaggedOutbox<ScopeMeta>,
    id: &RequestId,
) -> SendStep {
    let line = match reply::failure(Some(id), "not_found", "the pane scope changed") {
        Ok(Some(line)) => line,
        _ => return SendStep::Stop,
    };
    outbox.discard_front();
    if matches!(
        enqueue_outgoing(
            ports,
            context,
            outbox,
            line.into_string(),
            Delivery::Required,
            None
        ),
        Ok(Enqueued::StopRequired) | Err(_)
    ) {
        SendStep::Stop
    } else {
        SendStep::Changed
    }
}
fn app_not_sent(ports: &dyn Ports, context: &RunContext, metadata: &Option<ScopeMeta>) {
    if let Some(ScopeMeta::AppCall { call_id, target }) = metadata {
        ports.app_call_not_sent(context, *call_id, target);
    }
}
fn send_front(
    ports: &dyn Ports,
    context: &RunContext,
    outbox: &mut TaggedOutbox<ScopeMeta>,
    mut send: impl FnMut(&str) -> Result<(), SendError>,
) -> SendStep {
    let metadata = outbox.front_metadata().cloned();
    let Some(line) = outbox.front() else {
        return SendStep::Empty;
    };
    let mut transport = || match send(line) {
        Ok(()) => ActionDelivery::Accepted,
        Err(SendError::Full) => ActionDelivery::Full,
        Err(_) => ActionDelivery::Closed,
    };
    let result = match &metadata {
        Some(ScopeMeta::Panes(revision) | ScopeMeta::PanesReply { revision, .. }) => {
            context.authority.with_revision(*revision, &mut transport)
        }
        Some(ScopeMeta::PaneReply { pane, .. }) => {
            context.authority.with_pane(pane, &mut transport)
        }
        Some(ScopeMeta::Owned {
            pane,
            target,
            reason: None,
        }) => {
            context.authority.with_pane(pane, || {
                // providerが誤って複数回呼んでも、実transport受付は一回に限定する。
                let mut attempted = None;
                let mut once = || *attempted.get_or_insert_with(&mut transport);
                let _reported = ports.send_owned_action(context, *target, &mut once);
                attempted.unwrap_or(ActionDelivery::Stale)
            })
        }
        Some(ScopeMeta::Owned {
            pane,
            reason: Some(reason),
            ..
        }) => match context.authority.with_pane(pane, &mut transport) {
            Err(_)
                if context.authority.is_current()
                    && matches!(reason.as_str(), "pane_closed" | "out_of_scope") =>
            {
                context.authority.with_run(&mut transport)
            }
            result => result,
        },
        Some(ScopeMeta::AppCall { call_id, target }) => {
            if target.run_id().to_string() != context.authority.run_id().as_str()
                || target.extension_key().as_str() != context.app_declarations().key()
            {
                Ok(ActionDelivery::Stale)
            } else {
                context
                    .authority
                    .with_pane(&target.pane_id().to_string(), || {
                        let mut attempted = None;
                        let mut once = || *attempted.get_or_insert_with(&mut transport);
                        let _reported =
                            ports.send_owned_app_call(context, *call_id, target, &mut once);
                        attempted.unwrap_or(ActionDelivery::Stale)
                    })
            }
        }
        None => context.authority.with_run(&mut transport),
    };
    match result {
        Ok(ActionDelivery::Accepted) => {
            outbox.ack_front();
            SendStep::Sent
        }
        Ok(ActionDelivery::Full) => SendStep::Full,
        Ok(ActionDelivery::Closed) => SendStep::Stop,
        Ok(ActionDelivery::Stale) => {
            outbox.discard_front();
            app_not_sent(ports, context, &metadata);
            SendStep::Changed
        }
        Err(_) if !context.authority.is_current() => SendStep::Stop,
        Err(_) => match metadata {
            Some(metadata @ ScopeMeta::AppCall { .. }) => {
                outbox.discard_front();
                app_not_sent(ports, context, &Some(metadata));
                SendStep::Changed
            }
            Some(ScopeMeta::Panes(_)) => {
                outbox.discard_front();
                SendStep::Rebuild
            }
            Some(ScopeMeta::PanesReply { id, .. } | ScopeMeta::PaneReply { id, .. }) => {
                stale_reply(ports, context, outbox, &id)
            }
            Some(ScopeMeta::Owned {
                pane, reason: None, ..
            }) => {
                outbox.discard_front();
                SendStep::Close(pane)
            }
            Some(ScopeMeta::Owned {
                pane,
                target,
                reason: Some(_),
            }) => {
                let line = outbox.front().expect("same front");
                let value = match native::parse(line.as_bytes(), Limits::default()) {
                    Ok(v) => v,
                    Err(_) => return SendStep::Stop,
                };
                // 閉鎖の再構成には検査済みtargetと有限metadataだけを使う。
                let safe = serde_json::json!({"type":"display.closed","paneId":target.pane(),
                    "displayId":target.id(),"version":target.version(),"name":value.get("name"),
                    "at":value.get("at"),"reason":"out_of_scope"});
                let text = match OwnedEvent::from_value(safe) {
                    Ok(event) => event.text,
                    Err(_) => return SendStep::Stop,
                };
                outbox.discard_front();
                if enqueue_outgoing(
                    ports,
                    context,
                    outbox,
                    text,
                    Delivery::Droppable,
                    Some(ScopeMeta::Owned {
                        pane: pane.clone(),
                        target,
                        reason: Some("out_of_scope".into()),
                    }),
                )
                .is_err()
                {
                    return SendStep::Stop;
                }
                SendStep::Close(pane)
            }
            None => SendStep::Stop,
        },
    }
}
async fn discard_stdout(stdout: &mut mpsc::Receiver<OutputPacket>) {
    while let Some(packet) = stdout.recv().await {
        drop(packet);
    }
}
pub(super) fn attach(
    shared: Arc<Shared>,
    run: Arc<Run>,
    mut stdout: mpsc::Receiver<OutputPacket>,
    mut stderr: mpsc::Receiver<StderrPacket>,
) {
    let reader_shared = shared.clone();
    let reader_run = run.clone();
    tokio::spawn(async move {
        let shared = reader_shared;
        let run = reader_run;
        let context = run.context.clone();
        if !context.authority.is_current() {
            discard_stdout(&mut stdout).await;
            return;
        }
        let features = match catch_unwind(AssertUnwindSafe(|| shared.ports.features(&context))) {
            Ok(Ok(f)) => Arc::new(f),
            _ => {
                shared.fail_run(&run, ExitReason::NotReading);
                discard_stdout(&mut stdout).await;
                return;
            }
        };
        let mut outbox: TaggedOutbox<ScopeMeta> = TaggedOutbox::default();
        let hello = match features.hello(&context).and_then(|value| {
            native::encode(&value, reply::outbound_limits()).map_err(|_| BusinessError::internal())
        }) {
            Ok(h) => h,
            Err(_) => {
                shared.fail_run(&run, ExitReason::NotReading);
                discard_stdout(&mut stdout).await;
                return;
            }
        };
        outbox
            .enqueue(hello, Delivery::Required)
            .expect("encoded payload");
        let mut stdout_open = true;
        let mut last_panes = String::new();
        let mut update_panes = true;
        let decoder = Arc::new(Mutex::new(RequestDecoder::default()));
        let mut stalled = None;
        loop {
            if !context.authority.is_current() {
                break;
            }
            if update_panes {
                match build_panes(&shared, &run).await {
                    Ok((p, revision)) => {
                        let encoded = match native::encode(&p, reply::outbound_limits()) {
                            Ok(v) => v,
                            Err(_) => {
                                shared.fail_run(&run, ExitReason::NotReading);
                                break;
                            }
                        };
                        if encoded != last_panes {
                            last_panes = encoded;
                            let line =
                                format!("{{\"type\":\"ext.panes\",\"panes\":{}}}", last_panes);
                            if matches!(
                                enqueue_outgoing(
                                    shared.ports.as_ref(),
                                    &context,
                                    &mut outbox,
                                    line,
                                    Delivery::Panes,
                                    Some(ScopeMeta::Panes(revision))
                                ),
                                Ok(Enqueued::StopRequired) | Err(_)
                            ) {
                                shared.fail_run(&run, ExitReason::NotReading);
                                break;
                            }
                        }
                    }
                    Err(_) => {
                        shared.fail_run(&run, ExitReason::NotReading);
                        break;
                    }
                }
                update_panes = false;
            }
            let (mut sent, batch) = (0, Instant::now());
            while sent < 16 && batch.elapsed() < Duration::from_millis(8) {
                match send_front(shared.ports.as_ref(), &context, &mut outbox, |line| {
                    run.process.try_send_line(line)
                }) {
                    SendStep::Sent => {
                        sent += 1;
                        stalled = None;
                    }
                    SendStep::Empty => {
                        stalled = None;
                        break;
                    }
                    SendStep::Full => {
                        if stalled.get_or_insert_with(Instant::now).elapsed()
                            >= Duration::from_secs(30)
                        {
                            shared.fail_run(&run, ExitReason::NotReading);
                        }
                        break;
                    }
                    SendStep::Rebuild => {
                        update_panes = true;
                        last_panes.clear();
                        break;
                    }
                    SendStep::Close(pane) => {
                        let _ = catch_unwind(AssertUnwindSafe(|| {
                            shared.ports.close_owned(&context, &pane)
                        }));
                    }
                    SendStep::Changed => {}
                    SendStep::Stop => {
                        shared.fail_run(&run, ExitReason::NotReading);
                        break;
                    }
                }
            }
            if !context.authority.is_current() {
                break;
            }
            let (item, drops, dirty) = shared.mailbox.take(context.authority.run_id());
            outbox.note_dropped(drops);
            update_panes |= dirty;
            if let Some(item) = item {
                if matches!(
                    enqueue_outgoing(
                        shared.ports.as_ref(),
                        &context,
                        &mut outbox,
                        item.text,
                        item.delivery,
                        item.metadata
                    ),
                    Ok(Enqueued::StopRequired) | Err(_)
                ) {
                    shared.fail_run(&run, ExitReason::NotReading);
                    break;
                }
                tokio::task::yield_now().await;
                continue;
            }
            if update_panes {
                tokio::task::yield_now().await;
                continue;
            }
            let flush_pending = outbox.stats().lines != 0;
            let packet = tokio::select! {biased;
             _=context.authority.revoked()=>break,
             _=run.notify.notified()=>continue,
             _=sleep(Duration::from_millis(5)),if flush_pending=>continue,
             p=stdout.recv(),if stdout_open=>match p{Some(p)=>p,None=>{stdout_open=false;continue;}},
            };
            let packet = Arc::new(Mutex::new(Some(packet)));
            let operation = loop {
                if !context.authority.is_current() {
                    break None;
                }
                let owned = packet.clone();
                let decoder = decoder.clone();
                let context = context.clone();
                let ports = shared.ports.clone();
                let features = features.clone();
                let handle = tokio::runtime::Handle::current();
                let operation = shared.work.start(Duration::from_secs(2), move |ctx| {
                    ctx.ensure_live()?;
                    let packet = owned
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .take()
                        .expect("one admitted worker owns packet");
                    Ok(process(
                        packet,
                        &decoder,
                        &context,
                        features.as_ref(),
                        ports.as_ref(),
                        &handle,
                    ))
                });
                match operation {
                    Ok(op) => break Some(op),
                    Err(e) if e.kind == sodashitsu_persist::Kind::PoolFull => {
                        tokio::select! {biased;_=run.context.authority.revoked()=>break None,_=shared.work_notify.notified()=>{},_=sleep(Duration::from_millis(10))=>{}}
                    }
                    Err(_) => break None,
                }
            };
            let Some(operation) = operation else {
                shared.fail_run(&run, ExitReason::NotReading);
                break;
            };
            let outcome = tokio::select! {biased;_=context.authority.revoked()=>break,result=operation.wait()=>result};
            shared.work_notify.notify_waiters();
            match outcome {
                Outcome::Finished(Ok(Ok(p))) => {
                    if !context.authority.is_current() {
                        break;
                    }
                    if let Some(line) = p.line
                        && matches!(
                            enqueue_outgoing(
                                shared.ports.as_ref(),
                                &context,
                                &mut outbox,
                                line.into_string(),
                                Delivery::Required,
                                p.metadata
                            ),
                            Ok(Enqueued::StopRequired) | Err(_)
                        )
                    {
                        shared.fail_run(&run, ExitReason::NotReading);
                        break;
                    }
                    if p.stop {
                        shared.fail_run(&run, ExitReason::BadLines);
                        break;
                    }
                }
                _ => {
                    shared.fail_run(&run, ExitReason::NotReading);
                    break;
                }
            }
            tokio::task::yield_now().await;
        }
        shared.mailbox.remove(context.authority.run_id());
        discard_stdout(&mut stdout).await;
    });
    tokio::spawn(async move {
        while let Some(packet) = stderr.recv().await {
            let _ = run
                .log
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(packet.bytes());
        }
        run.log.lock().unwrap_or_else(|p| p.into_inner()).finish();
        let report = run.process.wait().await;
        shared.finished(&run, report);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mailbox_has_per_run_count_global_byte_limit_and_shared_drop_accounting() {
        let mailbox = Mailbox::default();
        let a = RunId::new().unwrap();
        let b = RunId::new().unwrap();
        mailbox.register(a.clone(), Arc::new(Notify::new()));
        mailbox.register(b.clone(), Arc::new(Notify::new()));
        assert!(mailbox.post(
            &a,
            Item {
                text: "x".repeat(OUT_QUEUE_BYTES - 1),
                delivery: Delivery::Droppable,
                metadata: None
            }
        ));
        assert!(!mailbox.post(
            &b,
            Item {
                text: "x".into(),
                delivery: Delivery::Droppable,
                metadata: None
            }
        ));
        assert_eq!(mailbox.take(&b).1, 1);
        mailbox.remove(&a);
        for _ in 0..32 {
            assert!(mailbox.post(
                &b,
                Item {
                    text: "x".into(),
                    delivery: Delivery::Droppable,
                    metadata: None
                }
            ));
        }
        assert!(!mailbox.post(
            &b,
            Item {
                text: "x".into(),
                delivery: Delivery::Droppable,
                metadata: None
            }
        ));
        let (_, drops, _) = mailbox.take(&b);
        assert_eq!(drops, 1);
        mailbox.remove(&b);
        assert_eq!(mailbox.0.lock().unwrap().bytes, 0);
    }
}

#[cfg(test)]
mod scope_send_tests {
    use super::*;
    use crate::{
        controller::{
            model::{Folder, Pane, Registry, RootBinding, SessionSnapshot, Workspace},
            reconcile::Desired,
        },
        registration::{Allow, Entry, Scope},
        request::parse_request,
        trust::{fingerprint, instance_key},
    };
    const WS: &str = "00000000-0000-4000-8000-000000000001";
    const PANE: &str = "00000000-0000-4000-8000-000000000002";
    struct CurrentPorts {
        model: Mutex<sodashitsu_display::Model>,
        owner: sodashitsu_display::Id,
        pane: sodashitsu_display::Id,
    }
    impl CurrentPorts {
        fn new(context: &RunContext) -> Self {
            use sodashitsu_display::{Command, Id, Model, Now, Owner, Scope};
            let owner = Id::parse(context.authority.run_id().as_str()).unwrap();
            let pane = Id::parse(PANE).unwrap();
            let mut model = Model::new(Id::new().unwrap());
            model
                .register_owner(
                    Owner::new(
                        owner,
                        "fixture",
                        Scope::Project,
                        context.allow.contains(&Allow::ScriptHtml),
                    )
                    .unwrap(),
                )
                .unwrap();
            let Command::Set(input)=Command::from_value("display.set",Some(&json!({"paneId":PANE,"name":"test","kind":"panel","format":"text","content":"current"}))).unwrap() else {unreachable!()};
            model.set(owner, input, Now::new(0, 0).unwrap()).unwrap();
            Self {
                model: Mutex::new(model),
                owner,
                pane,
            }
        }
        fn target(&self) -> sodashitsu_display::Target {
            self.model
                .lock()
                .unwrap()
                .list(
                    self.owner,
                    self.pane,
                    sodashitsu_display::Now::new(0, 0).unwrap(),
                )
                .unwrap()[0]
                .target()
        }
        fn update(&self, script: bool) {
            use sodashitsu_display::{Command, Now};
            let mut model = self.model.lock().unwrap();
            model
                .set_script_policy(true, Now::new(0, 0).unwrap())
                .unwrap();
            let Command::Set(input)=Command::from_value("display.set",Some(&json!({"paneId":PANE,"name":"test","kind":"panel","format":if script {"script-html"}else{"text"},"content":"new-version"}))).unwrap() else {unreachable!()};
            model
                .set(self.owner, input, Now::new(0, 0).unwrap())
                .unwrap();
        }
    }
    fn queued_action(target: sodashitsu_display::Target) -> TaggedOutbox<ScopeMeta> {
        let event=super::super::ports::OwnedEvent::from_value(json!({"type":"display.action","paneId":target.pane(),"displayId":target.id(),"version":target.version(),"name":"test","operationId":sodashitsu_display::Id::new().unwrap(),"action":"go","data":{"secret":"private-event-data"},"at":"2026-11-16T00:00:00.000Z"})).unwrap();
        let mut q = TaggedOutbox::default();
        let item = Item::owned(event);
        q.enqueue_tagged(item.text, item.delivery, item.metadata)
            .unwrap();
        q
    }
    #[test]
    fn current_action_guard_accepts_full_then_discards_old_version_without_stopping_run() {
        let (_registry, c) = context();
        let ports = CurrentPorts::new(&c);
        let mut q = queued_action(ports.target());
        let mut calls = 0;
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| {
                calls += 1;
                Err(SendError::Full)
            }),
            SendStep::Full
        ));
        ports.update(false);
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| {
                calls += 1;
                Ok(())
            }),
            SendStep::Changed
        ));
        assert_eq!(calls, 1);
        assert!(c.authority.is_current());
        assert!(q.front().is_none());
        let mut q = queued_action(ports.target());
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| {
                calls += 1;
                Ok(())
            }),
            SendStep::Sent
        ));
        assert_eq!(calls, 2);
    }
    #[test]
    fn current_action_guard_discards_script_policy_revocation_and_defaults_to_stale() {
        use super::super::ports::NoServices;
        let (_registry, c) = context();
        let ports = CurrentPorts::new(&c);
        let mut q = queued_action(ports.target());
        assert!(matches!(
            send_front(
                &super::super::ports::NoServices::new().unwrap(),
                &c,
                &mut q,
                |_| panic!("no current provider")
            ),
            SendStep::Changed
        ));
        ports.update(true);
        let mut q = queued_action(ports.target());
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| Err(SendError::Full)),
            SendStep::Full
        ));
        ports
            .model
            .lock()
            .unwrap()
            .set_script_policy(false, sodashitsu_display::Now::new(0, 0).unwrap())
            .unwrap();
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| panic!("revoked policy")),
            SendStep::Changed
        ));
        assert!(c.authority.is_current());
        let features = NoServices::new().unwrap().features(&c).unwrap();
        assert_eq!(
            features.display["limits"],
            sodashitsu_display::limits::wire()
        );
        assert!(features.display["limits"].get("waitMaxMs").is_none());
        assert!(features.display["features"].as_array().unwrap().is_empty());
        assert!(
            !features
                .methods
                .iter()
                .any(|name| name.starts_with("display."))
        );
    }
    struct RepeatedCallback(bool);
    impl Ports for RepeatedCallback {
        fn features(&self, _: &RunContext) -> Result<Features, BusinessError> {
            Err(BusinessError::internal())
        }
        fn handle<'a>(
            &'a self,
            _: &'a RunContext,
            _: &'a crate::request::Request,
        ) -> super::super::ports::HandlerFuture<'a> {
            Box::pin(async { Err(BusinessError::internal()) })
        }
        fn send_owned_action(
            &self,
            _: &RunContext,
            _: sodashitsu_display::Target,
            send: &mut dyn FnMut() -> ActionDelivery,
        ) -> ActionDelivery {
            if self.0 {
                return ActionDelivery::Accepted;
            }
            let result = send();
            assert_eq!(send(), result);
            result
        }
    }
    #[test]
    fn action_transport_is_called_at_most_once_and_actual_closed_result_stops() {
        let (_registry, c) = context();
        let ports = CurrentPorts::new(&c);
        let mut calls = 0;
        let mut q = queued_action(ports.target());
        assert!(matches!(
            send_front(&RepeatedCallback(false), &c, &mut q, |_| {
                calls += 1;
                Ok(())
            }),
            SendStep::Sent
        ));
        assert_eq!(calls, 1);
        let mut q = queued_action(ports.target());
        assert!(matches!(
            send_front(&RepeatedCallback(true), &c, &mut q, |_| panic!(
                "reported success without acceptance"
            )),
            SendStep::Changed
        ));
        let mut q = queued_action(ports.target());
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| Err(SendError::Closed)),
            SendStep::Stop
        ));
    }
    impl Ports for CurrentPorts {
        fn features(&self, _: &RunContext) -> Result<Features, BusinessError> {
            Err(BusinessError::internal())
        }
        fn handle<'a>(
            &'a self,
            _: &'a RunContext,
            _: &'a crate::request::Request,
        ) -> super::super::ports::HandlerFuture<'a> {
            Box::pin(async { Err(BusinessError::internal()) })
        }
        fn send_owned_action(
            &self,
            c: &RunContext,
            target: sodashitsu_display::Target,
            send: &mut dyn FnMut() -> ActionDelivery,
        ) -> ActionDelivery {
            let owner = sodashitsu_display::Id::parse(c.authority.run_id().as_str()).unwrap();
            self.model
                .lock()
                .unwrap()
                .with_current_action(
                    owner,
                    target,
                    sodashitsu_display::Now::new(0, 0).unwrap(),
                    send,
                )
                .unwrap_or(ActionDelivery::Stale)
        }
    }
    fn snapshot(path: &str, label: &str) -> SessionSnapshot {
        let wire = format!(r#"{{"id":"{PANE}","workspaceId":"{WS}","label":"{label}"}}"#);
        SessionSnapshot {
            workspaces: vec![Workspace {
                id: WS.into(),
                cwd: path.into(),
                project_dir: None,
            }],
            panes: vec![Pane {
                id: PANE.into(),
                workspace_id: WS.into(),
                value: native::parse(wire.as_bytes(), Limits::default()).unwrap(),
            }],
        }
    }
    fn context() -> (Registry, RunContext) {
        let r = Registry::new();
        r.publish(snapshot("/one", "old-sensitive")).unwrap();
        let epoch = r.begin().unwrap();
        r.publish_roots(
            epoch,
            BTreeMap::from([(
                WS.into(),
                RootBinding {
                    folder: Folder::new("/one".into(), None),
                    root: Some("/repo".into()),
                },
            )]),
        )
        .unwrap();
        let e = Entry::from_value(
            serde_json::json!({"id":"fixture","allow":["script-html"],"execution":{"kind":"native","program":"/fixture"}}),
            Scope::Project,
        )
        .unwrap();
        let key = instance_key(Some("/repo"), &e).unwrap();
        let authority = r
            .register(
                epoch,
                key.clone(),
                RunId::new().unwrap(),
                Scope::Project,
                Some("/repo".into()),
                vec![Allow::ScriptHtml],
            )
            .unwrap();
        let d = Desired {
            digest: fingerprint(Some("/repo"), &e).unwrap(),
            entry: e,
            key,
            scope: Scope::Project,
            root: Some("/repo".into()),
            config_path: "/repo/.soda/extensions.json".into(),
            decision: super::super::model::Decision::Eligible,
            disabled_by_user: false,
            group_writable: false,
        };
        (r, RunContext::new(&d, authority))
    }
    #[test]
    fn late_scope_change_discards_queued_panes_before_transport_acceptance() {
        let (r, c) = context();
        let (value, revision) = panes(&c).unwrap();
        let mut q = TaggedOutbox::default();
        q.enqueue_tagged(
            format!(
                "{{\"type\":\"ext.panes\",\"panes\":{}}}",
                native::encode(&value, reply::outbound_limits()).unwrap()
            ),
            Delivery::Panes,
            Some(ScopeMeta::Panes(revision)),
        )
        .unwrap();
        assert!(matches!(
            send_front(
                &super::super::ports::NoServices::new().unwrap(),
                &c,
                &mut q,
                |_| Err(SendError::Full)
            ),
            SendStep::Full
        ));
        r.publish(snapshot("/two", "new")).unwrap();
        let mut sent = Vec::new();
        assert!(matches!(
            send_front(
                &super::super::ports::NoServices::new().unwrap(),
                &c,
                &mut q,
                |line| {
                    sent.push(line.to_owned());
                    Ok(())
                }
            ),
            SendStep::Rebuild
        ));
        assert!(sent.is_empty());
        let (value, revision) = panes(&c).unwrap();
        assert_eq!(value, json!([]));
        q.enqueue_tagged(
            format!(
                "{{\"type\":\"ext.panes\",\"panes\":{}}}",
                native::encode(&value, reply::outbound_limits()).unwrap()
            ),
            Delivery::Panes,
            Some(ScopeMeta::Panes(revision)),
        )
        .unwrap();
        assert!(matches!(
            send_front(
                &super::super::ports::NoServices::new().unwrap(),
                &c,
                &mut q,
                |line| {
                    sent.push(line.to_owned());
                    Ok(())
                }
            ),
            SendStep::Sent
        ));
        assert!(!sent[0].contains("old-sensitive"));
    }
    #[test]
    fn late_scope_change_discards_already_enqueued_action_and_rewrites_closed() {
        let (r, c) = context();
        let ports = CurrentPorts::new(&c);
        let target = ports.target();
        let mut q = queued_action(target);
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| Err(SendError::Full)),
            SendStep::Full
        ));
        r.publish(snapshot("/two", "new")).unwrap();
        let mut sent = Vec::new();
        assert!(matches!(
            send_front(&ports, &c, &mut q, |line| {
                sent.push(line.to_owned());
                Ok(())
            }),
            SendStep::Close(_)
        ));
        assert!(sent.is_empty());
        q.enqueue_tagged(format!(r#"{{"type":"display.closed","paneId":"{PANE}","name":"test","reason":"ttl","at":"2026-11-14T00:00:00.000Z"}}"#),Delivery::Droppable,Some(ScopeMeta::Owned{pane:PANE.into(),target,reason:Some("ttl".into())})).unwrap();
        assert!(matches!(
            send_front(&ports, &c, &mut q, |line| {
                sent.push(line.to_owned());
                Ok(())
            }),
            SendStep::Close(_)
        ));
        assert!(sent.is_empty());
        assert!(matches!(
            send_front(&ports, &c, &mut q, |line| {
                sent.push(line.to_owned());
                Ok(())
            }),
            SendStep::Sent
        ));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&sent[0]).unwrap()["reason"],
            "out_of_scope"
        );
    }
    #[test]
    fn late_scope_change_returns_safe_correlated_error_for_queued_panes_reply() {
        let (r, c) = context();
        let (value, revision) = panes(&c).unwrap();
        let request = parse_request(r#"{"method":"ext.panes","id":"native-id😀"}"#).unwrap();
        let id = request.id().unwrap().clone();
        let line = reply::success(Some(&id), Some(value)).unwrap().unwrap();
        let mut q = TaggedOutbox::default();
        q.enqueue_tagged(
            line.into_string(),
            Delivery::Required,
            Some(ScopeMeta::PanesReply { revision, id }),
        )
        .unwrap();
        r.publish(snapshot("/two", "new")).unwrap();
        let mut sent = Vec::new();
        assert!(matches!(
            send_front(
                &super::super::ports::NoServices::new().unwrap(),
                &c,
                &mut q,
                |line| {
                    sent.push(line.to_owned());
                    Ok(())
                }
            ),
            SendStep::Changed
        ));
        assert!(sent.is_empty());
        assert!(matches!(
            send_front(
                &super::super::ports::NoServices::new().unwrap(),
                &c,
                &mut q,
                |line| {
                    sent.push(line.to_owned());
                    Ok(())
                }
            ),
            SendStep::Sent
        ));
        assert!(!sent[0].contains("old-sensitive"));
        let result = native::parse(sent[0].as_bytes(), Limits::default()).unwrap();
        assert_eq!(result["id"], "native-id😀");
        assert!(sent[0].contains("not_found"));
    }
    #[test]
    fn non_scope_metadata_changes_do_not_invalidate_the_scope_stamp() {
        let (r, c) = context();
        let (_, revision) = panes(&c).unwrap();
        r.publish(snapshot("/one", "new-label")).unwrap();
        assert!(c.authority.with_revision(revision, || ()).is_ok());
    }
    #[tokio::test(start_paused = true)]
    async fn deferred_owned_mailbox_admission_never_notifies_inside_the_current_guard() {
        let mailbox = Mailbox::default();
        let id = RunId::new().unwrap();
        let wake = Arc::new(Notify::new());
        mailbox.register(id.clone(), wake.clone());
        let (accepted, notification) = mailbox.post_deferred(
            &id,
            Item {
                text: "private unit event".into(),
                delivery: Delivery::Droppable,
                metadata: None,
            },
        );
        assert!(accepted);
        assert!(
            tokio::time::timeout(Duration::from_millis(1), wake.notified())
                .await
                .is_err()
        );
        notification.unwrap().notify_one();
        tokio::time::timeout(Duration::from_millis(1), wake.notified())
            .await
            .unwrap();
        let (item, _, _) = mailbox.take(&id);
        assert!(item.is_some());
    }

    // Standalone typed-provider contract. The real App Broker/Doc guard is in 03-runtime.
    struct AppPorts {
        expected: Mutex<sodashitsu_apps::CallTarget>,
        checks: std::sync::atomic::AtomicUsize,
        drops: std::sync::atomic::AtomicUsize,
        discarded: Mutex<Vec<(sodashitsu_apps::Id, sodashitsu_apps::CallTarget)>>,
        fabricated: bool,
    }
    impl AppPorts {
        fn new(target: sodashitsu_apps::CallTarget) -> Self {
            Self {
                expected: Mutex::new(target),
                checks: 0.into(),
                drops: 0.into(),
                discarded: Mutex::new(Vec::new()),
                fabricated: false,
            }
        }
    }
    impl Ports for AppPorts {
        fn features(&self, _: &RunContext) -> Result<Features, BusinessError> {
            Err(BusinessError::internal())
        }
        fn handle<'a>(
            &'a self,
            _: &'a RunContext,
            _: &'a crate::request::Request,
        ) -> super::super::ports::HandlerFuture<'a> {
            Box::pin(async { Err(BusinessError::internal()) })
        }
        fn send_owned_app_call(
            &self,
            _: &RunContext,
            _: sodashitsu_apps::Id,
            target: &sodashitsu_apps::CallTarget,
            send: &mut dyn FnMut() -> ActionDelivery,
        ) -> ActionDelivery {
            use std::sync::atomic::Ordering;
            self.checks.fetch_add(1, Ordering::SeqCst);
            if target != &*self.expected.lock().unwrap() {
                return ActionDelivery::Stale;
            }
            if self.fabricated {
                return ActionDelivery::Accepted;
            }
            let actual = send();
            assert_eq!(send(), actual);
            actual
        }
        fn app_call_not_sent(
            &self,
            _: &RunContext,
            id: sodashitsu_apps::Id,
            target: &sodashitsu_apps::CallTarget,
        ) {
            self.drops.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.discarded.lock().unwrap().push((id, target.clone()));
        }
    }
    fn app_target(c: &RunContext) -> sodashitsu_apps::CallTarget {
        use sodashitsu_apps::{CallTarget, Id};
        CallTarget::from_value(json!({"workspace_id":WS,"tab_id":Id::new().unwrap(),"pane_id":PANE,"instance_id":Id::new().unwrap(),"run_id":c.authority.run_id().as_str(),"registration_version":Id::new().unwrap(),"extension_key":c.app_declarations().key()})).unwrap()
    }
    fn app_queue(target: sodashitsu_apps::CallTarget, params: Value) -> TaggedOutbox<ScopeMeta> {
        use sodashitsu_apps::{AppCall, Id, OperationName};
        let event = OwnedEvent::from_app_call(
            AppCall::new(
                Id::new().unwrap(),
                OperationName::parse("update").unwrap(),
                target,
                params,
            )
            .unwrap(),
        )
        .unwrap();
        let item = Item::owned(event);
        let mut q = TaggedOutbox::default();
        q.enqueue_tagged(item.text, item.delivery, item.metadata)
            .unwrap();
        q
    }
    #[test]
    fn app_front_retries_only_unsent_same_event_and_rechecks_registration_target() {
        use std::sync::atomic::Ordering;
        let (_registry, c) = context();
        let target = app_target(&c);
        let ports = AppPorts::new(target.clone());
        let mut q = app_queue(target, json!({"u":u64::MAX}));
        let original = q.front().unwrap().to_owned();
        let mut attempts = 0;
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| {
                attempts += 1;
                Err(SendError::Full)
            }),
            SendStep::Full
        ));
        assert_eq!(q.front(), Some(original.as_str()));
        *ports.expected.lock().unwrap() = app_target(&c);
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| {
                attempts += 1;
                Ok(())
            }),
            SendStep::Changed
        ));
        assert_eq!(attempts, 1);
        assert_eq!(ports.checks.load(Ordering::SeqCst), 2);
        assert_eq!(ports.drops.load(Ordering::SeqCst), 1);
        assert!(q.front().is_none());
        assert!(c.authority.is_current());
    }
    #[test]
    fn app_front_accepts_transport_once_per_attempt_and_once_per_front_event() {
        let (_registry, c) = context();
        let target = app_target(&c);
        let ports = AppPorts::new(target.clone());
        let mut q = app_queue(target, json!({}));
        let mut attempts = 0;
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| {
                attempts += 1;
                Err(SendError::Full)
            }),
            SendStep::Full
        ));
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| {
                attempts += 1;
                Ok(())
            }),
            SendStep::Sent
        ));
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| {
                attempts += 1;
                Ok(())
            }),
            SendStep::Empty
        ));
        assert_eq!(attempts, 2);
    }
    #[test]
    fn app_front_needs_actual_provider_send_and_matching_run_and_key() {
        use std::sync::atomic::Ordering;
        let (_registry, c) = context();
        let target = app_target(&c);
        let mut ports = AppPorts::new(target.clone());
        ports.fabricated = true;
        let mut q = app_queue(target.clone(), json!({}));
        let mut attempts = 0;
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| {
                attempts += 1;
                Ok(())
            }),
            SendStep::Changed
        ));
        assert_eq!(attempts, 0);
        let mut q = app_queue(target.clone(), json!({}));
        assert!(matches!(
            send_front(
                &super::super::ports::NoServices::new().unwrap(),
                &c,
                &mut q,
                |_| {
                    attempts += 1;
                    Ok(())
                }
            ),
            SendStep::Changed
        ));
        assert_eq!(attempts, 0);
        for field in ["run_id", "extension_key"] {
            let mut value = serde_json::to_value(&target).unwrap();
            value[field] = if field == "run_id" {
                json!(sodashitsu_apps::Id::new().unwrap())
            } else {
                json!("other-key")
            };
            let wrong = sodashitsu_apps::CallTarget::from_value(value).unwrap();
            let ports = AppPorts::new(wrong.clone());
            let mut q = app_queue(wrong, json!({}));
            assert!(matches!(
                send_front(&ports, &c, &mut q, |_| {
                    attempts += 1;
                    Ok(())
                }),
                SendStep::Changed
            ));
            assert_eq!(ports.checks.load(Ordering::SeqCst), 0);
            assert_eq!(ports.drops.load(Ordering::SeqCst), 1);
        }
        assert_eq!(attempts, 0);
    }
    #[test]
    fn app_front_obeys_real_registry_scope_loss_before_provider_or_transport() {
        use std::sync::atomic::Ordering;
        let (registry, c) = context();
        let target = app_target(&c);
        let ports = AppPorts::new(target.clone());
        let mut q = app_queue(target, json!({}));
        registry.publish(snapshot("/two", "new")).unwrap();
        let mut attempts = 0;
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| {
                attempts += 1;
                Ok(())
            }),
            SendStep::Changed | SendStep::Stop
        ));
        assert_eq!(attempts, 0);
        assert_eq!(ports.checks.load(Ordering::SeqCst), 0);
    }
    #[test]
    fn app_front_old_run_stop_and_actual_transport_close_never_claim_sent() {
        let (registry, c) = context();
        let target = app_target(&c);
        let ports = AppPorts::new(target.clone());
        let mut q = app_queue(target.clone(), json!({}));
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| Err(SendError::Closed)),
            SendStep::Stop
        ));
        registry.stop();
        let mut q = app_queue(target, json!({}));
        let mut attempts = 0;
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| {
                attempts += 1;
                Ok(())
            }),
            SendStep::Stop
        ));
        assert_eq!(attempts, 0);
    }
    #[test]
    fn typed_app_envelope_has_its_own_budget_without_relaxing_display_parsing() {
        let (_registry, c) = context();
        let target = app_target(&c);
        let mut q = app_queue(
            target,
            json!({"s":"x".repeat(sodashitsu_apps::limits::PARAMS_BYTES-8)}),
        );
        assert!(q.front().unwrap().len() > 64 * 1024);
        let value = native::parse(q.front().unwrap().as_bytes(), Limits::default()).unwrap();
        assert_eq!(value["type"], "app.call");
        assert!(OwnedEvent::from_value(value.clone()).is_err());
        let call = sodashitsu_apps::AppCall::from_value(value).unwrap();
        let item = Item::owned(OwnedEvent::from_app_call(call).unwrap());
        assert!(matches!(item.metadata, Some(ScopeMeta::AppCall { .. })));
        let target = CurrentPorts::new(&c).target();
        let mut display = json!({"type":"display.action","paneId":target.pane(),"displayId":target.id(),"version":target.version(),"name":"test","operationId":sodashitsu_display::Id::new().unwrap(),"action":"go","at":"now"});
        display["data"] = json!({"s":"x".repeat(64*1024)});
        assert!(OwnedEvent::from_value(display).is_err());
    }

    #[test]
    fn app_evicted_by_required_reply_notifies_exact_unsent_identity() {
        let (_registry, c) = context();
        let target = app_target(&c);
        let ports = AppPorts::new(target.clone());
        let mut q = app_queue(target.clone(), json!({"private":"test"}));
        let Some(ScopeMeta::AppCall { call_id, .. }) = q.front_metadata().cloned() else {
            panic!("expected app metadata")
        };
        for _ in 0..crate::flow::OUT_QUEUE_LINES {
            enqueue_outgoing(
                &ports,
                &c,
                &mut q,
                r#"{"type":"ext.result","ok":true}"#.into(),
                Delivery::Required,
                None,
            )
            .unwrap();
        }
        assert_eq!(*ports.discarded.lock().unwrap(), vec![(call_id, target)]);
        assert!(!q.stats().stop_required);
    }
    #[test]
    fn app_rejected_by_full_required_queue_notifies_without_stopping_run() {
        let (_registry, c) = context();
        let target = app_target(&c);
        let ports = AppPorts::new(target.clone());
        let mut q = TaggedOutbox::default();
        for _ in 0..crate::flow::OUT_QUEUE_LINES {
            enqueue_outgoing(
                &ports,
                &c,
                &mut q,
                r#"{"type":"ext.result","ok":true}"#.into(),
                Delivery::Required,
                None,
            )
            .unwrap();
        }
        let call = sodashitsu_apps::AppCall::new(
            sodashitsu_apps::Id::new().unwrap(),
            sodashitsu_apps::OperationName::parse("op").unwrap(),
            target.clone(),
            json!({}),
        )
        .unwrap();
        let id = call.call_id();
        let item = Item::owned(OwnedEvent::from_app_call(call).unwrap());
        assert_eq!(
            enqueue_outgoing(&ports, &c, &mut q, item.text, item.delivery, item.metadata).unwrap(),
            Enqueued::Dropped
        );
        assert_eq!(*ports.discarded.lock().unwrap(), vec![(id, target)]);
        assert!(!q.stats().stop_required);
        assert!(c.authority.is_current());
    }

    #[test]
    fn sent_app_front_is_not_reported_as_evicted_by_following_traffic() {
        let (_registry, c) = context();
        let target = app_target(&c);
        let ports = AppPorts::new(target.clone());
        let mut q = app_queue(target, json!({}));
        assert!(matches!(
            send_front(&ports, &c, &mut q, |_| Ok(())),
            SendStep::Sent
        ));
        for _ in 0..crate::flow::OUT_QUEUE_LINES {
            enqueue_outgoing(
                &ports,
                &c,
                &mut q,
                r#"{"type":"ext.result","ok":true}"#.into(),
                Delivery::Required,
                None,
            )
            .unwrap();
        }
        assert!(ports.discarded.lock().unwrap().is_empty());
    }
}
