//! Kernel-authenticated local connections to a particular running pane.
use super::Result;
#[cfg(target_os = "linux")]
use super::{Error, Shared, lifecycle::Status};
use sodashitsu_protocol::pane_invocation::Request;
#[cfg(target_os = "linux")]
use sodashitsu_protocol::{
    agent_kind::AgentKind,
    agent_report::Event,
    pane_invocation::{Failure, LINE_BYTES, Operation, Reply, socket_name},
};
use std::sync::Arc;
#[cfg(target_os = "linux")]
use std::{os::linux::net::SocketAddrExt, os::unix::net::SocketAddr, time::Duration};
use tokio::time::Instant;
#[cfg(target_os = "linux")]
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
    sync::{OwnedSemaphorePermit, Semaphore},
    task::{JoinHandle, JoinSet},
};
#[cfg(target_os = "linux")]
mod approval_reply;
#[cfg(target_os = "linux")]
mod display;
#[cfg(target_os = "linux")]
mod preview;
#[cfg(target_os = "linux")]
mod project_read;
#[cfg(target_os = "linux")]
mod question;
#[cfg(target_os = "linux")]
mod session_tools;
#[cfg(all(test, target_os = "linux"))]
pub(in crate::runtime) mod test_reporter;

#[cfg(target_os = "linux")]
const CONNECTIONS: usize = 16;
#[cfg(target_os = "linux")]
const PREVIEW_WAITERS: usize = 16;
#[cfg(target_os = "linux")]
const DEADLINE: Duration = Duration::from_secs(2);
#[cfg(target_os = "linux")]
const REPORT_PROOF_BUDGET: Duration = Duration::from_millis(200);
#[cfg(target_os = "linux")]
const REPORT_ACCEPT_RESERVE: Duration = Duration::from_millis(250);

#[cfg(target_os = "linux")]
async fn bounded_turn_proof<T: Send + 'static>(
    deadline: Instant,
    permit: OwnedSemaphorePermit,
    capture: impl FnOnce(std::time::Instant) -> Option<T> + Send + 'static,
) -> Option<T> {
    let proof_deadline =
        (Instant::now() + REPORT_PROOF_BUDGET).min(deadline.checked_sub(REPORT_ACCEPT_RESERVE)?);
    if proof_deadline <= Instant::now() {
        return None;
    }
    let worker = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        capture(proof_deadline.into_std())
    });
    tokio::time::timeout_at(proof_deadline, worker)
        .await
        .ok()?
        .ok()?
}

/// The constructor is confined to the socket handler after checking its peer.
pub(super) struct CursorTicket {
    pub(super) revision: uuid::Uuid,
    pub(super) origin: Arc<ReportOrigin>,
}
pub(super) struct Authenticated {
    request: Request,
    deadline: Instant,
    report_origin: Option<Arc<ReportOrigin>>,
    completion_origin: Option<Arc<ReportOrigin>>,
    cursor_ticket: Option<CursorTicket>,
}

impl Authenticated {
    fn new(request: Request, deadline: Instant) -> Self {
        Self {
            request,
            deadline,
            report_origin: None,
            completion_origin: None,
            cursor_ticket: None,
        }
    }

    pub(super) fn set_cursor_ticket(&mut self, ticket: CursorTicket) {
        self.cursor_ticket = Some(ticket);
    }
    pub(super) fn take_cursor_ticket(&mut self) -> Option<CursorTicket> {
        self.cursor_ticket.take()
    }
    #[cfg(test)]
    pub(super) fn use_cursor_ticket_origin_for_test(&mut self) {
        self.report_origin = self
            .cursor_ticket
            .as_ref()
            .map(|ticket| ticket.origin.clone());
    }
    pub(super) fn report_origin(&self) -> Option<Arc<ReportOrigin>> {
        self.report_origin.clone()
    }

    pub(super) fn completion_origin(&self) -> Option<Arc<ReportOrigin>> {
        self.completion_origin.clone()
    }

    pub(super) fn request(&self) -> &Request {
        &self.request
    }

    pub(super) fn into_request(self) -> Request {
        self.request
    }

    pub(super) fn expired(&self) -> bool {
        Instant::now() >= self.deadline
    }

    pub(super) fn deadline(&self) -> Instant {
        self.deadline
    }

    #[cfg(test)]
    pub(super) fn for_test(request: Request, deadline: Instant) -> Self {
        Self::new(request, deadline)
    }
}

