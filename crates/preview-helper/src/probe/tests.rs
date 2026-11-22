use super::*;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::{advance, pause, resume, sleep, timeout};

const OWNER: Uuid = Uuid::from_u128(1);
const VIEWER: Uuid = Uuid::from_u128(2);
const SCOPE: Uuid = Uuid::from_u128(3);
const CONNECTION: Uuid = Uuid::from_u128(4);
const PARENT: &str = "https://operator.test";
const OTHER: &str = "https://other.test";
const WAIT: Duration = Duration::from_secs(3);

fn binding() -> Binding {
    Binding::new(
        OWNER,
        Route::Machine {
            scope_id: SCOPE,
            connection_id: CONNECTION,
        },
        VIEWER,
        PARENT.to_owned(),
    )
    .unwrap()
}

async fn open() -> Probe {
    Probe::listen(binding(), Instant::now() + LIFETIME)
        .await
        .unwrap()
}

fn address(probe: &Probe) -> (Ipv4Addr, u16) {
    (
        Ipv4Addr::LOCALHOST,
        probe
            .locator()
            .origin()
            .rsplit_once(':')
            .unwrap()
            .1
            .parse()
            .unwrap(),
    )
}

fn proof(id: Uuid, bytes: [u8; 32]) -> Proof {
    Proof::parse(json!({"id":id,"secret":URL_SAFE_NO_PAD.encode(bytes)})).unwrap()
}

