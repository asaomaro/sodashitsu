//! Read model metadata from the existing Codex control daemon or its local cache.
use super::{MAX_BYTES, metadata};
#[cfg(unix)]
use nix::unistd::getuid;
use serde_json::{Value, json};
use sodashitsu_persist::{
    file::{BoundedFile, ParentDir, ReadPolicy},
    operation::Context,
};
#[cfg(unix)]
use std::os::unix::{
    fs::{FileTypeExt, MetadataExt},
    net::UnixStream,
};
use std::{
    collections::HashSet,
    fs::{self, File, Metadata},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tokio_tungstenite::tungstenite::{
    Message, WebSocket, client::client_with_config, protocol::WebSocketConfig,
};

const MAX_FRAME: usize = 1024 * 1024;
const METADATA_BYTES: usize = 16 * 1024;
const PAGE_LIMIT: usize = 128;
const CACHE_RESERVE: Duration = Duration::from_secs(2);
// Model catalogue and child status share the same physical daemon cap.
// A permit is held until the socket is dropped, including failed handshakes.
static CHANNELS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
#[cfg(test)]
pub(in crate::runtime) static TEST_CONTROL_LOCK: tokio::sync::Mutex<()> =
    tokio::sync::Mutex::const_new(());

pub(super) struct Local<'a> {
    root: ParentDir<'a>,
    context: &'a Context,
}

impl<'a> Local<'a> {
    pub(super) fn open(context: &'a Context, path: &Path) -> Option<Self> {
        let home = fs::canonicalize(path).ok()?;
        owned_directory(&home, 0o022)?;
        Some(Self {
            root: ParentDir::open(context, &home).ok()?,
            context,
        })
    }

    pub(super) fn cache(&self) -> Option<Vec<metadata::Model>> {
        let path = Path::new("models_cache.json");
        let policy = ReadPolicy::private(MAX_BYTES).ok()?;
        let file = BoundedFile::open_at(self.context, &self.root, path, policy).ok()?;
        let original = file.metadata();
        let bytes = file.read_stable(self.context).ok()?;
        self.root.verify_current(self.context).ok()?;
        let current = BoundedFile::open_at(self.context, &self.root, path, policy).ok()?;
        if current.metadata() != original {
            return None;
        }
        let parsed: Value = serde_json::from_slice(&bytes).ok()?;
        metadata::models(&parsed["models"], metadata::Format::CodexCache)
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn live(&self) -> Option<Vec<metadata::Model>> {
        None
    }
}

fn owned_directory(path: &Path, forbidden_mode: u32) -> Option<Metadata> {
    let info = fs::symlink_metadata(path).ok()?;
    #[cfg(unix)]
    {
        (info.is_dir() && info.uid() == getuid().as_raw() && info.mode() & forbidden_mode == 0)
            .then_some(info)
    }
    #[cfg(not(unix))]
    {
        let _ = forbidden_mode;
        info.is_dir().then_some(info)
    }
}

#[cfg(target_os = "linux")]
mod daemon {
    use super::*;

    impl<'a> Local<'a> {
        /// Share the existing owned socket and peer validation for narrow readers.
        fn connect(&self, limit: Instant) -> Option<(Lease, Rpc<'a>)> {
            let permit = CHANNELS.try_acquire().ok()?;
            let lease = Lease::current(self.context, self.root.path())?;
            let connected = tokio::runtime::Handle::try_current()
                .ok()?
                .block_on(async {
                    let remaining = limit.saturating_duration_since(Instant::now());
                    tokio::time::timeout(
                        remaining.min(Duration::from_secs(1)),
                        tokio::net::UnixStream::connect(&lease.socket),
                    )
                    .await
                    .ok()?
                    .ok()
                })?;
            if connected.peer_cred().ok()?.uid() != getuid().as_raw()
                || !lease.unchanged(self.context, self.root.path())
            {
                return None;
            }
            let connection = connected.into_std().ok()?;
            connection.set_nonblocking(false).ok()?;
            let mut connection = TimedSocket {
                connection,
                context: self.context,
                limit,
                deadline: Instant::now(),
            };
            connection.set_deadline(Duration::from_secs(1));
            let config = WebSocketConfig::default()
                .max_message_size(Some(MAX_FRAME))
                .max_frame_size(Some(MAX_FRAME))
                .max_write_buffer_size(MAX_FRAME);
            let (socket, _) =
                client_with_config("ws://localhost/", connection, Some(config)).ok()?;
            let rpc = Rpc {
                socket,
                received: 0,
                _permit: permit,
            };
            Some((lease, rpc))
        }