/// The agent selected from the authenticated hook peer's terminal ancestry.
/// The descriptor follows that process even if its PID or group is recycled.
#[cfg(target_os = "linux")]
pub(super) struct ReportOrigin {
    group: u32,
    agent: rustix::process::Pid,
    process: std::os::fd::OwnedFd,
    observed: sodashitsu_pty::ProcessObservation,
    agy_root_image: Option<sodashitsu_pty::ProcessImage>,
}

#[cfg(not(target_os = "linux"))]
pub(super) struct ReportOrigin;

#[cfg(not(target_os = "linux"))]
impl ReportOrigin {
    pub(in crate::runtime) fn from_resume_observation(
        _observed: sodashitsu_pty::ProcessObservation,
        _deadline: std::time::Instant,
        _agy_image: Option<sodashitsu_pty::ProcessImage>,
    ) -> Option<Arc<Self>> {
        None
    }
    pub(super) fn directory(
        &self,
        _deadline: std::time::Instant,
    ) -> Option<sodashitsu_pty::ProcessDirectory> {
        None
    }
    pub(super) fn same_birth(&self, _other: &Self) -> bool {
        false
    }
    pub(super) fn same_process(&self, _other: &Self) -> bool {
        false
    }
    pub(super) fn matches_image(&self, _image: &sodashitsu_pty::ProcessImage) -> bool {
        false
    }
    pub(super) fn exited(&self) -> bool {
        false
    }
    pub(super) fn report_root_image(
        &self,
        _probe: &sodashitsu_pty::ObservationProbe,
    ) -> Option<sodashitsu_pty::ProcessImage> {
        None
    }
    pub(super) fn report_foreground_status(
        &self,
        _probe: &sodashitsu_pty::ObservationProbe,
    ) -> Result<bool> {
        Ok(false)
    }
    pub(super) fn report_is_foreground(&self, _probe: &sodashitsu_pty::ObservationProbe) -> bool {
        false
    }
    pub(super) fn foreground_status(
        &self,
        _probe: &sodashitsu_pty::ObservationProbe,
    ) -> Result<bool> {
        Ok(false)
    }
    pub(super) fn is_foreground(&self, _probe: &sodashitsu_pty::ObservationProbe) -> bool {
        false
    }
}

#[cfg(target_os = "linux")]
impl ReportOrigin {
    fn capture(peer: u32, engine: AgentKind, deadline: std::time::Instant) -> Option<Arc<Self>> {
        let observed = if engine == AgentKind::Muse {
            sodashitsu_agent_observation::muse_reporter(peer, deadline)?
        } else if engine == AgentKind::Copilot {
            sodashitsu_agent_observation::copilot_reporter(peer, deadline)?
        } else {
            let ancestry = sodashitsu_pty::reporter_ancestry(peer, deadline).ok()?;
            sodashitsu_agent_observation::reporting_process(ancestry, engine.into())?
        };
        let agy_root_image =
            if matches!(engine, AgentKind::Agy | AgentKind::Grok | AgentKind::Cursor) {
                observed.pin_image(deadline).ok()
            } else {
                None
            };
        Some(Arc::new(Self {
            agy_root_image,
            group: observed.process_group(),
            agent: rustix::process::Pid::from_raw(i32::try_from(observed.pid()).ok()?)?,
            process: observed.pin_process(deadline).ok()?,
            observed,
        }))
    }

    pub(in crate::runtime) fn from_resume_observation(
        observed: sodashitsu_pty::ProcessObservation,
        deadline: std::time::Instant,
        agy_image: Option<sodashitsu_pty::ProcessImage>,
    ) -> Option<Arc<Self>> {
        let group = observed.process_group();
        let agent = rustix::process::Pid::from_raw(i32::try_from(observed.pid()).ok()?)?;
        let process = observed.pin_process(deadline).ok()?;
        Some(Arc::new(Self {
            group,
            agent,
            process,
            observed,
            agy_root_image: agy_image,
        }))
    }

    fn capture_completion(
        peer: u32,
        probe: Option<&sodashitsu_pty::ObservationProbe>,
        deadline: std::time::Instant,
    ) -> Option<Arc<Self>> {
        let (observed, process) =
            sodashitsu_pty::completion_reporter(peer, probe, deadline).ok()?;
        Some(Arc::new(Self {
            group: observed.process_group(),
            agent: rustix::process::Pid::from_raw(i32::try_from(observed.pid()).ok()?)?,
            process,
            observed,
            agy_root_image: None,
        }))
    }

