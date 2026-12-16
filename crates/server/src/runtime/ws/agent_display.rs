//! One display observation scope per ordinary management connection.
use super::{
    ClientLease, Error, Method, Request, Shared, WebSocket, encode, graph, publication, wait_writer,
};
use crate::runtime::{
    lifecycle::ConnectionGrant,
    panes::{BindingRun, DisplayValue, Operation},
};
use futures_util::future::select_all;
use serde_json::{Value, json};
use sodashitsu_protocol::agent_display::{Pane, Seen, Watch};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{oneshot, watch};
use uuid::Uuid;

#[derive(Default)]
pub(super) struct Screen {
    current: Option<Scope>,
}
struct Scope {
    id: Uuid,
    grant: ConnectionGrant,
    _owner: Arc<()>,
    panes: Vec<(Pane, watch::Receiver<DisplayValue>, bool, BindingRun)>,
    domain: watch::Receiver<Arc<sodashitsu_domain::SessionDocument>>,
    last_rows: Vec<Value>,
}
impl Screen {
    pub(super) async fn next(&mut self) {
        let Some(scope) = &mut self.current else {
            return std::future::pending().await;
        };
        if scope.panes.is_empty() {
            return std::future::pending().await;
        }
        if scope
            .panes
            .iter()
            .any(|(_, rx, closed, _)| !*closed && rx.has_changed().is_err())
        {
            return;
        }
        if scope
            .panes
            .iter()
            .any(|(_, _, closed, run)| !*closed && !run.is_current())
        {
            return;
        }
        let now = Instant::now();
        let deadline = scope
            .panes
            .iter()
            .filter_map(|(_, rx, _, _)| match *rx.borrow() {
                DisplayValue::Observed(state, _) => Some(state.captured_at),
                DisplayValue::Absent(captured) => Some(captured),
                DisplayValue::Unknown => None,
            })
            .map(|captured| {
                captured + Duration::from_millis(sodashitsu_agent_observation::limits::FRESH_MS)
            })
            .filter(|deadline| *deadline > now)
            .min();
        let runs: Vec<_> = scope
            .panes
            .iter()
            .filter(|(_, _, closed, _)| !*closed)
            .map(|(_, _, _, run)| run.clone())
            .collect();
        let ended = async move {
            let futures = runs
                .into_iter()
                .map(|run| Box::pin(async move { run.ended().await }))
                .collect::<Vec<_>>();
            if futures.is_empty() {
                std::future::pending().await
            } else {
                let _ = select_all(futures).await;
            }
        };
        let futures = scope
            .panes
            .iter_mut()
            .filter(|(_, rx, closed, _)| !*closed && rx.has_changed().is_ok())
            .map(|(_, rx, _, _)| Box::pin(rx.changed()))
            .collect::<Vec<_>>();
        let changed = async {
            if futures.is_empty() {
                std::future::pending().await
            } else {
                let _ = select_all(futures).await;
            }
        };
        tokio::select! {
            _ = changed => {},
            _ = ended => {},
            _ = scope.domain.changed() => {},
            _ = async { match deadline { Some(at) => tokio::time::sleep_until(at.into()).await, None => std::future::pending().await } } => {},
        }
    }

    fn rows(
        scope: &mut Scope,
        shared: &Shared,
    ) -> Result<(Vec<Value>, publication::DisplayAuthority), Error> {
        let source = shared.panes.source();
        let document = source.current()?;
        scope.domain.borrow_and_update();
        let mut runs = Vec::new();
        let rows = scope.panes.iter_mut().map(|(pane, rx, closed, run)| {
            let exists = document.snapshot().workspaces.iter().any(|workspace| workspace.id == pane.workspace_id && workspace.tabs.iter().any(|tab| tab.panes.iter().any(|p| p.id == pane.pane_id)));
            let valid = exists && run.is_current();
            if valid { runs.push((pane.run_id, run.clone())); }
            if !valid { *closed = true; }
            let value = if *closed || rx.has_changed().is_err() { *closed = true; DisplayValue::Unknown } else {
                let current = *rx.borrow_and_update();
                if valid { current } else { DisplayValue::Unknown }
            };
            let (status, agent, observed_at_ms, expires_at_ms) = match value {
                DisplayValue::Unknown => ("unknown", Value::Null, Value::Null, Value::Null),
                DisplayValue::Absent(captured) if Instant::now().checked_duration_since(captured).is_some_and(|age| age < Duration::from_millis(sodashitsu_agent_observation::limits::FRESH_MS)) => ("absent", Value::Null, Value::Null, Value::Null),
                DisplayValue::Observed(state, observed_at) if Instant::now().checked_duration_since(state.captured_at).is_some_and(|age| age < Duration::from_millis(sodashitsu_agent_observation::limits::FRESH_MS)) => {
                    let mut agent = json!({"id":state.agent.id(),"kind":state.agent.kind(),"state":state.agent.state(),"since_ms":state.since_ms,"completion_seq":state.completion_seq,"seen_seq":state.seen_seq});
                    // Only a fresh observed instance can carry a presentation name;
                    // the tracker may hold a stale name after a rename or clear.
                    #[cfg(target_os = "linux")]
                    if let Some(name) = shared.agents.names.display_name(
                        sodashitsu_protocol::agent_keys::Target {
                            workspace_id: pane.workspace_id,
                            pane_id: pane.pane_id,
                            run_id: pane.run_id,
                            agent_id: state.agent.id(),
                        },
                        state.agent.kind(),
                    ) { agent["name"] = json!(name); }
                    ("observed", agent, json!(observed_at), json!(observed_at + sodashitsu_agent_observation::limits::FRESH_MS))
                }
                _ => ("unknown", Value::Null, Value::Null, Value::Null),
            };
            let mut row = json!({"workspace_id":pane.workspace_id,"pane_id":pane.pane_id,"run_id":pane.run_id,"status":status,"agent":agent});
            if status == "observed" {
                row["observed_at_ms"] = observed_at_ms;
                row["expires_at_ms"] = expires_at_ms;
            }
            row
        }).collect();
        runs.sort_by_key(|(id, _)| *id);
        let authority = publication::DisplayAuthority {
            connection: scope.grant.clone(),
            source,
            document,
            runs: runs.into_iter().map(|(_, run)| run).collect(),
            deadline: Instant::now() + Duration::from_secs(3),
        };
        Ok((rows, authority))
    }