        #[cfg(target_os = "linux")]
        pub(in super::super) fn live(&self) -> Option<Vec<metadata::Model>> {
            let limit = self.context.deadline().checked_sub(CACHE_RESERVE)?;
            let (lease, mut rpc) = self.connect(limit)?;
            let initialize = rpc.request(
                1,
                "initialize",
                json!({
                    "clientInfo":{"name":"sodashitsu-models","version":"0.1.0"},
                    "capabilities":{"experimentalApi":true}
                }),
            )?;
            initialize["userAgent"].as_str()?;
            rpc.send(json!({"method":"initialized","params":{}}))?;
            let mut models = Vec::new();
            let mut seen_models = HashSet::new();
            let mut seen_cursors = HashSet::new();
            let mut cursor = None;
            let mut rows = 0;
            for id in 2..=5 {
                let mut params = json!({"limit":PAGE_LIMIT,"includeHidden":false});
                if let Some(cursor) = cursor {
                    params["cursor"] = Value::String(cursor);
                }
                let result = rpc.request(id, "model/list", params)?;
                let page = &result["data"];
                rows += page.as_array()?.len();
                if rows > metadata::MAX_ROWS {
                    return None;
                }
                models.extend(
                    metadata::models(page, metadata::Format::Codex)?
                        .into_iter()
                        .filter(|model| seen_models.insert(model.id.clone())),
                );
                match &result["nextCursor"] {
                    Value::Null => {
                        self.root.verify_current(self.context).ok()?;
                        return lease
                            .unchanged(self.context, self.root.path())
                            .then_some(models);
                    }
                    Value::String(next)
                        if !next.is_empty()
                            && next.len() <= 4096
                            && seen_cursors.insert(next.clone()) =>
                    {
                        cursor = Some(next.clone());
                    }
                    _ => return None,
                }
            }
            None
        }
    }

    #[derive(Clone, PartialEq, Eq)]
    struct Lease {
        socket: PathBuf,
        device: u64,
        inode: u64,
        pid_text: Vec<u8>,
        process_start: String,
    }

    impl Lease {
        fn current(context: &Context, home: &Path) -> Option<Self> {
            context.ensure_live().ok()?;
            let control = home.join("app-server-control");
            let daemon = home.join("app-server-daemon");
            for directory in [&control, &daemon] {
                owned_directory(directory, 0o022)?;
                if fs::canonicalize(directory).ok()?.ne(directory) {
                    return None;
                }
            }
            let link = control.join("app-server-control.sock");
            if fs::symlink_metadata(&link).ok()?.uid() != getuid().as_raw() {
                return None;
            }
            let socket = fs::canonicalize(link).ok()?;
            owned_directory(socket.parent()?, 0o077)?;
            let info = fs::symlink_metadata(&socket).ok()?;
            if !info.file_type().is_socket()
                || info.uid() != getuid().as_raw()
                || info.mode() & 0o077 != 0
            {
                return None;
            }
            let pid_file = BoundedFile::open(
                context,
                &daemon.join("daemon.pid"),
                ReadPolicy::private(METADATA_BYTES).ok()?,
            )
            .ok()?;
            let pid_text = pid_file.read_stable(context).ok()?;
            let pid: u32 = serde_json::from_slice::<Value>(&pid_text).ok()?["pid"]
                .as_u64()?
                .try_into()
                .ok()?;
            if pid == 0 {
                return None;
            }
            let process = Path::new("/proc").join(pid.to_string());
            owned_directory(&process, 0o022)?;
            let mut stat = String::new();
            File::open(process.join("stat"))
                .ok()?
                .take(4097)
                .read_to_string(&mut stat)
                .ok()?;
            if stat.len() > 4096 {
                return None;
            }
            let process_start = stat.rsplit_once(") ")?.1.split_ascii_whitespace().nth(19)?;
            process_start.parse::<u64>().ok()?;
            context.ensure_live().ok()?;
            Some(Self {
                socket,
                device: info.dev(),
                inode: info.ino(),
                pid_text,
                process_start: process_start.to_owned(),
            })
        }

        fn unchanged(&self, context: &Context, home: &Path) -> bool {
            Self::current(context, home).as_ref() == Some(self)
        }
    }

    // helper placeholder removed

    struct TimedSocket<'a> {
        connection: UnixStream,
        context: &'a Context,
        limit: Instant,
        deadline: Instant,
    }

