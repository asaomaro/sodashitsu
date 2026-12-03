//! Bounded operation tickets for local desktop conversations. This registry is
//! process-local: a restart invalidates every ticket and receipt.
use super::{
    Error, Result, Shared,
    lifecycle::{ClientLease, ConnectionGrant},
    panes::DesktopActionTarget,
};
use sha2::{Digest, Sha256};
use sodashitsu_agent_observation::{Evidence, Kind, Request};
use sodashitsu_domain::{DesktopBinding, DesktopEngine};
use sodashitsu_protocol::desktop_conversation::{
    Action, Binding, Change, Current, Engine, Get, Outcome, Receipt, ReceiptRequest, State,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

const TICKET_LIFETIME: Duration = Duration::from_secs(60);
const RECEIPT_LIFETIME: Duration = Duration::from_secs(600);
const TICKETS: usize = 64;
const RECEIPTS: usize = 256;
const IN_FLIGHT: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Admission {
    Accepted,
    Known(Receipt),
    Conflict,
    Busy,
    Invalid,
}

struct Ticket {
    id: Uuid,
    expires: Instant,
}
struct Entry {
    fingerprint: [u8; 32],
    result: Receipt,
    completed: Option<Instant>,
    starting: bool,
}

pub(super) struct Registry {
    boot_id: Uuid,
    tickets: HashMap<Uuid, Ticket>,
    entries: HashMap<(Uuid, Uuid), Entry>,
}

impl Registry {
    pub(super) fn new() -> Self {
        Self {
            boot_id: Uuid::new_v4(),
            tickets: HashMap::new(),
            entries: HashMap::new(),
        }
    }
    pub(super) fn boot_id(&self) -> Uuid {
        self.boot_id
    }

    fn prune(&mut self, now: Instant) {
        self.tickets.retain(|_, ticket| ticket.expires > now);
        self.entries.retain(|_, entry| {
            entry
                .completed
                .is_none_or(|time| now.saturating_duration_since(time) < RECEIPT_LIFETIME)
        });
    }

    pub(super) fn ticket(&mut self, device: Uuid, now: Instant) -> Option<Uuid> {
        self.prune(now);
        if device.is_nil() {
            return None;
        }
        if let Some(ticket) = self.tickets.get(&device) {
            return Some(ticket.id);
        }
        if self.tickets.len() == TICKETS {
            return None;
        }
        let id = Uuid::new_v4();
        self.tickets.insert(
            device,
            Ticket {
                id,
                expires: now + TICKET_LIFETIME,
            },
        );
        Some(id)
    }

    pub(super) fn admit(&mut self, change: &Change, now: Instant) -> Admission {
        self.prune(now);
        if change.boot_id != self.boot_id || !change.valid() {
            return Admission::Invalid;
        }
        // Serialize only for hashing; plaintext is not retained in the registry.
        let Ok(encoded) = serde_json::to_vec(change) else {
            return Admission::Invalid;
        };
        let fingerprint: [u8; 32] = Sha256::digest(encoded).into();
        let key = (change.device_id, change.operation_id);
        if let Some(entry) = self.entries.get(&key) {
            return if entry.fingerprint == fingerprint {
                Admission::Known(entry.result)
            } else {
                Admission::Conflict
            };
        }
        if !self
            .tickets
            .get(&change.device_id)
            .is_some_and(|ticket| ticket.id == change.operation_id)
        {
            return Admission::Invalid;
        }
        if self.entries.len() >= RECEIPTS
            || self
                .entries
                .values()
                .filter(|entry| entry.completed.is_none())
                .count()
                >= IN_FLIGHT
            || self.entries.iter().any(|((device, _), entry)| {
                *device == change.device_id && entry.completed.is_none()
            })
        {
            return Admission::Busy;
        }
        self.tickets.remove(&change.device_id);
        self.entries.insert(
            key,
            Entry {
                fingerprint,
                result: Receipt::Pending,
                completed: None,
                starting: matches!(change.action, Action::Start { .. }),
            },
        );
        Admission::Accepted
    }

    pub(super) fn finish(&mut self, device: Uuid, operation: Uuid, result: Outcome, now: Instant) {
        if let Some(entry) = self.entries.get_mut(&(device, operation)) {
            if entry.completed.is_none() {
                entry.result = Receipt::Complete(result);
                entry.completed = Some(now);
            }
        }
    }

    pub(super) fn receipt(&mut self, device: Uuid, operation: Uuid, now: Instant) -> Receipt {
        self.prune(now);
        self.entries
            .get(&(device, operation))
            .map_or(Receipt::Missing, |entry| entry.result)
    }

    fn starting(&self, device: Uuid) -> bool {
        self.entries.iter().any(|((owner, _), entry)| {
            *owner == device && entry.starting && entry.completed.is_none()
        })
    }
}

pub(in crate::runtime) struct OperationReceipt {
    registry: Arc<Mutex<Registry>>,
    pub device: Uuid,
    pub operation: Uuid,
}

impl OperationReceipt {
    pub(in crate::runtime) fn finish(&self, outcome: Outcome) {
        if let Ok(mut registry) = self.registry.lock() {
            registry.finish(self.device, self.operation, outcome, Instant::now());
        }
    }
}

impl Drop for OperationReceipt {
    fn drop(&mut self) {
        self.finish(Outcome::Unknown);
    }
}

fn grant(shared: &Shared, lease: &ClientLease, local: bool) -> Result<ConnectionGrant> {
    if !local || shared.actor.is_some() {
        return Err(Error::Unauthorized);
    }
    let grant = lease.grant(&shared.auth)?;
    if !grant.is_normal_for(&shared.clients) {
        return Err(Error::Unauthorized);
    }
    Ok(grant)
}

pub(super) async fn get(
    shared: &Shared,
    lease: &ClientLease,
    local: bool,
    request: Get,
) -> Result<Current> {
    let grant = grant(shared, lease, local)?;
    let mut selection = shared.panes.desktop_selection(request.device_id).await?;
    let mut actor_id = None;
    if let (Some(binding), Some(run)) = (&selection.binding, &selection.run) {
        let observed = tokio::time::timeout(
            Duration::from_secs(2),
            observe(
                shared,
                lease.secret(),
                binding,
                run,
                Instant::now() + Duration::from_secs(2),
            ),
        )
        .await;
        match observed {
            Ok(Ok((id, evidence, _, _))) => {
                actor_id = Some(id);
                selection.state = if evidence == Evidence::ScreenIdle {
                    State::Ready
                } else {
                    State::Unavailable
                };
            }
            Ok(Err(Error::Conflict)) => selection.state = State::Changed,
            _ => {}
        }
        if !run.is_current() || !shared.panes.desktop_binding_current(binding)? {
            return Err(Error::Conflict);
        }
    }
    grant.publish(|| {
        let mut registry = shared
            .desktop_conversation
            .lock()
            .map_err(|_| Error::Internal)?;
        let state = if registry.starting(request.device_id)
            && matches!(selection.state, State::Uncreated | State::Stopped)
        {
            State::Starting
        } else {
            selection.state
        };
        let operation_id = matches!(
            state,
            State::Uncreated | State::Stopped | State::Ready | State::Unavailable
        )
        .then(|| registry.ticket(request.device_id, Instant::now()))
        .flatten();
        Ok(Current {
            boot_id: registry.boot_id(),
            engines: shared.desktop_engines.clone(),
            binding: selection.binding.map(|binding| to_wire(binding, actor_id)),
            state,
            operation_id,
        })
    })?
}

pub(super) fn change(
    shared: &Arc<Shared>,
    lease: &ClientLease,
    local: bool,
    request: Change,
) -> Result<Receipt> {
    let grant = grant(shared, lease, local)?;
    let admitted = grant.publish(|| {
        shared
            .desktop_conversation
            .lock()
            .map_err(|_| Error::Internal)
            .map(|mut registry| registry.admit(&request, Instant::now()))
    })??;
    match admitted {
        Admission::Known(receipt) => return Ok(receipt),
        Admission::Conflict => return Err(Error::Conflict),
        Admission::Busy => return Err(Error::Busy),
        Admission::Invalid => return Err(Error::InvalidInput),
        Admission::Accepted => {}
    }
    let operation = OperationReceipt {
        registry: shared.desktop_conversation.clone(),
        device: request.device_id,
        operation: request.operation_id,
    };
    match request.action {
        Action::Start { engine } => {
            shared.operator_requests.start_desktop(
                shared.files.clone(),
                grant,
                operation,
                request.binding_revision,
                engine,
            );
        }
        action => {
            let Some(owner) = shared.operator_requests.hold_desktop_action() else {
                operation.finish(Outcome::Failed);
                return Ok(Receipt::Complete(Outcome::Failed));
            };
            let shared = shared.clone();
            let secret = lease.secret();
            tokio::spawn(async move {
                let _owner = owner;
                let outcome = execute_action(
                    &shared,
                    secret,
                    grant,
                    request.device_id,
                    request.binding_revision,
                    action,
                )
                .await;
                operation.finish(outcome);
            });
        }
    }
    read_receipt(shared, request.device_id, request.operation_id)
}

pub(super) fn receipt(
    shared: &Shared,
    lease: &ClientLease,
    local: bool,
    request: ReceiptRequest,
) -> Result<Receipt> {
    grant(shared, lease, local)?
        .publish(|| read_receipt(shared, request.device_id, request.operation_id))?
}

fn read_receipt(shared: &Shared, device: Uuid, operation: Uuid) -> Result<Receipt> {
    Ok(shared
        .desktop_conversation
        .lock()
        .map_err(|_| Error::Internal)?
        .receipt(device, operation, Instant::now()))
}

async fn execute_action(
    shared: &Shared,
    secret: crate::auth::Secret,
    grant: ConnectionGrant,
    device: Uuid,
    revision: Option<Uuid>,
    action: Action,
) -> Outcome {
    let (run_id, agent_id, text) = match action {
        Action::Send {
            run_id,
            agent_id,
            text,
        } => (run_id, agent_id, Some(text)),
        Action::Stop { run_id, agent_id } => (run_id, agent_id, None),
        Action::Start { .. } => return Outcome::Failed,
    };
    let unchanged = if text.is_some() {
        Outcome::NotSent
    } else {
        Outcome::Failed
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    let target = async {
        let selected = shared.panes.desktop_selection(device).await?;
        let binding = selected
            .binding
            .filter(|binding| {
                binding.run_id == run_id && Some(binding.binding_revision) == revision
            })
            .ok_or(Error::Conflict)?;
        let run = selected.run.ok_or(Error::Conflict)?;
        let manual_input = run.manual_input_generation();
        let (id, evidence, proof, verified_at) = loop {
            grant.check()?;
            match observe(shared, secret.clone(), &binding, &run, deadline).await {
                Err(Error::Busy) if Instant::now() + super::agents::RUN_INTERVAL < deadline => {
                    tokio::time::sleep(super::agents::RUN_INTERVAL).await;
                }
                result => break result?,
            }
        };
        if id != agent_id || (text.is_some() && evidence != Evidence::ScreenIdle) {
            return Err(Error::Conflict);
        }
        let kind = match binding.engine {
            DesktopEngine::Claude => Kind::Claude,
            DesktopEngine::Codex => Kind::Codex,
        };
        Ok((
            DesktopActionTarget {
                binding,
                run,
                proof,
                verified_at,
                grant,
                deadline,
            },
            kind,
            manual_input,
        ))
    };
    let Ok(Ok((target, kind, manual_input))) =
        tokio::time::timeout_at(deadline.into(), target).await
    else {
        return unchanged;
    };
    if let Some(text) = text {
        use sodashitsu_pty::InputWrite;
        return match shared
            .panes
            .send_desktop(
                target,
                agent_id,
                kind,
                shared.panes.agent_context(),
                text,
                manual_input,
            )
            .await
        {
            Ok(InputWrite::Written(_)) => Outcome::Sent,
            Ok(InputWrite::Partial(_)) => Outcome::Partial,
            Ok(InputWrite::Unknown) | Err(Error::OutcomeUnknown) => Outcome::Unknown,
            _ => unchanged,
        };
    }
    match shared.panes.stop_desktop(secret, target).await {
        Ok(()) => Outcome::Stopped,
        Err(Error::ShutdownIncomplete | Error::Closed | Error::OutcomeUnknown) => Outcome::Unknown,
        Err(_) => unchanged,
    }
}

async fn observe(
    shared: &Shared,
    secret: crate::auth::Secret,
    binding: &DesktopBinding,
    run: &super::panes::BindingRun,
    deadline: Instant,
) -> Result<(Uuid, Evidence, super::panes::PinnedActor, Instant)> {
    let context = shared.panes.agent_context();
    let caller = context.caller(secret).map_err(observation_error)?;
    let request = Request::new(binding.workspace_id, binding.pane_id, binding.run_id)
        .map_err(|_| Error::Internal)?;
    let target = context
        .bind_notice_observation(caller, request)
        .map_err(observation_error)?;
    let admission = context.admit(target).map_err(observation_error)?;
    let observed = shared
        .panes
        .observe_agent(admission)
        .await
        .map_err(observation_error)?
        .agent()
        .ok_or(Error::NotFound)?;
    let kind = match binding.engine {
        DesktopEngine::Claude => Kind::Claude,
        DesktopEngine::Codex => Kind::Codex,
    };
    if observed.kind() != kind {
        return Err(Error::Conflict);
    }
    let (id, actor, verified_at) = run
        .desktop_actor(observed.id(), kind, &context, deadline)
        .await
        .ok_or(Error::Conflict)?;
    Ok((id, observed.evidence(), actor, verified_at))
}

fn observation_error(error: super::agents::Failure) -> Error {
    match error {
        super::agents::Failure::Unauthorized => Error::Unauthorized,
        super::agents::Failure::Busy => Error::Busy,
        super::agents::Failure::NotFound => Error::NotFound,
        super::agents::Failure::Changed | super::agents::Failure::Cancelled => Error::Conflict,
        _ => Error::Internal,
    }
}

fn to_wire(binding: DesktopBinding, agent_id: Option<Uuid>) -> Binding {
    Binding {
        binding_revision: binding.binding_revision,
        engine: match binding.engine {
            DesktopEngine::Claude => Engine::Claude,
            DesktopEngine::Codex => Engine::Codex,
        },
        workspace_id: binding.workspace_id,
        tab_id: binding.tab_id,
        pane_id: binding.pane_id,
        run_id: binding.run_id,
        agent_id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::http::AgentHttpFixture;
    use futures_util::{SinkExt, StreamExt};
    use serde_json::{Value, json};
    use tokio::net::TcpStream;
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream,
        tungstenite::{Message, client::IntoClientRequest},
    };

    mod boundaries;
    mod fixture;

    const RPC_INTERVAL: Duration = Duration::from_millis(150);

    struct Wire {
        socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
        id: u32,
        next_send: tokio::time::Instant,
    }

    impl Wire {
        async fn open(fixture: &AgentHttpFixture) -> Self {
            let mut request = format!("ws://{}/api/v1/ws", fixture.server.address())
                .into_client_request()
                .unwrap();
            let headers = request.headers_mut();
            headers.insert("origin", fixture.server.url().parse().unwrap());
            headers.insert("cookie", fixture.cookie.parse().unwrap());
            headers.insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
            let (socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
            Self {
                socket,
                id: 0,
                next_send: tokio::time::Instant::now(),
            }
        }

        async fn call(&mut self, method: &str, params: Value) -> Value {
            self.id += 1;
            let id = self.id;
            tokio::time::sleep_until(self.next_send).await;
            self.socket
                .send(Message::Text(
                    json!({"id":id,"method":method,"params":params})
                        .to_string()
                        .into(),
                ))
                .await
                .unwrap_or_else(|error| panic!("{method} id={id}: send failed: {error}"));
            // Pace all management requests, including exchanges before receipt polling.
            self.next_send = tokio::time::Instant::now() + RPC_INTERVAL;
            tokio::time::timeout(Duration::from_secs(8), async {
                loop {
                    match self.socket.next().await {
                        Some(Ok(Message::Text(text))) => {
                            let value: Value =
                                serde_json::from_str(&text).unwrap_or_else(|error| {
                                    panic!("{method} id={id}: invalid JSON reply: {error}")
                                });
                            if value["id"] == id {
                                return value;
                            }
                        }
                        Some(Ok(Message::Close(Some(frame)))) => panic!(
                            "{method} id={id}: WS closed with code {}: {}",
                            u16::from(frame.code),
                            frame.reason
                        ),
                        Some(Ok(Message::Close(None))) => {
                            panic!("{method} id={id}: WS closed without a code")
                        }
                        Some(Err(error)) => panic!("{method} id={id}: WS receive failed: {error}"),
                        None => panic!("{method} id={id}: WS ended without a reply"),
                        Some(Ok(_)) => {}
                    }
                }
            })
            .await
            .unwrap_or_else(|_| panic!("{method} id={id}: WS reply timed out"))
        }

        async fn get(&mut self, device: Uuid) -> Current {
            let response = self
                .call("desktop_conversation_get", json!({"device_id":device}))
                .await;
            serde_json::from_value(response["result"].clone()).unwrap()
        }

        async fn change(&mut self, change: &Change) -> Receipt {
            let response = self
                .call("desktop_conversation_change", json!(change))
                .await;
            serde_json::from_value(response["result"].clone()).unwrap()
        }

        async fn complete(&mut self, change: &Change) -> Outcome {
            let action = match &change.action {
                Action::Start { .. } => "start",
                Action::Send { .. } => "send",
                Action::Stop { .. } => "stop",
            };
            let operation = change.operation_id;
            tokio::time::timeout(Duration::from_secs(8), async {
                loop {
                    let response = self
                        .call(
                            "desktop_conversation_receipt",
                            json!({
                                "device_id":change.device_id, "operation_id":change.operation_id
                            }),
                        )
                        .await;
                    let result = response.get("result").unwrap_or_else(|| {
                        panic!(
                            "desktop_conversation_receipt id={} action={action} operation={operation}: {}",
                            self.id, response["error"]
                        )
                    });
                    let receipt = serde_json::from_value(result.clone()).unwrap_or_else(|error| {
                        panic!(
                            "desktop_conversation_receipt id={} action={action} operation={operation}: invalid receipt: {error}",
                            self.id
                        )
                    });
                    match receipt {
                        Receipt::Complete(outcome) => return outcome,
                        Receipt::Pending => {}
                        Receipt::Missing => {
                            panic!("accepted {action} operation {operation} is missing")
                        }
                    }
                }
            })
            .await
            .unwrap_or_else(|_| panic!("{action} operation {operation} did not settle"))
        }

        async fn state(&mut self, device: Uuid, state: State) -> Current {
            let mut last_state = None;
            tokio::time::timeout(Duration::from_secs(8), async {
                loop {
                    let current = self.get(device).await;
                    if current.state == state {
                        return current;
                    }
                    last_state = Some(current);
                    tokio::time::sleep(Duration::from_millis(260)).await;
                }
            })
            .await
            .unwrap_or_else(|_| {
                panic!("desktop {device} did not reach {state:?}; last state: {last_state:?}")
            })
        }
    }

    fn change_for(device: Uuid, current: &Current, action: Action) -> Change {
        Change {
            device_id: device,
            boot_id: current.boot_id,
            operation_id: current.operation_id.expect("operation ticket"),
            binding_revision: current
                .binding
                .as_ref()
                .map(|binding| binding.binding_revision),
            action,
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 3)]
    async fn authenticated_socket_starts_sends_and_stops_the_own_native_actor_once() {
        let fixture = AgentHttpFixture::new().await;
        let bin = fixture.root.join("desktop-bin");
        fixture::install(&bin, "codex");
        fixture
            .server
            .shared
            .operator_requests
            .set_launch_path_for_test(bin.into_os_string());
        let (spawned, release) = fixture
            .server
            .shared
            .panes
            .pause_next_operator_activation(true);
        let device = Uuid::new_v4();
        let mut first = Wire::open(&fixture).await;
        let empty = first.get(device).await;
        assert_eq!(empty.state, State::Uncreated);
        let start = change_for(
            device,
            &empty,
            Action::Start {
                engine: Engine::Codex,
            },
        );
        assert_eq!(first.change(&start).await, Receipt::Pending);
        tokio::time::timeout(Duration::from_secs(8), spawned)
            .await
            .unwrap()
            .unwrap();
        drop(first);
        release.send(()).unwrap();

        let mut wire = Wire::open(&fixture).await;
        assert_eq!(wire.complete(&start).await, Outcome::Started);
        assert_eq!(
            wire.change(&start).await,
            Receipt::Complete(Outcome::Started)
        );
        let ready = wire.state(device, State::Ready).await;
        let binding = ready.binding.as_ref().unwrap();
        assert_eq!(binding.binding_revision, start.operation_id);
        assert_ne!(binding.pane_id, fixture.pane);
        assert_ne!(binding.workspace_id, fixture.workspace);
        assert_eq!(wire.get(Uuid::new_v4()).await.state, State::Uncreated);
        let path = fixture
            .config
            .state_dir
            .join("desktop-work")
            .join(device.to_string());
        let saved = std::fs::read(fixture.config.state_dir.join("session.json")).unwrap();
        let saved = sodashitsu_domain::SessionDocument::parse_storage(&saved).unwrap();
        assert_eq!(saved.desktop_bindings().len(), 1);
        assert_eq!(saved.desktop_bindings()[0].run_id, binding.run_id);
        let public = wire.call("state_read", Value::Null).await;
        assert!(public["result"]["snapshot"].is_object());
        assert!(public["result"].get("desktop_bindings").is_none());

        let text = "日本語\n次";
        let id = binding.agent_id.unwrap();
        let send = change_for(
            device,
            &ready,
            Action::Send {
                run_id: binding.run_id,
                agent_id: id,
                text: text.into(),
            },
        );
        assert_ne!(wire.change(&send).await, Receipt::Missing);
        assert_eq!(wire.complete(&send).await, Outcome::Sent);
        let bytes = format!("\x1b[200~{text}\x1b[201~\r");
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if std::fs::read(path.join("input")).unwrap() == bytes.as_bytes() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(wire.change(&send).await, Receipt::Complete(Outcome::Sent));
        assert_eq!(std::fs::read(path.join("input")).unwrap(), bytes.as_bytes());

        std::fs::write(path.join("screen"), "approval").unwrap();
        let blocked = wire.state(device, State::Unavailable).await;
        let blocked_send = change_for(device, &blocked, send.action.clone());
        assert_ne!(wire.change(&blocked_send).await, Receipt::Missing);
        assert_eq!(wire.complete(&blocked_send).await, Outcome::NotSent);
        assert_eq!(std::fs::read(path.join("input")).unwrap(), bytes.as_bytes());

        let blocked = wire.state(device, State::Unavailable).await;
        let stop = change_for(
            device,
            &blocked,
            Action::Stop {
                run_id: binding.run_id,
                agent_id: id,
            },
        );
        assert_ne!(wire.change(&stop).await, Receipt::Missing);
        assert_eq!(wire.complete(&stop).await, Outcome::Stopped);
        let stopped = wire.state(device, State::Stopped).await;
        std::fs::remove_file(path.join("screen")).unwrap();
        let restart = change_for(
            device,
            &stopped,
            Action::Start {
                engine: Engine::Codex,
            },
        );
        assert_ne!(wire.change(&restart).await, Receipt::Missing);
        assert_eq!(wire.complete(&restart).await, Outcome::Started);
        let new = wire.state(device, State::Ready).await.binding.unwrap();
        assert_ne!(new.run_id, binding.run_id);
        assert_ne!(new.pane_id, binding.pane_id);
        drop(wire);
        fixture.finish().await;
    }

    #[test]
    fn duplicate_operations_are_never_reexecuted_after_expiry() {
        let now = Instant::now();
        let mut registry = Registry::new();
        let device = Uuid::new_v4();
        let ticket = registry.ticket(device, now).unwrap();
        let mut request = Change {
            device_id: device,
            boot_id: registry.boot_id(),
            operation_id: ticket,
            binding_revision: None,
            action: Action::Start {
                engine: Engine::Claude,
            },
        };
        assert_eq!(registry.admit(&request, now), Admission::Accepted);
        assert_eq!(
            registry.admit(&request, now),
            Admission::Known(Receipt::Pending)
        );
        request.action = Action::Start {
            engine: Engine::Codex,
        };
        assert_eq!(registry.admit(&request, now), Admission::Conflict);
        registry.finish(device, ticket, Outcome::Started, now);
        assert_eq!(
            registry.receipt(device, ticket, now),
            Receipt::Complete(Outcome::Started)
        );
        assert_eq!(
            registry.admit(&request, now + RECEIPT_LIFETIME),
            Admission::Invalid
        );
    }
}
