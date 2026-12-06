//! A latest-value display watch, owned and driven by the same task as the PTY/parser.
use super::super::{Error, Result};
use super::snapshot::ExitInfo;
use sodashitsu_pty::ExitReport;
use sodashitsu_terminal::{
    LiveSession,
    render::{PANE_BYTES, RenderBudget, RenderCache, RenderSnapshot},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::watch;

pub(crate) struct Observation {
    pub sequence: u64,
    pub grid_generation: u64,
    pub display: Option<Arc<RenderSnapshot>>,
    pub exit: Option<ExitInfo>,
    pub error: Option<&'static str>,
}
pub(crate) type Receiver = watch::Receiver<Arc<Observation>>;
struct Active {
    cache: RenderCache,
    send: watch::Sender<Arc<Observation>>,
    deadline: Instant,
    dirty: bool,
}
pub(super) struct Publisher {
    budget: RenderBudget,
    sequence: u64,
    grid_generation: u64,
    active: Option<Active>,
}
impl Publisher {
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
    pub fn resume(budget: RenderBudget, sequence: u64) -> Self {
        Self {
            budget,
            sequence,
            grid_generation: 0,
            active: None,
        }
    }
    pub fn new(budget: RenderBudget) -> Self {
        Self {
            budget,
            sequence: 0,
            grid_generation: 0,
            active: None,
        }
    }
    pub async fn unobserved(&self) {
        match &self.active {
            Some(active) => active.send.closed().await,
            None => std::future::pending().await,
        }
    }
    pub fn reap(&mut self) {
        if self
            .active
            .as_ref()
            .is_some_and(|active| active.send.receiver_count() == 0)
        {
            self.active = None;
        }
    }
    pub fn dirty(&mut self) {
        if let Some(active) = &mut self.active {
            active.dirty = true;
        }
    }
    pub fn grid_generation(&self) -> u64 {
        self.grid_generation
    }
    pub fn grid_changed(&mut self) -> Result<u64> {
        self.grid_generation = self
            .grid_generation
            .checked_add(1)
            .ok_or(Error::ObservationLimit)?;
        if let Some(active) = &self.active {
            let old = active.send.borrow().clone();
            active.send.send_replace(Arc::new(Observation {
                sequence: old.sequence,
                grid_generation: self.grid_generation,
                display: old.display.clone(),
                exit: old.exit.clone(),
                error: old.error,
            }));
        }
        Ok(self.grid_generation)
    }
    pub fn deadline(&self) -> Option<Instant> {
        self.active
            .as_ref()
            .and_then(|a| if a.dirty { Some(a.deadline) } else { None })
    }
    pub fn observe(&mut self, terminal: &LiveSession) -> Result<Receiver> {
        self.publish(terminal, true, None, None);
        if let Some(active) = &self.active {
            return Ok(active.send.subscribe());
        }
        let mut cache = RenderCache::new(PANE_BYTES, self.budget.clone());
        let display = Arc::new(
            cache
                .capture(terminal)
                .map_err(|_| Error::ObservationLimit)?,
        );
        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or(Error::ObservationLimit)?;
        let (send, receive) = watch::channel(Arc::new(Observation {
            sequence: self.sequence,
            grid_generation: self.grid_generation,
            display: Some(display),
            exit: None,
            error: None,
        }));
        self.active = Some(Active {
            cache,
            send,
            deadline: Instant::now() + Duration::from_millis(34),
            dirty: false,
        });
        Ok(receive)
    }
    pub fn publish(
        &mut self,
        terminal: &LiveSession,
        force: bool,
        exit: Option<&ExitReport>,
        error: Option<&'static str>,
    ) {
        let Some(active) = &mut self.active else {
            return;
        };
        if active.send.receiver_count() == 0 {
            self.active = None;
            return;
        }
        if !force && (!active.dirty || Instant::now() < active.deadline) {
            return;
        }
        active.dirty = false;
        active.deadline = Instant::now() + Duration::from_millis(34);
        let captured = active.cache.capture(terminal);
        if let Ok(display) = &captured
            && exit.is_none()
            && error.is_none()
            && active
                .send
                .borrow()
                .display
                .as_ref()
                .is_some_and(|old| old.same_display(display))
        {
            return;
        }
        let Some(sequence) = self.sequence.checked_add(1) else {
            self.active = None;
            return;
        };
        self.sequence = sequence;
        let failed = captured.is_err();
        let value = Observation {
            sequence,
            grid_generation: self.grid_generation,
            display: captured.ok().map(Arc::new),
            exit: exit.map(ExitInfo::from),
            error: if failed {
                Some("observation_limit")
            } else {
                error
            },
        };
        active.send.send_replace(Arc::new(value));
        if failed || exit.is_some() {
            self.active = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_terminal::{LiveConfig, QueryContext, ResponseRole};
    fn terminal() -> LiveSession {
        LiveSession::new(
            LiveConfig {
                cols: 12,
                rows: 3,
                scrollback: 8,
                ..LiveConfig::default()
            },
            QueryContext::default(),
            ResponseRole::Owner,
        )
        .unwrap()
    }
    #[tokio::test]
    async fn grid_release_wakes_existing_observers_without_forging_a_terminal_frame() {
        let terminal = terminal();
        let mut publisher = Publisher::new(RenderBudget::default());
        let mut receiver = publisher.observe(&terminal).unwrap();
        let before = receiver.borrow_and_update().clone();
        assert_eq!(publisher.grid_changed().unwrap(), 1);
        receiver.changed().await.unwrap();
        let after = receiver.borrow_and_update().clone();
        assert_eq!(after.grid_generation, 1);
        assert_eq!(after.sequence, before.sequence);
        assert!(Arc::ptr_eq(
            after.display.as_ref().unwrap(),
            before.display.as_ref().unwrap()
        ));
        assert_eq!(publisher.grid_changed().unwrap(), 2);
        drop(receiver);
        publisher.reap();
        let again = publisher.observe(&terminal).unwrap();
        assert_eq!(again.borrow().grid_generation, 2);
    }
    #[tokio::test]
    async fn observers_share_latest_rows_and_last_unsubscribe_releases_cache_without_pty_activity()
    {
        let budget = RenderBudget::default();
        let mut publisher = Publisher::new(budget.clone());
        assert_eq!(budget.used(), 0);
        let mut terminal = terminal();
        let a = publisher.observe(&terminal).unwrap();
        let b = publisher.observe(&terminal).unwrap();
        let first = a.borrow().clone();
        assert!(Arc::ptr_eq(&first, &b.borrow()));
        let sequence = first.sequence;
        terminal.feed(b"hello").unwrap();
        publisher.dirty();
        publisher.publish(&terminal, true, None, None);
        assert!(a.borrow().sequence > sequence);
        assert_eq!(a.borrow().sequence, b.borrow().sequence);
        assert!(Arc::ptr_eq(
            &first.display.as_ref().unwrap().normal.lines[1],
            &a.borrow().display.as_ref().unwrap().normal.lines[1]
        ));
        drop(a);
        drop(b);
        tokio::time::timeout(Duration::from_millis(20), publisher.unobserved())
            .await
            .unwrap();
        publisher.reap();
        assert!(publisher.active.is_none());
        assert!(budget.used() > 0);
        drop(first);
        assert_eq!(budget.used(), 0);
        let sequence = publisher.sequence();
        let next = publisher.observe(&terminal).unwrap();
        assert!(next.borrow().sequence > sequence);
    }
    #[tokio::test]
    async fn observation_budget_failure_closes_only_observers_and_parser_keeps_query_ownership() {
        let mut terminal = terminal();
        let mut probe = RenderCache::default();
        let bytes = probe.capture(&terminal).unwrap().copied_bytes();
        drop(probe);
        let budget = RenderBudget::new(bytes + 1);
        let mut publisher = Publisher::new(budget.clone());
        let mut receiver = publisher.observe(&terminal).unwrap();
        let held = receiver.borrow_and_update().clone();
        terminal.feed(b"changed").unwrap();
        publisher.dirty();
        publisher.publish(&terminal, true, None, None);
        assert!(receiver.has_changed().is_err());
        let failed = receiver.borrow().clone();
        assert_eq!(failed.error, Some("observation_limit"));
        assert!(failed.display.is_none());
        assert!(publisher.active.is_none());
        terminal.feed(b"\x1b[6n").unwrap();
        assert_eq!(terminal.take_responses(), vec!["\x1b[1;8R"]);
        drop(receiver);
        drop(held);
        assert_eq!(budget.used(), 0);
    }
    #[test]
    fn unchanged_ticks_have_no_sequence_increment_and_resume_never_rewinds_a_run() {
        let terminal = terminal();
        let mut publisher = Publisher::resume(RenderBudget::default(), 40);
        let receiver = publisher.observe(&terminal).unwrap();
        assert_eq!(receiver.borrow().sequence, 41);
        publisher.dirty();
        publisher.publish(&terminal, true, None, None);
        assert_eq!(receiver.borrow().sequence, 41);
        assert!(!publisher.active.as_ref().unwrap().dirty);
    }
}
