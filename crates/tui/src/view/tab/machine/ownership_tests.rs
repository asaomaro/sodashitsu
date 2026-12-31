use super::*;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_util::{FutureExt, SinkExt, StreamExt};
use serde_json::{Value, json};
use sodashitsu_domain::{SessionDocument, Snapshot, Workspace};
use sodashitsu_terminal::{
    LiveConfig, LiveSession, QueryContext, ResponseRole,
    render::{RenderBuffer, RenderCache},
};
use tokio::signal::unix::{SignalKind, signal};
use tokio_tungstenite::tungstenite::{
    Message,
    handshake::server::{Request, Response},
};

async fn socket_pair() -> (
    sodashitsu_management_client::loopback::WebSocket,
    tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>,
) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = async {
        let (socket, _) = listener.accept().await.unwrap();
        tokio_tungstenite::accept_hdr_async(socket, |_: &Request, mut response: Response| {
            response.headers_mut().insert(
                "sec-websocket-protocol",
                sodashitsu_management_client::PROTOCOL.parse().unwrap(),
            );
            Ok(response)
        })
        .await
        .unwrap()
    };
    let endpoint =
        sodashitsu_management_client::loopback::Loopback::parse(&format!("http://{address}"))
            .unwrap();
    let client = endpoint.open("Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X");
    let (client, server) = tokio::join!(client, server);
    (client.unwrap(), server)
}

fn packets(target: Target, text: &[u8]) -> [Value; 3] {
    let mut terminal = LiveSession::new(
        LiveConfig {
            cols: 8,
            rows: 4,
            scrollback: 12,
            ..LiveConfig::default()
        },
        QueryContext::default(),
        ResponseRole::Owner,
    )
    .unwrap();
    terminal.feed(text).unwrap();
    let mut cache = RenderCache::default();
    let view = cache.capture(&terminal).unwrap();
    let keys = |buffer: &RenderBuffer| json!({"history":buffer.history,"cursor":buffer.cursor,"lines":buffer.lines.iter().map(|row| &row.key).collect::<Vec<_>>()});
    [
        json!({"event":"terminal_begin","pane_id":target.pane_id,"run_id":target.run_id,"sequence":"1","base_sequence":null,"cols":view.cols,"rows":view.rows,"normal":keys(&view.normal),"alternate":keys(&view.alternate),"alternate_active":view.alternate_active,"cursor":view.cursor,"input":view.input,"palette":view.palette,"host_palette":view.host_palette,"limits":view.limits,"metadata":view.metadata}),
        json!({"event":"terminal_rows","pane_id":target.pane_id,"run_id":target.run_id,"sequence":"1","rows":view.normal.lines.iter().chain(&view.alternate.lines).collect::<Vec<_>>()}),
        json!({"event":"terminal_commit","pane_id":target.pane_id,"run_id":target.run_id,"sequence":"1","exit":null,"error":null}),
    ]
}

fn signals() -> Signals {
    Signals {
        stop: Stop::new().unwrap(),
        resize: crate::view::ResizeSignal(signal(SignalKind::window_change()).unwrap()),
        quit_prefix: false,
        input: Some(Interactive::new()),
        cycle: None,
        pane_direction: None,
        tab_move: None,
        workspace_key: None,
        machine_key: None,
        machine_unknown: false,
        machine_cancel_enabled: false,
        machine_realm: None,
        remote: false,
        git_supported: true,
        question_key: None,
        question_form_keys: Vec::new(),
        waiting_key: None,
        fork_key: None,
        fork_branch_keys: vec![],
        schedule_keys: vec![],
        history_key: None,
        git_keys: vec![],
        tools_panel_keys: vec![],
        local_workspace_keys: vec![],
        workspace_file: local_workspace::FileBackground::default(),
        workspace_project: local_workspace::ProjectBackground::default(),
        local_work: super::super::local_work::Background::default(),
        session_tools_draft: None,
        local_work_keys: Vec::new(),
        local_inspection_keys: Vec::new(),
        workspace_persistent: local_workspace::WorkspacePersistent::default(),
        workspace_report: std::sync::Arc::default(),
        graph_keys: vec![],
        window_actions: vec![],
        tab_management_keys: vec![],
        file_toggle: None,
        file_origin: None,
        file_result: None,
        file_report: std::sync::Arc::default(),
        edit_tab: None,
        restore_by: None,
        frame_resized: false,
    }
}

async fn project(
    viewer: &mut Viewer<'_>,
    peer: &mut tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>,
    target: Target,
    text: &[u8],
) {
    for packet in packets(target, text) {
        peer.send(Message::Text(packet.to_string().into()))
            .await
            .unwrap();
        let TabEvent::Frame(owner, kind, text) = viewer.connection.receive().await.unwrap() else {
            panic!("expected frame")
        };
        assert_eq!(owner, target);
        viewer
            .panes
            .get_mut(&owner.pane_id)
            .unwrap()
            .projection
            .receive_kind(kind, text.as_bytes())
            .unwrap();
    }
}

#[tokio::test]
async fn same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input() {
    tokio::time::timeout(Duration::from_secs(10), ownership_case())
        .await
        .expect("ownership fixture timed out");
}