    impl TimedSocket<'_> {
        fn set_deadline(&mut self, duration: Duration) {
            self.deadline = self.limit.min(Instant::now() + duration);
        }

        fn remaining(&self) -> io::Result<Duration> {
            self.context
                .ensure_live()
                .map_err(|_| io::ErrorKind::TimedOut)?;
            let time = self.deadline.saturating_duration_since(Instant::now());
            if time.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            Ok(time)
        }
    }

    impl Read for TimedSocket<'_> {
        fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
            self.connection.set_read_timeout(Some(self.remaining()?))?;
            self.connection.read(data)
        }
    }

    impl Write for TimedSocket<'_> {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.connection.set_write_timeout(Some(self.remaining()?))?;
            self.connection.write(data)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.connection.flush()
        }
    }

    struct Rpc<'a> {
        socket: WebSocket<TimedSocket<'a>>,
        received: usize,
        _permit: tokio::sync::SemaphorePermit<'static>,
    }

    impl Rpc<'_> {
        fn send(&mut self, value: Value) -> Option<()> {
            self.socket
                .send(Message::Text(value.to_string().into()))
                .ok()
        }

        fn request(&mut self, id: u32, method: &'static str, params: Value) -> Option<Value> {
            self.request_limited(id, method, params, Duration::from_secs(3), MAX_BYTES)
        }

        fn request_limited(
            &mut self,
            id: u32,
            method: &'static str,
            params: Value,
            duration: Duration,
            max_bytes: usize,
        ) -> Option<Value> {
            self.socket.get_mut().set_deadline(duration);
            self.send(json!({"id":id,"method":method,"params":params}))?;
            loop {
                let message = self.socket.read().ok()?;
                self.received += message.len();
                if self.received > max_bytes {
                    return None;
                }
                let row: Value = match message {
                    Message::Text(text) => serde_json::from_str(&text).ok()?,
                    Message::Ping(_) | Message::Pong(_) => continue,
                    _ => return None,
                };
                let row = row.as_object()?;
                let Some(response_id) = row.get("id") else {
                    continue;
                };
                if response_id.as_u64() != Some(id.into()) || row.contains_key("error") {
                    return None;
                }
                return row.get("result").cloned();
            }
        }
    }

    /// Read-only status channel. Only these methods can reach this entry point.
    enum StatusMethod {
        Initialize,
        Loaded,
        Thread(String),
    }
    struct Channel<'a> {
        local: Local<'a>,
        lease: Lease,
        rpc: Rpc<'a>,
        next: u32,
    }
    impl<'a> Channel<'a> {
        fn open(context: &'a Context, home: &Path) -> Option<Self> {
            let local = Local::open(context, home)?;
            let limit = context
                .deadline()
                .min(Instant::now() + Duration::from_millis(1500));
            let (lease, rpc) = local.connect(limit)?;
            Some(Self {
                local,
                lease,
                rpc,
                next: 1,
            })
        }
        fn request(&mut self, method: StatusMethod) -> Option<Value> {
            if self.next > 66 {
                return None;
            }
            let (method, params) = match method {
                StatusMethod::Initialize => (
                    "initialize",
                    json!({"clientInfo":{"name":"sodashitsu-subagent-status","version":"0.1.0"},"capabilities":{"experimentalApi":true}}),
                ),
                StatusMethod::Loaded => ("thread/loaded/list", json!({})),
                StatusMethod::Thread(id) => {
                    ("thread/read", json!({"threadId":id,"includeTurns":false}))
                }
            };
            let id = self.next;
            self.next += 1;
            self.rpc
                .request_limited(id, method, params, Duration::from_secs(1), 4 * 1024 * 1024)
        }
        fn initialized(&mut self) -> Option<()> {
            self.rpc
                .socket
                .get_mut()
                .set_deadline(Duration::from_secs(1));
            self.rpc.send(json!({"method":"initialized","params":{}}))
        }
        fn unchanged(&self) -> bool {
            let limit = self.rpc.socket.get_ref().limit;
            Instant::now() < limit
                && self.local.root.verify_current(self.local.context).is_ok()
                && self
                    .lease
                    .unchanged(self.local.context, self.local.root.path())
                && Instant::now() < limit
        }
    }

    /// A failed channel or any scope mismatch yields unknown for all children.
    pub(in crate::runtime) fn child_status(
        context: &Context,
        home: &Path,
        parent: &str,
        children: &[String],
    ) -> Vec<&'static str> {
        fn uuid(id: &str) -> bool {
            uuid::Uuid::parse_str(id).is_ok_and(|u| !u.is_nil() && u.to_string() == id)
        }
        let unknown = || vec!["unknown"; children.len()];
        if children.is_empty() {
            return Vec::new();
        }
        if !uuid(parent)
            || children.len() > 64
            || children.iter().any(|id| !uuid(id) || id == parent)
            || children.iter().collect::<HashSet<_>>().len() != children.len()
        {
            return unknown();
        }
        let Some(states) = (|| {
            let mut channel = Channel::open(context, home)?;
            let initialized = channel.request(StatusMethod::Initialize)?;
            if initialized["userAgent"].as_str()?.len() > 1024 {
                return None;
            }
            channel.initialized()?;
            let loaded = channel.request(StatusMethod::Loaded)?;
            let loaded = loaded["data"].as_array()?;
            if loaded.len() > 10_000
                || loaded.iter().any(|id| !id.as_str().is_some_and(uuid))
                || !loaded.iter().any(|id| id.as_str() == Some(parent))
            {
                return None;
            }
            let loaded: HashSet<_> = loaded.iter().filter_map(Value::as_str).collect();
            let mut states = unknown();
            for (index, id) in children.iter().enumerate() {
                if !loaded.contains(id.as_str()) {
                    continue;
                }
                let response = channel.request(StatusMethod::Thread(id.clone()))?;
                let thread = &response["thread"];
                if thread["id"].as_str() != Some(id.as_str()) {
                    return None;
                }
                states[index] = match thread["status"]["type"].as_str() {
                    Some("idle") => "idle",
                    Some("active")
                        if thread["status"]["activeFlags"]
                            .as_array()
                            .is_some_and(Vec::is_empty) =>
                    {
                        "working"
                    }
                    _ => "unknown",
                };
            }
            channel.unchanged().then_some(states)
        })() else {
            return unknown();
        };
        states
    }

    /// Direct child input is a closed set; neither endpoint nor method is caller supplied.
    #[derive(Clone, PartialEq, Eq)]
    pub(in crate::runtime) enum DirectMode {
        Start,
        Steer(String),
    }
    #[derive(Clone, PartialEq, Eq)]
    pub(in crate::runtime) struct DirectState {
        lease: Lease,
        pub mode: DirectMode,
    }
    pub(in crate::runtime) enum DirectResult {
        Rejected,
        Accepted(String),
        Unknown,
    }
    pub(in crate::runtime) struct DirectChannel<'a> {
        local: Local<'a>,
        lease: Lease,
        rpc: Rpc<'a>,
        next: u32,
    }
    impl<'a> DirectChannel<'a> {
        pub(in crate::runtime) fn open(context: &'a Context, home: &Path) -> Option<Self> {
            let local = Local::open(context, home)?;
            let limit = context
                .deadline()
                .min(Instant::now() + Duration::from_millis(3500));
            let (lease, rpc) = local.connect(limit)?;
            let mut channel = Self {
                local,
                lease,
                rpc,
                next: 1,
            };
            let initialized = channel.request("initialize", json!({"clientInfo":{"name":"sodashitsu-subagent-input","version":"0.1.0"},"capabilities":{"experimentalApi":true}}))?;
            if initialized["userAgent"].as_str()?.len() > 1024 {
                return None;
            }
            channel
                .rpc
                .socket
                .get_mut()
                .set_deadline(Duration::from_secs(1));
            channel
                .rpc
                .send(json!({"method":"initialized","params":{}}))?;
            Some(channel)
        }
        fn request(&mut self, method: &'static str, params: Value) -> Option<Value> {
            if self.next > 5 {
                return None;
            }
            let id = self.next;
            self.next += 1;
            self.rpc
                .request_limited(id, method, params, Duration::from_secs(1), 4 * 1024 * 1024)
        }
        fn unchanged(&self) -> bool {
            let limit = self.rpc.socket.get_ref().limit;
            Instant::now() < limit
                && self.local.root.verify_current(self.local.context).is_ok()
                && self
                    .lease
                    .unchanged(self.local.context, self.local.root.path())
                && Instant::now() < limit
        }
        pub(in crate::runtime) fn probe(
            &mut self,
            parent: &str,
            child: &str,
            child_path: &Path,
        ) -> Option<DirectState> {
            let result = self.request("thread/loaded/list", json!({}))?;
            let loaded = result["data"].as_array()?;
            if loaded.len() > 10_000
                || !loaded.iter().any(|id| id.as_str() == Some(parent))
                || !loaded.iter().any(|id| id.as_str() == Some(child))
            {
                return None;
            }
            let result = self.request(
                "thread/read",
                json!({"threadId":child,"includeTurns":false}),
            )?;
            let thread = &result["thread"];
            if thread["id"].as_str() != Some(child)
                || thread["path"].as_str().map(Path::new) != Some(child_path)
                || thread["canAcceptDirectInput"] != true
            {
                return None;
            }
            let mode = match thread["status"]["type"].as_str()? {
                "idle" => DirectMode::Start,
                "active"
                    if thread["status"]["activeFlags"]
                        .as_array()
                        .is_some_and(Vec::is_empty) =>
                {
                    let result = self.request("thread/turns/list", json!({"threadId":child,"limit":1,"sortDirection":"desc","itemsView":"notLoaded"}))?;
                    let turns = result["data"].as_array()?;
                    if turns.len() != 1 || turns[0]["status"] != "inProgress" {
                        return None;
                    }
                    let id = turns[0]["id"].as_str().filter(|id| valid_turn_id(id))?;
                    DirectMode::Steer(id.to_owned())
                }
                _ => return None,
            };
            self.unchanged().then_some(DirectState {
                lease: self.lease.clone(),
                mode,
            })
        }
        /// The application frame is already serialized and masked before entering
        /// the publication lock. Only nonblocking writes occur under the fence.
        pub(in crate::runtime) fn send_once(
            &mut self,
            expected: &DirectState,
            child: &str,
            text: &str,
            request_id: uuid::Uuid,
            scope: &crate::runtime::panes::BindingScope,
            connection: &crate::runtime::lifecycle::ConnectionGrant,
            proof: &crate::runtime::agent_usage::codex_selected::Proof,
            expires: Instant,
            attempt_marker: &std::sync::atomic::AtomicBool,
        ) -> DirectResult {
            use nix::poll::{PollFd, PollFlags, poll};
            use std::os::fd::AsFd;
            use tokio_tungstenite::tungstenite::protocol::frame::{
                Frame,
                coding::{Data, OpCode},
            };
            if expected.lease != self.lease || Instant::now() >= expires || !self.unchanged() {
                return DirectResult::Rejected;
            }
            if self.rpc.socket.flush().is_err() {
                return DirectResult::Rejected;
            }
            let id = self.next;
            let input = json!([{"type":"text","text":text}]);
            let (method, params) = match &expected.mode {
                DirectMode::Start => (
                    "turn/start",
                    json!({"threadId":child,"input":input,"clientUserMessageId":request_id}),
                ),
                DirectMode::Steer(turn) => (
                    "turn/steer",
                    json!({"threadId":child,"expectedTurnId":turn,"input":input,"clientUserMessageId":request_id}),
                ),
            };
            let mut mask = [0u8; 4];
            if getrandom::fill(&mut mask).is_err() {
                return DirectResult::Rejected;
            }
            let mut frame = Frame::message(
                json!({"id":id,"method":method,"params":params}).to_string(),
                OpCode::Data(Data::Text),
                true,
            );
            frame.header_mut().mask = Some(mask);
            let mut bytes = Vec::new();
            if frame.format(&mut bytes).is_err() {
                return DirectResult::Rejected;
            }
            if self
                .rpc
                .socket
                .get_mut()
                .connection
                .set_nonblocking(true)
                .is_err()
            {
                return DirectResult::Rejected;
            }
            let mut offset = 0;
            let mut attempted = false;
            while offset < bytes.len() {
                if self.local.context.ensure_live().is_err()
                    || Instant::now() >= expires
                    || Instant::now() >= self.rpc.socket.get_ref().limit
                {
                    return if attempted {
                        DirectResult::Unknown
                    } else {
                        DirectResult::Rejected
                    };
                }
                let sent = scope.publish_report(connection, None, || {
                    proof.publish(|| {
                        if !scope.matches_reported_foreground()
                            || Instant::now() >= expires
                            || self.local.context.ensure_live().is_err()
                            || Instant::now() >= self.rpc.socket.get_ref().limit
                        {
                            return None;
                        }
                        attempted = true;
                        attempt_marker.store(true, std::sync::atomic::Ordering::Release);
                        Some(self.rpc.socket.get_mut().connection.write(&bytes[offset..]))
                    })
                });
                match sent {
                    Ok(Some(Ok(n))) if n > 0 => offset += n,
                    Ok(Some(Err(ref err))) if err.kind() == io::ErrorKind::WouldBlock => {
                        let mut descriptors = [PollFd::new(
                            self.rpc.socket.get_ref().connection.as_fd(),
                            PollFlags::POLLOUT,
                        )];
                        let _ = poll(&mut descriptors, 10u16);
                    }
                    _ => {
                        return if attempted {
                            DirectResult::Unknown
                        } else {
                            DirectResult::Rejected
                        };
                    }
                }
            }
            if self
                .rpc
                .socket
                .get_mut()
                .connection
                .set_nonblocking(false)
                .is_err()
            {
                return DirectResult::Unknown;
            }
            self.rpc
                .socket
                .get_mut()
                .set_deadline(Duration::from_secs(1));
            let result = loop {
                let Ok(message) = self.rpc.socket.read() else {
                    return DirectResult::Unknown;
                };
                self.rpc.received += message.len();
                if self.rpc.received > 4 * 1024 * 1024 {
                    return DirectResult::Unknown;
                }
                let row: Value = match message {
                    Message::Text(text) => match serde_json::from_str(&text) {
                        Ok(row) => row,
                        Err(_) => return DirectResult::Unknown,
                    },
                    Message::Ping(_) | Message::Pong(_) => continue,
                    _ => return DirectResult::Unknown,
                };
                let Some(object) = row.as_object() else {
                    return DirectResult::Unknown;
                };
                if !object.contains_key("id") {
                    continue;
                }
                if object.get("id").and_then(Value::as_u64) != Some(u64::from(id))
                    || object.contains_key("error")
                {
                    return DirectResult::Unknown;
                }
                break object.get("result").cloned();
            };
            let Some(result) = result else {
                return DirectResult::Unknown;
            };
            let turn = match &expected.mode {
                DirectMode::Start => result["turn"]["id"].as_str(),
                DirectMode::Steer(_) => result["turnId"].as_str(),
            };
            let Some(turn) = turn.filter(|id| valid_turn_id(id)) else {
                return DirectResult::Unknown;
            };
            if !self.unchanged()
                || scope
                    .publish_report(connection, None, || {
                        proof.publish(|| scope.matches_reported_foreground())
                    })
                    .ok()
                    != Some(true)
            {
                return DirectResult::Unknown;
            }
            DirectResult::Accepted(turn.to_owned())
        }
    }
    fn valid_turn_id(id: &str) -> bool {
        !id.is_empty()
            && id.len() <= 128
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    }
}
#[cfg(target_os = "linux")]
pub(in crate::runtime) use daemon::{
    DirectChannel, DirectMode, DirectResult, DirectState, child_status,
};

