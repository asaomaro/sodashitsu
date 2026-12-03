//! Read the current conversation over one authenticated local management connection.
pub mod actions;
pub mod status;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sodashitsu_management_client::loopback::{self, Loopback, WebSocket};
use sodashitsu_protocol::{
    agent_conversation::{Cursor, FRAME_BYTES, MESSAGE_COUNT},
    agent_report::{Engine, ReportedEngine},
    json::{self as wire, Limits},
    pane_invocation::parse_id,
};
use std::{collections::VecDeque, sync::Arc, time::Duration};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Instant, MissedTickBehavior, interval_at, sleep, timeout},
};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

const REPLY_TIME: Duration = Duration::from_secs(8);
const WRITE_TIME: Duration = Duration::from_secs(3);
const HEARTBEAT: Duration = Duration::from_secs(20);
const MAX_PAGES: usize = 8;
const DISPLAY_BYTES: usize = 1024 * 1024;
const SOURCE_CHANGED: &str = "agent_conversation_source_changed";
const LIMITS: Limits = Limits {
    input_bytes: FRAME_BYTES,
    output_bytes: FRAME_BYTES,
    max_depth: 8,
    max_nodes: 1024,
};

#[derive(Clone, Copy, Serialize)]
pub struct Target {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Line {
    id: String,
    pub role: Role,
    pub text: String,
    pub at: Option<String>,
}

impl Line {
    fn bytes(&self) -> usize {
        self.id.len() + self.text.len() + self.at.as_ref().map_or(0, String::len)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum View {
    Connecting,
    Loading,
    Waiting,
    Conversation {
        lines: Arc<VecDeque<Line>>,
        more: bool,
        partial: bool,
    },
    Disconnected,
    Unavailable,
    AuthorizationRequired,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Source {
    kind: String,
    session_id: String,
}

impl Source {
    fn valid(&self) -> bool {
        Engine::parse(&self.kind)
            .map(ReportedEngine::from)
            .and_then(|engine| engine.parse_session(&self.session_id))
            .is_some()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Subscription {
    subscription_id: Uuid,
    source: Option<Source>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    kind: String,
    session_id: String,
    messages: Vec<Line>,
    end: Cursor,
    next: Option<Cursor>,
    partial: bool,
}

#[derive(Default)]
struct Transcript {
    lines: VecDeque<Line>,
    bytes: usize,
    cursor: Option<Cursor>,
    partial: bool,
}

impl Transcript {
    fn append(&mut self, mut page: Page) -> Result<bool, Fault> {
        let more = page.next.is_some();
        if page.messages.len() > MESSAGE_COUNT
            || Cursor::new(page.end.offset(), page.end.revision().to_owned()).is_none()
            || page.next.as_ref().is_some_and(|next| next != &page.end)
            || self.cursor.as_ref().is_some_and(|previous| {
                previous.offset() > page.end.offset()
                    || previous.offset() == page.end.offset()
                        && (more || previous.revision() != page.end.revision())
            })
            || more && page.end.offset() == 0
        {
            return Err(Fault::Protocol);
        }
        for line in page.messages.drain(..) {
            if line.id.is_empty() {
                return Err(Fault::Protocol);
            }
            if let Some(index) = self.lines.iter().position(|shown| shown.id == line.id) {
                self.bytes -= self.lines[index].bytes();
                self.bytes += line.bytes();
                self.lines[index] = line;
            } else {
                self.bytes += line.bytes();
                self.lines.push_back(line);
            }
        }
        while self.lines.len() > MESSAGE_COUNT || self.bytes > DISPLAY_BYTES {
            let removed = self
                .lines
                .pop_front()
                .expect("a nonempty transcript exceeds the bounds");
            self.bytes -= removed.bytes();
            self.partial = true;
        }
        self.partial |= page.partial;
        self.cursor = Some(page.end);
        Ok(more)
    }

    fn view(&self, more: bool) -> View {
        View::Conversation {
            lines: Arc::new(self.lines.clone()),
            more,
            partial: self.partial,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Fault {
    Unauthorized,
    Protocol,
    Transport,
    Rejected,
    SourceChanged,
}

impl From<loopback::Error> for Fault {
    fn from(error: loopback::Error) -> Self {
        match error {
            loopback::Error::Unauthorized => Self::Unauthorized,
            loopback::Error::Address | loopback::Error::Protocol => Self::Protocol,
            loopback::Error::Transport => Self::Transport,
        }
    }
}

pub async fn follow(
    endpoint: Loopback,
    session: &str,
    target: Target,
    updates: watch::Sender<View>,
    mut refresh: mpsc::Receiver<()>,
    stop: oneshot::Receiver<()>,
) {
    tokio::select! {
        biased;
        _ = stop => {}
        _ = updates.closed() => {}
        () = connections(endpoint, session, target, &updates, &mut refresh) => {}
    }
}

async fn connections(
    endpoint: Loopback,
    session: &str,
    target: Target,
    updates: &watch::Sender<View>,
    refresh: &mut mpsc::Receiver<()>,
) {
    let mut delay = Duration::from_secs(1);
    loop {
        updates.send_replace(View::Connecting);
        let result = match endpoint.open(session).await {
            Ok(socket) => {
                let mut connection = Connection { socket, issued: 0 };
                let result = connection.show(target, updates, refresh).await;
                if connection.issued > 0 {
                    delay = Duration::from_secs(1);
                }
                result
            }
            Err(error) => Err(error.into()),
        };
        match result {
            Ok(()) => return,
            Err(Fault::Unauthorized) => {
                updates.send_replace(View::AuthorizationRequired);
                return;
            }
            Err(_) => {
                updates.send_replace(View::Disconnected);
                sleep(delay).await;
                delay = (delay * 2).min(Duration::from_secs(30));
            }
        }
    }
}

enum Frame {
    Json(Value),
    Pong,
}

enum Action {
    Refresh,
    SourceChanged,
    Close,
}

struct Connection {
    socket: WebSocket,
    issued: u32,
}

impl Connection {
    async fn show(
        &mut self,
        target: Target,
        updates: &watch::Sender<View>,
        refresh: &mut mpsc::Receiver<()>,
    ) -> Result<(), Fault> {
        let welcome = timeout(REPLY_TIME, self.frame())
            .await
            .map_err(|_| Fault::Transport)??;
        if !matches!(welcome, Frame::Json(value) if value["event"] == "welcome"
            && value["connection_id"].as_str().and_then(parse_id).is_some())
        {
            return Err(Fault::Protocol);
        }
        loop {
            let watch = sodashitsu_domain::new_id().map_err(|_| Fault::Transport)?;
            match self.show_source(target, watch, updates, refresh).await {
                Ok(true) | Err(Fault::SourceChanged) => {}
                Ok(false) => return Ok(()),
                Err(error) => return Err(error),
            }
        }
    }

    async fn show_source(
        &mut self,
        target: Target,
        watch: Uuid,
        updates: &watch::Sender<View>,
        refresh: &mut mpsc::Receiver<()>,
    ) -> Result<bool, Fault> {
        updates.send_replace(View::Loading);
        let mut params = json!(target);
        params["subscription_id"] = json!(watch);
        let result = self
            .call("agent_conversation_source_watch", params, watch, updates)
            .await;
        let source = match result {
            Ok(value) => {
                let reply: Subscription =
                    serde_json::from_value(value).map_err(|_| Fault::Protocol)?;
                if reply.subscription_id != watch
                    || reply.source.as_ref().is_some_and(|source| !source.valid())
                {
                    return Err(Fault::Protocol);
                }
                reply.source
            }
            Err(Fault::Rejected) => {
                updates.send_replace(View::Unavailable);
                return Ok(!matches!(self.idle(watch, refresh).await?, Action::Close));
            }
            Err(error) => return Err(error),
        };
        let Some(source) = source else {
            updates.send_replace(View::Waiting);
            return Ok(!matches!(self.idle(watch, refresh).await?, Action::Close));
        };
        let mut transcript = Transcript::default();
        loop {
            match self
                .pages(target, watch, &source, &mut transcript, updates)
                .await
            {
                Ok(more) => {
                    updates.send_replace(transcript.view(more));
                }
                Err(Fault::Rejected) => {
                    updates.send_replace(View::Unavailable);
                    return Ok(!matches!(self.idle(watch, refresh).await?, Action::Close));
                }
                Err(error) => return Err(error),
            }
            match self.idle(watch, refresh).await? {
                Action::SourceChanged => return Ok(true),
                Action::Close => return Ok(false),
                Action::Refresh => {}
            }
        }
    }

    async fn pages(
        &mut self,
        target: Target,
        watch: Uuid,
        source: &Source,
        transcript: &mut Transcript,
        updates: &watch::Sender<View>,
    ) -> Result<bool, Fault> {
        for _ in 0..MAX_PAGES {
            let mut params = json!(target);
            params["kind"] = json!(source.kind);
            params["session_id"] = json!(source.session_id);
            if let Some(cursor) = &transcript.cursor {
                params["cursor"] = json!(cursor);
            }
            let reply = self
                .call("agent_conversation", params, watch, updates)
                .await?;
            let page: Page = serde_json::from_value(reply).map_err(|_| Fault::Protocol)?;
            if page.kind != source.kind || page.session_id != source.session_id {
                return Err(Fault::Protocol);
            }
            if !transcript.append(page)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    async fn call(
        &mut self,
        method: &str,
        params: Value,
        watch: Uuid,
        updates: &watch::Sender<View>,
    ) -> Result<Value, Fault> {
        let id = self.issued.checked_add(1).ok_or(Fault::Protocol)?;
        self.issued = id;
        let request = json!({"id":id,"method":method,"params":params});
        self.send(Message::Text(request.to_string().into())).await?;
        timeout(REPLY_TIME, async {
            let mut changed = false;
            loop {
                let Frame::Json(mut frame) = self.frame().await? else {
                    continue;
                };
                if source_changed(&frame, watch) {
                    updates.send_replace(View::Loading);
                    changed = true;
                    continue;
                }
                if frame["event"] == SOURCE_CHANGED {
                    continue;
                }
                if frame["id"].as_u64() != Some(u64::from(id)) {
                    return Err(Fault::Protocol);
                }
                if frame["error"]["code"] == "authentication_required" {
                    return Err(Fault::Unauthorized);
                }
                if changed {
                    // Drain the old request before issuing another on this connection.
                    return Err(Fault::SourceChanged);
                }
                if frame.get("error").is_some() {
                    return Err(Fault::Rejected);
                }
                return frame
                    .as_object_mut()
                    .and_then(|value| value.remove("result"))
                    .ok_or(Fault::Protocol);
            }
        })
        .await
        .map_err(|_| Fault::Transport)?
    }

    async fn idle(
        &mut self,
        watch: Uuid,
        refresh: &mut mpsc::Receiver<()>,
    ) -> Result<Action, Fault> {
        let mut ticks = interval_at(Instant::now() + HEARTBEAT, HEARTBEAT);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut awaiting_pong = false;
        loop {
            tokio::select! {
                biased;
                frame = self.frame() => match frame? {
                    Frame::Json(value) if source_changed(&value, watch) => return Ok(Action::SourceChanged),
                    Frame::Json(value) if value["event"] == SOURCE_CHANGED => {}
                    Frame::Json(_) => return Err(Fault::Protocol),
                    Frame::Pong => awaiting_pong = false,
                },
                request = refresh.recv() => return Ok(if request.is_some() { Action::Refresh } else { Action::Close }),
                _ = ticks.tick() => {
                    if awaiting_pong {
                        return Err(Fault::Transport);
                    }
                    self.send(Message::Ping(b"soda-conversation".to_vec().into())).await?;
                    awaiting_pong = true;
                }
            }
        }
    }

    async fn frame(&mut self) -> Result<Frame, Fault> {
        loop {
            match self.socket.next().await {
                Some(Ok(Message::Text(text))) => {
                    if let Some(value) = parse_frame(&text)? {
                        return Ok(Frame::Json(value));
                    }
                }
                Some(Ok(Message::Ping(_))) => timeout(WRITE_TIME, self.socket.flush())
                    .await
                    .map_err(|_| Fault::Transport)?
                    .map_err(|_| Fault::Transport)?,
                Some(Ok(Message::Pong(_))) => return Ok(Frame::Pong),
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return Err(Fault::Transport),
                _ => return Err(Fault::Protocol),
            }
        }
    }

    async fn send(&mut self, message: Message) -> Result<(), Fault> {
        timeout(WRITE_TIME, self.socket.send(message))
            .await
            .map_err(|_| Fault::Transport)?
            .map_err(|_| Fault::Transport)
    }
}

fn parse_frame(text: &str) -> Result<Option<Value>, Fault> {
    #[derive(Deserialize)]
    struct Header<'a> {
        #[serde(borrow)]
        event: Option<&'a str>,
    }
    let header: Header<'_> = serde_json::from_str(text).map_err(|_| Fault::Protocol)?;
    if header.event == Some("state_changed") {
        // Ordinary WS connections also receive topology broadcasts. Their
        // transport limit differs from a conversation page's JSON limit.
        return Ok(None);
    }
    wire::parse(text.as_bytes(), LIMITS)
        .map(Some)
        .map_err(|_| Fault::Protocol)
}

fn source_changed(frame: &Value, watch: Uuid) -> bool {
    frame["event"] == SOURCE_CHANGED
        && frame["subscription_id"].as_str().and_then(parse_id) == Some(watch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::agent_conversation::{
        Message as WireLine, Page as WirePage, Role as WireRole,
    };

    fn page(
        offset: u64,
        digest: &str,
        more: bool,
        messages: impl IntoIterator<Item = (usize, String)>,
    ) -> Page {
        // Decode the actual server envelope, including its explicit next cursor.
        let wire = WirePage {
            engine: Engine::Claude.into(),
            session_id: ReportedEngine::from(Engine::Claude)
                .parse_session("fixture-session")
                .unwrap(),
            messages: messages
                .into_iter()
                .map(|(id, text)| WireLine {
                    id: id.to_string(),
                    role: WireRole::Assistant,
                    text,
                    at: None,
                })
                .collect(),
            end: Cursor::new(offset, digest.repeat(64)).unwrap(),
            more,
            partial: false,
        }
        .encode(1)
        .unwrap();
        let mut value: Value = serde_json::from_str(&wire).unwrap();
        serde_json::from_value(value.as_object_mut().unwrap().remove("result").unwrap()).unwrap()
    }

    #[test]
    fn reuses_the_real_cursor_and_replaces_duplicates_without_growing_the_display() {
        let mut text = Transcript::default();
        assert!(
            text.append(page(10, "a", true, (0..100).map(|id| (id, id.to_string()))))
                .unwrap()
        );
        assert!(
            !text
                .append(page(
                    15,
                    "b",
                    false,
                    [(99, "updated".into()), (100, "new".into())]
                ))
                .unwrap()
        );
        assert_eq!(text.lines.len(), MESSAGE_COUNT);
        assert_eq!(text.lines.front().unwrap().text, "1");
        assert_eq!(text.lines[98].text, "updated");
        assert_eq!(text.lines.back().unwrap().text, "new");
        assert_eq!(text.cursor.as_ref().unwrap().offset(), 15);
        assert!(text.partial);

        assert!(!text.append(page(15, "b", false, [])).unwrap());
        assert_eq!(text.append(page(15, "b", true, [])), Err(Fault::Protocol));
        assert_eq!(text.append(page(8, "a", false, [])), Err(Fault::Protocol));
    }

    #[test]
    fn display_bytes_are_bounded_across_multiple_protocol_pages() {
        let mut text = Transcript::default();
        for offset in 1..=3 {
            let index = usize::try_from(offset).unwrap();
            assert!(
                text.append(page(offset, "a", true, [(index, "x".repeat(450_000))]))
                    .unwrap()
            );
        }
        assert_eq!(text.lines.len(), 2);
        assert_eq!(text.lines.front().unwrap().id, "2");
        assert!(text.bytes <= DISPLAY_BYTES && text.partial);
    }

    #[test]
    fn skips_topology_broadcasts_without_raising_the_conversation_page_limit() {
        let large = "x".repeat(FRAME_BYTES);
        let topology = json!({"event":"state_changed","state":{"value":large}}).to_string();
        let oversized_reply = json!({"id":3,"result":{"messages":[large]}}).to_string();
        assert_eq!(parse_frame(&topology), Ok(None));
        assert_eq!(parse_frame(&oversized_reply), Err(Fault::Protocol));
    }
}
