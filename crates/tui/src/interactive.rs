//! Keep input local to one painted run and one request in flight.
use crate::{
    connection::{Error as ConnectionError, INPUT_REQUEST_BYTES, PendingInput},
    input::{Action, Decoder},
    navigation::Cycle,
    view::Error,
};
use sodashitsu_terminal::render::InputModes;
use std::{collections::VecDeque, time::Duration};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Utf8Bytes;

const QUEUE_BYTES: usize = 64 * 1024;
const QUEUE_JOBS: usize = 32;
const INPUT_DELAY: Duration = Duration::from_millis(5);
const REPLY_TIMEOUT: Duration = Duration::from_secs(10);

struct Job {
    bytes: Vec<u8>,
    merge: bool,
}

pub(crate) enum LocalAction {
    Quit,
    Cycle(Cycle),
}

pub(crate) struct Interactive {
    pub(crate) decoder: Decoder,
    modes: Option<InputModes>,
    before_ready: usize,
    queue: VecDeque<Job>,
    bytes: usize,
    working_bytes: usize,
    waiting: Option<(PendingInput, Instant)>,
    next_input: Instant,
    notice: Option<&'static str>,
    repaint: bool,
}

impl Interactive {
    pub(crate) fn new() -> Self {
        Self {
            decoder: Decoder::default(),
            modes: None,
            before_ready: 0,
            queue: VecDeque::new(),
            bytes: 0,
            working_bytes: 0,
            waiting: None,
            next_input: Instant::now(),
            notice: None,
            repaint: false,
        }
    }

    pub(crate) fn is_ready(&self) -> bool {
        self.modes.is_some()
    }

    pub(crate) fn begin_switch(&mut self) {
        self.decoder.discard_input();
        self.modes = None;
        self.before_ready = 0;
        self.queue.clear();
        self.bytes = 0;
        self.working_bytes = 0;
        self.waiting = None;
        self.next_input = Instant::now();
        self.notice = None;
        self.repaint = false;
    }

    pub(crate) fn switch_failed(&mut self) {
        self.set_notice(Some("pane unavailable"));
    }

    pub(crate) fn ready(&mut self, modes: &InputModes, pending: usize) {
        if !self.is_ready() {
            self.before_ready = pending;
        }
        self.modes = Some(modes.clone());
    }

    pub(crate) fn read(&mut self, bytes: &[u8]) -> Option<LocalAction> {
        let now = Instant::now();
        let before_ready = self.before_ready.min(bytes.len());
        if before_ready != 0 {
            self.before_ready -= before_ready;
            let previous = self.decoder.feed(&bytes[..before_ready], false, now);
            if let Some(action) = self.route(previous) {
                return Some(action);
            }
        }
        let actions = self
            .decoder
            .feed(&bytes[before_ready..], self.is_ready(), now);
        self.route(actions)
    }

    pub(crate) fn expire(&mut self) -> Option<LocalAction> {
        let actions = self.decoder.expire(Instant::now());
        self.route(actions)
    }

    fn route(&mut self, actions: Vec<Action>) -> Option<LocalAction> {
        if actions.contains(&Action::Quit) {
            return Some(LocalAction::Quit);
        }
        for action in actions {
            let Some(modes) = &self.modes else { continue };
            match action.encode(modes) {
                Action::Key(bytes) => self.enqueue(bytes, true),
                Action::Paste(bytes) => self.enqueue(bytes, false),
                Action::PasteLimit => self.set_notice(Some("paste too large")),
                Action::PasteInvalid => self.set_notice(Some("invalid paste text")),
                Action::Quit => unreachable!("local quit was consumed"),
                Action::Cycle(direction) => return Some(LocalAction::Cycle(direction)),
            }
        }
        None
    }

