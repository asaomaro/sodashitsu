//! Displays questions only on their registered normal WebSocket connection.
use super::*;
use crate::runtime::questions::Screen;
use serde_json::Value;
use sodashitsu_protocol::{pane_invocation::parse_id, pane_question::ANSWER_BYTES};
use tokio::sync::watch;

pub(super) const RESPOND_BYTES: usize = ANSWER_BYTES + 256;

pub(super) struct Subscription {
    screen: Screen,
    changes: watch::Receiver<()>,
}

pub(super) fn handles(method: &Method) -> bool {
    matches!(
        method,
        Method::QuestionSubscribe
            | Method::QuestionUnsubscribe
            | Method::QuestionList
            | Method::QuestionRead
            | Method::QuestionRespond
    )
}

pub(super) async fn changed(subscription: &mut Option<Subscription>) -> bool {
    if let Some(subscription) = subscription {
        return subscription.changes.changed().await.is_ok();
    }
    std::future::pending().await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadParams {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AnswerParams {
    id: String,
    run_id: String,
    action: AnswerAction,
    #[serde(default, deserialize_with = "present")]
    answers: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum AnswerAction {
    Answer,
    Cancel,
}

fn present<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<Option<Value>, D::Error> {
    let value = Value::deserialize(decoder)?;
    if value.is_object() {
        Ok(Some(value))
    } else {
        Err(serde::de::Error::custom("expected answer object"))
    }
}

fn args<T: serde::de::DeserializeOwned>(params: Option<Value>) -> Result<T, Error> {
    serde_json::from_value(params.ok_or(Error::InvalidInput)?).map_err(|_| Error::InvalidInput)
}

fn read_id(params: Option<Value>) -> Result<Uuid, Error> {
    let params: ReadParams = args(params)?;
    parse_id(&params.id).ok_or(Error::InvalidInput)
}

fn require(subscription: &Option<Subscription>) -> Result<&Screen, Error> {
    subscription
        .as_ref()
        .map(|value| &value.screen)
        .ok_or(Error::Unauthorized)
}

fn subscribe(
    shared: &Shared,
    lease: &ClientLease,
    subscription: &mut Option<Subscription>,
) -> Result<(), Error> {
    if subscription.is_none() {
        let grant = lease.grant(&shared.auth)?;
        let screen = match &shared.actor {
            Some(actor) => shared.questions.register_bridged(grant, actor)?,
            None => shared.questions.register(grant)?,
        };
        let changes = screen.changes();
        *subscription = Some(Subscription { screen, changes });
    }
    Ok(())
}

fn command(
    method: Method,
    params: Option<Value>,
    subscription: &mut Option<Subscription>,
) -> Result<Value, Error> {
    match method {
        Method::QuestionUnsubscribe if params.is_none() => {
            *subscription = None;
            Ok(json!({"unsubscribed":true}))
        }
        Method::QuestionRespond => {
            let params: AnswerParams = args(params)?;
            let id = parse_id(&params.id).ok_or(Error::InvalidInput)?;
            let run = parse_id(&params.run_id).ok_or(Error::InvalidInput)?;
            let answers = match (params.action, params.answers) {
                (AnswerAction::Answer, Some(answers)) => {
                    sodashitsu_protocol::json::validate(
                        &answers,
                        sodashitsu_protocol::json::Limits {
                            input_bytes: ANSWER_BYTES,
                            output_bytes: ANSWER_BYTES,
                            max_depth: 8,
                            max_nodes: 4096,
                        },
                    )
                    .map_err(|_| Error::ObservationLimit)?;
                    Some(answers)
                }
                (AnswerAction::Cancel, None) => None,
                _ => return Err(Error::InvalidInput),
            };
            require(subscription)?.respond(id, run, answers)?;
            Ok(json!({"accepted":true}))
        }
        _ => Err(Error::InvalidInput),
    }
}

pub(super) async fn handle(
    request: Request,
    subscription: &mut Option<Subscription>,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let id = request.id;
    let result = match request.method {
        method @ (Method::QuestionSubscribe | Method::QuestionList) if request.params.is_none() => {
            let prepared = if matches!(method, Method::QuestionSubscribe) {
                subscribe(shared, lease, subscription)
            } else {
                Ok(())
            };
            match prepared.and_then(|()| require(subscription)) {
                Ok(screen) => {
                    wait_writer(socket, lease).await?;
                    match screen.with_list(|questions| {
                        let encoded = encode(
                            &json!({"id":id,"result":{"questions":questions}}),
                            FRAME_BYTES,
                        )
                        .map_err(|_| Error::ObservationLimit)?;
                        Pin::new(&mut *socket)
                            .start_send(Message::Text(encoded.into()))
                            .map_err(|_| Error::Closed)
                    }) {
                        Ok(()) => return flush(socket, lease).await,
                        Err(Error::Closed) => return Err(()),
                        Err(error) => Err(error),
                    }
                }
                Err(error) => Err(error),
            }
        }
        Method::QuestionRead => {
            let prepared = read_id(request.params).and_then(|question| {
                let screen = require(subscription)?;
                Ok((screen, question, screen.read(question)?))
            });
            match prepared {
                Ok((screen, question, read)) => {
                    let encoded = encode(
                        &json!({"id":id,"result":{
                            "question":read.summary, "form":read.form.as_ref(),
                        }}),
                        FRAME_BYTES,
                    )?;
                    wait_writer(socket, lease).await?;
                    match screen.with_current(question, &read, || {
                        Pin::new(&mut *socket)
                            .start_send(Message::Text(encoded.into()))
                            .map_err(|_| Error::Closed)
                    }) {
                        Ok(()) => return flush(socket, lease).await,
                        Err(Error::Closed) => return Err(()),
                        Err(error) => Err(error),
                    }
                }
                Err(error) => Err(error),
            }
        }
        other => command(other, request.params, subscription),
    };
    let reply = match result {
        Ok(body) => json!({"id":id,"result":body}),
        Err(error) => json!({"id":id,"error":{"code":category(error)}}),
    };
    json_send(socket, shared, lease, &reply, FRAME_BYTES).await
}

async fn wait_writer(socket: &mut WebSocket, lease: &mut ClientLease) -> Result<(), ()> {
    tokio::select! { biased;
        _ = lease.cancelled() => Err(()),
        ready = tokio::time::timeout(Duration::from_secs(3), poll_fn(|cx| Pin::new(&mut *socket).poll_ready(cx))) =>
            ready.map_err(|_| ()).and_then(|result| result.map_err(|_| ())),
    }
}

async fn flush(socket: &mut WebSocket, lease: &mut ClientLease) -> Result<(), ()> {
    tokio::select! { biased;
        _ = lease.cancelled() => Err(()),
        flushed = tokio::time::timeout(Duration::from_secs(3), socket.flush()) =>
            flushed.map_err(|_| ()).and_then(|result| result.map_err(|_| ())),
    }
}
