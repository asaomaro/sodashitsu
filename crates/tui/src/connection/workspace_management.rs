//! Conservative classification of the private workspace management route.
use super::*;
use sodashitsu_protocol::local_tui::{
    MANAGE_WORKSPACE_BODY_BYTES, MANAGE_WORKSPACE_PATH, TabManagementRejection,
    WorkspaceManagementAction as Action, WorkspaceManagementReply as Reply,
    WorkspaceManagementRequest as Request, WorkspaceManagementResult as ResultValue,
};

pub(crate) enum Outcome {
    Success(ResultValue),
    Rejected(TabManagementRejection),
    AdmissionRejected(StatusCode),
    Unknown,
}

fn valid_path(value: &str) -> bool {
    value.len() <= 4096 && !value.contains('\0') && std::path::Path::new(value).is_absolute()
}

fn classify(status: StatusCode, bytes: &[u8], action: &Action) -> Outcome {
    let Ok(reply) = serde_json::from_slice::<Reply>(bytes) else {
        return match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::PAYLOAD_TOO_LARGE => {
                Outcome::AdmissionRejected(status)
            }
            _ => Outcome::Unknown,
        };
    };
    match reply {
        Reply::Ok { result } if status == StatusCode::OK => {
            let valid = match (&result, action) {
                (
                    ResultValue::Context {
                        label,
                        cwd,
                        shell,
                        tab_count,
                        pane_count,
                        ..
                    },
                    Action::Inspect {},
                ) => {
                    label.len() <= sodashitsu_domain::MAX_TEXT_BYTES
                        && !label.contains('\0')
                        && (match (cwd, shell) {
                            (None, None) => true,
                            (Some(cwd), Some(shell)) => valid_path(cwd) && valid_path(shell),
                            _ => false,
                        })
                        && *tab_count > 0
                        && *tab_count <= *pane_count
                        && *pane_count <= sodashitsu_domain::MAX_PANES
                }
                (
                    ResultValue::Added {
                        workspace_id,
                        tab_id,
                        selected,
                        ..
                    },
                    Action::Add { .. },
                ) => {
                    !workspace_id.is_nil()
                        && !tab_id.is_nil()
                        && !selected.pane_id.is_nil()
                        && !selected.run_id.is_nil()
                }
                (ResultValue::Renamed {}, Action::Rename { .. }) => true,
                (ResultValue::Closed { focus, .. }, Action::Close { .. }) => {
                    focus.as_ref().is_none_or(|f| {
                        !f.workspace_id.is_nil() && !f.tab_id.is_nil() && !f.pane_id.is_nil()
                    })
                }
                _ => false,
            };
            if valid {
                Outcome::Success(result)
            } else {
                Outcome::Unknown
            }
        }
        Reply::Rejected { code } => {
            let expected = match code {
                TabManagementRejection::InvalidInput => StatusCode::BAD_REQUEST,
                TabManagementRejection::Unauthorized => StatusCode::UNAUTHORIZED,
                TabManagementRejection::TargetChanged => StatusCode::CONFLICT,
                TabManagementRejection::Busy => StatusCode::TOO_MANY_REQUESTS,
                TabManagementRejection::SpawnFailed => StatusCode::SERVICE_UNAVAILABLE,
            };
            if status == expected {
                Outcome::Rejected(code)
            } else {
                Outcome::Unknown
            }
        }
        _ => Outcome::Unknown,
    }
}

