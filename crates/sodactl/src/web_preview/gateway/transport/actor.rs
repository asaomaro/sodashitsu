use super::*;
use sodashitsu_protocol::{
    MANAGEMENT_REQUESTS_PER_SECOND, web_preview::preparations::MAX_REQUESTS,
};
use tokio::{
    sync::{Semaphore, watch},
    time::sleep_until,
};

const CONTROL_QUEUE: usize = 32;
const DATA_QUEUE: usize = 64;
const CANCEL_SLOTS: usize = MAX_REQUESTS * super::super::APP_LIMIT;
const RPC_LIMIT: Duration = Duration::from_secs(5);
const CONTROL_INTERVAL: Duration =
    Duration::from_nanos(1_000_000_000 / MANAGEMENT_REQUESTS_PER_SECOND as u64);
const DATA_MIN_INTERVAL: Duration =
    Duration::from_nanos(1_000_000_000 / http::PARTS_PER_SECOND as u64);

#[derive(Clone)]
pub(in crate::web_preview) struct Control {
    priority: mpsc::Sender<Pending>,
    data: mpsc::Sender<Pending>,
    cancellation: mpsc::Sender<Cancel>,
    stop: watch::Sender<bool>,
    data_slots: Arc<Semaphore>,
}

struct Pending {
    operation: Operation,
    reply: Option<oneshot::Sender<Result<Answer, CallError>>>,
    _data_slot: Option<OwnedSemaphorePermit>,
    start_by: Option<Instant>,
}

enum Operation {
    Helper(Method, Value),
    Begin(Kind, Value, mpsc::OwnedPermit<Cancel>),
    HttpRead(Uuid),
    HttpWrite(Uuid, String, bool),
    SocketRead(Uuid),
    SocketWrite(Uuid, String, bool),
    Cancel(Kind, Uuid),
}

struct Answer {
    value: Value,
    opened: Option<Stream>,
}

pub(super) struct Stream {
    id: Uuid,
    kind: Kind,
    cancellation: Option<mpsc::OwnedPermit<Cancel>>,
    control: Control,
}

struct Cancel {
    kind: Kind,
    stream_id: Uuid,
}

impl Control {
    pub(in crate::web_preview) fn start(
        socket: Socket,
    ) -> (Self, tokio::task::JoinHandle<Result<(), CallError>>) {
        let (priority, commands) = mpsc::channel(CONTROL_QUEUE);
        let (data, transfer) = mpsc::channel(DATA_QUEUE);
        let (cancellation, cancelling) = mpsc::channel(CANCEL_SLOTS);
        let (stop, stopped) = watch::channel(false);
        let control = Self {
            priority,
            data,
            cancellation,
            stop,
            data_slots: Arc::new(Semaphore::new(DATA_QUEUE)),
        };
        let task = tokio::spawn(drive(
            socket,
            commands,
            transfer,
            cancelling,
            stopped,
            control.clone(),
        ));
        (control, task)
    }

    pub(in crate::web_preview) async fn call(
        &self,
        method: Method,
        params: Value,
    ) -> Result<Value, CallError> {
        Ok(self
            .call_on(Operation::Helper(method, params), &self.priority)
            .await?
            .value)
    }

    pub(super) async fn begin(
        &self,
        kind: Kind,
        params: Value,
        start_by: Option<Instant>,
    ) -> Result<(Stream, Option<String>), CallError> {
        let cancellation = self
            .cancellation
            .clone()
            .try_reserve_owned()
            .map_err(send_error)?;
        let Answer { mut value, opened } = self
            .submit(
                Operation::Begin(kind, params, cancellation),
                &self.data,
                start_by,
            )
            .await?;
        let stream = opened.ok_or_else(invalid)?;
        let protocol = match kind {
            Kind::Http => None,
            Kind::WebSocket => Some(
                value
                    .get_mut("protocol")
                    .and_then(|value| value.take().as_str().map(str::to_owned))
                    .ok_or_else(invalid)?,
            ),
        };
        Ok((stream, protocol))
    }

    async fn call_on(
        &self,
        operation: Operation,
        channel: &mpsc::Sender<Pending>,
    ) -> Result<Answer, CallError> {
        self.submit(operation, channel, None).await
    }

