//! Bounded-input terminal state adoption layer. Not a live pane or xterm replacement.
//! Native replies are diagnostics and must not be forwarded as compatible PTY replies.
#![forbid(unsafe_code)]

mod view;
mod widths;
pub use view::{Attributes, BufferView, CellData, CellRef, Color, Projection, View};

use alacritty_terminal::{
    Term,
    event::{Event, EventListener},
    grid::Dimensions,
    term::Config as NativeConfig,
    vte::ansi::Processor,
};
use std::sync::{Arc, Mutex};

const RESPONSE_BYTES: usize = 64 * 1024;
const RESPONSE_COUNT: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WidthProfile {
    #[default]
    Mirror6,
    Replica11,
}

/// Limits for a finite input session, not configuration for a live pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub input_bytes: usize,
    pub operations: usize,
    pub allocated_cells: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            input_bytes: 4 * 1024 * 1024,
            operations: 65_536,
            allocated_cells: 2_000_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub cols: usize,
    pub rows: usize,
    pub scrollback: usize,
    pub width: WidthProfile,
    pub limits: Limits,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            cols: 132,
            rows: 43,
            scrollback: 5000,
            width: WidthProfile::Mirror6,
            limits: Limits::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidLimits,
    Dimensions,
    HistoryLimit,
    CellBudget,
    InputBudget,
    OperationBudget,
    /// Owned diagnostic projection would exceed the copied-payload budget.
    ObservationBudget,
    /// The last write may have changed the screen. Reset before further mutations/checkpoint.
    Poisoned,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Error {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Size {
    cols: usize,
    rows: usize,
}
impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}
impl Config {
    fn validate(&self) -> Result<Size, Error> {
        let l = self.limits;
        if l.input_bytes == 0
            || l.input_bytes > 64 * 1024 * 1024
            || l.operations == 0
            || l.operations > 1_000_000
            || l.allocated_cells == 0
            || l.allocated_cells > 48_000_000
        {
            return Err(Error::InvalidLimits);
        }
        if self.scrollback > 10_000 {
            return Err(Error::HistoryLimit);
        }
        self.size(self.cols, self.rows)
    }
    fn size(&self, cols: usize, rows: usize) -> Result<Size, Error> {
        if !(1..=4096).contains(&cols) || !(1..=4096).contains(&rows) {
            return Err(Error::Dimensions);
        }
        let cols = cols.max(2);
        if cols.checked_mul(rows).is_none_or(|n| n > 1_000_000) {
            return Err(Error::Dimensions);
        }
        let cells = rows
            .checked_mul(2)
            .and_then(|n| n.checked_add(self.scrollback))
            .and_then(|n| n.checked_mul(cols));
        if cells.is_none_or(|n| n > self.limits.allocated_cells) {
            return Err(Error::CellBudget);
        }
        Ok(Size { cols, rows })
    }
}

#[derive(Debug, Default, Clone)]
struct Responses {
    entries: Vec<String>,
    bytes: usize,
    overflow: bool,
}
#[derive(Clone, Default)]
struct EventSink(Arc<Mutex<Responses>>);
impl EventSink {
    fn poisoned(&self) -> bool {
        self.0.lock().expect("private response lock").overflow
    }
    fn take(&self) -> Vec<String> {
        let mut q = self.0.lock().expect("private response lock");
        q.bytes = 0;
        std::mem::take(&mut q.entries)
    }
}
impl EventListener for EventSink {
    fn send_event(&self, event: Event) {
        let Event::PtyWrite(text) = event else {
            return;
        };
        let mut q = self.0.lock().expect("private response lock");
        if q.overflow {
            return;
        }
        if q.entries.len() >= RESPONSE_COUNT || text.len() > RESPONSE_BYTES - q.bytes {
            q.overflow = true;
            return;
        }
        q.bytes += text.len();
        q.entries.push(text);
    }
}

#[derive(Debug, Clone)]
enum Operation {
    Write(String),
    Resize(Size),
}

/// Private, in-memory replay checkpoint; not ANSI, a wire protocol, or persistent data.
#[derive(Clone)]
pub struct Checkpoint {
    config: Config,
    operations: Arc<Vec<Operation>>,
    pending_responses: Responses,
}

