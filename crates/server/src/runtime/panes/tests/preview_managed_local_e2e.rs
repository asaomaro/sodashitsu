use super::*;
use crate::runtime::ws::ManagedPreviewRun;
use futures_util::SinkExt;
use std::{
    collections::BTreeSet,
    fs, io,
    net::{Ipv4Addr, SocketAddr},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    task::JoinHandle,
};
use tokio_tungstenite::{WebSocketStream, client_async, tungstenite::client::IntoClientRequest};

const EVENT: &[u8] = b"data: managed helper upstream\n\n";
const APP_PING: &str = "managed helper app echo";

async fn read_through(socket: &mut TcpStream, boundary: &[u8]) -> Vec<u8> {
    let mut result = Vec::new();
    while !result.ends_with(boundary) {
        result.push(socket.read_u8().await.unwrap());
        assert!(result.len() <= 32 * 1024);
    }
    result
}

fn application(listener: TcpListener) -> JoinHandle<()> {
    tokio::spawn(async move {
        let (mut events, _) = listener.accept().await.unwrap();
        let request = read_through(&mut events, b"\r\n\r\n").await;
        assert!(request.starts_with(b"GET /events HTTP/1.1\r\n"));
        events
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            )
            .await
            .unwrap();
        events.write_all(EVENT).await.unwrap();
        let see_http_eof = async {
            let mut suffix = Vec::new();
            events.read_to_end(&mut suffix).await.unwrap();
            assert!(suffix.is_empty() || suffix == b"0\r\n\r\n");
        };
        let see_ws_eof = async {
            let (socket, _) = listener.accept().await.unwrap();
            let mut socket = accept_async(socket).await.unwrap();
            while let Some(Ok(message)) = socket.next().await {
                if message.is_close() {
                    return;
                }
                assert!(message.is_text() || message.is_binary());
                socket.send(message).await.unwrap();
            }
        };
        tokio::join!(see_http_eof, see_ws_eof);
    })
}

struct Browser {
    address: SocketAddr,
    host: String,
    origin: String,
    cookie: String,
}

