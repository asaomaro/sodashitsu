use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sodashitsu_preview_helper::{CallError, Error, PreviewMethod, Rpc, run};
use sodashitsu_protocol::web_preview::{
    Target,
    helper::{Attached, Lease},
    http::Method,
    offers::{self, Endpoint},
};
use std::{future::pending, io, net::Ipv4Addr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    time::{Instant, timeout},
};
use uuid::Uuid;

const LEASE: Lease = Lease {
    viewer_id: Uuid::from_u128(101),
    helper_id: Uuid::from_u128(102),
};
const TARGET: Target = Target {
    pane_id: Uuid::from_u128(103),
    run_id: Uuid::from_u128(104),
    workspace_id: Uuid::from_u128(105),
};
const DISPLAY: Uuid = Uuid::from_u128(106);
const STREAM: Uuid = Uuid::from_u128(107);
const EVENT: &[u8] = b"data: from actual upstream\n\n";
const WAIT: Duration = Duration::from_secs(5);

fn attachment(lease: Lease) -> Value {
    json!(Attached {
        lease,
        target: TARGET,
        origin: "https://browser.test".into()
    })
}

struct Manager {
    offered: Option<oneshot::Sender<Endpoint>>,
    disconnected: oneshot::Receiver<()>,
    upstream_port: u16,
    upstream: Option<TcpStream>,
    delivered_head: bool,
    delivered_event: bool,
}

impl Rpc for Manager {
    async fn call_with_start(
        &mut self,
        method: PreviewMethod,
        params: Value,
        start_by: Instant,
        reply_by: Instant,
    ) -> Result<Option<Value>, CallError> {
        if Instant::now() >= start_by.min(reply_by) {
            return Ok(None);
        }
        if !matches!(
            self.disconnected.try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        ) {
            return Err(CallError::Transport);
        }
        Ok(Some(self.apply(method, params).await))
    }
}

impl Manager {
    async fn apply(&mut self, method: PreviewMethod, params: Value) -> Value {
        match method {
            PreviewMethod::Attach => {
                assert_eq!(params, json!({"viewer_id":LEASE.viewer_id}));
                attachment(LEASE)
            }
            PreviewMethod::Work => {
                assert_eq!(params, json!(LEASE));
                let job = self.offered.is_some().then(|| {
                    json!({
                        "request_id":DISPLAY,
                        "app":{"id":Uuid::from_u128(108),"generation":Uuid::from_u128(109),
                            "pane_id":TARGET.pane_id,"run_id":TARGET.run_id,
                            "workspace_id":TARGET.workspace_id,"name":"fixture",
                            "port":self.upstream_port,"state":"registered"}
                    })
                });
                json!({"job":job})
            }
            PreviewMethod::Ready => {
                let offers::Request::Ready {
                    lease,
                    request_id,
                    endpoint,
                } = offers::Request::parse(offers::Method::Ready, params).unwrap()
                else {
                    panic!("expected a preview offer")
                };
                assert_eq!((lease, request_id), (LEASE, DISPLAY));
                assert!(self.offered.take().unwrap().send(endpoint).is_ok());
                json!({"ready":true})
            }
            PreviewMethod::Active => json!({"active":[DISPLAY]}),
            PreviewMethod::Renew => json!(LEASE),
            PreviewMethod::Http(Method::Begin) => {
                assert_eq!(params["request_id"], json!(DISPLAY));
                assert_eq!(params["method"], "GET");
                assert_eq!(params["path"], "/events");
                assert!(self.upstream.is_none());
                let mut tcp = TcpStream::connect((Ipv4Addr::LOCALHOST, self.upstream_port))
                    .await
                    .unwrap();
                tcp.write_all(b"GET /events HTTP/1.1\r\nHost: localhost\r\n\r\n")
                    .await
                    .unwrap();
                self.upstream = Some(tcp);
                json!({"stream_id":STREAM})
            }
            PreviewMethod::Http(Method::Write) => {
                assert_eq!(params["stream_id"], json!(STREAM));
                assert_eq!(params["end"], true);
                assert_eq!(params["data"], "");
                json!({"written":true})
            }
            PreviewMethod::Http(Method::Read) => {
                assert_eq!(params["stream_id"], json!(STREAM));
                let tcp = self.upstream.as_mut().unwrap();
                if !self.delivered_head {
                    let head = read_until(tcp, b"\r\n\r\n").await;
                    assert_eq!(
                        head,
                        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n"
                    );
                    self.delivered_head = true;
                    return json!({"kind":"head","status":200,"headers":{"content-type":"text/event-stream"}});
                }
                if !self.delivered_event {
                    let mut event = vec![0; EVENT.len()];
                    tcp.read_exact(&mut event).await.unwrap();
                    self.delivered_event = true;
                    return json!({"kind":"data","data":STANDARD.encode(event)});
                }
                json!({"kind":"wait"})
            }
            _ => panic!("unexpected preview management operation"),
        }
    }
}

async fn read_until(stream: &mut TcpStream, marker: &[u8]) -> Vec<u8> {
    let mut data: Vec<u8> = Vec::new();
    while !data.ends_with(marker) {
        data.push(stream.read_u8().await.unwrap());
        assert!(data.len() <= 4096);
    }
    data
}

