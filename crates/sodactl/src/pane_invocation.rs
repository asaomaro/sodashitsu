use super::Failure;
use sodashitsu_protocol::pane_invocation::SplitDirection;
use std::ffi::OsString;

pub(super) fn matches(args: &[OsString]) -> bool {
    args.first().is_some_and(|arg| arg == "pane")
        && args.iter().skip(1).any(|arg| arg == "--current")
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let usage = || {
        Failure::input(
            "expected sodactl pane status --current or pane split --current --direction right|down",
        )
    };
    let direction = match args {
        [_, command, current] if command == "status" && current == "--current" => None,
        [_, command, current, direction, value]
            if command == "split" && current == "--current" && direction == "--direction" =>
        {
            Some(
                value
                    .to_str()
                    .and_then(SplitDirection::parse)
                    .ok_or_else(usage)?,
            )
        }
        _ => return Err(usage()),
    };
    #[cfg(target_os = "linux")]
    return linux::run(direction);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = direction;
        Err(Failure {
            name: "PaneInvocationError",
            message: "current pane invocation requires Linux".into(),
            code: 1,
        })
    }
}

#[cfg(target_os = "linux")]
pub(super) mod linux {
    use super::Failure;
    use sodashitsu_protocol::pane_invocation::{
        CAPABILITY_ENV, Capability, LINE_BYTES, Operation, PANE_ENV, RUN_ENV, Reply, Request,
        SOCKET_ENV, SplitDirection, Target, parse_id, valid_socket_name,
    };
    use std::{
        env,
        io::{self, Write},
        os::{linux::net::SocketAddrExt, unix::net::SocketAddr},
        time::{Duration, Instant},
    };
    #[cfg(test)]
    use tokio::io::AsyncWriteExt;
    use tokio::{io::AsyncReadExt, net::UnixStream, time::Instant as TokioInstant};

    const DEADLINE: Duration = Duration::from_secs(3);

    fn error(message: &'static str) -> Failure {
        Failure {
            name: "PaneInvocationError",
            message: message.into(),
            code: 1,
        }
    }

    pub(crate) fn scope() -> Option<(tokio::net::unix::SocketAddr, Request)> {
        scope_values(
            env::var_os(SOCKET_ENV)?,
            env::var_os(PANE_ENV)?,
            env::var_os(RUN_ENV)?,
            env::var_os(CAPABILITY_ENV)?,
        )
    }

    pub(crate) fn scope_values(
        socket: std::ffi::OsString,
        pane: std::ffi::OsString,
        run: std::ffi::OsString,
        capability: std::ffi::OsString,
    ) -> Option<(tokio::net::unix::SocketAddr, Request)> {
        let name = socket.into_string().ok()?;
        if !valid_socket_name(&name) {
            return None;
        }
        let address = SocketAddr::from_abstract_name(name).ok()?.into();
        let target = Target {
            pane_id: parse_id(&pane.into_string().ok()?)?,
            run_id: parse_id(&run.into_string().ok()?)?,
        };
        let capability = Capability::parse(&capability.into_string().ok()?)?;
        Some((address, Request::status(target, capability)))
    }

    pub(crate) async fn proves_running_target(target: Target) -> bool {
        let Some((address, request)) = scope().filter(|(_, request)| request.target == target)
        else {
            return false;
        };
        exchange(
            &address,
            &request,
            nix::unistd::geteuid().as_raw(),
            TokioInstant::now() + DEADLINE,
        )
        .await
        .is_ok()
    }

