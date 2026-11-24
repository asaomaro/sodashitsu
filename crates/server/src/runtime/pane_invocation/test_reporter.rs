//! Real private pane socket client for isolated runtime tests.
use crate::runtime::http::AgentHttpFixture;
use std::{fs, time::Duration};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(5);

pub(in crate::runtime) struct PromptReporter {
    pub(in crate::runtime) socket: tokio::net::unix::SocketAddr,
    pub(in crate::runtime) target: sodashitsu_protocol::pane_invocation::Target,
    pub(in crate::runtime) capability: sodashitsu_protocol::pane_invocation::Capability,
}

impl PromptReporter {
    pub(in crate::runtime) async fn project_request(
        &self,
        body: Option<&[u8]>,
    ) -> (sodashitsu_protocol::pane_invocation::Reply, Vec<u8>) {
        self.project_exchange(
            sodashitsu_protocol::pane_invocation::Operation::ProjectRead,
            body,
        )
        .await
    }

    pub(in crate::runtime) async fn project_exchange(
        &self,
        operation: sodashitsu_protocol::pane_invocation::Operation,
        body: Option<&[u8]>,
    ) -> (sodashitsu_protocol::pane_invocation::Reply, Vec<u8>) {
        use sodashitsu_protocol::pane_invocation::{Capability, Reply, Request};
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
        let mut request = Request::status(self.target, Capability::new(*self.capability.bytes()));
        let timeout = if matches!(
            &operation,
            sodashitsu_protocol::pane_invocation::Operation::ProjectEditSave
                | sodashitsu_protocol::pane_invocation::Operation::ProjectMemoryWrite
        ) {
            sodashitsu_protocol::pane_invocation::project_read::EXCHANGE_TIMEOUT
                + Duration::from_secs(1)
        } else {
            WAIT
        };
        request.operation = operation;
        tokio::time::timeout(timeout, async {
            let socket = tokio::net::UnixStream::connect_addr(&self.socket)
                .await
                .unwrap();
            let (read, mut write) = socket.into_split();
            let mut reader = BufReader::new(read);
            write.write_all(&request.encode()).await.unwrap();
            let mut line = Vec::new();
            reader.read_until(b'\n', &mut line).await.unwrap();
            let ack = Reply::parse(&line).unwrap();
            if let (Reply::Running(_), Some(body)) = (ack, body) {
                write.write_all(body).await.unwrap();
            }
            let mut result = Vec::new();
            reader.read_to_end(&mut result).await.unwrap();
            (ack, result)
        })
        .await
        .unwrap()
    }

    pub(in crate::runtime) async fn send(&self, event: sodashitsu_protocol::agent_report::Event) {
        use sodashitsu_protocol::pane_invocation::{Operation, Reply};
        assert_eq!(
            self.invoke(Operation::AgentReport(event)).await,
            Reply::ReportAccepted(self.target)
        );
    }

    pub(in crate::runtime) async fn invoke(
        &self,
        operation: sodashitsu_protocol::pane_invocation::Operation,
    ) -> sodashitsu_protocol::pane_invocation::Reply {
        use sodashitsu_protocol::pane_invocation::{Capability, Reply, Request};
        let capability = Capability::new(*self.capability.bytes());
        let mut request = Request::status(self.target, capability);
        request.operation = operation;
        let mut stream = tokio::net::UnixStream::connect_addr(&self.socket)
            .await
            .unwrap();
        stream.write_all(&request.encode()).await.unwrap();
        let mut response = Vec::new();
        tokio::time::timeout(WAIT, stream.take(2048).read_to_end(&mut response))
            .await
            .unwrap()
            .unwrap();
        Reply::parse(&response).unwrap()
    }
}

pub(in crate::runtime) async fn prompt_reporter(
    fixture: &AgentHttpFixture,
    pane: Uuid,
    run: Uuid,
) -> PromptReporter {
    use crate::runtime::panes::Operation as PaneOperation;
    let info = fixture
        .server
        .shared
        .panes
        .call(fixture.secret(), PaneOperation::Status(pane))
        .await
        .unwrap();
    prompt_reporter_for_pid(info["pid"].as_u64().unwrap(), pane, run).await
}

pub(in crate::runtime) async fn prompt_reporter_for_pid(
    pid: u64,
    pane: Uuid,
    run: Uuid,
) -> PromptReporter {
    use sodashitsu_protocol::pane_invocation::{self, Capability, Target};
    use std::os::{linux::net::SocketAddrExt, unix::net::SocketAddr};

    let env = tokio::time::timeout(WAIT, async {
        loop {
            let raw = fs::read(format!("/proc/{pid}/environ")).unwrap();
            if raw
                .split(|byte| *byte == 0)
                .any(|entry| entry.starts_with(b"SODA_PANE_CAPABILITY="))
            {
                return raw;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let environment = |name| {
        let prefix = format!("{name}=");
        env.split(|byte| *byte == 0)
            .find_map(|entry| entry.strip_prefix(prefix.as_bytes()))
            .and_then(|value| std::str::from_utf8(value).ok())
            .unwrap()
    };
    PromptReporter {
        socket: SocketAddr::from_abstract_name(environment(pane_invocation::SOCKET_ENV))
            .unwrap()
            .into(),
        target: Target {
            pane_id: pane,
            run_id: run,
        },
        capability: Capability::parse(environment(pane_invocation::CAPABILITY_ENV)).unwrap(),
    }
}
