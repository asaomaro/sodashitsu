use super::{
    Authenticated, DEADLINE, Failure, OwnedSemaphorePermit, Reply, Semaphore, Shared, Status,
    read_line,
};
use crate::runtime::{
    Error,
    displays::{
        Broker,
        pane_author::{WaitReply, display_failure},
    },
    panes::DisplayAuthor,
};
use serde_json::{Value, json};
use sodashitsu_display::{Command, Id, limits};
use sodashitsu_protocol::pane_invocation::display::{self, Operation, Version, Wait};
use std::{io::ErrorKind, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, BufReader},
    net::unix::{ReadHalf, WriteHalf},
    time::{Instant, timeout, timeout_at},
};

pub(super) async fn serve(
    shared: Arc<Shared>,
    mut reader: BufReader<ReadHalf<'_>>,
    mut outbound: WriteHalf<'_>,
    authenticated: Authenticated,
    operation: Operation,
    initial: OwnedSemaphorePermit,
    bodies: Arc<Semaphore>,
) {
    let deadline = authenticated.deadline;
    let target = authenticated.request.target;
    let mut shutdown = shared.clients.subscribe();
    let setup = async {
        let author = Arc::new(shared.panes.display_author(authenticated).await?);
        let permit = operation
            .needs_body()
            .then(|| bodies.try_acquire_owned().map_err(|_| Failure::Busy))
            .transpose()?;
        Ok::<_, Failure>((author, permit))
    };
    let setup = tokio::select! { biased;
        _ = shutdown.wait_for(|status| *status != Status::Running) => return,
        result = timeout_at(deadline, setup) => result.map_err(|_| Failure::Unavailable).and_then(|result| result),
    };
    let (author, body) = match setup {
        Ok(setup) => setup,
        Err(reason) => {
            reject(&mut outbound, reason).await;
            return;
        }
    };
    let has_body = body.is_some();
    let mut permit = Some(match body {
        Some(permit) => {
            drop(initial);
            permit
        }
        None => initial,
    });
    if has_body {
        let acknowledged = send_current(
            &outbound,
            &shared.displays,
            &author,
            &Reply::Running(target).encode(),
            deadline,
            None,
        )
        .await;
        if !acknowledged {
            return;
        }
    }
    let mut waiter = None;
    let exchange = async {
        let body = if has_body {
            let limit = match operation {
                Operation::Set => limits::REQUEST_BYTES,
                Operation::Send => display::SEND_LINE_BYTES,
                _ => display::SMALL_BODY_BYTES,
            };
            let line = tokio::select! { biased;
                _ = author.ended() => return Err(Failure::StalePane),
                result = timeout(DEADLINE, read_line(&mut reader, limit)) => {
                    result.map_err(|_| Failure::Unavailable)?.map_err(|_| Failure::InvalidRequest)?
                }
            };
            parse_body(operation, author.pane, &line, limit)?
        } else {
            let command = match operation {
                Operation::Features => Command::Features,
                Operation::List => Command::List(author.pane),
                _ => return Err(Failure::InvalidRequest),
            };
            Body::Command(command)
        };
        let value = match body {
            Body::Command(command) => shared.displays.pane_command(author.clone(), command)?,
            Body::Send(input, version) => shared.displays.pane_send(&author, input, version)?,
            Body::Wait(wait) => {
                waiter = Some(shared.displays.reserve_pane_wait(author.pane)?);
                drop(permit.take());
                return tokio::select! { biased;
                    _ = reader.read_u8() => Ok(None),
                    reply = shared.displays.pane_wait(&author, wait) => reply.map(Some),
                };
            }
        };
        Ok(Some(WaitReply {
            value,
            policy: None,
        }))
    };
    let result = tokio::select! { biased;
        _ = shutdown.wait_for(|status| *status != Status::Running) => return,
        result = exchange => result,
    };
    // Both classes retain their own permit until the response is written or cancelled.
    let _permits = (permit, waiter);
    tokio::select! { biased;
        _ = shutdown.wait_for(|status| *status != Status::Running) => {}
        _ = async {
            match result {
                Ok(Some(result)) => {
                    let reply = display::encode_result(result.value);
                    send_current(&outbound, &shared.displays, &author, &reply, Instant::now() + DEADLINE, result.policy).await;
                }
                Ok(None) => {}
                Err(reason) => reject(&mut outbound, reason).await,
            }
        } => {}
    }
}

async fn reject(outbound: &mut WriteHalf<'_>, reason: Failure) {
    let reply = Reply::Rejected(reason).encode();
    let _ = timeout(DEADLINE, outbound.write_all(&reply)).await;
}

async fn send_current(
    outbound: &WriteHalf<'_>,
    broker: &Broker,
    author: &DisplayAuthor,
    mut bytes: &[u8],
    deadline: Instant,
    policy: Option<Id>,
) -> bool {
    timeout_at(deadline, async {
        while !bytes.is_empty() {
            if outbound.writable().await.is_err() || Instant::now() >= deadline {
                return false;
            }
            // As with project replies, readiness alone proves neither scope nor liveness.
            let write = || {
                if Instant::now() >= deadline {
                    return Err(ErrorKind::TimedOut.into());
                }
                outbound.try_write(bytes)
            };
            match broker.publish_for_pane(author, policy, write) {
                Ok(Ok(written)) if written > 0 => bytes = &bytes[written..],
                Ok(Err(error)) if error.kind() == ErrorKind::WouldBlock => {}
                Err(Error::Busy | Error::Conflict) => {
                    tokio::time::sleep(Duration::from_millis(1)).await
                }
                _ => return false,
            }
        }
        true
    })
    .await
    .unwrap_or(false)
}