    async fn exchange(
        address: &tokio::net::unix::SocketAddr,
        request: &Request,
        uid: u32,
        deadline: TokioInstant,
    ) -> Result<Reply, Failure> {
        let line = exchange_bytes(address, request, uid, deadline, LINE_BYTES, None).await?;
        match (&request.operation, Reply::parse(&line)) {
            (Operation::Status, Some(reply @ Reply::Running(target)))
            | (Operation::AgentReport(_), Some(reply @ Reply::ReportAccepted(target)))
            | (Operation::AgentUsageReport(_), Some(reply @ Reply::ReportAccepted(target)))
            | (Operation::CursorUsageReport(_), Some(reply @ Reply::ReportAccepted(target)))
            | (Operation::CursorChildReport(_), Some(reply @ Reply::ReportAccepted(target)))
                if target == request.target =>
            {
                Ok(reply)
            }
            (_, Some(Reply::Rejected(failure))) => Err(error(failure.code())),
            _ => Err(error("current pane reply is invalid")),
        }
    }

    pub(crate) async fn exchange_bytes(
        address: &tokio::net::unix::SocketAddr,
        request: &Request,
        uid: u32,
        deadline: TokioInstant,
        reply_bytes: usize,
        first_write: Option<&mut bool>,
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
            send_request(&stream, &request.encode(), deadline, first_write).await?;
            receive_reply(&mut stream, reply_bytes, deadline).await
        })
        .await
        .map_err(|_| error("current pane request timed out"))?
    }

    async fn send_request(
        stream: &UnixStream,
        mut remaining: &[u8],
        deadline: TokioInstant,
        mut first_write: Option<&mut bool>,
    ) -> Result<(), Failure> {
        let write_error = || error("current pane request could not be sent");
        while !remaining.is_empty() {
            stream.writable().await.map_err(|_| write_error())?;
            if TokioInstant::now() >= deadline {
                return Err(error("current pane request timed out"));
            }
            match stream.try_write(remaining) {
                Ok(0) => return Err(write_error()),
                Ok(written) => {
                    if let Some(first_write) = first_write.take() {
                        *first_write = true;
                    }
                    remaining = &remaining[written..];
                }
                Err(failure) if failure.kind() == io::ErrorKind::WouldBlock => {}
                Err(_) => return Err(write_error()),
            }
        }
        Ok(())
    }

    async fn receive_reply(
        stream: &mut UnixStream,
        reply_bytes: usize,
        deadline: TokioInstant,
    ) -> Result<Vec<u8>, Failure> {
        let mut line = Vec::new();
        stream
            .take(reply_bytes as u64 + 1)
            .read_to_end(&mut line)
            .await
            .map_err(|_| error("current pane reply could not be read"))?;
        if TokioInstant::now() >= deadline {
            return Err(error("current pane request timed out"));
        }
        if line.len() > reply_bytes {
            return Err(error("current pane reply is invalid"));
        }
        Ok(line)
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

    pub(crate) fn call_approval_reply(
        approval: sodashitsu_protocol::pane_invocation::approval_reply::Request,
    ) -> Result<sodashitsu_protocol::pane_invocation::approval_reply::Outcome, Failure> {
        use crate::{approval_reply::failure, client};
        use sodashitsu_protocol::pane_invocation::{Failure as Rejection, approval_reply::Outcome};

        let (address, mut request) = scope().ok_or_else(client::unauthorized)?;
        request.operation = Operation::ApprovalReply(approval);
        let mut started = false;
        let executor = runtime().map_err(|reason| failure("InputNotSent", &reason.message))?;
        let result = executor.block_on(exchange_bytes(
            &address,
            &request,
            nix::unistd::geteuid().as_raw(),
            TokioInstant::now() + DEADLINE,
            LINE_BYTES,
            Some(&mut started),
        ));
        let unknown = || {
            failure(
                "OutcomeUnknown",
                "the approval result could not be confirmed",
            )
        };
        let line = result.map_err(|reason| {
            if started {
                unknown()
            } else {
                failure("InputNotSent", &reason.message)
            }
        })?;
        if let Some(outcome) = Outcome::parse(&line, approval) {
            return Ok(outcome);
        }
        match Reply::parse(&line) {
            Some(Reply::Rejected(Rejection::Unauthorized)) => Err(client::unauthorized()),
            Some(Reply::Rejected(Rejection::OutcomeUnknown)) | None => Err(unknown()),
            Some(Reply::Rejected(reason)) => Err(match reason {
                Rejection::Busy => failure("ApprovalBusy", "an approval reply is being prepared"),
                Rejection::NotFound | Rejection::Conflict | Rejection::StalePane => failure(
                    "ApprovalUnavailable",
                    "the approval is no longer available here",
                ),
                _ => failure("ApprovalRejected", reason.code()),
            }),
            _ => Err(unknown()),
        }
    }

    pub(crate) fn call_preview(
        address: &tokio::net::unix::SocketAddr,
        request: &Request,
        deadline: Instant,
    ) -> Result<serde_json::Value, Failure> {
        use sodashitsu_protocol::web_preview::PANE_REPLY_BYTES;
        let uid = nix::unistd::geteuid().as_raw();
        let line = runtime()?.block_on(exchange_bytes(
            address,
            request,
            uid,
            TokioInstant::from_std(deadline),
            PANE_REPLY_BYTES,
            None,
        ))?;
        preview_reply(&line, request.target)
            .unwrap_or_else(|| Err(error("current pane preview reply is invalid")))
    }

    fn preview_reply(line: &[u8], target: Target) -> Option<Result<serde_json::Value, Failure>> {
        use sodashitsu_protocol::web_preview::parse_pane_reply;
        parse_pane_reply(line, target)
            .map(|result| result.map_err(|failure| error(failure.code())))
            .or_else(|| match Reply::parse(line) {
                Some(Reply::Rejected(failure)) => Some(Err(error(failure.code()))),
                _ => None,
            })
    }

    pub(crate) fn call_preview_open(
        address: &tokio::net::unix::SocketAddr,
        request: &Request,
        deadline: Instant,
    ) -> Result<sodashitsu_protocol::web_preview::pane_open::Opened, Failure> {
        use sodashitsu_protocol::web_preview::{PANE_REPLY_BYTES, pane_open::Opened};
        let uid = nix::unistd::geteuid().as_raw();
        let mut started = false;
        let reply = runtime()?.block_on(exchange_bytes(
            address,
            request,
            uid,
            TokioInstant::from_std(deadline),
            PANE_REPLY_BYTES,
            Some(&mut started),
        ));
        let unknown = || error("outcome_unknown");
        let line = reply.map_err(|failure| if started { unknown() } else { failure })?;
        let body = preview_reply(&line, request.target).ok_or_else(unknown)??;
        Opened::parse(&body).ok_or_else(unknown)
    }

    fn call_split(
        address: &tokio::net::unix::SocketAddr,
        request: &Request,
    ) -> Result<Reply, Failure> {
        let mut sent = false;
        let reply = runtime()?.block_on(exchange_bytes(
            address,
            request,
            nix::unistd::geteuid().as_raw(),
            TokioInstant::now() + DEADLINE,
            LINE_BYTES,
            Some(&mut sent),
        ));
        let unknown = || error("outcome_unknown");
        let line = reply.map_err(|failure| if sent { unknown() } else { failure })?;
        match Reply::parse(&line) {
            Some(reply @ Reply::Split(target)) if target.pane_id != request.target.pane_id => {
                Ok(reply)
            }
            Some(Reply::Rejected(sodashitsu_protocol::pane_invocation::Failure::Unauthorized)) => {
                Err(crate::client::unauthorized())
            }
            Some(Reply::Rejected(reason)) => Err(error(reason.code())),
            _ => Err(unknown()),
        }
    }

    pub(super) fn run(direction: Option<SplitDirection>) -> Result<(), Failure> {
        let (address, mut request) =
            scope().ok_or_else(|| error("current pane environment is invalid"))?;
        let reply = if let Some(direction) = direction {
            let session = crate::client::secret("SODA_SESSION")?;
            request.operation = Operation::Split { direction, session };
            call_split(&address, &request)?
        } else {
            call(&address, &request, Instant::now() + DEADLINE)?
        };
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

        #[tokio::test(start_paused = true)]
        async fn ready_unix_sockets_cannot_send_or_complete_at_the_exact_deadline() {
            let (mut client, mut server) = UnixStream::pair().unwrap();
            let cutoff = TokioInstant::now() + Duration::from_secs(30);
            client.writable().await.unwrap();
            server.write_all(b"complete reply\n").await.unwrap();
            server.shutdown().await.unwrap();
            client.readable().await.unwrap();
            tokio::time::advance(Duration::from_secs(30)).await;
            assert_eq!(TokioInstant::now(), cutoff);

            let mut started = false;
            let sent = send_request(&client, b"request\n", cutoff, Some(&mut started)).await;
            let read = receive_reply(&mut client, LINE_BYTES, cutoff).await;
            drop(client);
            let mut request = Vec::new();
            server.read_to_end(&mut request).await.unwrap();
            assert!(
                request.is_empty() && !started,
                "request was sent at the deadline"
            );
            assert_eq!(sent.unwrap_err().message, "current pane request timed out");
            assert_eq!(read.unwrap_err().message, "current pane request timed out");
        }

        #[tokio::test]
        async fn preview_open_distinguishes_an_unsent_request_and_a_lost_or_partial_receipt() {
            use sodashitsu_protocol::web_preview::{self as preview, Selection, pane_open};
            let (listener, mut request) = fixture();
            let new_id = || sodashitsu_domain::new_id().unwrap();
            request.operation = Operation::PreviewOpen(pane_open::Request {
                app: Selection {
                    id: new_id(),
                    expected_generation: new_id(),
                },
                viewer_id: None,
            });
            let opened = pane_open::Opened(new_id());
            let good =
                preview::encode_pane_reply(request.target, Ok(preview::Reply::ViewOpened(opened)))
                    .unwrap();
            let mismatched = Target {
                run_id: new_id(),
                ..request.target
            };
            for (line, expected) in [
                (good.clone(), Ok(opened)),
                (good[..good.len() / 2].to_vec(), Err("outcome_unknown")),
                (Vec::new(), Err("outcome_unknown")),
                (
                    preview::encode_pane_reply(mismatched, Ok(preview::Reply::ViewOpened(opened)))
                        .unwrap(),
                    Err("outcome_unknown"),
                ),
                (
                    preview::encode_pane_reply(request.target, Err(preview::Failure::Changed))
                        .unwrap(),
                    Err("preview_changed"),
                ),
            ] {
                let address = listener.local_addr().unwrap();
                let encoded = request.encode();
                let responder = async {
                    let (mut stream, _) = listener.accept().await.unwrap();
                    let mut sent = vec![0; encoded.len()];
                    stream.read_exact(&mut sent).await.unwrap();
                    assert_eq!(sent, encoded);
                    stream.write_all(&line).await.unwrap();
                };
                let invocation = Request::parse(&encoded).unwrap();
                let task = tokio::task::spawn_blocking(move || {
                    call_preview_open(&address, &invocation, Instant::now() + DEADLINE)
                });
                let (_, result) = tokio::join!(responder, task);
                assert_eq!(
                    result.unwrap().map_err(|failure| failure.message),
                    expected.map_err(str::to_owned)
                );
            }
            assert!(
                tokio::time::timeout(Duration::from_millis(25), listener.accept())
                    .await
                    .is_err()
            );
            let address = listener.local_addr().unwrap();
            drop(listener);
            let unsent = tokio::task::spawn_blocking(move || {
                call_preview_open(&address, &request, Instant::now() + DEADLINE).unwrap_err()
            })
            .await
            .unwrap();
            assert_eq!(unsent.message, "current pane socket is unavailable");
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
