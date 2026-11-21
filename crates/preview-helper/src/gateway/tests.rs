use super::*;
use serde_json::Value;
use std::{
    net::SocketAddr,
    sync::atomic::{AtomicUsize, Ordering},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const PARENT: &str = "https://soda.example.test:444";
const BOOTSTRAP_PATH: &str = "/.soda-preview/bootstrap";
const AUTHORIZE_PATH: &str = "/.soda-preview/authorize";

#[derive(Default)]
struct Fixture {
    opened: AtomicUsize,
}

impl App for Arc<Fixture> {
    async fn serve(&self, mut request: Request<Incoming>, context: AppContext) -> Reply {
        self.opened.fetch_add(1, Ordering::Relaxed);
        match context.route {
            AppRoute::Http(path) => {
                let _permit = context.permit;
                assert_eq!(context.access.parent(), PARENT);
                assert_eq!(path.as_str(), "/app");
                local(StatusCode::OK, "app".into())
            }
            AppRoute::Socket(path) => {
                assert_eq!(path.as_str(), "/app");
                let upgrade = hyper::upgrade::on(&mut request);
                tokio::spawn(async move {
                    if let Ok(socket) = upgrade.await {
                        let _socket = socket;
                        let _permit = context.permit;
                        let mut stop = context.stop;
                        cancelled(&mut stop).await;
                    }
                });
                let mut reply = local(StatusCode::SWITCHING_PROTOCOLS, Bytes::new());
                reply.headers_mut().insert(
                    header::UPGRADE,
                    header::HeaderValue::from_static("websocket"),
                );
                reply.headers_mut().insert(
                    header::CONNECTION,
                    header::HeaderValue::from_static("upgrade"),
                );
                reply
            }
        }
    }
}

struct Browser {
    address: SocketAddr,
    origin: String,
    host: String,
    ticket: String,
}

impl Browser {
    fn new(gateway: &Gateway) -> Self {
        let origin = gateway.endpoint().origin().to_owned();
        let endpoint = serde_json::to_value(gateway.endpoint()).unwrap();
        let fragment = endpoint["url"].as_str().unwrap().split_once('#').unwrap().1;
        let host = origin.strip_prefix("http://").unwrap().to_owned();
        let port = host.rsplit_once(':').unwrap().1.parse::<u16>().unwrap();
        Self {
            address: SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
            origin,
            host,
            ticket: fragment.to_owned(),
        }
    }

    async fn request(&self, method: &str, path: &str, extra_headers: &str, body: &str) -> String {
        let mut socket = TcpStream::connect(self.address).await.unwrap();
        let length = body.len();
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n{extra_headers}Content-Length: {length}\r\n\r\n{body}",
            self.host,
        );
        socket.write_all(request.as_bytes()).await.unwrap();
        read_response(socket).await
    }

    fn authorization_headers(&self) -> String {
        format!("Origin: {}\r\nContent-Type: text/plain\r\n", self.origin)
    }

    async fn authorize(&self) -> String {
        self.request(
            "POST",
            AUTHORIZE_PATH,
            &self.authorization_headers(),
            &self.ticket,
        )
        .await
    }
}

async fn read_response(mut socket: TcpStream) -> String {
    let mut bytes = Vec::new();
    let received = socket.read_to_end(&mut bytes).await;
    if let Err(error) = received {
        assert_eq!(error.kind(), io::ErrorKind::ConnectionReset);
    }
    String::from_utf8(bytes).unwrap()
}