    async fn submit(
        &self,
        operation: Operation,
        channel: &mpsc::Sender<Pending>,
        start_by: Option<Instant>,
    ) -> Result<Answer, CallError> {
        let (reply, result) = oneshot::channel();
        let data_slot = if matches!(operation, Operation::Helper(..) | Operation::Cancel(..)) {
            None
        } else {
            Some(
                self.data_slots
                    .clone()
                    .try_acquire_owned()
                    .map_err(|_| CallError::Rejected("capacity".into()))?,
            )
        };
        let pending = Pending {
            operation,
            reply: Some(reply),
            _data_slot: data_slot,
            start_by,
        };
        channel.try_send(pending).map_err(send_error)?;
        result.await.map_err(|_| CallError::Transport)?
    }

    pub(in crate::web_preview) fn stop(&self) {
        self.stop.send_replace(true);
    }
}

fn send_error<T>(error: mpsc::error::TrySendError<T>) -> CallError {
    match error {
        mpsc::error::TrySendError::Full(_) => CallError::Rejected("capacity".into()),
        mpsc::error::TrySendError::Closed(_) => CallError::Transport,
    }
}

impl Stream {
    pub(super) async fn read(&self) -> Result<serde_json::Map<String, Value>, CallError> {
        let op = match self.kind {
            Kind::Http => Operation::HttpRead(self.id),
            Kind::WebSocket => Operation::SocketRead(self.id),
        };
        let Answer { value, .. } = self.control.call_on(op, &self.control.data).await?;
        let Value::Object(fields) = value else {
            return Err(invalid());
        };
        Ok(fields)
    }

    pub(super) async fn write_http(&self, bytes: &[u8], end: bool) -> Result<(), CallError> {
        let op = Operation::HttpWrite(self.id, STANDARD.encode(bytes), end);
        self.write(op).await
    }

    pub(super) async fn write_socket(&self, bytes: &[u8], binary: bool) -> Result<(), CallError> {
        let op = Operation::SocketWrite(self.id, STANDARD.encode(bytes), binary);
        self.write(op).await
    }

    async fn write(&self, operation: Operation) -> Result<(), CallError> {
        let Answer { value, .. } = self.control.call_on(operation, &self.control.data).await?;
        if value != json!({ "written": true }) {
            return Err(invalid());
        }
        Ok(())
    }

    pub(super) fn finish(&mut self) {
        self.cancellation.take();
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        if let Some(permit) = self.cancellation.take() {
            // Every begin holds space before going to the server. Dropping even
            // many streams together cannot consume the helper's control queue.
            permit.send(Cancel {
                kind: self.kind,
                stream_id: self.id,
            });
        }
    }
}

impl Operation {
    fn wire(&self) -> (Method, Value) {
        use app_socket::Method as Ws;
        use http::Method as Http;
        match self {
            Self::Helper(method, params) => (*method, params.clone()),
            Self::Begin(Kind::Http, params, _) => {
                (Method::PreviewHttp(Http::Begin), params.clone())
            }
            Self::Begin(Kind::WebSocket, params, _) => {
                (Method::PreviewSocket(Ws::Begin), params.clone())
            }
            Self::HttpRead(id) => (
                Method::PreviewHttp(Http::Read),
                json!({"stream_id":id,"max_bytes":http::READ_BYTES}),
            ),
            Self::HttpWrite(id, data, end) => (
                Method::PreviewHttp(Http::Write),
                json!({"stream_id":id,"data":data,"end":end}),
            ),
            Self::SocketRead(id) => (Method::PreviewSocket(Ws::Read), json!({"stream_id":id})),
            Self::SocketWrite(id, data, binary) => (
                Method::PreviewSocket(Ws::Write),
                json!({"stream_id":id,"data":data,"binary":binary}),
            ),
            Self::Cancel(Kind::Http, id) => {
                (Method::PreviewHttp(Http::Cancel), json!({"stream_id":id}))
            }
            Self::Cancel(Kind::WebSocket, id) => {
                (Method::PreviewSocket(Ws::Cancel), json!({"stream_id":id}))
            }
        }
    }

    fn counted(&self) -> bool {
        matches!(
            self,
            Self::HttpRead(_) | Self::HttpWrite(..) | Self::SocketRead(_) | Self::SocketWrite(..)
        )
    }

