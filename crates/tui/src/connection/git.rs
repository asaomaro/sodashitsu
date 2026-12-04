//! Authenticated, bounded Git observations. Dropping a future cancels its read.
use super::{Endpoint, Error};
use http_body_util::{BodyExt, Full};
use hyper::{StatusCode, body::Bytes, header};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    git_diff::CommitDiff,
    git_history::{History, REPLY_BYTES},
    json::{self as wire, Limits},
};
use sodashitsu_workspace_files::{
    FilePath, GitDiffMode, GitObjectId, Id,
    git_worktree::{Changes, WorktreeDiff},
};
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum GitError {
    Unavailable,
    Protocol,
    Rejected(String),
    TargetInvalidated(String),
}

fn parse(
    bytes: &[u8],
    workspace: Id,
    extra: Option<(&str, &str)>,
    depth: usize,
    nodes: usize,
) -> Result<Value, GitError> {
    let mut value = wire::parse(
        bytes,
        Limits {
            input_bytes: REPLY_BYTES,
            output_bytes: REPLY_BYTES,
            max_depth: depth,
            max_nodes: nodes,
        },
    )
    .map_err(|_| GitError::Protocol)?;
    let map = value.as_object_mut().ok_or(GitError::Protocol)?;
    if map.remove("version") != Some(json!(1))
        || map.remove("workspace_id") != Some(json!(workspace))
    {
        return Err(GitError::Protocol);
    }
    if let Some((key, expected)) = extra {
        if map.remove(key) != Some(json!(expected)) {
            return Err(GitError::Protocol);
        }
    }
    Ok(value)
}
fn rejection(status: StatusCode, bytes: &[u8], remote: bool) -> Result<GitError, GitError> {
    let v = wire::parse(
        bytes,
        Limits {
            input_bytes: 16384,
            output_bytes: 16384,
            max_depth: 3,
            max_nodes: 16,
        },
    )
    .map_err(|_| GitError::Protocol)?;
    let map = v
        .as_object()
        .filter(|v| v.len() == 1)
        .ok_or(GitError::Protocol)?;
    let e = map
        .get("error")
        .and_then(Value::as_object)
        .filter(|v| v.len() == 1)
        .ok_or(GitError::Protocol)?;
    let code = e
        .get("code")
        .and_then(Value::as_str)
        .ok_or(GitError::Protocol)?;
    let allowed = match status.as_u16() {
        400 => &["file_invalid"][..],
        401 => &["authentication_required"],
        403 => &["origin_or_host_rejected"],
        404 => &["file_not_found", "not_found"],
        405 => &["method_not_allowed"],
        409 => &[
            "file_stale",
            "file_changed",
            "file_unsupported",
            "git_path_not_file",
            "git_unsupported",
            "git_changed",
        ],
        413 => &["input_limit", "git_limit"],
        429 => &["file_busy"],
        503 => &[
            "file_cancelled",
            "file_io",
            "file_internal",
            "unavailable",
            "git_cancelled",
            "git_failed",
            "git_unavailable",
        ],
        504 => &["file_timeout", "deadline"],
        _ => &[],
    };
    let machine = remote
        && matches!(
            (status.as_u16(), code),
            (400, "machine_invalid")
                | (404, "machine_not_found")
                | (409, "machine_changed")
                | (429, "machine_busy")
                | (503, "machine_unavailable")
        );
    if !allowed.contains(&code) && !machine {
        return Err(GitError::Protocol);
    }
    if remote
        && matches!(
            code,
            "authentication_required" | "machine_changed" | "machine_not_found" | "file_stale"
        )
    {
        return Ok(GitError::TargetInvalidated(code.to_owned()));
    }
    if remote && code == "machine_unavailable" {
        return Ok(GitError::Unavailable);
    }
    Ok(GitError::Rejected(code.to_owned()))
}
fn same_git_run(
    expected: Option<sodashitsu_protocol::pane_invocation::Target>,
    current: Result<sodashitsu_protocol::pane_invocation::Target, Error>,
) -> Result<bool, Error> {
    match current {
        Ok(current) => Ok(Some(current) == expected),
        Err(Error::PaneUnavailable) => Ok(expected.is_none()),
        Err(error) => Err(error),
    }
}
#[derive(Clone, Copy)]
enum GitRoute {
    History,
    Changes,
    CommitDiff,
    WorktreeDiff,
    Status(uuid::Uuid),
}
impl GitRoute {
    fn path(self) -> String {
        match self {
            Self::History => "/api/v1/files/git-history".into(),
            Self::Changes => "/api/v1/files/git-status".into(),
            Self::CommitDiff => "/api/v1/files/git-commit-diff".into(),
            Self::WorktreeDiff => "/api/v1/files/git-worktree-diff".into(),
            Self::Status(pane) => format!("/api/v1/panes/{pane}/status"),
        }
    }
    fn is_status(self) -> bool {
        matches!(self, Self::Status(_))
    }
}
struct GitResponse {
    status: StatusCode,
    headers: hyper::HeaderMap,
    bytes: Vec<u8>,
}
impl Endpoint {
    pub(crate) fn git_supported(&self) -> bool {
        self.remote
            .map_or(true, |(_, binding)| binding.capabilities.git_read)
    }
    // The connection driver and body are owned by the caller's future. No spawned
    // task survives cancellation, including while the response body is arriving.
    async fn git_http(
        &self,
        session: &str,
        route: GitRoute,
        body: Option<Value>,
    ) -> Result<GitResponse, Error> {
        if !self.git_supported() {
            return Err(Error::RemoteUnsupported);
        }
        let path = route.path();
        let mut request = if let Some((_, binding)) = self.remote {
            self.request(
                &format!("/api/v1/machine-channels/{}{path}", binding.route.scope_id),
                session,
            )
            .header(
                "soda-machine-connection-id",
                binding.route.physical_connection_id.to_string(),
            )
        } else {
            self.request(&path, session)
        };
        let payload = if let Some(body) = body {
            request = request
                .method(hyper::Method::POST)
                .header(header::CONTENT_TYPE, "application/json");
            Bytes::from(body.to_string())
        } else {
            Bytes::new()
        };
        let request = request
            .body(Full::new(payload))
            .map_err(|_| Error::Protocol)?;
        let socket: Box<dyn super::SocketIo> = if let Some((local, _)) = self.remote {
            Box::new(local.http().await?)
        } else {
            self.connect_http().await?
        };
        let (mut sender, connection) = super::http1::handshake(super::TokioIo::new(socket))
            .await
            .map_err(|_| Error::Transport)?;
        let exchange = async {
            let response = sender
                .send_request(request)
                .await
                .map_err(|_| Error::Transport)?;
            let status = response.status();
            let headers = response.headers().clone();
            let limit = if route.is_status() {
                super::STATUS_BYTES
            } else if status == StatusCode::OK {
                REPLY_BYTES
            } else {
                16384
            };
            if let Some(length) = headers.get(header::CONTENT_LENGTH) {
                if length
                    .to_str()
                    .ok()
                    .and_then(|v| v.parse::<usize>().ok())
                    .is_none_or(|n| n > limit)
                {
                    return Err(Error::Protocol);
                }
            }
            let mut body = response.into_body();
            let mut bytes = Vec::new();
            while let Some(frame) = body.frame().await {
                let data = frame
                    .map_err(|_| Error::Transport)?
                    .into_data()
                    .map_err(|_| Error::Protocol)?;
                if bytes.len().saturating_add(data.len()) > limit {
                    return Err(Error::Protocol);
                }
                bytes.extend_from_slice(&data);
            }
            Ok(GitResponse {
                status,
                headers,
                bytes,
            })
        };
        tokio::pin!(exchange);
        tokio::select! { biased; result = &mut exchange => result, result = connection => { result.map_err(|_| Error::Transport)?; exchange.await } }
    }
    async fn current_git_run(
        &self,
        pane: uuid::Uuid,
        session: &str,
    ) -> Result<super::Target, Error> {
        let response = self.git_http(session, GitRoute::Status(pane), None).await?;
        match response.status {
            StatusCode::OK => {
                if response
                    .headers
                    .get(header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.split(';').next())
                    != Some("application/json")
                {
                    return Err(Error::Protocol);
                }
                super::parse_status(&response.bytes, pane)
            }
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(Error::Unauthorized),
            StatusCode::NOT_FOUND => Err(Error::TabUnavailable),
            _ => Err(Error::Protocol),
        }
    }
    pub(crate) async fn verify_git_run(
        &self,
        session: &str,
        pane: uuid::Uuid,
        expected: Option<super::Target>,
    ) -> Result<bool, Error> {
        let current =
            tokio::time::timeout(Duration::from_secs(12), self.current_git_run(pane, session))
                .await
                .map_err(|_| Error::Transport)?;
        same_git_run(expected, current)
    }
    async fn git_read(
        &self,
        session: &str,
        route: GitRoute,
        body: Value,
    ) -> Result<Vec<u8>, GitError> {
        if !self.git_supported() {
            return Err(GitError::Unavailable);
        }
        let result = tokio::time::timeout(
            Duration::from_secs(12),
            self.git_http(session, route, Some(body)),
        )
        .await
        .map_err(|_| GitError::Unavailable)?
        .map_err(|e| match e {
            Error::Protocol => GitError::Protocol,
            _ => GitError::Unavailable,
        })?;
        if result
            .headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            != Some("application/json")
        {
            return Err(GitError::Protocol);
        }
        if result.status != StatusCode::OK {
            return Err(rejection(
                result.status,
                &result.bytes,
                self.remote.is_some(),
            )?);
        }
        Ok(result.bytes)
    }
    pub(crate) async fn git_history(
        &self,
        session: &str,
        workspace: Id,
    ) -> Result<History, GitError> {
        let b = self
            .git_read(
                session,
                GitRoute::History,
                json!({"workspace_id":workspace}),
            )
            .await?;
        History::from_value(&parse(&b, workspace, None, 6, 65536)?).map_err(|_| GitError::Protocol)
    }
    pub(crate) async fn git_changes(
        &self,
        session: &str,
        workspace: Id,
    ) -> Result<Changes, GitError> {
        let b = self
            .git_read(
                session,
                GitRoute::Changes,
                json!({"workspace_id":workspace}),
            )
            .await?;
        Changes::from_value(&parse(&b, workspace, None, 4, 6016)?).map_err(|_| GitError::Protocol)
    }
    pub(crate) async fn git_commit_diff(
        &self,
        session: &str,
        workspace: Id,
        commit: &GitObjectId,
        path: Option<&FilePath>,
    ) -> Result<CommitDiff, GitError> {
        let b = self
            .git_read(
                session,
                GitRoute::CommitDiff,
                json!({"workspace_id":workspace,"commit_id":commit,"path":path}),
            )
            .await?;
        CommitDiff::from_value(&parse(
            &b,
            workspace,
            Some(("commit_id", commit.as_str())),
            3,
            16,
        )?)
        .map_err(|_| GitError::Protocol)
    }
    pub(crate) async fn git_worktree_diff(
        &self,
        session: &str,
        workspace: Id,
        mode: GitDiffMode,
        path: Option<&FilePath>,
    ) -> Result<WorktreeDiff, GitError> {
        let b = self
            .git_read(
                session,
                GitRoute::WorktreeDiff,
                json!({"workspace_id":workspace,"mode":mode,"path":path}),
            )
            .await?;
        let name = match mode {
            GitDiffMode::Staged => "staged",
            GitDiffMode::Unstaged => "unstaged",
        };
        let result =
            WorktreeDiff::from_value(&parse(&b, workspace, Some(("mode", name)), 4, 6016)?)
                .map_err(|_| GitError::Protocol)?;
        if !result.valid_for(mode, path) {
            return Err(GitError::Protocol);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn run_identity_and_unavailable_errors_fail_closed() {
        use super::*;
        use sodashitsu_protocol::pane_invocation::Target;
        let pane_id = uuid::Uuid::from_u128(1);
        let old = Target {
            pane_id,
            run_id: uuid::Uuid::from_u128(2),
        };
        let new = Target {
            pane_id,
            run_id: uuid::Uuid::from_u128(3),
        };
        assert!(same_git_run(Some(old), Ok(old)).unwrap());
        assert!(!same_git_run(Some(old), Ok(new)).unwrap());
        assert!(!same_git_run(Some(old), Err(Error::PaneUnavailable)).unwrap());
        assert!(same_git_run(None, Err(Error::PaneUnavailable)).unwrap());
        assert!(!same_git_run(None, Ok(new)).unwrap());
        assert!(same_git_run(None, Err(Error::Unauthorized)).is_err());
        assert!(same_git_run(None, Err(Error::Protocol)).is_err());
        assert!(same_git_run(None, Err(Error::TabUnavailable)).is_err());
        assert!(same_git_run(Some(old), Err(Error::Transport)).is_err());
    }

    use super::*;
    #[test]
    fn envelopes_and_payloads_are_correlated_and_bounded() {
        let workspace = Id::parse("0452ef55-ed70-4f22-9fd7-0c2b457f8f2e").unwrap();
        let commit = "a".repeat(40);
        let body=json!({"version":1,"workspace_id":workspace,"commit_id":commit,"status":"diff","patch":""}).to_string();
        let inner = parse(
            body.as_bytes(),
            workspace,
            Some(("commit_id", &commit)),
            3,
            16,
        )
        .unwrap();
        assert!(matches!(
            CommitDiff::from_value(&inner),
            Ok(CommitDiff::Diff(_))
        ));
        assert!(
            parse(
                body.as_bytes(),
                workspace,
                Some(("commit_id", &"b".repeat(40))),
                3,
                16
            )
            .is_err()
        );
        assert!(
            parse(
                body.replace("\"version\":1", "\"version\":2").as_bytes(),
                workspace,
                Some(("commit_id", &commit)),
                3,
                16
            )
            .is_err()
        );
        assert!(parse(br#"{"version":1,"version":1}"#, workspace, None, 6, 65536).is_err());
        assert!(parse(&vec![b' '; REPLY_BYTES + 1], workspace, None, 6, 65536).is_err());
        let changes=json!({"version":1,"workspace_id":workspace,"status":"changes","files":[{"path":"a","status":"D "},{"path":"a","status":"??"}]}).to_string();
        assert!(
            Changes::from_value(&parse(changes.as_bytes(), workspace, None, 4, 6016).unwrap())
                .is_ok()
        );
        let untracked =
            WorktreeDiff::from_value(&json!({"status":"untracked","patch":"text"})).unwrap();
        assert!(!untracked.valid_for(GitDiffMode::Staged, Some(&FilePath::parse("a").unwrap())));
        assert!(!untracked.valid_for(GitDiffMode::Unstaged, None));
    }
    fn scoped_fixture(git: bool) -> (Endpoint, tokio::net::UnixListener, uuid::Uuid, uuid::Uuid) {
        use sodashitsu_protocol::local_tui::{Scope, socket_name};
        use std::os::linux::net::SocketAddrExt;
        let scope = Scope {
            instance: uuid::Uuid::new_v4(),
            device: 91,
            inode: 17,
        };
        let (peer, _) = tokio::net::UnixStream::pair().unwrap();
        let uid = peer.peer_cred().unwrap().uid();
        let address =
            std::os::unix::net::SocketAddr::from_abstract_name(socket_name(scope.instance))
                .unwrap();
        let listener = tokio::net::UnixListener::bind_addr(&address.into()).unwrap();
        let scope_id = uuid::Uuid::new_v4();
        let physical = uuid::Uuid::new_v4();
        let binding = super::super::machine::RemoteBinding {
            realm: super::super::machine::MachineRealm {
                runtime_id: uuid::Uuid::new_v4(),
                machine_id: uuid::Uuid::new_v4(),
                profile_generation: uuid::Uuid::new_v4(),
                peer_instance_id: uuid::Uuid::new_v4(),
                scope_id,
            },
            route: sodashitsu_management_client::loopback::MachineRoute::new(scope_id, physical)
                .unwrap(),
            capabilities: super::super::machine::RemoteCapabilities {
                workspace: true,
                terminal: true,
                git_read: git,
                dropped_file: true,
            },
        };
        let local = sodashitsu_management_client::local_tui::LocalSocket::new(scope, uid);
        let endpoint = Endpoint::local("127.0.0.1:1".parse().unwrap(), local)
            .unwrap()
            .scoped(binding)
            .unwrap();
        (endpoint, listener, scope_id, physical)
    }
    async fn accept_request(
        listener: &tokio::net::UnixListener,
    ) -> (tokio::net::UnixStream, String, Vec<u8>) {
        use sodashitsu_protocol::local_tui::{ACCEPTED, Operation, REQUEST_BYTES, Request};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut preamble = [0; REQUEST_BYTES];
        stream.read_exact(&mut preamble).await.unwrap();
        assert_eq!(
            Request::decode(&preamble).unwrap().operation,
            Operation::Http
        );
        stream.write_u8(ACCEPTED).await.unwrap();
        let mut headers = Vec::new();
        while !headers.ends_with(b"\r\n\r\n") {
            headers.push(stream.read_u8().await.unwrap());
            assert!(headers.len() < 16384);
        }
        let headers = String::from_utf8(headers).unwrap();
        let length = headers
            .lines()
            .find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length:")
                    .and_then(|v| v.trim().parse::<usize>().ok())
            })
            .unwrap_or(0);
        let mut body = vec![0; length];
        stream.read_exact(&mut body).await.unwrap();
        (stream, headers, body)
    }
    async fn respond(stream: &mut tokio::net::UnixStream, status: &str, body: &str) {
        use tokio::io::AsyncWriteExt;
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).await.unwrap();
    }
    #[tokio::test]
    async fn unsupported_remote_starts_no_git_or_status_or_project_connection() {
        let (endpoint, listener, _, _) = scoped_fixture(false);
        let workspace = Id::parse("0452ef55-ed70-4f22-9fd7-0c2b457f8f2e").unwrap();
        assert!(!endpoint.git_supported());
        assert!(matches!(
            endpoint.git_history("s", workspace).await,
            Err(GitError::Unavailable)
        ));
        assert!(matches!(
            endpoint.current_git_run(uuid::Uuid::new_v4(), "s").await,
            Err(Error::RemoteUnsupported)
        ));
        assert!(matches!(
            endpoint.git_project("s", uuid::Uuid::new_v4()).await,
            Err(Error::RemoteUnsupported)
        ));
        assert!(
            tokio::time::timeout(Duration::from_millis(50), listener.accept())
                .await
                .is_err()
        );
    }
    #[tokio::test]
    async fn scoped_git_routes_pin_physical_connection_and_keep_body() {
        let (endpoint, listener, scope, physical) = scoped_fixture(true);
        let pane = uuid::Uuid::new_v4();
        let routes = [
            GitRoute::History,
            GitRoute::Changes,
            GitRoute::CommitDiff,
            GitRoute::WorktreeDiff,
            GitRoute::Status(pane),
        ];
        let server = async {
            for route in routes {
                let (mut stream, headers, body) = accept_request(&listener).await;
                let expected = format!("/api/v1/machine-channels/{scope}{}", route.path());
                assert!(headers.starts_with(&format!(
                    "{} {expected} HTTP/1.1\r\n",
                    if route.is_status() { "GET" } else { "POST" }
                )));
                let lower = headers.to_ascii_lowercase();
                assert_eq!(
                    lower
                        .lines()
                        .filter(|line| line.starts_with("soda-machine-connection-id:"))
                        .count(),
                    1
                );
                assert!(lower.contains(&format!("soda-machine-connection-id: {physical}")));
                if route.is_status() {
                    assert!(body.is_empty());
                } else {
                    assert_eq!(
                        serde_json::from_slice::<Value>(&body).unwrap(),
                        json!({"workspace_id":"example"})
                    );
                }
                respond(&mut stream, "200 OK", r#"{"ok":true}"#).await;
            }
        };
        let client = async {
            for route in routes {
                let body = (!route.is_status()).then(|| json!({"workspace_id":"example"}));
                let response = endpoint.git_http("s", route, body).await.unwrap();
                assert_eq!(response.status, StatusCode::OK);
                assert_eq!(response.bytes, br#"{"ok":true}"#);
            }
        };
        tokio::time::timeout(Duration::from_secs(3), async {
            tokio::join!(server, client)
        })
        .await
        .unwrap();
    }
    #[test]
    fn scoped_errors_distinguish_confirmed_loss_from_unavailable() {
        let body = |code: &str| json!({"error":{"code":code}}).to_string().into_bytes();
        for (status, code) in [
            (StatusCode::UNAUTHORIZED, "authentication_required"),
            (StatusCode::CONFLICT, "machine_changed"),
            (StatusCode::NOT_FOUND, "machine_not_found"),
            (StatusCode::CONFLICT, "file_stale"),
        ] {
            assert_eq!(
                rejection(status, &body(code), true),
                Ok(GitError::TargetInvalidated(code.into()))
            );
        }
        assert_eq!(
            rejection(
                StatusCode::SERVICE_UNAVAILABLE,
                &body("machine_unavailable"),
                true
            ),
            Ok(GitError::Unavailable)
        );
        assert_eq!(
            rejection(StatusCode::CONFLICT, &body("git_changed"), true),
            Ok(GitError::Rejected("git_changed".into()))
        );
        assert_eq!(
            rejection(StatusCode::CONFLICT, &body("file_stale"), false),
            Ok(GitError::Rejected("file_stale".into()))
        );
        assert_eq!(
            rejection(StatusCode::OK, &body("machine_changed"), true),
            Err(GitError::Protocol)
        );
        assert_eq!(
            rejection(StatusCode::CONFLICT, &body("machine_unavailable"), true),
            Err(GitError::Protocol)
        );
    }
    #[tokio::test]
    async fn status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (endpoint, listener, _, _) = scoped_fixture(true);
        let pane = uuid::Uuid::new_v4();
        let server = async {
            let (mut stream, _, _) = accept_request(&listener).await;
            respond(
                &mut stream,
                "404 Not Found",
                r#"{"error":{"code":"not_found"}}"#,
            )
            .await;
        };
        let client = async {
            assert_eq!(
                endpoint.verify_git_run("s", pane, None).await,
                Err(Error::TabUnavailable)
            );
        };
        tokio::join!(server, client);
        let server = async {
            let (mut stream, _, _) = accept_request(&listener).await;
            let body=json!({"pane_id":pane,"run_id":null,"status":"not_running","pid":null,"exit":null,"terminal":null,"error":null}).to_string();
            respond(&mut stream, "200 OK", &body).await;
        };
        let client = async {
            assert_eq!(endpoint.verify_git_run("s", pane, None).await, Ok(true));
        };
        tokio::join!(server, client);
        let mut operation = Box::pin(endpoint.git_http("s", GitRoute::History, Some(json!({}))));
        let (mut stream, _, _) = tokio::select! { result=&mut operation=>panic!("unexpected {}",result.is_ok()), request=accept_request(&listener)=>request };
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 100\r\n\r\na").await.unwrap();
        tokio::select! { result=&mut operation=>panic!("unexpected {}",result.is_ok()), _=tokio::task::yield_now()=>() }
        drop(operation);
        let mut byte = [0];
        let result = tokio::time::timeout(Duration::from_secs(1), stream.read(&mut byte))
            .await
            .unwrap();
        assert!(matches!(result, Ok(0) | Err(_)));
    }
    #[tokio::test]
    async fn four_public_git_reads_send_scoped_correlated_bodies() {
        let (endpoint, listener, scope, physical) = scoped_fixture(true);
        let workspace = Id::parse("0452ef55-ed70-4f22-9fd7-0c2b457f8f2e").unwrap();
        let hash = "a".repeat(40);
        let commit = GitObjectId::parse(&hash).unwrap();
        let path = FilePath::parse("part/a.txt").unwrap();
        let server = async {
            let replies = [
                (
                    "git-history",
                    json!({"workspace_id":workspace}),
                    json!({"version":1,"workspace_id":workspace,"status":"history","commits":[],"truncated":false}),
                ),
                (
                    "git-status",
                    json!({"workspace_id":workspace}),
                    json!({"version":1,"workspace_id":workspace,"status":"changes","files":[]}),
                ),
                (
                    "git-commit-diff",
                    json!({"workspace_id":workspace,"commit_id":hash,"path":"part/a.txt"}),
                    json!({"version":1,"workspace_id":workspace,"commit_id":hash,"status":"diff","patch":""}),
                ),
                (
                    "git-worktree-diff",
                    json!({"workspace_id":workspace,"mode":"unstaged","path":"part/a.txt"}),
                    json!({"version":1,"workspace_id":workspace,"mode":"unstaged","status":"diff","patch":""}),
                ),
            ];
            for (path, expected, reply) in replies {
                let (mut stream, headers, body) = accept_request(&listener).await;
                assert!(headers.starts_with(&format!(
                    "POST /api/v1/machine-channels/{scope}/api/v1/files/{path} HTTP/1.1\r\n"
                )));
                assert!(
                    headers
                        .to_ascii_lowercase()
                        .contains(&format!("soda-machine-connection-id: {physical}"))
                );
                assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), expected);
                respond(&mut stream, "200 OK", &reply.to_string()).await;
            }
        };
        let client = async {
            assert!(endpoint.git_history("s", workspace).await.is_ok());
            assert!(endpoint.git_changes("s", workspace).await.is_ok());
            assert!(
                endpoint
                    .git_commit_diff("s", workspace, &commit, Some(&path))
                    .await
                    .is_ok()
            );
            assert!(
                endpoint
                    .git_worktree_diff("s", workspace, GitDiffMode::Unstaged, Some(&path))
                    .await
                    .is_ok()
            );
        };
        tokio::time::timeout(Duration::from_secs(3), async {
            tokio::join!(server, client)
        })
        .await
        .unwrap();
    }
    #[tokio::test]
    async fn post_rejects_invalid_content_type_and_declared_oversize() {
        use tokio::io::AsyncWriteExt;
        let (endpoint, listener, _, _) = scoped_fixture(true);
        let workspace = Id::parse("0452ef55-ed70-4f22-9fd7-0c2b457f8f2e").unwrap();
        let server = async {
            let (mut stream, _, _) = accept_request(&listener).await;
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\n\r\n{}",
                )
                .await
                .unwrap();
            let (mut stream, _, _) = accept_request(&listener).await;
            stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",REPLY_BYTES+1).as_bytes()).await.unwrap();
        };
        let client = async {
            assert!(matches!(
                endpoint.git_history("s", workspace).await,
                Err(GitError::Protocol)
            ));
            assert!(matches!(
                endpoint.git_history("s", workspace).await,
                Err(GitError::Protocol)
            ));
        };
        tokio::time::timeout(Duration::from_secs(3), async {
            tokio::join!(server, client)
        })
        .await
        .unwrap();
    }
    #[tokio::test]
    async fn scoped_post_preserves_error_codes_and_bounds_streamed_body() {
        use tokio::io::AsyncWriteExt;
        let (endpoint, listener, _, _) = scoped_fixture(true);
        let workspace = Id::parse("0452ef55-ed70-4f22-9fd7-0c2b457f8f2e").unwrap();
        let server = async {
            for (status, code) in [
                ("409 Conflict", "machine_changed"),
                ("503 Service Unavailable", "machine_unavailable"),
                ("409 Conflict", "git_changed"),
            ] {
                let (mut stream, _, _) = accept_request(&listener).await;
                respond(
                    &mut stream,
                    status,
                    &json!({"error":{"code":code}}).to_string(),
                )
                .await;
            }
            let (mut stream, _, _) = accept_request(&listener).await;
            let payload = "x".repeat(16385);
            let head = format!(
                "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n",
                payload.len()
            );
            stream.write_all(head.as_bytes()).await.unwrap();
            stream.write_all(payload.as_bytes()).await.unwrap();
            let _ = stream.write_all(b"\r\n0\r\n\r\n").await;
        };
        let client = async {
            assert!(
                matches!(endpoint.git_history("s",workspace).await,Err(GitError::TargetInvalidated(code)) if code=="machine_changed")
            );
            assert!(matches!(
                endpoint.git_history("s", workspace).await,
                Err(GitError::Unavailable)
            ));
            assert!(
                matches!(endpoint.git_history("s",workspace).await,Err(GitError::Rejected(code)) if code=="git_changed")
            );
            assert!(matches!(
                endpoint.git_history("s", workspace).await,
                Err(GitError::Protocol)
            ));
        };
        tokio::time::timeout(Duration::from_secs(3), async {
            tokio::join!(server, client)
        })
        .await
        .unwrap();
    }
    #[tokio::test]
    async fn scoped_status_checks_run_and_pane_identity() {
        let (endpoint, listener, _, _) = scoped_fixture(true);
        let pane = uuid::Uuid::new_v4();
        let run = uuid::Uuid::new_v4();
        let other = uuid::Uuid::new_v4();
        let target = super::super::Target {
            pane_id: pane,
            run_id: run,
        };
        let server = async {
            for (id, run_id) in [(pane, run), (pane, other), (other, run)] {
                let (mut stream, headers, _) = accept_request(&listener).await;
                assert!(headers.starts_with("GET /api/v1/machine-channels/"));
                let body=json!({"pane_id":id,"run_id":run_id,"status":"running","pid":123,"exit":null,"terminal":null,"error":null}).to_string();
                respond(&mut stream, "200 OK", &body).await;
            }
        };
        let client = async {
            assert_eq!(
                endpoint.verify_git_run("s", pane, Some(target)).await,
                Ok(true)
            );
            assert_eq!(
                endpoint.verify_git_run("s", pane, Some(target)).await,
                Ok(false)
            );
            assert_eq!(
                endpoint.verify_git_run("s", pane, Some(target)).await,
                Err(Error::Protocol)
            );
        };
        tokio::time::timeout(Duration::from_secs(3), async {
            tokio::join!(server, client)
        })
        .await
        .unwrap();
    }
}
