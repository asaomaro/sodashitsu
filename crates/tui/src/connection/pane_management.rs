//! Private pane management: strict one-shot response classification.
use super::*;
use sodashitsu_protocol::local_tui::{
    CloseImpact, MANAGE_PANE_BODY_BYTES, MANAGE_PANE_PATH, PaneManagementAction as Action,
    PaneManagementIntent as Intent, PaneManagementRejection as Rejection,
    PaneManagementReply as Reply, PaneManagementRequest as Request,
    PaneManagementResult as ResultValue, PaneWitness, TabFocus, TabManagementFocus, TabProof,
};
use std::collections::HashSet;

pub(crate) enum Outcome {
    Success(ResultValue),
    Rejected(Rejection),
    AdmissionRejected(StatusCode),
    Unknown,
}

fn valid_focus(f: &TabManagementFocus) -> bool {
    !f.workspace_id.is_nil() && !f.tab_id.is_nil() && !f.pane_id.is_nil()
}
fn same_focus(f: &TabManagementFocus, expected: &TabFocus) -> bool {
    (f.workspace_id, f.tab_id, f.pane_id)
        == (expected.workspace_id, expected.tab_id, expected.pane_id)
}
fn valid_proof(p: &TabProof) -> bool {
    let mut panes = HashSet::new();
    let mut runs = HashSet::new();
    !p.workspace_id.is_nil()
        && !p.tab_id.is_nil()
        && !p.selected_pane_id.is_nil()
        && p.runs.len() <= sodashitsu_domain::MAX_PANES
        && p.runs.iter().all(|r| {
            !r.pane_id.is_nil()
                && !r.run_id.is_nil()
                && panes.insert(r.pane_id)
                && runs.insert(r.run_id)
        })
        && (p.runs.is_empty() || panes.contains(&p.selected_pane_id))
}
fn valid_witness(w: &PaneWitness, focus: &TabFocus) -> bool {
    same_focus(&w.source, focus)
        && w.global_focus.as_ref().is_none_or(valid_focus)
        && w.destination.as_ref().is_none_or(valid_proof)
        && w.workspace_count <= sodashitsu_domain::MAX_PANES
        && !w.observed_scope_ids.is_empty()
        && w.observed_scope_ids.len() <= 2
        && w.observed_scope_ids.iter().all(|id| !id.is_nil())
        && w.observed_scope_ids
            .windows(2)
            .all(|pair| pair[0] < pair[1])
        && w.observed_scope_ids.contains(&focus.workspace_id)
        && w.destination
            .as_ref()
            .is_none_or(|p| w.observed_scope_ids.contains(&p.workspace_id))
}
fn matches_before(w: &PaneWitness, f: &TabFocus) -> bool {
    let Some(p) = &w.destination else {
        return false;
    };
    let mut actual: Vec<_> = p.runs.iter().map(|r| (r.pane_id, r.run_id)).collect();
    let mut expected: Vec<_> = f.runs.iter().map(|r| (r.pane_id, r.run_id)).collect();
    actual.sort_unstable();
    expected.sort_unstable();
    p.workspace_id == f.workspace_id
        && p.tab_id == f.tab_id
        && p.selected_pane_id == f.pane_id
        && p.layout_digest == f.layout_digest
        && actual == expected
}
fn valid_label(label: &Option<String>) -> bool {
    label
        .as_ref()
        .is_none_or(|s| s.len() <= sodashitsu_domain::MAX_TEXT_BYTES && !s.contains('\0'))
}
fn valid_close(impact: CloseImpact, after: &PaneWitness) -> bool {
    match impact {
        CloseImpact::LastWorkspace => after.workspace_count == 0 && after.destination.is_none(),
        CloseImpact::Pane => {
            after.workspace_count > 0
                && after
                    .destination
                    .as_ref()
                    .is_none_or(|p| p.tab_id == after.source.tab_id)
        }
        CloseImpact::Tab => {
            after.workspace_count > 0
                && after.destination.as_ref().is_none_or(|p| {
                    p.workspace_id == after.source.workspace_id && p.tab_id != after.source.tab_id
                })
        }
        CloseImpact::Workspace => {
            after.workspace_count > 0
                && after
                    .destination
                    .as_ref()
                    .is_none_or(|p| p.workspace_id != after.source.workspace_id)
        }
    }
}
fn classify(status: StatusCode, bytes: &[u8], request: &Request) -> Outcome {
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
            let valid = match (&result, request) {
                (
                    ResultValue::Context {
                        target,
                        label,
                        before,
                        close,
                        ..
                    },
                    Request::Manage {
                        focus,
                        action: Action::Inspect { intent, .. },
                    },
                ) => {
                    same_focus(target, focus)
                        && valid_label(label)
                        && valid_witness(before, focus)
                        && matches_before(before, focus)
                        && match (intent, close) {
                            (Intent::Rename, None) => true,
                            (Intent::Close, Some(c)) => {
                                valid_witness(&c.after, focus)
                                    && before.observed_scope_ids == c.after.observed_scope_ids
                                    && valid_close(c.impact, &c.after)
                            }
                            _ => false,
                        }
                }
                (
                    ResultValue::Renamed {
                        target,
                        label,
                        after,
                    },
                    Request::Manage {
                        focus,
                        action:
                            Action::Rename {
                                label: expected, ..
                            },
                    },
                ) => same_focus(target, focus) && label == expected && valid_witness(after, focus),
                (
                    ResultValue::Closed { target, close },
                    Request::Manage {
                        focus,
                        action: Action::Close { .. },
                    },
                ) => {
                    same_focus(target, focus)
                        && valid_witness(&close.after, focus)
                        && valid_close(close.impact, &close.after)
                }
                (ResultValue::Verified {}, Request::Verify { .. }) => true,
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
                Rejection::InvalidInput => StatusCode::BAD_REQUEST,
                Rejection::Unauthorized => StatusCode::UNAUTHORIZED,
                Rejection::TargetChanged => StatusCode::CONFLICT,
                Rejection::Busy => StatusCode::TOO_MANY_REQUESTS,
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
    pub(crate) async fn manage_pane(
        &self,
        session: &str,
        connection: Uuid,
        request: &Request,
    ) -> Result<Outcome, Error> {
        if serde_json::to_vec(request)
            .map_err(|_| Error::Protocol)?
            .len()
            > MANAGE_PANE_BODY_BYTES
        {
            return Err(Error::Protocol);
        }
        let mut http = self.local_json_post(MANAGE_PANE_PATH, session, request)?;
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
        Ok(classify(status, &bytes, request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::local_tui::{PaneLabelCheck, PaneVerifyAction};

    fn focus() -> TabFocus {
        TabFocus {
            workspace_id: Uuid::from_u128(1),
            tab_id: Uuid::from_u128(2),
            pane_id: Uuid::from_u128(3),
            layout_digest: [4; 32],
            runs: vec![],
            waiting_notice_id: None,
        }
    }
    #[test]
    fn strict_status_shape_operation_and_timeout_classification() {
        let request = Request::Manage {
            focus: focus(),
            action: Action::Rename {
                digest: [0; 32],
                label: None,
            },
        };
        let verified = br#"{"status":"ok","result":{"op":"verified"}}"#;
        assert!(matches!(
            classify(StatusCode::OK, verified, &request),
            Outcome::Unknown
        ));
        assert!(matches!(
            classify(StatusCode::GATEWAY_TIMEOUT, b"", &request),
            Outcome::Unknown
        ));
        assert!(matches!(
            classify(StatusCode::UNAUTHORIZED, b"", &request),
            Outcome::AdmissionRejected(_)
        ));
        let verify = Request::Verify {
            action: PaneVerifyAction::Verify {
                witness: PaneWitness {
                    source: TabManagementFocus {
                        workspace_id: Uuid::from_u128(1),
                        tab_id: Uuid::from_u128(2),
                        pane_id: Uuid::from_u128(3),
                    },
                    destination: None,
                    global_focus: None,
                    workspace_count: 0,
                    observed_scope_ids: vec![Uuid::from_u128(1)],
                    observed_digest: [0; 32],
                },
                label: PaneLabelCheck::Absent {},
            },
        };
        assert!(matches!(
            classify(StatusCode::OK, verified, &verify),
            Outcome::Success(_)
        ));
        assert!(matches!(
            classify(StatusCode::CONFLICT, verified, &verify),
            Outcome::Unknown
        ));
        assert!(matches!(
            classify(
                StatusCode::OK,
                br#"{"status":"ok","result":{"op":"verified","extra":1}}"#,
                &verify
            ),
            Outcome::Unknown
        ));
    }
    #[test]
    fn before_requires_the_original_layout_selection_and_runs() {
        let f = focus();
        let mut w = PaneWitness {
            source: TabManagementFocus {
                workspace_id: f.workspace_id,
                tab_id: f.tab_id,
                pane_id: f.pane_id,
            },
            destination: Some(TabProof {
                workspace_id: f.workspace_id,
                tab_id: f.tab_id,
                selected_pane_id: f.pane_id,
                layout_digest: f.layout_digest,
                runs: vec![],
            }),
            global_focus: None,
            workspace_count: 1,
            observed_scope_ids: vec![f.workspace_id],
            observed_digest: [0; 32],
        };
        assert!(valid_witness(&w, &f) && matches_before(&w, &f));
        w.destination.as_mut().unwrap().layout_digest = [5; 32];
        assert!(!matches_before(&w, &f));
        w.destination.as_mut().unwrap().layout_digest = f.layout_digest;
        w.destination
            .as_mut()
            .unwrap()
            .runs
            .push(sodashitsu_protocol::local_tui::DisplayedRun {
                pane_id: f.pane_id,
                run_id: Uuid::from_u128(9),
            });
        assert!(!matches_before(&w, &f));
    }
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    #[tokio::test]
    async fn real_pane_http_preserves_grant_and_nullable_and_bounds_response() {
        use sodashitsu_protocol::local_tui::{ACCEPTED, REQUEST_BYTES, Scope, socket_name};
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
        let f = focus();
        let inspect = Request::Manage {
            focus: f.clone(),
            action: Action::Inspect {
                intent: Intent::Rename,
                origins: None,
            },
        };
        let rename = Request::Manage {
            focus: f.clone(),
            action: Action::Rename {
                digest: [0; 32],
                label: None,
            },
        };
        let id = Uuid::new_v4();
        let server = tokio::spawn(async move {
            let source = serde_json::json!({"workspace_id":f.workspace_id,"tab_id":f.tab_id,"pane_id":f.pane_id});
            let before = serde_json::json!({"source":source,"destination":{"workspace_id":f.workspace_id,"tab_id":f.tab_id,"layout_digest":f.layout_digest,"runs":[],"selected_pane_id":f.pane_id},"global_focus":null,"workspace_count":1,"observed_scope_ids":[f.workspace_id],"observed_digest":vec![0u8;32]});
            let context = serde_json::json!({"status":"ok","result":{"op":"context","target":source,"label":"a".repeat(9000),"digest":vec![0u8;32],"before":before,"close":null}});
            let valid = serde_json::to_string(&context).unwrap();
            let oversized = format!("{}{}", valid, " ".repeat(PRIVATE_MANAGEMENT_BYTES));
            for (index, (status, body)) in [
                ("200 OK", valid),
                ("200 OK", oversized),
                ("504 Gateway Timeout", String::new()),
            ]
            .into_iter()
            .enumerate()
            {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut preamble = [0; REQUEST_BYTES];
                stream.read_exact(&mut preamble).await.unwrap();
                stream.write_u8(ACCEPTED).await.unwrap();
                let mut headers = Vec::new();
                while !headers.ends_with(b"\r\n\r\n") {
                    headers.push(stream.read_u8().await.unwrap());
                }
                let headers = String::from_utf8(headers).unwrap();
                assert!(headers.starts_with(&format!("POST {MANAGE_PANE_PATH} ")));
                assert!(
                    headers
                        .to_ascii_lowercase()
                        .contains(&format!("soda-connection-id: {id}"))
                );
                let length = headers
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse::<usize>().ok())
                    })
                    .unwrap();
                let mut body_in = vec![0; length];
                stream.read_exact(&mut body_in).await.unwrap();
                let body_in: serde_json::Value = serde_json::from_slice(&body_in).unwrap();
                if index == 2 {
                    assert_eq!(body_in["action"]["op"], "rename");
                    assert!(body_in["action"].get("label").unwrap().is_null());
                }
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes()).await;
            }
        });
        let session = "Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X";
        assert!(
            matches!(
                endpoint.manage_pane(session, id, &inspect).await.unwrap(),
                Outcome::Success(ResultValue::Context { .. })
            ),
            "valid pane context above 8 KiB must be accepted"
        );
        assert!(
            matches!(
                endpoint.manage_pane(session, id, &inspect).await.unwrap(),
                Outcome::Unknown
            ),
            "pane response above 128 KiB must be rejected"
        );
        assert!(
            matches!(
                endpoint.manage_pane(session, id, &rename).await.unwrap(),
                Outcome::Unknown
            ),
            "HTTP 504 after possible admission must remain unknown"
        );
        server.await.unwrap();
    }
}
