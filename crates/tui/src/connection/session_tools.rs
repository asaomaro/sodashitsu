//! One bounded, normal-session socket for the lifetime of a tools window.
use super::{Endpoint, Error, OPEN_DEADLINE};
use serde_json::{Value, json};
use sodashitsu_management_client::{CallError, Method, Socket};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot},
    time::Instant,
};
use uuid::Uuid;

pub(crate) struct Request {
    pub method: Method,
    pub params: Value,
    pub reply: oneshot::Sender<Result<Value, CallError>>,
}

pub(crate) struct Connection {
    pub requests: mpsc::Sender<Request>,
    pub invalidated: Arc<AtomicBool>,
    pub changed: mpsc::Receiver<()>,
    pub subscription: Uuid,
}

impl Endpoint {
    pub(crate) async fn connect_session_tools(
        self,
        session: &str,
        location: Value,
    ) -> Result<(Connection, Value), Error> {
        let ws = self.open_socket(session).await?;
        let mut socket = Socket::from_websocket(ws, Instant::now() + OPEN_DEADLINE)
            .await
            .map_err(|_| Error::Transport)?;
        let subscription = Uuid::new_v4();
        let (changed_tx, changed) = mpsc::channel(1);
        let invalidated = Arc::new(AtomicBool::new(false));
        let flag = invalidated.clone();
        let wake = changed_tx.clone();
        socket.observe_tools_source(move |_id| {
            // A dedicated socket owns only this subscription. Any source notice
            // invalidates its authority, even if the peer sent an unexpected ID.
            flag.store(true, Ordering::SeqCst);
            let _ = changed_tx.try_send(());
        });
        let mut params = location;
        params["subscription_id"] = json!(subscription);
        let watch = socket
            .call(
                Method::AgentSessionToolsWatch,
                params,
                Instant::now() + Duration::from_secs(5),
            )
            .await
            .map_err(|_| Error::Transport)?;
        let (requests, mut rx) = mpsc::channel::<Request>(1);
        let closed = invalidated.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    request = rx.recv() => {
                        let Some(request) = request else { break };
                        let response = socket.call(request.method, request.params, Instant::now() + Duration::from_secs(8)).await;
                        let broken = matches!(response, Err(CallError::Transport | CallError::InvalidReply));
                        let _ = request.reply.send(response);
                        if broken { break; }
                    }
                    event = socket.next_tools_source() => if event.is_err() { break; },
                }
            }
            closed.store(true, Ordering::SeqCst);
            let _ = wake.try_send(());
        });
        Ok((
            Connection {
                requests,
                invalidated,
                changed,
                subscription,
            },
            watch,
        ))
    }
}