impl Endpoint {
    pub(crate) async fn manage_workspace(
        &self,
        session: &str,
        connection: Uuid,
        request: &Request,
    ) -> Result<Outcome, Error> {
        if serde_json::to_vec(request)
            .map_err(|_| Error::Protocol)?
            .len()
            > MANAGE_WORKSPACE_BODY_BYTES
        {
            return Err(Error::Protocol);
        }
        let mut http = self.local_json_post(MANAGE_WORKSPACE_PATH, session, request)?;
        http.headers_mut().insert(
            "soda-connection-id",
            connection
                .to_string()
                .parse()
                .map_err(|_| Error::Protocol)?,
        );
        let response = match timeout(OPEN_DEADLINE, self.send(http)).await {
            Ok(Ok(r)) => r,
            _ => return Ok(Outcome::Unknown),
        };
        let status = response.status();
        let bytes = match timeout(
            OPEN_DEADLINE,
            bounded_body_with_limit(response, PRIVATE_MANAGEMENT_BYTES),
        )
        .await
        {
            Ok(Ok(b)) => b,
            _ => return Ok(Outcome::Unknown),
        };
        Ok(classify(status, &bytes, &request.action))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gateway_timeout_is_unknown_after_possible_admission() {
        assert!(
            matches!(
                classify(StatusCode::GATEWAY_TIMEOUT, b"", &Action::Inspect {}),
                Outcome::Unknown
            ),
            "504 can occur after the actor accepted the job"
        );
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn private_workspace_response_limit_is_larger_than_status_limit() {
        use sodashitsu_protocol::local_tui::{
            ACCEPTED, REQUEST_BYTES, Scope, TabFocus, socket_name,
        };
        use std::os::linux::net::SocketAddrExt;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let scope = Scope {
            instance: Uuid::new_v4(),
            device: 91,
            inode: 17,
        };
        let (peer, _) = tokio::net::UnixStream::pair().unwrap();
        let uid = peer.peer_cred().unwrap().uid();
        let address =
            std::os::unix::net::SocketAddr::from_abstract_name(socket_name(scope.instance))
                .unwrap();
        let listener = tokio::net::UnixListener::bind_addr(&address.into()).unwrap();
        let local = sodashitsu_management_client::local_tui::LocalSocket::new(scope, uid);
        let endpoint = Endpoint::local("127.0.0.1:1".parse().unwrap(), local).unwrap();
        let session = "Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X";
        let request = Request {
            focus: TabFocus {
                workspace_id: Uuid::new_v4(),
                tab_id: Uuid::new_v4(),
                pane_id: Uuid::new_v4(),
                layout_digest: [0; 32],
                runs: vec![],
                waiting_notice_id: None,
            },
            action: Action::Inspect {},
        };
        let server = tokio::spawn(async move {
            let context = format!(
                r#"{{"status":"ok","result":{{"op":"context","label":"{}","cwd":null,"shell":null,"tab_count":1,"pane_count":1,"last_workspace":true,"digest":{}}}}}"#,
                "a".repeat(9000),
                serde_json::to_string(&[0; 32]).unwrap()
            );
            // Keep the oversized private body valid JSON so this assertion
            // tests the reader limit, rather than merely a JSON parse failure.
            let oversized_private = format!(
                "{context}{}",
                " ".repeat(PRIVATE_MANAGEMENT_BYTES + 1 - context.len())
            );
            for body in [context, oversized_private, "x".repeat(STATUS_BYTES + 1)] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut preamble = [0; REQUEST_BYTES];
                stream.read_exact(&mut preamble).await.unwrap();
                stream.write_u8(ACCEPTED).await.unwrap();
                let mut headers = Vec::new();
                while !headers.ends_with(b"\r\n\r\n") {
                    headers.push(stream.read_u8().await.unwrap());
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
                let mut request_body = vec![0; length];
                stream.read_exact(&mut request_body).await.unwrap();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes()).await;
            }
        });
        assert!(
            matches!(
                endpoint
                    .manage_workspace(session, Uuid::new_v4(), &request)
                    .await
                    .unwrap(),
                Outcome::Success(_)
            ),
            "valid workspace context over 8 KiB must be accepted"
        );
        assert!(
            matches!(
                endpoint
                    .manage_workspace(session, Uuid::new_v4(), &request)
                    .await
                    .unwrap(),
                Outcome::Unknown
            ),
            "private response over 128 KiB must be rejected"
        );
        let http = endpoint
            .request("/status", session)
            .body(Full::new(Bytes::new()))
            .unwrap();
        let response = endpoint.send(http).await.unwrap();
        assert!(
            matches!(bounded_body(response).await, Err(Error::Protocol)),
            "ordinary response over 8 KiB must be rejected"
        );
        server.await.unwrap();
    }

    #[test]
    fn strict_context_and_result_classification() {
        let context = br#"{"status":"ok","result":{"op":"context","label":"","cwd":null,"shell":null,"tab_count":1,"pane_count":1,"last_workspace":true,"digest":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}}"#;
        assert!(matches!(
            classify(StatusCode::OK, context, &Action::Inspect {}),
            Outcome::Success(_)
        ));
        assert!(matches!(
            classify(StatusCode::CONFLICT, context, &Action::Inspect {}),
            Outcome::Unknown
        ));
        let base: serde_json::Value = serde_json::from_slice(context).unwrap();
        for (field, value) in [
            ("tab_count", serde_json::json!(2)),
            ("pane_count", serde_json::json!(65)),
            ("cwd", serde_json::json!("relative")),
            ("label", serde_json::json!("bad\u{0000}name")),
        ] {
            let mut bad = base.clone();
            bad["result"][field] = value;
            assert!(
                matches!(
                    classify(
                        StatusCode::OK,
                        &serde_json::to_vec(&bad).unwrap(),
                        &Action::Inspect {}
                    ),
                    Outcome::Unknown
                ),
                "{field}"
            );
        }
        let mut bad = base.clone();
        bad["result"]["cwd"] = serde_json::json!("/tmp");
        bad["result"]["shell"] = serde_json::json!("relative");
        assert!(matches!(
            classify(
                StatusCode::OK,
                &serde_json::to_vec(&bad).unwrap(),
                &Action::Inspect {}
            ),
            Outcome::Unknown
        ));
        assert!(matches!(
            classify(StatusCode::OK, context, &Action::Add { digest: [0; 32] }),
            Outcome::Unknown
        ));
        assert!(matches!(
            classify(
                StatusCode::OK,
                br#"{"status":"ok","result":{"op":"renamed","extra":1}}"#,
                &Action::Rename {
                    digest: [0; 32],
                    label: String::new()
                }
            ),
            Outcome::Unknown
        ));
    }
}