    pub(super) fn directory(
        &self,
        deadline: std::time::Instant,
    ) -> Option<sodashitsu_pty::ProcessDirectory> {
        self.observed.pin_directory(deadline).ok()
    }

    pub(super) fn same_birth(&self, other: &Self) -> bool {
        self.observed.same_birth(&other.observed)
    }
    pub(super) fn same_process(&self, other: &Self) -> bool {
        self.observed.same_process(&other.observed)
    }

    pub(super) fn matches_image(&self, image: &sodashitsu_pty::ProcessImage) -> bool {
        self.observed.matches_image(image)
    }

    /// True only when the pinned process has exited; a polling error is inconclusive.
    pub(super) fn exited(&self) -> bool {
        use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
        use std::os::fd::AsFd;
        let mut fds = [PollFd::new(self.process.as_fd(), PollFlags::POLLIN)];
        matches!(poll(&mut fds, PollTimeout::ZERO), Ok(n) if n > 0)
            && fds[0]
                .revents()
                .is_some_and(|flags| flags.intersects(PollFlags::POLLIN | PollFlags::POLLHUP))
    }

    pub(super) fn report_root_image(
        &self,
        probe: &sodashitsu_pty::ObservationProbe,
    ) -> Option<sodashitsu_pty::ProcessImage> {
        (probe.cached_report_root_status(&self.observed) == Ok(Some(true)))
            .then(|| self.agy_root_image.clone())
            .flatten()
    }

    /// Typed provider root evidence is restricted to report/source lifetime, not input.
    pub(super) fn report_foreground_status(
        &self,
        probe: &sodashitsu_pty::ObservationProbe,
    ) -> Result<bool> {
        if self.agy_root_image.is_some() {
            match probe.cached_report_root_status(&self.observed) {
                Ok(Some(false)) | Err(sodashitsu_pty::ObservationError::Closed) => {
                    return Ok(false);
                }
                Err(_) => return Err(Error::Internal),
                Ok(Some(true)) => {
                    use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
                    use std::os::fd::AsFd;
                    return match poll(
                        &mut [PollFd::new(self.process.as_fd(), PollFlags::POLLIN)],
                        PollTimeout::ZERO,
                    ) {
                        Ok(0) => match rustix::process::getpgid(Some(self.agent)) {
                            Ok(group) => Ok(group.as_raw_pid() as u32 == self.group),
                            Err(rustix::io::Errno::SRCH) => Ok(false),
                            Err(_) => Err(Error::Internal),
                        },
                        Ok(_) => Ok(false),
                        Err(_) => Err(Error::Internal),
                    };
                }
                Ok(None) => {}
            }
        }
        self.foreground_status(probe)
    }
    pub(super) fn report_is_foreground(&self, probe: &sodashitsu_pty::ObservationProbe) -> bool {
        self.report_foreground_status(probe) == Ok(true)
    }

    /// A false result is positive evidence of retirement; errors are inconclusive.
    pub(super) fn foreground_status(
        &self,
        probe: &sodashitsu_pty::ObservationProbe,
    ) -> Result<bool> {
        use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
        use std::os::fd::AsFd;

        match poll(
            &mut [PollFd::new(self.process.as_fd(), PollFlags::POLLIN)],
            PollTimeout::ZERO,
        ) {
            Ok(0) => {}
            Ok(_) => return Ok(false),
            Err(_) => return Err(Error::Internal),
        }
        match probe.foreground_job_matches(self.group) {
            Ok(false) | Err(sodashitsu_pty::ObservationError::Closed) => return Ok(false),
            Ok(true) => {}
            Err(_) => return Err(Error::Internal),
        }
        match rustix::process::getpgid(Some(self.agent)) {
            Ok(group) => Ok(group.as_raw_pid() as u32 == self.group),
            Err(rustix::io::Errno::SRCH) => Ok(false),
            Err(_) => Err(Error::Internal),
        }
    }

    pub(super) fn is_foreground(&self, probe: &sodashitsu_pty::ObservationProbe) -> bool {
        use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
        use std::os::fd::AsFd;

        probe.has_foreground_job(self.group)
            && rustix::process::getpgid(Some(self.agent))
                .is_ok_and(|group| group.as_raw_pid() as u32 == self.group)
            && poll(
                &mut [PollFd::new(self.process.as_fd(), PollFlags::POLLIN)],
                PollTimeout::ZERO,
            ) == Ok(0)
    }
}

