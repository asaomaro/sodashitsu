//! Keep one management connection for an explicitly selected viewer.
use crate::{
    Failure, client,
    machines::Server,
    ws_client::{CallError, Socket},
};
use reqwest::{Method as Http, Url};
use serde_json::json;
use sodashitsu_preview_helper::Error;
use sodashitsu_protocol::pane_invocation::parse_id;
use std::{
    ffi::OsString,
    future::Future,
    io::{self, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;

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
    sodashitsu_preview_helper::run(socket.into_transport(), args.viewer, stop, |attached| {
        let value = json!({
            "status":"helper_ready", "helper_id":attached.lease.helper_id, "viewer_id":attached.lease.viewer_id,
            "target":attached.target, "origin":attached.origin,
        });
        let mut output = io::stdout().lock();
        writeln!(output, "{value}")?;
        output.flush()
    })
    .await
    .map_err(helper_error)
}

fn helper_error(error: Error) -> Failure {
    match error {
        Error::InvalidInput(message) => Failure::input(message),
        Error::Io(error) => Failure::io(error),
        Error::Call(CallError::Rejected(code)) if code == "authentication_required" => {
            client::unauthorized()
        }
        Error::Call(CallError::Rejected(code)) => Failure {
            name: "PreviewError",
            message: code,
            code: 1,
        },
        Error::Unavailable | Error::Call(_) => client::network(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