async fn ownership_case() {
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 30,
            ws_col: 100,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::from_u128(2),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket_a, mut peer_a) = socket_pair().await;
    let (socket_b, mut peer_b) = socket_pair().await;
    let a = connection::tab::test_connection(socket_a, &document, target);
    let b = connection::tab::test_connection(socket_b, &document, target);
    let endpoint = Endpoint::parse("http://127.0.0.1:1").unwrap();
    let mut source = crate::file_source::FileSourceHost::default();
    let mut viewer = new_viewer(
        &terminal,
        a,
        signals(),
        endpoint,
        "",
        CursorMode::Terminal,
        "A".into(),
        &mut source,
    );
    viewer.pane_management_pending = Some(pane_management::Pending::test_gate());
    viewer.resume_input().unwrap();
    assert!(
        !viewer.signals.input.as_ref().unwrap().is_ready(),
        "pane management must gate input before projection and ACK"
    );
    project(&mut viewer, &mut peer_a, target, b"FROM_A").await;
    viewer
        .present(Stamp {
            target,
            sequence: 1,
        })
        .await
        .unwrap();
    let ack = peer_a.next().await.unwrap().unwrap().into_text().unwrap();
    assert!(ack.contains("pane_ack"));
    viewer
        .signals
        .input
        .as_mut()
        .unwrap()
        .begin_overlay(Overlay::TabManagementRename, 0);
    assert!(
        viewer
            .signals
            .input
            .as_ref()
            .unwrap()
            .decoder
            .overlay_open()
    );
    viewer.suspend_for_switch().await.unwrap();
    assert!(
        !viewer
            .signals
            .input
            .as_ref()
            .unwrap()
            .decoder
            .overlay_open(),
        "cancellation must retire the overlay before restoring the pane"
    );
    viewer.pane_management_pending = Some(pane_management::Pending::test_gate());
    viewer.resume_input().unwrap();
    assert!(
        !viewer.signals.input.as_ref().unwrap().is_ready(),
        "pane management must keep input gated after ACK and before final verify"
    );
    viewer.pane_management_pending = Some(pane_management::Pending::test_final_verify(
        viewer.connection_epoch,
        viewer.connection.selection.scope,
        target.pane_id,
    ));
    assert!(
        viewer.finish_pane_management().await.unwrap().is_some(),
        "failed actor verify must exit safely"
    );
    assert!(
        !viewer.signals.input.as_ref().unwrap().is_ready(),
        "failed final verify must retain the input gate"
    );
    viewer.pane_management_pending = Some(pane_management::Pending::test_painted(
        viewer.connection_epoch,
    ));
    assert!(viewer.finish_pane_management().await.unwrap().is_none());
    assert!(
        viewer.signals.input.as_ref().unwrap().is_ready(),
        "verified pane may accept fresh input"
    );
    assert!(
        viewer.witness.is_some(),
        "verified pane must republish its drawing witness for browse and mouse"
    );
    let first_connection_epoch = viewer.connection_epoch;
    assert!(viewer.open_browse().unwrap());
    assert!(matches!(viewer.browse, BrowsePhase::Open(_)));
    viewer.leave_browse(None).await.unwrap();
    assert!(matches!(viewer.browse, BrowsePhase::Off));
    viewer.signals.input.as_mut().unwrap().read(b"pending A");
    viewer.send_input().await.unwrap();
    let old_request: Value =
        serde_json::from_str(&peer_a.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(old_request["method"], "pane_input");
    assert_eq!(
        URL_SAFE_NO_PAD
            .decode(old_request["params"]["data_base64"].as_str().unwrap())
            .unwrap(),
        b"pending A"
    );
    let old_id = old_request["id"].as_u64().unwrap();
    assert!(viewer.signals.input.as_ref().unwrap().reply_by().is_some());
    viewer.signals.input.as_mut().unwrap().read(b"queued A");
    // The peer accepted the input request but closes before replying. The
    // actual viewer receive path must preserve the outcome-unknown state.
    peer_a.close(None).await.unwrap();
    let outcome = viewer.view().await;
    assert!(matches!(
        &outcome,
        Err(Error::Connection(connection::Error::Transport))
    ));
    let outcome = classify_view_outcome(outcome, &viewer.signals);
    assert!(matches!(
        outcome,
        Err(Error::Connection(connection::Error::InputUnknown))
    ));
    assert!(!viewer.can_reconnect());
    viewer.queued.push_back(TabEvent::WaitingChanged);
    viewer.suspend_for_switch().await.unwrap();
    let Viewer {
        mut signals,
        source,
        ..
    } = viewer;
    signals.remote = true;
    signals.machine_realm = Some(connection::machine::MachineRealm {
        runtime_id: Uuid::from_u128(10),
        machine_id: Uuid::from_u128(11),
        profile_generation: Uuid::from_u128(12),
        peer_instance_id: Uuid::from_u128(13),
        scope_id: Uuid::from_u128(14),
    });
    let mut viewer = attach_viewer(
        &terminal,
        b,
        signals,
        endpoint,
        "",
        CursorMode::Terminal,
        "B".into(),
        source,
    );
    assert_ne!(viewer.connection_epoch, first_connection_epoch);
    assert!(matches!(viewer.browse, BrowsePhase::Off));
    assert!(viewer.witness.is_none());
    // A's peer has sent Close and the old socket has been dropped. A late
    // packet cannot reach B's viewer, even if closure is still propagating.
    let late_reply = json!({"id": old_id, "result": {"accepted_bytes": 9}});
    let late_frame = packets(target, b"LATE_A")[0].clone();
    for packet in [late_reply, late_frame] {
        if let Err(error) = peer_a.send(Message::Text(packet.to_string().into())).await {
            assert!(matches!(
                error,
                tokio_tungstenite::tungstenite::Error::Io(_)
                    | tokio_tungstenite::tungstenite::Error::ConnectionClosed
                    | tokio_tungstenite::tungstenite::Error::AlreadyClosed
                    | tokio_tungstenite::tungstenite::Error::Protocol(
                        tokio_tungstenite::tungstenite::error::ProtocolError::SendAfterClosing
                    )
            ));
            break;
        }
    }
    viewer.resume_input().unwrap();
    assert!(!viewer.signals.input.as_ref().unwrap().is_ready());
    assert!(viewer.signals.input.as_ref().unwrap().reply_by().is_none());
    assert!(viewer.signals.input.as_ref().unwrap().input_idle());
    assert!(viewer.queued.is_empty());
    assert!(viewer.active_target().is_err());
    assert!(viewer.connection.input(target, b"early").await.is_err());
    viewer.machine_pending = true;
    viewer.signals.machine_cancel_enabled = true;
    viewer.signals.restore_by = Some(Instant::now() + RESTORE_TAB_TIME);
    viewer
        .signals
        .input
        .as_mut()
        .unwrap()
        .begin_overlay(Overlay::Machine, 0);
    project(&mut viewer, &mut peer_b, target, b"FROM_B").await;
    assert!(viewer.active_target().is_err());
    viewer
        .present(Stamp {
            target,
            sequence: 1,
        })
        .await
        .unwrap();
    let ack = peer_b.next().await.unwrap().unwrap().into_text().unwrap();
    assert!(ack.contains("pane_ack"));
    assert_eq!(viewer.active_target().unwrap(), target);
    // A painted/ACKed candidate still owns no input until the controller's
    // handoff runs. Bytes already in the outer TTY are quarantined at handoff.
    assert!(!viewer.signals.input.as_ref().unwrap().is_ready());
    rustix::io::write(&pair.controller, b"stale").unwrap();
    tokio::time::timeout(Duration::from_secs(1), async {
        while terminal.pending_input().unwrap() < 5 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    finish_machine_handoff(&mut viewer).unwrap();
    assert!(viewer.signals.input.as_ref().unwrap().is_ready());
    let mut incoming = [0u8; 16];
    let length = terminal.read_input(&mut incoming).await.unwrap();
    assert_eq!(&incoming[..length], b"stale");
    viewer
        .signals
        .input
        .as_mut()
        .unwrap()
        .read(&incoming[..length]);
    assert!(viewer.signals.input.as_mut().unwrap().take().is_none());
    // Both remote rejections must survive the same narrow heading renderer
    // used by the real viewer, even with a long machine name.
    viewer.machine_label = "a very long machine label / 12345678".into();
    viewer
        .signals
        .input
        .as_mut()
        .unwrap()
        .enable_workspace_tabs();
    assert!(
        viewer
            .signals
            .handle_outer(Outer::Bytes(b"\x02H".to_vec()))
            .is_none()
    );
    let narrow = clear_and_heading(
        crate::screen::Size {
            columns: 64,
            rows: 10,
        },
        &viewer.heading(),
        CursorMode::Terminal,
    );
    assert!(narrow.contains("unavailable on remote machine"));
    assert!(
        viewer
            .heading()
            .starts_with("unavailable on remote machine / ")
    );
    viewer.signals.input.as_mut().unwrap().read(b"\x16");
    viewer.send_input().await.unwrap();
    let narrow = clear_and_heading(
        crate::screen::Size {
            columns: 64,
            rows: 10,
        },
        &viewer.heading(),
        CursorMode::Terminal,
    );
    assert!(narrow.contains("image paste unavailable on remote machine"));
    assert!(
        viewer
            .heading()
            .starts_with("image paste unavailable on remote machine / ")
    );
    viewer.signals.input.as_mut().unwrap().read(b"new B");
    if let Some(at) = viewer.signals.input.as_ref().unwrap().send_at() {
        tokio::time::sleep_until(at).await;
    }
    viewer.send_input().await.unwrap();
    let input: Value =
        serde_json::from_str(&peer_b.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(input["method"], "pane_input");
    assert_eq!(
        URL_SAFE_NO_PAD
            .decode(input["params"]["data_base64"].as_str().unwrap())
            .unwrap(),
        b"new B"
    );
}

#[tokio::test]
async fn real_viewer_quarantines_the_whole_browse_boundary_read() {
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 12,
            ws_col: 40,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::from_u128(88),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let connection = connection::tab::test_connection(socket, &document, target);
    let endpoint = Endpoint::parse("http://127.0.0.1:1").unwrap();
    let mut source = crate::file_source::FileSourceHost::default();
    let mut viewer = new_viewer(
        &terminal,
        connection,
        signals(),
        endpoint,
        "",
        CursorMode::Terminal,
        "A".into(),
        &mut source,
    );
    viewer
        .signals
        .input
        .as_mut()
        .unwrap()
        .enable_workspace_tabs();
    project(&mut viewer, &mut peer, target, b"one\r\ntwo").await;
    viewer
        .present(Stamp {
            target,
            sequence: 1,
        })
        .await
        .unwrap();
    assert!(
        peer.next()
            .await
            .unwrap()
            .unwrap()
            .into_text()
            .unwrap()
            .contains("pane_ack")
    );
    viewer
        .handle_normal_outer(Outer::Bytes(b"before\x02[after".to_vec()))
        .await
        .unwrap();
    assert!(matches!(viewer.browse, BrowsePhase::Open(_)));
    assert!(viewer.signals.input.as_mut().unwrap().take().is_none());
    viewer
        .handle_normal_outer(Outer::Bytes(b"beforeqafter".to_vec()))
        .await
        .unwrap();
    assert!(matches!(viewer.browse, BrowsePhase::Off));
    assert!(viewer.signals.input.as_mut().unwrap().take().is_none());
    let old = viewer.witness.clone().unwrap();
    viewer.signals.input.as_mut().unwrap().suspend_input();
    viewer.browse = BrowsePhase::Returning {
        owner: old.owner,
        after: old.epoch,
    };
    viewer.invalidate_frame();
    viewer.resume_input().unwrap();
    assert!(!viewer.signals.input.as_ref().unwrap().is_ready());
    viewer
        .handle_normal_outer(Outer::Bytes(b"blocked".to_vec()))
        .await
        .unwrap();
    assert!(viewer.signals.input.as_mut().unwrap().take().is_none());
    viewer.redraw().await.unwrap();
    assert!(viewer.signals.input.as_ref().unwrap().is_ready());
    viewer
        .handle_normal_outer(Outer::Bytes(b"fresh".to_vec()))
        .await
        .unwrap();
    assert!(
        matches!(viewer.signals.input.as_mut().unwrap().take(), Some(Job::Keys(bytes)) if bytes == b"fresh")
    );
}

#[tokio::test]
async fn arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key() {
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 12,
            ws_col: 80,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::new_v4(),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let connection = connection::tab::test_connection(socket, &document, target);
    let mut source = crate::file_source::FileSourceHost::default();
    let mut viewer = new_viewer(
        &terminal,
        connection,
        signals(),
        Endpoint::parse("http://127.0.0.1:1").unwrap(),
        "",
        CursorMode::Terminal,
        "A".into(),
        &mut source,
    );
    viewer.layout_pending = Some(layout_restore::Pending::Editing);
    viewer.resume_input().unwrap();
    assert!(!viewer.signals.input.as_ref().unwrap().is_ready());
    project(&mut viewer, &mut peer, target, b"ready").await;
    assert!(!viewer.arrangement_projection_ready());
    viewer
        .present(Stamp {
            target,
            sequence: 1,
        })
        .await
        .unwrap();
    let _ = peer.next().await.unwrap().unwrap();
    assert!(viewer.arrangement_projection_ready());
    assert!(
        !viewer.signals.input.as_ref().unwrap().is_ready(),
        "ACK alone must not release the gate"
    );
    viewer.signals.cycle = Some(Cycle::Next);
    assert!(
        !viewer.arrangement_projection_ready(),
        "pending navigation invalidates final verification"
    );
    viewer.signals.cycle = None;
    viewer.suspend_for_switch().await.unwrap();
    viewer.layout_pending = Some(layout_restore::Pending::Editing);
    assert!(matches!(
        viewer
            .handle_normal_outer(Outer::Bytes(b"\x02q".to_vec()))
            .await
            .unwrap(),
        Some(Exit::Quit)
    ));
    assert!(
        viewer
            .handle_normal_outer(Outer::Bytes(b"\x02".to_vec()))
            .await
            .unwrap()
            .is_none()
    );
    assert!(matches!(
        viewer
            .handle_normal_outer(Outer::Bytes(b"q".to_vec()))
            .await
            .unwrap(),
        Some(Exit::Quit)
    ));
    assert!(
        viewer
            .handle_normal_outer(Outer::Bytes(b"\x1b[200~\x02q".to_vec()))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        viewer
            .handle_normal_outer(Outer::Bytes(b"\x1b[201~".to_vec()))
            .await
            .unwrap()
            .is_none()
    );
    viewer
        .handle_normal_outer(Outer::Bytes(b"\x1b[200~blocked".to_vec()))
        .await
        .unwrap();
    assert!(viewer.signals.input.as_mut().unwrap().take().is_none());
    viewer.layout_pending = None;
    viewer.redraw().await.unwrap();
    viewer.resume_input().unwrap();
    viewer
        .handle_normal_outer(Outer::Bytes(b"tail\x1b[201~".to_vec()))
        .await
        .unwrap();
    assert!(viewer.signals.input.as_mut().unwrap().take().is_none());
    viewer
        .handle_normal_outer(Outer::Bytes(b"fresh".to_vec()))
        .await
        .unwrap();
    assert!(
        matches!(viewer.signals.input.as_mut().unwrap().take(), Some(Job::Keys(bytes)) if bytes == b"fresh")
    );
}

#[tokio::test]
async fn arrangement_final_verify_redraw_publishes_fresh_witness_before_resume() {
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    use sodashitsu_protocol::local_tui::{
        ACCEPTED, ArrangementWitness, REQUEST_BYTES, Scope, socket_name,
    };
    use std::os::linux::net::SocketAddrExt;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 12,
            ws_col: 80,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::new_v4(),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let connection = connection::tab::test_connection(socket, &document, target);
    let scope = Scope {
        instance: Uuid::new_v4(),
        device: 91,
        inode: 17,
    };
    let (credential, _) = tokio::net::UnixStream::pair().unwrap();
    let uid = credential.peer_cred().unwrap().uid();
    let address =
        std::os::unix::net::SocketAddr::from_abstract_name(socket_name(scope.instance)).unwrap();
    let listener = tokio::net::UnixListener::bind_addr(&address.into()).unwrap();
    let endpoint = Endpoint::local(
        "127.0.0.1:1".parse().unwrap(),
        sodashitsu_management_client::local_tui::LocalSocket::new(scope, uid),
    )
    .unwrap();
    let mut source = crate::file_source::FileSourceHost::default();
    let mut viewer = new_viewer(
        &terminal,
        connection,
        signals(),
        endpoint,
        "Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X",
        CursorMode::Terminal,
        "A".into(),
        &mut source,
    );
    viewer.layout_pending = Some(layout_restore::Pending::Editing);
    project(&mut viewer, &mut peer, target, b"ready").await;
    assert!(!viewer.arrangement_projection_ready());
    viewer
        .present(Stamp {
            target,
            sequence: 1,
        })
        .await
        .unwrap();
    let _ = peer.next().await.unwrap().unwrap();
    assert!(viewer.arrangement_projection_ready());
    assert!(!viewer.signals.input.as_ref().unwrap().is_ready());
    let expected = ArrangementWitness {
        edit_connection_id: Uuid::from_u128(700),
        screen: viewer
            .connection
            .arrangement_screen(target.pane_id, Some(target))
            .unwrap(),
        observed_digest: [1; 32],
    };
    let epoch = viewer.connection_epoch;
    let previous = viewer.witness.as_ref().unwrap().epoch;
    viewer.layout_pending = Some(layout_restore::Pending::Awaiting {
        expected: layout_restore::Expected::Arrangement(expected),
        epoch,
        notice: None,
    });
    let server = async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut preamble = [0; REQUEST_BYTES];
        stream.read_exact(&mut preamble).await.unwrap();
        stream.write_u8(ACCEPTED).await.unwrap();
        let mut headers = Vec::new();
        while !headers.ends_with(b"\r\n\r\n") {
            headers.push(stream.read_u8().await.unwrap());
        }
        let headers = String::from_utf8(headers).unwrap().to_ascii_lowercase();
        assert!(headers.contains(&format!("soda-connection-id: {}", Uuid::from_u128(900))));
        let length = headers
            .lines()
            .find_map(|l| {
                l.strip_prefix("content-length:")
                    .and_then(|v| v.trim().parse::<usize>().ok())
            })
            .unwrap();
        let mut body = vec![0; length];
        stream.read_exact(&mut body).await.unwrap();
        let request: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(request["op"], "verify");
        assert_eq!(
            request["expected"]["edit_connection_id"],
            Uuid::from_u128(700).to_string()
        );
        let body = br#"{"status":"ok","result":{"op":"verified"}}"#;
        stream
            .write_all(
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).as_bytes(),
            )
            .await
            .unwrap();
        stream.write_all(body).await.unwrap();
    };
    let (finished, ()) = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(viewer.finish_arrangement(), server)
    })
    .await
    .expect("final verify request and response timed out");
    assert!(finished.unwrap().is_none());
    assert!(viewer.layout_pending.is_none());
    assert!(viewer.signals.input.as_ref().unwrap().is_ready());
    assert!(
        viewer
            .witness
            .as_ref()
            .is_some_and(|w| w.epoch.0 > previous.0 && w.owner.target == target)
    );
}

#[tokio::test]
async fn transfer_final_verify_redraw_publishes_fresh_witness_before_resume() {
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    use sodashitsu_protocol::local_tui::{
        ACCEPTED, REQUEST_BYTES, Scope, TransferExpected, socket_name,
    };
    use std::os::linux::net::SocketAddrExt;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 12,
            ws_col: 80,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::new_v4(),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let connection = connection::tab::test_connection(socket, &document, target);
    let scope = Scope {
        instance: Uuid::new_v4(),
        device: 91,
        inode: 17,
    };
    let (credential, _) = tokio::net::UnixStream::pair().unwrap();
    let uid = credential.peer_cred().unwrap().uid();
    let address =
        std::os::unix::net::SocketAddr::from_abstract_name(socket_name(scope.instance)).unwrap();
    let listener = tokio::net::UnixListener::bind_addr(&address.into()).unwrap();
    let endpoint = Endpoint::local(
        "127.0.0.1:1".parse().unwrap(),
        sodashitsu_management_client::local_tui::LocalSocket::new(scope, uid),
    )
    .unwrap();
    let mut source = crate::file_source::FileSourceHost::default();
    let mut viewer = new_viewer(
        &terminal,
        connection,
        signals(),
        endpoint,
        "Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X",
        CursorMode::Terminal,
        "A".into(),
        &mut source,
    );
    viewer.layout_pending = Some(layout_restore::Pending::Editing);
    project(&mut viewer, &mut peer, target, b"ready").await;
    assert!(!viewer.arrangement_projection_ready());
    viewer
        .present(Stamp {
            target,
            sequence: 1,
        })
        .await
        .unwrap();
    let _ = peer.next().await.unwrap().unwrap();
    assert!(viewer.arrangement_projection_ready());
    assert!(!viewer.signals.input.as_ref().unwrap().is_ready());
    let expected = TransferExpected::After {
        edit_connection_id: Uuid::from_u128(700),
        screen: viewer
            .connection
            .arrangement_screen(target.pane_id, Some(target))
            .unwrap(),
        previous_workspace_id: Uuid::from_u128(701),
        previous_tab_id: Uuid::from_u128(702),
        digest: [1; 32],
    };
    let epoch = viewer.connection_epoch;
    let previous = viewer.witness.as_ref().unwrap().epoch;
    viewer.layout_pending = Some(layout_restore::Pending::Awaiting {
        expected: layout_restore::Expected::Transfer(expected),
        epoch,
        notice: None,
    });
    let server = async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut preamble = [0; REQUEST_BYTES];
        stream.read_exact(&mut preamble).await.unwrap();
        stream.write_u8(ACCEPTED).await.unwrap();
        let mut headers = Vec::new();
        while !headers.ends_with(b"\r\n\r\n") {
            headers.push(stream.read_u8().await.unwrap());
        }
        let headers = String::from_utf8(headers).unwrap().to_ascii_lowercase();
        assert!(headers.starts_with("post /api/v1/terminal/move-pane "));
        assert!(headers.contains(&format!("soda-connection-id: {}", Uuid::from_u128(900))));
        let length = headers
            .lines()
            .find_map(|l| {
                l.strip_prefix("content-length:")
                    .and_then(|v| v.trim().parse::<usize>().ok())
            })
            .unwrap();
        let mut body = vec![0; length];
        stream.read_exact(&mut body).await.unwrap();
        let request: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(request["op"], "verify");
        assert_eq!(
            request["expected"]["edit_connection_id"],
            Uuid::from_u128(700).to_string()
        );
        let body = br#"{"status":"ok","result":{"op":"verified"}}"#;
        stream
            .write_all(
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).as_bytes(),
            )
            .await
            .unwrap();
        stream.write_all(body).await.unwrap();
    };
    let (finished, ()) = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(viewer.finish_arrangement(), server)
    })
    .await
    .expect("final verify request and response timed out");
    assert!(finished.unwrap().is_none());
    assert!(viewer.layout_pending.is_none());
    assert!(viewer.signals.input.as_ref().unwrap().is_ready());
    assert!(
        viewer
            .witness
            .as_ref()
            .is_some_and(|w| w.epoch.0 > previous.0 && w.owner.target == target)
    );
}