#[cfg(target_os = "linux")]
pub(super) use linux_endpoint::{Endpoint, read_line};

#[cfg(target_os = "linux")]
mod linux_endpoint {
    use super::*;

    pub(in crate::runtime) struct Endpoint {
        listener: UnixListener,
        name: String,
    }

    impl Endpoint {
        pub(in crate::runtime) fn bind() -> Result<Self> {
            let instance = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
            let name = socket_name(instance);
            let address =
                SocketAddr::from_abstract_name(name.as_bytes()).map_err(|_| Error::Bind)?;
            let listener = UnixListener::bind_addr(&address.into()).map_err(|_| Error::Bind)?;
            Ok(Self { listener, name })
        }

        pub(in crate::runtime) fn adopt(name: String, fd: std::os::fd::OwnedFd) -> Result<Self> {
            let std_listener = std::os::unix::net::UnixListener::from(fd);
            std_listener
                .set_nonblocking(true)
                .map_err(|_| Error::Bind)?;
            let listener = UnixListener::from_std(std_listener).map_err(|_| Error::Bind)?;
            Ok(Self { listener, name })
        }

        pub(in crate::runtime) fn clone_handle(&self) -> Option<(String, std::os::fd::OwnedFd)> {
            use std::os::fd::{FromRawFd, OwnedFd};
            let raw =
                nix::fcntl::fcntl(&self.listener, nix::fcntl::FcntlArg::F_DUPFD_CLOEXEC(3)).ok()?;
            // SAFETY: `F_DUPFD_CLOEXEC` returns a fresh owned file descriptor.
            Some((self.name.clone(), unsafe { OwnedFd::from_raw_fd(raw) }))
        }

        pub(in crate::runtime) fn name(&self) -> &str {
            &self.name
        }

        pub(in crate::runtime) fn start(self, shared: Arc<Shared>) -> JoinHandle<Result<()>> {
            tokio::spawn(run(self.listener, shared))
        }
    }

    pub(super) fn peer_is_owner(socket: &UnixStream, expected_uid: u32) -> bool {
        socket
            .peer_cred()
            .is_ok_and(|peer| peer.uid() == expected_uid)
    }

    async fn run(listener: UnixListener, shared: Arc<Shared>) -> Result<()> {
        let mut status = shared.clients.subscribe();
        let uid = nix::unistd::geteuid().as_raw();
        let mut connections = JoinSet::new();
        let initial = Arc::new(Semaphore::new(CONNECTIONS));
        let mut complete = true;
        let display_bodies = Arc::new(Semaphore::new(4));
        let preview_waiting = Arc::new(Semaphore::new(PREVIEW_WAITERS));
        let turn_proofs = Arc::new(Semaphore::new(4));
        while shared.clients.status() == Status::Running {
            tokio::select! {
                biased;
                _ = status.changed() => {}
                result = connections.join_next(), if !connections.is_empty() => {
                    if matches!(result, Some(Err(_))) {
                        complete = false;
                        shared.clients.fault();
                    }
                }
                accepted = async {
                    let permit = initial.clone().acquire_owned().await.expect("endpoint keeps the semaphore open");
                    listener.accept().await.map(|(socket, _)| (socket, permit))
                } => {
                    match accepted {
                        Ok((socket, permit)) => {
                            let deadline = Instant::now() + DEADLINE;
                            connections.spawn(connection(socket, shared.clone(), uid, deadline, permit, display_bodies.clone(), preview_waiting.clone(), turn_proofs.clone()));
                        }
                        Err(_) => {
                            complete = false;
                            shared.clients.fault();
                        }
                    }
                }
            }
        }
        drop(listener);
        while let Some(result) = connections.join_next().await {
            complete &= result.is_ok();
        }
        if complete {
            Ok(())
        } else {
            Err(Error::ShutdownIncomplete)
        }
    }

    pub(in crate::runtime) async fn read_line(
        reader: &mut (impl tokio::io::AsyncBufRead + Unpin),
        limit: usize,
    ) -> std::io::Result<Vec<u8>> {
        let mut line = Vec::new();
        reader
            .take(limit as u64)
            .read_until(b'\n', &mut line)
            .await?;
        Ok(line)
    }

