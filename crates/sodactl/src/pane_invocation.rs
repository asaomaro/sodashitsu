use super::Failure;
use std::ffi::OsString;

pub(super) fn matches(args: &[OsString]) -> bool {
    args.first().is_some_and(|arg| arg == "pane")
        && args.iter().skip(1).any(|arg| arg == "--current")
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    if args.len() != 3 || args[1] != "status" || args[2] != "--current" {
        return Err(Failure::input("expected sodactl pane status --current"));
    }
    #[cfg(target_os = "linux")]
    return linux::run();
    #[cfg(not(target_os = "linux"))]
    Err(Failure {
        name: "PaneInvocationError",
        message: "current pane invocation requires Linux".into(),
        code: 1,
    })
}

#[cfg(target_os = "linux")]
pub(super) mod linux {
    use super::Failure;
    use sodashitsu_protocol::pane_invocation::{
        CAPABILITY_ENV, Capability, LINE_BYTES, Operation, PANE_ENV, RUN_ENV, Reply, Request,
        SOCKET_ENV, Target, parse_id, valid_socket_name,
    };
    use std::{
        env,
        io::{self, Write},
        os::{linux::net::SocketAddrExt, unix::net::SocketAddr},
        time::{Duration, Instant},
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::UnixStream,
        time::Instant as TokioInstant,
    };

    const DEADLINE: Duration = Duration::from_secs(3);

    fn error(message: &'static str) -> Failure {
        Failure {
            name: "PaneInvocationError",
            message: message.into(),
            code: 1,
        }
    }

    pub(crate) fn scope() -> Option<(tokio::net::unix::SocketAddr, Request)> {
        let name = env::var(SOCKET_ENV).ok()?;
        if !valid_socket_name(&name) {
            return None;
        }
        let address = SocketAddr::from_abstract_name(name).ok()?.into();
        let target = Target {
            pane_id: parse_id(&env::var(PANE_ENV).ok()?)?,
            run_id: parse_id(&env::var(RUN_ENV).ok()?)?,
        };
        let capability = Capability::parse(&env::var(CAPABILITY_ENV).ok()?)?;
        Some((address, Request::status(target, capability)))
    }

    async fn exchange(
        address: &tokio::net::unix::SocketAddr,
        request: &Request,
        uid: u32,
        deadline: TokioInstant,
    ) -> Result<Reply, Failure> {
        let line = exchange_bytes(address, request, uid, deadline, LINE_BYTES).await?;
        match (&request.operation, Reply::parse(&line)) {
            (Operation::Status, Some(reply @ Reply::Running(target)))
            | (Operation::AgentReport(_), Some(reply @ Reply::ReportAccepted(target)))
                if target == request.target =>
            {
                Ok(reply)
            }
            (_, Some(Reply::Rejected(failure))) => Err(error(failure.code())),
            _ => Err(error("current pane reply is invalid")),
        }
    }

    async fn exchange_bytes(
        address: &tokio::net::unix::SocketAddr,
        request: &Request,
        uid: u32,
        deadline: TokioInstant,
        reply_bytes: usize,
    ) -> Result<Vec<u8>, Failure> {
        if TokioInstant::now() >= deadline {
            return Err(error("current pane request timed out"));
        }
        tokio::time::timeout_at(deadline, async {
            let mut stream = UnixStream::connect_addr(address)
                .await
                .map_err(|_| error("current pane socket is unavailable"))?;
            if !stream.peer_cred().is_ok_and(|peer| peer.uid() == uid) {
                return Err(error("current pane socket owner does not match"));
            }
            stream
                .write_all(&request.encode())
                .await
                .map_err(|_| error("current pane request could not be sent"))?;
            let mut line = Vec::new();
            stream
                .take(reply_bytes as u64 + 1)
                .read_to_end(&mut line)
                .await
                .map_err(|_| error("current pane reply could not be read"))?;
            if line.len() > reply_bytes {
                return Err(error("current pane reply is invalid"));
            }
            Ok(line)
        })
        .await
        .map_err(|_| error("current pane request timed out"))?
    }

