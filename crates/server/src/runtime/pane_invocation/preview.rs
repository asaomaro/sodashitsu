use super::{Authenticated, Failure, OwnedSemaphorePermit, Reply, Shared, Status};
use sodashitsu_protocol::web_preview;
use std::{io::ErrorKind, sync::Arc};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, BufReader},
    net::unix::{ReadHalf, WriteHalf},
    time::{Instant, timeout_at},
};

pub(super) async fn serve(
    shared: Arc<Shared>,
    mut reader: BufReader<ReadHalf<'_>>,
    mut outbound: WriteHalf<'_>,
    authenticated: Authenticated,
    _socket: OwnedSemaphorePermit,
) {
    let deadline = authenticated.deadline;
    let target = authenticated.request.target;
    let mut status = shared.clients.subscribe();
    let exchange = async {
        let pending = tokio::select! { biased;
            _ = reader.read_u8() => return,
            result = shared.panes.preview_invocation(authenticated) => result,
        };
        let pending = match pending {
            Ok(pending) => pending,
            Err(reason) => {
                let _ = outbound.write_all(&Reply::Rejected(reason).encode()).await;
                return;
            }
        };
        let Ok(bytes) = web_preview::encode_pane_reply(target, pending.result) else {
            let _ = outbound
                .write_all(&Reply::Rejected(Failure::Unavailable).encode())
                .await;
            return;
        };
        #[cfg(test)]
        shared
            .panes
            .pause_preview(
                crate::runtime::panes::PreviewTestPoint::BeforePublication,
                None,
                None,
                None,
            )
            .await;
        let mut remaining = bytes.as_slice();
        while !remaining.is_empty() {
            if outbound.writable().await.is_err() {
                return;
            }
            let sent = shared.clients.while_running(|| {
                Some(pending.run.while_current(|| {
                    if Instant::now() >= deadline {
                        return Err(ErrorKind::TimedOut.into());
                    }
                    outbound.try_write(remaining)
                }))
            });
            match sent {
                Some(Some(Ok(written))) if written > 0 => remaining = &remaining[written..],
                Some(Some(Err(error))) if error.kind() == ErrorKind::WouldBlock => {}
                Some(None) if remaining.len() == bytes.len() && Instant::now() < deadline => {
                    let _ = outbound
                        .write_all(&Reply::Rejected(Failure::StalePane).encode())
                        .await;
                    return;
                }
                _ => return,
            }
        }
    };
    tokio::select! { biased;
        _ = status.wait_for(|value| *value != Status::Running) => {}
        _ = timeout_at(deadline, exchange) => {}
    }
}

const OPEN_CONNECTION_BUDGET: std::time::Duration = std::time::Duration::from_secs(29);

#[derive(Default)]
struct OpenConnection(Arc<crate::runtime::lifecycle::RunSendGate>);

impl Drop for OpenConnection {
    fn drop(&mut self) {
        self.0.close();
    }
}

async fn write_before(outbound: &WriteHalf<'_>, mut bytes: &[u8], deadline: Instant) {
    let write = async {
        while !bytes.is_empty() {
            if outbound.writable().await.is_err() || Instant::now() >= deadline {
                return;
            }
            match outbound.try_write(bytes) {
                Ok(written) if written > 0 => bytes = &bytes[written..],
                Err(error) if error.kind() == ErrorKind::WouldBlock => {}
                _ => return,
            }
        }
    };
    let _ = timeout_at(deadline, write).await;
}

