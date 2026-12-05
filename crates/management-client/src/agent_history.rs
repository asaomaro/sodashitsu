//! Strict current local session catalogue and one-shot resume RPCs.
use crate::{CallError, Method, Socket, agent_fork::Location};
use serde::Deserialize;
use serde_json::{Value, json};
use sodashitsu_protocol::{
    agent_history::ResumeSessionId, agent_report::ReportedEngine, pane_invocation::parse_id,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    time::Instant,
};
use uuid::Uuid;

fn valid_session(kind: &str, id: &str) -> bool {
    ResumeSessionId::parse(id).is_some()
        && ReportedEngine::parse(kind).is_some_and(|engine| engine.parse_session(id).is_some())
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub kind: String,
    pub session_id: String,
    pub title: String,
    pub cwd: Option<String>,
    pub updated_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalogue {
    pub sessions: Vec<Session>,
    pub partial: bool,
}

impl Catalogue {
    pub fn decode(value: Value) -> Option<Self> {
        // Require cwd even when it is null.
        let rows = value.get("sessions")?.as_array()?;
        if rows.len() > 200 || rows.iter().any(|row| row.get("cwd").is_none()) {
            return None;
        }
        let catalogue: Self = serde_json::from_value(value).ok()?;
        if catalogue
            .sessions
            .iter()
            .any(|row| !valid_session(&row.kind, &row.session_id))
        {
            return None;
        }
        Some(catalogue)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Child {
    pub workspace_id: Uuid,
    pub tab_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
}
impl Child {
    pub fn decode(value: Value, source: Location) -> Option<Self> {
        let obj = value.as_object()?;
        if obj.len() != 4 {
            return None;
        }
        let id = |key| parse_id(obj.get(key)?.as_str()?);
        let child = Self {
            workspace_id: id("workspace_id")?,
            tab_id: id("tab_id")?,
            pane_id: id("pane_id")?,
            run_id: id("run_id")?,
        };
        if child.workspace_id != source.workspace_id
            || [source.pane_id, source.run_id].contains(&child.pane_id)
            || [source.pane_id, source.run_id].contains(&child.run_id)
            || [
                child.workspace_id,
                child.tab_id,
                child.pane_id,
                child.run_id,
            ]
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
                != 4
        {
            return None;
        }
        Some(child)
    }
}

pub async fn state<Io: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut Socket<Io>,
    deadline: Instant,
    observe: &mut (impl FnMut(sodashitsu_domain::SessionDocument) + Send),
) -> Result<sodashitsu_domain::SessionDocument, CallError> {
    let value = socket
        .call_with_start_observe(Method::StateRead, Value::Null, deadline, deadline, observe)
        .await?
        .ok_or(CallError::Unsent)?;
    let bytes = serde_json::to_vec(&value).map_err(|_| CallError::InvalidReply)?;
    sodashitsu_domain::SessionDocument::parse(&bytes).map_err(|_| CallError::InvalidReply)
}

pub async fn list<Io: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut Socket<Io>,
    kind: Option<&str>,
    query: &str,
    deadline: Instant,
) -> Result<Catalogue, CallError> {
    list_observe(socket, kind, query, deadline, &mut |_| {}).await
}

pub async fn list_observe<Io: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut Socket<Io>,
    kind: Option<&str>,
    query: &str,
    deadline: Instant,
    observe: &mut (impl FnMut(sodashitsu_domain::SessionDocument) + Send),
) -> Result<Catalogue, CallError> {
    if query.encode_utf16().count() > 200
        || kind.is_some_and(|v| ReportedEngine::parse(v).is_none())
    {
        return Err(CallError::Unsent);
    }
    let mut params = json!({"query": query, "limit": 100});
    if let Some(kind) = kind {
        params["kind"] = json!(kind);
    }
    let value = socket
        .call_with_start_observe(Method::AgentSessions, params, deadline, deadline, observe)
        .await?
        .ok_or(CallError::Unsent)?;
    Catalogue::decode(value).ok_or(CallError::InvalidReply)
}

