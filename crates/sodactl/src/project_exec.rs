use crate::Failure;
use sodashitsu_workspace_files::{Id, RelativePath, pane_exec as wire};
use std::{ffi::OsString, process::ExitCode};

const USAGE: &str = "expected sodactl work exec [--cwd DIR] [--timeout MS] [--id UUID] -- COMMAND, or exec status|cancel UUID";

fn parse(args: &[OsString]) -> Result<wire::Request, Failure> {
    let parse_id = |text: &str| {
        Id::parse(text).map_err(|_| Failure::input("execution ID must be a canonical non-nil UUID"))
    };
    if let [action, id] = args
        && (action == "status" || action == "cancel")
    {
        return Ok(wire::Request {
            exec_id: parse_id(id.to_str().ok_or_else(|| Failure::input(USAGE))?)?,
            expected_input: None,
            operation: if action == "status" {
                wire::Operation::Status
            } else {
                wire::Operation::Cancel
            },
        });
    }

    let mut directory = None;
    let mut timeout = None;
    let mut exec_id = None;
    let mut args = args.iter();
    let command = loop {
        let arg = args
            .next()
            .and_then(|arg| arg.to_str())
            .ok_or_else(|| Failure::input(USAGE))?;
        if arg == "--" {
            let command = args
                .next()
                .and_then(|arg| arg.to_str())
                .filter(|_| args.next().is_none())
                .ok_or_else(|| Failure::input(USAGE))?;
            break wire::CommandText::new(command.into())
                .map_err(|_| Failure::input("command must be nonempty and at most 16 KiB"))?;
        }
        let (option, inline) = arg
            .split_once('=')
            .map_or((arg, None), |(key, value)| (key, Some(value)));
        let value = inline
            .or_else(|| args.next().and_then(|value| value.to_str()))
            .ok_or_else(|| Failure::input(USAGE))?;
        match option {
            "--cwd" if directory.is_none() => {
                directory = Some(RelativePath::parse(value).map_err(|_| {
                    Failure::input("cwd must be a project-relative UTF-8 directory")
                })?);
            }
            "--timeout" if timeout.is_none() => {
                timeout = Some(
                    value
                        .bytes()
                        .all(|byte| byte.is_ascii_digit())
                        .then(|| value.parse::<u64>().ok())
                        .flatten()
                        .and_then(|value| wire::Timeout::from_millis(value).ok())
                        .ok_or_else(|| {
                            Failure::input("timeout must be 1 to 300000 milliseconds")
                        })?,
                );
            }
            "--id" if exec_id.is_none() => exec_id = Some(parse_id(value)?),
            _ => return Err(Failure::input(USAGE)),
        }
    };
    let exec_id = match exec_id {
        Some(id) => id,
        None => {
            let id = sodashitsu_domain::new_id().map_err(|_| {
                Failure::io(std::io::Error::other("could not allocate an execution ID"))
            })?;
            parse_id(&id.to_string())?
        }
    };
    Ok(wire::Request {
        exec_id,
        expected_input: None,
        operation: wire::Operation::Start {
            command,
            directory: directory.unwrap_or_else(|| RelativePath::parse("").expect("project root")),
            timeout: timeout.unwrap_or_else(|| {
                wire::Timeout::from_millis(30_000).expect("default execution timeout")
            }),
        },
    })
}

pub(super) fn run(args: &[OsString]) -> Result<ExitCode, Failure> {
    let request = parse(args)?;
    #[cfg(target_os = "linux")]
    return linux::run(request);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = request;
        Err(Failure::io(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "operator command execution is unavailable on this platform",
        )))
    }
}

