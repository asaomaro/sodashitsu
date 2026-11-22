//! Read model metadata from the existing Codex control daemon or its local cache.
use super::{MAX_BYTES, metadata};
use nix::unistd::getuid;
use serde_json::{Value, json};
use sodashitsu_persist::{
    file::{BoundedFile, ParentDir, ReadPolicy},
    operation::Context,
};
use std::{
    collections::HashSet,
    fs::{self, File, Metadata},
    io::{self, Read, Write},
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixStream,
    },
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

    pub(super) fn live(&self) -> Option<Vec<metadata::Model>> {
        let limit = self.context.deadline().checked_sub(CACHE_RESERVE)?;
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
        let (socket, _) = client_with_config("ws://localhost/", connection, Some(config)).ok()?;
        let mut rpc = Rpc {
            socket,
            received: 0,
        };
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

#[derive(PartialEq, Eq)]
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

fn owned_directory(path: &Path, forbidden_mode: u32) -> Option<Metadata> {
    let info = fs::symlink_metadata(path).ok()?;
    (info.is_dir() && info.uid() == getuid().as_raw() && info.mode() & forbidden_mode == 0)
        .then_some(info)
}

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
}

impl Rpc<'_> {
    fn send(&mut self, value: Value) -> Option<()> {
        self.socket
            .send(Message::Text(value.to_string().into()))
            .ok()
    }

    fn request(&mut self, id: u32, method: &'static str, params: Value) -> Option<Value> {
        self.socket.get_mut().set_deadline(Duration::from_secs(3));
        self.send(json!({"id":id,"method":method,"params":params}))?;
        loop {
            let message = self.socket.read().ok()?;
            self.received += message.len();
            if self.received > MAX_BYTES {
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
