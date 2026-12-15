//! Actual Unix byte transport tests; no OS/auth/service capability is inferred.
use super::*;
use crate::runtime::bridge::stream::MuxStream;
use sodashitsu_machines::control::{ChannelKind, Role};
use tokio::{
    io::{AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::UnixStream,
};
fn id(n: u128) -> Uuid {
    Uuid::from_u128(0xd0000000000040008000000000000000 | n)
}
struct End {
    handle: Handle,
    owner: Owner,
    events: mpsc::Receiver<Incoming>,
}
async fn prelude() -> (UnixStream, UnixStream, Decoder, Encoder, Decoder, Encoder) {
    let (mut a, mut b) = UnixStream::pair().unwrap();
    let (mut ae, mut be) = (Encoder::new(), Encoder::new());
    let (mut ad, mut bd) = (Decoder::new(), Decoder::new());
    // Inert wire prelude advances both actual directions to seq2. This fixture
    // does not claim to validate OS/auth/Hello; the service host owns that step.
    io::write(
        &mut a,
        &mut ae,
        sodashitsu_machines::wire::Kind::Ping,
        id(1),
        &Control::Ping { id: id(2) }.encode().unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        io::read(&mut b, &mut bd).await.unwrap().unwrap().sequence(),
        1
    );
    io::write(
        &mut b,
        &mut be,
        sodashitsu_machines::wire::Kind::Pong,
        id(1),
        &Control::Pong { id: id(2) }.encode().unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        io::read(&mut a, &mut ad).await.unwrap().unwrap().sequence(),
        1
    );
    (a, b, ad, ae, bd, be)
}
async fn pair() -> (End, End) {
    let (a, b, ad, ae, bd, be) = prelude().await;
    let (ah, ao, ar) = start(Box::new(a), id(1), ad, ae).unwrap();
    let (bh, bo, br) = start(Box::new(b), id(1), bd, be).unwrap();
    (
        End {
            handle: ah,
            owner: ao,
            events: ar,
        },
        End {
            handle: bh,
            owner: bo,
            events: br,
        },
    )
}
async fn open(a: &mut End, b: &mut End, n: u128) -> (MuxStream, MuxStream) {
    open_as(a, b, n, ChannelKind::Http).await
}
async fn open_as(a: &mut End, b: &mut End, n: u128, kind: ChannelKind) -> (MuxStream, MuxStream) {
    let left = a.handle.reserve(id(n)).unwrap();
    a.handle
        .send(
            id(n),
            &Control::Open {
                request_id: id(n + 1000),
                realm_id: id(3),
                kind,
            },
        )
        .unwrap();
    let event = tokio::time::timeout(Duration::from_secs(1), b.events.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.channel_id, id(n));
    assert!(matches!(&event.control,Control::Open{request_id,..}if *request_id==id(n+1000)));
    let right = b.handle.reserve(id(n)).unwrap();
    b.handle
        .send(
            id(n),
            &Control::Opened {
                request_id: id(n + 1000),
            },
        )
        .unwrap();
    event.completion.finish(Ok(()));
    let event = tokio::time::timeout(Duration::from_secs(1), a.events.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(&event.control,Control::Opened{request_id}if *request_id==id(n+1000)));
    a.handle.opened(id(n)).unwrap();
    event.completion.finish(Ok(()));
    (left, right)
}
async fn stop(a: &mut End, b: &mut End) {
    a.owner.stop();
    b.owner.stop();
    let (a, b) = tokio::join!(a.owner.wait(), b.owner.wait());
    assert!(a.physical_joined);
    assert!(b.physical_joined);
}
async fn retired(end: &End) {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if end.handle.0.lock().unwrap().metas.is_empty() {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn actual_duplex_streams_cross_credit_windows_and_close_without_losing_binary_bytes() {
    let (mut a, mut b) = pair().await;
    let (left, right) = open(&mut a, &mut b, 10).await;
    let (ar, mut aw) = tokio::io::split(left);
    let (br, mut bw) = tokio::io::split(right);
    let forward: Vec<_> = (0..300_123).map(|n| (n % 251) as u8).collect();
    let reverse: Vec<_> = (0..230_007).map(|n| (255 - n % 239) as u8).collect();
    let f = forward.clone();
    let r = reverse.clone();
    let send_a = tokio::spawn(async move {
        aw.write_all(&f).await.unwrap();
        aw.shutdown().await.unwrap();
    });
    let send_b = tokio::spawn(async move {
        bw.write_all(&r).await.unwrap();
        bw.shutdown().await.unwrap();
    });
    let read_a = tokio::spawn(async move {
        let mut reader = ar;
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await.unwrap();
        bytes
    });
    let read_b = tokio::spawn(async move {
        let mut reader = br;
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await.unwrap();
        bytes
    });
    let (received_a, received_b) = tokio::time::timeout(Duration::from_secs(5), async {
        send_a.await.unwrap();
        send_b.await.unwrap();
        (read_a.await.unwrap(), read_b.await.unwrap())
    })
    .await
    .unwrap();
    assert_eq!(received_a, reverse);
    assert_eq!(received_b, forward);
    retired(&a).await;
    retired(&b).await;
    assert!(!a.handle.is_closed());
    assert!(!b.handle.is_closed());
    stop(&mut a, &mut b).await;
}
#[tokio::test]
async fn partial_three_byte_credit_progresses_a_real_async_write() {
    let (mut a, mut b) = pair().await;
    let (mut left, mut right) = open(&mut a, &mut b, 11).await;
    left.write_all(&vec![7; 65536]).await.unwrap();
    left.flush().await.unwrap();
    {
        let write = left.write(b"abcdefghij");
        tokio::pin!(write);
        tokio::select! {result=&mut write=>panic!("wrote without consumed credit: {result:?}"),_=tokio::time::sleep(Duration::from_millis(10))=>()};
        let mut three = [0; 3];
        right.read_exact(&mut three).await.unwrap();
        assert_eq!(three, [7; 3]);
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), write)
                .await
                .unwrap()
                .unwrap(),
            3
        );
    }
    drop(left);
    drop(right);
    stop(&mut a, &mut b).await;
}
#[tokio::test]
async fn opened_host_adoption_barrier_precedes_coalesced_following_data() {
    let (mut a, mut b) = pair().await;
    let mut left = a.handle.reserve(id(12)).unwrap();
    a.handle
        .send(
            id(12),
            &Control::Open {
                request_id: id(1012),
                realm_id: id(3),
                kind: ChannelKind::Http,
            },
        )
        .unwrap();
    let event = b.events.recv().await.unwrap();
    let mut right = b.handle.reserve(id(12)).unwrap();
    b.handle
        .send(
            id(12),
            &Control::Opened {
                request_id: id(1012),
            },
        )
        .unwrap();
    event.completion.finish(Ok(()));
    let send = tokio::spawn(async move {
        right.write_all(b"after opened").await.unwrap();
        right.flush().await.unwrap();
        right
    });
    let event = a.events.recv().await.unwrap();
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert!(
        b.handle
            .0
            .lock()
            .unwrap()
            .flow
            .status(id(12))
            .unwrap()
            .opened
    );
    assert!(!a.handle.is_closed());
    assert!(
        !a.handle
            .0
            .lock()
            .unwrap()
            .flow
            .status(id(12))
            .unwrap()
            .opened
    );
    a.handle.opened(id(12)).unwrap();
    event.completion.finish(Ok(()));
    let mut bytes = [0; 12];
    tokio::time::timeout(Duration::from_secs(1), left.read_exact(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&bytes, b"after opened");
    drop(left);
    drop(send.await.unwrap());
    stop(&mut a, &mut b).await;
}
#[tokio::test]
async fn peer_close_wakes_actual_pending_read_and_waits_for_stream_drop() {
    let (mut a, mut b) = pair().await;
    let (mut left, right) = open(&mut a, &mut b, 13).await;
    b.handle.abort_channel(id(13), Reason::Cancelled).unwrap();
    drop(right);
    let mut byte = [0];
    assert!(
        tokio::time::timeout(Duration::from_secs(1), left.read(&mut byte))
            .await
            .unwrap()
            .is_err()
    );
    assert_eq!(a.handle.0.lock().unwrap().flow.len(), 1);
    drop(left);
    retired(&a).await;
    retired(&b).await;
    stop(&mut a, &mut b).await;
}
#[tokio::test]
async fn dropping_host_control_completion_closes_only_that_physical_link() {
    let (mut a, mut b) = pair().await;
    a.handle
        .send_link(&Control::RealmOpen {
            request_id: id(100),
            role: Role::TerminalClient,
        })
        .unwrap();
    let event = b.events.recv().await.unwrap();
    drop(event);
    let result = tokio::time::timeout(Duration::from_secs(1), b.owner.wait())
        .await
        .unwrap();
    assert!(result.physical_joined);
    assert!(b.handle.is_closed());
    a.owner.stop();
    assert!(a.owner.wait().await.physical_joined);
    let (mut other_a, mut other_b) = pair().await;
    let (mut left, mut right) = open(&mut other_a, &mut other_b, 14).await;
    left.write_all(b"alive").await.unwrap();
    let mut bytes = [0; 5];
    right.read_exact(&mut bytes).await.unwrap();
    assert_eq!(&bytes, b"alive");
    drop(left);
    drop(right);
    stop(&mut other_a, &mut other_b).await;
}
#[tokio::test]
async fn control_outbox_is_bounded_and_phase_controls_are_not_host_forged() {
    let (mut a, mut b) = pair().await;
    for n in 0..OUT_CONTROLS {
        a.handle
            .send_link(&Control::RealmOpen {
                request_id: id(100 + n as u128),
                role: Role::Summary,
            })
            .unwrap();
    }
    assert!(matches!(
        a.handle.send_link(&Control::RealmOpen {
            request_id: id(999),
            role: Role::Summary
        }),
        Err(Error::Busy)
    ));
    assert!(
        a.handle
            .send_link(&Control::Window { consumed: 1 })
            .is_err()
    );
    assert!(a.handle.send_link(&Control::Closed).is_err());
    assert!(a.handle.reserve(id(1)).is_err());
    assert!(a.handle.send_link(&Control::Ping { id: id(999) }).is_err());
    stop(&mut a, &mut b).await;
}
#[tokio::test]
async fn cancelling_owner_wait_does_not_remove_actual_join_handles() {
    let (mut a, mut b) = pair().await;
    assert!(
        tokio::time::timeout(Duration::from_millis(5), a.owner.wait())
            .await
            .is_err()
    );
    assert!(a.owner.task.is_some());
    assert!(!a.handle.is_closed());
    stop(&mut a, &mut b).await;
    assert!(a.owner.wait().await.physical_joined);
}
#[tokio::test]
async fn malformed_current_stream_id_and_wrong_link_nonce_are_rejected() {
    for wrong_nonce in [false, true] {
        let (a, mut raw, ad, ae, _, mut re) = prelude().await;
        let (handle, mut owner, _events) = start(Box::new(a), id(1), ad, ae).unwrap();
        let (kind, header, payload) = if wrong_nonce {
            (
                sodashitsu_machines::wire::Kind::Ping,
                id(999),
                Control::Ping { id: id(888) }.encode().unwrap(),
            )
        } else {
            (
                sodashitsu_machines::wire::Kind::Data,
                id(999),
                b"unknown channel".to_vec(),
            )
        };
        io::write(&mut raw, &mut re, kind, header, &payload)
            .await
            .unwrap();
        let result = tokio::time::timeout(Duration::from_secs(1), owner.wait())
            .await
            .unwrap();
        assert_eq!(result.reason, Error::InvalidInput);
        assert!(result.physical_joined);
        assert!(handle.is_closed());
    }
}

#[tokio::test]
async fn normal_peer_close_preserves_consumed_eof_and_already_written_shutdown() {
    let (mut a, mut b) = pair().await;
    let (mut left, mut right) = open(&mut a, &mut b, 20).await;
    left.write_all(b"request").await.unwrap();
    // Start shutdown without waiting for its completion notification.
    let _initial_shutdown = std::future::poll_fn(|cx| {
        std::task::Poll::Ready(std::pin::Pin::new(&mut left).poll_shutdown(cx))
    })
    .await;
    let mut request = Vec::new();
    right.read_to_end(&mut request).await.unwrap();
    assert_eq!(request, b"request");
    right.shutdown().await.unwrap();
    drop(right);
    tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            if a.handle
                .0
                .lock()
                .unwrap()
                .flow
                .status(id(20))
                .unwrap()
                .closing
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let mut byte = [0];
    let eof = left.read(&mut byte).await;
    let shutdown = left.shutdown().await;
    drop(left);
    stop(&mut a, &mut b).await;
    assert!(matches!(eof, Ok(0)), "consumed peer EOF changed into reset");
    assert!(
        shutdown.is_ok(),
        "already-written shutdown changed into reset"
    );
}

struct HalfGate {
    paused: std::sync::atomic::AtomicBool,
    released: std::sync::atomic::AtomicBool,
    waker: AtomicWaker,
}
impl HalfGate {
    fn release(&self) {
        self.released
            .store(true, std::sync::atomic::Ordering::Release);
        self.waker.wake();
    }
}
struct DelayHalfCompletion {
    socket: UnixStream,
    pending: Option<usize>,
    gate: Arc<HalfGate>,
}
impl tokio::io::AsyncRead for DelayHalfCompletion {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buffer: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.socket).poll_read(cx, buffer)
    }
}
impl tokio::io::AsyncWrite for DelayHalfCompletion {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        bytes: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        use std::{sync::atomic::Ordering, task::Poll};
        if let Some(n) = self.pending {
            self.gate.waker.register(cx.waker());
            if !self.gate.released.load(Ordering::Acquire) {
                return Poll::Pending;
            }
            self.pending = None;
            return Poll::Ready(Ok(n));
        }
        let result = std::pin::Pin::new(&mut self.socket).poll_write(cx, bytes);
        if let Poll::Ready(Ok(n)) = result {
            if n == bytes.len()
                && bytes.len() >= 5
                && &bytes[..4] == b"SDB1"
                && bytes[4] == sodashitsu_machines::wire::Kind::HalfClose as u8
            {
                self.pending = Some(n);
                self.gate.paused.store(true, Ordering::Release);
                self.gate.waker.register(cx.waker());
                if !self.gate.released.load(Ordering::Acquire) {
                    return Poll::Pending;
                }
                self.pending = None;
            }
        }
        result
    }
    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.socket).poll_flush(cx)
    }
    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.socket).poll_shutdown(cx)
    }
}
#[tokio::test]
async fn actual_half_close_completion_can_follow_peer_close_without_faulting_link() {
    let (socket, mut raw, decoder, encoder, mut peer_decoder, mut peer_encoder) = prelude().await;
    let gate = Arc::new(HalfGate {
        paused: std::sync::atomic::AtomicBool::new(false),
        released: std::sync::atomic::AtomicBool::new(false),
        waker: AtomicWaker::new(),
    });
    let (handle, mut owner, mut events) = start(
        Box::new(DelayHalfCompletion {
            socket,
            pending: None,
            gate: gate.clone(),
        }),
        id(1),
        decoder,
        encoder,
    )
    .unwrap();
    let mut stream = handle.reserve(id(30)).unwrap();
    handle
        .send(
            id(30),
            &Control::Open {
                request_id: id(1030),
                realm_id: id(3),
                kind: ChannelKind::Http,
            },
        )
        .unwrap();
    assert!(matches!(
        io::read(&mut raw, &mut peer_decoder)
            .await
            .unwrap()
            .unwrap()
            .control()
            .unwrap(),
        Control::Open { .. }
    ));
    io::write(
        &mut raw,
        &mut peer_encoder,
        sodashitsu_machines::wire::Kind::Opened,
        id(30),
        &Control::Opened {
            request_id: id(1030),
        }
        .encode()
        .unwrap(),
    )
    .await
    .unwrap();
    let event = events.recv().await.unwrap();
    handle.opened(id(30)).unwrap();
    event.completion.finish(Ok(()));
    let shutdown = tokio::spawn(async move {
        let result = stream.shutdown().await;
        (stream, result)
    });
    let half = tokio::time::timeout(
        Duration::from_secs(1),
        io::read(&mut raw, &mut peer_decoder),
    )
    .await
    .unwrap()
    .unwrap()
    .unwrap();
    assert_eq!(half.kind(), sodashitsu_machines::wire::Kind::HalfClose);
    assert!(gate.paused.load(std::sync::atomic::Ordering::Acquire));
    io::write(
        &mut raw,
        &mut peer_encoder,
        sodashitsu_machines::wire::Kind::Close,
        id(30),
        &Control::Close {
            reason: Reason::Closed,
        }
        .encode()
        .unwrap(),
    )
    .await
    .unwrap();
    tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            if handle
                .0
                .lock()
                .unwrap()
                .flow
                .status(id(30))
                .unwrap()
                .closing
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(
        !handle
            .0
            .lock()
            .unwrap()
            .flow
            .status(id(30))
            .unwrap()
            .outgoing_eof
    );
    gate.release();
    let closed = tokio::time::timeout(
        Duration::from_secs(1),
        io::read(&mut raw, &mut peer_decoder),
    )
    .await
    .unwrap();
    let (stream, result) = tokio::time::timeout(Duration::from_secs(1), shutdown)
        .await
        .unwrap()
        .unwrap();
    drop(stream);
    let stayed_live = !handle.is_closed();
    owner.stop();
    drop(raw);
    let exit = owner.wait().await;
    assert!(exit.physical_joined);
    assert!(
        result.is_ok(),
        "actual HalfClose completion was rejected after peer Close"
    );
    assert!(
        matches!(closed,Ok(Some(frame))if frame.kind()==sodashitsu_machines::wire::Kind::Closed)
    );
    assert!(stayed_live);
}

