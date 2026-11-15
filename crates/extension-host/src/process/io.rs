use super::limits::BytePacer;
use super::*;
use crate::lines::LineReader;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    task::JoinHandle,
    time::{Duration, Instant, timeout, timeout_at},
};
pub(super) const WRITE_STALL: Duration = Duration::from_secs(30);
pub(super) async fn cancelled(rx: &mut watch::Receiver<bool>) {
    loop {
        if *rx.borrow() {
            return;
        }
        if rx.changed().await.is_err() {
            return;
        }
    }
}
fn fault(tx: &mpsc::Sender<Cause>, cause: Cause) {
    let _ = tx.try_send(cause);
}

pub(super) async fn writer<W: AsyncWrite + Unpin>(
    mut stream: W,
    mut input: mpsc::Receiver<PendingLine>,
    mut eof: watch::Receiver<bool>,
    mut cancel: watch::Receiver<bool>,
    faults: mpsc::Sender<Cause>,
) {
    let mut closing = false;
    loop {
        let item = tokio::select! {biased;
         _=cancelled(&mut cancel)=>break,
         _=cancelled(&mut eof),if !closing=>{input.close();closing=true;continue;},
         item=input.recv()=>match item{Some(item)=>item,None=>break},
        };
        let write = async {
            stream.write_all(&item.data).await?;
            stream.flush().await
        };
        let result = tokio::select! {biased;_=cancelled(&mut cancel)=>break,result=timeout(WRITE_STALL,write)=>result};
        match result {
            Ok(Ok(())) => {}
            Ok(Err(_)) => {
                fault(&faults, Cause::InputIo);
                break;
            }
            Err(_) => {
                fault(&faults, Cause::WriteStall);
                break;
            }
        }
    }
}
pub(super) async fn stdout<R: AsyncRead + Unpin>(
    mut stream: R,
    tx: mpsc::Sender<OutputPacket>,
    budget: Budget,
    mut cancel: watch::Receiver<bool>,
    faults: mpsc::Sender<Cause>,
    limits: Option<ReadLimits>,
) -> bool {
    let mut bytes = vec![0; 64 * 1024];
    let mut reader = LineReader::default();
    let mut count = 0usize;
    let mut batch_start = Instant::now();
    let mut byte_pacer = limits.as_ref().map(ReadLimits::stdout);
    let mut line_pacer = limits.as_ref().map(ReadLimits::lines);
    loop {
        if !wait_for_read(&byte_pacer, &mut cancel, &tx, &faults).await {
            return false;
        }
        let n = tokio::select! {biased;_=cancelled(&mut cancel)=>return false,_=tx.closed()=>{fault(&faults,Cause::ConsumerClosed);return false;},n=stream.read(&mut bytes)=>match n{Ok(0)=>return true,Ok(n)=>n,Err(_)=>{fault(&faults,Cause::OutputIo);return false;}}};
        if let Some(pacer) = &mut byte_pacer {
            pacer.charge(n);
        }
        reader.push(&bytes[..n]);
        while let Some(item) = reader.next_item() {
            if let Some(pacer) = &mut line_pacer {
                while !pacer.take() {
                    if !wait_or_closed(pacer.retry(), &mut cancel, &tx, &faults).await {
                        return false;
                    }
                }
            }
            let size = match &item {
                LineItem::Line { bytes, .. }
                | LineItem::TooLong { bytes }
                | LineItem::BadUtf8 { bytes } => *bytes,
            }
            .max(1);
            let permit = tokio::select! {biased;_=cancelled(&mut cancel)=>return false,_=tx.closed()=>{fault(&faults,Cause::ConsumerClosed);return false;},p=budget.sem.clone().acquire_many_owned(size as u32)=>match p{Ok(p)=>p,Err(_)=>return false}};
            let packet = OutputPacket {
                item,
                _permit: permit,
            };
            let result =
                tokio::select! {biased;_=cancelled(&mut cancel)=>return false,r=tx.send(packet)=>r};
            if result.is_err() {
                fault(&faults, Cause::ConsumerClosed);
                return false;
            }
            count += 1;
            if count >= crate::flow::PUMP_LINES
                || batch_start.elapsed() >= Duration::from_millis(crate::flow::PUMP_MS)
            {
                tokio::task::yield_now().await;
                count = 0;
                batch_start = Instant::now();
            }
        }
    }
}
pub(super) async fn stderr<R: AsyncRead + Unpin>(
    mut stream: R,
    tx: mpsc::Sender<StderrPacket>,
    budget: Budget,
    mut cancel: watch::Receiver<bool>,
    faults: mpsc::Sender<Cause>,
    limits: Option<ReadLimits>,
) -> bool {
    let mut bytes = vec![0; 4096];
    let mut byte_pacer = limits.as_ref().map(ReadLimits::stderr);
    loop {
        if !wait_for_read(&byte_pacer, &mut cancel, &tx, &faults).await {
            return false;
        }
        let n = tokio::select! {biased;_=cancelled(&mut cancel)=>return false,_=tx.closed()=>{fault(&faults,Cause::ConsumerClosed);return false;},n=stream.read(&mut bytes)=>match n{Ok(0)=>return true,Ok(n)=>n,Err(_)=>{fault(&faults,Cause::OutputIo);return false;}}};
        if let Some(pacer) = &mut byte_pacer {
            pacer.charge(n);
        }
        let permit = tokio::select! {biased;_=cancelled(&mut cancel)=>return false,_=tx.closed()=>{fault(&faults,Cause::ConsumerClosed);return false;},p=budget.sem.clone().acquire_many_owned(n as u32)=>match p{Ok(p)=>p,Err(_)=>return false}};
        let packet = StderrPacket {
            data: bytes[..n].to_vec(),
            _permit: permit,
        };
        let result =
            tokio::select! {biased;_=cancelled(&mut cancel)=>return false,r=tx.send(packet)=>r};
        if result.is_err() {
            fault(&faults, Cause::ConsumerClosed);
            return false;
        }
    }
}
pub(super) struct IoTasks {
    pub writer: JoinHandle<()>,
    pub stdout: JoinHandle<bool>,
    pub stderr: JoinHandle<bool>,
}
impl IoTasks {
    pub async fn finish(&mut self, deadline: Instant) -> bool {
        let drain = (Instant::now() + Duration::from_millis(200)).min(deadline);
        let drained = matches!(
            timeout_at(drain, async {
                tokio::join!(&mut self.stdout, &mut self.stderr)
            })
            .await,
            Ok((Ok(true), Ok(true)))
        );
        self.writer.abort();
        self.stdout.abort();
        self.stderr.abort();
        // A timed-out join may already have consumed one reader's result.
        // Never poll a completed JoinHandle for a second time.
        let _ = timeout_at(deadline, async {
            if !self.writer.is_finished() {
                let _ = (&mut self.writer).await;
            }
            if !self.stdout.is_finished() {
                let _ = (&mut self.stdout).await;
            }
            if !self.stderr.is_finished() {
                let _ = (&mut self.stderr).await;
            }
        })
        .await;
        drained
    }
}
impl Drop for IoTasks {
    fn drop(&mut self) {
        self.writer.abort();
        self.stdout.abort();
        self.stderr.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test(start_paused = true)]
    async fn writer_stall_is_bounded_and_releases_permits() {
        let (p, w) = channels(1);
        let (cancel, _rx) = watch::channel(false);
        let (_eof, rx) = watch::channel(false);
        let (faults, mut fault_rx) = mpsc::channel(4);
        let (stream, _unread) = tokio::io::duplex(1);
        p.try_send_line("blocked").unwrap();
        let task = tokio::spawn(writer(stream, w.input, rx, cancel.subscribe(), faults));
        assert_eq!(fault_rx.recv().await, Some(Cause::WriteStall));
        task.await.unwrap();
        assert_eq!(p.buffers().input_bytes, 0);
        assert_eq!(p.buffers().input_lines, 0);
    }
    #[tokio::test]
    async fn overlong_stdout_marker_fits_permit_and_recovers() {
        use crate::lines::DEFAULT_LINE_MAX_BYTES;
        let (mut writer, stream) = tokio::io::duplex(64 * 1024);
        let writing = tokio::spawn(async move {
            writer
                .write_all(&vec![b'x'; DEFAULT_LINE_MAX_BYTES + 4096])
                .await
                .unwrap();
            writer.write_all(b"\n{}\n").await.unwrap();
        });
        let (tx, mut rx) = mpsc::channel(4);
        let (_cancel, crx) = watch::channel(false);
        let (faults, _frx) = mpsc::channel(4);
        let budget = Budget::new(OUTPUT_BYTES);
        let observed = budget.clone();
        let reading = tokio::spawn(stdout(stream, tx, budget, crx, faults, None));
        let large = timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(large.item(),LineItem::TooLong{bytes}if *bytes==DEFAULT_LINE_MAX_BYTES+1));
        let next = timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(next.item(),LineItem::Line{text,..}if text=="{}"));
        drop((large, next));
        writing.await.unwrap();
        assert!(reading.await.unwrap());
        assert_eq!(observed.used(), 0);
    }
    #[tokio::test]
    async fn accepted_queue_is_bounded_and_close_rejects() {
        let (p, _w) = channels(1);
        for _ in 0..INPUT_LINES {
            p.try_send_line("").unwrap();
        }
        assert_eq!(p.try_send_line(""), Err(SendError::Full));
        assert_eq!(p.buffers().input_lines, INPUT_LINES);
        p.close_stdin();
        assert_eq!(p.try_send_line(""), Err(SendError::Closed));
    }
    #[tokio::test]
    async fn byte_budget_includes_lf_and_refuses_oversize() {
        let (p, _w) = channels(1);
        assert_eq!(p.try_send_line("bad\nline"), Err(SendError::InvalidLine));
        assert_eq!(
            p.try_send_line(&"x".repeat(INPUT_BYTES)),
            Err(SendError::TooLarge)
        );
        p.try_send_line(&"x".repeat(INPUT_BYTES - 1)).unwrap();
        assert_eq!(p.buffers().input_bytes, INPUT_BYTES);
        assert_eq!(p.try_send_line(""), Err(SendError::Full));
    }
    #[tokio::test(start_paused = true)]
    async fn cleanup_handles_one_reader_finishing_before_the_other() {
        let mut tasks = IoTasks {
            writer: tokio::spawn(std::future::pending()),
            stdout: tokio::spawn(async { true }),
            stderr: tokio::spawn(std::future::pending()),
        };
        assert!(!tasks.finish(Instant::now() + Duration::from_secs(1)).await);
    }
}

