//! Continuous native terminal input without an accumulated replay journal.
use crate::{Config, Error, Limits, Metadata, QueryContext, ResponseRole, Session, View};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveConfig {
    pub cols: usize,
    pub rows: usize,
    pub scrollback: usize,
    pub allocated_cells: usize,
    pub max_chunk_bytes: usize,
}
impl Default for LiveConfig {
    fn default() -> Self {
        Self {
            cols: 132,
            rows: 43,
            scrollback: 5000,
            allocated_cells: 2_000_000,
            max_chunk_bytes: 8192,
        }
    }
}
/// A bounded live state. The caller owns its PTY, response delivery and deadline timer.
/// Retains parser/grid state, never a journal of accepted bytes or operations.
pub struct LiveSession {
    session: Session,
    max_chunk_bytes: usize,
}
impl LiveSession {
    pub fn new(
        config: LiveConfig,
        context: QueryContext,
        role: ResponseRole,
    ) -> Result<Self, Error> {
        if !(1..=65536).contains(&config.max_chunk_bytes) {
            return Err(Error::InvalidLimits);
        }
        let session = Session::new_with_context_and_role(
            Config {
                cols: config.cols,
                rows: config.rows,
                scrollback: config.scrollback,
                limits: Limits {
                    allocated_cells: config.allocated_cells,
                    ..Limits::default()
                },
            },
            context,
            role,
        )?;
        Ok(Self {
            session,
            max_chunk_bytes: config.max_chunk_bytes,
        })
    }
    /// Oversize is rejected before mutations. Poisoned can report partial parser mutations.
    pub fn feed(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.session.healthy()?;
        if bytes.len() > self.max_chunk_bytes {
            return Err(Error::ChunkBudget);
        }
        self.flush_expired(Instant::now())?;
        self.session.advance_input(bytes);
        self.session.healthy()
    }
    /// End the byte stream, applying a synchronized update even before its deadline.
    /// Unterminated OSC/DCS are not committed by ending synchronized rendering.
    pub fn finish_input(&mut self) -> Result<(), Error> {
        self.session.healthy()?;
        if self.next_deadline().is_some() {
            self.session.parser.stop_sync(&mut self.session.term);
        }
        self.session.healthy()
    }
    /// Validate a paired host resize before changing the real PTY.
    pub fn validate_resize(&self, cols: usize, rows: usize) -> Result<(), Error> {
        self.session.healthy()?;
        self.session.config.size(cols, rows).map(|_| ())
    }
    pub fn resize(&mut self, cols: usize, rows: usize) -> Result<(), Error> {
        self.session.healthy()?;
        let size = self.session.config.size(cols, rows)?;
        if size != self.session.size {
            self.session.apply_resize(size);
        }
        Ok(())
    }
    pub fn update_context(&mut self, context: QueryContext) -> Result<(), Error> {
        self.session.healthy()?;
        self.session.apply_context(context)
    }
    /// Drive this deadline from the owner event loop, including while output is idle.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.session.parser.sync_timeout().sync_timeout()
    }
    /// Returns whether an expired synchronized update was applied.
    pub fn flush_expired(&mut self, now: Instant) -> Result<bool, Error> {
        self.session.healthy()?;
        if self.next_deadline().is_some_and(|deadline| deadline <= now) {
            self.session.parser.stop_sync(&mut self.session.term);
            self.session.healthy()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    pub fn view(&self) -> View<'_> {
        self.session.view()
    }
    pub fn metadata(&self) -> Metadata {
        self.session.metadata()
    }
    pub fn dimensions(&self) -> (usize, usize) {
        self.session.dimensions()
    }
    pub fn response_role(&self) -> ResponseRole {
        self.session.response_role()
    }
    /// Ownership of these bytes moves to the caller; it must deliver or explicitly fail them.
    pub fn take_responses(&mut self) -> Vec<String> {
        self.session.take_responses()
    }
    pub fn is_poisoned(&self) -> bool {
        self.session.is_poisoned()
    }
    pub fn reset(&mut self) {
        self.session.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuous_input_exceeds_finite_budgets_without_retaining_journal() {
        let mut session = LiveSession::new(
            LiveConfig {
                cols: 12,
                rows: 3,
                scrollback: 8,
                max_chunk_bytes: 65536,
                ..LiveConfig::default()
            },
            QueryContext::default(),
            ResponseRole::Owner,
        )
        .unwrap();
        let bytes = vec![b'x'; 65536];
        for _ in 0..1025 {
            session.feed(&bytes).unwrap();
        }
        for _ in 0..1_000_001 {
            session.feed(b"\r").unwrap();
        }
        assert_eq!(session.session.accepted_input_bytes(), 0);
        assert_eq!(session.session.operation_count(), 0);
        assert!(session.session.operations.is_empty());
        assert!(session.view().normal().history_lines() <= 8);
        assert!(session.take_responses().is_empty());
        for columns in [10, 12].into_iter().cycle().take(70_000) {
            session.resize(columns, 3).unwrap();
            session.update_context(QueryContext::default()).unwrap();
        }
        assert_eq!(session.session.operation_count(), 0);
    }
}
