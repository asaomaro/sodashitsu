use super::owned::Master;
use crate::{Cause, INPUT_PROOF_FRESHNESS, InputGate, InputWrite, InputWriteStep, WritePreflight};
use std::{
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
    time::{Instant, sleep_until, timeout_at},
};

#[derive(Default)]
pub(super) struct Counters {
    pub bytes: AtomicUsize,
    pub chunks: AtomicUsize,
    pub output_epoch: Mutex<u64>,
}
pub(super) type WriteAuthorization =
    Box<dyn Fn(InputWriteStep<'_>) -> io::Result<Option<usize>> + Send + Sync>;

pub(super) struct TrackedInput {
    pub deadline: Instant,
    pub authorize: Option<WriteAuthorization>,
    pub reply: oneshot::Sender<InputWrite>,
    pub continuation: Option<(usize, std::time::Duration)>,
    pub gate: Option<Arc<InputGate>>,
}
pub(super) struct InputPacket {
    bytes: Vec<u8>,
    offset: usize,
    counters: Arc<Counters>,
    tracked: Option<TrackedInput>,
}
impl InputPacket {
    pub fn new(bytes: Vec<u8>, counters: Arc<Counters>, tracked: Option<TrackedInput>) -> Self {
        counters.bytes.fetch_add(bytes.len(), Ordering::Relaxed);
        counters.chunks.fetch_add(1, Ordering::Relaxed);
        Self {
            bytes,
            offset: 0,
            counters,
            tracked,
        }
    }
    fn advance(&mut self, n: usize) {
        self.offset += n;
        self.counters.bytes.fetch_sub(n, Ordering::Relaxed);
    }
}
impl Drop for InputPacket {
    fn drop(&mut self) {
        self.counters
            .bytes
            .fetch_sub(self.bytes.len() - self.offset, Ordering::Relaxed);
        self.counters.chunks.fetch_sub(1, Ordering::Relaxed);
        if let Some(tracked) = self.tracked.take() {
            let outcome = if self.offset == self.bytes.len() {
                InputWrite::Written(self.offset)
            } else if self.offset == 0 {
                InputWrite::Unwritten
            } else {
                InputWrite::Partial(self.offset)
            };
            let _ = tracked.reply.send(outcome);
        }
    }
}

pub(super) async fn cancelled(rx: &mut watch::Receiver<bool>) {
    loop {
        if *rx.borrow_and_update() {
            return;
        }
        if rx.changed().await.is_err() {
            return;
        }
    }
}

async fn read_ready(fd: &Master, bytes: &mut [u8], counters: &Counters) -> io::Result<usize> {
    read_with(fd, bytes, |fd, bytes| {
        let mut output = counters
            .output_epoch
            .lock()
            .map_err(|_| io::Error::other("output epoch lock poisoned"))?;
        let count = rustix::io::read(fd.get_ref(), bytes)?;
        if count != 0 {
            *output = output
                .checked_add(1)
                .ok_or_else(|| io::Error::other("output epoch overflow"))?;
        }
        Ok(count)
    })
    .await
}
async fn read_with(
    fd: &Master,
    bytes: &mut [u8],
    mut read: impl FnMut(&Master, &mut [u8]) -> io::Result<usize>,
) -> io::Result<usize> {
    loop {
        let mut ready = fd.readable().await?;
        match ready.try_io(|fd| read(fd, &mut *bytes)) {
            Err(_) => continue,
            Ok(Err(error)) if error.kind() == io::ErrorKind::Interrupted => continue,
            Ok(Err(error)) if error.raw_os_error() == Some(5) => return Ok(0),
            Ok(result) => return result,
        }
    }
}
async fn write_ready(
    fd: &Master,
    bytes: &[u8],
    tracked: Option<&TrackedInput>,
    counters: &Counters,
    deadline: Option<Instant>,
) -> io::Result<Option<usize>> {
    let tracked_gate = tracked.and_then(|tracked| tracked.gate.as_ref());
    let prepare = tracked_gate.and_then(|gate| gate.1.get());
    write_with(fd, bytes, prepare, |fd, bytes, proof| {
        if matches!(proof, WriteProof::Rejected) {
            return Ok(None);
        }
        let mut state = match tracked_gate {
            Some(gate) => match gate.0.lock() {
                Ok(state) if !state.revoked => Some(state),
                _ => return Ok(None),
            },
            None => None,
        };
        // Each write in a protected packet is ordered against output reads.
        // The first body write requires the original empty composer.
        let expected_output = state.as_ref().and_then(|state| {
            if state.started {
                state.continuation_epoch
            } else {
                state.output_epoch
            }
        });
        let output_guard = match expected_output {
            Some(expected) => match counters.output_epoch.lock() {
                Ok(output) if *output == expected => Some(output),
                _ => return Ok(None),
            },
            None => None,
        };
        let mut write = || {
            let now = Instant::now();
            if deadline.is_some_and(|deadline| now >= deadline)
                || matches!(proof, WriteProof::Verified(at) if now.duration_since(at) >= INPUT_PROOF_FRESHNESS)
            {
                return Ok(None);
            }
            if output_guard.is_some() && rustix::io::ioctl_fionread(fd.get_ref()) != Ok(0) {
                return Ok(None);
            }
            let count = rustix::io::write(fd.get_ref(), bytes)?;
            if count > 0
                && let Some(state) = &mut state
            {
                state.started = true;
            }
            Ok(Some(count))
        };
        match tracked.and_then(|tracked| tracked.authorize.as_ref()) {
            Some(authorize) => authorize(InputWriteStep(&mut write)),
            None => write(),
        }
    })
    .await
}
async fn input_deadline(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}
enum WriteProof {
    Ordinary,
    Rejected,
    Verified(Instant),
}

async fn write_with<T>(
    fd: &Master,
    bytes: &[u8],
    prepare: Option<&WritePreflight>,
    mut write: impl FnMut(&Master, &[u8], WriteProof) -> io::Result<T>,
) -> io::Result<T> {
    loop {
        let mut ready = fd.writable().await?;
        let proof = match prepare {
            Some(prepare) => prepare()
                .await
                .map(|at| WriteProof::Verified(Instant::from_std(at)))
                .unwrap_or(WriteProof::Rejected),
            None => WriteProof::Ordinary,
        };
        if let Ok(result) = ready.try_io(|fd| write(fd, bytes, proof)) {
            match result {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                result => return result,
            }
        }
    }
}

pub(super) struct ReaderControl {
    pub pause: watch::Receiver<bool>,
    pub paused_ack: watch::Sender<bool>,
    pub closing: watch::Receiver<bool>,
    pub cancel: watch::Receiver<bool>,
}
pub(super) async fn reader(
    fd: Master,
    output: mpsc::Sender<Vec<u8>>,
    chunk_bytes: usize,
    mut control: ReaderControl,
    faults: mpsc::Sender<Cause>,
    counters: Arc<Counters>,
) -> bool {
    let mut pause_open = true;
    loop {
        let paused = pause_open && *control.pause.borrow() && !*control.closing.borrow();
        let _ = control.paused_ack.send_replace(paused);
        let next = async {
            let permit = output.reserve().await.map_err(|_| Cause::OutputClosed)?;
            let mut bytes = vec![0; chunk_bytes];
            let n = read_ready(&fd, &mut bytes, &counters)
                .await
                .map_err(|_| Cause::ReadIo)?;
            if n == 0 {
                return Ok(true);
            }
            bytes.truncate(n);
            permit.send(bytes);
            Ok(false)
        };
        tokio::select! { biased;
            _ = cancelled(&mut control.cancel) => return false,
            changed = control.pause.changed(), if pause_open => {
                if changed.is_err() { pause_open = false; }
            },
            changed = control.closing.changed() => {
                if changed.is_err() { return false; }
            },
            result = next, if !paused => match result {
                Ok(true) => return true,
                Ok(false) => (),
                Err(cause) => { let _ = faults.try_send(cause); return false; }
            },
        }
    }
}

pub(super) async fn writer(
    fd: Master,
    mut input: mpsc::Receiver<InputPacket>,
    mut cancel: watch::Receiver<bool>,
    faults: mpsc::Sender<Cause>,
) {
    loop {
        let packet = tokio::select! { biased;
            _ = cancelled(&mut cancel) => return,
            packet = input.recv() => packet,
        };
        let Some(mut packet) = packet else {
            return;
        };
        let deadline = packet.tracked.as_ref().map(|tracked| tracked.deadline);
        let mut continuation = packet
            .tracked
            .as_ref()
            .and_then(|tracked| tracked.continuation);
        let start_deadline = match (continuation, deadline) {
            (Some((_, delay)), Some(deadline)) => {
                let Some(start) = deadline.checked_sub(delay) else {
                    continue;
                };
                Some(start)
            }
            _ => deadline,
        };
        while packet.offset < packet.bytes.len() {
            if let Some((offset, delay)) = continuation
                && packet.offset == offset
            {
                let Some(resume) = Instant::now()
                    .checked_add(delay)
                    .filter(|resume| deadline.is_none_or(|deadline| *resume < deadline))
                else {
                    break;
                };
                tokio::select! { biased;
                    _ = cancelled(&mut cancel) => return,
                    _ = input_deadline(deadline) => break,
                    _ = sleep_until(resume) => {}
                }
                continuation = None;
            }
            let end = continuation.map_or(packet.bytes.len(), |(offset, _)| offset);
            let write_deadline = if packet.offset == 0 {
                start_deadline
            } else {
                deadline
            };
            let result = tokio::select! { biased;
                _ = cancelled(&mut cancel) => return,
                _ = input_deadline(write_deadline) => break,
                result = write_ready(&fd, &packet.bytes[packet.offset..end], packet.tracked.as_ref(), &packet.counters, write_deadline) => result,
            };
            match result {
                Ok(Some(n)) if n > 0 => packet.advance(n),
                Ok(None) => break,
                _ => {
                    let _ = faults.try_send(Cause::WriteIo);
                    return;
                }
            }
        }
    }
}

pub(super) struct IoTasks {
    pub reader: JoinHandle<bool>,
    pub writer: JoinHandle<()>,
}
pub(super) struct IoFinish {
    pub drained: bool,
    pub timed_out: bool,
}
impl IoTasks {
    pub async fn finish(&mut self, deadline: Instant) -> IoFinish {
        let mut timed_out = false;
        let writer_ok = match timeout_at(deadline, &mut self.writer).await {
            Ok(result) => result.is_ok(),
            Err(_) => {
                timed_out = true;
                self.writer.abort();
                let _ = (&mut self.writer).await;
                false
            }
        };
        let reader_ok = match timeout_at(deadline, &mut self.reader).await {
            Ok(result) => result.unwrap_or(false),
            Err(_) => {
                timed_out = true;
                self.reader.abort();
                let _ = (&mut self.reader).await;
                false
            }
        };
        IoFinish {
            drained: writer_ok && reader_ok,
            timed_out,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn interrupted_ready_io_retries_before_real_raw_reads_and_writes() {
        use super::super::{SERIAL, owned};
        use crate::{Geometry, SpawnSpec};
        let _serial = SERIAL.lock().await;
        let spec = SpawnSpec { program: "/usr/bin/python3".into(), cwd: "/tmp".into(),
            args: vec!["-c".into(), "import os,tty;tty.setraw(0);os.write(1,b'RDY!');x=b''\nwhile len(x)<4:x+=os.read(0,4-len(x))\nos.write(1,x)".into()],
            env: [("LC_ALL".into(), "C.UTF-8".into())].into(), geometry: Geometry::default() };
        let (mut owned, prepared) = owned::spawn(&spec).unwrap();
        let mut bytes = [0; 4];
        let mut reads = 0;
        let mut n = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            read_with(&prepared.reader, &mut bytes, |fd, bytes| {
                reads += 1;
                if reads == 1 {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                rustix::io::read(fd.get_ref(), bytes).map_err(io::Error::from)
            }),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(reads >= 2);
        while n < 4 {
            n += read_ready(&prepared.reader, &mut bytes[n..], &Counters::default())
                .await
                .unwrap();
        }
        assert_eq!(&bytes, b"RDY!");
        let mut writes = 0;
        let input = b"\xff\0AB";
        let mut n = write_with(&prepared.writer, input, None, |fd, bytes, _| {
            writes += 1;
            if writes == 1 {
                return Err(io::ErrorKind::Interrupted.into());
            }
            rustix::io::write(fd.get_ref(), bytes).map_err(io::Error::from)
        })
        .await
        .unwrap();
        assert!(writes >= 2);
        while n < input.len() {
            n += write_ready(
                &prepared.writer,
                &input[n..],
                None,
                &Counters::default(),
                None,
            )
            .await
            .unwrap()
            .unwrap();
        }
        let mut n = 0;
        while n < 4 {
            n += read_ready(&prepared.reader, &mut bytes[n..], &Counters::default())
                .await
                .unwrap();
        }
        assert_eq!(&bytes, input);
        assert_eq!(
            read_ready(&prepared.reader, &mut bytes, &Counters::default())
                .await
                .unwrap(),
            0
        );
        owned.group.final_kill().unwrap();
        assert_eq!(owned.reap().await.unwrap().code(), Some(0));
    }
    #[tokio::test(start_paused = true)]
    async fn backpressure_spends_the_split_start_budget_without_writing_a_body() {
        use std::{os::unix::net::UnixStream, time::Duration};

        let (read_end, write_end) = UnixStream::pair().unwrap();
        read_end.set_nonblocking(true).unwrap();
        write_end.set_nonblocking(true).unwrap();
        let mut block = [b'x'; 4096];
        loop {
            match rustix::io::write(&write_end, &block) {
                Ok(written) => assert!(written > 0),
                Err(rustix::io::Errno::AGAIN) => break,
                Err(error) => panic!("failed to fill the output socket: {error}"),
            }
        }
        let (input, queued) = mpsc::channel(1);
        let (cancel, stop) = watch::channel(false);
        let (faults, _fault) = mpsc::channel(1);
        let (reply, receipt) = oneshot::channel();
        input
            .try_send(InputPacket::new(
                b"body\r".to_vec(),
                Arc::new(Counters::default()),
                Some(TrackedInput {
                    deadline: Instant::now() + Duration::from_secs(4),
                    authorize: None,
                    reply,
                    continuation: Some((4, Duration::from_secs(3))),
                    gate: None,
                }),
            ))
            .ok()
            .unwrap();
        let task = tokio::spawn(writer(
            super::super::owned::register(write_end.into()).unwrap(),
            queued,
            stop,
            faults,
        ));
        tokio::task::yield_now().await;
        assert_eq!(
            input.capacity(),
            1,
            "writer must be waiting for writability"
        );
        tokio::time::advance(Duration::from_secs(2)).await;
        loop {
            match rustix::io::read(&read_end, &mut block) {
                Ok(count) if count > 0 => assert!(block[..count].iter().all(|byte| *byte == b'x')),
                Err(rustix::io::Errno::AGAIN) => break,
                result => panic!("unexpected drain result: {result:?}"),
            }
        }
        assert_eq!(receipt.await.unwrap(), InputWrite::Unwritten);
        assert_eq!(
            rustix::io::read(&read_end, &mut block),
            Err(rustix::io::Errno::AGAIN)
        );
        cancel.send_replace(true);
        task.await.unwrap();
    }

    #[test]
    fn input_packet_drop_releases_only_the_remaining_bytes_and_one_chunk() {
        let counters = Arc::new(Counters::default());
        let (reply, mut receive) = oneshot::channel();
        let mut first = InputPacket::new(
            vec![0; 8],
            counters.clone(),
            Some(TrackedInput {
                deadline: Instant::now(),
                authorize: None,
                reply,
                continuation: None,
                gate: None,
            }),
        );
        let second = InputPacket::new(vec![0; 4], counters.clone(), None);
        first.advance(3);
        assert_eq!(counters.bytes.load(Ordering::Relaxed), 9);
        assert_eq!(counters.chunks.load(Ordering::Relaxed), 2);
        drop(first);
        assert_eq!(receive.try_recv().unwrap(), InputWrite::Partial(3));
        assert_eq!(counters.bytes.load(Ordering::Relaxed), 4);
        drop(second);
        assert_eq!(counters.bytes.load(Ordering::Relaxed), 0);
        assert_eq!(counters.chunks.load(Ordering::Relaxed), 0);
    }
    #[tokio::test]
    async fn cancellation_is_sticky_and_sender_drop_also_wakes_it() {
        let (tx, mut rx) = watch::channel(false);
        tx.send_replace(true);
        cancelled(&mut rx).await;
        cancelled(&mut rx).await;
        let (tx, mut rx) = watch::channel(false);
        drop(tx);
        cancelled(&mut rx).await;
    }
    #[tokio::test]
    async fn dropping_a_queued_packet_releases_its_counters() {
        let (tx, rx) = mpsc::channel(1);
        let counters = Arc::new(Counters::default());
        let (reply, receive) = oneshot::channel();
        tx.try_send(InputPacket::new(
            vec![1; 11],
            counters.clone(),
            Some(TrackedInput {
                deadline: Instant::now(),
                authorize: None,
                reply,
                continuation: None,
                gate: None,
            }),
        ))
        .ok()
        .unwrap();
        drop(rx);
        assert_eq!(receive.await.unwrap(), InputWrite::Unwritten);
        assert_eq!(counters.bytes.load(Ordering::Relaxed), 0);
        assert_eq!(counters.chunks.load(Ordering::Relaxed), 0);
    }
}