enum Body {
    Command(Command),
    Send(sodashitsu_display::Send, Version),
    Wait(Wait),
}

fn parse_body(operation: Operation, pane: Id, line: &[u8], limit: usize) -> Result<Body, Failure> {
    if operation == Operation::Wait {
        return Wait::parse(line)
            .map(Body::Wait)
            .ok_or(Failure::InvalidRequest);
    }
    let mut params: Value =
        display::parse_body(line, limit, limits::REQUEST_DEPTH, limits::REQUEST_NODES)
            .ok_or(Failure::InvalidRequest)?;
    let fields = params.as_object_mut().ok_or(Failure::InvalidRequest)?;
    if fields.contains_key("paneId") {
        return Err(Failure::InvalidRequest);
    }
    let version = if operation == Operation::Send {
        Some(Version::take(fields).ok_or(Failure::InvalidRequest)?)
    } else {
        None
    };
    fields.insert("paneId".into(), json!(pane));
    let command =
        Command::from_value(operation.header(), Some(&params)).map_err(display_failure)?;
    match (command, version) {
        (Command::Send(input), Some(version)) => Ok(Body::Send(input, version)),
        (command, None) => Ok(Body::Command(command)),
        _ => Err(Failure::InvalidRequest),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{http::AgentHttpFixture, pane_invocation::test_reporter::prompt_reporter};
    use sodashitsu_protocol::pane_invocation::{Capability, Operation as Header, Request};
    use tokio::{io::AsyncReadExt, net::UnixStream};

    #[test]
    fn pane_socket_set_shares_strict_placement_validation() {
        let pane = Id::new().unwrap();
        let valid =
            br#"{"name":"status","format":"text","kind":"band","edge":"bottom","content":"body"}"#;
        let frame = |body: &[u8]| [body, b"\n"].concat();
        let Body::Command(Command::Set(set)) =
            parse_body(Operation::Set, pane, &frame(valid), limits::REQUEST_BYTES).unwrap()
        else {
            panic!("expected set")
        };
        assert_eq!(set.edge(), Some(sodashitsu_display::Edge::Bottom));
        for invalid in [
            br#"{"name":"x","kind":"panel","format":"text","content":"x","edge":"top"}"#.as_slice(),
            br#"{"name":"x","kind":"panel","format":"text","content":"x","dock":null}"#.as_slice(),
        ] {
            assert!(
                parse_body(Operation::Set, pane, &frame(invalid), limits::REQUEST_BYTES).is_err()
            );
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn stopped_run_cannot_publish_its_already_prepared_socket_replies() {
        let fixture = AgentHttpFixture::new().await;
        let scope = prompt_reporter(&fixture, fixture.pane, fixture.run).await;
        let deadline = Instant::now() + DEADLINE;
        let request = Request {
            target: scope.target,
            capability: Capability::new(*scope.capability.bytes()),
            operation: Header::Display(Operation::List),
        };
        let shared = &fixture.server.shared;
        let author = Arc::new(
            shared
                .panes
                .display_author(Authenticated::for_test(request, deadline))
                .await
                .unwrap(),
        );
        let Body::Command(set) = parse_body(
            Operation::Set,
            author.pane,
            b"{\"name\":\"secret\",\"format\":\"text\",\"kind\":\"panel\",\"content\":\"body\"}\n",
            limits::REQUEST_BYTES,
        )
        .unwrap() else {
            panic!("expected set");
        };
        shared.displays.pane_command(author.clone(), set).unwrap();
        let list = shared
            .displays
            .pane_command(author.clone(), Command::List(author.pane))
            .unwrap();
        assert_eq!(list["displays"][0]["name"], "secret");
        let ack = Reply::Running(scope.target).encode();
        let response = display::encode_result(list);
        let (mut first, mut second) = UnixStream::pair().unwrap();
        let (_, out) = first.split();
        assert!(send_current(&out, &shared.displays, &author, &ack, deadline, None).await);
        let mut received = vec![0; ack.len()];
        second.read_exact(&mut received).await.unwrap();
        assert_eq!(received, ack);
        let (mut first, mut second) = UnixStream::pair().unwrap();
        let (_, out) = first.split();
        out.writable().await.unwrap();
        let secret = fixture.secret();
        let client = shared
            .clients
            .register(&shared.auth, secret.clone())
            .unwrap();
        let grant = client.grant(&shared.auth).unwrap();
        shared
            .panes
            .call(
                secret,
                crate::runtime::panes::Operation::Stop(fixture.pane, fixture.run, grant),
            )
            .await
            .unwrap();
        drop(client);
        assert!(
            !send_current(
                &out,
                &shared.displays,
                &author,
                &response,
                Instant::now() + DEADLINE,
                None,
            )
            .await
        );
        assert!(
            !send_current(
                &out,
                &shared.displays,
                &author,
                &ack,
                Instant::now() + DEADLINE,
                None,
            )
            .await
        );
        drop(first);
        let mut bytes = Vec::new();
        second.read_to_end(&mut bytes).await.unwrap();
        assert!(bytes.is_empty());
        fixture.finish().await;
    }
}