async fn request(probe: &Probe, text: String) -> String {
    timeout(WAIT, async {
        let mut stream = TcpStream::connect(address(probe)).await.unwrap();
        let _ = stream.write_all(text.as_bytes()).await;
        let mut bytes = Vec::new();
        let result = stream.read_to_end(&mut bytes).await;
        assert!(
            result.is_ok()
                || result.is_err_and(|error| error.kind() == io::ErrorKind::ConnectionReset)
        );
        String::from_utf8(bytes).unwrap()
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn the_probe_serves_only_the_actual_host_and_origin_form_get() {
    let mut probe = open().await;
    let locator = json!(probe.locator());
    assert_eq!(locator.as_object().unwrap().len(), 3);
    assert!(locator.get("secret").is_none());
    let host = &probe.access.host;
    let local_port = address(&probe).1;
    for (verb, target, hosts) in [
        ("GET", PATH.to_owned(), format!("127.0.0.1:{local_port}")),
        ("GET", PATH.to_owned(), "localhost".to_owned()),
        ("GET", PATH.to_owned(), format!("{host}\r\nHost: {host}")),
        ("GET", format!("{PATH}?a=b"), host.clone()),
        ("GET", "/another".to_owned(), host.clone()),
        ("GET", probe.locator().url().to_owned(), host.clone()),
        ("POST", PATH.to_owned(), host.clone()),
    ] {
        let reply = request(
            &probe,
            format!("{verb} {target} HTTP/1.1\r\nHost: {hosts}\r\n\r\n"),
        )
        .await;
        assert!(!reply.starts_with("HTTP/1.1 200"));
        assert!(!reply.contains(MESSAGE_TYPE));
    }
    let reply = request(
        &probe,
        format!("GET /probe HTTP/1.1\r\nHost: {host}\r\n\r\n"),
    )
    .await;
    assert!(reply.starts_with("HTTP/1.1 200"));
    assert!(reply.contains("cache-control: no-store\r\n"));
    assert!(reply.contains("referrer-policy: no-referrer\r\n"));
    assert!(reply.contains("x-content-type-options: nosniff\r\n"));
    assert!(reply.contains(&format!(
        "script-src 'nonce-{}'; frame-ancestors {PARENT};",
        probe.access.nonce
    )));
    assert!(reply.contains(&format!(
        "<script nonce=\"{}\">parent.postMessage(",
        probe.access.nonce
    )));
    assert!(reply.contains(&format!(",\"{PARENT}\");</script>")));
    assert!(reply.contains(&probe.locator().id().to_string()));
    probe.close().await;
}

#[tokio::test]
async fn both_header_lengths_and_the_read_deadline_are_physically_bounded() {
    let mut probe = open().await;
    let host = &probe.access.host;
    let prefix = format!("GET /probe HTTP/1.1\r\nHost: {host}\r\nX-Pad: ");
    let suffix = "\r\n\r\n";
    for size in [HEADER_BYTES, HEADER_BYTES + 1] {
        let text = format!(
            "{prefix}{}{suffix}",
            "x".repeat(size - prefix.len() - suffix.len())
        );
        assert_eq!(text.len(), size);
        let reply = request(&probe, text).await;
        assert_eq!(
            reply.starts_with("HTTP/1.1 200"),
            size == HEADER_BYTES,
            "unexpected status for {size} request bytes: {:?}",
            reply.lines().next()
        );
        assert_eq!(reply.contains(MESSAGE_TYPE), size == HEADER_BYTES);
    }

    let mut stream = TcpStream::connect(address(&probe)).await.unwrap();
    stream
        .write_all(b"GET /probe HTTP/1.1\r\nHost: ")
        .await
        .unwrap();
    timeout(WAIT, async {
        while probe.access.slots.available_permits() != CONNECTIONS - 1 {
            sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    pause();
    advance(HEADER_TIME).await;
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).await.unwrap();
    assert!(!bytes.starts_with(b"HTTP/1.1 200"));
    resume();
    probe.close().await;
}

#[tokio::test]
async fn ready_socket_cannot_read_or_write_at_the_exact_cutoff() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (peer, accepted) = tokio::join!(TcpStream::connect(addr), listener.accept());
    let mut peer = peer.unwrap();
    let stream = accepted.unwrap().0;
    peer.write_all(b"xy").await.unwrap();
    stream.readable().await.unwrap();
    stream.writable().await.unwrap();

    pause();
    let now = Instant::now();
    let mut socket = ProbeIo {
        stream,
        access: Arc::new(Access::new(binding(), addr.port(), now + LIFETIME, None).unwrap()),
        cutoff: now + HEADER_TIME,
        remaining: HEADER_BYTES,
    };
    advance(HEADER_TIME - Duration::from_nanos(1)).await;
    let mut byte = [0];
    socket.read_exact(&mut byte).await.unwrap();
    assert_eq!(byte, *b"x");
    socket.write_all(b"valid").await.unwrap();
    advance(Duration::from_nanos(1)).await;
    assert_eq!(
        socket.read_exact(&mut byte).await.unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
    assert_eq!(
        socket.write_all(b"too late").await.unwrap_err().kind(),
        io::ErrorKind::BrokenPipe
    );
    resume();
    let mut allowed = [0; 5];
    timeout(WAIT, peer.read_exact(&mut allowed))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&allowed, b"valid");
}

#[tokio::test]
async fn the_seventeenth_connection_gets_no_reply_and_a_released_slot_can_be_used() {
    let mut probe = open().await;
    let mut held = Vec::new();
    for _ in 0..CONNECTIONS {
        let mut stream = TcpStream::connect(address(&probe)).await.unwrap();
        stream
            .write_all(b"GET /probe HTTP/1.1\r\nHost: ")
            .await
            .unwrap();
        held.push(stream);
    }
    timeout(WAIT, async {
        while probe.access.slots.available_permits() != 0 {
            sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    let get = format!("GET /probe HTTP/1.1\r\nHost: {}\r\n\r\n", probe.access.host);
    assert!(request(&probe, get.clone()).await.is_empty());
    drop(held.pop());
    timeout(WAIT, async {
        while probe.access.slots.available_permits() != 1 {
            sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    assert!(request(&probe, get).await.starts_with("HTTP/1.1 200"));
    probe.close().await;
    assert_eq!(probe.access.slots.available_permits(), CONNECTIONS);
}

#[tokio::test]
async fn only_the_current_binding_and_proof_can_consume_once() {
    use std::sync::Barrier;

    let mut probe = open().await;
    let id = probe.locator().id();
    let valid = proof(id, probe.access.secret);
    for altered in [
        Binding::new(
            Uuid::from_u128(10),
            binding().route,
            VIEWER,
            PARENT.to_owned(),
        )
        .unwrap(),
        Binding::new(OWNER, Route::Local, VIEWER, PARENT.to_owned()).unwrap(),
        Binding::new(
            OWNER,
            Route::Machine {
                scope_id: SCOPE,
                connection_id: Uuid::from_u128(11),
            },
            VIEWER,
            PARENT.to_owned(),
        )
        .unwrap(),
        Binding::new(
            OWNER,
            binding().route,
            Uuid::from_u128(12),
            PARENT.to_owned(),
        )
        .unwrap(),
        Binding::new(OWNER, binding().route, VIEWER, OTHER.to_owned()).unwrap(),
    ] {
        assert!(!probe.consume(&altered, &valid));
    }
    assert!(!probe.consume(&binding(), &proof(Uuid::from_u128(20), probe.access.secret)));
    let mut wrong = probe.access.secret;
    wrong[0] ^= 1;
    assert!(!probe.consume(&binding(), &proof(id, wrong)));
    let barrier = Barrier::new(3);
    let outcomes = std::thread::scope(|scope| {
        let attempt = || {
            barrier.wait();
            probe.consume(&binding(), &valid)
        };
        let first = scope.spawn(attempt);
        let second = scope.spawn(attempt);
        barrier.wait();
        [first.join().unwrap(), second.join().unwrap()]
    });
    assert_eq!(outcomes.into_iter().filter(|consumed| *consumed).count(), 1);
    assert!(!probe.consume(&binding(), &valid));
    let addr = address(&probe);
    probe.close().await;
    assert_eq!(
        TcpStream::connect(addr).await.unwrap_err().kind(),
        io::ErrorKind::ConnectionRefused
    );
}

#[tokio::test(start_paused = true)]
async fn the_exact_thirtieth_second_is_outside_the_proof_lifetime() {
    for at_deadline in [false, true] {
        let mut probe = open().await;
        let valid = proof(probe.locator().id(), probe.access.secret);
        advance(if at_deadline {
            LIFETIME
        } else {
            LIFETIME - Duration::from_nanos(1)
        })
        .await;
        assert_eq!(probe.consume(&binding(), &valid), !at_deadline);
        probe.close().await;
    }
}

#[tokio::test]
async fn physical_sockets_and_tasks_end_on_close_drop_or_expiry() {
    for cause in [0, 1, 2] {
        let mut probe = open().await;
        let addr = address(&probe);
        let mut open = TcpStream::connect(addr).await.unwrap();
        open.write_all(b"GET /probe HTTP/1.1\r\n").await.unwrap();
        timeout(WAIT, async {
            while probe.access.slots.available_permits() == CONNECTIONS {
                sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
        let slots = probe.access.slots.clone();
        match cause {
            0 => probe.close().await,
            1 => {
                let task = probe.task.take().unwrap();
                drop(probe);
                timeout(WAIT, task).await.unwrap().unwrap();
            }
            _ => {
                pause();
                advance(probe.access.expires - Instant::now()).await;
                timeout(WAIT, probe.task.take().unwrap())
                    .await
                    .unwrap()
                    .unwrap();
                resume();
            }
        }
        assert_eq!(slots.available_permits(), CONNECTIONS);
        assert_eq!(
            TcpStream::connect(addr).await.unwrap_err().kind(),
            io::ErrorKind::ConnectionRefused
        );
        let mut buf = Vec::new();
        timeout(WAIT, open.read_to_end(&mut buf))
            .await
            .unwrap()
            .unwrap();
        assert!(buf.is_empty());
    }
}

pub(super) struct WriteGate {
    pub(super) remaining: usize,
    reached: Option<tokio::sync::oneshot::Sender<()>>,
    blocked: Arc<Mutex<Option<std::task::Waker>>>,
}

impl WriteGate {
    pub(super) fn before_write<'a>(
        &mut self,
        task: &Context<'_>,
        bytes: &'a [u8],
    ) -> Poll<&'a [u8]> {
        if self.remaining != 0 {
            return Poll::Ready(&bytes[..bytes.len().min(self.remaining)]);
        }
        *self.blocked.lock().unwrap() = Some(task.waker().clone());
        if let Some(reached) = self.reached.take() {
            let _ = reached.send(());
        }
        Poll::Pending
    }
}

#[test]
fn binding_only_accepts_a_single_canonical_management_origin() {
    for parent in [
        "https://operator.test;",
        "https://other.test,operator.test",
        "https://operator.test/*",
        "https://operator.test:443",
        "https://operator.test/",
        "http://operator.test",
    ] {
        assert!(Binding::new(OWNER, Route::Local, VIEWER, parent.to_owned()).is_none());
    }
    for parent in [PARENT, "http://localhost:9000", "http://127.0.0.1:8080"] {
        assert!(Binding::new(OWNER, Route::Local, VIEWER, parent.to_owned()).is_some());
    }
}

#[test]
fn ipv6_literal_parent_has_no_representable_frame_ancestor() {
    for parent in ["http://[::1]:8080", "https://[2001:db8::1]:8080"] {
        assert!(
            valid_parent(parent),
            "the shared URL parser must accept the canonical IPv6 origin"
        );
        assert!(Binding::new(OWNER, Route::Local, VIEWER, parent.to_owned()).is_none());
    }
}

#[tokio::test]
async fn revoking_at_physical_write_does_not_leak_the_buffered_body() {
    let prefix = b"HTTP/1.1 200 OK";
    for already_sent in [0, prefix.len()] {
        let mut probe = open().await;
        let (reached, waiting) = tokio::sync::oneshot::channel();
        let blocked = Arc::new(Mutex::new(None));
        *probe.access.writes.lock().unwrap() = Some(WriteGate {
            remaining: already_sent,
            reached: Some(reached),
            blocked: blocked.clone(),
        });
        let mut peer = TcpStream::connect(address(&probe)).await.unwrap();
        peer.write_all(
            format!("GET /probe HTTP/1.1\r\nHost: {}\r\n\r\n", probe.access.host).as_bytes(),
        )
        .await
        .unwrap();
        timeout(WAIT, waiting).await.unwrap().unwrap();

        // Isolate the synchronous write policy from the async socket shutdown,
        // so the latter cannot hide delivery through an unguarded write.
        *probe.access.live.lock().unwrap() = false;
        *probe.access.writes.lock().unwrap() = None;
        blocked.lock().unwrap().take().unwrap().wake();
        let mut bytes = Vec::new();
        timeout(WAIT, peer.read_to_end(&mut bytes))
            .await
            .unwrap()
            .unwrap();
        assert!(
            bytes == prefix[..already_sent],
            "unexpected HTTP bytes after revocation"
        );
        probe.close().await;
    }
}

#[tokio::test]
async fn external_authority_is_held_at_the_actual_response_write() {
    let allowed = Arc::new(Mutex::new(true));
    let fence = {
        let allowed = allowed.clone();
        Arc::new(move |effect: &mut dyn FnMut()| {
            if *allowed.lock().unwrap() {
                effect();
            }
        })
    };
    let mut probe = Probe::listen_with_fence(binding(), Instant::now() + LIFETIME, fence)
        .await
        .unwrap();
    let address = address(&probe);
    let (reached, waiting) = tokio::sync::oneshot::channel();
    let blocked = Arc::new(Mutex::new(None));
    *probe.access.writes.lock().unwrap() = Some(WriteGate {
        remaining: 0,
        reached: Some(reached),
        blocked: blocked.clone(),
    });
    let mut peer = TcpStream::connect(address).await.unwrap();
    peer.write_all(
        format!("GET /probe HTTP/1.1\r\nHost: {}\r\n\r\n", probe.access.host).as_bytes(),
    )
    .await
    .unwrap();
    timeout(WAIT, waiting).await.unwrap().unwrap();
    *allowed.lock().unwrap() = false;
    *probe.access.writes.lock().unwrap() = None;
    blocked.lock().unwrap().take().unwrap().wake();
    let mut received = Vec::new();
    timeout(WAIT, peer.read_to_end(&mut received))
        .await
        .unwrap()
        .unwrap();
    assert!(received.is_empty(), "the revoked owner sent proof bytes");

    let handle = probe.handle();
    assert_eq!(handle.locator(), probe.locator());
    handle.request_stop();
    probe.wait().await;
    assert_eq!(
        TcpStream::connect(address).await.unwrap_err().kind(),
        io::ErrorKind::ConnectionRefused
    );
}
