use super::*;
use crate::runtime::{
    bridge::stream::MuxStream,
    pane_invocation::{Authenticated, test_reporter::prompt_reporter},
    questions::{Opened, Pending},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_util::SinkExt;
use serde_json::{Value, json};
use sodashitsu_protocol::{
    pane_invocation::{Capability, Operation, Request},
    pane_question::{ANSWER_BYTES, Definition, MEDIA_CHUNK_BYTES, Outcome},
};
use std::{
    io,
    pin::Pin as IoPin,
    sync::atomic::{AtomicU8, Ordering},
    task::{Context, Poll},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::UnixStream,
};
use tokio_tungstenite::tungstenite::{Message, handshake::client::Request as Upgrade};

const WAIT: Duration = Duration::from_secs(4);

struct ObservePhysicalData {
    socket: UnixStream,
    // 0 before the cut, 1 when revoked, 2 if bytes began after revocation.
    cut: Arc<AtomicU8>,
}

impl AsyncRead for ObservePhysicalData {
    fn poll_read(
        mut self: IoPin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        IoPin::new(&mut self.socket).poll_read(cx, buf)
    }
}

impl AsyncWrite for ObservePhysicalData {
    fn poll_write(
        mut self: IoPin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = IoPin::new(&mut self.socket).poll_write(cx, bytes);
        if matches!(written, Poll::Ready(Ok(count)) if count > 0)
            && bytes.starts_with(&[
                b'S',
                b'D',
                b'B',
                b'1',
                sodashitsu_machines::wire::Kind::Data as u8,
            ])
        {
            let _ = self
                .cut
                .compare_exchange(1, 2, Ordering::AcqRel, Ordering::Acquire);
        }
        written
    }

    fn poll_flush(mut self: IoPin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        IoPin::new(&mut self.socket).poll_flush(cx)
    }

    fn poll_shutdown(mut self: IoPin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        IoPin::new(&mut self.socket).poll_shutdown(cx)
    }
}

pub(super) fn protocol(mut request: Upgrade) -> Upgrade {
    request
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    request
}

pub(super) async fn browser(
    a: &AgentHttpFixture,
    scope: &Pin,
) -> WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>> {
    let path = format!(
        "ws://{}/api/v1/machine-channels/{}/ws/{}",
        a.server.address(),
        scope.id(),
        scope.connection()
    );
    let mut upgrade = protocol(path.into_client_request().unwrap());
    for (name, value) in [("cookie", a.cookie.as_str()), ("origin", &a.server.url())] {
        upgrade.headers_mut().insert(name, value.parse().unwrap());
    }
    let (mut socket, _) = tokio_tungstenite::connect_async(upgrade).await.unwrap();
    assert_eq!(event(&mut socket).await["event"], "welcome");
    socket
}

async fn directly_to_b(scope: &Pin, caller: &CallerGrant) -> WebSocketStream<MuxStream> {
    let stream = scope.open(caller, ChannelKind::Ws).await.unwrap();
    let upgrade = protocol(
        "ws://machine.invalid/api/v1/ws"
            .into_client_request()
            .unwrap(),
    );
    let (mut socket, _) = tokio_tungstenite::client_async(upgrade, stream)
        .await
        .unwrap();
    assert_eq!(event(&mut socket).await["event"], "welcome");
    socket
}

async fn question(b: &AgentHttpFixture) -> Pending {
    open_question(b, None).await
}

async fn open_question(b: &AgentHttpFixture, image: Option<&std::path::Path>) -> Pending {
    let scope = prompt_reporter(b, b.pane, b.run).await;
    let request = Request {
        target: scope.target,
        capability: Capability::new(*scope.capability.bytes()),
        operation: Operation::Ask,
    };
    let shared = &b.server.shared;
    let author = shared
        .panes
        .question_author(Authenticated::for_test(request, Instant::now() + WAIT))
        .await
        .unwrap();
    let mut definition = json!({"title":"From B","questions":[
        {"id":"draft","type":"edit","label":"Draft","required":true},
        {"id":"notes","type":"edit","label":"Notes","required":true}
    ]});
    if let Some(image) = image {
        definition["questions"].as_array_mut().unwrap().push(json!({
            "id":"photo","type":"single","label":"Photo","required":false,
            "options":[{"value":"photo","label":"Photo","image":image}]
        }));
    }
    let (form, sources) = Definition::parse(definition.to_string().as_bytes())
        .unwrap()
        .into_parts();
    let ends = Instant::now() + Duration::from_secs(20);
    let (media, _slot) = if sources.is_empty() {
        (None, None)
    } else {
        let slot = Arc::new(shared.questions.reserve_socket(&author).unwrap());
        let media = shared
            .questions
            .media
            .prepare(sources, ends, slot.clone())
            .await
            .unwrap();
        (Some(media), Some(slot))
    };
    let Opened::Pending(pending) = shared.questions.open(author, ends, form, media).unwrap() else {
        panic!("B has a subscribed screen");
    };
    pending
}

pub(super) async fn event(
    socket: &mut WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
) -> Value {
    let value = tokio::time::timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    serde_json::from_str(value.to_text().unwrap()).unwrap()
}

pub(super) async fn reply(
    socket: &mut WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    id: u32,
) -> Value {
    tokio::time::timeout(WAIT, async {
        loop {
            let value = event(socket).await;
            if value["id"] == id {
                return value;
            }
        }
    })
    .await
    .unwrap()
}

pub(super) async fn send(
    socket: &mut WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    raw: String,
) {
    socket.send(Message::Text(raw.into())).await.unwrap();
}

pub(super) async fn close_without_reply(
    socket: &mut WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
) {
    let next = tokio::time::timeout(WAIT, socket.next()).await.unwrap();
    assert!(
        matches!(next, None | Some(Err(_)) | Some(Ok(Message::Close(_)))),
        "unexpected frame: {next:?}"
    );
}

pub(super) fn request(id: u32, method: &str, params: Value) -> String {
    json!({"id":id,"method":method,"params":params}).to_string()
}

async fn subscribe(socket: &mut WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>) -> Value {
    send(socket, r#"{"id":1,"method":"question_subscribe"}"#.into()).await;
    reply(socket, 1).await["result"]["questions"].clone()
}

fn response(question: &Value, answers: Value) -> Value {
    json!({"id":question["id"],"run_id":question["origin"]["run_id"],"action":"answer","answers":answers})
}

#[tokio::test]
async fn actual_scoped_pane_questions_use_only_the_answer_budget_on_both_websockets() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let service = a.server.shared.machines.get().unwrap();
    let scope = service
        .scopes
        .open(&grant, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let mut socket = browser(&a, &scope).await;
    assert_eq!(subscribe(&mut socket).await, json!([]));
    let image = b.root.join("image-on-b.png");
    let mut bytes = vec![14; MEDIA_CHUNK_BYTES + 3];
    bytes[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
    std::fs::write(&image, &bytes).unwrap();
    let pending = open_question(&b, Some(&image)).await;
    assert_eq!(event(&mut socket).await["event"], "questions_changed");
    send(&mut socket, r#"{"id":2,"method":"question_list"}"#.into()).await;
    let listed = reply(&mut socket, 2).await;
    let current = &listed["result"]["questions"][0];
    for (index, offset) in [0, MEDIA_CHUNK_BYTES].into_iter().enumerate() {
        let rpc = 20 + index as u32;
        send(&mut socket, request(rpc, "question_media_read", json!({
            "question_id":current["id"], "run_id":current["origin"]["run_id"], "media_id":0,"offset":offset,
        }))).await;
        let received = reply(&mut socket, rpc).await;
        let chunk = &received["result"];
        assert_eq!(chunk["question_id"], current["id"]);
        assert_eq!(chunk["run_id"], current["origin"]["run_id"]);
        assert_eq!(chunk["offset"], offset);
        assert_eq!(chunk["total"], bytes.len());
        let decoded = URL_SAFE_NO_PAD
            .decode(chunk["data_base64"].as_str().unwrap())
            .unwrap();
        assert_eq!(
            decoded,
            bytes[offset..bytes.len().min(offset + MEDIA_CHUNK_BYTES)]
        );
    }

    let mut invalid = json!({"draft":"操".repeat(8_000),"notes":"舵".repeat(8_000)});
    let remaining = ANSWER_BYTES + 1 - invalid.to_string().len();
    invalid["notes"] = json!(format!(
        "{}{}",
        invalid["notes"].as_str().unwrap(),
        "b".repeat(remaining)
    ));
    assert_eq!(invalid.to_string().len(), ANSWER_BYTES + 1);
    let too_large = request(3, "question_respond", response(current, invalid));
    assert!(too_large.len() <= ANSWER_BYTES + 256);
    send(&mut socket, too_large.clone()).await;
    assert_eq!(
        reply(&mut socket, 3).await["error"]["code"],
        "invalid_request"
    );

    let mut oversized = too_large;
    oversized.push_str(&" ".repeat(ANSWER_BYTES + 257 - oversized.len()));
    for endpoint in ["A", "B"] {
        if endpoint == "A" {
            let mut extra = browser(&a, &scope).await;
            send(&mut extra, oversized.clone()).await;
            close_without_reply(&mut extra).await;
        } else {
            let mut extra = directly_to_b(&scope, &grant).await;
            send(&mut extra, oversized.clone()).await;
            close_without_reply(&mut extra).await;
        }
    }

    for method in ["pane_input", "state_read", "question_media_read"] {
        let mut extra = browser(&a, &scope).await;
        let mut raw = if method == "pane_input" {
            request(
                99,
                method,
                json!({"pane_id":b.pane,"run_id":b.run,"data_base64":"c2hvdWxkLW5ldmVyLWVjaG8K"}),
            )
        } else if method == "question_media_read" {
            request(
                99,
                method,
                json!({"question_id":current["id"],"run_id":b.run,"media_id":0,"offset":0}),
            )
        } else {
            r#"{"id":99,"method":"state_read"}"#.into()
        };
        raw.push_str(&" ".repeat(16_385 - raw.len()));
        assert_eq!(raw.len(), 16_385);
        let forwarded = Arc::new(std::sync::atomic::AtomicBool::new(false));
        service.relay.after_next_data_check({
            let forwarded = forwarded.clone();
            move || forwarded.store(true, std::sync::atomic::Ordering::Release)
        });
        send(&mut extra, raw).await;
        close_without_reply(&mut extra).await;
        assert!(
            !forwarded.load(std::sync::atomic::Ordering::Acquire),
            "{method} entered the SSH write path"
        );
        // Consume the one-shot witness using the ordinary operator-free ping.
        send(&mut socket, r#"{"id":4,"method":"ping"}"#.into()).await;
        assert_eq!(reply(&mut socket, 4).await["result"]["pong"], true);
        assert!(forwarded.load(std::sync::atomic::Ordering::Acquire));
    }

    socket.send(Message::Ping(vec![3, 7].into())).await.unwrap();
    let pong = tokio::time::timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(pong, Message::Pong(vec![3, 7].into()));

    let answers = json!({"draft":"操".repeat(5_000),"notes":"舵".repeat(5_000)});
    let raw = request(5, "question_respond", response(current, answers.clone()));
    assert!(raw.len() > 30_000);
    send(&mut socket, raw).await;
    assert_eq!(reply(&mut socket, 5).await["result"]["accepted"], true);
    let outcome = tokio::time::timeout(WAIT, pending.wait())
        .await
        .unwrap()
        .unwrap();
    let Outcome::Answered { .. } = outcome else {
        panic!("expected B's accepted answer");
    };
    let decoded: Value = serde_json::from_slice(&outcome.encode().unwrap()).unwrap();
    assert_eq!(decoded["answers"], answers);

    drop(socket);
    a.finish().await;
    link.stop();
    assert!(wire.wait().await.complete);
    b.finish().await;
}

#[tokio::test]
async fn actual_scoped_pane_questions_recheck_both_transports_at_acceptance() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let cut = Arc::new(AtomicU8::new(0));
    let (peer, caps, nonce, mux, owner, incoming) =
        test_client::attach_with_io(b.config.state_dir.clone(), |socket| {
            Box::new(ObservePhysicalData {
                socket,
                cut: cut.clone(),
            })
        })
        .await
        .unwrap();
    let (link, mut wire) = link::start_wire(peer, caps, nonce, mux, owner, incoming).unwrap();
    let service = a.server.shared.machines.get().unwrap();
    let upstream = Epoch::new(id()).unwrap();
    let scope = service
        .scopes
        .open(&grant, &upstream, link.clone())
        .await
        .unwrap();
    let mut socket = browser(&a, &scope).await;
    assert_eq!(subscribe(&mut socket).await, json!([]));
    let pending = question(&b).await;
    assert_eq!(event(&mut socket).await["event"], "questions_changed");
    send(&mut socket, r#"{"id":2,"method":"question_list"}"#.into()).await;
    let listed = reply(&mut socket, 2).await;
    let current = &listed["result"]["questions"][0];
    service.relay.after_next_data_check({
        let upstream = upstream.clone();
        let cut = cut.clone();
        move || {
            upstream.invalidate();
            cut.store(1, Ordering::Release);
        }
    });
    send(
        &mut socket,
        request(
            3,
            "question_respond",
            response(current, json!({"draft":"old","notes":"old"})),
        ),
    )
    .await;
    close_without_reply(&mut socket).await;
    assert!(scope.check(&grant).is_err());
    assert_eq!(
        cut.swap(0, Ordering::AcqRel),
        1,
        "a stale answer reached the physical bridge writer"
    );

    let downstream = Epoch::new(id()).unwrap();
    let scope = service
        .scopes
        .open(&grant, &downstream, link.clone())
        .await
        .unwrap();
    let mut socket = browser(&a, &scope).await;
    assert_eq!(subscribe(&mut socket).await, json!([current]));
    service.relay.after_next_browser_check({
        let downstream = downstream.clone();
        move || downstream.invalidate()
    });
    send(
        &mut socket,
        request(4, "question_read", json!({"id":current["id"]})),
    )
    .await;
    close_without_reply(&mut socket).await;
    assert!(scope.check(&grant).is_err());

    let scope = service
        .scopes
        .open(&grant, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let mut socket = browser(&a, &scope).await;
    assert_eq!(subscribe(&mut socket).await, json!([current]));
    let answers = json!({"draft":"current","notes":"current"});
    send(
        &mut socket,
        request(5, "question_respond", response(current, answers.clone())),
    )
    .await;
    assert_eq!(reply(&mut socket, 5).await["result"]["accepted"], true);
    let outcome = tokio::time::timeout(WAIT, pending.wait())
        .await
        .unwrap()
        .unwrap();
    let decoded: Value = serde_json::from_slice(&outcome.encode().unwrap()).unwrap();
    assert_eq!(decoded["answers"], answers);
    drop(socket);
    a.finish().await;
    link.stop();
    assert!(wire.wait().await.complete);
    b.finish().await;
}
