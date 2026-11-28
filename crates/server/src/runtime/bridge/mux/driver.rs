use super::*;
use sodashitsu_machines::{
    flow::{ControlWrite, DataWrite},
    wire::Kind,
};
use std::task::Poll;
use tokio::io::{AsyncRead, AsyncWrite};
struct StopGuard(Arc<Shared>);
impl Drop for StopGuard {
    fn drop(&mut self) {
        self.0.close(Error::Internal);
    }
}
enum Work {
    Queued(ControlWrite),
    Channel(Uuid, Control),
    Data(DataWrite),
    Retired(Arc<Signals>),
    Wait,
}
fn next_work(state: &mut State, prefer_data: bool) -> Result<Work> {
    if state.closed.is_some() {
        return Err(Error::Closed);
    }
    if prefer_data {
        if let Some(data) = state.flow.take_data() {
            return Ok(Work::Data(data));
        }
    }
    if let Some(control) = state.controls.take() {
        // A valid incoming Open was admitted by the host. Enable the byte stream
        // immediately before starting its Opened write, avoiding early-Data races.
        if control.kind() == Kind::Opened {
            state
                .flow
                .opened(control.channel_id())
                .map_err(|_| Error::InvalidInput)?;
        }
        return Ok(Work::Queued(control));
    }
    let ids: Vec<_> = state.metas.keys().copied().collect();
    let count = ids.len();
    for offset in 0..count {
        let index = (state.control_cursor + offset) % count;
        let id = ids[index];
        let mut status = state.flow.status(id).map_err(|_| Error::Internal)?;
        let dropped = state.metas.get(&id).is_some_and(|meta| meta.dropped);
        if dropped
            && !status.closing
            && status.opened
            && status.outgoing_eof
            && status.incoming_eof
            && status.outgoing_empty
            && status.incoming_empty
            && status.outgoing_consumed_all
        {
            state.flow.begin_close(id).map_err(|_| Error::Internal)?;
            if let Some(meta) = state.metas.get_mut(&id) {
                meta.deadline = Some(Instant::now() + CHANNEL_TIMEOUT);
            }
            status = state.flow.status(id).map_err(|_| Error::Internal)?;
        }
        if status.closing {
            if dropped && !status.in_flight && !status.settled {
                state.flow.settled(id).map_err(|_| Error::Internal)?;
            }
            if state.flow.release(id).is_ok() {
                if let Some(meta) = state.metas.remove(&id) {
                    state.control_cursor = if state.metas.is_empty() {
                        0
                    } else {
                        index % state.metas.len()
                    };
                    return Ok(Work::Retired(meta.signals));
                }
                return Err(Error::Internal);
            }
            if status.rejected {
                continue;
            }
            if !status.in_flight && status.peer_close && !status.closed_written {
                state.control_cursor = (index + 1) % count;
                return Ok(Work::Channel(id, Control::Closed));
            }
            // A peer-initiated close only needs our ACK. Once it receives
            // Closed, the peer can retire this channel before our owner drops.
            if !status.in_flight && !status.close_started && !status.peer_close {
                state.flow.start_close(id).map_err(|_| Error::Internal)?;
                state.control_cursor = (index + 1) % count;
                return Ok(Work::Channel(
                    id,
                    Control::Close {
                        reason: state.metas.get(&id).ok_or(Error::Internal)?.reason,
                    },
                ));
            }
            continue;
        }
        if status.opened && status.finish_send && status.outgoing_empty && !status.outgoing_eof {
            state.control_cursor = (index + 1) % count;
            state
                .flow
                .start_half_close(id)
                .map_err(|_| Error::Internal)?;
            return Ok(Work::Channel(id, Control::HalfClose));
        }
        if let Some(consumed) = state.metas.get_mut(&id).and_then(|meta| meta.window.take()) {
            state.control_cursor = (index + 1) % count;
            return Ok(Work::Channel(id, Control::Window { consumed }));
        }
    }
    Ok(state.flow.take_data().map(Work::Data).unwrap_or(Work::Wait))
}
async fn data_cancelled(shared: &Shared, id: Uuid) {
    loop {
        let notice = shared.changed.notified();
        tokio::pin!(notice);
        notice.as_mut().enable();
        if shared.lock().map_or(true, |mut state| {
            state.flow.status(id).map_or(true, |status| status.closing)
        }) {
            return;
        }
        notice.await;
    }
}