#[tokio::test]
async fn cancelling_shutdown_does_not_detach_the_listener_task() {
    let mut gateway = Gateway::listen(
        PARENT,
        Duration::from_secs(30),
        Arc::new(Fixture::default()),
    )
    .await
    .unwrap();
    let address = Browser::new(&gateway).address;
    let running = gateway.task.take().unwrap();
    let (release, held) = tokio::sync::oneshot::channel();
    gateway.task = Some(tokio::spawn(async move {
        held.await.unwrap();
        running.await.unwrap();
    }));

    assert!(futures_util::FutureExt::now_or_never(gateway.shutdown()).is_none());
    assert!(
        futures_util::FutureExt::now_or_never(gateway.shutdown()).is_none(),
        "a second shutdown did not wait for the listener task"
    );
    release.send(()).unwrap();
    gateway.shutdown().await;
    assert_eq!(
        TcpStream::connect(address).await.unwrap_err().kind(),
        io::ErrorKind::ConnectionRefused
    );
}

fn session(response: &str) -> &str {
    let value = response
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .unwrap();
    assert!(
        value.ends_with("; Path=/; HttpOnly; Secure; SameSite=None; Max-Age=1799")
            || value.ends_with("; Path=/; HttpOnly; Secure; SameSite=None; Max-Age=1800")
    );
    value.split_once(';').unwrap().0
}

async fn fixture() -> (Gateway, Browser, Arc<Fixture>) {
    let fixture = Arc::new(Fixture::default());
    let gateway = Gateway::listen(PARENT, access::LEASE, fixture.clone())
        .await
        .unwrap();
    let browser = Browser::new(&gateway);
    (gateway, browser, fixture)
}

#[tokio::test]
async fn bootstrap_and_only_one_local_authorization_reach_the_app() {
    let (gateway, browser, app) = fixture().await;
    let html = browser.request("GET", BOOTSTRAP_PATH, "", "").await;
    assert!(html.starts_with("HTTP/1.1 200"));
    assert!(html.contains("frame-ancestors https://soda.example.test:444"));
    assert!(html.contains("referrer-policy: same-origin"));
    assert!(!html.contains(&browser.ticket));
    let nonce = html
        .split_once("script-src 'nonce-")
        .unwrap()
        .1
        .split_once('\'')
        .unwrap()
        .0;
    assert!(html.contains(&format!("<script nonce=\"{nonce}\">")));
    let (first, second) = tokio::join!(browser.authorize(), browser.authorize());
    let (success, denied) = if first.starts_with("HTTP/1.1 204") {
        (&first, &second)
    } else {
        (&second, &first)
    };
    assert!(success.starts_with("HTTP/1.1 204"), "{success}");
    assert!(denied.starts_with("HTTP/1.1 403"));
    assert!(!denied.contains("set-cookie"));
    let cookie = session(success);
    assert!(cookie.starts_with("__Host-soda-preview="));
    assert!(!cookie.contains(&browser.ticket));

    let good = format!("Cookie: {cookie}; session=fixture\r\n");
    for (method, path, headers) in [
        ("GET", "/app", format!("Host: {}\r\n{good}", browser.host)),
        (
            "GET",
            "/app",
            format!("Origin: https://other.test\r\n{good}"),
        ),
        (
            "GET",
            "/app",
            format!(
                "Origin: {}\r\nOrigin: {}\r\n{good}",
                browser.origin, browser.origin
            ),
        ),
        ("GET", "/app", format!("Cookie: {cookie}; {cookie}\r\n")),
        (
            "GET",
            "/app",
            format!("Cookie: {cookie}\r\nCookie: {cookie}\r\n"),
        ),
        ("POST", "/app", good.clone()),
        ("GET", "/app", format!("Upgrade: websocket\r\n{good}")),
        ("GET", "/.soda-preview/unused", good.clone()),
    ] {
        let result = browser.request(method, path, &headers, "").await;
        assert!(
            result.starts_with("HTTP/1.1 403") || result.starts_with("HTTP/1.1 400"),
            "{method} {path}: {result}"
        );
    }
    let mut socket = TcpStream::connect(browser.address).await.unwrap();
    let wrong_host = format!(
        "GET /app HTTP/1.1\r\nHost: localhost:{}\r\nConnection: close\r\n{good}\r\n",
        browser.address.port()
    );
    socket.write_all(wrong_host.as_bytes()).await.unwrap();
    assert!(read_response(socket).await.starts_with("HTTP/1.1 403"));
    assert_eq!(app.opened.load(Ordering::Relaxed), 0);

    let delivered = browser.request("GET", "/app", &good, "").await;
    assert!(delivered.starts_with("HTTP/1.1 200"));
    assert!(delivered.ends_with("app"));
    assert_eq!(app.opened.load(Ordering::Relaxed), 1);
    gateway.close().await;
}