    fn enqueue(&mut self, bytes: Vec<u8>, merge: bool) {
        if bytes.is_empty() {
            return;
        }
        let append = merge
            && self.queue.back().is_some_and(|job| {
                job.merge && job.bytes.len() + bytes.len() <= INPUT_REQUEST_BYTES
            });
        let jobs = self.queue.len() + usize::from(self.working_bytes != 0);
        if bytes.len() + self.bytes > QUEUE_BYTES || !append && jobs >= QUEUE_JOBS {
            self.set_notice(Some("input queue full"));
            return;
        }
        self.bytes += bytes.len();
        if append {
            self.queue
                .back_mut()
                .expect("a mergeable tail")
                .bytes
                .extend(bytes);
        } else {
            self.queue.push_back(Job { bytes, merge });
        }
    }

    pub(crate) fn send_at(&self) -> Option<Instant> {
        (self.working_bytes == 0 && !self.queue.is_empty()).then_some(self.next_input)
    }

    pub(crate) fn take(&mut self) -> Option<Vec<u8>> {
        if self
            .send_at()
            .is_none_or(|deadline| Instant::now() < deadline)
        {
            return None;
        }
        let job = self.queue.pop_front()?;
        self.working_bytes = job.bytes.len();
        Some(job.bytes)
    }

    pub(crate) fn sent(&mut self, request: PendingInput) {
        self.waiting = Some((request, Instant::now() + REPLY_TIMEOUT));
    }

    pub(crate) fn reply_by(&self) -> Option<Instant> {
        self.waiting.as_ref().map(|(_, deadline)| *deadline)
    }

    pub(crate) fn accept(&mut self, reply: &Utf8Bytes) -> Result<(), Error> {
        let (request, deadline) = self.waiting.take().ok_or(ConnectionError::Protocol)?;
        if Instant::now() >= deadline {
            return Err(Error::InputTimeout);
        }
        request.accept(reply)?;
        self.bytes -= std::mem::take(&mut self.working_bytes);
        self.next_input = Instant::now() + INPUT_DELAY;
        if !self.repaint {
            self.set_notice(None);
        }
        Ok(())
    }

    pub(crate) fn repaint_needed(&self) -> bool {
        self.repaint
    }

    pub(crate) fn consume_repaint(&mut self) {
        self.repaint = false;
    }

    pub(crate) fn notice(&self) -> Option<&'static str> {
        self.notice
    }

    fn set_notice(&mut self, notice: Option<&'static str>) {
        if self.notice != notice {
            self.notice = notice;
            self.repaint = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queues_at_most_one_active_request_and_bounds_pending_jobs() {
        let mut input = Interactive::new();
        for _ in 0..QUEUE_JOBS {
            input.enqueue(vec![b'x'], false);
        }
        assert_eq!(input.queue.len(), QUEUE_JOBS);
        assert_eq!(input.take(), Some(vec![b'x']));
        assert_eq!(input.take(), None);
        assert!(input.send_at().is_none());
        input.enqueue(vec![b'y'], false);
        assert_eq!(input.queue.len(), QUEUE_JOBS - 1);
        assert_eq!(input.notice(), Some("input queue full"));
        assert!(input.repaint_needed());
    }

    #[test]
    fn fills_the_byte_limit_without_truncating_or_merging_pastes() {
        let mut input = Interactive::new();
        input.enqueue(vec![b'a'; INPUT_REQUEST_BYTES - 1], true);
        input.enqueue(vec![b'b'], true);
        assert_eq!(
            input.queue.front().unwrap().bytes.len(),
            INPUT_REQUEST_BYTES
        );
        assert_eq!(input.queue.front().unwrap().bytes.last(), Some(&b'b'));
        for _ in 1..QUEUE_BYTES / INPUT_REQUEST_BYTES {
            input.enqueue(vec![b'c'; INPUT_REQUEST_BYTES], false);
        }
        assert_eq!(input.queue.len(), QUEUE_BYTES / INPUT_REQUEST_BYTES);
        input.enqueue(vec![b'd'], false);
        assert_eq!(input.bytes, QUEUE_BYTES);
        assert!(input.queue.iter().skip(1).all(|job| !job.merge));
        assert_eq!(input.notice(), Some("input queue full"));
    }
}
