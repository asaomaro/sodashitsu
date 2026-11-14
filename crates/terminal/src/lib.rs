//! Bounded-input terminal state adoption layer. Not a live pane or xterm replacement.
//! Compatible query replies and metadata are finite-state observations; live PTY ownership is separate.
#![forbid(unsafe_code)]

mod metadata;
mod query;
mod view;
pub use metadata::Metadata;
pub use query::{Appearance, CwdPlatform, HexColor, Palette, QueryContext};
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

/// Reply ownership is independent of character width. Replicas only observe state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResponseRole {
    #[default]
    Owner,
    Replica,
}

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
impl Responses {
    fn push(&mut self, text: String) {
        if self.overflow {
            return;
        }
        if self.entries.len() >= RESPONSE_COUNT || text.len() > RESPONSE_BYTES - self.bytes {
            self.overflow = true;
            return;
        }
        self.bytes += text.len();
        self.entries.push(text);
    }
}
#[derive(Clone)]
struct EventSink(Arc<Mutex<query::State>>);
impl Default for EventSink {
    fn default() -> Self {
        Self::new(QueryContext::default(), ResponseRole::Owner)
    }
}
impl EventSink {
    fn new(context: QueryContext, role: ResponseRole) -> Self {
        Self(Arc::new(Mutex::new(query::State::new(context, role))))
    }
    fn poisoned(&self) -> bool {
        self.0
            .lock()
            .expect("private response lock")
            .responses
            .overflow
    }
    fn take(&self) -> Vec<String> {
        let mut state = self.0.lock().expect("private response lock");
        state.responses.bytes = 0;
        std::mem::take(&mut state.responses.entries)
    }
}
impl EventListener for EventSink {
    fn send_event(&self, event: Event) {
        if let Event::PtyWrite(text) = event {
            let mut state = self.0.lock().expect("private response lock");
            if state.role == ResponseRole::Owner {
                state.responses.push(text);
            }
        }
    }
    fn send_mirror_event(&self, event: alacritty_terminal::term::query::MirrorEvent<'_>) {
        self.0.lock().expect("private response lock").event(event);
    }
}

#[derive(Debug, Clone)]
enum Operation {
    Write(String),
    Resize(Size),
    Context(Box<QueryContext>),
    NotifyAppearance,
}

/// Private, in-memory replay checkpoint; not ANSI, a wire protocol, or persistent data.
#[derive(Clone)]
pub struct Checkpoint {
    config: Config,
    role: ResponseRole,
    initial_context: QueryContext,
    operations: Arc<Vec<Operation>>,
    pending_responses: Responses,
}