#[tokio::test]
async fn real_viewer_preserves_same_read_key_and_mouse_order() {
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 12,
            ws_col: 40,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::from_u128(89),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let connection = connection::tab::test_connection(socket, &document, target);
    let endpoint = Endpoint::parse("http://127.0.0.1:1").unwrap();
    let mut source = crate::file_source::FileSourceHost::default();
    let mut viewer = new_viewer(
        &terminal,
        connection,
        signals(),
        endpoint,
        "",
        CursorMode::Terminal,
        "A".into(),
        &mut source,
    );
    viewer
        .signals
        .input
        .as_mut()
        .unwrap()
        .enable_workspace_tabs();
    project(
        &mut viewer,
        &mut peer,
        target,
        b"\x1b[?1000h\x1b[?1006hhello",
    )
    .await;
    viewer
        .present(Stamp {
            target,
            sequence: 1,
        })
        .await
        .unwrap();
    peer.next().await.unwrap().unwrap();
    let epoch = viewer.witness.as_ref().unwrap().epoch;
    viewer
        .signals
        .input
        .as_mut()
        .unwrap()
        .publish_mouse_frame(epoch, 0);
    viewer
        .handle_normal_outer(Outer::Bytes(b"x\x1b[<0;1;3M\x1b[<0;1;3m".to_vec()))
        .await
        .unwrap();
    let input = viewer.signals.input.as_mut().unwrap();
    assert!(matches!(input.take(), Some(Job::Keys(bytes)) if bytes == b"x"));
    input.drop_taken();
    tokio::time::sleep(Duration::from_millis(6)).await;
    assert!(
        matches!(input.take(), Some(Job::Mouse(mouse)) if mouse.event.kind == crate::input::scrollback::MouseKind::Down)
    );
    input.drop_taken();
    tokio::time::sleep(Duration::from_millis(6)).await;
    assert!(
        matches!(input.take(), Some(Job::Mouse(mouse)) if mouse.event.kind == crate::input::scrollback::MouseKind::Up)
    );
    input.drop_taken();
    let epoch = viewer.witness.as_ref().unwrap().epoch;
    viewer
        .signals
        .input
        .as_mut()
        .unwrap()
        .publish_mouse_frame(epoch, 0);
    viewer
        .handle_normal_outer(Outer::Bytes(b"\x1b[<0;1;3M".to_vec()))
        .await
        .unwrap();
    viewer.redraw().await.unwrap();
    tokio::time::sleep(Duration::from_millis(6)).await;
    viewer.send_input().await.unwrap();
    assert!(viewer.signals.input.as_ref().unwrap().input_idle());
    assert!(peer.next().now_or_never().is_none());
    let epoch = viewer.witness.as_ref().unwrap().epoch;
    viewer
        .signals
        .input
        .as_mut()
        .unwrap()
        .publish_mouse_frame(epoch, 0);
    viewer
        .handle_normal_outer(Outer::Bytes(b"\x1b[<0;1;3M".to_vec()))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;
    viewer.send_input().await.unwrap();
    assert!(viewer.signals.input.as_ref().unwrap().input_idle());
    assert!(peer.next().now_or_never().is_none());
}

#[tokio::test]
async fn real_viewer_discards_browse_when_the_same_run_changes_buffer() {
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 12,
            ws_col: 40,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::from_u128(90),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let connection = connection::tab::test_connection(socket, &document, target);
    let endpoint = Endpoint::parse("http://127.0.0.1:1").unwrap();
    let mut source = crate::file_source::FileSourceHost::default();
    let mut viewer = new_viewer(
        &terminal,
        connection,
        signals(),
        endpoint,
        "",
        CursorMode::Terminal,
        "A".into(),
        &mut source,
    );
    project(&mut viewer, &mut peer, target, b"normal").await;
    viewer
        .present(Stamp {
            target,
            sequence: 1,
        })
        .await
        .unwrap();
    peer.next().await.unwrap().unwrap();
    assert!(viewer.open_browse().unwrap());
    let previous = viewer.owner().unwrap();
    let key = viewer
        .panes
        .get(&target.pane_id)
        .unwrap()
        .projection
        .current()
        .unwrap()
        .buffer()
        .lines[0]
        .clone();
    let position = crate::scrollback::CellPos { row: key, col: 0 };
    if let BrowsePhase::Open(session) = &mut viewer.browse {
        session.anchor = Some(position.clone());
        session.select_unit = crate::scrollback::SelectUnit::Word;
        session.rail_grab = Some(0);
        session.rail_binding = Some((
            crate::tab_layout::Area {
                column: 999,
                row: 2,
                width: 1,
                height: 4,
            },
            4,
        ));
    } else {
        panic!("expected browse");
    }
    viewer.last_click = Some((target.pane_id, position, Instant::now(), 2));
    // Replace the same normal buffer with new opaque row keys, as after trimming
    // or rewriting. A numeric row zero still exists but must not become anchor.
    viewer.panes.get_mut(&target.pane_id).unwrap().projection =
        Projection::with_graphics(target, terminal.graphics_budget());
    let mut changed = packets(target, b"new rows");
    for buffer in ["normal", "alternate"] {
        for value in changed[0][buffer]["lines"].as_array_mut().unwrap() {
            *value = Value::String(format!("new-{}", value.as_str().unwrap()));
        }
    }
    for row in changed[1]["rows"].as_array_mut().unwrap() {
        row["key"] = Value::String(format!("new-{}", row["key"].as_str().unwrap()));
    }
    for packet in changed {
        peer.send(Message::Text(packet.to_string().into()))
            .await
            .unwrap();
        let TabEvent::Frame(owner, kind, text) = viewer.connection.receive().await.unwrap() else {
            panic!("expected frame")
        };
        viewer
            .panes
            .get_mut(&owner.pane_id)
            .unwrap()
            .projection
            .receive_kind(kind, text.as_bytes())
            .unwrap();
    }
    viewer.reconcile_browse();
    assert!(
        matches!(&viewer.browse, BrowsePhase::Open(session) if session.anchor.is_none() && session.select_unit == crate::scrollback::SelectUnit::Character && session.rail_grab.is_none())
            && viewer.last_click.is_none()
    );
    viewer.redraw().await.unwrap();
    let epoch = viewer.witness.as_ref().unwrap().epoch;
    viewer
        .handle_mouse(crate::input::scrollback::OuterMouse {
            epoch,
            x: 0,
            y: 2,
            kind: crate::input::scrollback::MouseKind::Move,
            button: 0,
            modifiers: crate::input::scrollback::Modifiers::default(),
        })
        .await
        .unwrap();
    let snapshot = viewer
        .panes
        .get(&target.pane_id)
        .unwrap()
        .projection
        .current()
        .unwrap();
    assert!(matches!(&viewer.browse, BrowsePhase::Open(session)
        if matches!(session.browse.copy_text(snapshot), Err(crate::scrollback::CopyError::Empty))));
    let pane = viewer.panes.get_mut(&target.pane_id).unwrap();
    pane.projection = Projection::with_graphics(target, terminal.graphics_budget());
    pane.painted = false;
    pane.acknowledged = None;
    project(&mut viewer, &mut peer, target, b"\x1b[?1049halternate").await;
    assert_eq!(viewer.owner().unwrap().target, previous.target);
    assert_ne!(viewer.owner().unwrap().buffer, previous.buffer);
    viewer.reconcile_browse();
    assert!(matches!(viewer.browse, BrowsePhase::Returning { .. }));
    assert!(!viewer.signals.input.as_ref().unwrap().is_ready());
}

#[tokio::test]
async fn real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures() {
    use crate::input::scrollback::{Modifiers, MouseKind, OuterMouse};
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 12,
            ws_col: 40,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::from_u128(91),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let connection = connection::tab::test_connection(socket, &document, target);
    let endpoint = Endpoint::parse("http://127.0.0.1:1").unwrap();
    let mut source = crate::file_source::FileSourceHost::default();
    let mut viewer = new_viewer(
        &terminal,
        connection,
        signals(),
        endpoint,
        "",
        CursorMode::Terminal,
        "A".into(),
        &mut source,
    );
    project(
        &mut viewer,
        &mut peer,
        target,
        b"0\r\n1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n9\r\na\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh",
    )
    .await;
    viewer
        .present(Stamp {
            target,
            sequence: 1,
        })
        .await
        .unwrap();
    peer.next().await.unwrap().unwrap();
    // A rail hit remains a local boundary even if alternate scrolling is
    // enabled; only body hits can be forwarded to an application.
    let saved = viewer.witness.clone().unwrap();
    let mut alternate = saved.clone();
    alternate.owner.buffer = crate::scrollback::BufferKind::Alternate;
    alternate.modes.alternate_scroll = true;
    alternate.modes.mouse_click = false;
    alternate.modes.mouse_drag = false;
    alternate.modes.mouse_motion = false;
    let rail = alternate.geometry.rail.unwrap();
    let event = |x, y| {
        crate::input::Action::Mouse(OuterMouse {
            epoch: alternate.epoch,
            x,
            y,
            kind: MouseKind::Wheel,
            button: 64,
            modifiers: Modifiers::default(),
        })
    };
    viewer.witness = Some(alternate.clone());
    assert!(viewer.is_boundary(&event(rail.column, rail.row)));
    assert!(!viewer.is_boundary(&event(
        alternate.geometry.body.column,
        alternate.geometry.body.row
    )));
    viewer.witness = Some(saved);
    assert!(viewer.open_browse().unwrap());
    viewer.redraw().await.unwrap();
    let mouse = |epoch, x, y, kind| OuterMouse {
        epoch,
        x,
        y,
        kind,
        button: 0,
        modifiers: Modifiers::default(),
    };
    let w = viewer.witness.clone().unwrap();
    let rail = w.geometry.rail.unwrap();
    viewer
        .handle_mouse(mouse(
            w.epoch,
            rail.column,
            rail.row + w.geometry.thumb_top,
            MouseKind::Down,
        ))
        .await
        .unwrap();
    let w = viewer.witness.clone().unwrap();
    viewer
        .handle_mouse(mouse(w.epoch, 0, 0, MouseKind::Move))
        .await
        .unwrap();
    assert_eq!(viewer.witness.as_ref().unwrap().geometry.first_row, 0);
    let w = viewer.witness.clone().unwrap();
    viewer
        .handle_mouse(mouse(
            w.epoch,
            rail.column + 10,
            rail.row + rail.height + 10,
            MouseKind::Move,
        ))
        .await
        .unwrap();
    let w = viewer.witness.clone().unwrap();
    let total = viewer
        .panes
        .get(&target.pane_id)
        .unwrap()
        .projection
        .current()
        .unwrap()
        .buffer()
        .lines
        .len();
    assert_eq!(
        w.geometry.first_row,
        total.saturating_sub(w.geometry.body.height)
    );
    viewer
        .handle_mouse(mouse(w.epoch, 0, 0, MouseKind::Up))
        .await
        .unwrap();
    assert!(matches!(&viewer.browse, BrowsePhase::Open(session) if session.rail_grab.is_none()));
    let before = viewer.witness.as_ref().unwrap().geometry.first_row;
    let w = viewer.witness.clone().unwrap();
    viewer
        .handle_mouse(mouse(w.epoch, rail.column, rail.row, MouseKind::Move))
        .await
        .unwrap();
    assert_eq!(viewer.witness.as_ref().unwrap().geometry.first_row, before);
    let w = viewer.witness.clone().unwrap();
    viewer
        .handle_mouse(mouse(
            w.epoch,
            w.geometry.body.column,
            w.geometry.body.row,
            MouseKind::Down,
        ))
        .await
        .unwrap();
    let w = viewer.witness.clone().unwrap();
    viewer
        .handle_mouse(mouse(w.epoch, rail.column, rail.row, MouseKind::Move))
        .await
        .unwrap();
    assert!(
        matches!(&viewer.browse, BrowsePhase::Open(session) if session.anchor.is_some() && session.rail_grab.is_none())
    );
    assert_eq!(viewer.witness.as_ref().unwrap().geometry.first_row, before);
}