/// An isolated, finite input session. Reset or create another for another input batch.
/// The cumulative byte/operation limits deliberately forbid unbounded live use.
/// No child process, PTY, GUI, clipboard access or timer is started.
pub struct Session {
    config: Config,
    size: Size,
    term: Term<EventSink>,
    parser: Processor,
    events: EventSink,
    operations: Arc<Vec<Operation>>,
    input_bytes: usize,
}
impl Session {
    pub fn new(config: Config) -> Result<Self, Error> {
        let size = config.validate()?;
        let events = EventSink::default();
        let mut term = Term::new(
            NativeConfig {
                scrolling_history: config.scrollback,
                ..NativeConfig::default()
            },
            &size,
            events.clone(),
        );
        term.set_compatibility_extensions(true);
        term.set_compatibility_width(match config.width {
            WidthProfile::Mirror6 => widths::mirror,
            WidthProfile::Replica11 => widths::replica,
        });
        Ok(Self {
            config,
            size,
            term,
            parser: Processor::new(),
            events,
            operations: Arc::default(),
            input_bytes: 0,
        })
    }
    fn healthy(&self) -> Result<(), Error> {
        if self.events.poisoned() {
            Err(Error::Poisoned)
        } else {
            Ok(())
        }
    }
    fn operation_admission(&self) -> Result<(), Error> {
        if self.operations.len() >= self.config.limits.operations {
            Err(Error::OperationBudget)
        } else {
            Ok(())
        }
    }
    /// All admission errors leave the state unchanged. Poisoned is a partial-write error.
    pub fn write(&mut self, text: &str) -> Result<(), Error> {
        self.healthy()?;
        if text.is_empty() {
            return Ok(());
        }
        if text.len() > self.config.limits.input_bytes - self.input_bytes {
            return Err(Error::InputBudget);
        }
        self.operation_admission()?;
        Arc::make_mut(&mut self.operations).push(Operation::Write(text.to_owned()));
        self.input_bytes += text.len();
        self.parser.advance(&mut self.term, text.as_bytes());
        self.healthy()
    }
    pub fn resize(&mut self, cols: usize, rows: usize) -> Result<(), Error> {
        self.healthy()?;
        let size = self.config.size(cols, rows)?;
        if size == self.size {
            return Ok(());
        }
        self.operation_admission()?;
        Arc::make_mut(&mut self.operations).push(Operation::Resize(size));
        self.term.resize_with_reflow(size, false);
        self.size = size;
        Ok(())
    }
    pub fn checkpoint(&self) -> Result<Checkpoint, Error> {
        self.healthy()?;
        Ok(Checkpoint {
            config: self.config,
            operations: self.operations.clone(),
            pending_responses: self.events.0.lock().expect("private response lock").clone(),
        })
    }
    /// Replay the original accepted operations without re-sending diagnostic responses.
    pub fn restore(checkpoint: &Checkpoint) -> Result<Self, Error> {
        let mut restored = Self::new(checkpoint.config)?;
        for op in checkpoint.operations.iter() {
            match op {
                Operation::Write(text) => restored.write(text)?,
                Operation::Resize(size) => restored.resize(size.cols, size.rows)?,
            }
            restored.take_native_responses();
        }
        *restored.events.0.lock().expect("private response lock") =
            checkpoint.pending_responses.clone();
        // Share the validated immutable operation history after replay, avoiding a retained duplicate.
        restored.operations = checkpoint.operations.clone();
        Ok(restored)
    }
    /// Restore the original Config dimensions, clearing state, budgets and poison.
    pub fn reset(&mut self) {
        *self = Self::new(self.config).expect("previously validated config");
    }
    pub fn dimensions(&self) -> (usize, usize) {
        (self.size.cols, self.size.rows)
    }
    pub fn accepted_input_bytes(&self) -> usize {
        self.input_bytes
    }
    pub fn operation_count(&self) -> usize {
        self.operations.len()
    }
    pub fn is_poisoned(&self) -> bool {
        self.events.poisoned()
    }
    /// Native diagnostic output; NOT the legacy Mirror's compatible PTY replies.
    pub fn take_native_responses(&mut self) -> Vec<String> {
        self.events.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn budgets_preserve_grid_and_parser_state() {
        let config = Config {
            cols: 8,
            rows: 3,
            scrollback: 8,
            limits: Limits {
                input_bytes: 6,
                operations: 2,
                allocated_cells: 200,
            },
            ..Config::default()
        };
        let mut s = Session::new(config).unwrap();
        s.write("ab").unwrap();
        let before = s.term.grid().clone();
        assert_eq!(s.write("12345"), Err(Error::InputBudget));
        assert_eq!(s.resize(40, 3), Err(Error::CellBudget));
        assert_eq!(s.term.grid(), &before);
        assert_eq!(s.accepted_input_bytes(), 2);
        s.write("cd").unwrap();
        assert_eq!(s.resize(7, 3), Err(Error::OperationBudget));
        assert_eq!(s.dimensions(), (8, 3));
        assert_eq!(s.write(""), Ok(()));
        assert_eq!(s.resize(8, 3), Ok(()));
        s.reset();
        assert_eq!(s.operation_count(), 0);
        assert_eq!(s.accepted_input_bytes(), 0);
    }
    #[test]
    fn event_byte_and_count_caps_are_sticky() {
        let sink = EventSink::default();
        sink.send_event(Event::PtyWrite("x".repeat(RESPONSE_BYTES)));
        sink.send_event(Event::PtyWrite("x".into()));
        assert!(sink.poisoned());
        assert_eq!(sink.take()[0].len(), RESPONSE_BYTES);
        assert!(sink.poisoned());
        let sink = EventSink::default();
        for _ in 0..RESPONSE_COUNT {
            sink.send_event(Event::PtyWrite(String::new()));
        }
        sink.send_event(Event::PtyWrite(String::new()));
        assert!(sink.poisoned());
        assert_eq!(sink.take().len(), RESPONSE_COUNT);
    }
}
