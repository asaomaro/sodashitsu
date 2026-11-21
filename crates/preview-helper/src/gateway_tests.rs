use super::*;
use crate::fixture::{pair, welcome};
use futures_util::{SinkExt, StreamExt};
use sodashitsu_protocol::web_preview::{Target, offers, preparations};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::{mpsc, oneshot},
    time::{sleep, timeout},
};
use tokio_tungstenite::tungstenite::Message;

const FIRST: Uuid = Uuid::from_u128(16);
const SECOND: Uuid = Uuid::from_u128(17);

fn work(id: Option<Uuid>, target: Target) -> Value {
    let job = id.map(|id| {
        json!({
            "request_id":id,
            "app":{"id":Uuid::from_u128(19),"generation":Uuid::from_u128(20),
                "pane_id":target.pane_id,"workspace_id":target.workspace_id,"run_id":target.run_id,
                "name":"fixture","port":5173,"state":"registered"}
        })
    });
    json!({"job":job})
}

async fn bootstrap(host: &str) -> io::Result<String> {
    let port = host.rsplit_once(':').unwrap().1.parse::<u16>().unwrap();
    let mut tcp = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)).await?;
    let request = format!(
        "GET /.soda-preview/bootstrap HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    );
    tcp.write_all(request.as_bytes()).await?;
    let mut response = String::new();
    tcp.read_to_string(&mut response).await?;
    Ok(response)
}