#[tokio::test]
async fn real_viewer_cursor_respects_the_shared_body_and_rail() {
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    for (column, visible) in [(7, false), (6, true)] {
        let pair = rustix_openpty::openpty(None, None).unwrap();
        let mut raw = tcgetattr(&pair.user).unwrap();
        raw.make_raw();
        tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
        tcsetwinsize(
            &pair.user,
            Winsize {
                ws_row: 12,
                ws_col: 8,
                ws_xpixel: 0,
                ws_ypixel: 0,
            },
        )
        .unwrap();
        let terminal = Terminal::test_terminal(pair.user).unwrap();
        let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let target = Target {
            pane_id: workspace.tabs[0].panes[0].id,
            run_id: Uuid::from_u128(92),
        };
        let document = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            focus: None,
            groups: vec![],
        })
        .unwrap();
        let (socket, mut peer) = socket_pair().await;
        let connection = connection::tab::test_connection(socket, &document, target);
        let endpoint = Endpoint::parse("http://127.0.0.1:1").unwrap();
        let mut source = crate::file_source::FileSourceHost::default();
        let mut viewer = new_viewer(
            &terminal,
            connection,
            signals(),
            endpoint,
            "",
            CursorMode::Terminal,
            "A".into(),
            &mut source,
        );
        let bytes = format!("0\r\n1\r\n2\r\n3\r\nlast\x1b[{}G", column + 1);
        project(&mut viewer, &mut peer, target, bytes.as_bytes()).await;
        viewer
            .present(Stamp {
                target,
                sequence: 1,
            })
            .await
            .unwrap();
        peer.next().await.unwrap().unwrap();
        let geometry = viewer.witness.as_ref().unwrap().geometry;
        assert!(geometry.rail.is_some());
        assert_eq!(geometry.body.width, 7);
        let entry = viewer
            .boxes
            .iter()
            .find(|entry| entry.pane == target.pane_id)
            .unwrap();
        let snapshot = viewer
            .panes
            .get(&target.pane_id)
            .unwrap()
            .projection
            .current()
            .unwrap();
        let mut pending = String::new();
        viewer.place_cursor_for(&mut pending, target.pane_id, snapshot, entry.area);
        let mut painted = String::new();
        viewer.place_painted_cursor(&mut painted);
        assert_eq!(pending, painted);
        assert_eq!(!painted.is_empty(), visible);
        if visible {
            let expected_column = geometry.body.column + column + 1;
            assert!(painted.contains(&format!(";{expected_column}H\x1b[?25h")));
        }
    }
}

#[tokio::test]
async fn remote_git_capability_gates_open_before_input_is_suspended() {
    let mut signals = signals();
    signals.remote = true;
    signals.git_supported = false;
    let input = signals.input.as_mut().unwrap();
    input.enable_workspace_tabs();
    input.ready(&crate::input::test_modes(false, false, false), 0);
    assert!(
        signals
            .handle_action(Some(LocalAction::Git(vec![GitKey::Open])), false)
            .is_none()
    );
    assert!(signals.input.as_ref().unwrap().is_ready());
    assert!(signals.git_keys.is_empty());
    assert_eq!(
        signals.input.as_ref().unwrap().priority_notice(),
        Some("Git unavailable on this machine")
    );
    signals.git_supported = true;
    assert!(
        signals
            .handle_action(Some(LocalAction::Git(vec![GitKey::Open])), false)
            .is_none()
    );
    assert!(!signals.input.as_ref().unwrap().is_ready());
    assert_eq!(signals.git_keys, vec![GitKey::Open]);
    signals.git_keys.clear();
    assert!(
        signals
            .handle_action(
                Some(LocalAction::Git(vec![
                    GitKey::Key(b"h".to_vec()),
                    GitKey::Cancel
                ])),
                false
            )
            .is_none()
    );
    assert_eq!(
        signals.git_keys,
        vec![GitKey::Key(b"h".to_vec()), GitKey::Cancel]
    );
    signals.workspace_key = None;
    assert!(
        signals
            .handle_action(Some(LocalAction::Workspace(WorkspaceKey::Open)), false)
            .is_none()
    );
    assert!(signals.workspace_key.is_none());
}

#[tokio::test]
async fn inspection_remote_rejection_keeps_the_live_run_ready() {
    let mut signals = signals();
    signals.remote = true;
    signals.input.as_mut().unwrap().enable_workspace_tabs();
    signals
        .input
        .as_mut()
        .unwrap()
        .ready(&crate::input::test_modes(false, false, false), 0);
    assert!(
        signals
            .handle_action(
                Some(LocalAction::LocalInspection(vec![LocalWorkspaceKey::Open])),
                false
            )
            .is_none()
    );
    assert!(signals.local_inspection_keys.is_empty());
    assert!(signals.input.as_ref().unwrap().is_ready());
    assert_eq!(
        signals.input.as_ref().unwrap().priority_notice(),
        Some("Project references unavailable on remote machine")
    );
    signals.remote = false;
    assert!(
        signals
            .handle_action(
                Some(LocalAction::LocalInspection(vec![LocalWorkspaceKey::Open])),
                false
            )
            .is_none()
    );
    assert_eq!(signals.local_inspection_keys, [LocalWorkspaceKey::Open]);
    assert!(!signals.input.as_ref().unwrap().is_ready());
}

#[tokio::test]
async fn remote_local_work_and_graph_set_priority_notice_and_preserve_local_open() {
    let mut signals = signals();
    signals.remote = true;
    signals.input.as_mut().unwrap().enable_workspace_tabs();
    signals
        .input
        .as_mut()
        .unwrap()
        .ready(&crate::input::test_modes(false, false, false), 0);
    assert!(
        signals
            .handle_action(
                Some(LocalAction::LocalWork(vec![LocalWorkspaceKey::Open])),
                false
            )
            .is_none()
    );
    assert!(signals.local_work_keys.is_empty());
    assert!(signals.input.as_ref().unwrap().is_ready());
    assert_eq!(
        signals.input.as_ref().unwrap().priority_notice(),
        Some("Work binding unavailable on remote machine")
    );
    assert!(
        signals
            .handle_action(Some(LocalAction::Graph(vec![GraphKey::Open])), false)
            .is_none()
    );
    assert!(signals.graph_keys.is_empty());
    assert!(signals.input.as_ref().unwrap().is_ready());
    assert_eq!(
        signals.input.as_ref().unwrap().priority_notice(),
        Some("Graph unavailable on remote machine")
    );

    signals.remote = false;
    signals.input.as_mut().unwrap().set_priority_notice(None);
    assert!(
        signals
            .handle_action(
                Some(LocalAction::LocalWork(vec![LocalWorkspaceKey::Open])),
                false
            )
            .is_none()
    );
    assert_eq!(signals.local_work_keys, [LocalWorkspaceKey::Open]);
    assert!(!signals.input.as_ref().unwrap().is_ready());
    assert_eq!(signals.input.as_ref().unwrap().priority_notice(), None);

    signals
        .input
        .as_mut()
        .unwrap()
        .ready(&crate::input::test_modes(false, false, false), 0);
    assert!(
        signals
            .handle_action(Some(LocalAction::Graph(vec![GraphKey::Open])), false)
            .is_none()
    );
    assert_eq!(signals.graph_keys, [GraphKey::Open]);
    assert!(!signals.input.as_ref().unwrap().is_ready());
    assert_eq!(signals.input.as_ref().unwrap().priority_notice(), None);
}

#[tokio::test]
async fn remote_unsupported_git_keeps_same_read_keys_for_the_current_pane() {
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 12,
            ws_col: 40,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::from_u128(93),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let connection = connection::tab::test_connection(socket, &document, target);
    let endpoint = Endpoint::parse("http://127.0.0.1:1").unwrap();
    let mut state = signals();
    state.remote = true;
    state.git_supported = false;
    state.input.as_mut().unwrap().enable_workspace_tabs();
    let mut source = crate::file_source::FileSourceHost::default();
    let mut viewer = new_viewer(
        &terminal,
        connection,
        state,
        endpoint,
        "",
        CursorMode::Terminal,
        "SSH-B".into(),
        &mut source,
    );
    project(&mut viewer, &mut peer, target, b"prompt").await;
    viewer
        .present(Stamp {
            target,
            sequence: 1,
        })
        .await
        .unwrap();
    peer.next().await.unwrap().unwrap();
    viewer
        .handle_normal_outer(Outer::Bytes(b"a\x02Gb".to_vec()))
        .await
        .unwrap();
    assert!(viewer.signals.input.as_ref().unwrap().is_ready());
    assert!(viewer.signals.git_keys.is_empty());
    assert!(
        matches!(viewer.signals.input.as_mut().unwrap().take(), Some(Job::Keys(bytes)) if bytes == b"ab")
    );
}

#[tokio::test]
async fn tab_label_state_change_emits_display_metadata_without_changing_runs() {
    let mut workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::from_u128(2),
    };
    let snapshot = |workspace| {
        SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            focus: None,
            groups: vec![],
        })
        .unwrap()
    };
    let before = snapshot(workspace.clone());
    let (socket, mut peer) = socket_pair().await;
    let mut connection = connection::tab::test_connection(socket, &before, target);
    let proof = connection.restore_proof(Some(target));
    workspace.tabs[0].label = "操舵室のタブ".into();
    let after = snapshot(workspace);
    let state: serde_json::Value = serde_json::from_slice(&after.to_json().unwrap()).unwrap();
    peer.send(Message::Text(
        json!({"event":"state_changed","state":state})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let event = tokio::time::timeout(Duration::from_secs(2), connection.receive())
        .await
        .expect("label-only state change must produce an event for repaint")
        .unwrap();
    assert!(matches!(event, TabEvent::MetadataChanged));
    assert_eq!(connection.label, "操舵室のタブ");
    connection.verify_restore(&proof).unwrap();
}

#[tokio::test]
async fn workspace_label_state_change_emits_display_metadata_without_changing_runs() {
    let mut workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::from_u128(2),
    };
    let snapshot = |workspace| {
        SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            focus: None,
            groups: vec![],
        })
        .unwrap()
    };
    let before = snapshot(workspace.clone());
    let (socket, mut peer) = socket_pair().await;
    let mut connection = connection::tab::test_connection(socket, &before, target);
    let proof = connection.restore_proof(Some(target));
    workspace.label = "操舵室".into();
    let after = snapshot(workspace);
    let state: serde_json::Value = serde_json::from_slice(&after.to_json().unwrap()).unwrap();
    peer.send(Message::Text(
        json!({"event":"state_changed","state":state})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let event = tokio::time::timeout(Duration::from_secs(2), connection.receive())
        .await
        .expect("label-only state change must produce an event for repaint")
        .unwrap();
    assert!(matches!(event, TabEvent::MetadataChanged));
    assert_eq!(connection.workspace_label, "操舵室");
    connection.verify_restore(&proof).unwrap();
}

#[tokio::test]
async fn managed_child_requires_exact_new_run_and_layout_before_display() {
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let tab = &workspace.tabs[0];
    let pane = tab.panes[0].id;
    let digest =
        sodashitsu_domain::terminal_layout_digest(&tab.layout, tab.zoomed_pane_id, [pane]).unwrap();
    let workspace_id = workspace.id;
    let tab_id = tab.id;
    let target = Target {
        pane_id: pane,
        run_id: Uuid::from_u128(2),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: Some(sodashitsu_domain::Focus {
            workspace_id,
            tab_id,
            pane_id: pane,
        }),
        groups: vec![],
    })
    .unwrap();
    let (socket, _peer) = socket_pair().await;
    let connection = connection::tab::test_connection(socket, &document, target);
    let added = |run_id, layout_digest| sodashitsu_protocol::local_tui::TabSplit {
        layout_digest,
        selected: sodashitsu_protocol::local_tui::DisplayedRun {
            pane_id: pane,
            run_id,
        },
    };
    connection
        .verify_managed_child(workspace_id, tab_id, added(target.run_id, digest))
        .unwrap();
    assert!(
        connection
            .verify_management_focus(Some((workspace_id, Uuid::from_u128(99), pane)))
            .is_err(),
        "a later connection snapshot must retain the expected focus"
    );

    assert!(
        connection
            .verify_managed_child(workspace_id, tab_id, added(Uuid::from_u128(3), digest))
            .is_err(),
        "same pane UUID is not proof of the expected run"
    );
    assert!(
        connection
            .verify_managed_child(workspace_id, tab_id, added(target.run_id, [0; 32]))
            .is_err()
    );
    assert!(
        connection
            .verify_managed_child(Uuid::from_u128(4), tab_id, added(target.run_id, digest))
            .is_err()
    );
    let mut changed = document.snapshot().clone();
    changed.focus = None;
    let changed = SessionDocument::new(changed).unwrap();
    let (socket, _changed_peer) = socket_pair().await;
    let connection = connection::tab::test_connection(socket, &changed, target);
    assert!(
        connection
            .verify_managed_child(workspace_id, tab_id, added(target.run_id, digest))
            .is_err(),
        "selection changed between response and connection snapshot"
    );
}

