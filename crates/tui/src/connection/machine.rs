//! Authenticated machine catalog and scoped transport through the local server.
use super::*;
use sodashitsu_management_client::loopback::MachineRoute;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MachineRealm {
    pub runtime_id: Uuid,
    pub machine_id: Uuid,
    pub profile_generation: Uuid,
    pub peer_instance_id: Uuid,
    pub scope_id: Uuid,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RemoteCapabilities {
    pub workspace: bool,
    pub terminal: bool,
    pub git_read: bool,
    pub dropped_file: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RemoteBinding {
    pub realm: MachineRealm,
    pub route: MachineRoute,
    pub capabilities: RemoteCapabilities,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MachineStatus {
    Disabled,
    Waiting,
    Connecting,
    Online,
    Backoff,
    Pausing,
    Paused,
    Stopping,
    Stopped,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MachineLink {
    pub peer_instance_id: Uuid,
    pub physical_connection_id: Uuid,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OnlineMachine {
    pub runtime_id: Uuid,
    pub machine_id: Uuid,
    pub profile_generation: Uuid,
    pub link: MachineLink,
}
pub(crate) struct MachineRow {
    pub machine_id: Uuid,
    pub label: String,
    pub enabled: bool,
    pub status: MachineStatus,
    pub profile_generation: Uuid,
    pub link: Option<MachineLink>,
}
pub(crate) struct MachineCatalog {
    pub runtime_id: Uuid,
    pub revision: Uuid,
    pub rows: Vec<MachineRow>,
}
impl MachineCatalog {
    pub(crate) fn online(&self, machine_id: Uuid) -> Option<OnlineMachine> {
        let row = self.rows.iter().find(|row| {
            row.machine_id == machine_id && row.enabled && row.status == MachineStatus::Online
        })?;
        Some(OnlineMachine {
            runtime_id: self.runtime_id,
            machine_id,
            profile_generation: row.profile_generation,
            link: row.link?,
        })
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    runtime_id: String,
    revision: String,
    machines: Vec<Row>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    id: String,
    label: String,
    target: String,
    remote_state_dir: String,
    enabled: bool,
    profile_generation: String,
    status: String,
    peer_instance_id: Option<String>,
    connection_id: Option<String>,
    error: Option<String>,
    last_response_ms: Option<u64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scope {
    scope_id: String,
    runtime_id: String,
    machine_id: String,
    profile_generation: String,
    peer_instance_id: String,
    connection_id: String,
    capabilities: Vec<String>,
}
fn id(s: &str) -> Result<Uuid, Error> {
    parse_id(s).ok_or(Error::Protocol)
}
fn parse_catalog(bytes: &[u8]) -> Result<MachineCatalog, Error> {
    let catalog: Catalog = decode(bytes)?;
    if catalog.machines.len() > 32 {
        return Err(Error::Protocol);
    }
    let mut ids = HashSet::new();
    let mut rows = Vec::new();
    for row in catalog.machines {
        let machine_id = id(&row.id)?;
        if !ids.insert(machine_id) {
            return Err(Error::Protocol);
        }
        let status = match row.status.as_str() {
            "disabled" => MachineStatus::Disabled,
            "waiting" => MachineStatus::Waiting,
            "connecting" => MachineStatus::Connecting,
            "online" => MachineStatus::Online,
            "backoff" => MachineStatus::Backoff,
            "pausing" => MachineStatus::Pausing,
            "paused" => MachineStatus::Paused,
            "stopping" => MachineStatus::Stopping,
            "stopped" => MachineStatus::Stopped,
            _ => return Err(Error::Protocol),
        };
        let link = match (row.peer_instance_id, row.connection_id) {
            (Some(peer), Some(connection)) if status == MachineStatus::Online => {
                Some(MachineLink {
                    peer_instance_id: id(&peer)?,
                    physical_connection_id: id(&connection)?,
                })
            }
            (None, None) if status != MachineStatus::Online => None,
            _ => return Err(Error::Protocol),
        };
        let _ = (
            row.target,
            row.remote_state_dir,
            row.error,
            row.last_response_ms,
        );
        rows.push(MachineRow {
            machine_id,
            label: row.label,
            enabled: row.enabled,
            status,
            profile_generation: id(&row.profile_generation)?,
            link,
        });
    }
    Ok(MachineCatalog {
        runtime_id: id(&catalog.runtime_id)?,
        revision: id(&catalog.revision)?,
        rows,
    })
}

fn parse_scope(bytes: &[u8], expected: OnlineMachine) -> Result<RemoteBinding, Error> {
    let scope: Scope = decode(bytes)?;
    let realm = MachineRealm {
        runtime_id: id(&scope.runtime_id)?,
        machine_id: id(&scope.machine_id)?,
        profile_generation: id(&scope.profile_generation)?,
        peer_instance_id: id(&scope.peer_instance_id)?,
        scope_id: id(&scope.scope_id)?,
    };
    let physical = id(&scope.connection_id)?;
    if realm.runtime_id != expected.runtime_id
        || realm.machine_id != expected.machine_id
        || realm.profile_generation != expected.profile_generation
        || realm.peer_instance_id != expected.link.peer_instance_id
        || physical != expected.link.physical_connection_id
    {
        return Err(Error::MachineChanged);
    }
    let known = &sodashitsu_machines::control::CAPABILITIES;
    let mut next = 0;
    if scope.capabilities.len() > known.len() {
        return Err(Error::Protocol);
    }
    for cap in &scope.capabilities {
        let position = known
            .iter()
            .position(|known| *known == cap)
            .ok_or(Error::Protocol)?;
        if position < next {
            return Err(Error::Protocol);
        }
        next = position + 1;
    }
    let caps: HashSet<&str> = scope.capabilities.iter().map(String::as_str).collect();
    let capabilities = RemoteCapabilities {
        workspace: caps.contains("workspace-v1"),
        terminal: caps.contains("terminal-v1"),
        git_read: caps.contains(sodashitsu_machines::control::GIT_READ_CAPABILITY),
        dropped_file: caps.contains(sodashitsu_machines::control::DROPPED_FILE_UPLOAD_CAPABILITY),
    };
    if !capabilities.workspace || !capabilities.terminal {
        return Err(Error::RemoteUnsupported);
    }
    Ok(RemoteBinding {
        realm,
        route: MachineRoute::new(realm.scope_id, physical)?,
        capabilities,
    })
}

impl Endpoint {
    pub(crate) fn supports_machine_selection(&self) -> bool {
        self.local.is_some() && self.remote.is_none()
    }

    pub(crate) fn scoped(mut self, binding: RemoteBinding) -> Result<Self, Error> {
        let socket = self.local.take().ok_or(Error::RemoteUnsupported)?;
        if self.remote.is_some()
            || !binding.capabilities.workspace
            || !binding.capabilities.terminal
        {
            return Err(Error::RemoteUnsupported);
        }
        if binding.realm.scope_id != binding.route.scope_id
            || binding.realm.runtime_id.is_nil()
            || binding.realm.machine_id.is_nil()
            || binding.realm.profile_generation.is_nil()
            || binding.realm.peer_instance_id.is_nil()
            || binding.route.scope_id.is_nil()
            || binding.route.physical_connection_id.is_nil()
        {
            return Err(Error::MachineChanged);
        }
        self.remote = Some((socket, binding));
        Ok(self)
    }
    pub(crate) async fn machine_catalog(&self, session: &str) -> Result<MachineCatalog, Error> {
        if self.local.is_none() || self.remote.is_some() {
            return Err(Error::RemoteUnsupported);
        }
        loopback::validate_session(session)?;
        let request = self
            .request("/api/v1/machines", session)
            .body(Full::new(Bytes::new()))
            .map_err(|_| Error::Protocol)?;
        let bytes = self.owned_http(request, 128 * 1024).await?;
        parse_catalog(&bytes)
    }

    pub(crate) async fn open_machine(
        &self,
        session: &str,
        expected: OnlineMachine,
    ) -> Result<RemoteBinding, Error> {
        if self.local.is_none() || self.remote.is_some() {
            return Err(Error::RemoteUnsupported);
        }
        let request = self.local_json_post("/api/v1/machines/open", session, &json!({"machine_id":expected.machine_id,"expected_generation":expected.profile_generation}))?;
        let bytes = self.owned_http(request, 4096).await?;
        parse_scope(&bytes, expected)
    }

    pub(super) async fn owned_http(
        &self,
        request: Request<Full<Bytes>>,
        limit: usize,
    ) -> Result<Vec<u8>, Error> {
        timeout(OPEN_DEADLINE, async {
            let socket = if let Some((local, _)) = self.remote {
                Box::new(local.http().await?) as Box<dyn SocketIo>
            } else {
                self.connect_http().await?
            };
            owned_exchange(socket, request, limit).await
        })
        .await
        .map_err(|_| Error::Transport)?
    }
}

async fn owned_exchange(
    socket: Box<dyn SocketIo>,
    request: Request<Full<Bytes>>,
    limit: usize,
) -> Result<Vec<u8>, Error> {
    let (mut sender, connection) = http1::handshake(TokioIo::new(socket))
        .await
        .map_err(|_| Error::Transport)?;
    let exchange = async {
        let response = sender
            .send_request(request)
            .await
            .map_err(|_| Error::Transport)?;
        match response.status() {
            StatusCode::OK => (),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(Error::Unauthorized),
            StatusCode::CONFLICT => return Err(Error::MachineChanged),
            StatusCode::SERVICE_UNAVAILABLE => return Err(Error::MachineUnavailable),
            StatusCode::NOT_FOUND => return Err(Error::PaneUnavailable),
            _ => return Err(Error::Protocol),
        }
        let mut body = response.into_body();
        let mut bytes = Vec::new();
        while let Some(frame) = body.frame().await {
            let frame = frame.map_err(|_| Error::Transport)?;
            let data = frame.into_data().map_err(|_| Error::Protocol)?;
            if bytes.len() + data.len() > limit {
                return Err(Error::Protocol);
            }
            bytes.extend_from_slice(&data);
        }
        Ok(bytes)
    };
    tokio::pin!(exchange);
    tokio::select! {
        biased;
        result = &mut exchange => result,
        result = connection => { result.map_err(|_| Error::Transport)?; exchange.await }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn expected() -> OnlineMachine {
        OnlineMachine {
            runtime_id: Uuid::from_u128(1),
            machine_id: Uuid::from_u128(2),
            profile_generation: Uuid::from_u128(3),
            link: MachineLink {
                peer_instance_id: Uuid::from_u128(4),
                physical_connection_id: Uuid::from_u128(5),
            },
        }
    }
    fn scope_json(expected: OnlineMachine) -> serde_json::Value {
        json!({"runtime_id":expected.runtime_id, "machine_id":expected.machine_id, "profile_generation":expected.profile_generation, "peer_instance_id":expected.link.peer_instance_id, "connection_id":expected.link.physical_connection_id, "scope_id":Uuid::from_u128(6), "capabilities":["workspace-v1", "terminal-v1"]})
    }
    #[test]
    fn scope_rejects_each_changed_identity_and_invalid_capabilities() {
        let expected = expected();
        let valid = scope_json(expected);
        assert!(
            !parse_scope(valid.to_string().as_bytes(), expected)
                .unwrap()
                .capabilities
                .git_read
        );
        let mut with_git = valid.clone();
        with_git["capabilities"] = json!(["workspace-v1", "terminal-v1", "git-read-v1"]);
        assert!(
            parse_scope(with_git.to_string().as_bytes(), expected)
                .unwrap()
                .capabilities
                .git_read
        );
        for field in [
            "runtime_id",
            "machine_id",
            "profile_generation",
            "peer_instance_id",
            "connection_id",
        ] {
            let mut changed = valid.clone();
            changed[field] = json!(Uuid::from_u128(99));
            assert!(matches!(
                parse_scope(changed.to_string().as_bytes(), expected),
                Err(Error::MachineChanged)
            ));
        }
        let mut changed = valid.clone();
        changed["capabilities"] = json!(["workspace-v1"]);
        assert!(matches!(
            parse_scope(changed.to_string().as_bytes(), expected),
            Err(Error::RemoteUnsupported)
        ));
        changed["capabilities"] = json!(["workspace-v1", "workspace-v1"]);
        assert!(matches!(
            parse_scope(changed.to_string().as_bytes(), expected),
            Err(Error::Protocol)
        ));
    }
    #[test]
    fn catalog_rejects_duplicate_rows_and_noncanonical_ids() {
        let e = expected();
        let row = json!({"id":e.machine_id,"label":"x","target":"private","remote_state_dir":"private","enabled":true,"profile_generation":e.profile_generation,"status":"online","peer_instance_id":e.link.peer_instance_id,"connection_id":e.link.physical_connection_id,"error":null,"last_response_ms":null});
        let mut catalog = json!({"runtime_id":e.runtime_id,"revision":Uuid::from_u128(8),"machines":[row.clone(), row]});
        assert!(matches!(
            parse_catalog(catalog.to_string().as_bytes()),
            Err(Error::Protocol)
        ));
        catalog["machines"] = json!([]);
        catalog["runtime_id"] = json!(Uuid::nil());
        assert!(matches!(
            parse_catalog(catalog.to_string().as_bytes()),
            Err(Error::Protocol)
        ));
    }
    #[tokio::test]
    async fn owned_http_body_limit_and_cancel_drop_the_unix_stream() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        async fn request_from(peer: &mut tokio::net::UnixStream) {
            let mut bytes = Vec::new();
            while !bytes.ends_with(b"\r\n\r\n") {
                bytes.push(peer.read_u8().await.unwrap());
            }
        }
        let request = || Request::get("/").body(Full::new(Bytes::new())).unwrap();
        let (client, mut peer) = tokio::net::UnixStream::pair().unwrap();
        let mut operation = Box::pin(owned_exchange(Box::new(client), request(), 4));
        tokio::select! { result = &mut operation => panic!("unexpected {result:?}"), _ = request_from(&mut peer) => () }
        peer.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\n\r\na")
            .await
            .unwrap();
        tokio::select! { result = &mut operation => panic!("unexpected {result:?}"), _ = tokio::task::yield_now() => () }
        drop(operation);
        // Dropping a socket with an unread response can close it with EOF or reset.
        assert!(matches!(
            timeout(Duration::from_secs(1), peer.read_u8())
                .await
                .unwrap()
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset
        ));
        let (client, mut peer) = tokio::net::UnixStream::pair().unwrap();
        let mut operation = Box::pin(owned_exchange(Box::new(client), request(), 4));
        tokio::select! { result = &mut operation => panic!("unexpected {result:?}"), _ = request_from(&mut peer) => () }
        peer.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\n12345")
            .await
            .unwrap();
        assert_eq!(operation.await, Err(Error::Protocol));
    }
    #[tokio::test]
    async fn remote_legacy_http_rejects_before_connecting_to_a() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let scope = sodashitsu_protocol::local_tui::Scope {
            instance: Uuid::from_u128(1),
            device: 1,
            inode: 1,
        };
        let local = LocalSocket::new(scope, 0);
        let mut endpoint = Endpoint::local(address, local).unwrap();
        let e = expected();
        let binding = parse_scope(scope_json(e).to_string().as_bytes(), e).unwrap();
        endpoint = endpoint.scoped(binding).unwrap();
        assert!(matches!(
            endpoint.connect_http().await,
            Err(Error::RemoteUnsupported)
        ));
        assert!(
            timeout(Duration::from_millis(50), listener.accept())
                .await
                .is_err()
        );
    }

    #[test]
    fn only_enabled_online_rows_produce_expected_physical_binding() {
        let link = MachineLink {
            peer_instance_id: Uuid::from_u128(4),
            physical_connection_id: Uuid::from_u128(5),
        };
        let mut catalog = MachineCatalog {
            runtime_id: Uuid::from_u128(1),
            revision: Uuid::from_u128(2),
            rows: vec![MachineRow {
                machine_id: Uuid::from_u128(3),
                label: "remote".into(),
                enabled: true,
                status: MachineStatus::Online,
                profile_generation: Uuid::from_u128(6),
                link: Some(link),
            }],
        };
        assert_eq!(catalog.online(Uuid::from_u128(3)).unwrap().link, link);
        catalog.rows[0].enabled = false;
        assert!(catalog.online(Uuid::from_u128(3)).is_none());
        catalog.rows[0].enabled = true;
        catalog.rows[0].status = MachineStatus::Backoff;
        assert!(catalog.online(Uuid::from_u128(3)).is_none());
    }
}
