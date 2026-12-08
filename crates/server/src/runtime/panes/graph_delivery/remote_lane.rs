//! One delivery on one immutable graph-agent mux channel. No mutation replay.
use super::remote_pair::RemoteScope;
use crate::runtime::bridge::mux::{PhysicalWrite, SendFence};
use crate::runtime::machines::link;
use sodashitsu_machines::control::{ChannelKind, GRAPH_AGENT_CAPABILITY, Role};
use sodashitsu_protocol::graph_agent::{FRAME_BYTES, Failure, Request, Response};
use std::{sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::oneshot,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime::panes) enum Receipt {
    Written,
    Unwritten,
    Partial,
    Unknown,
}

/// The task owns the request and receipt even when its caller drops the receiver.
/// A second delivery always creates a new channel and fence.
pub(in crate::runtime::panes) fn submit(
    link: link::Handle,
    proof: Arc<RemoteScope>,
    request_id: u64,
    text: String,
) -> oneshot::Receiver<Receipt> {
    let (reply, receive) = oneshot::channel();
    tokio::spawn(async move {
        let receipt = deliver(link, proof, request_id, text).await;
        let _ = reply.send(receipt);
    });
    receive
}

async fn deliver(
    link: link::Handle,
    proof: Arc<RemoteScope>,
    request_id: u64,
    text: String,
) -> Receipt {
    if !proof.destination().matches_link(&link)
        || !link
            .info()
            .capabilities
            .iter()
            .any(|cap| cap == GRAPH_AGENT_CAPABILITY)
        || proof.write_if_current(|| ()).is_none()
    {
        return Receipt::Unwritten;
    }
    let request = Request::Deliver {
        request_id,
        run: proof.destination().run(),
        text,
    };
    let Ok(bytes) = serde_json::to_vec(&request) else {
        return Receipt::Unwritten;
    };
    if bytes.len() > FRAME_BYTES || Request::parse(&bytes).is_err() {
        return Receipt::Unwritten;
    }
    let Ok(Ok(ready)) =
        tokio::time::timeout(Duration::from_secs(5), link.realm(Role::GraphAgent)).await
    else {
        return Receipt::Unwritten;
    };
    let realm = ready.realm;
    let result = tokio::time::timeout(Duration::from_secs(5), async {
        let mut stream = link
            .open(realm, ChannelKind::GraphAgent)
            .await
            .map_err(|_| ())?;
        let check = proof.clone();
        let physical = proof.clone();
        let fence = Arc::new(SendFence {
            #[cfg(test)]
            after_data_check: None,
            check: Box::new(move || check.write_if_current(|| ()).is_some()),
            run_gate: None,
            physical_write: Some(PhysicalWrite {
                deadline: None,
                authorize: Box::new(move |poll| physical.write_if_current(poll)),
            }),
        });
        stream.install_send_fence(&fence).map_err(|_| ())?;
        // Failure after attempting publication is conservatively unknown; even
        // a partially forwarded request must never be replayed.
        stream
            .write_all(&(bytes.len() as u32).to_be_bytes())
            .await
            .map_err(|_| ())?;
        stream.write_all(&bytes).await.map_err(|_| ())?;
        stream.flush().await.map_err(|_| ())?;
        let n = stream.read_u32().await.map_err(|_| ())? as usize;
        if n == 0 || n > FRAME_BYTES {
            return Err(());
        }
        let mut body = vec![0; n];
        stream.read_exact(&mut body).await.map_err(|_| ())?;
        let response = Response::parse(&body).map_err(|_| ())?;
        let receipt = match response {
            Response::Written { request_id: actual } if actual == request_id => Receipt::Written,
            Response::Error {
                request_id: actual,
                failure:
                    Failure::Unavailable
                    | Failure::Missing
                    | Failure::Changed
                    | Failure::Busy
                    | Failure::Rejected,
            } if actual == request_id => Receipt::Unwritten,
            Response::Error {
                request_id: actual,
                failure: Failure::Partial,
            } if actual == request_id => Receipt::Partial,
            _ => Receipt::Unknown,
        };
        Ok::<Receipt, ()>(receipt)
    })
    .await;
    // Cleanup is owned by this task, even if the initiating UI disappeared.
    let _ = link.close_realm(realm).await;
    match result {
        Ok(Ok(receipt)) => receipt,
        _ => Receipt::Unknown,
    }
}

