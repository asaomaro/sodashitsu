use super::*;
use crate::runtime::{Error, questions::Opened};
use sodashitsu_protocol::pane_question::{Cancellation, OPEN_LINE_BYTES, Open, Outcome};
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
        let (timeout, form, sources) = open.into_parts();
        if !sources.views.is_empty() {
            return Err(Failure::InvalidRequest);
        }
        Ok::<_, Failure>((author, Arc::new(permit), timeout, form, sources))
    };
    let setup = tokio::select! { biased;
        _ = shutdown.wait_for(|status| *status != Status::Running) => return,
        setup = tokio::time::timeout_at(deadline, setup) => setup,
    };
    let (author, permit, timeout, form, sources) = match setup {
        Ok(Ok(setup)) => setup,
        Ok(Err(reason)) => {
            send(&mut outbound, &Reply::Rejected(reason).encode()).await;
            return;
        }
        Err(_) => return,
    };
    let question_deadline = tokio::time::Instant::now() + Duration::from_millis(timeout);
    let broker = &shared.questions;
    let opened = if sources.is_empty() {
        broker.open(author, question_deadline, form, None)
    } else {
        match broker.preflight(&author) {
            Ok(None) => {
                let stopped = async {
                    let _ = shutdown.wait_for(|status| *status != Status::Running).await;
                };
                let prepared = tokio::select! { biased;
                    _ = reader.read_u8() => return,
                    _ = stopped => {
                        finish(&mut outbound, Ok(Outcome::Cancelled { reason: Cancellation::ServerStopping })).await;
                        return;
                    }
                    _ = author.ended() => {
                        finish(&mut outbound, Ok(Outcome::Cancelled { reason: Cancellation::PaneEnded })).await;
                        return;
                    }
                    _ = tokio::time::sleep_until(question_deadline) => {
                        finish(&mut outbound, Ok(Outcome::Timeout {})).await;
                        return;
                    }
                    result = broker.media.prepare(sources, question_deadline, permit.clone()) => result,
                };
                match prepared {
                    Ok(prepared) => broker.open(author, question_deadline, form, Some(prepared)),
                    Err(Error::Closed) if tokio::time::Instant::now() >= question_deadline => {
                        Ok(Opened::Immediate(Outcome::Timeout {}))
                    }
                    Err(error) => Err(error),
                }
            }
            Ok(Some(immediate)) => Ok(Opened::Immediate(immediate)),
            Err(error) => Err(error),
        }
    };
    let outcome = match opened.map_err(failure) {
        Ok(Opened::Immediate(outcome)) => Ok(outcome),
        Ok(Opened::Pending(pending)) => tokio::select! { biased;
            _ = reader.read_u8() => return,
            outcome = pending.wait() => outcome.map_err(failure),
        },
        Err(error) => Err(error),
    };
    finish(&mut outbound, outcome).await;
    drop(permit);
}

async fn finish(outbound: &mut WriteHalf<'_>, outcome: std::result::Result<Outcome, Failure>) {
    let reply = outcome
        .and_then(|outcome| outcome.encode().map_err(|_| Failure::Unavailable))
        .unwrap_or_else(|error| Reply::Rejected(error).encode());
    send(outbound, &reply).await;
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