async fn until_closed(host: &str) {
    timeout(Duration::from_secs(3), async {
        while bootstrap(host)
            .await
            .is_ok_and(|reply| reply.starts_with("HTTP/1.1 200"))
        {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn helper_publishes_reachable_endpoints_removes_only_a_missing_display_and_finishes_on_signal()
 {
    let lease = Lease {
        viewer_id: Uuid::from_u128(10),
        helper_id: Uuid::from_u128(11),
    };
    let target = Target {
        pane_id: Uuid::from_u128(12),
        run_id: Uuid::from_u128(13),
        workspace_id: Uuid::from_u128(14),
    };
    let origin = "https://browser.test";
    let (advertised, mut listeners) = mpsc::channel(2);
    let gone = Arc::new(AtomicBool::new(false));
    let remote = gone.clone();
    let (socket, peer) = pair(welcome(), move |mut socket| async move {
        let mut jobs = [FIRST, SECOND].into_iter();
        let mut active = Vec::new();
        while let Some(Ok(Message::Text(text))) = socket.next().await {
            let request: Value = serde_json::from_str(&text).unwrap();
            let params = request["params"].clone();
            let result = match request["method"].as_str().unwrap() {
                "preview_helper_attach" => {
                    assert_eq!(params, json!({"viewer_id":lease.viewer_id}));
                    json!(Attached {
                        lease,
                        target,
                        origin: origin.to_owned()
                    })
                }
                preparations::WORK => {
                    assert_eq!(params, json!(lease));
                    work(jobs.next(), target)
                }
                "preview_helper_ready" => {
                    let parsed = offers::Request::parse(offers::Method::Ready, params).unwrap();
                    let offers::Request::Ready {
                        lease: assigned,
                        request_id,
                        endpoint,
                    } = parsed
                    else {
                        panic!("unexpected bootstrap registration");
                    };
                    assert_eq!(assigned, lease);
                    // B's clock is 30 seconds behind the helper's.
                    let backend_now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap()
                        .as_millis() as u64
                        - 30_000;
                    assert!(
                        (backend_now + 1..=backend_now + offers::MAX_LIFETIME_MS)
                            .contains(&endpoint.expires_at_ms())
                    );
                    let host = endpoint
                        .origin()
                        .strip_prefix("http://")
                        .unwrap()
                        .to_owned();
                    let reply = bootstrap(&host).await.unwrap();
                    assert!(reply.starts_with("HTTP/1.1 200"));
                    assert!(reply.contains("frame-ancestors https://browser.test"));
                    active.push(request_id);
                    advertised.send((request_id, host)).await.unwrap();
                    json!({"ready":true})
                }
                preparations::ACTIVE => {
                    assert_eq!(params, json!(lease));
                    if remote.load(Ordering::Relaxed) {
                        active.retain(|id| *id != FIRST);
                    }
                    json!({"active":active})
                }
                "preview_helper_renew" => {
                    assert_eq!(params, json!(lease));
                    json!(lease)
                }
                _ => panic!("unexpected gateway control method"),
            };
            if socket
                .send(Message::Text(
                    json!({"id":request["id"],"result":result})
                        .to_string()
                        .into(),
                ))
                .await
                .is_err()
            {
                break;
            }
        }
    })
    .await;
    let (stop, stop_signal) = oneshot::channel();
    let (ready, diagnostic) = oneshot::channel();
    let helper = tokio::spawn(drive(
        socket.unwrap(),
        lease.viewer_id,
        Duration::from_millis(300),
        async move { stop_signal.await.map_err(io::Error::other) },
        |value| {
            let _ = ready.send(value.clone());
            Ok(())
        },
    ));
    let value = diagnostic.await.unwrap();
    assert_eq!(
        value,
        Attached {
            lease,
            target,
            origin: origin.to_owned()
        }
    );
    let (first_id, first) = timeout(Duration::from_secs(3), listeners.recv())
        .await
        .unwrap()
        .unwrap();
    let (second_id, second) = timeout(Duration::from_secs(3), listeners.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!((first_id, second_id), (FIRST, SECOND));
    assert_ne!(first, second);
    gone.store(true, Ordering::Relaxed);
    until_closed(&first).await;
    assert!(
        bootstrap(&second)
            .await
            .unwrap()
            .starts_with("HTTP/1.1 200")
    );
    stop.send(()).unwrap();
    timeout(Duration::from_secs(3), helper)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    until_closed(&second).await;
    peer.await.unwrap();
}

#[tokio::test]
async fn stop_while_active_is_closing_a_display_waits_for_its_listener() {
    use crate::gateway::{ListenerPause, PAUSE_LISTENER_SHUTDOWN};
    use std::{cell::RefCell, net::Ipv4Addr};

    let lease = Lease {
        viewer_id: Uuid::from_u128(10),
        helper_id: Uuid::from_u128(11),
    };
    let target = Target {
        pane_id: Uuid::from_u128(12),
        run_id: Uuid::from_u128(13),
        workspace_id: Uuid::from_u128(14),
    };
    let (advertised, address) = oneshot::channel();
    let (disconnected, disconnected_wait) = oneshot::channel();
    let (socket, peer) = pair(welcome(), move |mut socket| async move {
        let mut next = Some(FIRST);
        let mut advertised = Some(advertised);
        while let Some(Ok(Message::Text(text))) = socket.next().await {
            let request: Value = serde_json::from_str(&text).unwrap();
            let result = match request["method"].as_str().unwrap() {
                "preview_helper_attach" => json!(Attached {
                    lease,
                    target,
                    origin: "https://browser.test".into()
                }),
                preparations::WORK => work(next.take(), target),
                "preview_helper_ready" => {
                    let origin = request["params"]["origin"].as_str().unwrap();
                    let port: u16 = origin.rsplit_once(':').unwrap().1.parse().unwrap();
                    advertised
                        .take()
                        .unwrap()
                        .send((Ipv4Addr::LOCALHOST, port))
                        .unwrap();
                    json!({"ready":true})
                }
                preparations::ACTIVE => json!({"active":[]}),
                _ => panic!("unexpected gateway control method"),
            };
            socket
                .send(Message::Text(
                    json!({"id":request["id"],"result":result})
                        .to_string()
                        .into(),
                ))
                .await
                .unwrap();
        }
        disconnected.send(()).unwrap();
    })
    .await;
    let (reached, shutdown_started) = oneshot::channel();
    let (release, resume) = oneshot::channel();
    let (stop, stopped) = oneshot::channel();
    let mut helper = tokio::spawn(PAUSE_LISTENER_SHUTDOWN.scope(
        RefCell::new(Some(ListenerPause {
            reached,
            release: resume,
        })),
        run(
            socket.unwrap(),
            lease.viewer_id,
            async { stopped.await.map_err(io::Error::other) },
            |_| Ok(()),
        ),
    ));
    timeout(Duration::from_secs(4), async {
        let address = address.await.unwrap();
        shutdown_started.await.unwrap();
        let browser = TcpStream::connect(address).await.unwrap();
        stop.send(()).unwrap();
        disconnected_wait.await.unwrap();
        assert!(
            timeout(Duration::from_millis(50), &mut helper)
                .await
                .is_err(),
            "run returned before the closing display listener stopped"
        );
        release.send(()).unwrap();
        helper.await.unwrap().unwrap();
        assert_eq!(
            TcpStream::connect(address).await.unwrap_err().kind(),
            io::ErrorKind::ConnectionRefused
        );
        drop(browser);
        peer.await.unwrap();
    })
    .await
    .unwrap();
}