#[tokio::test]
async fn authorization_rejects_invalid_metadata_and_oversized_body_before_use() {
    let (gateway, browser, app) = fixture().await;
    for headers in [
        format!("Origin: https://other.test\r\nContent-Type: text/plain\r\n"),
        format!(
            "Origin: {}\r\nOrigin: {}\r\nContent-Type: text/plain\r\n",
            browser.origin, browser.origin
        ),
        format!(
            "Origin: {}\r\nContent-Type: application/json\r\n",
            browser.origin
        ),
    ] {
        let denied = browser
            .request("POST", AUTHORIZE_PATH, &headers, &browser.ticket)
            .await;
        assert!(denied.starts_with("HTTP/1.1 403"));
        assert!(!denied.contains("set-cookie"));
    }
    let headers = browser.authorization_headers();
    for (length, expected) in [(2048, "HTTP/1.1 403"), (2049, "HTTP/1.1 413")] {
        let denied = browser
            .request("POST", AUTHORIZE_PATH, &headers, &"a".repeat(length))
            .await;
        assert!(denied.starts_with(expected));
        assert!(!denied.contains("set-cookie"));
    }
    assert!(browser.authorize().await.starts_with("HTTP/1.1 204"));
    assert_eq!(app.opened.load(Ordering::Relaxed), 0);
    gateway.close().await;
}

