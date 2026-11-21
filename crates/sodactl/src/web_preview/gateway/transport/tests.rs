use super::*;
use crate::web_preview::gateway::{Gateway, access};
use crate::ws_client::tests::{pair, welcome};
use std::{
    net::Ipv4Addr,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_tungstenite::{
    client_async,
    tungstenite::{client::IntoClientRequest, handshake::client::Response},
};

const PARENT: &str = "https://soda.example.test";
const HTTP_STREAM: Uuid = Uuid::from_u128(42);
const WS_STREAM: Uuid = Uuid::from_u128(43);

#[derive(Default)]
struct State {
    input: Vec<u8>,
    uploaded: bool,
    head: bool,
    first: bool,
    socket_messages: std::collections::VecDeque<Value>,
}

impl State {
    fn apply(&mut self, request: &Value) -> Value {
        let params = &request["params"];
        match request["method"].as_str().unwrap() {
            "preview_http_begin" => {
                assert_eq!(params["method"], "POST");
                assert_eq!(params["path"], "/echo?fixture=1");
                assert_eq!(params["headers"]["cookie"], "session=fixture");
                assert_eq!(params["headers"]["x-preview-test"], json!(["fixture"]));
                assert!(params["headers"].get("host").is_none());
                assert!(params["headers"].get("x-forwarded-host").is_none());
                assert!(params["headers"].get("x-hop").is_none());
                json!({"stream_id":HTTP_STREAM})
            }
            "preview_http_write" => {
                assert_eq!(params["stream_id"], json!(HTTP_STREAM));
                self.input
                    .extend(STANDARD.decode(params["data"].as_str().unwrap()).unwrap());
                if params["end"] == true {
                    assert_eq!(self.input, b"native preview");
                    self.uploaded = true;
                }
                json!({"written":true})
            }
            "preview_http_read" if self.input.is_empty() => json!({"kind":"wait"}),
            "preview_http_read" if !self.head => {
                self.head = true;
                let mut headers = json!({
                    "content-type":"text/event-stream",
                    "content-security-policy":"default-src 'self'",
                    "x-preview-response":"fixture",
                    "set-cookie":["session=fixture; Domain=localhost; Path=/","__Host-soda-preview=forged; Secure; Path=/"]
                });
                for index in 0..30 {
                    headers[format!("x-many-{index}")] = json!(vec!["small"; 20]);
                }
                json!({"kind":"head","status":200,"headers":headers})
            }
            "preview_http_read" if !self.first => {
                self.first = true;
                assert!(!self.uploaded);
                json!({"kind":"data","data":STANDARD.encode(b"data: first\n\n")})
            }
            "preview_http_read" if !self.uploaded => json!({"kind":"wait"}),
            "preview_http_read" => json!({"kind":"end"}),
            "preview_ws_begin" => {
                assert_eq!(params["path"], "/hmr?fixture=1");
                assert_eq!(params["protocols"], json!(["first", "selected"]));
                assert!(params["headers"].get("referer").is_none());
                json!({"stream_id":WS_STREAM,"protocol":"selected"})
            }
            "preview_ws_write" => {
                assert_eq!(params["stream_id"], json!(WS_STREAM));
                self.socket_messages.push_back(json!({
                    "kind":"data","data":params["data"],"binary":params["binary"],
                }));
                json!({"written":true})
            }
            "preview_ws_read" => self
                .socket_messages
                .pop_front()
                .unwrap_or_else(|| json!({"kind":"wait"})),
            "preview_http_cancel" | "preview_ws_cancel" => json!({"removed":true}),
            method => panic!("unexpected control RPC {method}"),
        }
    }
}

struct Local {
    address: (Ipv4Addr, u16),
    origin: String,
    host: String,
    cookie: String,
}

impl Local {
    async fn attach(gateway: &Gateway) -> Self {
        let origin = gateway.endpoint().origin().to_owned();
        let host = origin.strip_prefix("http://").unwrap().to_owned();
        let address = (
            Ipv4Addr::LOCALHOST,
            host.rsplit_once(':').unwrap().1.parse().unwrap(),
        );
        let endpoint = serde_json::to_value(gateway.endpoint()).unwrap();
        let ticket = endpoint["url"].as_str().unwrap().split_once('#').unwrap().1;
        let mut tcp = TcpStream::connect(address).await.unwrap();
        tcp.write_all(format!(
            "POST /.soda-preview/authorize HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nContent-Type: text/plain\r\nContent-Length: 43\r\nConnection: close\r\n\r\n{ticket}"
        ).as_bytes()).await.unwrap();
        let mut reply = String::new();
        tcp.read_to_string(&mut reply).await.unwrap();
        assert!(reply.starts_with("HTTP/1.1 204"));
        let cookie = reply
            .lines()
            .find_map(|line| line.strip_prefix("set-cookie: "))
            .unwrap()
            .split_once(';')
            .unwrap()
            .0
            .to_owned();
        Self {
            address,
            origin,
            host,
            cookie,
        }
    }

    async fn websocket(&self, uri: &str) -> (WebSocketStream<TcpStream>, Response) {
        let mut request = format!("ws://{}{uri}", self.host)
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert(header::ORIGIN, self.origin.parse().unwrap());
        request
            .headers_mut()
            .insert(header::COOKIE, self.cookie.parse().unwrap());
        request.headers_mut().insert(
            header::SEC_WEBSOCKET_PROTOCOL,
            header::HeaderValue::from_static("first, selected"),
        );
        request.headers_mut().insert(
            header::REFERER,
            format!(
                "{}/.soda-preview/bootstrap?navigation={}",
                self.origin,
                Uuid::from_u128(519)
            )
            .parse()
            .unwrap(),
        );
        // Tungstenite's client verifies the value against its requested protocol header.
        let tcp = TcpStream::connect(self.address).await.unwrap();
        client_async(request, tcp).await.unwrap()
    }
}

#[tokio::test]
async fn gateway_forwards_post_early_sse_and_typed_websocket_on_the_same_control_socket() {
    let request_count = Arc::new(AtomicUsize::new(0));
    let observed = request_count.clone();
    let (socket, server) = pair(true, welcome(), async move |mut socket| {
        let mut state = State::default();
        while let Some(Ok(Message::Text(text))) = socket.next().await {
            let message: Value = serde_json::from_str(&text).unwrap();
            observed.fetch_add(1, Ordering::Relaxed);
            let result = state.apply(&message);
            if socket
                .send(Message::Text(
                    json!({"id":message["id"],"result":result})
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
    let (control, owner) = Control::start(socket.unwrap());
    let lease = Lease {
        viewer_id: Uuid::from_u128(40),
        helper_id: Uuid::from_u128(41),
    };
    let gateway = Gateway::listen(
        PARENT,
        access::LEASE,
        Transport {
            control: control.clone(),
            lease,
            request_id: Uuid::from_u128(39),
            request_timeout: Some(Duration::from_millis(1000)),
        },
    )
    .await
    .unwrap();
    let browser = Local::attach(&gateway).await;

    let run = async {
        let mut tcp = TcpStream::connect(browser.address).await.unwrap();
        let headers = format!(
            "POST /echo?fixture=1 HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\nCookie: {}; session=fixture\r\nX-Preview-Test: fixture\r\nX-Forwarded-Host: forbidden.test\r\nX-Hop: forbidden\r\nConnection: close, x-hop\r\nTransfer-Encoding: chunked\r\n\r\n7\r\nnative \r\n",
            browser.host, browser.origin, browser.cookie,
        );
        tcp.write_all(headers.as_bytes()).await.unwrap();
        let mut content = String::new();
        while !content.contains("data: first") {
            let mut bytes = [0; 2048];
            let read = tcp.read(&mut bytes).await.unwrap();
            assert!(read > 0, "{content}");
            content.push_str(std::str::from_utf8(&bytes[..read]).unwrap());
        }
        assert!(content.starts_with("HTTP/1.1 200"));
        assert!(content.contains("x-preview-response: fixture"));
        assert!(content.contains("set-cookie: session=fixture; Path=/"));
        assert!(!content.contains("Domain="));
        assert!(!content.contains("forged"));
        assert!(content.contains("content-security-policy: default-src 'self'"));
        assert!(
            content.contains("content-security-policy: frame-ancestors https://soda.example.test")
        );
        sleep(Duration::from_millis(1050)).await;
        tcp.write_all(b"7\r\npreview\r\n0\r\n\r\n").await.unwrap();
        let mut tail = String::new();
        tcp.read_to_string(&mut tail).await.unwrap();
        assert!(tail.contains("0\r\n\r\n") || content.contains("0\r\n\r\n"));

        let (mut app, response) = browser.websocket("/hmr?fixture=1").await;
        assert_eq!(
            response.headers()[header::SEC_WEBSOCKET_PROTOCOL],
            "selected"
        );
        for message in [
            Message::Text("preview 日本語".into()),
            Message::Binary(vec![0, 255, 1].into()),
        ] {
            app.send(message.clone()).await.unwrap();
            assert_eq!(app.next().await.unwrap().unwrap(), message);
        }
        app.close(None).await.unwrap();
        assert!(matches!(app.next().await, Some(Ok(Message::Close(_)))));
        assert!(app.next().await.is_none());
        assert!(request_count.load(Ordering::Relaxed) >= 12);
    };
    tokio::time::timeout(Duration::from_secs(5), run)
        .await
        .unwrap();
    gateway.close().await;
    control.stop();
    owner.await.unwrap().unwrap();
    server.await.unwrap();
}

#[tokio::test]
async fn stalled_non_sse_browser_loses_its_physical_socket_and_returns_the_application_slot() {
    let (socket, server) = pair(true, welcome(), async |mut socket| {
        let mut step = 0;
        while let Some(Ok(Message::Text(text))) = socket.next().await {
            let message: Value = serde_json::from_str(&text).unwrap();
            let result = match message["method"].as_str().unwrap() {
                "preview_http_begin" => json!({"stream_id":HTTP_STREAM}),
                "preview_http_write" => json!({"written":true}),
                "preview_http_read" => {
                    step += 1;
                    match step {
                        1 => json!({"kind":"head","status":200,"headers":{"content-type":"text/plain"}}),
                        2 => json!({"kind":"data","data":STANDARD.encode(b"pending browser bytes")}),
                        _ => json!({"kind":"end"}),
                    }
                }
                "preview_http_cancel" => json!({"removed":true}),
                unexpected => panic!("unexpected RPC {unexpected}"),
            };
            if socket.send(Message::Text(json!({"id":message["id"],"result":result}).to_string().into())).await.is_err() {
                break;
            }
        }
    }).await;
    let (control, owner) = Control::start(socket.unwrap());
    let lease = Lease {
        viewer_id: Uuid::from_u128(40),
        helper_id: Uuid::from_u128(41),
    };
    let limit = Duration::from_millis(400);
    let gateway = Gateway::listen(
        PARENT,
        access::LEASE,
        Transport {
            control: control.clone(),
            lease,
            request_id: Uuid::from_u128(39),
            request_timeout: Some(limit),
        },
    )
    .await
    .unwrap();
    let browser = Local::attach(&gateway).await;
    let writes = &gateway.access.write_barrier;
    writes.hold.store(true, Ordering::Relaxed);
    let mut tcp = TcpStream::connect(browser.address).await.unwrap();
    tcp.write_all(
        format!(
            "GET /stalled HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\n\r\n",
            browser.host, browser.cookie,
        )
        .as_bytes(),
    )
    .await
    .unwrap();
    tokio::time::timeout(limit, writes.reached.notified())
        .await
        .unwrap();
    assert_eq!(
        gateway.requests.available_permits(),
        super::super::APP_LIMIT - 1
    );
    sleep(limit + Duration::from_millis(25)).await;
    writes.release();

    let mut received = Vec::new();
    let read = tokio::time::timeout(Duration::from_millis(500), tcp.read_to_end(&mut received))
        .await
        .unwrap();
    if let Err(error) = read {
        assert_eq!(error.kind(), io::ErrorKind::ConnectionReset);
    }
    assert!(received.is_empty());
    assert_eq!(
        gateway.requests.available_permits(),
        super::super::APP_LIMIT
    );
    gateway.close().await;
    control.stop();
    owner.await.unwrap().unwrap();
    server.await.unwrap();
}

#[tokio::test]
async fn only_a_completed_current_iframe_navigation_reports_its_opaque_id() {
    let (socket, server) = pair(true, welcome(), async |mut socket| {
        let mut next = 0;
        let mut streams = std::collections::HashMap::new();
        while let Some(Ok(Message::Text(text))) = socket.next().await {
            let message: Value = serde_json::from_str(&text).unwrap();
            let params = &message["params"];
            let result = match message["method"].as_str().unwrap() {
                "preview_http_begin" => {
                    assert!(params["headers"].get("referer").is_none());
                    next += 1;
                    let id = Uuid::from_u128(next);
                    let path = params["path"].as_str().unwrap().to_owned();
                    assert!(!path.contains("navigation="));
                    streams.insert(id, (path, 0));
                    json!({"result":{"stream_id":id}})
                }
                "preview_http_write" => json!({"result":{"written":true}}),
                "preview_http_read" => {
                    let id = params["stream_id"].as_str().and_then(parse_id).unwrap();
                    let (path, step) = streams.get_mut(&id).unwrap();
                    *step += 1;
                    let (status, headers) = match path.as_str() {
                        "/redirect" => (302, json!({"location":"/app?query=kept"})),
                        "/outside" => (302, json!({"location":"https://outside.test/"})),
                        "/broken" => (502, json!({})),
                        "/empty" => (204, json!({})),
                        "/reset" => (205, json!({})),
                        "/events" => (200, json!({"content-type":"text/event-stream"})),
                        "/empty-document" => (
                            200,
                            json!({"content-type":"text/html","content-length":"0"}),
                        ),
                        "/denied-document" => (
                            200,
                            json!({"content-type":"text/html","content-length":"0",
                                "content-security-policy":"frame-ancestors 'none'"}),
                        ),
                        "/download-document" => (
                            200,
                            json!({"content-type":"text/html","content-length":"0",
                                "content-disposition":"attachment"}),
                        ),
                        _ => (
                            200,
                            json!({"content-type":"text/html","content-length":"7"}),
                        ),
                    };
                    match *step {
                        1 => json!({"result":{"kind":"head","status":status,"headers":headers}}),
                        2 if matches!(status, 200 | 502) && headers["content-length"] != "0" => {
                            json!({"result":{"kind":"data","data":STANDARD.encode(b"fixture")}})
                        }
                        3 if path == "/incomplete" => json!({"error":{"code":"unavailable"}}),
                        _ => json!({"result":{"kind":"end"}}),
                    }
                }
                "preview_http_cancel" => json!({"result":{"removed":true}}),
                _ => panic!("unexpected gateway control method"),
            };
            let mut reply = result;
            reply["id"] = message["id"].clone();
            if socket
                .send(Message::Text(reply.to_string().into()))
                .await
                .is_err()
            {
                break;
            }
        }
    })
    .await;
    let (control, owner) = Control::start(socket.unwrap());
    let lease = Lease {
        viewer_id: Uuid::from_u128(40),
        helper_id: Uuid::from_u128(41),
    };
    let gateway = Gateway::listen(
        PARENT,
        access::LEASE,
        Transport {
            control: control.clone(),
            lease,
            request_id: Uuid::from_u128(39),
            request_timeout: None,
        },
    )
    .await
    .unwrap();
    let browser = Local::attach(&gateway).await;
    let wanted = Uuid::from_u128(519);
    for (path, dest, mode, expected) in [
        (
            "/redirect",
            "iframe",
            "navigate",
            "referrer-policy: same-origin",
        ),
        (
            "/outside",
            "iframe",
            "navigate",
            "referrer-policy: no-referrer",
        ),
        ("/broken", "iframe", "navigate", "HTTP/1.1 502"),
        ("/empty", "iframe", "navigate", "HTTP/1.1 204"),
        ("/reset", "iframe", "navigate", "HTTP/1.1 205"),
        ("/incomplete", "iframe", "navigate", "HTTP/1.1 200"),
        ("/events", "iframe", "navigate", "text/event-stream"),
        ("/asset", "script", "no-cors", "HTTP/1.1 200"),
        (
            "/denied-document",
            "iframe",
            "navigate",
            "content-security-policy: frame-ancestors 'none'",
        ),
        (
            "/download-document",
            "iframe",
            "navigate",
            "content-disposition: attachment",
        ),
        ("/empty-document", "iframe", "navigate", "content-length: 0"),
        ("/app?query=kept", "iframe", "navigate", "content-length: 7"),
    ] {
        let mut tcp = TcpStream::connect(browser.address).await.unwrap();
        tcp.write_all(format!(
            "GET {path} HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\nSec-Fetch-Dest: {dest}\r\nSec-Fetch-Mode: {mode}\r\nReferer: {}/.soda-preview/bootstrap?navigation={wanted}\r\n\r\n",
            browser.host, browser.cookie, browser.origin,
        ).as_bytes()).await.unwrap();
        let mut body = String::new();
        let received = tokio::time::timeout(Duration::from_secs(2), tcp.read_to_string(&mut body))
            .await
            .unwrap();
        if let Err(error) = received {
            assert_eq!(error.kind(), io::ErrorKind::ConnectionReset);
        }
        assert!(body.contains(expected), "{path} did not produce {expected}");
        if matches!(path, "/app?query=kept" | "/empty-document") {
            assert_eq!(gateway.access.take_navigation(), Some(wanted));
        } else {
            assert!(
                gateway.access.take_navigation().is_none(),
                "wrong response proved {path}"
            );
        }
    }
    gateway.close().await;
    control.stop();
    owner.await.unwrap().unwrap();
    server.await.unwrap();
}