/// One bounded read-only source tail, separately fenced and never replayed.
pub(super) async fn tail(
    link: link::Handle,
    proof: Arc<RemoteScope>,
    request_id: u64,
    cause: sodashitsu_protocol::graph_agent::Cause,
    lines: u16,
) -> crate::runtime::Result<Vec<String>> {
    use crate::runtime::Error;
    let _permit = tokio::time::timeout(
        Duration::from_secs(5),
        proof.source().tail_lock().acquire_owned(),
    )
    .await
    .map_err(|_| Error::Unavailable)?
    .map_err(|_| Error::Closed)?;
    if !proof.source().matches_link(&link) || proof.with_current(|| ()).is_none() {
        return Err(Error::Conflict);
    }
    let run = proof.source().run();
    let request = Request::Tail {
        request_id,
        run,
        cause,
        lines,
    };
    let bytes = serde_json::to_vec(&request).map_err(|_| Error::Internal)?;
    if Request::parse(&bytes).is_err() {
        return Err(Error::InvalidInput);
    }
    let ready = tokio::time::timeout(Duration::from_secs(5), link.realm(Role::GraphAgent))
        .await
        .map_err(|_| Error::Unavailable)??;
    let realm = ready.realm;
    let result = tokio::time::timeout(Duration::from_secs(5), async {
        let mut stream = link.open(realm, ChannelKind::GraphAgent).await?;
        let check = proof.clone();
        let physical = proof.clone();
        let fence = Arc::new(SendFence {
            #[cfg(test)]
            after_data_check: None,
            check: Box::new(move || check.with_current(|| ()).is_some()),
            run_gate: None,
            physical_write: Some(PhysicalWrite {
                deadline: None,
                authorize: Box::new(move |poll| physical.with_current(poll)),
            }),
        });
        stream.install_send_fence(&fence)?;
        stream
            .write_all(&(bytes.len() as u32).to_be_bytes())
            .await
            .map_err(|_| Error::Closed)?;
        stream.write_all(&bytes).await.map_err(|_| Error::Closed)?;
        stream.flush().await.map_err(|_| Error::Closed)?;
        let n = stream.read_u32().await.map_err(|_| Error::Closed)? as usize;
        if n == 0 || n > FRAME_BYTES {
            return Err(Error::InvalidInput);
        }
        let mut body = vec![0; n];
        stream
            .read_exact(&mut body)
            .await
            .map_err(|_| Error::Closed)?;
        match Response::parse(&body).map_err(|_| Error::InvalidInput)? {
            Response::Tail {
                request_id: actual,
                run: found,
                cause: actual_cause,
                text,
            } if actual == request_id
                && found.workspace_id == run.workspace_id
                && found.tab_id == run.tab_id
                && found.pane_id == run.pane_id
                && found.run_id == run.run_id
                && found.agent_id == run.agent_id
                && actual_cause == cause
                && proof.accept_tail(cause) =>
            {
                Ok(text.split('\n').map(str::to_owned).collect())
            }
            _ => Err(Error::Conflict),
        }
    })
    .await
    .map_err(|_| Error::Unavailable)
    .and_then(|result| result);
    let _ = link.close_realm(realm).await;
    result
}

pub(in crate::runtime::panes) fn submit_tail(
    link: link::Handle,
    proof: Arc<RemoteScope>,
    request_id: u64,
    cause: sodashitsu_protocol::graph_agent::Cause,
    lines: u16,
) -> oneshot::Receiver<crate::runtime::Result<Vec<String>>> {
    let (reply, receive) = oneshot::channel();
    tokio::spawn(async move {
        let result = tail(link, proof, request_id, cause, lines).await;
        let _ = reply.send(result);
    });
    receive
}