#[cfg(not(target_os = "linux"))]
#[derive(Clone, PartialEq, Eq)]
pub(in crate::runtime) struct DirectState;
#[cfg(not(target_os = "linux"))]
pub(in crate::runtime) enum DirectResult {
    Rejected,
    Accepted(String),
    Unknown,
}
#[cfg(not(target_os = "linux"))]
pub(in crate::runtime) struct DirectChannel<'a>(std::marker::PhantomData<&'a ()>);
#[cfg(not(target_os = "linux"))]
impl<'a> DirectChannel<'a> {
    pub(in crate::runtime) fn open(_context: &'a Context, _home: &Path) -> Option<Self> {
        None
    }
    pub(in crate::runtime) fn probe(
        &mut self,
        _parent: &str,
        _child: &str,
        _child_path: &Path,
    ) -> Option<DirectState> {
        None
    }
    #[allow(clippy::too_many_arguments)]
    pub(in crate::runtime) fn send_once(
        &mut self,
        _expected: &DirectState,
        _child: &str,
        _text: &str,
        _request_id: uuid::Uuid,
        _scope: &crate::runtime::panes::BindingScope,
        _connection: &crate::runtime::lifecycle::ConnectionGrant,
        _proof: &crate::runtime::agent_usage::codex_selected::Proof,
        _expires: std::time::Instant,
        _attempt_marker: &std::sync::atomic::AtomicBool,
    ) -> DirectResult {
        DirectResult::Rejected
    }
}
#[cfg(not(target_os = "linux"))]
pub(in crate::runtime) fn child_status(
    _context: &Context,
    _home: &Path,
    _parent: &str,
    children: &[String],
) -> Vec<&'static str> {
    vec!["unknown"; children.len()]
}