pub async fn resume<Io: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut Socket<Io>,
    source: Location,
    session: &Session,
    send_by: Instant,
    reply_by: Instant,
) -> Result<Child, CallError> {
    resume_observe(
        socket,
        source,
        session,
        send_by,
        reply_by,
        &mut |_| {},
        || true,
    )
    .await
}

pub async fn resume_observe<Io: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut Socket<Io>,
    source: Location,
    session: &Session,
    send_by: Instant,
    reply_by: Instant,
    observe: &mut (impl FnMut(sodashitsu_domain::SessionDocument) + Send),
    mut before_send: impl FnMut() -> bool + Send,
) -> Result<Child, CallError> {
    if Location::new(source.workspace_id, source.pane_id, source.run_id).is_none()
        || !valid_session(&session.kind, &session.session_id)
    {
        return Err(CallError::Unsent);
    }
    let params = json!({"workspace_id":source.workspace_id,"pane_id":source.pane_id,"run_id":source.run_id,"kind":session.kind,"session_id":session.session_id});
    let result = socket
        .call_with_start_guarded(
            Method::AgentResume,
            params,
            send_by,
            reply_by,
            observe,
            &mut before_send,
        )
        .await?
        .ok_or(CallError::Unsent)?;
    Child::decode(result, source).ok_or(CallError::InvalidReply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn source() -> Location {
        Location::new(Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3)).unwrap()
    }

    #[test]
    fn strict_catalogue_and_child_identity() {
        let row = json!({"kind":"codex","session_id":"thread_1","title":"title","cwd":null,"updated_at":-1});
        assert!(Catalogue::decode(json!({"sessions":[row],"partial":true})).is_some());
        let mixed = json!({"sessions":[
            {"kind":"claude","session_id":"s1","title":"c","cwd":null,"updated_at":1},
            {"kind":"copilot","session_id":"12345678-1234-4234-8234-123456789abc","title":"p","cwd":null,"updated_at":2}
        ],"partial":false});
        assert!(Catalogue::decode(mixed).is_some());
        assert!(valid_session(
            "copilot",
            "ABCDEFAB-CDEF-4ABC-8DEF-ABCDEFABCDEF"
        ));
        assert!(!valid_session(
            "copilot",
            "abcdefabcdef4abc8defabcdefabcdef"
        ));
        assert!(!valid_session(
            "copilot",
            "-12345678-1234-4234-8234-123456789abc"
        ));
        assert!(!valid_session(
            "unknown",
            "12345678-1234-4234-8234-123456789abc"
        ));
        for row in [
            json!({"kind":"codex","session_id":"-bad","title":"t","cwd":null,"updated_at":1}),
            json!({"kind":"claude","session_id":"ok","title":"t","updated_at":1}),
            json!({"kind":"other","session_id":"ok","title":"t","cwd":null,"updated_at":1}),
            json!({"kind":"copilot","session_id":"00000000-0000-0000-0000-000000000000","title":"t","cwd":null,"updated_at":1}),
            json!({"kind":"copilot","session_id":"12345678","title":"t","cwd":null,"updated_at":1}),
            json!({"kind":"copilot","session_id":"-12345678-1234-4234-8234-123456789abc","title":"t","cwd":null,"updated_at":1}),
        ] {
            assert!(Catalogue::decode(json!({"sessions":[row],"partial":false})).is_none());
        }
        let src = source();
        let good = json!({"workspace_id":src.workspace_id,"tab_id":Uuid::from_u128(4),"pane_id":Uuid::from_u128(5),"run_id":Uuid::from_u128(6)});
        assert!(Child::decode(good.clone(), src).is_some());
        let mut bad = good;
        bad["pane_id"] = json!(src.run_id);
        assert!(Child::decode(bad, src).is_none());
    }
}