#[tokio::test]
async fn unsupported_tab_navigation_keeps_same_read_keys() {
    for remote in [false, true] {
        use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
        let pair = rustix_openpty::openpty(None, None).unwrap();
        let mut raw = tcgetattr(&pair.user).unwrap();
        raw.make_raw();
        tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
        tcsetwinsize(
            &pair.user,
            Winsize {
                ws_row: 12,
                ws_col: 40,
                ws_xpixel: 0,
                ws_ypixel: 0,
            },
        )
        .unwrap();
        let terminal = Terminal::test_terminal(pair.user).unwrap();
        let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let target = Target {
            pane_id: workspace.tabs[0].panes[0].id,
            run_id: Uuid::from_u128(93),
        };
        let document = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            focus: None,
            groups: vec![],
        })
        .unwrap();
        let (socket, mut peer) = socket_pair().await;
        let connection = connection::tab::test_connection(socket, &document, target);
        let endpoint = Endpoint::parse("http://127.0.0.1:1").unwrap();
        let mut state = signals();
        state.remote = remote;
        state.git_supported = true;
        if remote {
            state.input.as_mut().unwrap().enable_workspace_tabs();
        }
        let mut source = crate::file_source::FileSourceHost::default();
        let mut viewer = new_viewer(
            &terminal,
            connection,
            state,
            endpoint,
            "",
            CursorMode::Terminal,
            "SSH-B".into(),
            &mut source,
        );
        project(&mut viewer, &mut peer, target, b"prompt").await;
        viewer
            .present(Stamp {
                target,
                sequence: 1,
            })
            .await
            .unwrap();
        peer.next().await.unwrap().unwrap();
        viewer
            .handle_normal_outer(Outer::Bytes(b"a\x02nb".to_vec()))
            .await
            .unwrap();
        assert!(viewer.signals.input.as_ref().unwrap().is_ready());
        assert!(viewer.signals.tab_move.is_none());
        assert!(
            matches!(viewer.signals.input.as_mut().unwrap().take(), Some(Job::Keys(bytes)) if bytes == b"ab")
        );
    }
}

#[tokio::test]
async fn workspace_management_start_quarantines_same_read() {
    for remote in [false] {
        use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
        let pair = rustix_openpty::openpty(None, None).unwrap();
        let mut raw = tcgetattr(&pair.user).unwrap();
        raw.make_raw();
        tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
        tcsetwinsize(
            &pair.user,
            Winsize {
                ws_row: 12,
                ws_col: 40,
                ws_xpixel: 0,
                ws_ypixel: 0,
            },
        )
        .unwrap();
        let terminal = Terminal::test_terminal(pair.user).unwrap();
        let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let target = Target {
            pane_id: workspace.tabs[0].panes[0].id,
            run_id: Uuid::from_u128(93),
        };
        let document = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            focus: None,
            groups: vec![],
        })
        .unwrap();
        let (socket, mut peer) = socket_pair().await;
        let connection = connection::tab::test_connection(socket, &document, target);
        let endpoint = Endpoint::parse("http://127.0.0.1:1").unwrap();
        let mut state = signals();
        state.remote = remote;
        state.git_supported = true;
        state.input.as_mut().unwrap().enable_workspace_tabs();
        let mut source = crate::file_source::FileSourceHost::default();
        let mut viewer = new_viewer(
            &terminal,
            connection,
            state,
            endpoint,
            "",
            CursorMode::Terminal,
            "SSH-B".into(),
            &mut source,
        );
        project(&mut viewer, &mut peer, target, b"prompt").await;
        viewer
            .present(Stamp {
                target,
                sequence: 1,
            })
            .await
            .unwrap();
        peer.next().await.unwrap().unwrap();
        viewer
            .handle_normal_outer(Outer::Bytes(b"a\x02Nafter".to_vec()))
            .await
            .unwrap();
        assert!(!viewer.signals.input.as_ref().unwrap().is_ready());
        assert!(matches!(
            &viewer.signals.tab_management_keys[..],
            [TabManagementKey::WorkspaceAdd]
        ));
        assert!(viewer.signals.input.as_mut().unwrap().take().is_none());
    }
}

#[tokio::test]
async fn unsupported_workspace_management_keeps_same_read_keys() {
    for remote in [false, true] {
        use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
        let pair = rustix_openpty::openpty(None, None).unwrap();
        let mut raw = tcgetattr(&pair.user).unwrap();
        raw.make_raw();
        tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
        tcsetwinsize(
            &pair.user,
            Winsize {
                ws_row: 12,
                ws_col: 40,
                ws_xpixel: 0,
                ws_ypixel: 0,
            },
        )
        .unwrap();
        let terminal = Terminal::test_terminal(pair.user).unwrap();
        let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let target = Target {
            pane_id: workspace.tabs[0].panes[0].id,
            run_id: Uuid::from_u128(93),
        };
        let document = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            focus: None,
            groups: vec![],
        })
        .unwrap();
        let (socket, mut peer) = socket_pair().await;
        let connection = connection::tab::test_connection(socket, &document, target);
        let endpoint = Endpoint::parse("http://127.0.0.1:1").unwrap();
        let mut state = signals();
        state.remote = remote;
        state.git_supported = true;
        if remote {
            state.input.as_mut().unwrap().enable_workspace_tabs();
        }
        let mut source = crate::file_source::FileSourceHost::default();
        let mut viewer = new_viewer(
            &terminal,
            connection,
            state,
            endpoint,
            "",
            CursorMode::Terminal,
            "SSH-B".into(),
            &mut source,
        );
        project(&mut viewer, &mut peer, target, b"prompt").await;
        viewer
            .present(Stamp {
                target,
                sequence: 1,
            })
            .await
            .unwrap();
        peer.next().await.unwrap().unwrap();
        viewer
            .handle_normal_outer(Outer::Bytes(b"a\x02N\x02W\x02Db".to_vec()))
            .await
            .unwrap();
        assert!(viewer.signals.input.as_ref().unwrap().is_ready());
        assert!(viewer.signals.tab_management_keys.is_empty());
        assert!(
            matches!(viewer.signals.input.as_mut().unwrap().take(), Some(Job::Keys(bytes)) if bytes == b"ab")
        );
    }
}

#[tokio::test]
async fn redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it() {
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 30,
            ws_col: 100,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::from_u128(77),
    };
    let child = workspace.tabs[0].id;
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, _peer) = socket_pair().await;
    let (same_socket, _same_peer) = socket_pair().await;
    let connection = connection::tab::test_connection(socket, &document, target);
    let replacement = connection::tab::test_connection(same_socket, &document, target);
    let proof = connection.restore_proof(Some(target));
    let endpoint = Endpoint::parse("http://127.0.0.1:1").unwrap();
    let mut source = crate::file_source::FileSourceHost::default();
    let mut viewer = new_viewer(
        &terminal,
        connection,
        signals(),
        endpoint,
        "",
        CursorMode::Terminal,
        "Local".into(),
        &mut source,
    );
    viewer.tab_return = Some(tab_management::Return::new(child, proof));
    viewer.display_tab(replacement, false, false).await.unwrap();
    assert!(
        viewer.tab_return.is_some(),
        "redisplaying the same tab must preserve its return proof"
    );

    let other = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let other_target = Target {
        pane_id: other.tabs[0].panes[0].id,
        run_id: Uuid::from_u128(78),
    };
    let other_document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![other],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (other_socket, _other_peer) = socket_pair().await;
    let other_connection =
        connection::tab::test_connection(other_socket, &other_document, other_target);
    viewer
        .display_tab(other_connection, false, false)
        .await
        .unwrap();
    assert!(
        viewer.tab_return.is_none(),
        "a different displayed scope must discard the return proof"
    );
}

