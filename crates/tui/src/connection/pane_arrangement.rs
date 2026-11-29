//! Strict, single-attempt transport for local pane arrangement.
use super::*;
use sodashitsu_protocol::local_tui::{
    ARRANGE_PANE_BODY_BYTES, ARRANGE_PANE_PATH, ArrangementIntent as Intent,
    ArrangementPeer as Peer, ArrangementReply as Reply, ArrangementRequest as Request,
    ArrangementResult as ResultValue, ArrangementScreen as Screen, ArrangementWitness as Witness,
    PaneManagementRejection as Rejection,
};
use std::collections::HashSet;

pub(crate) enum Outcome {
    Success(ResultValue),
    Rejected(Rejection),
    AdmissionRejected(StatusCode),
    Unknown,
}

pub(crate) fn valid_screen(s: &Screen) -> bool {
    let mut runs = HashSet::new();
    !s.workspace_id.is_nil()
        && !s.tab_id.is_nil()
        && !s.selected_pane_id.is_nil()
        && s.visible_runs.len() <= 64
        && s.visible_runs
            .iter()
            .all(|r| !r.pane_id.is_nil() && !r.run_id.is_nil() && runs.insert(r.run_id))
        && s.visible_runs
            .windows(2)
            .all(|r| r[0].pane_id < r[1].pane_id)
        && match &s.input {
            Some(r) => r.pane_id == s.selected_pane_id && s.visible_runs.contains(r),
            None => !s
                .visible_runs
                .iter()
                .any(|r| r.pane_id == s.selected_pane_id),
        }
        && s.saved_focus
            .as_ref()
            .is_none_or(|f| !f.workspace_id.is_nil() && !f.tab_id.is_nil() && !f.pane_id.is_nil())
}
fn valid_witness(w: &Witness) -> bool {
    !w.edit_connection_id.is_nil() && valid_screen(&w.screen)
}
fn valid_peer(p: &Peer) -> bool {
    !p.pane_id.is_nil()
        && p.label
            .as_ref()
            .is_none_or(|s| s.len() <= 256 && !s.chars().any(char::is_control))
}
fn classify(status: StatusCode, bytes: &[u8], request: &Request, grant: Uuid) -> Outcome {
    let Ok(reply) = serde_json::from_slice::<Reply>(bytes) else {
        return if matches!(
            status,
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::PAYLOAD_TOO_LARGE
        ) {
            Outcome::AdmissionRejected(status)
        } else {
            Outcome::Unknown
        };
    };
    match reply {
        Reply::Ok { result } if status == StatusCode::OK => {
            let valid = match (&result, request) {
                (
                    ResultValue::Begun {
                        before,
                        source,
                        peers,
                        boundary,
                    },
                    Request::Begin { screen },
                ) => {
                    let mut ids = HashSet::new();
                    valid_witness(before)
                        && before.edit_connection_id == grant
                        && before.screen == *screen
                        && valid_peer(source)
                        && source.pane_id == screen.selected_pane_id
                        && source.visible
                        && source.running == screen.input.is_some()
                        && peers.len() <= 63
                        && peers.iter().all(|p| {
                            valid_peer(p) && p.pane_id != source.pane_id && ids.insert(p.pane_id)
                        })
                        && peers.iter().all(|p| {
                            let in_runs =
                                screen.visible_runs.iter().any(|r| r.pane_id == p.pane_id);
                            in_runs == (p.visible && p.running)
                        })
                        && screen.visible_runs.iter().all(|r| {
                            r.pane_id == source.pane_id
                                || peers.iter().any(|p| p.pane_id == r.pane_id)
                        })
                        && boundary.as_ref().is_none_or(|b| {
                            !b.split_id.is_nil()
                                && b.ratio.is_finite()
                                && b.ratio > 0.0
                                && b.ratio < 1.0
                        })
                }
                (ResultValue::Prepared { plan }, Request::Prepare { before, intent }) => {
                    valid_witness(&plan.before)
                        && valid_witness(&plan.after)
                        && plan.before == *before
                        && plan.intent == *intent
                        && plan.after.edit_connection_id == grant
                        && plan.before.edit_connection_id == grant
                        && plan.after.screen.workspace_id == before.screen.workspace_id
                        && plan.after.screen.tab_id == before.screen.tab_id
                        && plan.after.screen.selected_pane_id == before.screen.selected_pane_id
                        && plan.after.screen.layout_digest != before.screen.layout_digest
                        && match intent {
                            Intent::Swap { peer_id }
                            | Intent::MoveEdge { peer_id, .. }
                            | Intent::Replace { peer_id } => {
                                !peer_id.is_nil() && *peer_id != before.screen.selected_pane_id
                            }
                            Intent::Resize { split_id, ratio } => {
                                !split_id.is_nil()
                                    && ratio.is_finite()
                                    && (0.05..=0.95).contains(ratio)
                            }
                        }
                        && plan.after.screen.input == before.screen.input
                        && match intent {
                            Intent::Replace { peer_id } => {
                                !plan
                                    .after
                                    .screen
                                    .visible_runs
                                    .iter()
                                    .any(|r| r.pane_id == *peer_id)
                                    && before
                                        .screen
                                        .visible_runs
                                        .iter()
                                        .filter(|r| r.pane_id != *peer_id)
                                        .all(|r| plan.after.screen.visible_runs.contains(r))
                            }
                            _ => plan.after.screen.visible_runs == before.screen.visible_runs,
                        }
                        && match intent {
                            Intent::Resize { .. } => {
                                plan.after.screen.saved_focus == before.screen.saved_focus
                            }
                            _ => plan.after.screen.saved_focus.as_ref().is_some_and(|f| {
                                f.workspace_id == before.screen.workspace_id
                                    && f.tab_id == before.screen.tab_id
                                    && f.pane_id == before.screen.selected_pane_id
                            }),
                        }
                        && match intent {
                            Intent::MoveEdge { .. } => plan.split_id.is_some_and(|id| !id.is_nil()),
                            _ => plan.split_id.is_none(),
                        }
                }
                (
                    ResultValue::NoChange {},
                    Request::Prepare {
                        intent: Intent::Resize { .. },
                        ..
                    },
                ) => true,
                (ResultValue::Applied { after }, Request::Apply { plan }) => {
                    *after == plan.after && valid_witness(after)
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
        Reply::Rejected { code }
            if status
                == match code {
                    Rejection::InvalidInput => StatusCode::BAD_REQUEST,
                    Rejection::Unauthorized => StatusCode::UNAUTHORIZED,
                    Rejection::TargetChanged => StatusCode::CONFLICT,
                    Rejection::Busy => StatusCode::TOO_MANY_REQUESTS,
                } =>
        {
            Outcome::Rejected(code)
        }
        _ => Outcome::Unknown,
    }
}
impl Endpoint {
    pub(crate) async fn arrange_pane(
        &self,
        session: &str,
        connection: Uuid,
        request: &Request,
    ) -> Result<Outcome, Error> {
        if serde_json::to_vec(request)
            .map_err(|_| Error::Protocol)?
            .len()
            > ARRANGE_PANE_BODY_BYTES
        {
            return Err(Error::Protocol);
        }
        let mut http = self.local_json_post(ARRANGE_PANE_PATH, session, request)?;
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
            bounded_body_with_limit(response, ARRANGE_PANE_BODY_BYTES),
        )
        .await
        {
            Ok(Ok(b)) => b,
            _ => return Ok(Outcome::Unknown),
        };
        Ok(classify(status, &bytes, request, connection))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::local_tui::DisplayedRun;

    fn screen() -> Screen {
        Screen {
            workspace_id: Uuid::from_u128(1),
            tab_id: Uuid::from_u128(2),
            selected_pane_id: Uuid::from_u128(3),
            layout_digest: [0; 32],
            visible_runs: vec![DisplayedRun {
                pane_id: Uuid::from_u128(3),
                run_id: Uuid::from_u128(4),
            }],
            input: Some(DisplayedRun {
                pane_id: Uuid::from_u128(3),
                run_id: Uuid::from_u128(4),
            }),
            saved_focus: None,
        }
    }
    #[test]
    fn rejects_wrong_status_operation_and_unsorted_runs() {
        let grant = Uuid::from_u128(9);
        let request = Request::Begin { screen: screen() };
        assert!(matches!(
            classify(StatusCode::GATEWAY_TIMEOUT, b"", &request, grant),
            Outcome::Unknown
        ));
        assert!(matches!(
            classify(
                StatusCode::OK,
                br#"{"status":"ok","result":{"op":"verified"}}"#,
                &request,
                grant
            ),
            Outcome::Unknown
        ));
        let mut s = screen();
        s.visible_runs.push(DisplayedRun {
            pane_id: Uuid::from_u128(2),
            run_id: Uuid::from_u128(5),
        });
        assert!(!valid_screen(&s));
    }
    fn witness(screen: Screen) -> Witness {
        Witness {
            edit_connection_id: Uuid::from_u128(9),
            screen,
            observed_digest: [0; 32],
        }
    }
    fn outcome(result: ResultValue, request: &Request, grant: Uuid) -> Outcome {
        let bytes = serde_json::to_vec(&Reply::Ok { result }).unwrap();
        classify(StatusCode::OK, &bytes, request, grant)
    }
    fn peer(id: u128, running: bool, visible: bool) -> Peer {
        Peer {
            pane_id: Uuid::from_u128(id),
            label: None,
            running,
            visible,
        }
    }
    #[test]
    fn begin_checks_owner_and_stopped_selection_with_other_live_run() {
        let mut s = screen();
        s.input = None;
        s.visible_runs = vec![DisplayedRun {
            pane_id: Uuid::from_u128(5),
            run_id: Uuid::from_u128(6),
        }];
        let w = witness(s.clone());
        let req = Request::Begin { screen: s };
        let begun = || ResultValue::Begun {
            before: w.clone(),
            source: peer(3, false, true),
            peers: vec![peer(5, true, true)],
            boundary: None,
        };
        assert!(matches!(
            outcome(begun(), &req, Uuid::from_u128(9)),
            Outcome::Success(_)
        ));
        assert!(matches!(
            outcome(begun(), &req, Uuid::from_u128(10)),
            Outcome::Unknown
        ));
        let bad = ResultValue::Begun {
            before: w,
            source: peer(3, true, true),
            peers: vec![peer(5, true, true)],
            boundary: None,
        };
        assert!(matches!(
            outcome(bad, &req, Uuid::from_u128(9)),
            Outcome::Unknown
        ));
    }
    #[test]
    fn prepare_checks_runs_no_change_and_replace_hidden_live() {
        use sodashitsu_protocol::local_tui::{ArrangementPlan, TabManagementFocus};
        let before = witness(screen());
        let intent = Intent::Replace {
            peer_id: Uuid::from_u128(5),
        };
        let req = Request::Prepare {
            before: before.clone(),
            intent: intent.clone(),
        };
        let mut after = before.clone();
        after.screen.layout_digest = [1; 32];
        after.screen.saved_focus = Some(TabManagementFocus {
            workspace_id: Uuid::from_u128(1),
            tab_id: Uuid::from_u128(2),
            pane_id: Uuid::from_u128(3),
        });
        after.screen.visible_runs.push(DisplayedRun {
            pane_id: Uuid::from_u128(7),
            run_id: Uuid::from_u128(8),
        });
        let plan = ArrangementPlan {
            before: before.clone(),
            intent,
            split_id: None,
            after,
            plan_digest: [0; 32],
        };
        assert!(matches!(
            outcome(
                ResultValue::Prepared { plan: plan.clone() },
                &req,
                Uuid::from_u128(9)
            ),
            Outcome::Success(_)
        ));
        let mut changed = plan;
        changed.after.screen.input.as_mut().unwrap().run_id = Uuid::from_u128(20);
        assert!(matches!(
            outcome(
                ResultValue::Prepared { plan: changed },
                &req,
                Uuid::from_u128(9)
            ),
            Outcome::Unknown
        ));
        let swap = Request::Prepare {
            before,
            intent: Intent::Swap {
                peer_id: Uuid::from_u128(5),
            },
        };
        assert!(matches!(
            outcome(ResultValue::NoChange {}, &swap, Uuid::from_u128(9)),
            Outcome::Unknown
        ));
    }

    #[tokio::test]
    async fn http_sends_once_and_preserves_grant() {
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
        let id = Uuid::new_v4();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut preamble = [0; REQUEST_BYTES];
            stream.read_exact(&mut preamble).await.unwrap();
            stream.write_u8(ACCEPTED).await.unwrap();
            let mut headers = Vec::new();
            while !headers.ends_with(b"\r\n\r\n") {
                headers.push(stream.read_u8().await.unwrap());
            }
            let headers = String::from_utf8(headers).unwrap().to_ascii_lowercase();
            assert!(headers.starts_with(&format!("post {} ", ARRANGE_PANE_PATH)));
            assert!(headers.contains(&format!("soda-connection-id: {id}")));
            let length = headers
                .lines()
                .find_map(|l| {
                    l.strip_prefix("content-length:")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                })
                .unwrap();
            let mut body = vec![0; length];
            stream.read_exact(&mut body).await.unwrap();
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&body).unwrap()["op"],
                "begin"
            );
            stream
                .write_all(b"HTTP/1.1 504 Gateway Timeout\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
            assert!(
                tokio::time::timeout(Duration::from_millis(100), listener.accept())
                    .await
                    .is_err()
            );
        });
        let session = "Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X";
        assert!(matches!(
            endpoint
                .arrange_pane(session, id, &Request::Begin { screen: screen() })
                .await
                .unwrap(),
            Outcome::Unknown
        ));
        server.await.unwrap();
    }
    #[tokio::test]
    async fn http_accepts_large_valid_reply_and_rejects_above_128k() {
        use sodashitsu_protocol::local_tui::{ACCEPTED, REQUEST_BYTES, Scope, socket_name};
        use std::os::linux::net::SocketAddrExt;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let scope = Scope {
            instance: Uuid::new_v4(),
            device: 91,
            inode: 17,
        };
        let (peer_socket, _) = tokio::net::UnixStream::pair().unwrap();
        let uid = peer_socket.peer_cred().unwrap().uid();
        let address =
            std::os::unix::net::SocketAddr::from_abstract_name(socket_name(scope.instance))
                .unwrap();
        let listener = tokio::net::UnixListener::bind_addr(&address.into()).unwrap();
        let endpoint = Endpoint::local(
            "127.0.0.1:1".parse().unwrap(),
            sodashitsu_management_client::local_tui::LocalSocket::new(scope, uid),
        )
        .unwrap();
        let id = Uuid::from_u128(9);
        let mut peers: Vec<_> = (10..50).map(|i| peer(i, false, false)).collect();
        for p in &mut peers {
            p.label = Some("x".repeat(256));
        }
        let reply = Reply::Ok {
            result: ResultValue::Begun {
                before: witness(screen()),
                source: peer(3, true, true),
                peers,
                boundary: None,
            },
        };
        let valid = serde_json::to_string(&reply).unwrap();
        assert!(valid.len() > 8192 && valid.len() < ARRANGE_PANE_BODY_BYTES);
        let oversized = format!("{}{}", valid, " ".repeat(ARRANGE_PANE_BODY_BYTES));
        let server = tokio::spawn(async move {
            for body in [valid, oversized] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut preamble = [0; REQUEST_BYTES];
                stream.read_exact(&mut preamble).await.unwrap();
                stream.write_u8(ACCEPTED).await.unwrap();
                let mut headers = Vec::new();
                while !headers.ends_with(b"\r\n\r\n") {
                    headers.push(stream.read_u8().await.unwrap());
                }
                let headers = String::from_utf8(headers).unwrap().to_ascii_lowercase();
                let length = headers
                    .lines()
                    .find_map(|l| {
                        l.strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse::<usize>().ok())
                    })
                    .unwrap();
                let mut request = vec![0; length];
                stream.read_exact(&mut request).await.unwrap();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes()).await;
            }
        });
        let session = "Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X";
        let request = Request::Begin { screen: screen() };
        assert!(matches!(
            endpoint.arrange_pane(session, id, &request).await.unwrap(),
            Outcome::Success(_)
        ));
        assert!(matches!(
            endpoint.arrange_pane(session, id, &request).await.unwrap(),
            Outcome::Unknown
        ));
        server.await.unwrap();
    }
}
