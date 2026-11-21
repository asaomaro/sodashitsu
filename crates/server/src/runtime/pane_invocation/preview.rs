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
