//! Keep a single approval response tied to the current authenticated local socket.
use super::{Authenticated, Failure, Reply, Shared};
use sodashitsu_protocol::pane_invocation::Operation;
use sodashitsu_pty::InputGate;
use std::sync::Arc;
use tokio::io::{AsyncBufRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

struct ReplyGate(Arc<InputGate>);

impl Drop for ReplyGate {
    fn drop(&mut self) {
        self.0.revoke();
    }
}

pub(super) async fn serve(
    shared: Arc<Shared>,
    mut reader: impl AsyncBufRead + Unpin,
    mut outbound: impl AsyncWrite + Unpin,
    authenticated: Authenticated,
) {
    let deadline = authenticated.deadline();
    let Operation::ApprovalReply(request) = authenticated.request().operation else {
        return;
    };
    let mut status = shared.clients.subscribe();
    let gate = ReplyGate(Arc::new(InputGate::default()));
    let result = if shared.actor.is_some() {
        Err(Failure::Unauthorized)
    } else {
        tokio::select! { biased;
            _ = status.changed() => return,
            _ = reader.read_u8() => return,
            result = tokio::time::timeout_at(
                deadline,
                shared.panes.reply_to_local_approval(authenticated, gate.0.clone()),
            ) => result.unwrap_or(Err(Failure::OutcomeUnknown)),
        }
    };
    drop(gate);
    let bytes = match result {
        Ok(outcome) => outcome.encode(request),
        Err(reason) => Reply::Rejected(reason).encode(),
    };
    let _ = tokio::time::timeout_at(deadline, outbound.write_all(&bytes)).await;
}