async fn writer<W: AsyncWrite + Unpin>(
    mut output: W,
    shared: Arc<Shared>,
    mut encoder: Encoder,
) -> Result<()> {
    let mut status = shared.status.subscribe();
    let mut controls = 0u8;
    loop {
        let (work, fence) = {
            let notified = shared.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let (work, fence) = {
                let mut state = shared.lock()?;
                let work = next_work(&mut state, controls >= 8)?;
                let fence = match &work {
                    Work::Data(item) => state
                        .metas
                        .get(&item.channel_id())
                        .ok_or(Error::Internal)?
                        .send_fence
                        .clone(),
                    _ => None,
                };
                (work, fence)
            };
            if matches!(work, Work::Wait) {
                tokio::select! { biased; _ = status.changed() => return Err(Error::Closed), _ = &mut notified => continue }
            }
            (work, fence)
        };
        let (kind, id, payload) = match &work {
            Work::Queued(c) => (c.kind(), c.channel_id(), c.payload().to_vec()),
            Work::Channel(id, c) => (c.kind(), *id, c.encode().map_err(|_| Error::InvalidInput)?),
            Work::Data(d) => (Kind::Data, d.channel_id(), d.bytes().to_vec()),
            Work::Retired(signal) => {
                signal.wake();
                shared.timer.notify_one();
                continue;
            }
            Work::Wait => return Err(Error::Internal),
        };
        // Phase publication above is visible before the peer's resulting bytes.
        shared.wake_readers();
        let mut candidate = encoder.clone();
        let mut started = false;
        let mut cancelled = false;
        let result = tokio::select! {
            biased;
            _ = status.changed() => Err(Error::Closed),
            _ = data_cancelled(&shared, id), if fence.is_some() => {
                cancelled = true;
                Err(Error::Closed)
            },
            result = io::write_with(&mut candidate, kind, id, &payload, |cx, bytes| {
                if kind != Kind::Data {
                    return std::pin::Pin::new(&mut output).poll_write(cx, bytes);
                }
                // Scope checks can inspect the link. Evaluate them outside the
                // mux lock, then serialize the physical poll with cancellation.
                let live_fence = fence.as_ref().and_then(std::sync::Weak::upgrade);
                let allowed = fence.is_none()
                    || live_fence.as_ref().is_some_and(|fence| (fence.check)());
                #[cfg(test)]
                if allowed && let Some(after) = live_fence.as_ref().and_then(|f| f.after_data_check.as_ref()) {
                    after();
                }
                let denied = || {
                    Poll::Ready(Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe)))
                };
                let physical = live_fence.as_ref().and_then(|fence| fence.physical_write.as_ref());
                let mut write = || {
                    let Ok(mut state) = shared.lock() else {
                        return denied();
                    };
                    if state.closed.is_some() {
                        return denied();
                    }
                    if !allowed || (fence.is_some() && state.flow.status(id).is_ok_and(|state| state.closing)) {
                        cancelled = true;
                        return denied();
                    }
                    let Some(meta) = state.metas.get_mut(&id) else {
                        return denied();
                    };
                    let mut poll = || {
                        if physical.and_then(|scope| scope.deadline).is_some_and(|deadline| Instant::now() >= deadline) {
                            cancelled = true;
                            return denied();
                        }
                        std::pin::Pin::new(&mut output).poll_write(cx, bytes)
                    };
                    let result = match live_fence.as_ref().and_then(|fence| fence.run_gate.as_ref()) {
                        Some(gate) => match gate.while_open(poll) {
                            Some(result) => result,
                            None => {
                                cancelled = true;
                                return denied();
                            }
                        },
                        None => poll(),
                    };
                    if let Poll::Ready(Ok(count)) = result
                        && count > 0
                    {
                        started = true;
                        meta.data_partial = count < bytes.len();
                        meta.signals.data_started.store(true, std::sync::atomic::Ordering::Release);
                    }
                    result
                };
                let result = if let Some(scope) = physical {
                    (scope.authorize)(&mut write)
                } else {
                    Some(write())
                };
                result.unwrap_or_else(|| {
                    cancelled = true;
                    denied()
                })
            }) => result,
        };
        // Only a wholly written frame consumes its sequence. A cancelled
        // frame with zero bytes can be discarded while other channels continue.
        let discarded = cancelled && !started;
        if result.is_ok() {
            encoder = candidate;
        }
        {
            let mut state = shared.lock()?;
            match work {
                Work::Queued(item) => {
                    state.controls.settled(item).map_err(|_| Error::Internal)?;
                    state.out_controls =
                        state.out_controls.checked_sub(1).ok_or(Error::Internal)?;
                    controls = controls.saturating_add(1);
                }
                Work::Data(item) => {
                    let meta = state
                        .metas
                        .get_mut(&item.channel_id())
                        .ok_or(Error::Internal)?;
                    meta.data_partial = false;
                    if discarded {
                        meta.reason = Reason::Cancelled;
                        meta.deadline = Some(Instant::now() + CHANNEL_TIMEOUT);
                        state
                            .flow
                            .discard_unwritten(item)
                            .map_err(|_| Error::InvalidInput)?;
                    } else if result.is_ok() {
                        state.flow.data_written(item).map_err(|_| Error::Internal)?;
                    } else {
                        let _ = state.flow.data_failed(item);
                    }
                    controls = 0;
                }
                Work::Channel(id, control) => {
                    if result.is_ok() {
                        match control {
                            Control::HalfClose => state
                                .flow
                                .half_close_written(id)
                                .map_err(|_| Error::Internal)?,
                            Control::Close { .. } => {
                                state.flow.close_written(id).map_err(|_| Error::Internal)?
                            }
                            Control::Closed => {
                                state.flow.closed_written(id).map_err(|_| Error::Internal)?
                            }
                            Control::Window { .. } => (),
                            _ => return Err(Error::Internal),
                        }
                    }
                    controls = controls.saturating_add(1);
                }
                _ => return Err(Error::Internal),
            }
        }
        shared.wake_readers();
        shared.timer.notify_one();
        if discarded {
            continue;
        }
        result?;
        if kind == Kind::Goaway {
            shared.close(Error::Closed);
            return Ok(());
        }
    }
}
async fn dispatch(shared: &Shared, channel_id: Uuid, control: Control) -> Result<()> {
    let (sender, receiver) = oneshot::channel();
    shared
        .events
        .try_send(Incoming {
            channel_id,
            control,
            completion: Completion(Some(sender)),
        })
        .map_err(|_| Error::Busy)?;
    let mut status = shared.status.subscribe();
    if status.borrow().is_some() {
        return Err(Error::Closed);
    }
    tokio::select! {biased;
        _=status.changed()=>Err(Error::Closed),
        result=tokio::time::timeout(CHANNEL_TIMEOUT,receiver)=>result.map_err(|_|Error::Unavailable)?.map_err(|_|Error::Closed)?,
    }
}
async fn reader<R: AsyncRead + Unpin>(
    mut input: R,
    shared: Arc<Shared>,
    mut decoder: Decoder,
) -> Result<()> {
    let mut status = shared.status.subscribe();
    loop {
        if status.borrow().is_some() {
            return Err(Error::Closed);
        }
        let frame=tokio::select!{biased;_ = status.changed()=>return Err(Error::Closed),frame=io::read(&mut input,&mut decoder)=>frame?}.ok_or(Error::Unavailable)?;
        let id = frame.channel_id();
        let kind = frame.kind();
        if matches!(kind, Kind::Connect | Kind::Attach | Kind::Hello) {
            return Err(Error::InvalidInput);
        }
        {
            let mut state = shared.lock()?;
            if state.closed.is_some() {
                return Err(Error::Closed);
            }
            state.last_response = Instant::now();
            match kind {
                Kind::Data => {
                    state
                        .flow
                        .receive(id, frame.payload())
                        .map_err(|_| Error::InvalidInput)?;
                }
                Kind::Window => {
                    let Control::Window { consumed } =
                        frame.control().map_err(|_| Error::InvalidInput)?
                    else {
                        return Err(Error::InvalidInput);
                    };
                    state
                        .flow
                        .window(id, consumed)
                        .map_err(|_| Error::InvalidInput)?;
                }
                Kind::HalfClose => state
                    .flow
                    .peer_half_close(id)
                    .map_err(|_| Error::InvalidInput)?,
                Kind::Close => {
                    if state.flow.peer_close(id).is_ok() {
                        if let Some(meta) = state.metas.get_mut(&id) {
                            meta.deadline = Some(Instant::now() + CHANNEL_TIMEOUT);
                        }
                    } else {
                        // A cancellation can have crossed our definitive Error.
                        // There never was an inner job, but this actual Close
                        // still needs its one real ACK, owned by ControlQueue.
                        state
                            .flow
                            .close_rejected(id)
                            .map_err(|_| Error::InvalidInput)?;
                        if state.out_controls >= OUT_CONTROLS {
                            return Err(Error::Busy);
                        }
                        state
                            .controls
                            .push(id, &Control::Closed)
                            .map_err(|_| Error::Busy)?;
                        state.out_controls += 1;
                    }
                }
                Kind::Closed => state
                    .flow
                    .peer_closed(id)
                    .map_err(|_| Error::InvalidInput)?,
                Kind::Ping | Kind::Pong => {
                    if id != shared.nonce {
                        return Err(Error::InvalidInput);
                    }
                }
                Kind::Open | Kind::Opened => {
                    if id == shared.nonce {
                        return Err(Error::InvalidInput);
                    }
                }
                Kind::Error => {
                    if id != shared.nonce && !state.metas.contains_key(&id) {
                        return Err(Error::InvalidInput);
                    }
                }
                _ => {
                    if id != shared.nonce {
                        return Err(Error::InvalidInput);
                    }
                }
            }
        }
        shared.wake();
        shared.timer.notify_one();
        match kind {
            Kind::Data | Kind::Window | Kind::HalfClose | Kind::Close | Kind::Closed => (),
            Kind::Ping => {
                let Control::Ping { id } = frame.control().map_err(|_| Error::InvalidInput)? else {
                    return Err(Error::InvalidInput);
                };
                shared.send(shared.nonce, &Control::Pong { id })?;
            }
            Kind::Pong => {
                let Control::Pong { id } = frame.control().map_err(|_| Error::InvalidInput)? else {
                    return Err(Error::InvalidInput);
                };
                let mut state = shared.lock()?;
                if state.ping != Some(id) {
                    return Err(Error::InvalidInput);
                }
                state.ping = None;
            }
            Kind::Goaway => return Err(Error::Unavailable),
            _ => {
                dispatch(
                    &shared,
                    id,
                    frame.control().map_err(|_| Error::InvalidInput)?,
                )
                .await?
            }
        }
    }
}
fn next_deadline(state: &mut State) -> Instant {
    let mut deadline = state.last_response + Duration::from_secs(45);
    if state.ping.is_none() {
        deadline = deadline.min(state.ping_at);
    }
    for (id, meta) in &state.metas {
        if let Ok(status) = state.flow.status(*id) {
            if !status.opened && !status.closing {
                deadline = deadline.min(meta.open_deadline);
            }
        }
        if let Some(at) = meta.deadline {
            deadline = deadline.min(at);
        }
    }
    deadline
}
fn tick(shared: &Shared) -> Result<()> {
    let mut state = shared.lock()?;
    let now = Instant::now();
    if now >= state.last_response + Duration::from_secs(45) {
        return Err(Error::Unavailable);
    }
    let ids: Vec<_> = state.metas.keys().copied().collect();
    for id in ids {
        let status = state.flow.status(id).map_err(|_| Error::Internal)?;
        let meta = state.metas.get_mut(&id).ok_or(Error::Internal)?;
        let expired_open = !status.opened && !status.closing && now >= meta.open_deadline;
        let expired_drop =
            meta.dropped && !status.closing && meta.deadline.is_some_and(|at| now >= at);
        if status.closing && meta.deadline.is_some_and(|at| now >= at) {
            return Err(Error::Unavailable);
        }
        if expired_open || expired_drop {
            meta.reason = Reason::Expired;
            meta.deadline = Some(now + CHANNEL_TIMEOUT);
            state.flow.begin_close(id).map_err(|_| Error::Internal)?;
        }
    }
    let ping = if state.ping.is_none() && now >= state.ping_at {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|_| Error::Internal)?;
        let id = uuid::Builder::from_random_bytes(bytes).into_uuid();
        state.ping = Some(id);
        state.ping_at = now + Duration::from_secs(15);
        Some(id)
    } else {
        None
    };
    drop(state);
    if let Some(id) = ping {
        shared.send(shared.nonce, &Control::Ping { id })?;
    }
    shared.wake();
    Ok(())
}
pub(super) async fn run(
    socket: BoxIo,
    shared: Arc<Shared>,
    decoder: Decoder,
    encoder: Encoder,
) -> Exit {
    let _guard = StopGuard(shared.clone());
    let (input, output) = tokio::io::split(socket);
    let mut read = tokio::spawn(reader(input, shared.clone(), decoder));
    let mut write = tokio::spawn(writer(output, shared.clone(), encoder));
    let mut status = shared.status.subscribe();
    let mut read_result = None;
    let mut write_result = None;
    let reason = loop {
        let timer = shared.timer.notified();
        tokio::pin!(timer);
        timer.as_mut().enable();
        let deadline = match shared.lock() {
            Ok(mut state) => {
                if let Some(error) = state.closed {
                    break error;
                }
                next_deadline(&mut state)
            }
            Err(error) => break error,
        };
        tokio::select! {biased;
            result=&mut read=>{let reason=result.as_ref().ok().and_then(|r|r.as_ref().err()).copied().unwrap_or(Error::Internal);read_result=Some(result);break reason;}
            result=&mut write=>{let reason=result.as_ref().ok().and_then(|r|r.as_ref().err()).copied().unwrap_or(Error::Closed);write_result=Some(result);break reason;}
            _=status.changed()=>break shared.status.borrow().unwrap_or(Error::Closed),
            _=&mut timer=>(),
            _=tokio::time::sleep_until(deadline)=>{if let Err(error)=tick(&shared){break error;}},
        }
    };
    shared.close(reason);
    let read = match read_result {
        Some(result) => result,
        None => read.await,
    };
    let write = match write_result {
        Some(result) => result,
        None => write.await,
    };
    let physical_joined = read.is_ok() && write.is_ok();
    // Both actual IO tasks have ended. Never discard the flow while a write is running.
    let retired = {
        let mut state = shared.state.lock().unwrap_or_else(|p| p.into_inner());
        let flow = std::mem::take(&mut state.flow);
        let metas = std::mem::take(&mut state.metas);
        let controls = std::mem::take(&mut state.controls);
        (flow, metas, controls)
    };
    drop(retired);
    Exit {
        reason,
        physical_joined,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{future::Future, pin::Pin, task::Poll};
    #[tokio::test]
    async fn cold_reader_observes_closed_state_on_its_first_poll() {
        let (socket, _peer) = tokio::net::UnixStream::pair().unwrap();
        let (events, _) = mpsc::channel(IN_CONTROLS);
        let (status, _) = watch::channel(Some(Error::Closed));
        let now = Instant::now();
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                flow: Flow::new(),
                metas: BTreeMap::new(),
                controls: ControlQueue::new(),
                out_controls: 0,
                control_cursor: 0,
                closed: Some(Error::Closed),
                last_response: now,
                ping_at: now + Duration::from_secs(15),
                ping: None,
            }),
            changed: Notify::new(),
            timer: Notify::new(),
            status,
            physical_drained: watch::channel(false).0,
            events,
            nonce: Uuid::from_u128(1),
        });
        let mut future = Box::pin(reader(socket, shared, Decoder::new()));
        let ready = std::future::poll_fn(|cx| {
            Poll::Ready(matches!(
                Pin::as_mut(&mut future).poll(cx),
                Poll::Ready(Err(Error::Closed))
            ))
        })
        .await;
        drop(future);
        assert!(
            ready,
            "already-closed IO must not wait for another status change"
        );
    }
    fn state_fixture() -> State {
        let now = Instant::now();
        State {
            flow: Flow::new(),
            metas: BTreeMap::new(),
            controls: ControlQueue::new(),
            out_controls: 0,
            control_cursor: 0,
            closed: None,
            last_response: now,
            ping_at: now + Duration::from_secs(15),
            ping: None,
        }
    }
    fn add_channel(state: &mut State, id: Uuid, opened: bool) {
        state.flow.open(id).unwrap();
        if opened {
            state.flow.opened(id).unwrap();
        }
        state.metas.insert(
            id,
            Meta {
                signals: Signals::new(),
                dropped: false,
                window: None,
                send_fence: None,
                data_partial: false,
                reason: Reason::Closed,
                deadline: None,
                open_deadline: Instant::now() + CHANNEL_TIMEOUT,
            },
        );
    }
    #[test]
    fn pending_windows_are_fair_even_when_a_lower_id_keeps_becoming_ready() {
        let mut state = state_fixture();
        let a = Uuid::from_u128(10);
        let b = Uuid::from_u128(11);
        for id in [a, b] {
            add_channel(&mut state, id, true);
            state.flow.receive(id, b"x").unwrap();
            let (_, n) = state.flow.read(id, 1).unwrap().unwrap();
            state.metas.get_mut(&id).unwrap().window = Some(n);
        }
        assert!(
            matches!(next_work(&mut state,false).unwrap(),Work::Channel(id,Control::Window{..})if id==a)
        );
        state.flow.receive(a, b"y").unwrap();
        let (_, n) = state.flow.read(a, 1).unwrap().unwrap();
        state.metas.get_mut(&a).unwrap().window = Some(n);
        assert!(
            matches!(next_work(&mut state,false).unwrap(),Work::Channel(id,Control::Window{..})if id==b),
            "an already-ready channel was starved by repeated readiness"
        );
    }
    #[tokio::test(start_paused = true)]
    async fn open_and_close_deadlines_are_exact_one_shots() {
        let mut state = state_fixture();
        let id = Uuid::from_u128(10);
        add_channel(&mut state, id, false);
        let (events, _) = mpsc::channel(IN_CONTROLS);
        let (status, _) = watch::channel(None);
        let shared = Shared {
            state: Mutex::new(state),
            changed: Notify::new(),
            timer: Notify::new(),
            status,
            physical_drained: watch::channel(false).0,
            events,
            nonce: Uuid::from_u128(1),
        };
        let start = Instant::now();
        assert_eq!(
            next_deadline(&mut shared.lock().unwrap()),
            start + CHANNEL_TIMEOUT
        );
        tokio::time::advance(Duration::from_millis(4999)).await;
        tick(&shared).unwrap();
        assert!(!shared.lock().unwrap().flow.status(id).unwrap().closing);
        tokio::time::advance(Duration::from_millis(1)).await;
        tick(&shared).unwrap();
        assert!(shared.lock().unwrap().flow.status(id).unwrap().closing);
        assert_eq!(
            next_deadline(&mut shared.lock().unwrap()),
            Instant::now() + CHANNEL_TIMEOUT
        );
        tokio::time::advance(CHANNEL_TIMEOUT).await;
        assert_eq!(tick(&shared), Err(Error::Unavailable));
    }
    #[tokio::test(start_paused = true)]
    async fn idle_live_link_only_schedules_heartbeat_and_silence_deadline() {
        let state = state_fixture();
        let (events, _) = mpsc::channel(IN_CONTROLS);
        let (status, _) = watch::channel(None);
        let shared = Shared {
            state: Mutex::new(state),
            changed: Notify::new(),
            timer: Notify::new(),
            status,
            physical_drained: watch::channel(false).0,
            events,
            nonce: Uuid::from_u128(1),
        };
        let start = Instant::now();
        assert_eq!(
            next_deadline(&mut shared.lock().unwrap()),
            start + Duration::from_secs(15)
        );
        tokio::time::advance(Duration::from_secs(15)).await;
        tick(&shared).unwrap();
        let pending = shared.lock().unwrap().ping.unwrap();
        assert!(!pending.is_nil());
        assert_eq!(
            next_deadline(&mut shared.lock().unwrap()),
            start + Duration::from_secs(45)
        );
        tokio::time::advance(Duration::from_secs(30)).await;
        assert_eq!(tick(&shared), Err(Error::Unavailable));
    }
    #[test]
    fn graceful_close_waits_for_actual_peer_consumption() {
        let mut state = state_fixture();
        let id = Uuid::from_u128(10);
        add_channel(&mut state, id, true);
        state.flow.enqueue(id, b"body").unwrap();
        let data = state.flow.take_data().unwrap();
        state.flow.data_written(data).unwrap();
        state.flow.finish_send(id).unwrap();
        state.flow.start_half_close(id).unwrap();
        state.flow.half_close_written(id).unwrap();
        state.flow.peer_half_close(id).unwrap();
        state.metas.get_mut(&id).unwrap().dropped = true;
        assert!(matches!(next_work(&mut state, false).unwrap(), Work::Wait));
        assert!(!state.flow.status(id).unwrap().closing);
        state.flow.window(id, 4).unwrap();
        assert!(matches!(
            next_work(&mut state, false).unwrap(),
            Work::Channel(_, Control::Close { .. })
        ));
    }

    #[test]
    fn peer_initiated_close_only_sends_its_ack_while_the_local_stream_is_owned() {
        let mut state = state_fixture();
        let id = Uuid::from_u128(10);
        add_channel(&mut state, id, true);
        state.flow.peer_close(id).unwrap();
        assert!(matches!(
            next_work(&mut state, false).unwrap(),
            Work::Channel(channel, Control::Closed) if channel == id
        ));
        state.flow.closed_written(id).unwrap();
        assert!(matches!(next_work(&mut state, false).unwrap(), Work::Wait));
        assert!(state.metas.contains_key(&id));
        state.metas.get_mut(&id).unwrap().dropped = true;
        assert!(matches!(
            next_work(&mut state, false).unwrap(),
            Work::Retired(_)
        ));
        assert!(!state.metas.contains_key(&id));
    }
}