async fn wait_or_closed<T>(
    duration: Duration,
    cancel: &mut watch::Receiver<bool>,
    tx: &mpsc::Sender<T>,
    faults: &mpsc::Sender<Cause>,
) -> bool {
    tokio::select! {biased;
        _=cancelled(cancel)=>false,
        _=tx.closed()=>{fault(faults,Cause::ConsumerClosed);false},
        _=tokio::time::sleep(duration)=>true,
    }
}
async fn wait_for_read<T>(
    pacer: &Option<BytePacer>,
    cancel: &mut watch::Receiver<bool>,
    tx: &mpsc::Sender<T>,
    faults: &mpsc::Sender<Cause>,
) -> bool {
    while let Some(pacer) = pacer {
        let duration = pacer.remaining();
        if duration.is_zero() {
            break;
        }
        if !wait_or_closed(duration, cancel, tx, faults).await {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod rate_tests {
    use super::*;
    use crate::flow::Rate;
    use std::{
        pin::Pin,
        sync::atomic::AtomicUsize,
        task::{Context, Poll},
    };
    use tokio::io::ReadBuf;
    struct Source {
        data: Vec<u8>,
        reads: Arc<AtomicUsize>,
    }
    impl AsyncRead for Source {
        fn poll_read(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<std::io::Result<()>> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            let n = self.data.len().min(buf.remaining());
            buf.put_slice(&self.data[..n]);
            Poll::Ready(Ok(()))
        }
    }
    fn source(data: &[u8]) -> (Source, Arc<AtomicUsize>) {
        let reads = Arc::new(AtomicUsize::new(0));
        (
            Source {
                data: data.to_vec(),
                reads: reads.clone(),
            },
            reads,
        )
    }
    fn rate(n: u32) -> Rate {
        Rate::new(n, n).unwrap()
    }
    fn limits(total: SharedInput) -> ReadLimits {
        ReadLimits::new(rate(1024), rate(1024), rate(1), total)
    }
    #[tokio::test(start_paused = true)]
    async fn non_newline_stdout_is_charged_before_next_read_and_cancelled() {
        let (src, reads) = source(b"x");
        let (tx, _rx) = mpsc::channel(64);
        let (cancel, crx) = watch::channel(false);
        let (ftx, _frx) = mpsc::channel(4);
        let task = tokio::spawn(stdout(
            src,
            tx,
            Budget::new(OUTPUT_BYTES),
            crx,
            ftx,
            Some(limits(SharedInput::new())),
        ));
        tokio::task::yield_now().await;
        assert_eq!(reads.load(Ordering::SeqCst), 2);
        tokio::time::advance(Duration::from_millis(999)).await;
        tokio::task::yield_now().await;
        assert_eq!(reads.load(Ordering::SeqCst), 2);
        tokio::time::advance(Duration::from_millis(1)).await;
        tokio::task::yield_now().await;
        assert_eq!(reads.load(Ordering::SeqCst), 3);
        cancel.send(true).unwrap();
        assert!(!task.await.unwrap());
    }
    #[tokio::test(start_paused = true)]
    async fn stdout_and_stderr_receiver_close_interrupt_rate_waits() {
        let (src, reads) = source(b"x");
        let (tx, rx) = mpsc::channel(64);
        let (_cancel, crx) = watch::channel(false);
        let (ftx, mut frx) = mpsc::channel(4);
        let task = tokio::spawn(stdout(
            src,
            tx,
            Budget::new(OUTPUT_BYTES),
            crx,
            ftx,
            Some(limits(SharedInput::new())),
        ));
        tokio::task::yield_now().await;
        assert_eq!(reads.load(Ordering::SeqCst), 2);
        drop(rx);
        assert!(!task.await.unwrap());
        assert_eq!(frx.recv().await, Some(Cause::ConsumerClosed));
        let (src, reads) = source(b"e");
        let (tx, rx) = mpsc::channel(64);
        let (_cancel, crx) = watch::channel(false);
        let (ftx, mut frx) = mpsc::channel(4);
        let task = tokio::spawn(stderr(
            src,
            tx,
            Budget::new(STDERR_BYTES),
            crx,
            ftx,
            Some(limits(SharedInput::new())),
        ));
        tokio::task::yield_now().await;
        assert_eq!(reads.load(Ordering::SeqCst), 2);
        drop(rx);
        assert!(!task.await.unwrap());
        assert_eq!(frx.recv().await, Some(Cause::ConsumerClosed));
    }
    #[tokio::test(start_paused = true)]
    async fn line_budget_keeps_item_and_byte_permit_until_cancel() {
        let (src, reads) = source(b"{}\n");
        let (tx, mut rx) = mpsc::channel(64);
        let (cancel, crx) = watch::channel(false);
        let (ftx, _frx) = mpsc::channel(4);
        let budget = Budget::new(OUTPUT_BYTES);
        let observed = budget.clone();
        let policy = ReadLimits::new(rate(u32::MAX), rate(u32::MAX), rate(1), SharedInput::new());
        let task = tokio::spawn(stdout(src, tx, budget, crx, ftx, Some(policy)));
        tokio::task::yield_now().await;
        assert_eq!(reads.load(Ordering::SeqCst), 2);
        let packet = rx.try_recv().unwrap();
        assert_eq!(observed.used(), 2);
        assert!(rx.try_recv().is_err());
        tokio::time::advance(Duration::from_millis(999)).await;
        tokio::task::yield_now().await;
        assert!(rx.try_recv().is_err());
        tokio::time::advance(Duration::from_millis(1)).await;
        tokio::task::yield_now().await;
        let second = rx.try_recv().unwrap();
        assert_eq!(observed.used(), 4);
        cancel.send(true).unwrap();
        assert!(!task.await.unwrap());
        assert_eq!(observed.used(), 4);
        drop((packet, second));
        assert_eq!(observed.used(), 0);
    }
    #[tokio::test(start_paused = true)]
    async fn shared_total_throttles_multiple_actual_readers() {
        let total = SharedInput::with_rate(rate(1024));
        let policy = ReadLimits::new(rate(u32::MAX), rate(u32::MAX), rate(u32::MAX), total);
        let (a, ar) = source(b"x");
        let (b, br) = source(b"x");
        let (atx, _arx) = mpsc::channel(64);
        let (btx, _brx) = mpsc::channel(64);
        let (cancel, crx) = watch::channel(false);
        let (ftx, _frx) = mpsc::channel(4);
        let a = tokio::spawn(stdout(
            a,
            atx,
            Budget::new(OUTPUT_BYTES),
            crx.clone(),
            ftx.clone(),
            Some(policy.clone()),
        ));
        tokio::task::yield_now().await;
        let b = tokio::spawn(stdout(
            b,
            btx,
            Budget::new(OUTPUT_BYTES),
            crx,
            ftx,
            Some(policy),
        ));
        tokio::task::yield_now().await;
        assert_eq!(ar.load(Ordering::SeqCst), 2);
        assert_eq!(br.load(Ordering::SeqCst), 1);
        cancel.send(true).unwrap();
        assert!(!a.await.unwrap());
        assert!(!b.await.unwrap());
    }
}