#[tokio::test]
async fn failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable() {
    use crate::connection::dropped_file::FileKind;
    use crate::scrollback::BufferKind;
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 30,
            ws_col: 100,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::new_v4(),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let mut connection = connection::tab::test_connection(socket, &document, target);
    connection::tab::test_set_remote(&mut connection);
    let scope = connection.selection.scope;
    let mut test_signals = signals();
    test_signals.remote = true;
    let mut source = crate::file_source::FileSourceHost::default();
    let mut viewer = new_viewer(
        &terminal,
        connection,
        test_signals,
        Endpoint::parse("http://127.0.0.1:1").unwrap(),
        "",
        CursorMode::Terminal,
        "Remote".into(),
        &mut source,
    );
    project(&mut viewer, &mut peer, target, b"ready").await;
    viewer
        .present(Stamp {
            target,
            sequence: 1,
        })
        .await
        .unwrap();
    let _ack = peer.next().await.unwrap().unwrap();
    let owner = Owner {
        realm: None,
        connection_epoch: viewer.connection_epoch,
        scope,
        target,
        buffer: BufferKind::Normal,
    };
    let bundle = Uuid::new_v4();
    let transfer = Uuid::new_v4();
    let begin = json!({"transfer_id": transfer, "workspace_id": scope.workspace, "pane_id": target.pane_id, "run_id": target.run_id, "name_base64": "ZmlsZQ", "size": 1, "hold_ms": 10000});
    viewer
        .connection
        .file_send(bundle, transfer, FileKind::Begin, begin)
        .await
        .unwrap();
    let begin_wire: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(begin_wire["method"], "dropped_file_begin");
    viewer.file = Some(file_transfer::test_remote_transfer(owner, bundle, transfer));
    viewer
        .file_event(file_transfer::FileEvent::Source(Err(
            std::io::Error::other("fixture"),
        )))
        .await
        .unwrap();
    let cancel: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(cancel["method"], "dropped_file_cancel");
    assert_eq!(cancel["params"]["transfer_id"], transfer.to_string());
    assert!(!viewer.connection.file_available());
    let (allowed, message) =
        file_transfer::test_confirm_gate(true, viewer.connection.file_available());
    assert!(!allowed);
    assert!(message.unwrap().contains("settling"));
    let _pending = viewer.connection.input(target, b"x").await.unwrap();
    let normal: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(normal["method"], "pane_input");
    peer.send(Message::Text(
        json!({"id":begin_wire["id"],"result":{"transfer_id":transfer}})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    peer.send(Message::Text(
        json!({"id":cancel["id"],"result":{}}).to_string().into(),
    ))
    .await
    .unwrap();
    peer.send(Message::Text(
        json!({"id":normal["id"],"result":{"accepted_bytes":1}})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    assert!(matches!(
        viewer.connection.receive().await.unwrap(),
        TabEvent::InputReply(_)
    ));
    assert!(viewer.connection.file_available());
    let second_bundle = Uuid::new_v4();
    let second = Uuid::new_v4();
    let begin = json!({"transfer_id": second, "workspace_id": scope.workspace, "pane_id": target.pane_id, "run_id": target.run_id, "name_base64": "ZmlsZQ", "size": 1, "hold_ms": 10000});
    viewer
        .connection
        .file_send(second_bundle, second, FileKind::Begin, begin)
        .await
        .unwrap();
    let _begin = peer.next().await.unwrap().unwrap();
    viewer.file = Some(file_transfer::test_remote_transfer(
        owner,
        second_bundle,
        second,
    ));
    viewer.suspend_for_switch().await.unwrap();
    let cancel: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(cancel["method"], "dropped_file_cancel");
    assert_eq!(cancel["params"]["transfer_id"], second.to_string());
}

#[tokio::test]
async fn file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck() {
    use crate::scrollback::BufferKind;
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 30,
            ws_col: 100,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::new_v4(),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let connection = connection::tab::test_connection(socket, &document, target);
    let scope = connection.selection.scope;
    let bundle = Uuid::new_v4();
    let mut source = crate::file_source::FileSourceHost::test_inspected(bundle);
    let mut viewer = new_viewer(
        &terminal,
        connection,
        signals(),
        Endpoint::parse("http://127.0.0.1:1").unwrap(),
        "",
        CursorMode::Terminal,
        "Local".into(),
        &mut source,
    );
    let owner = Owner {
        realm: None,
        connection_epoch: viewer.connection_epoch,
        scope,
        target,
        buffer: BufferKind::Normal,
    };
    viewer.file = Some(file_transfer::test_returning_transfer(owner, bundle));
    viewer.signals.restore_by = Some(Instant::now() + Duration::from_secs(20));
    viewer.resume_input().unwrap();
    assert!(viewer.file_phase_returning());
    assert!(viewer.signals.input.as_mut().unwrap().take().is_none());
    project(&mut viewer, &mut peer, target, b"ready").await;
    viewer
        .present(Stamp {
            target,
            sequence: 1,
        })
        .await
        .unwrap();
    let ack = peer.next().await.unwrap().unwrap().into_text().unwrap();
    assert!(ack.contains("pane_ack"));
    assert!(viewer.witness.is_some());
    assert!(file_transfer::test_reserved(viewer.file.as_ref().unwrap()));
    viewer
        .signals
        .input
        .as_mut()
        .unwrap()
        .cancel_file_reservation();
    let mut stale = owner;
    stale.target.run_id = Uuid::new_v4();
    viewer.file = Some(file_transfer::test_returning_transfer(stale, bundle));
    viewer.resume_input().unwrap();
    assert!(viewer.file_phase_returning());
    assert!(viewer.signals.input.as_mut().unwrap().take().is_none());
    viewer.file = Some(file_transfer::test_returning_transfer(owner, bundle));
    viewer.resume_input().unwrap();
    assert!(file_transfer::test_reserved(viewer.file.as_ref().unwrap()));
    viewer.send_input().await.unwrap();
    assert!(file_transfer::test_rechecking(
        viewer.file.as_ref().unwrap()
    ));

    // A queued socket event blocks publication; once processed, the current
    // painted and acknowledged frame can be published and reserved again.
    viewer.signals.input.as_mut().unwrap().begin_switch();
    viewer.invalidate_frame();
    viewer.file = Some(file_transfer::test_returning_transfer(owner, bundle));
    viewer.signals.restore_by = Some(Instant::now() + Duration::from_secs(20));
    viewer.queued.push_back(TabEvent::WaitingChanged);
    viewer.finish_switch().await.unwrap();
    assert!(viewer.witness.is_none());
    assert!(viewer.file_phase_returning());
    assert!(viewer.signals.input.as_mut().unwrap().take().is_none());
    assert!(matches!(
        viewer.queued.pop_front(),
        Some(TabEvent::WaitingChanged)
    ));
    viewer.redraw().await.unwrap();
    assert!(viewer.witness.is_some());
    assert!(file_transfer::test_reserved(viewer.file.as_ref().unwrap()));
}

#[tokio::test]
async fn file_input_reply_redraws_result_without_more_terminal_output() {
    use crate::scrollback::BufferKind;
    use rustix::fs::{OFlags, fcntl_setfl};
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    for accepted in [Some(true), Some(false), None] {
        let pair = rustix_openpty::openpty(None, None).unwrap();
        let mut raw = tcgetattr(&pair.user).unwrap();
        raw.make_raw();
        tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
        tcsetwinsize(
            &pair.user,
            Winsize {
                ws_row: 30,
                ws_col: 140,
                ws_xpixel: 0,
                ws_ypixel: 0,
            },
        )
        .unwrap();
        fcntl_setfl(&pair.controller, OFlags::NONBLOCK).unwrap();
        let terminal = Terminal::test_terminal(pair.user).unwrap();
        let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let target = Target {
            pane_id: workspace.tabs[0].panes[0].id,
            run_id: Uuid::new_v4(),
        };
        let document = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            focus: None,
            groups: vec![],
        })
        .unwrap();
        let (socket, mut peer) = socket_pair().await;
        let connection = connection::tab::test_connection(socket, &document, target);
        let scope = connection.selection.scope;
        let mut source = crate::file_source::FileSourceHost::default();
        let mut viewer = new_viewer(
            &terminal,
            connection,
            signals(),
            Endpoint::parse("http://127.0.0.1:1").unwrap(),
            "",
            CursorMode::Terminal,
            "Local".into(),
            &mut source,
        );
        project(&mut viewer, &mut peer, target, b"no echo").await;
        viewer
            .present(Stamp {
                target,
                sequence: 1,
            })
            .await
            .unwrap();
        let _ack = peer.next().await.unwrap().unwrap();
        let owner = Owner {
            realm: None,
            connection_epoch: viewer.connection_epoch,
            scope,
            target,
            buffer: BufferKind::Normal,
        };
        viewer.file = Some(if accepted.is_none() {
            file_transfer::test_first_waiting_ack(owner)
        } else {
            file_transfer::test_waiting_ack(owner)
        });
        let input = viewer.signals.input.as_mut().unwrap();
        assert!(input.reserve_file_paste());
        assert!(matches!(input.take(), Some(Job::FilePaste)));
        viewer.send_bytes(target, b"path").await.unwrap();
        let sent: Value =
            serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap())
                .unwrap();
        if accepted.is_none() {
            viewer
                .signals
                .input
                .as_mut()
                .unwrap()
                .window_input(Action::Key(b"old queue".to_vec()));
            assert!(!viewer.signals.input.as_ref().unwrap().input_idle());
            viewer.seal_file_for_disconnect("connection lost");
            assert!(viewer.signals.input.as_ref().unwrap().input_idle());
            assert!(viewer.file.is_none());
            // The same lookup drives both Ctrl+R availability and the results frame.
            let retained = viewer.retained_file_result(owner).unwrap();
            let retained_frame = retained.result_frame(
                crate::screen::Size {
                    columns: 140,
                    rows: 30,
                },
                CursorMode::Terminal,
                0,
                0,
            );
            assert!(retained_frame.contains("/first"));
            let mut other = owner;
            other.buffer = BufferKind::Alternate;
            assert!(viewer.retained_file_result(other).is_some());
            other = owner;
            other.target.pane_id = Uuid::new_v4();
            assert!(viewer.retained_file_result(other).is_none());
            other = owner;
            other.target.run_id = Uuid::new_v4();
            assert!(viewer.retained_file_result(other).is_none());
            other = owner;
            other.scope.tab = Uuid::new_v4();
            assert!(viewer.retained_file_result(other).is_none());
            other = owner;
            other.connection_epoch = Uuid::new_v4();
            assert!(viewer.retained_file_result(other).is_none());
            other = owner;
            other.realm = Some(crate::connection::machine::MachineRealm {
                runtime_id: Uuid::new_v4(),
                machine_id: Uuid::new_v4(),
                profile_generation: Uuid::new_v4(),
                peer_instance_id: Uuid::new_v4(),
                scope_id: Uuid::new_v4(),
            });
            assert!(viewer.retained_file_result(other).is_none());
            let result = viewer.signals.file_result.as_ref().unwrap();
            assert!(result.heading.contains("1 unknown, 1 unpasted"));
            let frame = result.result_frame(
                crate::screen::Size {
                    columns: 140,
                    rows: 30,
                },
                CursorMode::Terminal,
                0,
                0,
            );
            assert!(frame.contains("saved, input unknown"));
            assert!(frame.contains("saved, unpasted"));
            assert!(viewer.file_sealed_socket);
            let outcome = viewer.signals.file_report.lock().unwrap().take();
            let report = finish_file_view(Err(Error::ReconnectTimeout), outcome).unwrap_err();
            assert!(report.to_string().contains("1 unknown, 1 unpasted"));
            assert!(
                matches!(report, Error::FileDisplay { error, .. } if matches!(*error, Error::ReconnectTimeout))
            );
            let Viewer {
                signals, source, ..
            } = viewer;
            let (socket, mut new_peer) = socket_pair().await;
            let connection = connection::tab::test_connection(socket, &document, target);
            let mut next = attach_viewer(
                &terminal,
                connection,
                signals,
                Endpoint::parse("http://127.0.0.1:1").unwrap(),
                "",
                CursorMode::Terminal,
                "New owner".into(),
                source,
            );
            assert!(next.signals.input.as_ref().unwrap().input_idle());
            project(&mut next, &mut new_peer, target, b"new owner").await;
            next.present(Stamp {
                target,
                sequence: 1,
            })
            .await
            .unwrap();
            let _ack = new_peer.next().await.unwrap().unwrap();
            assert!(new_peer.next().now_or_never().is_none());
            next.signals
                .input
                .as_mut()
                .unwrap()
                .window_input(Action::Key(b"fresh".to_vec()));
            next.send_input().await.unwrap();
            let fresh = new_peer.next().await.unwrap().unwrap().into_text().unwrap();
            let fresh: Value = serde_json::from_str(&fresh).unwrap();
            assert_eq!(
                URL_SAFE_NO_PAD
                    .decode(fresh["params"]["data_base64"].as_str().unwrap())
                    .unwrap(),
                b"fresh"
            );
            continue;
        }
        let mut drain = [0u8; 8192];
        loop {
            match rustix::io::read(&pair.controller, &mut drain) {
                Ok(0) | Err(rustix::io::Errno::AGAIN) => break,
                Ok(_) => {}
                Err(error) => panic!("PTY read: {error}"),
            }
        }
        let reply = if accepted == Some(true) {
            json!({"id": sent["id"], "result": {"accepted_bytes": 4}})
        } else {
            json!({"id": sent["id"], "error": {"code": "invalid_request"}})
        };
        peer.send(Message::Text(reply.to_string().into()))
            .await
            .unwrap();
        let TabEvent::InputReply(reply) = viewer.connection.receive().await.unwrap() else {
            panic!("expected input reply")
        };
        viewer.handle_input_reply(reply).await.unwrap();
        if accepted == Some(true) {
            viewer
                .signals
                .input
                .as_mut()
                .unwrap()
                .window_input(Action::Key(b"normal".to_vec()));
            assert!(!viewer.signals.input.as_ref().unwrap().input_idle());
            viewer.seal_file_for_disconnect("connection lost");
            assert!(!viewer.signals.input.as_ref().unwrap().input_idle());
            assert!(!viewer.file_sealed_socket);
        }
        let mut output = Vec::new();
        loop {
            match rustix::io::read(&pair.controller, &mut drain) {
                Ok(0) | Err(rustix::io::Errno::AGAIN) => break,
                Ok(n) => output.extend_from_slice(&drain[..n]),
                Err(error) => panic!("PTY read: {error}"),
            }
        }
        let output = String::from_utf8_lossy(&output);
        assert!(output.contains("Files: 2 saved"), "{output:?}");
        assert!(
            output.contains(if accepted == Some(true) {
                "0 unpasted"
            } else {
                "2 unpasted"
            }),
            "{output:?}"
        );
    }
}

#[tokio::test]
async fn file_open_witness_returns_after_background_pane_last_ack() {
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    use sodashitsu_domain::{Direction, Edit};

    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 30,
            ws_col: 100,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let pane_a = workspace.tabs[0].panes[0].id;
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap()
    .plan(
        Edit::SplitPane {
            pane_id: pane_a,
            direction: Direction::Right,
            ratio: 0.5,
            cwd: "/tmp".into(),
            shell: "/bin/sh".into(),
        },
        1,
    )
    .unwrap()
    .document;
    let pane_b = document.snapshot().workspaces[0].tabs[0]
        .panes
        .iter()
        .find(|pane| pane.id != pane_a)
        .unwrap()
        .id;
    let a = Target {
        pane_id: pane_a,
        run_id: Uuid::new_v4(),
    };
    let b = Target {
        pane_id: pane_b,
        run_id: Uuid::new_v4(),
    };
    let (socket, mut peer) = socket_pair().await;
    let mut connection = connection::tab::test_connection(socket, &document, a);
    connection::tab::test_add_target(&mut connection, b);
    let mut source = crate::file_source::FileSourceHost::default();
    let mut test_signals = signals();
    test_signals.input.as_mut().unwrap().enable_workspace_tabs();
    let mut viewer = new_viewer(
        &terminal,
        connection,
        test_signals,
        Endpoint::parse("http://127.0.0.1:1").unwrap(),
        "",
        CursorMode::Terminal,
        "Local".into(),
        &mut source,
    );
    project(&mut viewer, &mut peer, a, b"A ready").await;
    viewer
        .present(Stamp {
            target: a,
            sequence: 1,
        })
        .await
        .unwrap();
    let ack: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(ack["method"], "pane_ack");
    assert!(viewer.witness.is_some());

    viewer
        .handle_normal_outer(Outer::Bytes(b"R".to_vec()))
        .await
        .unwrap();
    viewer.send_input().await.unwrap();
    let input: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(input["method"], "pane_input");
    assert_eq!(input["params"]["pane_id"], a.pane_id.to_string());
    assert_eq!(
        URL_SAFE_NO_PAD
            .decode(input["params"]["data_base64"].as_str().unwrap())
            .unwrap(),
        b"R"
    );
    peer.send(Message::Text(
        json!({"id": input["id"], "result": {"accepted_bytes": 1}})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let TabEvent::InputReply(reply) = viewer.connection.receive().await.unwrap() else {
        panic!("input reply")
    };
    viewer.handle_input_reply(reply).await.unwrap();

    viewer.invalidate_frame();
    viewer.queued.push_back(TabEvent::WaitingChanged);
    viewer.publish_frame().unwrap();
    assert!(
        viewer.witness.is_none(),
        "queued events must block publication"
    );
    assert!(matches!(
        viewer.queued.pop_front(),
        Some(TabEvent::WaitingChanged)
    ));
    for (index, packet) in packets(b, b"B ready").into_iter().enumerate() {
        peer.send(Message::Text(packet.to_string().into()))
            .await
            .unwrap();
        let TabEvent::Frame(target, kind, text) = viewer.connection.receive().await.unwrap() else {
            panic!("background frame")
        };
        assert_eq!(target, b);
        viewer.invalidate_frame();
        viewer
            .panes
            .get_mut(&b.pane_id)
            .unwrap()
            .projection
            .receive_kind(kind, text.as_bytes())
            .unwrap();
        if index == 0 {
            viewer.publish_frame().unwrap();
            assert!(
                viewer.witness.is_none(),
                "pending projection must block publication"
            );
        }
    }
    // An unrelated notification may already be queued when B's final ACK
    // is painted. It must delay publication and retain a retry for A.
    viewer.queued.push_back(TabEvent::WaitingChanged);
    viewer
        .present(Stamp {
            target: b,
            sequence: 1,
        })
        .await
        .unwrap();
    let ack: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(ack["method"], "pane_ack");
    assert_eq!(ack["params"]["pane_id"], b.pane_id.to_string());
    assert!(viewer.witness.is_none());
    assert_eq!(viewer.restore_witness_pending, viewer.owner());
    assert!(matches!(
        viewer.queued.pop_front(),
        Some(TabEvent::WaitingChanged)
    ));
    viewer.redraw().await.unwrap();
    assert!(viewer.restore_witness_pending.is_none());
    assert_eq!(viewer.witness.as_ref().unwrap().owner.target, a);
    assert!(viewer.connection.is_settled());
    viewer
        .handle_normal_outer(Outer::Bytes(b"\x02f".to_vec()))
        .await
        .unwrap();
    assert_eq!(viewer.signals.file_toggle, viewer.owner());
    assert!(viewer.signals.input.as_ref().unwrap().input_idle());
    assert!(viewer.queued.is_empty());
    assert!(
        viewer
            .witness
            .as_ref()
            .is_some_and(|w| Some(w.owner) == viewer.signals.file_toggle)
    );
}

#[tokio::test]
async fn file_owner_switch_discards_old_queue_and_resumes_new_pane_input() {
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    use sodashitsu_domain::{Direction, Edit};

    for mode in 0..3 {
        let pair = rustix_openpty::openpty(None, None).unwrap();
        let mut raw = tcgetattr(&pair.user).unwrap();
        raw.make_raw();
        tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
        tcsetwinsize(
            &pair.user,
            Winsize {
                ws_row: 30,
                ws_col: 100,
                ws_xpixel: 0,
                ws_ypixel: 0,
            },
        )
        .unwrap();
        let terminal = Terminal::test_terminal(pair.user).unwrap();
        let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let pane_a = workspace.tabs[0].panes[0].id;
        let document = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            focus: None,
            groups: vec![],
        })
        .unwrap()
        .plan(
            Edit::SplitPane {
                pane_id: pane_a,
                direction: Direction::Right,
                ratio: 0.5,
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
            1,
        )
        .unwrap()
        .document;
        let pane_b = document.snapshot().workspaces[0].tabs[0]
            .panes
            .iter()
            .find(|pane| pane.id != pane_a)
            .unwrap()
            .id;
        let a = Target {
            pane_id: pane_a,
            run_id: Uuid::new_v4(),
        };
        let b = Target {
            pane_id: pane_b,
            run_id: Uuid::new_v4(),
        };
        let (socket, mut peer) = socket_pair().await;
        let mut connection = connection::tab::test_connection(socket, &document, a);
        connection::tab::test_add_target(&mut connection, b);
        let mut source = crate::file_source::FileSourceHost::default();
        let mut test_signals = signals();
        test_signals.input.as_mut().unwrap().enable_workspace_tabs();
        let mut viewer = new_viewer(
            &terminal,
            connection,
            test_signals,
            Endpoint::parse("http://127.0.0.1:1").unwrap(),
            "",
            CursorMode::Terminal,
            "Local".into(),
            &mut source,
        );
        for target in [a, b] {
            project(&mut viewer, &mut peer, target, b"ready").await;
            viewer
                .present(Stamp {
                    target,
                    sequence: 1,
                })
                .await
                .unwrap();
            let ack: Value =
                serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap())
                    .unwrap();
            assert_eq!(ack["method"], "pane_ack");
        }
        assert!(viewer.connection.is_settled());
        let owner = viewer.owner().unwrap();
        assert_eq!(owner.target, a);
        viewer.file = Some(if mode == 2 {
            file_transfer::test_first_waiting_ack(owner)
        } else {
            file_transfer::test_local_save_wait(owner)
        });
        let input = viewer.signals.input.as_mut().unwrap();
        assert!(input.reserve_file_paste());
        assert!(matches!(input.take(), Some(Job::FilePaste)));
        if mode == 1 {
            viewer.cancel_file("cancelled").await.unwrap();
        }
        let old_paste = if mode == 2 {
            let bytes = b"'/saved/first' ";
            viewer.send_bytes(a, bytes).await.unwrap();
            let sent: Value =
                serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap())
                    .unwrap();
            assert_eq!(sent["method"], "pane_input");
            assert_eq!(
                URL_SAFE_NO_PAD
                    .decode(sent["params"]["data_base64"].as_str().unwrap())
                    .unwrap(),
                bytes
            );
            Some((sent["id"].clone(), bytes.len()))
        } else {
            None
        };
        viewer
            .signals
            .input
            .as_mut()
            .unwrap()
            .window_input(Action::Key(b"QUEUED".to_vec()));
        assert!(!viewer.signals.input.as_ref().unwrap().input_idle());
        viewer.focus_next(Cycle::Next).await.unwrap();
        assert_eq!(viewer.owner().unwrap().target, b);
        if let Some((id, length)) = old_paste {
            assert!(matches!(
                viewer.reconcile_file_owner().await,
                Err(Error::Connection(connection::Error::Transport))
            ));
            assert!(viewer.file.is_none());
            assert!(viewer.can_reconnect());
            let result = viewer.signals.file_result.as_ref().unwrap();
            assert!(result.heading.contains("1 unknown, 1 unpasted"));
            let frame = result.result_frame(
                crate::screen::Size {
                    columns: 100,
                    rows: 30,
                },
                CursorMode::Terminal,
                0,
                0,
            );
            assert!(frame.contains("saved, input unknown"));
            assert!(frame.contains("saved, unpasted"));
            // A late ACK remains on the old WS, which is dropped after the
            // new connection proves the same tab and runs.
            peer.send(Message::Text(
                json!({"id": id, "result": {"accepted_bytes": length}})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            let (socket, new_peer) = socket_pair().await;
            let mut replacement = connection::tab::test_connection(socket, &document, a);
            connection::tab::test_add_target(&mut replacement, b);
            viewer.connection.verify_reconnected(&replacement).unwrap();
            viewer.connection = replacement;
            peer = new_peer;
            viewer.file_sealed_socket = false;
            viewer.panes = projections(&viewer.connection, &terminal);
            viewer.active = Some(b.pane_id);
            for target in [a, b] {
                project(&mut viewer, &mut peer, target, b"reconnected").await;
                viewer
                    .present(Stamp {
                        target,
                        sequence: 1,
                    })
                    .await
                    .unwrap();
                let ack: Value =
                    serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap())
                        .unwrap();
                assert_eq!(ack["method"], "pane_ack");
            }
            assert!(viewer.signals.input.as_ref().unwrap().input_idle());
            assert_eq!(viewer.witness.as_ref().unwrap().owner.target, b);
            assert!(peer.next().now_or_never().is_none());
            viewer
                .handle_normal_outer(Outer::Bytes(b"R".to_vec()))
                .await
                .unwrap();
            viewer.send_input().await.unwrap();
            let input: Value =
                serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap())
                    .unwrap();
            assert_eq!(input["params"]["pane_id"], b.pane_id.to_string());
            assert_eq!(
                URL_SAFE_NO_PAD
                    .decode(input["params"]["data_base64"].as_str().unwrap())
                    .unwrap(),
                b"R"
            );
            assert!(peer.next().now_or_never().is_none());
            continue;
        }
        viewer.reconcile_file_owner().await.unwrap();
        assert!(viewer.signals.input.as_ref().unwrap().input_idle());
        assert_eq!(viewer.restore_witness_pending, viewer.owner());
        assert!(viewer.witness.is_none());
        assert!(
            peer.next().now_or_never().is_none(),
            "old input or path was sent"
        );
        viewer.redraw().await.unwrap();
        assert!(viewer.restore_witness_pending.is_none());
        assert_eq!(viewer.witness.as_ref().unwrap().owner.target, b);
        assert!(viewer.signals.input.as_ref().unwrap().is_ready());
        viewer
            .handle_normal_outer(Outer::Bytes(b"R".to_vec()))
            .await
            .unwrap();
        viewer.send_input().await.unwrap();
        let input: Value =
            serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap())
                .unwrap();
        assert_eq!(input["method"], "pane_input");
        assert_eq!(input["params"]["pane_id"], b.pane_id.to_string());
        assert_eq!(
            URL_SAFE_NO_PAD
                .decode(input["params"]["data_base64"].as_str().unwrap())
                .unwrap(),
            b"R"
        );
        assert!(peer.next().now_or_never().is_none(), "input was sent twice");
    }
}