    async fn connection(
        mut socket: UnixStream,
        shared: Arc<Shared>,
        uid: u32,
        deadline: Instant,
        initial: OwnedSemaphorePermit,
        display_bodies: Arc<Semaphore>,
        preview_waiting: Arc<Semaphore>,
        turn_proofs: Arc<Semaphore>,
    ) {
        let mut status = shared.clients.subscribe();
        if shared.clients.status() != Status::Running {
            return;
        }
        if !peer_is_owner(&socket, uid) {
            let response = Reply::Rejected(Failure::Unauthorized).encode();
            let _ = tokio::time::timeout_at(deadline, socket.write_all(&response)).await;
            return;
        }
        let (inbound, mut outbound) = socket.split();
        let mut reader = BufReader::with_capacity(LINE_BYTES, inbound);
        let line = tokio::select! { biased;
            _ = status.changed() => return,
            result = tokio::time::timeout_at(deadline, read_line(&mut reader, LINE_BYTES)) => match result {
                Ok(Ok(line)) if !line.is_empty() => line,
                _ => return,
            },
        };
        let request = match Request::parse(&line) {
            Some(request) if matches!(request.operation, Operation::ApprovalReply(_)) => {
                let authenticated = Authenticated::new(request, deadline);
                approval_reply::serve(shared, reader, outbound, authenticated).await;
                return;
            }
            Some(request) if matches!(request.operation, Operation::Ask) => {
                let authenticated = Authenticated::new(request, deadline);
                question::serve(shared, reader, outbound, authenticated, initial).await;
                return;
            }
            Some(request)
                if matches!(
                    request.operation,
                    Operation::AgentSessionNotes | Operation::AgentSessionTodos
                ) =>
            {
                let deadline = deadline - DEADLINE + Duration::from_secs(4);
                let authenticated = Authenticated::new(request, deadline);
                session_tools::serve(shared, reader, outbound, authenticated, initial).await;
                return;
            }
            Some(request) if request.operation.is_operator_project() => {
                let authenticated = Authenticated::new(request, deadline);
                project_read::serve(shared, reader, outbound, authenticated, initial).await;
                return;
            }
            Some(request) if matches!(&request.operation, Operation::Preview(_)) => {
                let authenticated = Authenticated::new(request, deadline);
                preview::serve(shared, reader, outbound, authenticated, initial).await;
                return;
            }
            Some(request) if matches!(&request.operation, Operation::PreviewOpen(_)) => {
                let authenticated = Authenticated::new(request, deadline);
                preview::serve_open(
                    shared,
                    reader,
                    outbound,
                    authenticated,
                    initial,
                    preview_waiting,
                )
                .await;
                return;
            }
            Some(
                request @ Request {
                    operation: Operation::Display(operation),
                    ..
                },
            ) => {
                let authenticated = Authenticated::new(request, deadline);
                display::serve(
                    shared,
                    reader,
                    outbound,
                    authenticated,
                    operation,
                    initial,
                    display_bodies,
                )
                .await;
                return;
            }
            request => request,
        };
        let exchange = async {
            let result = match request {
                Some(request) => {
                    let mut authenticated = Authenticated::new(request, deadline);
                    if matches!(
                        &authenticated.request.operation,
                        Operation::CursorUsageReport(_) | Operation::CursorChildReport(_)
                    ) {
                        authenticated = match shared.panes.cursor_ticket(authenticated).await {
                            Ok(authenticated) => authenticated,
                            Err(error) => {
                                let _ = outbound.write_all(&Reply::Rejected(error).encode()).await;
                                return;
                            }
                        };
                    }
                    let is_turn = matches!(
                        &authenticated.request.operation,
                        Operation::AgentReport(Event::CodexTurn { .. } | Event::ClaudeTurn { .. })
                    );
                    let engine = match &authenticated.request.operation {
                        Operation::AgentReport(Event::Start { engine, .. }) => {
                            Some((*engine).into())
                        }
                        Operation::AgentReport(Event::AgyStart { .. }) => Some(AgentKind::Agy),
                        Operation::AgentReport(Event::GrokStart { .. }) => Some(AgentKind::Grok),
                        Operation::AgentReport(Event::CursorStart { .. }) => {
                            Some(AgentKind::Cursor)
                        }
                        Operation::AgentReport(Event::CopilotStart { .. }) => {
                            Some(AgentKind::Copilot)
                        }
                        Operation::AgentReport(Event::MuseStart { .. }) => Some(AgentKind::Muse),
                        Operation::AgentReport(Event::CodexTurn { .. }) => Some(AgentKind::Codex),
                        Operation::AgentReport(Event::ClaudeTurn { .. }) => Some(AgentKind::Claude),
                        Operation::AgentUsageReport(_) => Some(AgentKind::Claude),
                        Operation::CursorUsageReport(_) | Operation::CursorChildReport(_) => {
                            Some(AgentKind::Cursor)
                        }
                        _ => None,
                    };
                    let codex_probe = if engine == Some(AgentKind::Codex) {
                        match shared.panes.invocation_probe(authenticated).await {
                            Ok((auth, probe)) => {
                                authenticated = auth;
                                probe
                            }
                            Err(error) => {
                                let _ = outbound.write_all(&Reply::Rejected(error).encode()).await;
                                return;
                            }
                        }
                    } else {
                        None
                    };
                    let _initial = if let Some(engine) = engine
                        && let Some(peer) = outbound
                            .as_ref()
                            .peer_cred()
                            .ok()
                            .and_then(|peer| peer.pid())
                            .and_then(|pid| u32::try_from(pid).ok())
                    {
                        if is_turn {
                            if let Ok(permit) = turn_proofs.clone().try_acquire_owned() {
                                let origins =
                                    bounded_turn_proof(deadline, permit, move |proof_deadline| {
                                        let legacy =
                                            ReportOrigin::capture(peer, engine, proof_deadline);
                                        let completion =
                                            if legacy.is_none() && engine == AgentKind::Codex {
                                                ReportOrigin::capture_completion(
                                                    peer,
                                                    codex_probe.as_ref(),
                                                    proof_deadline,
                                                )
                                            } else {
                                                None
                                            };
                                        Some((legacy, completion))
                                    })
                                    .await;
                                if let Some((legacy, completion)) = origins {
                                    authenticated.report_origin = legacy;
                                    authenticated.completion_origin = completion;
                                }
                            }
                            initial
                        } else {
                            let proof_deadline = deadline
                                .into_std()
                                .min(std::time::Instant::now() + REPORT_PROOF_BUDGET);
                            let Ok((origin, permit)) = tokio::task::spawn_blocking(move || {
                                (ReportOrigin::capture(peer, engine, proof_deadline), initial)
                            })
                            .await
                            else {
                                return;
                            };
                            if origin.is_none() && engine == AgentKind::Codex {
                                if let Ok(extra) = turn_proofs.clone().try_acquire_owned() {
                                    authenticated.completion_origin =
                                        bounded_turn_proof(deadline, extra, move |limit| {
                                            ReportOrigin::capture_completion(
                                                peer,
                                                codex_probe.as_ref(),
                                                limit,
                                            )
                                        })
                                        .await;
                                }
                            }
                            authenticated.report_origin = origin;
                            permit
                        }
                    } else {
                        initial
                    };
                    tokio::select! { biased;
                        _ = reader.read_u8() => return,
                        result = shared.panes.current_invocation(authenticated) => result,
                    }
                }
                None => Reply::Rejected(Failure::InvalidRequest),
            };
            let _ = outbound.write_all(&result.encode()).await;
        };
        tokio::select! {
            biased;
            _ = status.changed() => {}
            _ = tokio::time::timeout_at(deadline, exchange) => {}
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::linux_endpoint::*;
    use super::*;

    #[tokio::test]
    async fn kernel_unix_uid_must_equal_the_expected_owner() {
        let (peer, _other) = UnixStream::pair().unwrap();
        let uid = nix::unistd::geteuid().as_raw();
        assert!(peer_is_owner(&peer, uid));
        assert!(!peer_is_owner(&peer, uid.wrapping_add(1)));
    }

    #[tokio::test]
    async fn timed_out_turn_proof_keeps_its_own_budget_until_worker_returns() {
        let budget = Arc::new(Semaphore::new(1));
        let permit = budget.clone().try_acquire_owned().unwrap();
        let (release, wait) = std::sync::mpsc::channel();
        let proof =
            bounded_turn_proof(Instant::now() + Duration::from_secs(2), permit, move |_| {
                wait.recv().unwrap();
                Some(1)
            })
            .await;
        assert!(proof.is_none());
        assert!(budget.clone().try_acquire_owned().is_err());
        release.send(()).unwrap();
        let permit = tokio::time::timeout(Duration::from_secs(2), budget.acquire())
            .await
            .unwrap()
            .unwrap();
        drop(permit);
    }
}
