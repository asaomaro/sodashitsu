//! Keep one management connection for an explicitly selected viewer.
use crate::{
    Failure, client,
    machines::Server,
    ws_client::{CallError, Method, Socket},
};
use reqwest::{Method as Http, Url};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    pane_invocation::parse_id,
    web_preview::helper::{Attached, Lease},
};
use std::{
    ffi::OsString,
    future::Future,
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::Instant;

mod session;
use uuid::Uuid;

const RENEWAL: Duration = Duration::from_secs(10);
const REPLY_TIME: Duration = Duration::from_secs(5);

struct Args {
    url: Url,
    ca_file: Option<PathBuf>,
    viewer: Uuid,
    machine: Option<Uuid>,
}

impl Args {
    fn parse(raw: &[OsString]) -> Result<Self, Failure> {
        let usage = || {
            Failure::input(
                "expected sodactl preview helper --url URL --viewer UUID [--machine UUID] [--ca-file ABS]",
            )
        };
        let mut options = client::option_pairs(raw, usage)?;
        let url = options
            .remove("--url")
            .and_then(|arg| arg.to_str())
            .ok_or_else(usage)?;
        let (url, ca_file) = client::server(url, options.remove("--ca-file").map(Path::new))?;
        let id = |arg: &OsString| arg.to_str().and_then(parse_id).ok_or_else(usage);
        let viewer = id(options.remove("--viewer").ok_or_else(usage)?)?;
        let machine = options.remove("--machine").map(id).transpose()?;
        if !options.is_empty() {
            return Err(usage());
        }
        Ok(Self {
            url,
            ca_file,
            viewer,
            machine,
        })
    }
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let args = Args::parse(args)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(Failure::io)?;
    runtime.block_on(async {
        #[cfg(unix)]
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .map_err(Failure::io)?;
        let stop = async {
            #[cfg(unix)]
            tokio::select! {
                result = tokio::signal::ctrl_c() => result,
                _ = terminate.recv() => Ok(()),
            }
            #[cfg(not(unix))]
            tokio::signal::ctrl_c().await
        };
        perform(args, stop).await
    })
}

async fn perform(args: Args, stop: impl Future<Output = io::Result<()>>) -> Result<(), Failure> {
    let connect = async {
        let server = Server::connect(args.url, args.ca_file).await?;
        let route = if let Some(machine) = args.machine {
            server.open_scope(machine).await?.socket_route()
        } else {
            "api/v1/ws".to_owned()
        };
        Socket::connect(server.request(Http::GET, &route)?, &server.origin()).await
    };
    tokio::pin!(stop);
    let socket = tokio::select! {
        biased;
        result = &mut stop => return result.map_err(Failure::io),
        result = connect => result?,
    };
    drive(socket, args.viewer, RENEWAL, stop, |value| {
        let mut output = io::stdout().lock();
        writeln!(output, "{value}").map_err(Failure::io)?;
        output.flush().map_err(Failure::io)
    })
    .await
}

async fn drive(
    mut socket: Socket,
    viewer: Uuid,
    renewal: Duration,
    stop: impl Future<Output = io::Result<()>>,
    ready: impl FnOnce(Value) -> Result<(), Failure>,
) -> Result<(), Failure> {
    tokio::pin!(stop);
    let attached = tokio::select! {
        biased;
        result = &mut stop => return result.map_err(Failure::io),
        result = socket.call(Method::PreviewAttach, json!({"viewer_id":viewer}), Instant::now() + REPLY_TIME) => result.map_err(error)?,
    };
    let attached = Attached::parse(attached).map_err(|_| client::network())?;
    if attached.lease.viewer_id != viewer || !super::gateway::valid_parent(&attached.origin) {
        return Err(client::network());
    }
    ready(json!({
        "status":"helper_ready", "helper_id":attached.lease.helper_id, "viewer_id":viewer,
        "target":attached.target, "origin":attached.origin,
    }))?;
    session::maintain(socket, attached, renewal, stop).await
}

fn error(error: CallError) -> Failure {
    match error {
        CallError::Rejected(code) if code == "authentication_required" => client::unauthorized(),
        CallError::Rejected(code) => Failure {
            name: "PreviewError",
            message: code,
            code: 1,
        },
        _ => client::network(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ws_client::tests::{pair, welcome};
    use futures_util::{SinkExt, StreamExt};
    use sodashitsu_protocol::web_preview::helper::{ATTACH, RENEW};
    use std::cell::RefCell;
    use tokio_tungstenite::tungstenite::Message;

    #[test]
    fn helper_requires_a_management_url_and_a_full_viewer_id() {
        let id = Uuid::from_u128(3).to_string();
        let args = |parts: &[&str]| parts.iter().map(OsString::from).collect::<Vec<_>>();
        let parsed =
            Args::parse(&args(&["--url", "http://127.0.0.1:1234", "--viewer", &id])).unwrap();
        assert_eq!(parsed.viewer, Uuid::from_u128(3));
        assert!(parsed.machine.is_none());
        for flags in [
            vec!["--url", "http://127.0.0.1:1234", "--viewer", "00000000"],
            vec![
                "--url",
                "http://127.0.0.1:1234",
                "--viewer",
                &id,
                "--origin",
                "https://x.test",
            ],
            vec!["--url", "http://example.org", "--viewer", &id],
        ] {
            assert!(Args::parse(&args(&flags)).is_err());
        }
    }

    #[tokio::test]
    async fn helper_emits_no_ready_line_when_initial_attachment_loses_the_reply() {
        let viewer = Uuid::from_u128(3);
        let (socket, server) = pair(true, welcome(), move |mut ws| async move {
            let request: Value =
                serde_json::from_str(ws.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(
                request,
                json!({"id":1,"method":ATTACH,"params":{"viewer_id":viewer}})
            );
        })
        .await;
        let lines = RefCell::new(Vec::new());
        let error = drive(
            socket.unwrap(),
            viewer,
            Duration::from_millis(1),
            std::future::pending(),
            |value| {
                lines.borrow_mut().push(value);
                Ok(())
            },
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, 1);
        assert!(lines.into_inner().is_empty());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn helper_rejects_malformed_origin_authority_before_emitting_ready() {
        let viewer = Uuid::from_u128(3);
        for origin in [
            "https://[not-ip]",
            "https://example.test:nope",
            "https://example.test:65536",
        ] {
            let (socket, server) = pair(true, welcome(), move |mut ws| async move {
                let request: Value = serde_json::from_str(ws.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
                assert_eq!(request["method"], ATTACH);
                ws.send(Message::Text(json!({"id":1,"result":{
                    "helper_id":Uuid::from_u128(4), "viewer_id":viewer, "origin":origin,
                    "target":{"workspace_id":Uuid::from_u128(5),"pane_id":Uuid::from_u128(6),"run_id":Uuid::from_u128(7)},
                }}).to_string().into())).await.unwrap();
            }).await;
            let lines = RefCell::new(Vec::new());
            let error = drive(
                socket.unwrap(),
                viewer,
                Duration::from_millis(1),
                std::future::pending(),
                |value| {
                    lines.borrow_mut().push(value);
                    Ok(())
                },
            )
            .await
            .unwrap_err();
            assert_eq!(error.code, 1);
            assert!(
                lines.into_inner().is_empty(),
                "ready was emitted for {origin}"
            );
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn helper_returns_one_ready_line_and_never_retries_a_rejected_renewal() {
        let viewer = Uuid::from_u128(3);
        let lease = Lease {
            viewer_id: viewer,
            helper_id: Uuid::from_u128(4),
        };
        let target = json!({"workspace_id":Uuid::from_u128(5),"pane_id":Uuid::from_u128(6),"run_id":Uuid::from_u128(7)});
        let wire_target = target.clone();
        let origin = "https://browser.test";
        let (socket, server) = pair(true, welcome(), move |mut ws| async move {
            let request: Value = serde_json::from_str(ws.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(request["method"], ATTACH);
            ws.send(Message::Text(json!({"id":1,"result":{"helper_id":lease.helper_id,"viewer_id":viewer,"target":wire_target,"origin":origin}}).to_string().into())).await.unwrap();
            let request: Value = serde_json::from_str(ws.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(request, json!({"id":2,"method":RENEW,"params":lease}));
            ws.send(Message::Text(json!({"id":2,"error":{"code":"preview_not_found"}}).to_string().into())).await.unwrap();
            let next = tokio::time::timeout(Duration::from_secs(2), ws.next()).await.unwrap();
            assert!(!matches!(next, Some(Ok(Message::Text(_)))), "helper retried: {next:?}");
        }).await;
        let lines = RefCell::new(Vec::new());
        let error = drive(
            socket.unwrap(),
            viewer,
            Duration::from_millis(1),
            std::future::pending(),
            |value| {
                lines.borrow_mut().push(value);
                Ok(())
            },
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, 1);
        assert_eq!(error.message, "preview_not_found");
        assert_eq!(
            lines.into_inner(),
            vec![
                json!({"status":"helper_ready","helper_id":lease.helper_id,"viewer_id":viewer,"target":target,"origin":origin})
            ]
        );
        server.await.unwrap();
    }
}

#[cfg(test)]
mod gateway_tests;
