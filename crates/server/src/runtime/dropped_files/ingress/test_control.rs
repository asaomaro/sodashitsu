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
    pub(super) pause: Option<Pause>,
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