    fn answer(self, value: Value, control: &Control) -> Result<Answer, CallError> {
        let opened = if let Self::Begin(kind, _, cancellation) = self {
            let id = value
                .get("stream_id")
                .and_then(Value::as_str)
                .and_then(parse_id)
                .ok_or_else(invalid)?;
            let fields = value.as_object().ok_or_else(invalid)?;
            let stream = Stream {
                id,
                kind,
                control: control.clone(),
                cancellation: Some(cancellation),
            };
            let valid = match kind {
                Kind::Http => fields.len() == 1,
                Kind::WebSocket => {
                    fields.len() == 2 && fields.get("protocol").is_some_and(Value::is_string)
                }
            };
            if !valid {
                return Err(invalid());
            }
            Some(stream)
        } else {
            None
        };
        Ok(Answer { value, opened })
    }
}

async fn drive(
    mut socket: Socket,
    mut priority: mpsc::Receiver<Pending>,
    mut data: mpsc::Receiver<Pending>,
    mut cancellations: mpsc::Receiver<Cancel>,
    mut stopped: watch::Receiver<bool>,
    control: Control,
) -> Result<(), CallError> {
    let mut next_data = Instant::now();
    let mut next_control = next_data;
    let mut retry = None;
    let mut waiting: Option<Pending> = None;
    loop {
        let control_turn = async {
            sleep_until(next_control).await;
            // Preserve control headroom when application closes arrive in a burst.
            tokio::select! {
                biased;
                Some(pending) = priority.recv() => pending,
                Some(cancel) = cancellations.recv() => Pending {
                    operation: Operation::Cancel(cancel.kind, cancel.stream_id),
                    reply: None,
                    _data_slot: None,
                    start_by: None,
                },
            }
        };
        let resume = if waiting
            .as_ref()
            .is_some_and(|pending| !pending.operation.counted())
        {
            next_control
        } else {
            next_data
        };
        let (pending, retried) = tokio::select! {
            biased;
            _ = cancelled(&mut stopped) => return Ok(()),
            pending = control_turn => (pending, false),
            _ = sleep_until(resume), if retry.is_some() || waiting.is_some() => {
                if let Some(pending) = retry.take() {
                    (pending, true)
                } else {
                    (waiting.take().expect("pending transfer is checked above"), false)
                }
            }
            Some(pending) = data.recv(), if waiting.is_none() && retry.is_none() => {
                let allowed_at = if pending.operation.counted() { next_data } else { next_control };
                if Instant::now() < allowed_at {
                    waiting = Some(pending);
                    continue;
                }
                (pending, false)
            }
        };
        if pending
            .reply
            .as_ref()
            .is_some_and(oneshot::Sender::is_closed)
        {
            continue;
        }
        let counted = pending.operation.counted();
        let (method, params) = pending.operation.wire();
        let started = Instant::now();
        if counted {
            next_data = started + DATA_MIN_INTERVAL;
        }
        let reply_by = started + RPC_LIMIT;
        let start_by = pending.start_by.unwrap_or(reply_by);
        let result = tokio::select! {
            biased;
            _ = cancelled(&mut stopped) => return Ok(()),
            result = socket.call_with_start(method, params, start_by, reply_by) => result,
        };
        if !counted {
            // Using reply receipt as a lower bound also covers delayed writes
            // and changes in relay latency. Generic server overflow closes the socket.
            next_control = Instant::now() + CONTROL_INTERVAL;
        }
        let result = match result {
            Ok(Some(value)) => Ok(value),
            Ok(None) if start_by < reply_by => {
                if let Some(reply) = pending.reply {
                    let _ = reply.send(Err(CallError::Unsent));
                }
                continue;
            }
            Ok(None) => return Err(CallError::Unsent),
            Err(error) => Err(error),
        };
        match result {
            Err(CallError::Rejected(ref code)) if counted && !retried && code == "capacity" => {
                retry = Some(pending);
                next_data = Instant::now() + Duration::from_secs(1);
                continue;
            }
            Err(CallError::Unsent | CallError::Transport | CallError::InvalidReply) => {
                let error = result.err().expect("terminal failure");
                return Err(error);
            }
            _ => {}
        }
        let result = result.and_then(|value| pending.operation.answer(value, &control));
        if matches!(result, Err(CallError::InvalidReply)) {
            return Err(CallError::InvalidReply);
        }
        if let Some(reply) = pending.reply {
            // The reply owns its cancellation until the requester takes it.
            let _ = reply.send(result);
        }
    }
}

#[cfg(test)]
mod tests;