#[tokio::test]
async fn overlay_return_republishes_current_owner_and_file_chord_reopens_after_input() {
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 30,
            ws_col: 100,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::new_v4(),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let connection = connection::tab::test_connection(socket, &document, target);
    let mut source = crate::file_source::FileSourceHost::default();
    let mut test_signals = signals();
    test_signals.input.as_mut().unwrap().enable_workspace_tabs();
    let mut viewer = new_viewer(
        &terminal,
        connection,
        test_signals,
        Endpoint::parse("http://127.0.0.1:1").unwrap(),
        "",
        CursorMode::Terminal,
        "Local".into(),
        &mut source,
    );
    // No active file job: this is the state after cancelling or rejecting inspection.
    viewer.signals.restore_by = Some(Instant::now() + Duration::from_secs(20));
    project(&mut viewer, &mut peer, target, b"restored").await;
    viewer
        .present(Stamp {
            target,
            sequence: 1,
        })
        .await
        .unwrap();
    let ack = peer.next().await.unwrap().unwrap().into_text().unwrap();
    assert!(ack.contains("pane_ack"));
    assert_eq!(viewer.signals.file_origin, viewer.owner());
    assert!(viewer.witness.is_some());

    // An earlier socket event must defer both witness and input readiness.
    viewer.signals.input.as_mut().unwrap().begin_switch();
    viewer.signals.file_origin = None;
    viewer.invalidate_frame();
    viewer.signals.restore_by = Some(Instant::now() + Duration::from_secs(20));
    viewer.queued.push_back(TabEvent::WaitingChanged);
    viewer.finish_switch().await.unwrap();
    assert!(viewer.witness.is_none());
    assert!(viewer.signals.file_origin.is_none());
    assert!(!viewer.signals.input.as_ref().unwrap().is_ready());
    assert!(matches!(
        viewer.queued.pop_front(),
        Some(TabEvent::WaitingChanged)
    ));
    viewer.redraw().await.unwrap();
    assert_eq!(viewer.signals.file_origin, viewer.owner());
    assert!(viewer.witness.is_some());

    viewer
        .handle_normal_outer(Outer::Bytes(b"BEFORE".to_vec()))
        .await
        .unwrap();
    viewer.send_input().await.unwrap();
    let sent: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(sent["method"], "pane_input");
    peer.send(Message::Text(
        json!({"id": sent["id"], "result": {"accepted_bytes": 6}})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let TabEvent::InputReply(reply) = viewer.connection.receive().await.unwrap() else {
        panic!("expected input reply")
    };
    viewer.handle_input_reply(reply).await.unwrap();
    viewer
        .handle_normal_outer(Outer::Bytes(b"\x02f".to_vec()))
        .await
        .unwrap();
    assert_eq!(viewer.signals.file_toggle, viewer.owner());
    assert!(viewer.signals.file_toggle.is_some());
    viewer.active = None;
    assert!(!viewer.restoration_target_visible());
    viewer.signals.input = None;
    assert!(!viewer.restoration_target_visible());
}

#[tokio::test]
async fn file_chunk_and_credit_events_only_write_when_heading_changes() {
    use crate::connection::dropped_file::{FailureReason, SaveOutcome};
    use crate::file_source::Reply;
    use crate::scrollback::BufferKind;
    use rustix::fs::{OFlags, fcntl_setfl};
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 32,
            ws_col: 150,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    fcntl_setfl(&pair.controller, OFlags::NONBLOCK).unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::new_v4(),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let connection = connection::tab::test_connection(socket, &document, target);
    let scope = connection.selection.scope;
    let bundle = Uuid::new_v4();
    let mut source = crate::file_source::FileSourceHost::test_inspected(bundle);
    let mut viewer = new_viewer(
        &terminal,
        connection,
        signals(),
        Endpoint::parse("http://127.0.0.1:1").unwrap(),
        "",
        CursorMode::Terminal,
        "Local".into(),
        &mut source,
    );
    project(&mut viewer, &mut peer, target, b"quiet").await;
    viewer
        .present(Stamp {
            target,
            sequence: 1,
        })
        .await
        .unwrap();
    let _ack = peer.next().await.unwrap().unwrap();
    let owner = Owner {
        realm: None,
        connection_epoch: viewer.connection_epoch,
        scope,
        target,
        buffer: BufferKind::Normal,
    };
    viewer.file = Some(file_transfer::test_rechecking_transfer(owner, bundle));
    viewer.redraw().await.unwrap();
    let drain = || {
        let mut output = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            match rustix::io::read(&pair.controller, &mut buf) {
                Ok(0) | Err(rustix::io::Errno::AGAIN) => break,
                Ok(n) => output.extend_from_slice(&buf[..n]),
                Err(error) => panic!("PTY read: {error}"),
            }
        }
        output
    };
    drain();
    viewer
        .handle_file_event(file_transfer::FileEvent::Source(Ok(Reply::Rechecked)))
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&drain()).contains("Sending 1/1"));
    viewer
        .handle_file_event(file_transfer::FileEvent::Source(Ok(Reply::Block {
            row: 0,
            offset: 0,
            bytes: vec![1],
            last: true,
        })))
        .await
        .unwrap();
    for _ in 0..256 {
        viewer
            .handle_file_event(file_transfer::FileEvent::Credit(Some(())))
            .await
            .unwrap();
        viewer
            .handle_file_event(file_transfer::FileEvent::Pace)
            .await
            .unwrap();
    }
    assert!(
        drain().is_empty(),
        "unchanged transfer events wrote to the TTY"
    );
    viewer
        .handle_file_event(file_transfer::FileEvent::Saved(SaveOutcome::Failed(
            FailureReason::Rejected,
        )))
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&drain()).contains("File input pending"));
    viewer
        .handle_file_event(file_transfer::FileEvent::Deadline)
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&drain()).contains("Files:"));
    viewer.suspend_for_switch().await.unwrap();
    assert!(viewer.file.is_none());
    let Viewer {
        signals, source, ..
    } = viewer;
    let (next_socket, _next_peer) = socket_pair().await;
    let next_connection = connection::tab::test_connection(next_socket, &document, target);
    let mut next = attach_viewer(
        &terminal,
        next_connection,
        signals,
        Endpoint::parse("http://127.0.0.1:1").unwrap(),
        "",
        CursorMode::Terminal,
        "Local".into(),
        source,
    );
    assert!(next.file.is_none());
    assert!(next.heading().contains("Files:"));
    next.redraw().await.unwrap();
    assert!(String::from_utf8_lossy(&drain()).contains("Files:"));
}

