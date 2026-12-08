//! Local schedule operations, bound to one authenticated management connection.
use super::{Endpoint, Error, OPEN_DEADLINE, Socket, decode, read_text, response};
use futures_util::{FutureExt, SinkExt};
use http_body_util::Full;
use hyper::{Method, Request, StatusCode, body::Bytes, header};
use serde::Deserialize;
use serde_json::json;
use sodashitsu_schedules::{Document, Draft, Id, MAX_DOCUMENT_BYTES, UtcMillis};
use std::time::Duration;
use tokio::time::{Instant, timeout};
use tokio_tungstenite::tungstenite::Message;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScheduleError {
    Unavailable,
    Rejected,
    OutcomeUnknown,
    Protocol,
}

pub(crate) enum Change {
    Create(Draft),
    Update(Id, Draft),
    Delete(Id),
    Run(Id),
}
pub(crate) struct Target {
    pub id: Id,
    pub label: String,
    pub engine: Option<String>,
}
pub(crate) struct Targets {
    pub workspaces: Vec<Target>,
    pub agents: Vec<Target>,
}

fn graph_targets(raw: &str) -> Result<Targets, Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Graph {
        workspaces: Vec<Workspace>,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Workspace {
        workspace_id: String,
        label: String,
        group_id: Option<String>,
        tabs: Vec<Tab>,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Tab {
        tab_id: String,
        label: String,
        panes: Vec<Pane>,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Pane {
        pane_id: String,
        label: Option<String>,
        kind: String,
        run_id: Option<String>,
        agent: Option<String>,
        subagents: Option<Subagents>,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Subagents {
        count: u16,
        count_incomplete: bool,
    }
    let graph: Graph = serde_json::from_str(raw).map_err(|_| Error::Protocol)?;
    if graph.workspaces.len() > 64 {
        return Err(Error::Protocol);
    }
    let mut ids = std::collections::HashSet::new();
    let mut groups = Vec::new();
    let mut count = 0;
    let mut workspaces = Vec::new();
    let mut agents = Vec::new();
    let mut id = |raw: &str| -> Result<Id, Error> {
        let id = Id::parse(raw).map_err(|_| Error::Protocol)?;
        if !ids.insert(id) {
            return Err(Error::Protocol);
        }
        Ok(id)
    };
    for workspace in graph.workspaces {
        if workspace.label.len() > 16384 || workspace.tabs.is_empty() || workspace.tabs.len() > 64 {
            return Err(Error::Protocol);
        }
        let workspace_id = id(&workspace.workspace_id)?;
        if let Some(group) = workspace.group_id {
            groups.push(Id::parse(&group).map_err(|_| Error::Protocol)?);
        }
        workspaces.push(Target {
            id: workspace_id,
            label: workspace.label,
            engine: None,
        });
        for tab in workspace.tabs {
            id(&tab.tab_id)?;
            if tab.label.len() > 16384 || tab.panes.is_empty() || tab.panes.len() > 64 {
                return Err(Error::Protocol);
            }
            for pane in tab.panes {
                count += 1;
                if count > 64 || pane.label.as_ref().is_some_and(|v| v.len() > 16384) {
                    return Err(Error::Protocol);
                }
                let pane_id = id(&pane.pane_id)?;
                if !matches!(pane.kind.as_str(), "terminal" | "app") {
                    return Err(Error::Protocol);
                }
                if let Some(run) = &pane.run_id {
                    Id::parse(run).map_err(|_| Error::Protocol)?;
                }
                if pane.run_id.is_none() && (pane.agent.is_some() || pane.subagents.is_some())
                    || pane.kind == "app" && pane.run_id.is_some()
                {
                    return Err(Error::Protocol);
                }
                if let Some(sub) = pane.subagents {
                    if pane.agent.as_deref() != Some("claude") || sub.count > 256 {
                        return Err(Error::Protocol);
                    }
                    let _ = sub.count_incomplete;
                }
                if let Some(engine) = pane.agent {
                    if !matches!(
                        engine.as_str(),
                        "claude" | "codex" | "copilot" | "agy" | "muse"
                    ) {
                        return Err(Error::Protocol);
                    }
                    if matches!(engine.as_str(), "claude" | "codex") {
                        agents.push(Target {
                            id: pane_id,
                            label: pane.label.unwrap_or_else(|| pane_id.to_string()),
                            engine: Some(engine),
                        });
                    }
                }
            }
        }
    }
    if groups.iter().any(|group| ids.contains(group)) {
        return Err(Error::Protocol);
    }
    Ok(Targets { workspaces, agents })
}

pub(crate) struct Session {
    endpoint: Endpoint,
    session: String,
    socket: Socket,
    revisions: Revisions,
    next_ping: Instant,
    ping_outstanding: bool,
}

#[derive(Default)]
struct Revisions {
    required: u64,
    adopted: Option<u64>,
}

impl Revisions {
    fn require(&mut self, revision: u64) {
        self.required = self.required.max(revision);
    }

    fn accept(&mut self, revision: u64) -> bool {
        if revision < self.required || self.adopted.is_some_and(|old| revision < old) {
            return false;
        }
        self.adopted = Some(revision);
        true
    }
}

impl Endpoint {
    pub(crate) async fn connect_schedules(self, session: &str) -> Result<Session, Error> {
        let mut socket = timeout(OPEN_DEADLINE, self.open_socket(session))
            .await
            .map_err(|_| Error::Transport)??;
        let welcome = timeout(OPEN_DEADLINE, read_text(&mut socket))
            .await
            .map_err(|_| Error::Transport)??;
        let value: serde_json::Value = decode(welcome.as_bytes())?;
        if value.as_object().is_none_or(|v| v.len() != 2)
            || value["event"] != "welcome"
            || value["connection_id"]
                .as_str()
                .and_then(super::parse_id)
                .is_none()
        {
            return Err(Error::Protocol);
        }
        socket
            .send(Message::Text(
                json!({"id":1,"method":"schedules_subscribe"})
                    .to_string()
                    .into(),
            ))
            .await
            .map_err(|_| Error::Transport)?;
        let reply = timeout(OPEN_DEADLINE, read_text(&mut socket))
            .await
            .map_err(|_| Error::Transport)??;
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Subscribed {
            revision: u64,
        }
        let subscribed: Subscribed = decode(response(&reply, 1)?.get().as_bytes())?;
        Ok(Session {
            endpoint: self,
            session: session.to_owned(),
            socket,
            revisions: Revisions {
                required: subscribed.revision,
                adopted: None,
            },
            next_ping: Instant::now() + super::KEEPALIVE_INTERVAL,
            ping_outstanding: false,
        })
    }
}

impl Session {
    fn event(&mut self, raw: &str) -> Result<Option<u64>, Error> {
        let value: serde_json::Value = decode(raw.as_bytes())?;
        if value.get("event").and_then(|v| v.as_str()) == Some("schedules_changed") {
            let fields = value.as_object().ok_or(Error::Protocol)?;
            if fields.len() != 2 {
                return Err(Error::Protocol);
            }
            let revision = value["revision"].as_u64().ok_or(Error::Protocol)?;
            self.revisions.require(revision);
            return Ok(Some(revision));
        }
        if value.get("id").and_then(|v| v.as_u64()) == Some(2) && self.ping_outstanding {
            if value["result"] != json!({"pong":true}) {
                return Err(Error::Protocol);
            }
            self.ping_outstanding = false;
            return Ok(None);
        }
        Err(Error::Protocol)
    }
    pub(crate) async fn next_revision(&mut self) -> Result<u64, Error> {
        loop {
            tokio::select! {
                text=read_text(&mut self.socket)=>{if let Some(revision)=self.event(&text?)? {return Ok(revision);}},
                _=tokio::time::sleep_until(self.next_ping)=>{
                    if self.ping_outstanding{return Err(Error::Transport);}
                    // A select caller may cancel the send while it is flushing.
                    // Mark it first so a later pong is still recognized.
                    self.ping_outstanding=true;self.next_ping=Instant::now()+super::KEEPALIVE_INTERVAL;
                    self.socket.send(Message::Text(json!({"id":2,"method":"ping"}).to_string().into())).await.map_err(|_|Error::Transport)?;
                }
            }
        }
    }
    async fn exchange(
        &mut self,
        request: Request<Full<Bytes>>,
        maximum: usize,
        mutating: bool,
        expected: StatusCode,
    ) -> Result<Vec<u8>, ScheduleError> {
        while let Some(event) = self.next_revision().now_or_never() {
            event.map_err(|_| ScheduleError::Unavailable)?;
        }
        // Poll the physical WS while HTTP is in flight. A retired generation can
        // never publish a REST result into a new screen.
        let endpoint = self.endpoint;
        let work = async move {
            let response = endpoint.send(request).await.map_err(|_| ())?;
            let status = response.status();
            let json = response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.split(';').next())
                == Some("application/json");
            if !json {
                return Err(());
            }
            let mut body = response.into_body();
            let mut bytes = Vec::new();
            use http_body_util::BodyExt;
            while let Some(frame) = body.frame().await {
                let frame = frame.map_err(|_| ())?;
                let data = frame.into_data().map_err(|_| ())?;
                if bytes.len().saturating_add(data.len()) > maximum {
                    return Err(());
                }
                bytes.extend_from_slice(&data);
            }
            Ok::<_, ()>((status, bytes))
        };
        tokio::pin!(work);
        let result = timeout(Duration::from_secs(12), async {
            loop {
                tokio::select! {
                    value=&mut work=>return value.map_err(|_|()),
                    event=self.next_revision()=>{if event.is_err(){return Err(());}},
                }
            }
        })
        .await;
        let (status, bytes) = result
            .map_err(|_| {
                if mutating {
                    ScheduleError::OutcomeUnknown
                } else {
                    ScheduleError::Unavailable
                }
            })?
            .map_err(|_| {
                if mutating {
                    ScheduleError::OutcomeUnknown
                } else {
                    ScheduleError::Unavailable
                }
            })?;
        while let Some(event) = self.next_revision().now_or_never() {
            event.map_err(|_| {
                if mutating {
                    ScheduleError::OutcomeUnknown
                } else {
                    ScheduleError::Unavailable
                }
            })?;
        }
        if status != expected {
            return Err(if explicit_rejection(status, &bytes) {
                ScheduleError::Rejected
            } else if mutating {
                ScheduleError::OutcomeUnknown
            } else {
                ScheduleError::Protocol
            });
        }
        Ok(bytes)
    }
    pub(crate) async fn graph(&mut self) -> Result<Targets, Error> {
        self.socket
            .send(Message::Text(
                json!({"id":3,"method":"graph_read"}).to_string().into(),
            ))
            .await
            .map_err(|_| Error::Transport)?;
        let raw = timeout(OPEN_DEADLINE, async {
            loop {
                let raw = read_text(&mut self.socket).await?;
                if super::kind(&raw)? == "schedules_changed" {
                    self.event(&raw)?;
                    continue;
                }
                if self.ping_outstanding && super::kind(&raw)?.is_empty() {
                    let value: serde_json::Value = decode(raw.as_bytes())?;
                    if value.get("id").and_then(|id| id.as_u64()) == Some(2) {
                        self.event(&raw)?;
                        continue;
                    }
                }
                return Ok::<_, Error>(response(&raw, 3)?.get().to_owned());
            }
        })
        .await
        .map_err(|_| Error::Transport)??;
        graph_targets(&raw)
    }
    pub(crate) async fn refresh(&mut self) -> Result<Document, ScheduleError> {
        loop {
            let request = self
                .endpoint
                .request("/api/v1/schedules", &self.session)
                .body(Full::new(Bytes::new()))
                .map_err(|_| ScheduleError::Protocol)?;
            let bytes = self
                .exchange(request, MAX_DOCUMENT_BYTES, false, StatusCode::OK)
                .await?;
            let document = Document::parse(&bytes).map_err(|_| ScheduleError::Protocol)?;
            if self.revisions.accept(document.revision()) {
                return Ok(document);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    pub(crate) async fn change(&mut self, change: Change) -> Result<Id, ScheduleError> {
        let (method, path, body, expected, check) = match change {
            Change::Create(d) => (
                Method::POST,
                "/api/v1/schedules".to_owned(),
                Some(d),
                StatusCode::CREATED,
                None,
            ),
            Change::Update(id, d) => (
                Method::PUT,
                format!("/api/v1/schedules/{id}"),
                Some(d),
                StatusCode::OK,
                Some((id, false)),
            ),
            Change::Delete(id) => (
                Method::DELETE,
                format!("/api/v1/schedules/{id}"),
                None,
                StatusCode::OK,
                Some((id, false)),
            ),
            Change::Run(id) => (
                Method::POST,
                format!("/api/v1/schedules/{id}/run"),
                None,
                StatusCode::ACCEPTED,
                Some((id, true)),
            ),
        };
        let bytes = body
            .map(|v| serde_json::to_vec(&v))
            .transpose()
            .map_err(|_| ScheduleError::Protocol)?
            .unwrap_or_default();
        let mut builder = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, self.endpoint.address().to_string())
            .header(
                header::COOKIE,
                format!("soda_rust_session={}", self.session),
            );
        if !bytes.is_empty() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        let request = builder
            .body(Full::new(Bytes::from(bytes)))
            .map_err(|_| ScheduleError::Protocol)?;
        let bytes = self.exchange(request, 8192, true, expected).await?;
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            id: String,
            revision: u64,
        }
        let raw: Raw = serde_json::from_slice(&bytes).map_err(|_| ScheduleError::OutcomeUnknown)?;
        let id = Id::parse(&raw.id).map_err(|_| ScheduleError::OutcomeUnknown)?;
        if raw.revision == 0 || check.is_some_and(|(expected, run)| (id == expected) == run) {
            return Err(ScheduleError::OutcomeUnknown);
        }
        self.revisions.require(raw.revision);
        Ok(id)
    }
    pub(crate) async fn close(mut self) {
        let _ = self
            .socket
            .send(Message::Text(
                json!({"id":3,"method":"schedules_unsubscribe"})
                    .to_string()
                    .into(),
            ))
            .await;
        let _ = self.socket.close(None).await;
    }
}

fn explicit_rejection(status: StatusCode, bytes: &[u8]) -> bool {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Envelope {
        error: Code,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Code {
        code: String,
    }
    let expected = match status.as_u16() {
        400 | 409 => "invalid_request",
        401 => "authentication_required",
        403 => "origin_or_host_rejected",
        404 => "not_found",
        413 => "input_limit",
        429 => "rate_limit",
        _ => return false,
    };
    serde_json::from_slice::<Envelope>(bytes).is_ok_and(|value| value.error.code == expected)
}

pub(crate) fn format_time(value: UtcMillis) -> Result<String, ScheduleError> {
    let value = i64::try_from(value.value()).map_err(|_| ScheduleError::Protocol)?;
    Ok(jiff::Timestamp::from_millisecond(value)
        .map_err(|_| ScheduleError::Protocol)?
        .to_string())
}
pub(crate) fn parse_time(
    value: &str,
    original: Option<UtcMillis>,
) -> Result<UtcMillis, ScheduleError> {
    parse_time_in(value, original, jiff::tz::TimeZone::system())
}

fn parse_time_in(
    value: &str,
    original: Option<UtcMillis>,
    zone: jiff::tz::TimeZone,
) -> Result<UtcMillis, ScheduleError> {
    if let Some(original) = original
        && format_time(original)? == value
    {
        return Ok(original);
    }
    let timestamp = if let Ok(timestamp) = value.parse::<jiff::Timestamp>() {
        timestamp
    } else {
        let civil = value
            .parse::<jiff::civil::DateTime>()
            .map_err(|_| ScheduleError::Protocol)?;
        civil
            .to_zoned(zone)
            .map_err(|_| ScheduleError::Protocol)?
            .timestamp()
    };
    let millis = u64::try_from(timestamp.as_millisecond()).map_err(|_| ScheduleError::Protocol)?;
    UtcMillis::new(millis).map_err(|_| ScheduleError::Protocol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agy_graph_row_does_not_hide_supported_schedule_targets() {
        let raw = json!({"workspaces":[{"workspace_id":"11111111-1111-4111-8111-111111111111","label":"w","group_id":null,"tabs":[{"tab_id":"22222222-2222-4222-8222-222222222222","label":"t","panes":[{"pane_id":"33333333-3333-4333-8333-333333333333","label":null,"kind":"terminal","run_id":"44444444-4444-4444-8444-444444444444","agent":"agy","subagents":null},{"pane_id":"55555555-5555-4555-8555-555555555555","label":null,"kind":"terminal","run_id":"66666666-6666-4666-8666-666666666666","agent":"claude","subagents":null}]}]}]});
        let targets = graph_targets(&raw.to_string()).unwrap();
        assert_eq!(targets.workspaces.len(), 1);
        assert_eq!(targets.agents.len(), 1);
        assert_eq!(targets.agents[0].engine.as_deref(), Some("claude"));
        let mut invalid = raw;
        invalid["workspaces"][0]["tabs"][0]["panes"][0]["subagents"] =
            json!({"count":0,"count_incomplete":false});
        assert!(graph_targets(&invalid.to_string()).is_err());
    }

    #[test]
    fn timestamps_preserve_original_and_resolve_offsets_and_dst() {
        let tokyo = jiff::tz::TimeZone::get("Asia/Tokyo").unwrap();
        let ny = jiff::tz::TimeZone::get("America/New_York").unwrap();
        let saved = UtcMillis::new(1_795_842_927_123).unwrap();
        assert_eq!(
            parse_time_in(&format_time(saved).unwrap(), Some(saved), tokyo.clone()),
            Ok(saved)
        );
        assert_eq!(
            parse_time_in("2026-11-28T14:15:00", None, tokyo.clone())
                .unwrap()
                .value(),
            1_795_842_900_000
        );
        assert_eq!(
            parse_time_in("2026-11-28T14:15", None, tokyo.clone())
                .unwrap()
                .value(),
            1_795_842_900_000
        );
        assert_eq!(
            parse_time_in("2026-11-28T14:15:00+09:00", None, ny.clone())
                .unwrap()
                .value(),
            1_795_842_900_000
        );
        assert_eq!(
            parse_time_in("2026-11-01T01:30:00", None, ny.clone())
                .unwrap()
                .value(),
            1_793_511_000_000
        );
        assert_eq!(
            parse_time_in("2026-03-08T02:30:00", None, ny.clone())
                .unwrap()
                .value(),
            1_772_955_000_000
        );
        assert!(parse_time_in("2026-02-30T12:00:00", None, ny.clone()).is_err());
        assert!(parse_time_in("1969-12-31T23:59:59Z", None, ny).is_err());
    }

    #[test]
    fn revisions_reject_stale_snapshots_but_new_connections_start_fresh() {
        let mut state = Revisions::default();
        state.require(7);
        assert!(!state.accept(6));
        assert!(state.accept(7));
        assert!(state.accept(9));
        assert!(!state.accept(8));
        state.require(12);
        assert!(!state.accept(11));
        assert!(state.accept(12));
        let mut reconnected = Revisions::default();
        reconnected.require(2);
        assert!(reconnected.accept(2));
    }

    #[test]
    fn only_a_valid_current_error_is_an_explicit_rejection() {
        assert!(explicit_rejection(
            StatusCode::CONFLICT,
            br#"{"error":{"code":"invalid_request"}}"#
        ));
        assert!(!explicit_rejection(StatusCode::CONFLICT, b"invalid"));
        assert!(!explicit_rejection(
            StatusCode::CONFLICT,
            br#"{"error":{"code":"unavailable"}}"#
        ));
        assert!(!explicit_rejection(
            StatusCode::SERVICE_UNAVAILABLE,
            br#"{"error":{"code":"unavailable"}}"#
        ));
    }
}