impl Browser {
    async fn authorize(endpoint: &Value) -> Self {
        let origin = endpoint["origin"].as_str().unwrap().to_owned();
        let host = origin.strip_prefix("http://").unwrap().to_owned();
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, offer_port(endpoint)));
        let url = endpoint["url"].as_str().unwrap();
        let ticket = url
            .strip_prefix(&format!("{origin}/.soda-preview/bootstrap#"))
            .unwrap();
        let mut socket = TcpStream::connect(address).await.unwrap();
        socket.write_all(format!(
            "POST /.soda-preview/authorize HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ticket}", ticket.len()
        ).as_bytes()).await.unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 204"));
        let cookie = response
            .lines()
            .find_map(|line| line.strip_prefix("set-cookie: "))
            .unwrap()
            .split_once(';')
            .unwrap()
            .0
            .to_owned();
        Self {
            address,
            host,
            origin,
            cookie,
        }
    }

    async fn events(&self) -> TcpStream {
        let mut stream = TcpStream::connect(self.address).await.unwrap();
        stream
            .write_all(
                format!(
                    "GET /events HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\n\r\n",
                    self.host, self.cookie
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        assert!(
            read_through(&mut stream, EVENT)
                .await
                .starts_with(b"HTTP/1.1 200")
        );
        stream
    }

    async fn websocket(&self) -> WebSocketStream<TcpStream> {
        let mut request = format!("ws://{}/echo", self.host)
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("origin", self.origin.parse().unwrap());
        request
            .headers_mut()
            .insert("cookie", self.cookie.parse().unwrap());
        let stream = TcpStream::connect(self.address).await.unwrap();
        client_async(request, stream).await.unwrap().0
    }
}

struct Display {
    helper: ManagedPreviewRun,
    opened: OpenedDisplay,
}

struct OpenedDisplay {
    address: SocketAddr,
    events: TcpStream,
    websocket: WebSocketStream<TcpStream>,
    app: JoinHandle<()>,
}

async fn echo(socket: &mut WebSocketStream<TcpStream>, message: &str) {
    let sent = Message::Text(message.into());
    socket.send(sent.clone()).await.unwrap();
    assert_eq!(socket.next().await.unwrap().unwrap(), sent);
}

impl Display {
    async fn open(
        f: &AgentHttpFixture,
        viewer: &mut Socket,
        requester: &mut Socket,
        listener: TcpListener,
    ) -> Self {
        let shared = f.server.shared.clone();
        let secret = f.secret();
        let caller =
            CallerGrant::new(shared.auth.clone(), shared.clients.clone(), secret.clone()).unwrap();
        let (id, owner, _) = grant_viewer(f, viewer, secret).await;
        let mut helper =
            start_managed_preview(shared, caller, owner, id, ManagedPreviewPauses::default())
                .await
                .unwrap();
        let ready = helper.ready().await.unwrap();
        let target = Target {
            workspace_id: f.workspace,
            pane_id: f.pane,
            run_id: f.run,
        };
        assert_eq!(
            (ready.lease.viewer_id, ready.target, ready.origin),
            (id, target, f.server.url())
        );
        let opened = OpenedDisplay::open(f, viewer, requester, listener, id).await;
        Self { helper, opened }
    }

    async fn ended(mut self, shared: &crate::runtime::Shared, requested: bool) {
        let result = self.helper.wait().await;
        if requested {
            assert!(result.is_ok(), "a requested stop returned {result:?}");
        } else {
            assert!(
                matches!(
                    result,
                    Ok(()) | Err(sodashitsu_preview_helper::Error::Call(CallError::Transport))
                ),
                "{result:?}"
            );
        }
        assert!(
            !shared
                .clients
                .is_live_connection(&self.helper.connection_id.to_string())
        );
        self.opened.ended().await;
    }
}

impl OpenedDisplay {
    async fn open(
        f: &AgentHttpFixture,
        viewer: &mut Socket,
        requester: &mut Socket,
        listener: TcpListener,
        id: Uuid,
    ) -> Self {
        let target = Target {
            workspace_id: f.workspace,
            pane_id: f.pane,
            run_id: f.run,
        };
        let request =
            prepare_app(requester, target, id, listener.local_addr().unwrap().port()).await;
        let endpoint = wait_offer(viewer, id, request.clone()).await;
        let app = application(listener);
        let browser = Browser::authorize(&endpoint).await;
        let events = browser.events().await;
        let mut websocket = browser.websocket().await;
        echo(&mut websocket, APP_PING).await;
        let accepted = viewer
            .call(
                "preview_view_accept",
                Some(json!({"viewer_id":id,"request_id":request})),
            )
            .await;
        assert_eq!(accepted["result"]["status"], "view_opened", "{accepted}");
        Self {
            address: browser.address,
            events,
            websocket,
            app,
        }
    }

    async fn ended(mut self) {
        let mut remaining = Vec::new();
        self.events.read_to_end(&mut remaining).await.unwrap();
        assert!(
            self.websocket.next().await.is_none_or(
                |message| message.is_err() || message.is_ok_and(|frame| frame.is_close())
            )
        );
        self.app.await.unwrap();
        timeout(WAIT, async {
            loop {
                match TcpStream::connect(self.address).await {
                    Err(error) => {
                        assert_eq!(error.kind(), io::ErrorKind::ConnectionRefused);
                        break;
                    }
                    Ok(_) => sleep(Duration::from_millis(10)).await,
                }
            }
        })
        .await
        .unwrap();
    }
}

#[derive(PartialEq, Eq, Debug)]
struct Resources {
    processes: BTreeSet<u32>,
    panes: BTreeSet<Uuid>,
    files: BTreeSet<PathBuf>,
    listeners: BTreeSet<u16>,
}

fn listening_ports() -> BTreeSet<u16> {
    let sockets: BTreeSet<_> = fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter_map(|entry| {
            let target = fs::read_link(entry.ok()?.path()).ok()?;
            Some(
                target
                    .to_str()?
                    .strip_prefix("socket:[")?
                    .strip_suffix(']')?
                    .to_owned(),
            )
        })
        .collect();
    let mut output = BTreeSet::new();
    for table in ["/proc/self/net/tcp", "/proc/self/net/tcp6"] {
        let table = fs::read_to_string(table).unwrap();
        for row in table.lines().skip(1) {
            let columns: Vec<_> = row.split_ascii_whitespace().collect();
            if columns[3] == "0A" && sockets.contains(columns[9]) {
                let port = columns[1].rsplit_once(':').unwrap().1;
                output.insert(u16::from_str_radix(port, 16).unwrap());
            }
        }
    }
    output
}

fn state_paths(root: &Path, relative: &Path, paths: &mut BTreeSet<PathBuf>) {
    for entry in fs::read_dir(root.join(relative)).unwrap() {
        let entry = entry.unwrap();
        let path = relative.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            state_paths(root, &path, paths);
        }
        paths.insert(path);
    }
}