pub(super) async fn serve_open(
    shared: Arc<Shared>,
    mut reader: BufReader<ReadHalf<'_>>,
    outbound: WriteHalf<'_>,
    authenticated: Authenticated,
    initial: OwnedSemaphorePermit,
    waiting_slots: Arc<tokio::sync::Semaphore>,
) {
    let admission_deadline = authenticated.deadline();
    let target = authenticated.request.target;
    let Ok(_waiting) = waiting_slots.try_acquire_owned() else {
        let bytes = Reply::Rejected(Failure::Busy).encode();
        write_before(&outbound, &bytes, admission_deadline).await;
        return;
    };
    drop(initial);
    let caller = OpenConnection::default();
    let deadline = admission_deadline + OPEN_CONNECTION_BUDGET - super::DEADLINE;
    let mut status = shared.clients.subscribe();
    let exchange = async {
        let reservation = timeout_at(
            admission_deadline,
            shared
                .panes
                .preview_open_invocation(authenticated, caller.0.clone()),
        )
        .await;
        let outcome = match reservation {
            Ok(Ok(Ok(pending))) => {
                #[cfg(test)]
                {
                    use crate::runtime::panes::{
                        PreviewEvidence, PreviewPaneClosePause, PreviewTestPoint,
                    };
                    let point = PreviewTestPoint::BeforePaneOpenWait;
                    if shared.panes.preview_fixture_pending(point) {
                        let (reached, resume) = pending.pause_view_close();
                        shared
                            .panes
                            .pause_preview(
                                point,
                                Some(&caller.0),
                                None,
                                Some(PreviewEvidence::PaneClose(PreviewPaneClosePause {
                                    reached,
                                    resume,
                                })),
                            )
                            .await;
                    }
                }
                pending.wait().await
            }
            Ok(Ok(Err(failure))) => Err(failure),
            Ok(Err(failure)) => {
                write_before(&outbound, &Reply::Rejected(failure).encode(), deadline).await;
                return;
            }
            Err(_) => {
                write_before(
                    &outbound,
                    &Reply::Rejected(Failure::Unavailable).encode(),
                    deadline,
                )
                .await;
                return;
            }
        };
        let receipt = match outcome {
            Ok(receipt) => receipt,
            Err(failure) => {
                if let Ok(bytes) = web_preview::encode_pane_reply(target, Err(failure)) {
                    write_before(&outbound, &bytes, deadline).await;
                }
                return;
            }
        };
        let Ok(bytes) = web_preview::encode_pane_reply(
            target,
            Ok(web_preview::Reply::ViewOpened(receipt.opened)),
        ) else {
            return;
        };
        #[cfg(test)]
        shared
            .panes
            .pause_preview(
                crate::runtime::panes::PreviewTestPoint::BeforePaneOpenPublication,
                Some(&caller.0),
                None,
                None,
            )
            .await;
        #[cfg(test)]
        let split_at = shared
            .panes
            .preview_fixture_pending(crate::runtime::panes::PreviewTestPoint::AfterPaneOpenPrefix)
            .then_some(bytes.len() / 2);
        let mut remaining = bytes.as_slice();
        let write = async {
            while !remaining.is_empty() {
                if outbound.writable().await.is_err() {
                    return;
                }
                #[cfg(not(test))]
                let chunk = remaining;
                #[cfg(test)]
                let chunk = match split_at {
                    Some(prefix) if bytes.len() - remaining.len() < prefix => {
                        &remaining[..prefix - (bytes.len() - remaining.len())]
                    }
                    _ => remaining,
                };
                match receipt.publish(|| {
                    if Instant::now() >= deadline {
                        return Err(ErrorKind::TimedOut.into());
                    }
                    outbound.try_write(chunk)
                }) {
                    Ok(Ok(written)) if written > 0 => {
                        remaining = &remaining[written..];
                        #[cfg(test)]
                        if split_at == Some(bytes.len() - remaining.len()) {
                            shared
                                .panes
                                .pause_preview(
                                    crate::runtime::panes::PreviewTestPoint::AfterPaneOpenPrefix,
                                    None,
                                    None,
                                    None,
                                )
                                .await;
                        }
                    }
                    Ok(Err(error)) if error.kind() == ErrorKind::WouldBlock => {}
                    _ => return,
                }
            }
        };
        let _ = timeout_at(receipt.deadline().into(), write).await;
    };
    tokio::select! { biased;
        _ = reader.read_u8() => {}
        _ = status.wait_for(|value| *value != Status::Running) => {}
        _ = timeout_at(deadline, exchange) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::UnixStream;

    #[tokio::test(start_paused = true)]
    async fn a_writable_unix_socket_does_not_publish_a_rejection_at_the_deadline() {
        let (mut server, mut client) = UnixStream::pair().unwrap();
        let (_, outbound) = server.split();
        outbound.writable().await.unwrap();
        let deadline = Instant::now() + OPEN_CONNECTION_BUDGET;
        tokio::time::advance(OPEN_CONNECTION_BUDGET).await;
        assert_eq!(Instant::now(), deadline);
        let rejected = Reply::Rejected(Failure::Unavailable).encode();
        write_before(&outbound, &rejected, deadline).await;
        drop(server);
        let mut received = Vec::new();
        client.read_to_end(&mut received).await.unwrap();
        assert!(
            received.is_empty(),
            "rejection was published at the deadline"
        );
    }
}
