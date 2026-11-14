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
) -> bool {
    let mut bytes = vec![0; 64 * 1024];
    let mut reader = LineReader::default();
    let mut count = 0usize;
    loop {
        let n = tokio::select! {biased;_=cancelled(&mut cancel)=>return false,_=tx.closed()=>{fault(&faults,Cause::ConsumerClosed);return false;},n=stream.read(&mut bytes)=>match n{Ok(0)=>return true,Ok(n)=>n,Err(_)=>{fault(&faults,Cause::OutputIo);return false;}}};
        reader.push(&bytes[..n]);
        while let Some(item) = reader.next_item() {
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
            if count.is_multiple_of(16) {
                tokio::task::yield_now().await;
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
) -> bool {
    let mut bytes = vec![0; 4096];
    loop {
        let n = tokio::select! {biased;_=cancelled(&mut cancel)=>return false,_=tx.closed()=>{fault(&faults,Cause::ConsumerClosed);return false;},n=stream.read(&mut bytes)=>match n{Ok(0)=>return true,Ok(n)=>n,Err(_)=>{fault(&faults,Cause::OutputIo);return false;}}};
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
