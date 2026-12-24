//! Candidate on-demand reader: one logical reader, existing two physical slots.
use super::super::{Broker, Failure, Result, Status, agents};
use crate::runtime::{lifecycle::ConnectionGrant, storage::StateFiles};
use sodashitsu_persist::operation::{Operation, Outcome};
use sodashitsu_protocol::agent_usage_insights::{Request, Snapshot};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::{Semaphore, oneshot, watch};

pub(in crate::runtime::agent_usage) struct Reader {
    gate: Arc<Semaphore>,
    full: Arc<
        Mutex<
            Option<(
                sodashitsu_persist::file::Identity,
                sodashitsu_persist::file::Identity,
            )>,
        >,
    >,
}
impl Reader {
    pub(in crate::runtime::agent_usage) fn new() -> Self {
        Self {
            gate: Arc::new(Semaphore::new(1)),
            full: Arc::new(Mutex::new(None)),
        }
    }
}
impl Broker {
    pub(in crate::runtime) async fn insights_verify_namespace(
        &self,
        files: Arc<StateFiles>,
        grant: ConnectionGrant,
        deadline: Instant,
    ) -> Result<()> {
        let permit = files.reserve_namespace_check().map_err(agents::runtime)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Failure::Cancelled);
        }
        let f = files.clone();
        let op = files
            .pool
            .start(remaining, move |ctx| {
                let _permit = permit;
                f.checked_parent(ctx).map_err(|_| {
                    sodashitsu_persist::Error::new(
                        sodashitsu_persist::Kind::ParentChanged,
                        sodashitsu_persist::Stage::Read,
                    )
                })?;
                ctx.publish_read(|| ())
            })
            .map_err(|_| Failure::Busy)?;
        let cancel = op.cancellation();
        let mut disconnected = grant.cancellation().map_err(agents::runtime)?;
        let mut shutdown = self.clients.subscribe();
        let wait = op.wait();
        tokio::pin!(wait);
        let outcome = tokio::select! {biased;_=disconnected.changed()=>{cancel.cancel();wait.await},_=shutdown.changed()=>{cancel.cancel();wait.await},_=tokio::time::sleep_until(deadline.into())=>{cancel.cancel();wait.await},v=&mut wait=>v};
        let result = match outcome {
            Outcome::Finished(Ok(())) => Ok(()),
            Outcome::Finished(Err(_)) => Err(Failure::Changed),
            Outcome::CommitInProgress(p) => {
                let _ = p.wait().await;
                Err(Failure::Cancelled)
            }
            _ => Err(Failure::Cancelled),
        };
        cancel.settled().await;
        result
    }
    pub(in crate::runtime) async fn insights(
        self: &Arc<Self>,
        files: Arc<StateFiles>,
        grant: ConnectionGrant,
        request: Request,
        labels: std::collections::BTreeMap<String, String>,
        search: std::ffi::OsString,
        deadline: Instant,
    ) -> Result<Snapshot> {
        let range = super::time_range::Range::parse(&request).map_err(|e| match e {
            super::time_range::TimeError::ZoneUnavailable => Failure::Internal,
            _ => Failure::Invalid,
        })?;
        if self.clients.status() != Status::Running || Instant::now() >= deadline {
            return Err(Failure::Cancelled);
        }
        grant.check().map_err(agents::runtime)?;
        let reader = self
            .insights
            .gate
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let physical = self.reserve_read()?;
        let (send, receive) = oneshot::channel();
        let worker = self.clone();
        tokio::spawn(async move {
            let _reader = reader;
            let _physical = physical;
            worker
                .run_insights(files, grant, request, labels, range, search, deadline, send)
                .await;
        });
        receive.await.unwrap_or(Err(Failure::Internal))
    }
    async fn run_insights(
        self: Arc<Self>,
        files: Arc<StateFiles>,
        grant: ConnectionGrant,
        request: Request,
        labels: std::collections::BTreeMap<String, String>,
        range: super::time_range::Range,
        search: std::ffi::OsString,
        deadline: Instant,
        mut send: oneshot::Sender<Result<Snapshot>>,
    ) {
        let mut shutdown = self.clients.subscribe();
        let mut disconnected = match grant.cancellation() {
            Ok(v) => v,
            Err(_) => {
                let _ = send.send(Err(Failure::Unauthorized));
                return;
            }
        };
        let f = files.clone();
        let g = grant.clone();
        let open = self.start_io(deadline, move |_, ctx| super::index_open::open(ctx, &f, &g));
        let opened = match open {
            Ok(op) => settle(op, &mut send, &mut shutdown, &mut disconnected, deadline).await,
            Err(e) => Err(e),
        };
        let opened = match opened {
            Ok(v) => v,
            Err(e) => {
                let _ = send.send(Err(e));
                return;
            }
        };
        if send.is_closed()
            || self.clients.status() != Status::Running
            || grant.check().is_err()
            || Instant::now() >= deadline
        {
            return;
        }
        let f = files.clone();
        let g = grant.clone();
        let q = request.clone();
        let full = self.insights.full.clone();
        let now = match std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|v| i64::try_from(v.as_millis()).ok())
        {
            Some(v) => v,
            None => {
                let _ = send.send(Err(Failure::Internal));
                return;
            }
        };
        let op = self.start_io(deadline, move |sources, ctx| {
            let soft = (Instant::now() + Duration::from_millis(1800)).min(
                deadline
                    .checked_sub(Duration::from_millis(200))
                    .unwrap_or(deadline),
            );
            let identity = (opened.directory, opened.database);
            let evict = full
                .lock()
                .map(|mut f| {
                    if f.as_ref().is_some_and(|v| *v != identity) {
                        *f = None
                    }
                    *f == Some(identity)
                })
                .unwrap_or(false);
            let result = if evict {
                let mut opened = opened;
                super::index_slice::evict(ctx, &f, &g, &mut opened, &q, &range, &labels, now)
            } else {
                let mut muse_reader =
                    |_session: &sodashitsu_protocol::agent_report::MuseSessionId,
                     _remaining: Duration| {
                        #[cfg(target_os = "linux")]
                        {
                            crate::runtime::muse_msp::read_insight_tools(
                                ctx,
                                &search,
                                sources.muse_data_home()?,
                                _session,
                                _remaining,
                            )
                        }
                        #[cfg(not(target_os = "linux"))]
                        {
                            None
                        }
                    };
                super::index_slice::ingest(
                    ctx,
                    &f,
                    &g,
                    sources,
                    opened,
                    &q,
                    &range,
                    &labels,
                    now,
                    soft,
                    &mut muse_reader,
                )
            };
            if let Ok(mut pending) = full.lock() {
                match &result {
                    Ok(_) if evict => *pending = None,
                    Err(e)
                        if e.os_code == Some(13)
                            && ctx.target_effect() != sodashitsu_persist::TargetEffect::None =>
                    {
                        *pending = Some(identity)
                    }
                    _ => {}
                }
            }
            result
        });
        let result = match op {
            Ok(op) => settle(op, &mut send, &mut shutdown, &mut disconnected, deadline).await,
            Err(e) => Err(e),
        };
        if !send.is_closed()
            && self.clients.status() == Status::Running
            && grant.check().is_ok()
            && Instant::now() < deadline
        {
            let _ = send.send(result);
        }
    }
}
async fn settle<T: Send + 'static>(
    op: Operation<T>,
    send: &mut oneshot::Sender<Result<Snapshot>>,
    shutdown: &mut watch::Receiver<Status>,
    disconnected: &mut watch::Receiver<bool>,
    deadline: Instant,
) -> Result<T> {
    let cancel = op.cancellation();
    let wait = op.wait();
    tokio::pin!(wait);
    let outcome = tokio::select! {biased;_=send.closed()=>{cancel.cancel();wait.await},_=shutdown.changed()=>{cancel.cancel();wait.await},_=disconnected.changed()=>{cancel.cancel();wait.await},_=tokio::time::sleep_until(deadline.into())=>{cancel.cancel();wait.await},value=&mut wait=>value};
    let result = match outcome {
        Outcome::Finished(Ok(value)) => Ok(value),
        Outcome::Finished(Err(_)) => Err(Failure::Internal),
        Outcome::CommitInProgress(pending) => {
            let _ = pending.wait().await;
            Err(Failure::Cancelled)
        }
        _ => Err(Failure::Cancelled),
    };
    cancel.settled().await;
    result
}