    pub(super) async fn request(
        &mut self,
        request: Request,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        let id = request.id;
        let result = async {
            if shared.actor.is_some() { return Err(Error::Unauthorized); }
            let grant = lease.grant(&shared.auth)?;
            if !grant.is_normal_for(&shared.clients) { return Err(Error::Unauthorized); }
            match request.method {
                Method::AgentDisplayWatch => {
                    let input = Watch::parse(request.params.ok_or(Error::InvalidInput)?).ok_or(Error::InvalidInput)?;
                    let owner = Arc::new(());
                    let caller = shared.agents.caller(lease.secret()).map_err(|_| Error::Unauthorized)?;
                    let mut panes = Vec::with_capacity(input.panes.len());
                    for pane in &input.panes {
                        let (tx, rx) = oneshot::channel();
                        shared.panes.call(lease.secret(), Operation::DisplaySubscribe(*pane, grant.clone(), tx)).await?;
                        let (rx, run) = rx.await.map_err(|_| Error::Closed)?;
                        panes.push((*pane, rx, false, run));
                    }
                    shared.panes.call(lease.secret(), Operation::DisplayInterest(input.panes, grant.clone(), caller, Arc::downgrade(&owner))).await?;
                    let mut scope = Scope {
                        id: input.subscription_id,
                        grant: grant.clone(),
                        _owner: owner,
                        panes,
                        domain: shared.panes.changed(),
                        last_rows: Vec::new(),
                    };
                    let (rows, authority) = Self::rows(&mut scope, shared)?;
                    scope.last_rows = rows.clone();
                    self.current = Some(scope);
                    Ok((grant, json!({"id":id,"result":{"subscription_id":input.subscription_id,"rows":rows}}), Some(authority)))
                }
                Method::AgentDisplaySeen => {
                    let input = Seen::parse(request.params.ok_or(Error::InvalidInput)?).ok_or(Error::InvalidInput)?;
                    let result = shared.panes.call(lease.secret(), Operation::DisplaySeen(input, grant.clone())).await?;
                    Ok((grant, json!({"id":id,"result":result}), None))
                }
                _ => Err(Error::InvalidInput),
            }
        }.await;
        match result {
            Ok((_grant, value, Some(authority))) => {
                send_scoped(socket, shared, lease, authority, value).await
            }
            Ok((grant, value, None)) => send(socket, shared, lease, grant, value).await,
            Err(error) => graph::reject(id, error, socket, shared, lease).await,
        }
    }

    pub(super) async fn deliver(
        &mut self,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        let scope = self.current.as_mut().ok_or(())?;
        let (rows, authority) = Self::rows(scope, shared).map_err(|_| ())?;
        if rows == scope.last_rows {
            return Ok(());
        }
        scope.last_rows = rows.clone();
        send_scoped(
            socket,
            shared,
            lease,
            authority,
            json!({"event":"agent_display_changed","subscription_id":scope.id,"rows":rows}),
        )
        .await
    }
}

async fn send_scoped(
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
    authority: publication::DisplayAuthority,
    value: Value,
) -> Result<(), ()> {
    let encoded = encode(&value, super::FRAME_BYTES)?;
    wait_writer(socket, lease).await?;
    publication::queue_display(socket, shared, authority, encoded)
        .map_err(|_| ())?
        .map_err(|_| ())?
        .flush(socket, lease)
        .await
}

async fn send(
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
    grant: ConnectionGrant,
    value: Value,
) -> Result<(), ()> {
    let encoded = encode(&value, super::FRAME_BYTES)?;
    wait_writer(socket, lease).await?;
    publication::queue_connection(
        socket,
        shared,
        grant,
        Instant::now() + Duration::from_secs(3),
        encoded,
    )
    .map_err(|_| ())?
    .map_err(|_| ())?
    .flush(socket, lease)
    .await
}