struct PauseWrites {
    socket: UnixStream,
    gate: Arc<HalfGate>,
}
impl tokio::io::AsyncRead for PauseWrites {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buffer: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.socket).poll_read(cx, buffer)
    }
}
impl tokio::io::AsyncWrite for PauseWrites {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        bytes: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        use std::sync::atomic::Ordering;
        self.gate.waker.register(cx.waker());
        if !self.gate.released.load(Ordering::Acquire) {
            self.gate.paused.store(true, Ordering::Release);
            return std::task::Poll::Pending;
        }
        std::pin::Pin::new(&mut self.socket).poll_write(cx, bytes)
    }
    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.socket).poll_flush(cx)
    }
    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.socket).poll_shutdown(cx)
    }
}
#[tokio::test]
async fn queued_opened_survives_peer_close_and_host_abort_without_faulting_another_live_channel() {
    use sodashitsu_machines::wire::Kind;
    use std::sync::atomic::Ordering;
    for peer_close in [true, false] {
        let (socket, mut raw, decoder, encoder, mut peer_decoder, mut peer_encoder) =
            prelude().await;
        let gate = Arc::new(HalfGate {
            paused: std::sync::atomic::AtomicBool::new(false),
            released: std::sync::atomic::AtomicBool::new(true),
            waker: AtomicWaker::new(),
        });
        let (handle, mut owner, mut events) = start(
            Box::new(PauseWrites {
                socket,
                gate: gate.clone(),
            }),
            id(1),
            decoder,
            encoder,
        )
        .unwrap();
        let open = Control::Open {
            request_id: id(1040),
            realm_id: id(3),
            kind: ChannelKind::Http,
        };
        io::write(
            &mut raw,
            &mut peer_encoder,
            Kind::Open,
            id(40),
            &open.encode().unwrap(),
        )
        .await
        .unwrap();
        let event = events.recv().await.unwrap();
        let mut live = handle.reserve(id(40)).unwrap();
        handle
            .send(
                id(40),
                &Control::Opened {
                    request_id: id(1040),
                },
            )
            .unwrap();
        event.completion.finish(Ok(()));
        assert_eq!(
            io::read(&mut raw, &mut peer_decoder)
                .await
                .unwrap()
                .unwrap()
                .kind(),
            Kind::Opened
        );
        gate.released.store(false, Ordering::Release);
        handle
            .send_link(&Control::RealmClosed {
                request_id: id(5),
                realm_id: id(6),
            })
            .unwrap();
        tokio::time::timeout(Duration::from_secs(1), async {
            while !gate.paused.load(Ordering::Acquire) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let open = Control::Open {
            request_id: id(1041),
            realm_id: id(3),
            kind: ChannelKind::Http,
        };
        io::write(
            &mut raw,
            &mut peer_encoder,
            Kind::Open,
            id(41),
            &open.encode().unwrap(),
        )
        .await
        .unwrap();
        let event = events.recv().await.unwrap();
        let target = handle.reserve(id(41)).unwrap();
        handle
            .send(
                id(41),
                &Control::Opened {
                    request_id: id(1041),
                },
            )
            .unwrap();
        event.completion.finish(Ok(()));
        if peer_close {
            let close = Control::Close {
                reason: Reason::Cancelled,
            };
            io::write(
                &mut raw,
                &mut peer_encoder,
                Kind::Close,
                id(41),
                &close.encode().unwrap(),
            )
            .await
            .unwrap();
            tokio::time::timeout(Duration::from_secs(1), async {
                loop {
                    if handle
                        .0
                        .lock()
                        .unwrap()
                        .flow
                        .status(id(41))
                        .unwrap()
                        .closing
                    {
                        break;
                    }
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
        } else {
            handle.abort_channel(id(41), Reason::Expired).unwrap();
        }
        drop(target);
        gate.release();
        assert_eq!(
            io::read(&mut raw, &mut peer_decoder)
                .await
                .unwrap()
                .unwrap()
                .kind(),
            Kind::RealmClosed
        );
        let opened = io::read(&mut raw, &mut peer_decoder)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(opened.kind(), Kind::Opened);
        assert_eq!(opened.channel_id(), id(41));
        let close = io::read(&mut raw, &mut peer_decoder)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(close.channel_id(), id(41));
        assert_eq!(
            close.kind(),
            if peer_close {
                Kind::Closed
            } else {
                Kind::Close
            }
        );
        if !peer_close {
            io::write(&mut raw, &mut peer_encoder, Kind::Closed, id(41), b"")
                .await
                .unwrap();
        }
        assert!(!handle.is_closed());
        io::write(
            &mut raw,
            &mut peer_encoder,
            Kind::Data,
            id(40),
            b"still live",
        )
        .await
        .unwrap();
        let mut bytes = [0; 10];
        tokio::time::timeout(Duration::from_secs(1), live.read_exact(&mut bytes))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(&bytes, b"still live");
        assert!(!handle.is_closed());
        drop(live);
        owner.stop();
        assert!(owner.wait().await.physical_joined);
    }
}

#[tokio::test]
async fn rejected_open_acknowledges_actual_crossing_close_without_allocating_or_faulting_live_channel()
 {
    use sodashitsu_machines::{control::ErrorCode, wire::Kind};
    let (socket, mut raw, decoder, encoder, mut peer_decoder, mut peer_encoder) = prelude().await;
    let (handle, mut owner, mut events) = start(Box::new(socket), id(1), decoder, encoder).unwrap();
    let open = Control::Open {
        request_id: id(1040),
        realm_id: id(3),
        kind: ChannelKind::Http,
    };
    io::write(
        &mut raw,
        &mut peer_encoder,
        Kind::Open,
        id(40),
        &open.encode().unwrap(),
    )
    .await
    .unwrap();
    let event = events.recv().await.unwrap();
    let mut live = handle.reserve(id(40)).unwrap();
    handle
        .send(
            id(40),
            &Control::Opened {
                request_id: id(1040),
            },
        )
        .unwrap();
    event.completion.finish(Ok(()));
    assert_eq!(
        io::read(&mut raw, &mut peer_decoder)
            .await
            .unwrap()
            .unwrap()
            .kind(),
        Kind::Opened
    );
    let open = Control::Open {
        request_id: id(1042),
        realm_id: id(3),
        kind: ChannelKind::Http,
    };
    io::write(
        &mut raw,
        &mut peer_encoder,
        Kind::Open,
        id(42),
        &open.encode().unwrap(),
    )
    .await
    .unwrap();
    let event = events.recv().await.unwrap();
    handle.reject_incoming(id(42)).unwrap();
    handle
        .send(
            id(42),
            &Control::Error {
                request_id: id(1042),
                code: ErrorCode::Busy,
            },
        )
        .unwrap();
    event.completion.finish(Ok(()));
    // The caller cancels before observing our definitive Error. No B stream/job
    // was ever allocated, and the following Closed acknowledges a real Close.
    let close = Control::Close {
        reason: Reason::Cancelled,
    };
    io::write(
        &mut raw,
        &mut peer_encoder,
        Kind::Close,
        id(42),
        &close.encode().unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        io::read(&mut raw, &mut peer_decoder)
            .await
            .unwrap()
            .unwrap()
            .kind(),
        Kind::Error
    );
    let ack = io::read(&mut raw, &mut peer_decoder)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ack.kind(), Kind::Closed);
    assert_eq!(ack.channel_id(), id(42));
    assert!(handle.0.lock().unwrap().flow.status(id(42)).is_err());
    assert_eq!(handle.0.lock().unwrap().flow.len(), 1);
    io::write(
        &mut raw,
        &mut peer_encoder,
        Kind::Data,
        id(40),
        b"still live",
    )
    .await
    .unwrap();
    let mut bytes = [0; 10];
    tokio::time::timeout(Duration::from_secs(1), live.read_exact(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&bytes, b"still live");
    assert!(!handle.is_closed());
    drop(live);
    owner.stop();
    assert!(owner.wait().await.physical_joined);
}

enum WriteRevocation {
    Fence,
    Abort,
    RunAfterCheck,
    AuthorityAfterCheck,
    DeadlineDuringAuthorization,
}

async fn cancelled_outgoing_bytes_are_not_delivered(revocation: WriteRevocation) {
    use std::sync::atomic::{AtomicBool, Ordering};

    let (mut a, mut b) = pair().await;
    let (mut pending, mut denied) = open(&mut a, &mut b, 82).await;
    let (mut independent, mut accepted) = open(&mut a, &mut b, 83).await;
    let current = Arc::new(AtomicBool::new(true));
    let run_gate = matches!(revocation, WriteRevocation::RunAfterCheck)
        .then(|| Arc::new(crate::runtime::lifecycle::RunSendGate::default()));
    let authority = matches!(revocation, WriteRevocation::AuthorityAfterCheck);
    let expires = matches!(revocation, WriteRevocation::DeadlineDuringAuthorization);
    let live_authority = Arc::new(std::sync::Mutex::new(true));
    let fence = Arc::new(SendFence {
        after_data_check: None,
        check: Box::new({
            let current = current.clone();
            let run_gate = run_gate.clone();
            let live_authority = live_authority.clone();
            move || {
                let allowed = current.load(Ordering::Acquire);
                if let Some(gate) = &run_gate {
                    // The authorization read succeeds while the run closes before the poll.
                    gate.close();
                }
                if authority {
                    *live_authority.lock().unwrap() = false;
                }
                allowed
            }
        }),
        run_gate,
        physical_write: (authority || expires).then(|| {
            let deadline = Instant::now()
                + if expires {
                    Duration::from_millis(40)
                } else {
                    Duration::from_secs(3)
                };
            PhysicalWrite {
                deadline: Some(deadline),
                authorize: Box::new(move |write| {
                    let current = live_authority.lock().unwrap();
                    if expires {
                        let remaining = deadline.saturating_duration_since(Instant::now());
                        std::thread::sleep(remaining + Duration::from_millis(1));
                    }
                    (*current).then(write)
                }),
            }
        }),
    });
    pending.install_send_fence(&fence).unwrap();
    // Both operations complete on the first poll in this test's executor.
    // The application bytes are queued before the physical writer can run.
    pending.write_all(b"must not forward").await.unwrap();
    let queued_only = !pending.outbound_data_started();
    match revocation {
        WriteRevocation::Fence => current.store(false, Ordering::Release),
        WriteRevocation::Abort => pending.abort_unsent(),
        WriteRevocation::RunAfterCheck
        | WriteRevocation::AuthorityAfterCheck
        | WriteRevocation::DeadlineDuringAuthorization => {}
    }
    independent.write_all(b"independent").await.unwrap();
    let mut bytes = [0u8; 32];
    let denied_result = tokio::time::timeout(Duration::from_secs(1), denied.read(&mut bytes)).await;
    let mut result = [0u8; 11];
    let unrelated =
        tokio::time::timeout(Duration::from_secs(1), accepted.read_exact(&mut result)).await;
    let never_written = !pending.outbound_data_started();
    drop(pending);
    drop(denied);
    drop(independent);
    drop(accepted);
    stop(&mut a, &mut b).await;
    assert!(
        queued_only,
        "queued data is still before the physical send boundary"
    );
    assert!(
        never_written,
        "purged data never reached the physical send boundary"
    );
    assert!(matches!(denied_result, Ok(Err(_)) | Ok(Ok(0))));
    assert!(matches!(unrelated, Ok(Ok(_))) && &result == b"independent");
}

#[tokio::test]
async fn physical_write_checks_currentness_before_sending_queued_data() {
    cancelled_outgoing_bytes_are_not_delivered(WriteRevocation::Fence).await;
}

#[tokio::test]
async fn abort_purges_queued_data_without_stopping_unrelated_channels() {
    cancelled_outgoing_bytes_are_not_delivered(WriteRevocation::Abort).await;
}

#[tokio::test]
async fn run_revocation_between_authorization_and_physical_poll_discards_the_unsent_frame() {
    cancelled_outgoing_bytes_are_not_delivered(WriteRevocation::RunAfterCheck).await;
}

#[tokio::test]
async fn authority_revocation_after_check_cannot_reach_the_physical_poll() {
    cancelled_outgoing_bytes_are_not_delivered(WriteRevocation::AuthorityAfterCheck).await;
}

#[tokio::test]
async fn physical_poll_checks_deadline_after_acquiring_authority() {
    cancelled_outgoing_bytes_are_not_delivered(WriteRevocation::DeadlineDuringAuthorization).await;
}

#[tokio::test]
async fn desktop_source_retirement_discards_queued_bytes_before_real_mux_write() {
    use crate::runtime::{
        bridge::service_tests::Fixture,
        desktop_share::{slot::WriteSlot, worker::SourceGate},
    };
    use sodashitsu_protocol::desktop_view::{Policy, SettingsSnapshot};
    let fixture = Fixture::new().await;
    let peer = fixture.peer().await;
    let shared = fixture.shared();
    let link = Uuid::new_v4();
    let realm = fixture
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap()
        .realm_id;
    let actor = fixture.realms.actor(link, realm).unwrap();
    let lease = shared
        .clients
        .register(&shared.auth, actor.secret().unwrap())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    let snapshot = SettingsSnapshot {
        revision: Some(Uuid::new_v4()),
        policy: Policy {
            enabled: true,
            allow_input: true,
            allow_clipboard: false,
            allow_audio: false,
        },
    };
    let (_policy, observed) = tokio::sync::watch::channel(snapshot.clone());
    let (_source, observed_source) = tokio::sync::watch::channel((Uuid::new_v4(), false));
    let (_available, availability) = tokio::sync::watch::channel(true);
    let gate = SourceGate::new(
        grant,
        Some(actor.downgrade()),
        observed,
        snapshot,
        availability,
        observed_source,
    )
    .unwrap();
    let slot = WriteSlot::default();
    assert!(slot.arm(gate.clone()));
    let (mut a, mut b) = pair().await;
    let (mut pending, mut denied) = open_as(&mut a, &mut b, 84, ChannelKind::Desktop).await;
    let (mut independent, mut accepted) = open(&mut a, &mut b, 85).await;
    let fence = Arc::new(SendFence {
        after_data_check: None,
        check: Box::new(|| true),
        run_gate: None,
        physical_write: Some(PhysicalWrite {
            deadline: None,
            authorize: Box::new(move |poll| slot.authorize(poll)),
        }),
    });
    pending.install_send_fence(&fence).unwrap();
    pending.write_all(b"old desktop frame").await.unwrap();
    assert!(!pending.outbound_data_started());
    gate.retire();
    independent.write_all(b"unrelated").await.unwrap();
    let mut denied_bytes = [0u8; 32];
    let denied_result =
        tokio::time::timeout(Duration::from_secs(1), denied.read(&mut denied_bytes)).await;
    let mut bytes = [0u8; 9];
    let other = tokio::time::timeout(Duration::from_secs(1), accepted.read_exact(&mut bytes)).await;
    assert!(!pending.outbound_data_started());
    assert!(matches!(denied_result, Ok(Err(_)) | Ok(Ok(0))));
    assert!(matches!(other, Ok(Ok(_))) && &bytes == b"unrelated");
    drop((pending, denied, independent, accepted));
    stop(&mut a, &mut b).await;
    drop((gate, fence, lease, actor, peer, shared));
    fixture.finish().await;
}

#[tokio::test]
async fn cdp_old_share_queued_bytes_cannot_pass_replacement_share_or_other_channel() {
    use crate::runtime::{
        bridge::service_tests::Fixture,
        cdp_share::authority::{ShareLife, ViewerLife, WriteSlot},
    };
    use std::sync::Mutex;
    let fixture = Fixture::new().await;
    let peer = fixture.peer().await;
    let shared = fixture.shared();
    let link = Uuid::new_v4();
    let realm = fixture
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap()
        .realm_id;
    let actor = fixture.realms.actor(link, realm).unwrap();
    let lease = shared
        .clients
        .register(&shared.auth, actor.secret().unwrap())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    let viewer = ViewerLife::new(grant, Some(actor.downgrade()));
    let source = Arc::new(Mutex::new(true));
    let old = ShareLife::new(
        viewer.clone(),
        source.clone(),
        shared.cdp.owner.store.observe_available(),
    );
    let slot = WriteSlot::default();
    assert!(slot.arm_viewer(viewer.clone()));
    assert!(slot.arm(old.clone()));
    let (mut a, mut b) = pair().await;
    let (mut pending, mut denied) = open_as(&mut a, &mut b, 86, ChannelKind::Cdp).await;
    let (mut independent, mut accepted) = open(&mut a, &mut b, 87).await;
    let test_slot = slot.clone();
    let fence = Arc::new(SendFence {
        after_data_check: None,
        check: Box::new(|| true),
        run_gate: None,
        physical_write: Some(PhysicalWrite {
            deadline: None,
            authorize: Box::new(move |poll| test_slot.authorize(poll)),
        }),
    });
    pending.install_send_fence(&fence).unwrap();
    pending.write_all(b"old cdp frame").await.unwrap();
    assert!(!pending.outbound_data_started());
    old.retire();
    let next = ShareLife::new(
        viewer.clone(),
        source,
        shared.cdp.owner.store.observe_available(),
    );
    assert!(!slot.arm(next));
    independent.write_all(b"unrelated").await.unwrap();
    let mut denied_bytes = [0u8; 32];
    let denied_result =
        tokio::time::timeout(Duration::from_secs(1), denied.read(&mut denied_bytes)).await;
    let mut bytes = [0u8; 9];
    let other = tokio::time::timeout(Duration::from_secs(1), accepted.read_exact(&mut bytes)).await;
    assert!(!pending.outbound_data_started());
    assert!(matches!(denied_result, Ok(Err(_)) | Ok(Ok(0))));
    assert!(matches!(other, Ok(Ok(_))) && &bytes == b"unrelated");
    drop((pending, denied, independent, accepted));
    stop(&mut a, &mut b).await;
    drop((old, slot, fence, viewer, lease, actor, peer, shared));
    fixture.finish().await;
}

#[tokio::test(flavor = "current_thread")]
async fn cdp_retirement_waiter_is_woken_with_concurrent_stream_reader() {
    use std::{
        future::Future,
        pin::Pin,
        sync::atomic::{AtomicUsize, Ordering},
        task::{Context, Poll, Wake, Waker},
    };
    use tokio::io::{AsyncRead, ReadBuf};
    struct Counter(AtomicUsize);
    impl Wake for Counter {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
        fn wake_by_ref(self: &Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let (mut a, mut b) = pair().await;
    let (mut stream, peer) = open_as(&mut a, &mut b, 87, ChannelKind::Cdp).await;
    let mut retired = Box::pin(stream.retired());
    let counter = Arc::new(Counter(AtomicUsize::new(0)));
    let waker = Waker::from(counter.clone());
    let mut retirement_context = Context::from_waker(&waker);
    assert!(matches!(
        retired.as_mut().poll(&mut retirement_context),
        Poll::Pending
    ));
    let mut read_context = Context::from_waker(futures_util::task::noop_waker_ref());
    let mut bytes = [0u8; 1];
    let mut buf = ReadBuf::new(&mut bytes);
    assert!(matches!(
        Pin::new(&mut stream).poll_read(&mut read_context, &mut buf),
        Poll::Pending
    ));
    // No await occurs between the competing registrations and the actual
    // synchronous owner close, so a shared AtomicWaker loses this wake.
    a.owner.stop();
    let woke = counter.0.load(Ordering::SeqCst) > 0;
    let result = retired.as_mut().poll(&mut retirement_context);
    drop((retired, stream, peer));
    stop(&mut a, &mut b).await;
    assert!(woke, "retirement observer was not woken by owner close");
    assert!(matches!(result, Poll::Ready(false)));
}

#[tokio::test]
async fn graph_profile_retirement_fences_queued_bytes_and_keeps_other_channel_live() {
    use crate::runtime::machines::scope::Epoch;
    let epoch = Epoch::new(Uuid::new_v4()).unwrap();
    let (mut a, mut b) = pair().await;
    let (mut pending, mut denied) = open_as(&mut a, &mut b, 91, ChannelKind::GraphAgent).await;
    let (mut independent, mut accepted) = open(&mut a, &mut b, 92).await;
    let guard = epoch.clone();
    let fence = Arc::new(SendFence {
        after_data_check: None,
        check: Box::new(|| true),
        run_gate: None,
        physical_write: Some(PhysicalWrite {
            deadline: None,
            authorize: Box::new(move |poll| guard.while_current(|| Some(poll()))),
        }),
    });
    pending.install_send_fence(&fence).unwrap();
    pending.write_all(b"old graph input").await.unwrap();
    assert!(!pending.outbound_data_started());
    epoch.invalidate();
    independent.write_all(b"unrelated").await.unwrap();
    let mut denied_bytes = [0u8; 32];
    let denied_result =
        tokio::time::timeout(Duration::from_secs(1), denied.read(&mut denied_bytes)).await;
    let mut bytes = [0u8; 9];
    let other = tokio::time::timeout(Duration::from_secs(1), accepted.read_exact(&mut bytes)).await;
    assert!(!pending.outbound_data_started());
    assert!(matches!(denied_result, Ok(Err(_)) | Ok(Ok(0))));
    assert!(matches!(other, Ok(Ok(_))) && &bytes == b"unrelated");
    drop((pending, denied, independent, accepted, fence));
    stop(&mut a, &mut b).await;
}