impl Resources {
    fn capture(f: &AgentHttpFixture) -> Self {
        let processes = fs::read_dir("/proc/self/task")
            .unwrap()
            .filter_map(|task| fs::read_to_string(task.ok()?.path().join("children")).ok())
            .flat_map(|children| {
                children
                    .split_ascii_whitespace()
                    .map(|id| id.parse().unwrap())
                    .collect::<Vec<_>>()
            })
            .collect();
        let (state, _) = f
            .server
            .shared
            .panes
            .source()
            .current_with_revision()
            .unwrap();
        let panes = state
            .snapshot()
            .workspaces
            .iter()
            .flat_map(|workspace| workspace.tabs.iter())
            .flat_map(|tab| tab.panes.iter())
            .map(|pane| pane.id)
            .collect();
        let mut files = BTreeSet::new();
        state_paths(&f.root.join("state"), Path::new(""), &mut files);
        Self {
            processes,
            panes,
            files,
            listeners: listening_ports(),
        }
    }
}

async fn start_terminal_witness(f: &AgentHttpFixture) -> (Uuid, Uuid) {
    let shell = f.root.join("terminal-witness.sh");
    fs::write(
        &shell,
        b"#!/bin/sh\nwhile IFS= read -r line; do printf 'child:%s\\n' \"$line\"; done\n",
    )
    .unwrap();
    fs::set_permissions(&shell, fs::Permissions::from_mode(0o700)).unwrap();
    let panes = &f.server.shared.panes;
    let created = panes
        .call(
            f.secret(),
            Operation::Create {
                cwd: f.root.to_str().unwrap().to_owned(),
                shell: shell.to_str().unwrap().to_owned(),
            },
        )
        .await
        .unwrap();
    let pane = created["pane_id"].as_str().unwrap().parse().unwrap();
    let status = panes
        .call(f.secret(), Operation::Status(pane))
        .await
        .unwrap();
    (pane, status["run_id"].as_str().unwrap().parse().unwrap())
}