    fn runtime() -> Result<tokio::runtime::Runtime, Failure> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| error("current pane client could not start"))
    }

    pub(crate) fn call(
        address: &tokio::net::unix::SocketAddr,
        request: &Request,
        deadline: Instant,
    ) -> Result<Reply, Failure> {
        let uid = nix::unistd::geteuid().as_raw();
        runtime()?.block_on(exchange(
            address,
            request,
            uid,
            TokioInstant::from_std(deadline),
        ))
    }

    pub(crate) fn call_preview(
        address: &tokio::net::unix::SocketAddr,
        request: &Request,
        deadline: Instant,
    ) -> Result<serde_json::Value, Failure> {
        use sodashitsu_protocol::web_preview::{PANE_REPLY_BYTES, parse_pane_reply};
        let uid = nix::unistd::geteuid().as_raw();
        let line = runtime()?.block_on(exchange_bytes(
            address,
            request,
            uid,
            TokioInstant::from_std(deadline),
            PANE_REPLY_BYTES,
        ))?;
        if let Some(result) = parse_pane_reply(&line, request.target) {
            return result.map_err(|failure| error(failure.code()));
        }
        if let Some(Reply::Rejected(failure)) = Reply::parse(&line) {
            return Err(error(failure.code()));
        }
        Err(error("current pane preview reply is invalid"))
    }

    pub(super) fn run() -> Result<(), Failure> {
        let (address, request) =
            scope().ok_or_else(|| error("current pane environment is invalid"))?;
        let reply = call(&address, &request, Instant::now() + DEADLINE)?;
        let mut stdout = io::stdout().lock();
        stdout.write_all(&reply.encode()).map_err(Failure::io)?;
        stdout.flush().map_err(Failure::io)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use sodashitsu_protocol::{
            agent_report::{Engine, Event, SessionId},
            pane_invocation::socket_name,
        };
        use tokio::net::UnixListener;

        fn fixture() -> (UnixListener, Request) {
            let id = || sodashitsu_domain::new_id().unwrap();
            let address = SocketAddr::from_abstract_name(socket_name(id())).unwrap();
            let listener = UnixListener::bind_addr(&address.into()).unwrap();
            let target = Target {
                pane_id: id(),
                run_id: id(),
            };
            let capability = Capability::new([2; 32]);
            (listener, Request::status(target, capability))
        }

        #[tokio::test]
        async fn exact_single_reply_is_required_from_the_expected_kernel_uid() {
            let uid = nix::unistd::geteuid().as_raw();
            let (listener, request) = fixture();
            let address = listener.local_addr().unwrap();
            let mut other = request.target;
            other.run_id = sodashitsu_domain::new_id().unwrap();
            let good = Reply::Running(request.target).encode();
            let mut extra = good.clone();
            extra.extend_from_slice(b"{}\n");
            for (line, expected) in [
                (good.clone(), Some(Reply::Running(request.target))),
                (Reply::Running(other).encode(), None),
                (Reply::ReportAccepted(request.target).encode(), None),
                (extra, None),
                (vec![b'x'; LINE_BYTES + 1], None),
            ] {
                let responder = async {
                    let (mut stream, _) = listener.accept().await.unwrap();
                    let mut sent = vec![0; request.encode().len()];
                    stream.read_exact(&mut sent).await.unwrap();
                    assert!(sent == request.encode());
                    stream.write_all(&line).await.unwrap();
                };
                let (_, result) = tokio::join!(
                    responder,
                    exchange(&address, &request, uid, TokioInstant::now() + DEADLINE)
                );
                assert_eq!(result.ok(), expected);
            }
            let responder = async {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut sent = Vec::new();
                stream.read_to_end(&mut sent).await.unwrap();
                assert!(sent.is_empty(), "request must follow peer check");
            };
            let (_, result) = tokio::join!(
                responder,
                exchange(
                    &address,
                    &request,
                    uid.wrapping_add(1),
                    TokioInstant::now() + DEADLINE
                )
            );
            assert_eq!(
                result.unwrap_err().message,
                "current pane socket owner does not match"
            );
        }

        #[tokio::test]
        async fn agent_report_requires_the_acknowledgement_for_its_own_run() {
            let uid = nix::unistd::geteuid().as_raw();
            let (listener, mut request) = fixture();
            let address = listener.local_addr().unwrap();
            request.operation = Operation::AgentReport(Event::End {
                engine: Engine::Claude,
                session: SessionId::parse("ended_session").unwrap(),
            });
            let other = Target {
                run_id: sodashitsu_domain::new_id().unwrap(),
                ..request.target
            };
            let accepted = Reply::ReportAccepted(request.target);
            for (reply, expected) in [
                (Reply::Running(request.target), None),
                (Reply::ReportAccepted(other), None),
                (accepted, Some(accepted)),
            ] {
                let responder = async {
                    let (mut stream, _) = listener.accept().await.unwrap();
                    let mut sent = vec![0; request.encode().len()];
                    stream.read_exact(&mut sent).await.unwrap();
                    assert!(sent == request.encode());
                    stream.write_all(&reply.encode()).await.unwrap();
                };
                let (_, result) = tokio::join!(
                    responder,
                    exchange(&address, &request, uid, TokioInstant::now() + DEADLINE)
                );
                assert_eq!(result.ok(), expected);
            }
        }

        #[tokio::test(start_paused = true)]
        async fn an_open_socket_cannot_extend_the_deadline() {
            let (listener, request) = fixture();
            let address = listener.local_addr().unwrap();
            let uid = nix::unistd::geteuid().as_raw();
            let responder = async {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut sent = vec![0; request.encode().len()];
                stream.read_exact(&mut sent).await.unwrap();
                stream
                    .write_all(&Reply::Running(request.target).encode())
                    .await
                    .unwrap();
                tokio::time::sleep(DEADLINE.saturating_mul(2)).await;
                drop(stream);
            };
            let (_, result) = tokio::join!(
                responder,
                exchange(&address, &request, uid, TokioInstant::now() + DEADLINE)
            );
            assert_eq!(
                result.unwrap_err().message,
                "current pane request timed out"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_flag_reserves_its_route_but_only_accepts_the_exact_command() {
        let args = |parts: &[&str]| parts.iter().map(OsString::from).collect::<Vec<_>>();
        for parts in [
            &[
                "pane",
                "status",
                "--current",
                "--url",
                "https://example.test",
            ][..],
            &["pane", "info", "--current"],
            &["pane", "--current"],
        ] {
            let args = args(parts);
            assert!(matches(&args));
            assert_eq!(run(&args).unwrap_err().code, 2);
        }
        assert!(!matches(&args(&[
            "pane",
            "status",
            "abcd",
            "--machine",
            "abcd"
        ])));
    }
}
