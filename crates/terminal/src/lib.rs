//! Finite native terminal state and bounded responses. Live PTY ownership is separate.
#![forbid(unsafe_code)]

mod context;
mod events;
mod live;
mod metadata;
pub mod render;
pub use live::{LiveConfig, LiveSession};
mod view;
pub use context::{Appearance, CellPixels, InvalidCellPixels, Palette, QueryContext, Rgb};
pub use metadata::{CwdHint, InvalidMetadata, Metadata, Progress, ProgressHint, ProgressState};
pub use view::{Attributes, BufferView, CellData, CellRef, Color, Projection, View};

use alacritty_terminal::{
    Term,
    event::{Event, EventListener},
    grid::Dimensions,
    term::Config as NativeConfig,
    vte::ansi::Processor,
};
use std::sync::{Arc, Mutex};

pub(crate) const MAX_DIMENSION: usize = 4096;
pub(crate) const MAX_VISIBLE_CELLS: usize = 1_000_000;

const RESPONSE_BYTES: usize = 64 * 1024;
const RESPONSE_COUNT: usize = 1024;

/// Reply ownership is independent of character width. Replicas only observe state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResponseRole {
    #[default]
    Owner,
    Replica,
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
    pub limits: Limits,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            cols: 132,
            rows: 43,
            scrollback: 5000,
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
    /// A live input chunk exceeds its per-call budget; state is unchanged.
    ChunkBudget,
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
        if self.scrollback > 100_000 {
            return Err(Error::HistoryLimit);
        }
        self.size(self.cols, self.rows)
    }
    fn size(&self, cols: usize, rows: usize) -> Result<Size, Error> {
        if !(1..=MAX_DIMENSION).contains(&cols) || !(1..=MAX_DIMENSION).contains(&rows) {
            return Err(Error::Dimensions);
        }
        let cols = cols.max(2);
        if cols.checked_mul(rows).is_none_or(|n| n > MAX_VISIBLE_CELLS) {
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
struct EventSink(Arc<Mutex<events::State>>);

/// Reads the current OSC directory without borrowing the terminal parser.
#[derive(Clone)]
pub struct CwdReader {
    sink: EventSink,
}

impl CwdReader {
    pub fn get(&self) -> Option<CwdHint> {
        self.sink.0.lock().ok()?.metadata.cwd().cloned()
    }
}
impl Default for EventSink {
    fn default() -> Self {
        Self::new(
            QueryContext::default(),
            ResponseRole::Owner,
            Size {
                cols: 132,
                rows: 43,
            },
        )
    }
}
impl EventSink {
    fn new(context: QueryContext, role: ResponseRole, size: Size) -> Self {
        Self(Arc::new(Mutex::new(events::State::new(
            context, role, size,
        ))))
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
    fn take_clipboard_write(&self) -> Option<String> {
        self.0
            .lock()
            .expect("private response lock")
            .metadata
            .take_pending_clipboard()
    }
}
impl EventListener for EventSink {
    fn send_event(&self, event: Event) {
        self.0.lock().expect("private response lock").event(event);
    }
    fn host_color(&self, index: usize) -> Option<Rgb> {
        self.0.lock().ok()?.context.palette.color(index)
    }
    fn graphics_healthy(&self) -> bool {
        self.0.lock().is_ok_and(|state| !state.responses.overflow)
    }
}

#[derive(Debug, Clone)]
enum Operation {
    Write(String),
    Resize(Size),
    Context(Box<QueryContext>),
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
        let events = EventSink::new(context, role, size);
        let mut term = Term::new(
            NativeConfig {
                scrolling_history: config.scrollback,
                kitty_keyboard: true,
                ..NativeConfig::default()
            },
            &size,
            events.clone(),
        );
        term.set_sixel_cell_pixels(
            context
                .cell_pixels
                .map(|cell| (cell.width(), cell.height())),
        );
        Ok(Self {
            config,
            initial_context: context,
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
        self.advance_input(text.as_bytes());
        self.healthy()
    }
    fn advance_input(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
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
        self.apply_context(context)
    }
    fn apply_context(&mut self, context: QueryContext) -> Result<(), Error> {
        self.term.set_sixel_cell_pixels(
            context
                .cell_pixels
                .map(|cell| (cell.width(), cell.height())),
        );
        let reporting = self.term.color_scheme_reporting();
        self.events
            .0
            .lock()
            .expect("private response lock")
            .update_context(context, reporting);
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
        self.apply_resize(size);
        Ok(())
    }
    fn apply_resize(&mut self, size: Size) {
        self.term.resize(size);
        self.events.0.lock().expect("private response lock").size = size;
        self.size = size;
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
    /// Terminal responses in parser/event order. This finite session does not own a PTY.
    pub fn take_responses(&mut self) -> Vec<String> {
        self.events.take()
    }
    /// Drains the most recent OSC 52 clipboard store payload, if any, without clearing `metadata().clipboard()`.
    pub fn take_clipboard_write(&mut self) -> Option<String> {
        self.events.take_clipboard_write()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn graphics_listener_reads_current_palette_and_response_health() {
        let sink = EventSink::default();
        let color = Rgb { r: 3, g: 7, b: 11 };
        sink.0.lock().unwrap().context.palette.background = color;
        assert_eq!(
            sink.host_color(alacritty_terminal::vte::ansi::NamedColor::Background as usize),
            Some(color)
        );
        assert!(sink.graphics_healthy());
        sink.send_event(Event::PtyWrite("x".repeat(RESPONSE_BYTES + 1)));
        assert!(!sink.graphics_healthy());
    }
    #[test]
    fn replica_native_events_never_enter_or_overflow_the_response_queue() {
        let sink = EventSink::new(
            QueryContext::default(),
            ResponseRole::Replica,
            Size {
                cols: 132,
                rows: 43,
            },
        );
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
