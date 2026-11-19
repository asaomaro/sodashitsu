use super::*;
use crate::runtime::{Error, questions::Opened};
use sodashitsu_protocol::pane_question::{OPEN_LINE_BYTES, Open};
use tokio::net::unix::{ReadHalf, WriteHalf};
use tokio::sync::OwnedSemaphorePermit;

pub(super) async fn serve(
    shared: Arc<Shared>,
    mut reader: BufReader<ReadHalf<'_>>,
    mut outbound: WriteHalf<'_>,
    authenticated: Authenticated,
    initial: OwnedSemaphorePermit,
) {
    let deadline = authenticated.deadline;
    let mut shutdown = shared.clients.subscribe();
    let setup = async {
        let author = shared.panes.question_author(authenticated).await?;
        let permit = shared.questions.reserve_socket(&author).map_err(failure)?;
        drop(initial);
        let line = tokio::select! { biased;
            _ = author.ended() => return Err(Failure::StalePane),
            line = read_line(&mut reader, OPEN_LINE_BYTES) =>
                line.map_err(|_| Failure::InvalidRequest)?,
        };
        let open = Open::parse(&line).map_err(|_| Failure::InvalidRequest)?;
        let (timeout, form) = open.into_parts();
        let opened = shared
            .questions
            .open(author, Duration::from_millis(timeout), form)
            .map_err(failure)?;
        Ok::<_, Failure>((opened, permit))
    };
    let setup = tokio::select! { biased;
        _ = shutdown.wait_for(|status| *status != Status::Running) => return,
        setup = tokio::time::timeout_at(deadline, setup) => setup,
    };
    let (opened, _permit) = match setup {
        Ok(Ok(setup)) => setup,
        Ok(Err(reason)) => {
            send(&mut outbound, &Reply::Rejected(reason).encode()).await;
            return;
        }
        Err(_) => return,
    };
    let outcome = match opened {
        Opened::Immediate(outcome) => Ok(outcome),
        Opened::Pending(pending) => tokio::select! { biased;
            _ = reader.read_u8() => return,
            outcome = pending.wait() => outcome.map_err(failure),
        },
    };
    let reply = outcome
        .and_then(|outcome| outcome.encode().map_err(|_| Failure::Unavailable))
        .unwrap_or_else(|error| Reply::Rejected(error).encode());
    send(&mut outbound, &reply).await;
}

async fn send(outbound: &mut WriteHalf<'_>, reply: &[u8]) {
    let _ = tokio::time::timeout(DEADLINE, outbound.write_all(reply)).await;
}

fn failure(error: Error) -> Failure {
    match error {
        Error::InvalidInput => Failure::InvalidRequest,
        Error::Busy => Failure::Busy,
        Error::Unauthorized => Failure::Unauthorized,
        Error::NotFound => Failure::StalePane,
        _ => Failure::Unavailable,
    }
}
