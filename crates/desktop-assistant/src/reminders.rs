//! Reminder connection state. Changes are submitted once and reconciled by GET.
use sodashitsu_management_client::loopback::{HttpError, Loopback};
use sodashitsu_protocol::desktop_reminders::{CreateReservation, Receipt, Snapshot};
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;

#[derive(Clone, Debug)]
pub enum Change {
    Create(CreateReservation),
    Remove(Uuid),
    Ack(Uuid),
}
#[derive(Debug)]
pub enum Action {
    Refresh,
    Modify(Change, Uuid, watch::Sender<ChangeResult>),
    ReleaseUnknown(Uuid, u64, oneshot::Sender<bool>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeResult {
    Saving,
    Saved,
    Failed,
    Unknown,
    UnknownPresent(u64),
    UnknownAbsent(u64),
    Released,
}
#[derive(Clone, Debug)]
pub struct Update {
    pub snapshot: Option<Snapshot>,
    pub status: String,
    pub pending: bool,
    pub authorized: bool,
    pub unknown_ready: bool,
}
impl Update {
    pub fn connecting() -> Self {
        Self {
            snapshot: None,
            status: "接続中".into(),
            pending: false,
            authorized: true,
            unknown_ready: false,
        }
    }
}
fn path(device: Uuid) -> String {
    format!("/api/v1/desktop-reminders/{device}")
}
fn code(bytes: &[u8]) -> Option<&str> {
    // Only a single, fixed error code is trusted; malformed responses are unknown.
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Outer {
        error: Inner,
    }
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Inner {
        code: String,
    }
    let value: Outer = serde_json::from_slice(bytes).ok()?;
    match value.error.code.as_str() {
        "invalid_request" => Some("invalid_request"),
        "not_found" => Some("not_found"),
        "conflict" => Some("conflict"),
        "input_limit" => Some("input_limit"),
        "rate_limit" => Some("rate_limit"),
        "unavailable" => Some("unavailable"),
        "outcome_unknown" => Some("outcome_unknown"),
        _ => None,
    }
}
async fn get(endpoint: Loopback, session: &str, device: Uuid) -> Result<Snapshot, HttpError> {
    let r = endpoint
        .reminder_request(session, hyper_method("GET"), &path(device), vec![])
        .await?;
    if !r.status.is_success() {
        return Err(HttpError::Unavailable);
    }
    Snapshot::parse(&r.body).map_err(|_| HttpError::Unavailable)
}
// Method is re-exported by the management client to keep HTTP types there.
fn hyper_method(value: &str) -> sodashitsu_management_client::loopback::HttpMethod {
    value.parse().expect("constant method")
}
async fn change(
    endpoint: Loopback,
    session: &str,
    device: Uuid,
    action: &Change,
) -> Result<Receipt, HttpError> {
    let base = path(device);
    let (method, path, body, id, success) = match action {
        Change::Create(value) => (
            "POST",
            format!("{base}/reservations"),
            serde_json::to_vec(value).map_err(|_| HttpError::BeforeSend)?,
            value.id,
            201,
        ),
        Change::Remove(id) => (
            "DELETE",
            format!("{base}/reservations/{id}"),
            vec![],
            *id,
            200,
        ),
        Change::Ack(id) => ("POST", format!("{base}/inbox/{id}/ack"), vec![], *id, 200),
    };
    let r = endpoint
        .reminder_request(session, hyper_method(method), &path, body)
        .await?;
    if r.status.as_u16() == success {
        let receipt = Receipt::parse(&r.body).map_err(|_| HttpError::Unknown)?;
        return if receipt.id == id {
            Ok(receipt)
        } else {
            Err(HttpError::Unknown)
        };
    }
    match (r.status.as_u16(), code(&r.body)) {
        (400, Some("invalid_request"))
        | (404, Some("not_found"))
        | (409, Some("conflict"))
        | (413, Some("input_limit"))
        | (429, Some("rate_limit")) => Err(HttpError::Rejected(r.status.as_u16())),
        (503, Some("unavailable")) => Err(HttpError::Unavailable),
        _ => Err(HttpError::Unknown),
    }
}
fn reconciled(action: &Change, snapshot: &Snapshot) -> bool {
    match action {
        Change::Create(item) => {
            snapshot.reservations.iter().any(|r| r.id == item.id)
                || snapshot.inbox.iter().any(|r| r.id == item.id)
        }
        // Absence cannot prove that this particular operation succeeded.
        _ => false,
    }
}
pub async fn follow(
    endpoint: Loopback,
    session: String,
    device: Uuid,
    updates: watch::Sender<Update>,
    actions: mpsc::Receiver<Action>,
    stop: oneshot::Receiver<()>,
) {
    follow_with_voice(endpoint, session, device, updates, actions, stop, None).await;
}

#[cfg(target_os = "linux")]
type VoiceSender = crate::reminder_voice::Sender;
#[cfg(not(target_os = "linux"))]
type VoiceSender = ();

pub async fn follow_with_voice(
    endpoint: Loopback,
    session: String,
    device: Uuid,
    updates: watch::Sender<Update>,
    mut actions: mpsc::Receiver<Action>,
    mut stop: oneshot::Receiver<()>,
    voice: Option<VoiceSender>,
) {
    #[cfg(target_os = "linux")]
    let disconnected = || {
        if let Some(voice) = &voice {
            let _ = voice.send(crate::reminder_voice::Event::Disconnected);
        }
    };
    let mut state = Update::connecting();
    let mut timer = tokio::time::interval(std::time::Duration::from_secs(5));
    let mut minimum_revision = 0;
    // Each attempt owns its own result channel. A later action cannot consume
    // an earlier action's result, even when a GET is already in flight.
    let mut unresolved: Option<(Change, Uuid, watch::Sender<ChangeResult>)> = None;
    let mut awaiting_refresh: Option<watch::Sender<ChangeResult>> = None;
    let mut observation = 0u64;
    let mut releasable = None;
    let mut released_notice = false;
    loop {
        let action = tokio::select! {
            _ = &mut stop => break,
            _ = timer.tick() => Action::Refresh,
            action = actions.recv() => match action { Some(a) => a, None => break },
        };
        let action = match action {
            Action::ReleaseUnknown(id, observed, reply) => {
                let allowed = state.authorized
                    && state.snapshot.is_some()
                    && state.unknown_ready
                    && releasable == Some(observed)
                    && unresolved
                        .as_ref()
                        .is_some_and(|(_, current, _)| *current == id);
                if allowed {
                    let (_, _, result) = unresolved.take().expect("matched unresolved operation");
                    state.pending = false;
                    state.unknown_ready = false;
                    releasable = None;
                    state.status = "結果は不明のままです。一覧から操作を選んでください。".into();
                    released_notice = true;
                    updates.send_replace(state.clone());
                    result.send_replace(ChangeResult::Released);
                }
                let _ = reply.send(allowed);
                continue;
            }
            other => other,
        };
        if let Action::Modify(change_request, operation_id, reply) = &action {
            if unresolved.is_some()
                || awaiting_refresh.is_some()
                || !state.authorized
                || state.snapshot.is_none()
            {
                reply.send_replace(ChangeResult::Failed);
                continue;
            }
            state.pending = true;
            released_notice = false;
            state.status = "保存中…".into();
            reply.send_replace(ChangeResult::Saving);
            updates.send_replace(state.clone());
            let result = tokio::select! { _ = &mut stop => break, value = change(endpoint, &session, device, change_request) => value };
            state.pending = false;
            match result {
                Ok(receipt) => {
                    minimum_revision = receipt.revision;
                    awaiting_refresh = Some(reply.clone());
                    state.pending = true;
                    state.status = "保存後の一覧を確認中…".into();
                }
                Err(HttpError::Unauthorized) => {
                    reply.send_replace(ChangeResult::Failed);
                    #[cfg(target_os = "linux")]
                    disconnected();
                    state.snapshot = None;
                    state.authorized = false;
                    state.status =
                        "認証が失効しました。ログインして窓を開き直してください。".into();
                    updates.send_replace(state.clone());
                    continue;
                }
                Err(HttpError::Unknown) => {
                    unresolved = Some((change_request.clone(), *operation_id, reply.clone()));
                    state.pending = true;
                    state.unknown_ready = false;
                    releasable = None;
                    reply.send_replace(ChangeResult::Unknown);
                    state.status = "結果不明です。一覧を読み直して確認してください。".into();
                }
                Err(_) => {
                    reply.send_replace(ChangeResult::Failed);
                    state.status = "保存できませんでした。".into();
                    updates.send_replace(state.clone());
                    continue;
                }
            }
            updates.send_replace(state.clone());
        }
        if !state.authorized {
            continue;
        }
        let result = tokio::select! { _ = &mut stop => break, value = get(endpoint, &session, device) => value };
        let mut completed = None;
        match result {
            Ok(snapshot) if snapshot.revision >= minimum_revision => {
                if unresolved.is_none() {
                    state.pending = false;
                }
                if let Some(reply) = awaiting_refresh.take() {
                    completed = Some(reply);
                    state.status = "保存しました。".into();
                }
                if let Some((change, _, reply)) = &unresolved {
                    if reconciled(change, &snapshot) {
                        completed = Some(reply.clone());
                        unresolved = None;
                        state.pending = false;
                        state.unknown_ready = false;
                        releasable = None;
                        state.status = "保存を確認しました。".into();
                    } else {
                        let present = match change {
                            Change::Create(item) => {
                                snapshot.reservations.iter().any(|row| row.id == item.id)
                                    || snapshot.inbox.iter().any(|row| row.id == item.id)
                            }
                            Change::Remove(id) => {
                                snapshot.reservations.iter().any(|row| row.id == *id)
                            }
                            Change::Ack(id) => snapshot.inbox.iter().any(|row| row.id == *id),
                        };
                        observation = observation
                            .checked_add(1)
                            .expect("observation counter exhausted");
                        releasable = Some(observation);
                        reply.send_replace(if present {
                            ChangeResult::UnknownPresent(observation)
                        } else {
                            ChangeResult::UnknownAbsent(observation)
                        });
                        state.unknown_ready = true;
                        state.status = if present {
                            "結果不明です。対象は現在一覧にあります。"
                        } else {
                            "結果不明です。対象は現在一覧にありません。"
                        }
                        .into();
                    }
                } else if matches!(action, Action::Refresh) && !released_notice {
                    state.status = "接続中".into();
                }
                #[cfg(target_os = "linux")]
                if let Some(voice) = &voice {
                    let _ = voice.send(crate::reminder_voice::Event::Snapshot(snapshot.clone()));
                }
                state.snapshot = Some(snapshot);
            }
            Ok(_) => {
                #[cfg(target_os = "linux")]
                disconnected();
                state.snapshot = None;
                state.unknown_ready = false;
                releasable = None;
                if let Some((_, _, reply)) = &unresolved {
                    reply.send_replace(ChangeResult::Unknown);
                }
                state.status = "現在の一覧を確認できません。更新してください。".into();
            }
            Err(HttpError::Unauthorized) => {
                #[cfg(target_os = "linux")]
                disconnected();
                if let Some(reply) = awaiting_refresh.take() {
                    reply.send_replace(ChangeResult::Unknown);
                }
                if let Some((_, _, reply)) = unresolved.take() {
                    reply.send_replace(ChangeResult::Unknown);
                }
                state.snapshot = None;
                state.unknown_ready = false;
                releasable = None;
                state.authorized = false;
                state.status = "認証が失効しました。ログインして窓を開き直してください。".into();
            }
            Err(_) => {
                #[cfg(target_os = "linux")]
                disconnected();
                state.snapshot = None;
                state.unknown_ready = false;
                releasable = None;
                if let Some((_, _, reply)) = &unresolved {
                    reply.send_replace(ChangeResult::Unknown);
                }
                state.status = "接続できません。更新で再接続します。".into();
            }
        }
        updates.send_replace(state.clone());
        if let Some(reply) = completed {
            reply.send_replace(ChangeResult::Saved);
        }
    }
    #[cfg(target_os = "linux")]
    disconnected();
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    const SESSION: &str = "Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X";

    async fn request(listener: &tokio::net::TcpListener) -> (tokio::net::TcpStream, String) {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut bytes = Vec::new();
        while !bytes.ends_with(b"\r\n\r\n") {
            bytes.push(stream.read_u8().await.unwrap());
        }
        let header = String::from_utf8(bytes).unwrap();
        let length = header
            .lines()
            .find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length:")
                    .and_then(|n| n.trim().parse::<usize>().ok())
            })
            .unwrap_or(0);
        let mut body = vec![0; length];
        stream.read_exact(&mut body).await.unwrap();
        (stream, header)
    }
    async fn respond(mut stream: tokio::net::TcpStream, status: &str, body: &str) {
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\nContent-Type: application/json\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).await.unwrap();
    }
    async fn wait_result(result: &mut watch::Receiver<ChangeResult>, expected: ChangeResult) {
        tokio::time::timeout(std::time::Duration::from_secs(4), async {
            loop {
                if *result.borrow_and_update() == expected {
                    break;
                }
                result.changed().await.unwrap();
            }
        })
        .await
        .unwrap();
    }
    #[tokio::test]
    async fn unknown_ack_and_remove_can_be_released_only_after_current_read() {
        for is_ack in [false, true] {
            for present in [false, true] {
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let endpoint =
                    Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
                let id = Uuid::from_u128(2);
                let operation = Uuid::from_u128(3);
                let row = if is_ack {
                    format!(
                        r#"{{"revision":1,"reservations":[],"inbox":[{{"id":"{id}","due_at_ms":10,"title":"a","body":"b","arrived_at_ms":20,"arrival_revision":1}}]}}"#
                    )
                } else {
                    format!(
                        r#"{{"revision":1,"reservations":[{{"id":"{id}","due_at_ms":10,"title":"a","body":"b","delivered":false}}],"inbox":[]}}"#
                    )
                };
                let next = if present {
                    row.clone()
                } else {
                    r#"{"revision":2,"reservations":[],"inbox":[]}"#.to_string()
                };
                let server = tokio::spawn(async move {
                    let (peer, _) = request(&listener).await;
                    respond(peer, "200 OK", &row).await;
                    let (peer, head) = request(&listener).await;
                    assert!(if is_ack {
                        head.starts_with("POST ") && head.contains("/ack ")
                    } else {
                        head.starts_with("DELETE ")
                    });
                    drop(peer);
                    let (peer, head) = request(&listener).await;
                    assert!(head.starts_with("GET "));
                    respond(peer, "200 OK", &next).await;
                    // A manual refresh after release must remain a GET; no replay.
                    let (peer, head) = request(&listener).await;
                    assert!(head.starts_with("GET "));
                    respond(peer, "200 OK", &next).await;
                });
                let (updates, mut display) = watch::channel(Update::connecting());
                let (actions, requests) = mpsc::channel(2);
                let (stop, stopped) = oneshot::channel();
                let worker = tokio::spawn(follow(
                    endpoint,
                    SESSION.to_owned(),
                    Uuid::from_u128(1),
                    updates,
                    requests,
                    stopped,
                ));
                tokio::time::timeout(std::time::Duration::from_secs(4), async {
                    loop {
                        let ready = display.borrow_and_update().snapshot.is_some();
                        if ready {
                            break;
                        }
                        display.changed().await.unwrap();
                    }
                })
                .await
                .unwrap();
                let (reply, mut result) = watch::channel(ChangeResult::Saving);
                actions
                    .send(Action::Modify(
                        if is_ack {
                            Change::Ack(id)
                        } else {
                            Change::Remove(id)
                        },
                        operation,
                        reply,
                    ))
                    .await
                    .unwrap();
                let observed = tokio::time::timeout(std::time::Duration::from_secs(4), async {
                    loop {
                        let value = *result.borrow_and_update();
                        match value {
                            ChangeResult::UnknownPresent(n) if present => break n,
                            ChangeResult::UnknownAbsent(n) if !present => break n,
                            _ => {}
                        }
                        result.changed().await.unwrap();
                    }
                })
                .await
                .unwrap();
                let (wrong, wrong_result) = oneshot::channel();
                actions
                    .send(Action::ReleaseUnknown(Uuid::from_u128(4), observed, wrong))
                    .await
                    .unwrap();
                assert!(!wrong_result.await.unwrap());
                let (release, released) = oneshot::channel();
                actions
                    .send(Action::ReleaseUnknown(operation, observed, release))
                    .await
                    .unwrap();
                assert!(released.await.unwrap());
                wait_result(&mut result, ChangeResult::Released).await;
                assert!(!display.borrow().pending);
                actions.send(Action::Refresh).await.unwrap();
                server.await.unwrap();
                stop.send(()).unwrap();
                worker.await.unwrap();
            }
        }
    }
    #[tokio::test]
    async fn disconnect_invalidates_unknown_observation_until_new_get() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let id = Uuid::from_u128(2);
        let operation = Uuid::from_u128(3);
        let server = tokio::spawn(async move {
            let row = format!(
                r#"{{"revision":1,"reservations":[{{"id":"{id}","due_at_ms":10,"title":"a","body":"b","delivered":false}}],"inbox":[]}}"#
            );
            let (peer, _) = request(&listener).await;
            respond(peer, "200 OK", &row).await;
            let (peer, _) = request(&listener).await;
            drop(peer);
            let (peer, _) = request(&listener).await;
            respond(peer, "200 OK", &row).await;
            let (peer, _) = request(&listener).await;
            drop(peer);
            let (peer, _) = request(&listener).await;
            respond(peer, "200 OK", &row).await;
        });
        let (updates, mut display) = watch::channel(Update::connecting());
        let (actions, requests) = mpsc::channel(2);
        let (stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(follow(
            endpoint,
            SESSION.to_owned(),
            Uuid::from_u128(1),
            updates,
            requests,
            stopped,
        ));
        tokio::time::timeout(std::time::Duration::from_secs(4), async {
            loop {
                let ready = display.borrow_and_update().snapshot.is_some();
                if ready {
                    break;
                }
                display.changed().await.unwrap();
            }
        })
        .await
        .unwrap();
        let (reply, mut result) = watch::channel(ChangeResult::Saving);
        actions
            .send(Action::Modify(Change::Remove(id), operation, reply))
            .await
            .unwrap();
        let first = tokio::time::timeout(std::time::Duration::from_secs(4), async {
            loop {
                let value = *result.borrow_and_update();
                if let ChangeResult::UnknownPresent(n) = value {
                    break n;
                }
                result.changed().await.unwrap();
            }
        })
        .await
        .unwrap();
        actions.send(Action::Refresh).await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(4), async {
            loop {
                let lost = display.borrow_and_update().snapshot.is_none();
                if lost {
                    break;
                }
                display.changed().await.unwrap();
            }
        })
        .await
        .unwrap();
        let (reply, answer) = oneshot::channel();
        actions
            .send(Action::ReleaseUnknown(operation, first, reply))
            .await
            .unwrap();
        assert!(!answer.await.unwrap());
        actions.send(Action::Refresh).await.unwrap();
        let second = tokio::time::timeout(std::time::Duration::from_secs(4), async {
            loop {
                let value = *result.borrow_and_update();
                if let ChangeResult::UnknownPresent(n) = value
                    && n != first
                {
                    break n;
                }
                result.changed().await.unwrap();
            }
        })
        .await
        .unwrap();
        let (reply, answer) = oneshot::channel();
        actions
            .send(Action::ReleaseUnknown(operation, first, reply))
            .await
            .unwrap();
        assert!(!answer.await.unwrap());
        let (reply, answer) = oneshot::channel();
        actions
            .send(Action::ReleaseUnknown(operation, second, reply))
            .await
            .unwrap();
        assert!(answer.await.unwrap());
        stop.send(()).unwrap();
        worker.await.unwrap();
        server.await.unwrap();
    }
    #[tokio::test]
    async fn held_refresh_cannot_deliver_old_create_result_to_new_ack() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let device = Uuid::from_u128(1);
        let id = Uuid::from_u128(2);
        let empty = r#"{"revision":0,"reservations":[],"inbox":[]}"#.to_string();
        let arrival = format!(
            r#"{{"revision":1,"reservations":[],"inbox":[{{"id":"{id}","due_at_ms":10,"title":"a","body":"b","arrived_at_ms":20,"arrival_revision":1}}]}}"#
        );
        let (held, holding) = oneshot::channel();
        let (release, released) = oneshot::channel();
        let server = tokio::spawn(async move {
            let (peer, _) = request(&listener).await;
            respond(peer, "200 OK", &empty).await;
            let (peer, head) = request(&listener).await;
            assert!(head.starts_with("POST "));
            respond(
                peer,
                "201 Created",
                &format!(r#"{{"id":"{id}","revision":1}}"#),
            )
            .await;
            let (peer, _) = request(&listener).await;
            respond(peer, "200 OK", &arrival).await;
            let (peer, _) = request(&listener).await;
            held.send(()).unwrap();
            released.await.unwrap();
            respond(peer, "200 OK", &arrival).await;
            let (peer, head) = request(&listener).await;
            assert!(head.contains("/ack HTTP/1.1"));
            respond(peer, "200 OK", &format!(r#"{{"id":"{id}","revision":2}}"#)).await;
            let (peer, _) = request(&listener).await;
            respond(
                peer,
                "200 OK",
                r#"{"revision":2,"reservations":[],"inbox":[]}"#,
            )
            .await;
        });
        let (updates, mut display) = watch::channel(Update::connecting());
        let (actions, requests) = mpsc::channel(2);
        let (stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(follow(
            endpoint,
            SESSION.to_owned(),
            device,
            updates,
            requests,
            stopped,
        ));
        tokio::time::timeout(std::time::Duration::from_secs(4), async {
            loop {
                let ready = display.borrow_and_update().snapshot.is_some();
                if ready {
                    break;
                }
                display.changed().await.unwrap();
            }
        })
        .await
        .unwrap();
        let (first, mut first_result) = watch::channel(ChangeResult::Saving);
        actions
            .send(Action::Modify(
                Change::Create(CreateReservation {
                    id,
                    due_at_ms: 10,
                    title: "a".into(),
                    body: "b".into(),
                }),
                Uuid::from_u128(100),
                first,
            ))
            .await
            .unwrap();
        wait_result(&mut first_result, ChangeResult::Saved).await;
        actions.send(Action::Refresh).await.unwrap();
        holding.await.unwrap();
        let (second, mut second_result) = watch::channel(ChangeResult::Saving);
        actions
            .send(Action::Modify(
                Change::Ack(id),
                Uuid::from_u128(101),
                second,
            ))
            .await
            .unwrap();
        assert_eq!(*second_result.borrow(), ChangeResult::Saving);
        release.send(()).unwrap();
        wait_result(&mut second_result, ChangeResult::Saved).await;
        stop.send(()).unwrap();
        worker.await.unwrap();
        server.await.unwrap();
    }
    #[tokio::test]
    async fn unknown_change_is_not_retried_and_busy_attempt_gets_own_failure() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let device = Uuid::from_u128(1);
        let id = Uuid::from_u128(2);
        let (held, holding) = oneshot::channel();
        let (release, released) = oneshot::channel();
        let server = tokio::spawn(async move {
            let empty = r#"{"revision":0,"reservations":[],"inbox":[]}"#;
            let (peer, _) = request(&listener).await;
            respond(peer, "200 OK", empty).await;
            let (peer, head) = request(&listener).await;
            assert!(head.starts_with("POST "));
            drop(peer);
            let (peer, head) = request(&listener).await;
            assert!(head.starts_with("GET "));
            held.send(()).unwrap();
            released.await.unwrap();
            respond(peer, "200 OK", empty).await;
            // The next request must be a GET, never a repeated POST.
            let (peer, head) = request(&listener).await;
            assert!(head.starts_with("GET "));
            let snapshot = format!(
                r#"{{"revision":1,"reservations":[{{"id":"{id}","due_at_ms":10,"title":"a","body":"b","delivered":false}}],"inbox":[]}}"#
            );
            respond(peer, "200 OK", &snapshot).await;
        });
        let (updates, mut display) = watch::channel(Update::connecting());
        let (actions, requests) = mpsc::channel(2);
        let (stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(follow(
            endpoint,
            SESSION.to_owned(),
            device,
            updates,
            requests,
            stopped,
        ));
        tokio::time::timeout(std::time::Duration::from_secs(4), async {
            loop {
                let ready = display.borrow_and_update().snapshot.is_some();
                if ready {
                    break;
                }
                display.changed().await.unwrap();
            }
        })
        .await
        .unwrap();
        let (reply, mut result) = watch::channel(ChangeResult::Saving);
        actions
            .send(Action::Modify(
                Change::Create(CreateReservation {
                    id,
                    due_at_ms: 10,
                    title: "a".into(),
                    body: "b".into(),
                }),
                Uuid::from_u128(100),
                reply,
            ))
            .await
            .unwrap();
        wait_result(&mut result, ChangeResult::Unknown).await;
        holding.await.unwrap();
        let (busy, mut busy_result) = watch::channel(ChangeResult::Saving);
        actions
            .send(Action::Modify(Change::Ack(id), Uuid::from_u128(101), busy))
            .await
            .unwrap();
        release.send(()).unwrap();
        wait_result(&mut busy_result, ChangeResult::Failed).await;
        actions.send(Action::Refresh).await.unwrap();
        wait_result(&mut result, ChangeResult::Saved).await;
        stop.send(()).unwrap();
        worker.await.unwrap();
        server.await.unwrap();
    }
    #[tokio::test]
    async fn authorization_failure_completes_queued_action_without_sending_it() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let server = tokio::spawn(async move {
            let (peer, _) = request(&listener).await;
            respond(peer, "401 Unauthorized", "").await;
            assert!(
                tokio::time::timeout(std::time::Duration::from_millis(300), listener.accept())
                    .await
                    .is_err()
            );
        });
        let (updates, mut display) = watch::channel(Update::connecting());
        let (actions, requests) = mpsc::channel(1);
        let (stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(follow(
            endpoint,
            SESSION.to_owned(),
            Uuid::from_u128(1),
            updates,
            requests,
            stopped,
        ));
        tokio::time::timeout(std::time::Duration::from_secs(4), async {
            loop {
                let authorized = display.borrow_and_update().authorized;
                if !authorized {
                    break;
                }
                display.changed().await.unwrap();
            }
        })
        .await
        .unwrap();
        let (reply, mut result) = watch::channel(ChangeResult::Saving);
        actions
            .send(Action::Modify(
                Change::Ack(Uuid::from_u128(2)),
                Uuid::from_u128(101),
                reply,
            ))
            .await
            .unwrap();
        wait_result(&mut result, ChangeResult::Failed).await;
        stop.send(()).unwrap();
        worker.await.unwrap();
        server.await.unwrap();
    }
    #[tokio::test]
    async fn older_snapshot_cannot_complete_a_receipt() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let id = Uuid::from_u128(2);
        let (stale_sent, stale_seen) = oneshot::channel();
        let server = tokio::spawn(async move {
            let empty = r#"{"revision":0,"reservations":[],"inbox":[]}"#;
            let (peer, _) = request(&listener).await;
            respond(peer, "200 OK", empty).await;
            let (peer, _) = request(&listener).await;
            respond(
                peer,
                "201 Created",
                &format!(r#"{{"id":"{id}","revision":1}}"#),
            )
            .await;
            let (peer, _) = request(&listener).await;
            respond(peer, "200 OK", empty).await;
            stale_sent.send(()).unwrap();
            let (peer, _) = request(&listener).await;
            let snapshot = format!(
                r#"{{"revision":1,"reservations":[{{"id":"{id}","due_at_ms":10,"title":"a","body":"b","delivered":false}}],"inbox":[]}}"#
            );
            respond(peer, "200 OK", &snapshot).await;
        });
        let (updates, mut display) = watch::channel(Update::connecting());
        let (actions, requests) = mpsc::channel(1);
        let (stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(follow(
            endpoint,
            SESSION.to_owned(),
            Uuid::from_u128(1),
            updates,
            requests,
            stopped,
        ));
        tokio::time::timeout(std::time::Duration::from_secs(4), async {
            loop {
                let ready = display.borrow_and_update().snapshot.is_some();
                if ready {
                    break;
                }
                display.changed().await.unwrap();
            }
        })
        .await
        .unwrap();
        let (reply, mut result) = watch::channel(ChangeResult::Saving);
        actions
            .send(Action::Modify(
                Change::Create(CreateReservation {
                    id,
                    due_at_ms: 10,
                    title: "a".into(),
                    body: "b".into(),
                }),
                Uuid::from_u128(100),
                reply,
            ))
            .await
            .unwrap();
        stale_seen.await.unwrap();
        assert_eq!(*result.borrow(), ChangeResult::Saving);
        actions.send(Action::Refresh).await.unwrap();
        wait_result(&mut result, ChangeResult::Saved).await;
        stop.send(()).unwrap();
        worker.await.unwrap();
        server.await.unwrap();
    }
    #[test]
    fn only_a_fixed_error_envelope_is_trusted() {
        assert_eq!(
            code(br#"{"error":{"code":"unavailable"}}"#),
            Some("unavailable")
        );
        assert_eq!(
            code(br#"{"error":{"code":"outcome_unknown"}}"#),
            Some("outcome_unknown")
        );
        assert_eq!(code(br#"{"error":{"code":"unavailable","extra":1}}"#), None);
        assert_eq!(code(br#"{"error":{"code":"unknown"}}"#), None);
    }
    #[test]
    fn missing_delete_target_does_not_prove_an_unknown_operation() {
        let id = Uuid::from_u128(1);
        let snapshot = Snapshot {
            revision: 1,
            reservations: vec![],
            inbox: vec![],
        };
        assert!(!reconciled(&Change::Remove(id), &snapshot));
        assert!(!reconciled(&Change::Ack(id), &snapshot));
    }
}