#[tokio::test]
async fn revoke_closes_partial_authorization_and_upgraded_socket_without_closing_another_listener()
{
    let (partial_gateway, partial, _) = fixture().await;
    let (upgraded_gateway, upgraded, _) = fixture().await;
    let (other_gateway, other, _) = fixture().await;

    let mut pending = TcpStream::connect(partial.address).await.unwrap();
    let partial_body = format!(
        "POST {AUTHORIZE_PATH} HTTP/1.1\r\nHost: {}\r\n{}Expect: 100-continue\r\nContent-Length: 43\r\n\r\n{}",
        partial.host,
        partial.authorization_headers(),
        &partial.ticket[..4],
    );
    pending.write_all(partial_body.as_bytes()).await.unwrap();
    let mut continue_head = [0; 25];
    pending.read_exact(&mut continue_head).await.unwrap();
    assert_eq!(&continue_head, b"HTTP/1.1 100 Continue\r\n\r\n");
    partial_gateway.close().await;
    assert!(!read_response(pending).await.contains("set-cookie"));
    assert!(TcpStream::connect(partial.address).await.is_err());

    let authorized = upgraded.authorize().await;
    let cookie = session(&authorized);
    let mut socket = TcpStream::connect(upgraded.address).await.unwrap();
    let request = format!(
        "GET /app HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\nCookie: {cookie}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n",
        upgraded.host, upgraded.origin
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut read = [0; 12];
    socket.read_exact(&mut read).await.unwrap();
    assert_eq!(&read, b"HTTP/1.1 101");
    upgraded_gateway.close().await;
    let _ = read_response(socket).await;
    assert!(TcpStream::connect(upgraded.address).await.is_err());
    assert!(other.authorize().await.starts_with("HTTP/1.1 204"));
    other_gateway.close().await;
}

#[tokio::test]
async fn closing_the_real_authorization_before_the_first_cookie_write() {
    let (gateway, browser, _) = fixture().await;
    let allow_first_write = &gateway.access.write_barrier;
    allow_first_write.hold.store(true, Ordering::Relaxed);
    let client = browser.authorize();
    tokio::pin!(client);
    tokio::select! {
        _ = allow_first_write.reached.notified() => {},
        _ = &mut client => panic!("authorization escaped before the write boundary"),
        _ = tokio::time::sleep(Duration::from_secs(2)) => panic!("authorization never reached the write boundary"),
    }
    assert!(
        gateway
            .access
            .authorize(browser.ticket.as_bytes())
            .is_none()
    );
    gateway.close().await;
    let response = client.await;
    assert!(response.is_empty());
    assert!(TcpStream::connect(browser.address).await.is_err());

    let (other, browser, _) = fixture().await;
    assert!(browser.authorize().await.starts_with("HTTP/1.1 204"));
    other.close().await;
}

#[tokio::test]
async fn closing_after_consume_blocks_the_socket_and_never_restores_the_ticket() {
    let (gateway, browser, _) = fixture().await;
    let incoming = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let (client, accepted) = tokio::join!(
        TcpStream::connect(incoming.local_addr().unwrap()),
        incoming.accept()
    );
    let permit = Arc::new(Semaphore::new(1)).acquire_owned().await.unwrap();
    let mut guarded = GuardedSocket {
        socket: accepted.unwrap().0,
        access: gateway.access.clone(),
        _permit: permit,
        deadline: watch::channel(None).1,
        navigation: Arc::default(),
    };
    let cookie = gateway.access.authorize(browser.ticket.as_bytes()).unwrap();
    assert!(
        gateway
            .access
            .authorize(browser.ticket.as_bytes())
            .is_none()
    );
    gateway.revoke();
    let response = format!(
        "HTTP/1.1 204 No Content\r\nSet-Cookie: {}\r\n\r\n",
        cookie.to_str().unwrap()
    );
    assert_eq!(
        guarded
            .write_all(response.as_bytes())
            .await
            .unwrap_err()
            .kind(),
        io::ErrorKind::ConnectionAborted
    );
    drop(guarded);
    assert!(read_response(client.unwrap()).await.is_empty());
    assert!(
        gateway
            .access
            .authorize(browser.ticket.as_bytes())
            .is_none()
    );
    gateway.close().await;
    let (other, browser, _) = fixture().await;
    assert!(browser.authorize().await.starts_with("HTTP/1.1 204"));
    other.close().await;
}

#[tokio::test(start_paused = true)]
async fn exact_expiry_rejects_unused_ticket_and_existing_cookie() {
    let duration = Duration::from_secs(5);
    let ticket_access = Access::new(18081, PARENT, duration).unwrap();
    let cookie_access = Access::new(18082, PARENT, duration).unwrap();
    let get_ticket = |access: &Access| {
        let endpoint: Value = serde_json::to_value(access.endpoint()).unwrap();
        endpoint["url"]
            .as_str()
            .unwrap()
            .split_once('#')
            .unwrap()
            .1
            .to_owned()
    };
    let cookie = cookie_access
        .authorize(get_ticket(&cookie_access).as_bytes())
        .unwrap();
    let cookie = cookie.to_str().unwrap().split_once(';').unwrap().0;
    let request = Request::builder()
        .uri("/app")
        .header(header::HOST, "unused")
        .header(header::COOKIE, cookie)
        .body(())
        .unwrap();
    let mut request = request;
    request.headers_mut().insert(
        header::HOST,
        cookie_access.endpoint().origin()[7..].parse().unwrap(),
    );
    let last = Access::new(18083, PARENT, duration).unwrap();
    tokio::time::advance(duration - Duration::from_millis(1)).await;
    assert!(last.authorize(get_ticket(&last).as_bytes()).is_some());
    assert!(matches!(cookie_access.route(&request), Route::Http(_)));
    tokio::time::advance(Duration::from_millis(1)).await;
    assert!(
        ticket_access
            .authorize(get_ticket(&ticket_access).as_bytes())
            .is_none()
    );
    assert!(matches!(
        cookie_access.route(&request),
        Route::Reject(StatusCode::FORBIDDEN)
    ));
}
