use super::*;
use sodashitsu_machines::control::{Control, ErrorCode, Reason};
use std::collections::BTreeMap;
struct Pending {
    job: Job,
    channel: Uuid,
    stream: Option<MuxStream>,
}
struct Guard {
    mux: mux::Handle,
    closed: watch::Sender<bool>,
}
impl Drop for Guard {
    fn drop(&mut self) {
        self.closed.send_replace(true);
        self.mux.stop();
    }
}
fn error(code: ErrorCode) -> Error {
    match code {
        ErrorCode::Invalid => Error::InvalidInput,
        ErrorCode::Unsupported => Error::Unsupported,
        ErrorCode::Busy => Error::Busy,
        ErrorCode::Changed => Error::Conflict,
        ErrorCode::Unavailable => Error::Unavailable,
        ErrorCode::Closed => Error::Closed,
        ErrorCode::Expired | ErrorCode::Unauthorized => Error::Unauthorized,
    }
}
fn reply(mut job: Job, result: Result<Reply>) -> std::result::Result<(), Result<Reply>> {
    match job.reply.take() {
        Some(reply) => reply.send(result),
        None => {
            drop(result);
            Ok(())
        }
    }
}
fn send(
    mux: &mux::Handle,
    nonce: Uuid,
    job: Job,
    pending: &mut BTreeMap<Uuid, Pending>,
) -> Result<()> {
    let closing = matches!(job.wanted, Wanted::Close(_));
    if !closing && job.reply.as_ref().is_some_and(|r| r.is_closed()) {
        return Ok(());
    }
    if Instant::now() >= job.started + DEADLINE {
        // An accepted Close retains revocation ownership. Unlike an
        // unsent caller request, its expiry cannot discard the cleanup intent.
        if closing {
            return Err(Error::OutcomeUnknown);
        }
        let _ = reply(job, Err(Error::Unavailable));
        return Ok(());
    }
    let (channel, stream, control) = match &job.wanted {
        Wanted::Create(role) => (
            nonce,
            None,
            Control::RealmOpen {
                request_id: job.request,
                role: *role,
            },
        ),
        Wanted::Resume { realm, token, .. } => (
            nonce,
            None,
            Control::RealmResume {
                request_id: job.request,
                realm_id: *realm,
                resume_token: token.clone(),
            },
        ),
        Wanted::Close(realm) => (
            nonce,
            None,
            Control::RealmClose {
                request_id: job.request,
                realm_id: *realm,
            },
        ),
        Wanted::Open { realm, kind } => {
            let channel = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
            let stream = match mux.reserve(channel) {
                Ok(stream) => stream,
                Err(error) => {
                    let _ = reply(job, Err(error));
                    return Ok(());
                }
            };
            (
                channel,
                Some(stream),
                Control::Open {
                    request_id: job.request,
                    realm_id: *realm,
                    kind: *kind,
                },
            )
        }
    };
    mux.send(channel, &control)?;
    if pending
        .insert(
            job.request,
            Pending {
                job,
                channel,
                stream,
            },
        )
        .is_some()
    {
        return Err(Error::Internal);
    }
    Ok(())
}
fn event(
    info: &Info,
    nonce: Uuid,
    mux: &mux::Handle,
    channel: Uuid,
    control: Control,
    pending: &mut BTreeMap<Uuid, Pending>,
    delivery: &DeliveryContext,
) -> Result<()> {
    let request = match &control {
        Control::RealmReady { request_id, .. }
        | Control::RealmClosed { request_id, .. }
        | Control::Opened { request_id }
        | Control::Error { request_id, .. } => *request_id,
        Control::Goaway { .. } => return Err(Error::Closed),
        _ => return Err(Error::InvalidInput),
    };
    let mut p = pending.remove(&request).ok_or(Error::InvalidInput)?;
    if p.channel != channel || Instant::now() >= p.job.started + DEADLINE {
        return Err(Error::InvalidInput);
    }
    match control {
        Control::RealmReady {
            role,
            realm_id,
            resume_token,
            remaining_ms,
            ..
        } => {
            if channel != nonce {
                return Err(Error::InvalidInput);
            }
            match &p.job.wanted {
                Wanted::Create(expected) if *expected == role => (),
                Wanted::Resume {
                    realm,
                    role: expected,
                    token,
                } if *realm == realm_id && *expected == role && token.matches(&resume_token) => (),
                _ => return Err(Error::Unauthorized),
            }
            let ready = Ready {
                peer: info.peer,
                role,
                realm: realm_id,
                token: resume_token,
                remaining_ms,
                started: p.job.started,
            };
            let Some(sender) = p.job.reply.take() else {
                return Err(Error::Internal);
            };
            let value = Delivery::new(ready, p.job, delivery.clone())?;
            // Both send failure and buffered-value drop retain actual cleanup.
            let _ = sender.send(Ok(Reply::Ready(value)));
            Ok(())
        }
        Control::RealmClosed { realm_id, .. } => {
            if channel != nonce || !matches!(p.job.wanted,Wanted::Close(realm) if realm==realm_id) {
                return Err(Error::InvalidInput);
            }
            let _ = reply(p.job, Ok(Reply::Closed));
            Ok(())
        }
        Control::Opened { .. } => {
            if !matches!(p.job.wanted, Wanted::Open { .. }) || channel == nonce {
                return Err(Error::InvalidInput);
            }
            mux.opened(channel)?;
            let stream = p.stream.take().ok_or(Error::Internal)?;
            if let Err(Ok(Reply::Stream(stream))) = reply(p.job, Ok(Reply::Stream(stream))) {
                // Keep the actual stream owned until begin_close; dropping it
                // first could let another executor retire the channel already.
                let result = mux.abort_channel(channel, Reason::Cancelled);
                drop(stream);
                result?;
            }
            Ok(())
        }
        Control::Error { code, .. } => {
            let cleanup = matches!(p.job.wanted, Wanted::Close(_));
            if p.stream.is_some() {
                mux.rejected(channel)?;
                drop(p.stream.take());
            }
            let _ = reply(p.job, Err(error(code)));
            if cleanup {
                Err(Error::Unavailable)
            } else {
                Ok(())
            }
        }
        _ => Err(Error::InvalidInput),
    }
}
pub(super) async fn run(
    info: Arc<Info>,
    nonce: Uuid,
    mux: mux::Handle,
    mut owner: mux::Owner,
    mut incoming: mpsc::Receiver<mux::Incoming>,
    mut queue: mpsc::Receiver<Job>,
    mut stop: watch::Receiver<bool>,
    closed: watch::Sender<bool>,
    done: watch::Sender<Option<bool>>,
    delivery: DeliveryContext,
    #[cfg(test)] hooks: Arc<std::sync::Mutex<Option<EventPause>>>,
) -> Exit {
    let guard = Guard {
        mux: mux.clone(),
        closed,
    };
    let mut physical = mux.status();
    let mut pending = BTreeMap::<Uuid, Pending>::new();
    let result:Result<()>=async {
        loop {
            if *stop.borrow() || mux.is_closed() {return Err(Error::Closed);}
            let deadline=pending.values().map(|p|p.job.started+DEADLINE).min();
            tokio::select! {biased;
                _=stop.changed()=>return Err(Error::Closed),
                _=physical.changed()=>return Err(Error::Closed),
                item=incoming.recv()=>{
                    let item=item.ok_or(Error::Closed)?;
                    #[cfg(test)] {
                        let pause=hooks.lock().unwrap().take();
                        if let Some(pause)=pause {let _=pause.entered.send(());let _=pause.release.await;}
                    }
                    let handled=event(&info,nonce,&mux,item.channel_id,item.control,&mut pending,&delivery);
                    item.completion.finish(handled);handled?;
                },
                _=async {tokio::time::sleep_until(deadline.unwrap()).await},if deadline.is_some()=>return Err(Error::OutcomeUnknown),
                job=queue.recv()=>match job {Some(job)=>send(&mux,nonce,job,&mut pending)?,None=>return Err(Error::Closed)},
            }
        }
    }.await;
    guard.closed.send_replace(true);
    queue.close();
    mux.stop();
    // Accepted controls can have taken effect on B. No observer is told that a
    // lost reply proves non-execution, and no control or input is replayed.
    for (_, p) in pending {
        drop(p.stream);
        let _ = reply(p.job, Err(Error::OutcomeUnknown));
    }
    while let Some(job) = queue.recv().await {
        let _ = reply(job, Err(Error::Closed));
    }
    let actual = owner.wait().await;
    done.send_replace(Some(actual.physical_joined));
    let mut error = result.err().unwrap_or(Error::Closed);
    if error == Error::Closed && actual.reason != Error::Closed {
        error = actual.reason;
    }
    Exit {
        complete: actual.physical_joined,
        error,
    }
}