async fn browser(endpoint: &Endpoint, address: (Ipv4Addr, u16)) -> TcpStream {
    let origin = endpoint.origin();
    let host = origin.strip_prefix("http://").unwrap();
    let encoded = json!(endpoint);
    let ticket = encoded["url"].as_str().unwrap().split_once('#').unwrap().1;
    let mut authorization = TcpStream::connect(address).await.unwrap();
    authorization.write_all(format!(
        "POST /.soda-preview/authorize HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ticket}", ticket.len()
    ).as_bytes()).await.unwrap();
    let mut reply = String::new();
    authorization.read_to_string(&mut reply).await.unwrap();
    assert!(reply.starts_with("HTTP/1.1 204"));
    let cookie = reply
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .unwrap()
        .split_once(';')
        .unwrap()
        .0;
    let mut tcp = TcpStream::connect(address).await.unwrap();
    tcp.write_all(
        format!("GET /events HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\n\r\n").as_bytes(),
    )
    .await
    .unwrap();
    tcp
}

async fn check_cleanup(management_disconnect: bool) {
    let upstream = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let upstream_port = upstream.local_addr().unwrap().port();
    let application = tokio::spawn(async move {
        let (mut tcp, _) = upstream.accept().await.unwrap();
        let request = read_until(&mut tcp, b"\r\n\r\n").await;
        assert!(request.starts_with(b"GET /events HTTP/1.1\r\n"));
        tcp.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n")
            .await
            .unwrap();
        tcp.write_all(EVENT).await.unwrap();
        let mut input = [0; 1];
        assert_eq!(
            tcp.read(&mut input).await.unwrap(),
            0,
            "upstream must reach EOF"
        );
    });
    let (offered, endpoint) = oneshot::channel();
    let (disconnect, disconnected) = oneshot::channel();
    let (stop, stopped) = oneshot::channel();
    let (notify, attachment) = oneshot::channel();
    let helper = tokio::spawn(run(
        Manager {
            offered: Some(offered),
            disconnected,
            upstream_port,
            upstream: None,
            delivered_head: false,
            delivered_event: false,
        },
        LEASE.viewer_id,
        async { stopped.await.map_err(io::Error::other) },
        |attached| {
            assert!(notify.send(attached.clone()).is_ok());
            Ok(())
        },
    ));
    let attached = attachment.await.unwrap();
    assert_eq!((attached.lease, attached.target), (LEASE, TARGET));
    let endpoint = endpoint.await.unwrap();
    let port = endpoint
        .origin()
        .rsplit_once(':')
        .unwrap()
        .1
        .parse()
        .unwrap();
    let address = (Ipv4Addr::LOCALHOST, port);
    let mut tcp = browser(&endpoint, address).await;
    let streamed = read_until(&mut tcp, EVENT).await;
    assert!(streamed.starts_with(b"HTTP/1.1 200"));
    assert!(!application.is_finished());
    if management_disconnect {
        disconnect.send(()).unwrap();
        assert!(matches!(
            helper.await.unwrap(),
            Err(Error::Call(CallError::Transport))
        ));
    } else {
        stop.send(()).unwrap();
        helper.await.unwrap().unwrap();
    }
    assert_eq!(
        TcpStream::connect(address).await.unwrap_err().kind(),
        io::ErrorKind::ConnectionRefused
    );
    let mut bytes = Vec::new();
    tcp.read_to_end(&mut bytes).await.unwrap();
    application.await.unwrap();
}

#[tokio::test]
async fn caller_stop_releases_the_listener_and_existing_upstream() {
    timeout(WAIT, check_cleanup(false)).await.unwrap();
}

#[tokio::test]
async fn management_disconnect_releases_the_listener_and_existing_upstream() {
    timeout(WAIT, check_cleanup(true)).await.unwrap();
}

struct AttachOnly {
    started: Option<oneshot::Sender<()>>,
}

impl Rpc for AttachOnly {
    async fn call_with_start(
        &mut self,
        method: PreviewMethod,
        params: Value,
        _: Instant,
        _: Instant,
    ) -> Result<Option<Value>, CallError> {
        assert!(
            matches!(method, PreviewMethod::Attach),
            "no listener may be prepared"
        );
        assert_eq!(params, json!({"viewer_id":LEASE.viewer_id}));
        if let Some(started) = self.started.take() {
            started.send(()).unwrap();
            pending().await
        } else {
            Ok(Some(attachment(Lease {
                viewer_id: DISPLAY,
                ..LEASE
            })))
        }
    }
}

#[tokio::test]
async fn wrong_viewer_never_publishes_readiness_or_a_listener() {
    let result = timeout(
        WAIT,
        run(
            AttachOnly { started: None },
            LEASE.viewer_id,
            pending(),
            |_| panic!("unexpected readiness"),
        ),
    )
    .await
    .unwrap();
    assert!(matches!(result, Err(Error::Unavailable)));
}

#[tokio::test]
async fn stopping_a_pending_attachment_never_publishes_readiness_or_a_listener() {
    timeout(WAIT, async {
        let (started, waiting) = oneshot::channel();
        let (stop, stopped) = oneshot::channel();
        let helper = tokio::spawn(run(
            AttachOnly {
                started: Some(started),
            },
            LEASE.viewer_id,
            async { stopped.await.map_err(io::Error::other) },
            |_| panic!("unexpected readiness"),
        ));
        waiting.await.unwrap();
        stop.send(()).unwrap();
        helper.await.unwrap().unwrap();
    })
    .await
    .unwrap();
}
