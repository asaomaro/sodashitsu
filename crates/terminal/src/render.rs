//! Current semantic display observations. Application VT is parsed only by the owner.
//! The cache retains current rows, never an output journal or a replay checkpoint.
use crate::{BufferView, Error, LiveSession, ProgressState};
use alacritty_terminal::{
    grid::RowStamp,
    index::Line,
    term::{
        TermMode,
        cell::{Flags, Hyperlink},
    },
    vte::ansi::{Color, CursorShape, NamedColor},
};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::{
    collections::hash_map::Entry,
    mem::size_of,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

mod images;
pub use images::RenderGraphics;

pub const PANE_BYTES: usize = 16 * 1024 * 1024;

// Cell edits can leave only one half of a wide glyph in the native grid.
// Semantic display rows expose complete glyphs; an incomplete half is a blank
// column. This is independent of any renderer and leaves diagnostics unchanged.
fn incomplete_wide(buffer: BufferView<'_>, line: i32, column: usize, width: u8) -> bool {
    match width {
        2 => buffer
            .cell(line, column + 1)
            .is_none_or(|cell| cell.width() != 0),
        0 => column
            .checked_sub(1)
            .and_then(|x| buffer.cell(line, x))
            .is_none_or(|cell| cell.width() != 2),
        _ => false,
    }
}

pub const SERVER_BYTES: usize = 128 * 1024 * 1024;
const GRAPHICS_BYTES: usize = 8 * 1024 * 1024;

/// Budget covers copied row payload and owned row structs, not allocator RSS.
/// All snapshots share the row charge until the last Arc is dropped.
#[derive(Clone, Debug)]
pub struct RenderBudget {
    rows: Arc<Budget>,
    graphics: Arc<Budget>,
}
#[derive(Debug)]
struct Budget {
    maximum: usize,
    used: AtomicUsize,
}
impl Default for RenderBudget {
    fn default() -> Self {
        Self::new(SERVER_BYTES)
    }
}
impl RenderBudget {
    pub fn new(maximum: usize) -> Self {
        Self {
            rows: Budget::new(maximum),
            graphics: Budget::new(GRAPHICS_BYTES),
        }
    }
    pub fn used(&self) -> usize {
        self.rows.used.load(Ordering::Relaxed)
    }
}
impl Budget {
    fn new(maximum: usize) -> Arc<Self> {
        Arc::new(Self {
            maximum,
            used: AtomicUsize::new(0),
        })
    }

    fn reserve(self: &Arc<Self>, bytes: usize) -> Result<Charge, Error> {
        self.used
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                n.checked_add(bytes).filter(|n| *n <= self.maximum)
            })
            .map_err(|_| Error::ObservationBudget)?;
        Ok(Charge {
            budget: self.clone(),
            bytes,
        })
    }
}
#[derive(Debug)]
struct Charge {
    budget: Arc<Budget>,
    bytes: usize,
}
impl Drop for Charge {
    fn drop(&mut self) {
        self.budget.used.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderColor {
    Indexed(u8),
    Rgb([u8; 3]),
    Foreground,
    Background,
    Cursor,
    Dim(u8),
    BrightForeground,
    DimForeground,
}
fn named_color(n: NamedColor) -> RenderColor {
    match n {
        NamedColor::Foreground => RenderColor::Foreground,
        NamedColor::Background => RenderColor::Background,
        NamedColor::Cursor => RenderColor::Cursor,
        NamedColor::BrightForeground => RenderColor::BrightForeground,
        NamedColor::DimForeground => RenderColor::DimForeground,
        _ if (n as u16) < 16 => RenderColor::Indexed(n as u8),
        _ => RenderColor::Dim((n as u16 - NamedColor::DimBlack as u16) as u8),
    }
}
fn color(c: Color) -> RenderColor {
    match c {
        Color::Spec(c) => RenderColor::Rgb([c.r, c.g, c.b]),
        Color::Indexed(i) => RenderColor::Indexed(i),
        Color::Named(n) => named_color(n),
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Underline {
    None,
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    pub foreground: RenderColor,
    pub background: RenderColor,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub underline_color: Option<RenderColor>,
    pub underline: Underline,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub blink: bool,
    pub overline: bool,
    pub inverse: bool,
    pub hidden: bool,
    pub strikethrough: bool,
}
impl Style {
    fn read(cell: crate::CellRef<'_>) -> Self {
        let cell = cell.0;
        let f = cell.flags();
        let underline = if f.contains(Flags::DOUBLE_UNDERLINE) {
            Underline::Double
        } else if f.contains(Flags::UNDERCURL) {
            Underline::Curly
        } else if f.contains(Flags::DOTTED_UNDERLINE) {
            Underline::Dotted
        } else if f.contains(Flags::DASHED_UNDERLINE) {
            Underline::Dashed
        } else if f.contains(Flags::UNDERLINE) {
            Underline::Single
        } else {
            Underline::None
        };
        Self {
            foreground: color(cell.fg()),
            background: color(cell.bg()),
            underline_color: cell.underline_color().map(color),
            underline,
            bold: f.contains(Flags::BOLD),
            dim: f.contains(Flags::DIM),
            italic: f.contains(Flags::ITALIC),
            blink: f.contains(Flags::BLINK),
            overline: f.contains(Flags::OVERLINE),
            inverse: f.contains(Flags::INVERSE),
            hidden: f.contains(Flags::HIDDEN),
            strikethrough: f.contains(Flags::STRIKEOUT),
        }
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleSpan {
    /// First column using this style, inclusive; next span or end of row ends it.
    pub column: usize,
    pub style: Style,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub hyperlink: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct RenderRow {
    /// Opaque transport cache reference, not a pane/workspace/entity identifier.
    pub key: String,
    pub text: String,
    /// One packed entry per column: (UTF8 byte length << 2) | width (0, 1, 2).
    pub cells: Vec<u16>,
    pub styles: Vec<StyleSpan>,
    pub wrapped: bool,
    pub wide_wrap_pad: bool,
    #[serde(skip)]
    graphics: Option<Box<images::GraphicsRow>>,
    #[serde(skip)]
    charge: Charge,
}
impl RenderRow {
    pub fn copied_bytes(&self) -> usize {
        self.charge.bytes
    }
}
#[derive(Debug, Serialize)]
pub struct RenderBuffer {
    pub history: usize,
    pub cursor: (usize, usize),
    /// History oldest first, followed by visible screen rows.
    pub lines: Vec<Arc<RenderRow>>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputModes {
    pub application_cursor: bool,
    pub application_keypad: bool,
    pub bracketed_paste: bool,
    pub focus_reporting: bool,
    pub mouse_click: bool,
    pub mouse_motion: bool,
    pub mouse_drag: bool,
    pub mouse_sgr: bool,
    pub mouse_utf8: bool,
    pub alternate_scroll: bool,
    pub line_feed_new_line: bool,
    pub disambiguate_escape_codes: bool,
    pub report_event_types: bool,
    pub report_alternate_keys: bool,
    pub report_all_keys_as_escape: bool,
    pub report_associated_text: bool,
}
impl InputModes {
    pub(crate) fn read(m: TermMode) -> Self {
        Self {
            application_cursor: m.contains(TermMode::APP_CURSOR),
            application_keypad: m.contains(TermMode::APP_KEYPAD),
            bracketed_paste: m.contains(TermMode::BRACKETED_PASTE),
            focus_reporting: m.contains(TermMode::FOCUS_IN_OUT),
            mouse_click: m.contains(TermMode::MOUSE_REPORT_CLICK),
            mouse_motion: m.contains(TermMode::MOUSE_MOTION),
            mouse_drag: m.contains(TermMode::MOUSE_DRAG),
            mouse_sgr: m.contains(TermMode::SGR_MOUSE),
            mouse_utf8: m.contains(TermMode::UTF8_MOUSE),
            alternate_scroll: m.contains(TermMode::ALTERNATE_SCROLL),
            line_feed_new_line: m.contains(TermMode::LINE_FEED_NEW_LINE),
            disambiguate_escape_codes: m.contains(TermMode::DISAMBIGUATE_ESC_CODES),
            report_event_types: m.contains(TermMode::REPORT_EVENT_TYPES),
            report_alternate_keys: m.contains(TermMode::REPORT_ALTERNATE_KEYS),
            report_all_keys_as_escape: m.contains(TermMode::REPORT_ALL_KEYS_AS_ESC),
            report_associated_text: m.contains(TermMode::REPORT_ASSOCIATED_TEXT),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Block,
    Underline,
    Beam,
    HollowBlock,
    Hidden,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cursor {
    pub visible: bool,
    pub shape: Shape,
    pub blinking: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressKind {
    Normal,
    Error,
    Indeterminate,
    Paused,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderMetadata {
    pub title: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub cwd_uri: Option<String>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub progress: Option<(ProgressKind, Option<u8>)>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostPalette {
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub cursor: [u8; 3],
    pub ansi: Vec<[u8; 3]>,
}
impl From<crate::Palette> for HostPalette {
    fn from(palette: crate::Palette) -> Self {
        let rgb = |c: crate::Rgb| [c.r, c.g, c.b];
        Self {
            foreground: rgb(palette.foreground),
            background: rgb(palette.background),
            cursor: rgb(palette.cursor),
            ansi: palette.ansi.into_iter().map(rgb).collect(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderLimits {
    pub min_columns: usize,
    pub max_columns: usize,
    pub max_rows: usize,
    pub visible_cells: usize,
    pub allocated_cells: usize,
    pub scrollback: usize,
}
#[derive(Debug, Serialize)]
pub struct RenderSnapshot {
    pub cols: usize,
    pub rows: usize,
    pub host_palette: HostPalette,
    pub limits: RenderLimits,
    pub normal: RenderBuffer,
    pub alternate: RenderBuffer,
    pub alternate_active: bool,
    pub cursor: Cursor,
    pub input: InputModes,
    pub palette: Vec<(RenderColor, [u8; 3])>,
    pub metadata: RenderMetadata,
}
impl RenderSnapshot {
    /// O(rows) cheap identity comparison, without reading/reallocating all cell text.
    pub fn same_display(&self, other: &Self) -> bool {
        fn same_buffer(a: &RenderBuffer, b: &RenderBuffer) -> bool {
            a.history == b.history
                && a.cursor == b.cursor
                && a.lines.len() == b.lines.len()
                && a.lines.iter().zip(&b.lines).all(|(a, b)| Arc::ptr_eq(a, b))
        }
        self.cols == other.cols
            && self.rows == other.rows
            && self.alternate_active == other.alternate_active
            && self.cursor == other.cursor
            && self.input == other.input
            && self.host_palette == other.host_palette
            && self.limits == other.limits
            && self.palette == other.palette
            && self.metadata == other.metadata
            && same_buffer(&self.normal, &other.normal)
            && same_buffer(&self.alternate, &other.alternate)
    }
    pub fn copied_bytes(&self) -> usize {
        self.normal
            .lines
            .iter()
            .chain(&self.alternate.lines)
            .map(|r| r.copied_bytes())
            .sum()
    }
}
struct CachedRow {
    row: Arc<RenderRow>,
    generation: u64,
}

/// Caller creates lazily on first observer and drops after the last observer leaves.
pub struct RenderCache {
    maximum: usize,
    budget: RenderBudget,
    // The grid generates these stamps internally. No wire keys enter this table.
    rows: FxHashMap<RowStamp, CachedRow>,
    generation: u64,
}
impl Default for RenderCache {
    fn default() -> Self {
        Self::new(PANE_BYTES, RenderBudget::default())
    }
}
impl RenderCache {
    pub fn new(maximum: usize, budget: RenderBudget) -> Self {
        Self {
            maximum,
            budget,
            rows: FxHashMap::default(),
            generation: 0,
        }
    }
    pub fn cached_rows(&self) -> usize {
        self.rows.len()
    }
    pub fn capture(&mut self, terminal: &LiveSession) -> Result<RenderSnapshot, Error> {
        let view = terminal.view();
        let term = &view.session.term;
        let host_palette = view
            .session
            .events
            .0
            .lock()
            .map_err(|_| Error::Poisoned)?
            .context
            .palette
            .into();
        let config = &view.session.config;
        let limits = RenderLimits {
            min_columns: 2,
            max_columns: crate::MAX_DIMENSION,
            max_rows: crate::MAX_DIMENSION,
            visible_cells: crate::MAX_VISIBLE_CELLS,
            allocated_cells: config.limits.allocated_cells,
            scrollback: config.scrollback,
        };
        // Keep the table's allocation across captures. Keeping it local until
        // both buffers succeed also releases all cached rows on capture failure.
        let mut cached = std::mem::take(&mut self.rows);
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            cached.clear();
        }
        let mut used = 0;
        let has_images = term.has_inline_images();
        let normal = self.buffer(view.normal(), &mut cached, &mut used, has_images)?;
        let alternate = self.buffer(view.alternate(), &mut cached, &mut used, has_images)?;
        cached.retain(|_, row| row.generation == self.generation);
        if cached.capacity() > cached.len() * 4 {
            cached.shrink_to_fit();
        }
        let style = term.cursor_style();
        let cursor = Cursor {
            visible: term.mode().contains(TermMode::SHOW_CURSOR),
            blinking: style.blinking,
            shape: match style.shape {
                CursorShape::Block => Shape::Block,
                CursorShape::Underline => Shape::Underline,
                CursorShape::Beam => Shape::Beam,
                CursorShape::HollowBlock => Shape::HollowBlock,
                CursorShape::Hidden => Shape::Hidden,
            },
        };
        let mut palette = Vec::new();
        for index in 0..alacritty_terminal::term::color::COUNT {
            if let Some(c) = term.colors()[index] {
                let key = match index {
                    0..=255 => RenderColor::Indexed(index as u8),
                    256 => RenderColor::Foreground,
                    257 => RenderColor::Background,
                    258 => RenderColor::Cursor,
                    259..=266 => RenderColor::Dim((index - 259) as u8),
                    267 => RenderColor::BrightForeground,
                    _ => RenderColor::DimForeground,
                };
                palette.push((key, [c.r, c.g, c.b]));
            }
        }
        let metadata = terminal.metadata();
        let metadata = RenderMetadata {
            title: metadata.title().to_owned(),
            cwd_uri: metadata.cwd().map(|c| c.uri().to_owned()),
            progress: metadata.progress().map(|p| {
                (
                    match p.state() {
                        ProgressState::Normal => ProgressKind::Normal,
                        ProgressState::Error => ProgressKind::Error,
                        ProgressState::Indeterminate => ProgressKind::Indeterminate,
                        ProgressState::Paused => ProgressKind::Paused,
                    },
                    p.percent(),
                )
            }),
        };
        let (cols, rows) = terminal.dimensions();
        self.rows = cached;
        Ok(RenderSnapshot {
            cols,
            rows,
            host_palette,
            limits,
            normal,
            alternate,
            alternate_active: view.alternate_active(),
            cursor,
            input: InputModes::read(*term.mode()),
            palette,
            metadata,
        })
    }
    fn buffer(
        &self,
        buffer: BufferView<'_>,
        cached: &mut FxHashMap<RowStamp, CachedRow>,
        used: &mut usize,
        has_images: bool,
    ) -> Result<RenderBuffer, Error> {
        let mut lines = Vec::with_capacity(buffer.line_range().len());
        for y in buffer.line_range() {
            let stamp = buffer.grid[Line(y)].stamp();
            let entry = match cached.entry(stamp) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(CachedRow {
                    row: Arc::new(self.row(
                        buffer,
                        y,
                        stamp,
                        self.maximum.saturating_sub(*used),
                        has_images,
                    )?),
                    generation: self.generation,
                }),
            };
            *used = used
                .checked_add(entry.row.copied_bytes())
                .ok_or(Error::ObservationBudget)?;
            if *used > self.maximum {
                return Err(Error::ObservationBudget);
            }
            entry.generation = self.generation;
            lines.push(entry.row.clone());
        }
        Ok(RenderBuffer {
            history: buffer.history_lines(),
            cursor: buffer.cursor(),
            lines,
        })
    }
    fn row(
        &self,
        buffer: BufferView<'_>,
        y: i32,
        stamp: RowStamp,
        remaining: usize,
        has_images: bool,
    ) -> Result<RenderRow, Error> {
        // First measure without allocating per-cell strings or duplicating a shared hyperlink.
        let mut text_bytes = 0usize;
        let mut spans = 0usize;
        let mut link_bytes = 0usize;
        let mut previous: Option<(Style, Option<Hyperlink>)> = None;
        for x in 0..buffer.columns() {
            let cell = buffer.cell(y, x).ok_or(Error::Dimensions)?;
            let length = if incomplete_wide(buffer, y, x, cell.width()) {
                1
            } else {
                usize::from(cell.width() != 0) * cell.character().len_utf8()
                    + cell.zero_width().map(char::len_utf8).sum::<usize>()
            };
            if length > (u16::MAX >> 2) as usize {
                return Err(Error::ObservationBudget);
            }
            text_bytes = text_bytes
                .checked_add(length)
                .ok_or(Error::ObservationBudget)?;
            let current = (Style::read(cell), cell.0.hyperlink());
            if previous.as_ref() != Some(&current) {
                spans += 1;
                link_bytes = link_bytes
                    .checked_add(current.1.as_ref().map_or(0, |h| h.uri().len()))
                    .ok_or(Error::ObservationBudget)?;
                previous = Some(current);
            }
        }
        let key = stamp.token();
        let bytes = size_of::<RenderRow>()
            .checked_add(key.len())
            .and_then(|n| n.checked_add(text_bytes))
            .and_then(|n| n.checked_add(buffer.columns().checked_mul(size_of::<u16>())?))
            .and_then(|n| n.checked_add(spans.checked_mul(size_of::<StyleSpan>())?))
            .and_then(|n| n.checked_add(link_bytes))
            .ok_or(Error::ObservationBudget)?;
        if bytes > remaining {
            return Err(Error::ObservationBudget);
        }
        let charge = self.budget.rows.reserve(bytes)?;
        let mut text = String::with_capacity(text_bytes);
        let mut cells = Vec::with_capacity(buffer.columns());
        let mut styles = Vec::with_capacity(spans);
        previous = None;
        for x in 0..buffer.columns() {
            let cell = buffer.cell(y, x).ok_or(Error::Dimensions)?;
            let start = text.len();
            let width = if incomplete_wide(buffer, y, x, cell.width()) {
                text.push(' ');
                1
            } else {
                if cell.width() != 0 {
                    text.push(cell.character());
                }
                text.extend(cell.zero_width());
                cell.width()
            };
            cells.push((((text.len() - start) as u16) << 2) | u16::from(width));
            let current = (Style::read(cell), cell.0.hyperlink());
            if previous.as_ref() != Some(&current) {
                styles.push(StyleSpan {
                    column: x,
                    style: current.0,
                    hyperlink: current.1.as_ref().map(|h| h.uri().to_owned()),
                });
                previous = Some(current);
            }
        }
        Ok(RenderRow {
            key,
            text,
            cells,
            styles,
            wrapped: buffer.wrapped(y).unwrap_or(false),
            wide_wrap_pad: buffer.cell(y, buffer.columns() - 1).is_some_and(|cell| {
                cell.0
                    .flags()
                    .contains(Flags::WRAPLINE | Flags::LEADING_WIDE_CHAR_SPACER)
                    && cell.character() == ' '
                    && cell.zero_width().next().is_none()
            }),
            graphics: if has_images {
                images::GraphicsRow::capture(buffer, y, &self.budget.graphics)
            } else {
                None
            },
            charge,
        })
    }
}