#[cfg(target_os = "linux")]
pub(super) use linux::receipt;

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::{
        pane_invocation::linux::scope,
        project_transport::{self, TransportError},
    };
    use serde_json::{Value, json};
    use sodashitsu_protocol::pane_invocation::{
        Capability, Failure as Rejection, Request, project_read,
    };
    use std::{
        future::Future,
        io::{self, Write},
        pin::Pin,
        time::Duration,
    };
    use tokio::{
        net::unix::SocketAddr,
        signal::unix::{SignalKind, signal},
        time::{Instant, sleep, sleep_until},
    };

    const POLL_INTERVAL: Duration = Duration::from_millis(300);
    const NORMAL_MARGIN: Duration = Duration::from_secs(20);
    const CANCEL_OBSERVATION: Duration = Duration::from_secs(15);

    #[derive(PartialEq, Eq)]
    enum Attempt {
        State(wire::State),
        Refused(Rejection),
        Unknown,
    }

    struct Client {
        address: SocketAddr,
        header: Request,
    }

    impl Client {
        fn current() -> Option<Self> {
            let (address, header) = scope()?;
            Some(Self { address, header })
        }

        async fn attempt(&self, request: wire::Request, deadline: Instant) -> Attempt {
            let Some(body) = request.encode() else {
                return Attempt::Refused(Rejection::InvalidRequest);
            };
            let header = Request {
                target: self.header.target,
                capability: Capability::new(*self.header.capability.bytes()),
                operation: request.operation.kind().operation(),
            };
            let result = project_transport::exchange(
                &self.address,
                &header,
                &body,
                wire::REPLY_LINE_BYTES,
                deadline.min(Instant::now() + project_read::EXCHANGE_TIMEOUT),
            )
            .await;
            match result {
                Ok(bytes) => match request.parse_reply(&bytes) {
                    Some(wire::Reply::State(state)) => Attempt::State(state),
                    Some(wire::Reply::Rejected(Rejection::OutcomeUnknown)) | None => {
                        Attempt::Unknown
                    }
                    Some(wire::Reply::Rejected(reason)) => Attempt::Refused(reason),
                },
                Err(TransportError::After(_)) => Attempt::Unknown,
                Err(TransportError::Rejected(reason)) => Attempt::Refused(reason),
                Err(TransportError::Before(_)) => Attempt::Refused(Rejection::Unavailable),
                Err(TransportError::WrongOwner) => Attempt::Refused(Rejection::Unauthorized),
            }
        }
    }

    struct Report {
        code: u8,
        result: Value,
    }

    impl Report {
        fn document(self, id: Id) -> Value {
            json!({"exec_id":id,"result":self.result})
        }

        fn state(state: wire::State, following_start: bool) -> Self {
            let code = if following_start {
                match state {
                    wire::State::Exited { code: 0, .. } => 0,
                    wire::State::TimedOut { .. } => 124,
                    wire::State::Cancelled { .. } => 130,
                    _ => 1,
                }
            } else {
                0
            };
            match state.to_value() {
                Ok(result) => Self { code, result },
                Err(_) => Self::unknown(),
            }
        }

        fn refused(reason: Rejection, operation: wire::Kind) -> Self {
            let status = if operation == wire::Kind::Status {
                "rejected"
            } else {
                "not_sent"
            };
            Self {
                code: 1,
                result: json!({"status":status,"error":reason.code()}),
            }
        }

        fn unknown() -> Self {
            Self {
                code: 1,
                result: json!({"status":"outcome_unknown"}),
            }
        }
    }

    async fn receipt_report(request: wire::Request, deadline: Instant) -> Report {
        let kind = request.operation.kind();
        let Some(client) = Client::current() else {
            return Report::refused(Rejection::Unauthorized, kind);
        };
        match client.attempt(request, deadline).await {
            Attempt::State(state) => Report::state(state, false),
            Attempt::Refused(reason) => Report::refused(reason, kind),
            Attempt::Unknown => Report::unknown(),
        }
    }

    pub(crate) async fn receipt(request: wire::Request) -> (Value, bool) {
        let id = request.exec_id;
        let report = receipt_report(request, Instant::now() + project_read::EXCHANGE_TIMEOUT).await;
        let failed = report.code != 0;
        (report.document(id), failed)
    }

    struct Wait<'a, S> {
        signal: Pin<&'a mut S>,
        deadline: Instant,
        interrupted: bool,
    }

    impl<S: Future<Output = ()>> Wait<'_, S> {
        async fn until<T>(&mut self, work: impl Future<Output = T>) -> Option<T> {
            tokio::pin!(work);
            loop {
                tokio::select! { biased;
                    _ = &mut self.signal, if !self.interrupted => {
                        self.interrupted = true;
                        self.deadline = self.deadline.min(Instant::now() + CANCEL_OBSERVATION);
                    }
                    _ = sleep_until(self.deadline) => return None,
                    result = &mut work => return Some(result),
                }
            }
        }
    }

    async fn follow(
        start: wire::Request,
        timeout: wire::Timeout,
        started_at: Instant,
        signal: impl Future<Output = ()>,
        mut exchange: impl AsyncFnMut(wire::Request, Instant) -> Attempt,
    ) -> Report {
        tokio::pin!(signal);
        let mut waiting = Wait {
            signal,
            deadline: started_at + timeout.duration() + NORMAL_MARGIN,
            interrupted: false,
        };
        let exec_id = start.exec_id;
        let Some(expected_input) = start.operation.input_version() else {
            return Report::unknown();
        };
        let initial = exchange(start, waiting.deadline);
        let Some(first) = waiting.until(initial).await else {
            return Report::unknown();
        };
        let mut seen = match first {
            Attempt::Refused(reason) => return Report::refused(reason, wire::Kind::Start),
            Attempt::State(wire::State::Accepted) => true,
            Attempt::Unknown => false,
            Attempt::State(state) => return Report::state(state, true),
        };
        let mut cancel_sent = false;
        loop {
            if waiting.until(sleep(POLL_INTERVAL)).await.is_none() {
                return Report::unknown();
            }
            // An ambiguous Start can still be arriving on B. Observe an
            // accepted job before spending the one cancellation request.
            let operation = if waiting.interrupted && seen && !cancel_sent {
                wire::Operation::Cancel
            } else {
                wire::Operation::Status
            };
            let cancelling = matches!(operation, wire::Operation::Cancel);
            let request = wire::Request {
                exec_id,
                operation,
                expected_input: Some(expected_input.clone()),
            };
            let attempt = waiting.until(exchange(request, waiting.deadline)).await;
            // For Cancel, Refused is proof from the relay that no B bytes
            // were sent. Any ambiguous result consumes the one physical send.
            if cancelling
                && !matches!(
                    attempt,
                    Some(Attempt::Refused(Rejection::Busy | Rejection::Unavailable))
                )
            {
                cancel_sent = true;
            }
            match attempt {
                Some(Attempt::State(wire::State::Accepted)) => seen = true,
                Some(Attempt::State(state)) => return Report::state(state, true),
                Some(
                    Attempt::Unknown | Attempt::Refused(Rejection::Busy | Rejection::Unavailable),
                ) => {}
                Some(Attempt::Refused(Rejection::NotFound)) if cancelling || !seen => {}
                Some(Attempt::Refused(_)) | None => return Report::unknown(),
            }
        }
    }

    pub(super) fn run(request: wire::Request) -> Result<ExitCode, Failure> {
        let id = request.exec_id;
        let started_at = Instant::now();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(Failure::io)?;
        let report = runtime.block_on(async {
            if let wire::Operation::Start { timeout, .. } = request.operation {
                let Some(client) = Client::current() else {
                    return Ok(Report::refused(Rejection::Unauthorized, wire::Kind::Start));
                };
                let mut interrupt = signal(SignalKind::interrupt()).map_err(Failure::io)?;
                let signal = async {
                    interrupt.recv().await;
                };
                return Ok(follow(
                    request,
                    timeout,
                    started_at,
                    signal,
                    async |request, deadline| client.attempt(request, deadline).await,
                )
                .await);
            }
            Ok(receipt_report(request, started_at + project_read::EXCHANGE_TIMEOUT).await)
        })?;
        let mut stdout = io::stdout().lock();
        let code = report.code;
        writeln!(stdout, "{}", report.document(id)).map_err(Failure::io)?;
        stdout.flush().map_err(Failure::io)?;
        Ok(ExitCode::from(code))
    }

    #[cfg(test)]
    mod tests;
}
