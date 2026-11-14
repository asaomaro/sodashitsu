//! Fixed-per-run pumps. Packets and worker permits remain owned until actual
//! work finishes, even if the caller has timed out or revoked the run.
use super::{
    model::{ExitReason, RunId},
    ports::{BusinessError, Features, Ports, RunContext},
    runtime::{Run, Shared},
};
use crate::{
    flow::{Delivery, Enqueued, OUT_QUEUE_BYTES, TaggedOutbox},
    process::{OutputPacket, SendError, StderrPacket},
    reply,
    request::{Decoded, RequestDecoder, RequestId},
};
use sodashitsu_persist::operation::Outcome;
use sodashitsu_protocol::{
    json_values::{self, Limits, NormalizedJson},
    raw_json::parse_raw,
};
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
        reason: Option<String>,
    },
}
pub(super) struct Item {
    pub text: String,
    pub delivery: Delivery,
    pub metadata: Option<ScopeMeta>,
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
        let size = item.text.len().saturating_add(1);
        let mut s = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let bytes = s.bytes;
        let Some(q) = s.runs.get_mut(id) else {
            return false;
        };
        if q.items.len() >= 32 || size > OUT_QUEUE_BYTES.saturating_sub(bytes) {
            if item.delivery == Delivery::Droppable {
                q.drops = q.drops.saturating_add(1);
                q.notify.notify_one();
            }
            return false;
        }
        q.items.push_back(item);
        q.notify.notify_one();
        s.bytes += size;
        true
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
fn panes(context: &RunContext) -> Result<(NormalizedJson, u64), BusinessError> {
    let (snapshot, indices, revision) = context
        .authority
        .panes()
        .map_err(|_| BusinessError::internal())?;
    let mut bytes = 2usize;
    for i in &indices {
        bytes = bytes
            .checked_add(snapshot.panes[*i].wire.as_str().len() + 1)
            .filter(|n| *n < OUT_QUEUE_BYTES)
            .ok_or_else(BusinessError::internal)?;
    }
    let mut text = String::new();
    text.try_reserve_exact(bytes)
        .map_err(|_| BusinessError::internal())?;
    text.push('[');
    for (i, n) in indices.into_iter().enumerate() {
        if i != 0 {
            text.push(',');
        }
        text.push_str(snapshot.panes[n].wire.as_str());
    }
    text.push(']');
    json_values::normalize_text(&text, Limits::outbound())
        .map(|value| (value, revision))
        .map_err(|_| BusinessError::internal())
}
async fn build_panes(shared: &Shared, run: &Run) -> Result<(NormalizedJson, u64), ()> {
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
            let result = if request.method().matches("ext.features") {
                ports.features(context).and_then(|f| f.result()).map(Some)
            } else if request.method().matches("ext.panes") {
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
                let mut pane = None;
                params
                    .visit_object_fields(|k, v| {
                        if k.string_matches("paneId") {
                            pane = v
                                .string_utf16(36)
                                .ok()
                                .and_then(|s| s.to_string_strict().ok())
                                .filter(|s| super::model::is_uuid(s));
                        }
                    })
                    .map_err(|_| ())?;
                metadata = pane.map(|pane| ScopeMeta::PaneReply {
                    pane,
                    id: id.clone(),
                });
            }
            let line = match result {
                Ok(value) => reply::success(
                    request.id(),
                    value
                        .as_ref()
                        .map(|v| parse_raw(v.as_str()).expect("NormalizedJson valid")),
                ),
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
fn stale_reply(outbox: &mut TaggedOutbox<ScopeMeta>, id: &RequestId) -> SendStep {
    let line = match reply::failure(
        Some(id),
        &"not_found".into(),
        &"the pane scope changed".into(),
    ) {
        Ok(Some(line)) => line,
        _ => return SendStep::Stop,
    };
    outbox.discard_front();
    if matches!(
        outbox.enqueue(line.into_string(), Delivery::Required),
        Ok(Enqueued::StopRequired) | Err(_)
    ) {
        SendStep::Stop
    } else {
        SendStep::Changed
    }
}
fn send_front(
    context: &RunContext,
    outbox: &mut TaggedOutbox<ScopeMeta>,
    mut send: impl FnMut(&str) -> Result<(), SendError>,
) -> SendStep {
    let metadata = outbox.front_metadata().cloned();
    let Some(line) = outbox.front() else {
        return SendStep::Empty;
    };
    let result = match &metadata {
        Some(ScopeMeta::Panes(revision) | ScopeMeta::PanesReply { revision, .. }) => {
            context.authority.with_revision(*revision, || send(line))
        }
        Some(ScopeMeta::PaneReply { pane, .. } | ScopeMeta::Owned { pane, reason: None }) => {
            context.authority.with_pane(pane, || send(line))
        }
        Some(ScopeMeta::Owned {
            pane,
            reason: Some(reason),
        }) => match context.authority.with_pane(pane, || send(line)) {
            Err(_)
                if context.authority.is_current()
                    && matches!(reason.as_str(), "pane_closed" | "out_of_scope") =>
            {
                context.authority.with_run(|| send(line))
            }
            result => result,
        },
        None => context.authority.with_run(|| send(line)),
    };
    match result {
        Ok(Ok(())) => {
            outbox.ack_front();
            SendStep::Sent
        }
        Ok(Err(SendError::Full)) => SendStep::Full,
        Ok(Err(_)) => SendStep::Stop,
        Err(_) if !context.authority.is_current() => SendStep::Stop,
        Err(_) => match metadata {
            Some(ScopeMeta::Panes(_)) => {
                outbox.discard_front();
                SendStep::Rebuild
            }
            Some(ScopeMeta::PanesReply { id, .. } | ScopeMeta::PaneReply { id, .. }) => {
                stale_reply(outbox, &id)
            }
            Some(ScopeMeta::Owned { pane, reason: None }) => {
                outbox.discard_front();
                SendStep::Close(pane)
            }
            Some(ScopeMeta::Owned {
                pane,
                reason: Some(_),
            }) => {
                let line = outbox.front().expect("same front");
                let text = line.strip_suffix('}').expect("validated event object");
                let rewritten = format!("{text},\"reason\":\"out_of_scope\"}}");
                let value = match json_values::normalize_text(&rewritten, Limits::outbound()) {
                    Ok(v) => v,
                    Err(_) => return SendStep::Stop,
                };
                outbox.discard_front();
                if outbox
                    .enqueue_tagged(
                        value.into_string(),
                        Delivery::Droppable,
                        Some(ScopeMeta::Owned {
                            pane: pane.clone(),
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
        let hello = match features.hello(&context) {
            Ok(h) => h,
            Err(_) => {
                shared.fail_run(&run, ExitReason::NotReading);
                discard_stdout(&mut stdout).await;
                return;
            }
        };
        outbox
            .enqueue(hello.into_string(), Delivery::Required)
            .expect("normalized payload");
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
                        if p.as_str() != last_panes {
                            last_panes = p.as_str().into();
                            let line =
                                format!("{{\"type\":\"ext.panes\",\"panes\":{}}}", p.as_str());
                            if matches!(
                                outbox.enqueue_tagged(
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
                match send_front(&context, &mut outbox, |line| {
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
                    outbox.enqueue_tagged(item.text, item.delivery, item.metadata),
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
                            outbox.enqueue_tagged(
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
        approval::{entry_digest, instance_key},
        config::{PathFlavor, Scope, parse_extensions_json},
        controller::{
            model::{Folder, Pane, Registry, RootBinding, SessionSnapshot, Workspace},
            reconcile::Desired,
        },
        request::parse_request,
    };
    const WS: &str = "00000000-0000-4000-8000-000000000001";
    const PANE: &str = "00000000-0000-4000-8000-000000000002";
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
                wire: json_values::normalize_text(&wire, Limits::default()).unwrap(),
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
        let e = parse_extensions_json(
            r#"{"extensions":[{"id":"fixture","command":"noop"}]}"#,
            PathFlavor::Posix,
            Scope::Project,
        )
        .entries
        .remove(0);
        let key = instance_key(Scope::Project, Some("/repo"), "fixture").unwrap();
        let authority = r
            .register(
                epoch,
                key.clone(),
                RunId::new().unwrap(),
                Scope::Project,
                Some("/repo".into()),
                vec![],
            )
            .unwrap();
        let d = Desired {
            digest: entry_digest("/repo", e.entry()),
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
            format!("{{\"type\":\"ext.panes\",\"panes\":{}}}", value.as_str()),
            Delivery::Panes,
            Some(ScopeMeta::Panes(revision)),
        )
        .unwrap();
        assert!(matches!(
            send_front(&c, &mut q, |_| Err(SendError::Full)),
            SendStep::Full
        ));
        r.publish(snapshot("/two", "new")).unwrap();
        let mut sent = Vec::new();
        assert!(matches!(
            send_front(&c, &mut q, |line| {
                sent.push(line.to_owned());
                Ok(())
            }),
            SendStep::Rebuild
        ));
        assert!(sent.is_empty());
        let (value, revision) = panes(&c).unwrap();
        assert_eq!(value.as_str(), "[]");
        q.enqueue_tagged(
            format!("{{\"type\":\"ext.panes\",\"panes\":{}}}", value.as_str()),
            Delivery::Panes,
            Some(ScopeMeta::Panes(revision)),
        )
        .unwrap();
        assert!(matches!(
            send_front(&c, &mut q, |line| {
                sent.push(line.to_owned());
                Ok(())
            }),
            SendStep::Sent
        ));
        assert!(!sent[0].contains("old-sensitive"));
    }
    #[test]
    fn late_scope_change_discards_already_enqueued_action_and_rewrites_closed() {
        let (r, c) = context();
        let mut q = TaggedOutbox::default();
        q.enqueue_tagged(format!(r#"{{"type":"display.action","paneId":"{PANE}","data":{{"secret":"old-sensitive"}}}}"#),Delivery::Droppable,Some(ScopeMeta::Owned{pane:PANE.into(),reason:None})).unwrap();
        assert!(matches!(
            send_front(&c, &mut q, |_| Err(SendError::Full)),
            SendStep::Full
        ));
        r.publish(snapshot("/two", "new")).unwrap();
        let mut sent = Vec::new();
        assert!(matches!(
            send_front(&c, &mut q, |line| {
                sent.push(line.to_owned());
                Ok(())
            }),
            SendStep::Close(_)
        ));
        assert!(sent.is_empty());
        q.enqueue_tagged(format!(r#"{{"type":"display.closed","paneId":"{PANE}","name":"test","reason":"ttl","at":"2026-11-14T00:00:00.000Z"}}"#),Delivery::Droppable,Some(ScopeMeta::Owned{pane:PANE.into(),reason:Some("ttl".into())})).unwrap();
        assert!(matches!(
            send_front(&c, &mut q, |line| {
                sent.push(line.to_owned());
                Ok(())
            }),
            SendStep::Close(_)
        ));
        assert!(sent.is_empty());
        assert!(matches!(
            send_front(&c, &mut q, |line| {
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
        let request = parse_request(r#"{"method":"ext.panes","id":"\ud800"}"#).unwrap();
        let id = request.id().unwrap().clone();
        let line = reply::success(Some(&id), Some(parse_raw(value.as_str()).unwrap()))
            .unwrap()
            .unwrap();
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
            send_front(&c, &mut q, |line| {
                sent.push(line.to_owned());
                Ok(())
            }),
            SendStep::Changed
        ));
        assert!(sent.is_empty());
        assert!(matches!(
            send_front(&c, &mut q, |line| {
                sent.push(line.to_owned());
                Ok(())
            }),
            SendStep::Sent
        ));
        assert!(!sent[0].contains("old-sensitive"));
        let raw = parse_raw(&sent[0]).unwrap();
        let mut id = None;
        raw.visit_object_fields(|k, v| {
            if k.string_matches("id") {
                id = Some(v.string_utf16(64).unwrap());
            }
        })
        .unwrap();
        assert_eq!(id.unwrap().units(), &[0xd800]);
        assert!(sent[0].contains("not_found"));
    }
    #[test]
    fn non_scope_metadata_changes_do_not_invalidate_the_scope_stamp() {
        let (r, c) = context();
        let (_, revision) = panes(&c).unwrap();
        r.publish(snapshot("/one", "new-label")).unwrap();
        assert!(c.authority.with_revision(revision, || ()).is_ok());
    }
}