#[tokio::test]
async fn file_switch_cancel_send_failure_preserves_typed_unknown_result() {
    use crate::connection::dropped_file::FileKind;
    use crate::scrollback::BufferKind;

    let pair = rustix_openpty::openpty(None, None).unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::new_v4(),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let mut connection = connection::tab::test_connection(socket, &document, target);
    connection::tab::test_set_remote(&mut connection);
    let scope = connection.selection.scope;
    let bundle = Uuid::new_v4();
    let transfer = Uuid::new_v4();
    let mut source = crate::file_source::FileSourceHost::test_inspected(bundle);
    let mut test_signals = signals();
    test_signals.remote = true;
    let mut viewer = new_viewer(
        &terminal,
        connection,
        test_signals,
        Endpoint::parse("http://127.0.0.1:1").unwrap(),
        "",
        CursorMode::Terminal,
        "Remote".into(),
        &mut source,
    );
    let owner = Owner {
        realm: None,
        connection_epoch: viewer.connection_epoch,
        scope,
        target,
        buffer: BufferKind::Normal,
    };
    viewer
        .connection
        .file_send(
            bundle,
            transfer,
            FileKind::Begin,
            json!({"transfer_id": transfer, "workspace_id": scope.workspace,
                "pane_id": target.pane_id, "run_id": target.run_id,
                "name_base64": "ZmlsZQ", "size": 0, "hold_ms": 10000}),
        )
        .await
        .unwrap();
    let begin: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    viewer.file = Some(file_transfer::test_empty_transfer(owner, bundle, transfer));
    peer.send(Message::Text(
        json!({"id": begin["id"], "result": {"transfer_id": transfer}})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    assert!(matches!(
        viewer.connection.receive().await.unwrap(),
        TabEvent::FileChanged
    ));
    viewer.file_replies().await.unwrap();
    let commit: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(commit["method"], "dropped_file_commit");

    // Consume the close frame so the client's actual WS writer is closed
    // before the machine switch tries to send its remote cancellation.
    peer.close(None).await.unwrap();
    assert!(matches!(
        viewer.connection.receive().await,
        Err(connection::Error::Transport)
    ));
    let error = viewer.suspend_for_switch().await.unwrap_err();
    assert!(matches!(
        error,
        Error::Connection(connection::Error::Transport)
    ));
    assert!(viewer.file.is_none());
    assert!(viewer.signals.input.as_ref().unwrap().input_idle());
    let outcome = viewer.signals.file_report.lock().unwrap().take();
    let report = finish_file_view(Err(error), outcome).unwrap_err();
    assert!(report.to_string().contains("1 unknown"));
    assert!(matches!(report, Error::FileDisplay { error, .. }
        if matches!(*error, Error::Connection(connection::Error::Transport))));
}

#[tokio::test]
async fn file_reply_wakes_its_own_lane_and_unowned_reply_is_rejected() {
    use crate::connection::dropped_file::FileKind;
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::new_v4(),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let mut connection = connection::tab::test_connection(socket, &document, target);
    connection::tab::test_set_remote(&mut connection);
    let scope = connection.selection.scope;
    let bundle = Uuid::new_v4();
    let transfer = Uuid::new_v4();
    let params = json!({"transfer_id": transfer, "workspace_id": scope.workspace, "pane_id": target.pane_id, "run_id": target.run_id, "name_base64": "ZmlsZQ", "size": 1, "hold_ms": 10000});
    connection
        .file_send(bundle, transfer, FileKind::Begin, params)
        .await
        .unwrap();
    let request: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    peer.send(Message::Text(
        json!({"id":request["id"],"result":{"transfer_id":transfer}})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    assert!(matches!(
        connection.receive().await.unwrap(),
        TabEvent::FileChanged
    ));
    let reply = connection
        .file_reply()
        .expect("file reply retained for the owner");
    assert_eq!(reply.bundle, bundle);
    assert_eq!(reply.transfer, transfer);
    assert!(reply.outcome.is_ok());
    peer.send(Message::Text(
        json!({"id":999999,"result":{}}).to_string().into(),
    ))
    .await
    .unwrap();
    assert!(matches!(
        connection.receive().await,
        Err(connection::Error::Protocol)
    ));
}

#[tokio::test]
async fn remote_file_pipeline_waits_for_all_chunk_acks_before_one_commit() {
    use crate::connection::dropped_file::FileKind;
    use crate::file_source::Reply;
    use crate::scrollback::BufferKind;
    use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut raw = tcgetattr(&pair.user).unwrap();
    raw.make_raw();
    tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
    tcsetwinsize(
        &pair.user,
        Winsize {
            ws_row: 30,
            ws_col: 100,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let terminal = Terminal::test_terminal(pair.user).unwrap();
    let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let target = Target {
        pane_id: workspace.tabs[0].panes[0].id,
        run_id: Uuid::new_v4(),
    };
    let document = SessionDocument::new(Snapshot {
        saved_ms: 0,
        workspaces: vec![workspace],
        focus: None,
        groups: vec![],
    })
    .unwrap();
    let (socket, mut peer) = socket_pair().await;
    let mut connection = connection::tab::test_connection(socket, &document, target);
    connection::tab::test_set_remote(&mut connection);
    let scope = connection.selection.scope;
    let bundle = Uuid::new_v4();
    let transfer = Uuid::new_v4();
    let mut source = crate::file_source::FileSourceHost::test_inspected(bundle);
    let mut test_signals = signals();
    test_signals.remote = true;
    let mut viewer = new_viewer(
        &terminal,
        connection,
        test_signals,
        Endpoint::parse("http://127.0.0.1:1").unwrap(),
        "",
        CursorMode::Terminal,
        "Remote".into(),
        &mut source,
    );
    let owner = Owner {
        realm: None,
        connection_epoch: viewer.connection_epoch,
        scope,
        target,
        buffer: BufferKind::Normal,
    };
    let begin = json!({"transfer_id": transfer, "workspace_id": scope.workspace, "pane_id": target.pane_id, "run_id": target.run_id, "name_base64": "ZmlsZQ", "size": 20, "hold_ms": 10000});
    viewer
        .connection
        .file_send(bundle, transfer, FileKind::Begin, begin)
        .await
        .unwrap();
    let request: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    viewer.file = Some(file_transfer::test_pipeline_transfer(
        owner, bundle, transfer,
    ));
    peer.send(Message::Text(
        json!({"id":request["id"],"result":{"transfer_id":transfer}})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    assert!(matches!(
        viewer.connection.receive().await.unwrap(),
        TabEvent::FileChanged
    ));
    viewer.file_replies().await.unwrap();
    let mut chunks = Vec::new();
    chunks.push(
        serde_json::from_str::<Value>(&peer.next().await.unwrap().unwrap().into_text().unwrap())
            .unwrap(),
    );
    for i in 1..4 {
        viewer.source.test_finish_request(bundle);
        file_transfer::test_allow_next_chunk(viewer.file.as_mut().unwrap());
        viewer
            .file_event(file_transfer::FileEvent::Source(Ok(Reply::Block {
                row: 0,
                offset: i * 4,
                bytes: vec![i as u8; 4],
                last: false,
            })))
            .await
            .unwrap();
        chunks.push(
            serde_json::from_str::<Value>(
                &peer.next().await.unwrap().unwrap().into_text().unwrap(),
            )
            .unwrap(),
        );
    }
    assert_eq!(
        file_transfer::test_outstanding(viewer.file.as_ref().unwrap()),
        4
    );
    viewer.source.test_finish_request(bundle);
    file_transfer::test_allow_next_chunk(viewer.file.as_mut().unwrap());
    viewer
        .file_event(file_transfer::FileEvent::Source(Ok(Reply::Block {
            row: 0,
            offset: 16,
            bytes: vec![4; 4],
            last: true,
        })))
        .await
        .unwrap();
    assert!(
        peer.next().now_or_never().is_none(),
        "fifth chunk must wait for capacity"
    );
    let third = &chunks[2];
    peer.send(Message::Text(
        json!({"id":third["id"],"result":{"next_offset":12}})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    assert!(matches!(
        viewer.connection.receive().await.unwrap(),
        TabEvent::FileChanged
    ));
    viewer.file_replies().await.unwrap();
    chunks.push(
        serde_json::from_str::<Value>(&peer.next().await.unwrap().unwrap().into_text().unwrap())
            .unwrap(),
    );
    assert_eq!(chunks[4]["params"]["offset"], 16);
    for i in [0usize, 3, 1, 4] {
        assert!(
            peer.next().now_or_never().is_none(),
            "commit before final ACK"
        );
        let next = (i as u64 + 1) * 4;
        peer.send(Message::Text(
            json!({"id":chunks[i]["id"],"result":{"next_offset":next}})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        assert!(matches!(
            viewer.connection.receive().await.unwrap(),
            TabEvent::FileChanged
        ));
        viewer.file_replies().await.unwrap();
    }
    let commit: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(commit["method"], "dropped_file_commit");
    assert!(
        peer.next().now_or_never().is_none(),
        "commit must be sent only once"
    );
    let saved = format!("/tmp/dropped-files/soda-drop-{}/file", Uuid::new_v4());
    peer.send(Message::Text(
        json!({"id":commit["id"],"result":{"path":saved}})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    assert!(matches!(
        viewer.connection.receive().await.unwrap(),
        TabEvent::FileChanged
    ));
    viewer.file_replies().await.unwrap();
    assert!(viewer.heading().contains("saved 1"));

    let empty_bundle = Uuid::new_v4();
    let empty_transfer = Uuid::new_v4();
    *viewer.source = crate::file_source::FileSourceHost::test_inspected(empty_bundle);
    let begin = json!({"transfer_id": empty_transfer, "workspace_id": scope.workspace, "pane_id": target.pane_id, "run_id": target.run_id, "name_base64": "ZmlsZQ", "size": 0, "hold_ms": 10000});
    viewer
        .connection
        .file_send(empty_bundle, empty_transfer, FileKind::Begin, begin)
        .await
        .unwrap();
    let request: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    viewer.file = Some(file_transfer::test_empty_transfer(
        owner,
        empty_bundle,
        empty_transfer,
    ));
    peer.send(Message::Text(
        json!({"id":request["id"],"result":{"transfer_id":empty_transfer}})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    assert!(matches!(
        viewer.connection.receive().await.unwrap(),
        TabEvent::FileChanged
    ));
    viewer.file_replies().await.unwrap();
    let commit: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(
        commit["method"], "dropped_file_commit",
        "empty file sends no chunks"
    );
    assert!(peer.next().now_or_never().is_none());
    viewer.seal_file_for_disconnect("connection lost");
    assert!(viewer.file.is_none());
    let result = viewer.signals.file_result.as_ref().unwrap();
    assert!(result.heading.contains("1 unknown"));
    let frame = result.result_frame(
        crate::screen::Size {
            columns: 100,
            rows: 30,
        },
        CursorMode::Terminal,
        0,
        0,
    );
    assert!(frame.contains("save unknown"));

    // The remote's hold expiry can report run_changed just as our absolute
    // deadline expires. It must be shown as deadline, not an auth failure.
    let Viewer {
        signals, source, ..
    } = viewer;
    let (socket, mut peer) = socket_pair().await;
    let mut connection = connection::tab::test_connection(socket, &document, target);
    connection::tab::test_set_remote(&mut connection);
    let mut viewer = attach_viewer(
        &terminal,
        connection,
        signals,
        Endpoint::parse("http://127.0.0.1:1").unwrap(),
        "",
        CursorMode::Terminal,
        "Remote".into(),
        source,
    );
    let bundle = Uuid::new_v4();
    let transfer = Uuid::new_v4();
    let owner = Owner {
        connection_epoch: viewer.connection_epoch,
        ..owner
    };
    viewer.file = Some(file_transfer::test_pipeline_transfer(
        owner, bundle, transfer,
    ));
    viewer
        .connection
        .file_send(
            bundle,
            transfer,
            FileKind::Begin,
            json!({
                "transfer_id": transfer, "workspace_id": scope.workspace,
                "pane_id": target.pane_id, "run_id": target.run_id,
                "name_base64": "ZmlsZQ", "size": 20, "hold_ms": 1
            }),
        )
        .await
        .unwrap();
    let request: Value =
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    peer.send(Message::Text(
        json!({"id":request["id"], "error":{"code":"run_changed"}})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    assert!(matches!(
        viewer.connection.receive().await.unwrap(),
        TabEvent::FileChanged
    ));
    file_transfer::test_expire(viewer.file.as_mut().unwrap());
    viewer.file_replies().await.unwrap();
    assert!(viewer.heading().contains("deadline"));
    assert!(!viewer.heading().contains("authorization"));
}
