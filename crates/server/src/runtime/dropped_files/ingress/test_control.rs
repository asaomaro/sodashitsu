use super::*;
use std::{
    cell::{Cell, RefCell},
    sync::mpsc as blocking,
};
use tokio::sync::oneshot;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::runtime) enum PauseAt {
    BeforeRename,
    AfterPublish,
}

pub(super) struct Pause {
    at: PauseAt,
    entered: oneshot::Sender<()>,
    release: blocking::Receiver<()>,
}

#[derive(Default)]
pub(super) struct Settings {
    pub(super) deadlines: Option<(Duration, Duration)>,
    pub(super) worker_deadlines: Option<(Duration, Duration)>,
    pub(super) pause: Option<Pause>,
    pub(super) completion: Option<Completion>,
}

pub(super) struct WorkerPause {
    control: RefCell<Option<Pause>>,
    claims: Cell<usize>,
}

impl WorkerPause {
    pub(super) fn new(control: Option<Pause>) -> Self {
        Self {
            control: RefCell::new(control),
            claims: Cell::new(0),
        }
    }
    pub(super) fn accepting(&self) {
        let claims = self.claims.get();
        self.claims.set(claims + 1);
        if claims == 1 {
            self.pause(PauseAt::BeforeRename);
        }
    }
    pub(super) fn published(&self) {
        self.pause(PauseAt::AfterPublish);
    }
    fn pause(&self, point: PauseAt) {
        let mut control = self.control.borrow_mut();
        if control.as_ref().is_some_and(|pause| pause.at == point) {
            let pause = control.take().unwrap();
            let _ = pause.entered.send(());
            let _ = pause.release.recv_timeout(Duration::from_secs(10));
        }
    }
}

impl Broker {
    pub(in crate::runtime) fn override_deadlines(&self, total: Duration, idle: Duration) {
        self.settings.lock().unwrap().deadlines = Some((total, idle));
    }

    pub(in crate::runtime) fn override_worker_deadlines(
        &self,
        storage: Duration,
        cleanup: Duration,
    ) {
        self.settings.lock().unwrap().worker_deadlines = Some((storage, cleanup));
    }

    pub(in crate::runtime) fn pause_next(
        &self,
        at: PauseAt,
    ) -> (oneshot::Receiver<()>, blocking::Sender<()>) {
        let (entered, wait) = oneshot::channel();
        let (release, released) = blocking::channel();
        self.settings.lock().unwrap().pause = Some(Pause {
            at,
            entered,
            release: released,
        });
        (wait, release)
    }

    pub(in crate::runtime) fn take_completion(&self) -> Option<Completion> {
        self.settings.lock().unwrap().completion.take()
    }

    pub(in crate::runtime) fn receiving(&self) -> bool {
        self.slots.available_permits() == 0
    }
}

#[tokio::test]
async fn full_writer_queue_is_bounded_by_the_total_not_the_idle_deadline() {
    let (send, mut receive) = mpsc::channel(QUEUE_CHUNKS);
    let bytes = vec![0; CHUNK_BYTES * (QUEUE_CHUNKS + 1)];
    let length = bytes.len() as u64;
    let body = read_body(Body::from(bytes), length, send, Duration::from_millis(5));
    assert!(timeout(Duration::from_millis(80), body).await.is_err());
    for _ in 0..QUEUE_CHUNKS {
        assert!(
            matches!(receive.recv().await, Some(Part::Bytes(bytes)) if bytes.len() == CHUNK_BYTES)
        );
    }
    assert!(receive.recv().await.is_none());
}

#[test]
fn stop_between_claim_and_rename_and_after_rename_start() {
    let before = Stop::new();
    assert!(before.while_open(|| ()).is_ok());
    before.cancel();
    assert!(before.begin_rename(|| ()).is_err());
    assert!(before.while_open(|| ()).is_err());

    let after = Stop::new();
    let worker_stop = after.clone();
    let (entered, wait) = blocking::channel();
    let (release, released) = blocking::channel();
    let worker = std::thread::spawn(move || {
        worker_stop.begin_rename(|| {
            entered.send(()).unwrap();
            released.recv().unwrap();
        })
    });
    wait.recv_timeout(Duration::from_secs(2)).unwrap();
    // Always release the worker, even when a regression blocks cancellation.
    let cancel_stop = after.clone();
    let (cancelled, observed) = blocking::channel();
    let cancel_thread = std::thread::spawn(move || {
        cancel_stop.cancel();
        let _ = cancelled.send(());
    });
    let prompt = observed.recv_timeout(Duration::from_millis(200)).is_ok();
    release.send(()).unwrap();
    assert!(worker.join().unwrap().is_ok());
    cancel_thread.join().unwrap();
    assert!(prompt, "cancel blocked on rename");
    assert!(after.while_open(|| ()).is_err());
}

#[tokio::test]
async fn streaming_input_checks_length_and_copies_a_bounded_part() {
    let f = crate::runtime::http::AgentHttpFixture::new().await;
    let secret = f.secret();
    let shared = f.server.shared.clone();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let connection = lease.grant(&shared.auth).unwrap();
    let run = shared
        .panes
        .upload_run(secret, f.pane, f.run, connection.clone())
        .await
        .unwrap();
    let owner = Owner::Local {
        connection,
        run,
        stop: Stop::new(),
    };
    let (send, mut receive) = mpsc::channel(QUEUE_CHUNKS);
    let (progress, _) = watch::channel(Some(Instant::now()));
    let mut input = StreamInput {
        send: Some(send),
        owner,
        declared: 3,
        received: 0,
        progress,
    };
    assert_eq!(input.finish().await, Err(Failure::Invalid));
    assert_eq!(
        input.part(Bytes::from_static(b"abcd")).await,
        Err(Failure::Invalid)
    );
    input.part(Bytes::from_static(b"abc")).await.unwrap();
    input.finish().await.unwrap();
    assert!(matches!(receive.recv().await, Some(Part::Bytes(bytes)) if bytes == "abc"));
    assert!(matches!(receive.recv().await, Some(Part::Complete)));
    assert_eq!(input.finish().await, Err(Failure::Changed));
    drop((input, lease, shared));
    f.finish().await;
}

#[tokio::test]
async fn completion_sender_loss_is_not_settlement() {
    let (sender, receiver) = watch::channel(false);
    let mut completion = Completion { receiver };
    drop(sender);
    assert_eq!(completion.settled().await, Err(Failure::Unknown));
    let (sender, receiver) = watch::channel(false);
    let mut completion = Completion { receiver };
    sender.send_replace(true);
    drop(sender);
    assert_eq!(completion.settled().await, Ok(()));
}