#[derive(Clone, Copy)]
enum Stop {
    Screen,
    Logout,
    Run,
    Server,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run alone by the preview managed local smoke for isolated process and TCP accounting"]
async fn preview_managed_local_end_to_end() {
    for stop in [Stop::Screen, Stop::Logout, Stop::Run, Stop::Server] {
        timeout(Duration::from_secs(12), scenario(stop))
            .await
            .unwrap();
    }
}

async fn scenario(stop: Stop) {
    let mut f = AgentHttpFixture::new().await;
    let shared = f.server.shared.clone();
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let mut requester = Socket::open(&f, &f.cookie).await;
    let terminal = if matches!(stop, Stop::Screen) {
        Some(start_terminal_witness(&f).await)
    } else {
        None
    };
    let secret = f.secret();
    let grant = shared
        .clients
        .connection(&shared.auth, secret.clone(), viewer.id.parse().unwrap())
        .unwrap();
    let app = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let mut before = Resources::capture(&f);
    let auth_file = f.root.join("state/auth.json");
    let original_auth = fs::read(&auth_file).unwrap();
    let display = Display::open(&f, &mut viewer, &mut requester, app).await;
    assert!(before.listeners.insert(display.opened.address.port()));
    assert_eq!(Resources::capture(&f), before);
    assert!(
        fs::read(auth_file).unwrap() == original_auth,
        "helper changed stored authentication"
    );
    match stop {
        Stop::Screen => {
            let (pane_id, run_id) = terminal.unwrap();
            let mut sibling_viewer = Socket::open(&f, &f.cookie).await;
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
            let mut sibling =
                Display::open(&f, &mut sibling_viewer, &mut requester, listener).await;
            viewer.close().await;
            display.ended(&shared, false).await;
            echo(
                &mut sibling.opened.websocket,
                "still open after other screen closed",
            )
            .await;
            let grant = shared
                .clients
                .connection(
                    &shared.auth,
                    secret.clone(),
                    sibling_viewer.id.parse().unwrap(),
                )
                .unwrap();
            let mut rendered = shared
                .panes
                .observe(secret.clone(), pane_id, run_id, grant.clone())
                .await
                .unwrap();
            let typed = "sibling terminal still live";
            let result = shared
                .panes
                .call(
                    secret.clone(),
                    Operation::Input(pane_id, run_id, grant, format!("{typed}\n").into_bytes()),
                )
                .await
                .unwrap();
            assert_eq!(result["accepted_bytes"], typed.len() + 1);
            let output = format!("child:{typed}");
            rendered
                .wait_for(|observation| {
                    observation.display.as_ref().is_some_and(|screen| {
                        screen
                            .normal
                            .lines
                            .iter()
                            .any(|row| row.text.contains(&output))
                    })
                })
                .await
                .unwrap();
            sibling.helper.request_stop();
            sibling.ended(&shared, true).await;
            sibling_viewer.close().await;
        }
        Stop::Logout => {
            super::super::super::transfer_ws::logout(&f, &f.cookie).await;
            display.ended(&shared, false).await;
        }
        Stop::Run => {
            shared
                .panes
                .call(secret, Operation::Stop(f.pane, f.run, grant))
                .await
                .unwrap();
            display.ended(&shared, false).await;
        }
        Stop::Server => {
            shared.clients.stop();
            display.ended(&shared, false).await;
            assert!(f.server.wait().await.unwrap().complete);
            std::fs::remove_dir_all(f.root.clone()).unwrap();
            return;
        }
    }
    f.finish().await;
}
#[derive(Clone, Copy)]
enum ControllerEnd {
    Stop,
    Unwatch,
    Socket,
    Logout,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_controller_local_end_to_end() {
    for end in [
        ControllerEnd::Stop,
        ControllerEnd::Unwatch,
        ControllerEnd::Socket,
        ControllerEnd::Logout,
    ] {
        timeout(Duration::from_secs(12), controller_scenario(end))
            .await
            .unwrap();
    }
}

async fn controller_scenario(end: ControllerEnd) {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let home = f.secret();
    let other_cookie = another_cookie(&f).await;
    let independent_secret = shared.auth.cookies().parse(Some(&other_cookie)).unwrap();
    let (pane, run) = start_terminal_witness(&f).await;
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let mut independent = Socket::open(&f, &other_cookie).await;
    let mut requester = Socket::open(&f, &other_cookie).await;
    let (viewer_id, _, selection) = grant_viewer(&f, &mut viewer, home).await;
    let (other_id, independent_grant, _) =
        grant_viewer(&f, &mut independent, independent_secret.clone()).await;
    for (socket, id) in [(&mut viewer, viewer_id), (&mut independent, other_id)] {
        assert_eq!(
            socket
                .call("preview_helper_start", Some(json!({"viewer_id":id})))
                .await["result"],
            json!({})
        );
    }
    let live = OpenedDisplay::open(
        &f,
        &mut viewer,
        &mut requester,
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap(),
        viewer_id,
    )
    .await;
    let mut other = OpenedDisplay::open(
        &f,
        &mut independent,
        &mut requester,
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap(),
        other_id,
    )
    .await;
    assert_ne!(live.address, other.address);
    let mut terminal = shared
        .panes
        .observe(
            independent_secret.clone(),
            pane,
            run,
            independent_grant.clone(),
        )
        .await
        .unwrap();
    let terminal_input = |text: &'static str| {
        let secret = independent_secret.clone();
        let grant = independent_grant.clone();
        async move {
            let report = shared
                .panes
                .call(
                    secret,
                    Operation::Input(pane, run, grant, format!("{text}\n").into_bytes()),
                )
                .await
                .unwrap();
            assert_eq!(report["accepted_bytes"], text.len() + 1);
            format!("child:{text}")
        }
    };
    let before = terminal_input("sibling input before close").await;
    terminal
        .wait_for(|observation| {
            observation.display.as_ref().is_some_and(|screen| {
                screen
                    .normal
                    .lines
                    .iter()
                    .any(|row| row.text.contains(&before))
            })
        })
        .await
        .unwrap();
    echo(&mut other.websocket, "independent preview before close").await;

    match end {
        ControllerEnd::Stop => {
            assert_eq!(
                viewer
                    .call("preview_helper_stop", Some(json!({"viewer_id":viewer_id})))
                    .await["result"],
                json!({})
            );
            // An explicit success means the previously bound TCP listener has already joined.
            assert_eq!(
                TcpStream::connect(live.address).await.unwrap_err().kind(),
                io::ErrorKind::ConnectionRefused
            );
        }
        ControllerEnd::Unwatch => assert_eq!(
            viewer.call("preview_unwatch", Some(selection)).await["result"],
            json!({"removed":true})
        ),
        ControllerEnd::Socket => viewer.send_close().await,
        ControllerEnd::Logout => super::super::super::transfer_ws::logout(&f, &f.cookie).await,
    }
    live.ended().await;
    echo(&mut other.websocket, "independent preview after close").await;
    let after = terminal_input("sibling input after close").await;
    terminal
        .wait_for(|observation| {
            observation.display.as_ref().is_some_and(|screen| {
                screen
                    .normal
                    .lines
                    .iter()
                    .any(|row| row.text.contains(&after))
            })
        })
        .await
        .unwrap();
    assert_eq!(
        independent
            .call("preview_helper_stop", Some(json!({"viewer_id":other_id})))
            .await["result"],
        json!({})
    );
    other.ended().await;
    independent.close().await;
    requester.close().await;
    drop(viewer);
    f.finish().await;
}