/// An isolated, finite input session. Reset or create another for another input batch.
/// The cumulative byte/operation limits deliberately forbid unbounded live use.
/// No child process, PTY, GUI, clipboard access or timer is started.
pub struct Session {
    config: Config,
    initial_context: QueryContext,
    size: Size,
    term: Term<EventSink>,
    parser: Processor,
    events: EventSink,
    operations: Arc<Vec<Operation>>,
    input_bytes: usize,
}
impl Session {
    pub fn new(config: Config) -> Result<Self, Error> {
        Self::new_with_context(config, QueryContext::default())
    }
    pub fn new_with_context(config: Config, context: QueryContext) -> Result<Self, Error> {
        Self::new_with_context_and_role(config, context, ResponseRole::Owner)
    }
    /// Create a finite session with explicit reply ownership and the default context.
    pub fn new_with_role(config: Config, role: ResponseRole) -> Result<Self, Error> {
        Self::new_with_context_and_role(config, QueryContext::default(), role)
    }
    /// Replicas retain terminal state and metadata, but never enqueue query replies.
    pub fn new_with_context_and_role(
        config: Config,
        context: QueryContext,
        role: ResponseRole,
    ) -> Result<Self, Error> {
        let size = config.validate()?;
        let events = EventSink::new(context, role);
        let mut term = Term::new(
            NativeConfig {
                scrolling_history: config.scrollback,
                ..NativeConfig::default()
            },
            &size,
            events.clone(),
        );
        term.enable_mirror_queries();
        term.set_compatibility_width(match config.width {
            WidthProfile::Mirror6 => widths::mirror,
            WidthProfile::Replica11 => widths::replica,
        });
        Ok(Self {
            config,
            initial_context: context,
            size,
            term,
            parser: Processor::new_xterm(),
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
        self.advance_input(text);
        self.healthy()
    }
    fn advance_input(&mut self, text: &str) {
        let bytes = text.as_bytes();
        let mut start = 0;
        let mut i = 0;
        while i + 1 < bytes.len() {
            if bytes[i] == 0xC2 && (0x80..=0x9F).contains(&bytes[i + 1]) {
                self.parser.advance(&mut self.term, &bytes[start..i]);
                // C1 introducers/executes abort an existing string before changing state.
                // ST succeeds; all other sequences start from ground without dispatching a partial body.
                let canonical: &[u8] = match bytes[i + 1] {
                    0x84 => b"\x18\x1bD",
                    0x85 => b"\x18\x1bE",
                    0x88 => b"\x18\x1bH",
                    0x90 => b"\x18\x1bP",
                    0x98 => b"\x18\x1bX",
                    0x9B => b"\x18\x1b[",
                    0x9C => b"\x1b\\",
                    0x9D => b"\x18\x1b]",
                    0x9E => b"\x18\x1b^",
                    0x9F => b"\x18\x1b_",
                    _ => b"\x18",
                };
                self.parser.advance(&mut self.term, canonical);
                i += 2;
                start = i;
            } else {
                i += 1;
            }
        }
        self.parser.advance(&mut self.term, &bytes[start..]);
    }
    pub fn metadata(&self) -> Metadata {
        self.events
            .0
            .lock()
            .expect("private response lock")
            .metadata
            .clone()
    }
    pub fn update_context(&mut self, context: QueryContext) -> Result<(), Error> {
        self.healthy()?;
        if self.events.0.lock().expect("private response lock").context == context {
            return Ok(());
        }
        self.operation_admission()?;
        Arc::make_mut(&mut self.operations).push(Operation::Context(Box::new(context)));
        self.events.0.lock().expect("private response lock").context = context;
        Ok(())
    }
    pub fn notify_appearance_may_have_changed(&mut self) -> Result<(), Error> {
        self.healthy()?;
        if !self
            .events
            .0
            .lock()
            .expect("private response lock")
            .would_notify()
        {
            return Ok(());
        }
        self.operation_admission()?;
        Arc::make_mut(&mut self.operations).push(Operation::NotifyAppearance);
        self.events
            .0
            .lock()
            .expect("private response lock")
            .notify();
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
            role: self.response_role(),
            initial_context: self.initial_context,
            operations: self.operations.clone(),
            pending_responses: self
                .events
                .0
                .lock()
                .expect("private response lock")
                .responses
                .clone(),
        })
    }
    /// Replay the original accepted operations without re-sending diagnostic responses.
    pub fn restore(checkpoint: &Checkpoint) -> Result<Self, Error> {
        let mut restored = Self::new_with_context_and_role(
            checkpoint.config,
            checkpoint.initial_context,
            checkpoint.role,
        )?;
        for op in checkpoint.operations.iter() {
            match op {
                Operation::Write(text) => restored.write(text)?,
                Operation::Resize(size) => restored.resize(size.cols, size.rows)?,
                Operation::Context(context) => restored.update_context(**context)?,
                Operation::NotifyAppearance => restored.notify_appearance_may_have_changed()?,
            }
            restored.take_responses();
        }
        restored
            .events
            .0
            .lock()
            .expect("private response lock")
            .responses = checkpoint.pending_responses.clone();
        // Share the validated immutable operation history after replay, avoiding a retained duplicate.
        restored.operations = checkpoint.operations.clone();
        Ok(restored)
    }
    /// Restore the original Config dimensions, clearing state, budgets and poison.
    pub fn reset(&mut self) {
        *self = Self::new_with_context_and_role(
            self.config,
            self.initial_context,
            self.response_role(),
        )
        .expect("previously validated config");
    }
    pub fn response_role(&self) -> ResponseRole {
        self.events.0.lock().expect("private response lock").role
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
    /// Compatible responses in parser/event order. This finite session does not own a PTY.
    pub fn take_responses(&mut self) -> Vec<String> {
        self.events.take()
    }
    /// Legacy method name; responses now use the compatible query handler.
    #[deprecated(note = "use take_responses; finite compatible replies replace native diagnostics")]
    pub fn take_native_responses(&mut self) -> Vec<String> {
        self.take_responses()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replica_native_events_never_enter_or_overflow_the_response_queue() {
        let sink = EventSink::new(QueryContext::default(), ResponseRole::Replica);
        sink.send_event(Event::PtyWrite("x".repeat(RESPONSE_BYTES + 1)));
        for _ in 0..=RESPONSE_COUNT {
            sink.send_event(Event::PtyWrite("native".into()));
        }
        assert!(!sink.poisoned());
        assert!(sink.take().is_empty());
        let state = sink.0.lock().unwrap();
        assert_eq!(state.responses.bytes, 0);
        assert!(state.responses.entries.is_empty());
    }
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
