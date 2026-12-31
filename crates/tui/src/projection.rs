//! Validate one transaction before publishing any of its rows.
use serde::{Deserialize, Deserializer, de};
use sodashitsu_protocol::pane_invocation::{Target, parse_id};
use sodashitsu_terminal::render::{
    Cursor, HostPalette, InputModes, ProgressKind, RenderColor, RenderLimits, RenderMetadata,
    StyleSpan,
};
use std::{
    collections::HashMap,
    fmt,
    hash::{Hash, Hasher},
    mem::size_of,
    sync::Arc,
};
use unicode_width::UnicodeWidthChar;
use uuid::Uuid;

pub const FRAME_BYTES: usize = 1024 * 1024;
const TRANSACTION_BYTES: usize = 16 * FRAME_BYTES;
const RETAINED_BYTES: usize = 64 * FRAME_BYTES;
const MAX_DIMENSION: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid => f.write_str("invalid terminal projection"),
            Self::Limit => f.write_str("terminal projection exceeds its limit"),
        }
    }
}

impl std::error::Error for Error {}

fn id<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Uuid, D::Error> {
    let raw = <&str>::deserialize(deserializer)?;
    parse_id(raw).ok_or_else(|| de::Error::custom("invalid UUID"))
}

fn sequence(raw: &str) -> Result<u64, Error> {
    if raw
        .as_bytes()
        .first()
        .is_none_or(|first| !matches!(first, b'1'..=b'9'))
        || !raw.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(Error::Invalid);
    }
    raw.parse().map_err(|_| Error::Invalid)
}

#[derive(Deserialize)]
struct EventTag {
    event: FrameKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameKind {
    TerminalBegin,
    TerminalRows,
    TerminalCommit,
}

impl FrameKind {
    pub(crate) fn from_event(event: &str) -> Option<Self> {
        match event {
            "terminal_begin" => Some(Self::TerminalBegin),
            "terminal_rows" => Some(Self::TerminalRows),
            "terminal_commit" => Some(Self::TerminalCommit),
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for FrameKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;

        impl de::Visitor<'_> for Visitor {
            type Value = FrameKind;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a terminal frame event string")
            }

            fn visit_str<E: de::Error>(self, event: &str) -> Result<Self::Value, E> {
                FrameKind::from_event(event)
                    .ok_or_else(|| E::custom("unknown terminal frame event"))
            }
        }

        deserializer.deserialize_str(Visitor)
    }
}

fn decode<'a, T: Deserialize<'a>>(input: &'a [u8]) -> Result<T, Error> {
    serde_json::from_slice(input).map_err(|_| Error::Invalid)
}

fn validate_frame(input: &[u8]) -> Result<(), Error> {
    if input.len() > FRAME_BYTES {
        return Err(Error::Limit);
    }
    if input.trim_ascii_start().first() != Some(&b'{') {
        return Err(Error::Invalid);
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Buffer {
    pub(crate) history: usize,
    pub(crate) cursor: (usize, usize),
    pub(crate) lines: Vec<RowKey>,
}

impl Buffer {
    fn valid(&self, cols: usize, rows: usize, history: usize) -> bool {
        self.history <= history
            && self.cursor.0 <= cols
            && self.cursor.1 < rows
            && self.lines.len() == self.history + rows
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Begin {
    event: FrameKind,
    #[serde(deserialize_with = "id")]
    pane_id: Uuid,
    #[serde(deserialize_with = "id")]
    run_id: Uuid,
    sequence: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    base_sequence: Option<String>,
    pub(crate) cols: usize,
    pub(crate) rows: usize,
    pub(crate) normal: Buffer,
    pub(crate) alternate: Buffer,
    alternate_active: bool,
    pub(crate) cursor: Cursor,
    input: InputModes,
    pub(crate) palette: Vec<(RenderColor, [u8; 3])>,
    pub(crate) host_palette: HostPalette,
    limits: RenderLimits,
    metadata: RenderMetadata,
}

impl Begin {
    fn owner(&self) -> Target {
        Target {
            pane_id: self.pane_id,
            run_id: self.run_id,
        }
    }

    pub(crate) fn title(&self) -> &str {
        &self.metadata.title
    }

    fn valid(&self) -> bool {
        let limits = &self.limits;
        let dimensions_valid = limits.min_columns == 2
            && (2..=MAX_DIMENSION).contains(&limits.max_columns)
            && (1..=MAX_DIMENSION).contains(&limits.max_rows)
            && (2..=1_000_000).contains(&limits.visible_cells)
            && (2..=48_000_000).contains(&limits.allocated_cells)
            && limits.scrollback <= 100_000
            && (2..=limits.max_columns).contains(&self.cols)
            && (1..=limits.max_rows).contains(&self.rows);
        if !dimensions_valid {
            return false;
        }
        self.cols * self.rows <= limits.visible_cells
            && self.cols * (2 * self.rows + limits.scrollback) <= limits.allocated_cells
            && self.normal.valid(self.cols, self.rows, limits.scrollback)
            && self.alternate.valid(self.cols, self.rows, 0)
            && self.host_palette.ansi.len() == 256
            && self.palette.len() <= 269
            && self.palette.iter().all(|(color, _)| valid_color(*color))
            && self.metadata.title.len() <= 4096
            && !self.metadata.title.chars().any(char::is_control)
            && self
                .metadata
                .cwd_uri
                .as_ref()
                .is_none_or(|uri| uri.len() <= 16384)
            && self
                .metadata
                .progress
                .as_ref()
                .is_none_or(|(kind, amount)| {
                    amount.is_none_or(|value| value <= 100)
                        && (!matches!(kind, ProgressKind::Normal) || amount.is_some())
                        && (!matches!(kind, ProgressKind::Indeterminate) || amount.is_none())
                })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowKey {
    Stamp(u64, u64),
    Text(Box<str>),
}

impl Hash for RowKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Self::Stamp(row, revision) => {
                // Keep both full words while feeding the map's randomly keyed hasher once.
                state.write_u128((u128::from(*row) << 64) | u128::from(*revision));
            }
            Self::Text(value) => {
                state.write_u8(1);
                value.hash(state);
            }
        }
    }
}

impl RowKey {
    fn parse(value: &str) -> Option<Self> {
        if let Some((row, revision)) = value.split_once('.')
            && let (Some(row), Some(revision)) = (canonical_hex(row), canonical_hex(revision))
        {
            return Some(Self::Stamp(row, revision));
        }
        (!value.is_empty() && value.len() <= 64 && !value.chars().any(char::is_control))
            .then(|| Self::Text(value.into()))
    }

    pub(crate) fn bytes(&self) -> usize {
        fn hex_digits(value: u64) -> usize {
            (u64::BITS - value.leading_zeros()).max(1).div_ceil(4) as usize
        }
        match self {
            Self::Stamp(row, revision) => hex_digits(*row) + 1 + hex_digits(*revision),
            Self::Text(value) => value.len(),
        }
    }
}

fn canonical_hex(value: &str) -> Option<u64> {
    if value.is_empty() || value.len() > 16 || value.len() > 1 && value.starts_with('0') {
        return None;
    }
    let mut result = 0;
    for byte in value.bytes() {
        let digit = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => return None,
        };
        result = (result << 4) | u64::from(digit);
    }
    Some(result)
}

impl<'de> Deserialize<'de> for RowKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct KeyVisitor;
        impl de::Visitor<'_> for KeyVisitor {
            type Value = RowKey;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a nonempty terminal row key of at most 64 bytes")
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<RowKey, E> {
                RowKey::parse(value).ok_or_else(|| E::custom("invalid terminal row key"))
            }
        }
        deserializer.deserialize_str(KeyVisitor)
    }
}

fn valid_color(color: RenderColor) -> bool {
    !matches!(color, RenderColor::Dim(value) if value > 7)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Row {
    key: RowKey,
    text: String,
    cells: Vec<u16>,
    pub(crate) styles: Vec<StyleSpan>,
    wrapped: bool,
    wide_wrap_pad: bool,
}

impl Row {
    pub(crate) fn wrapped(&self) -> bool {
        self.wrapped
    }
    pub(crate) fn wide_wrap_pad(&self) -> bool {
        self.wide_wrap_pad
    }
    pub(crate) fn columns(&self) -> impl Iterator<Item = (usize, &str)> {
        self.cells.iter().scan(0, |offset, packed| {
            let start = *offset;
            *offset += usize::from(packed >> 2);
            Some((usize::from(packed & 3), &self.text[start..*offset]))
        })
    }

    fn validate(&self, cols: usize) -> Result<usize, Error> {
        if self.cells.len() != cols || self.styles.first().is_none_or(|span| span.column != 0) {
            return Err(Error::Invalid);
        }
        let mut offset = 0;
        let mut previous_width = 1;
        for (column, packed) in self.cells.iter().copied().enumerate() {
            let width = usize::from(packed & 3);
            let length = usize::from(packed >> 2);
            let end = offset + length;
            let text = self.text.get(offset..end).ok_or(Error::Invalid)?;
            let wide_successor = self.cells.get(column + 1).is_some_and(|next| next & 3 == 0);
            if width > 2
                || (width == 0) != (length == 0)
                || (width == 0) != (previous_width == 2)
                || width == 2 && !wide_successor
                || !valid_cell_text(text, width)
            {
                return Err(Error::Invalid);
            }
            previous_width = width;
            offset = end;
        }
        if self.wide_wrap_pad && (!self.wrapped || self.columns().last() != Some((1, " "))) {
            return Err(Error::Invalid);
        }
        if offset != self.text.len()
            || self
                .styles
                .windows(2)
                .any(|pair| pair[0].column >= pair[1].column)
        {
            return Err(Error::Invalid);
        }
        let mut bytes = size_of::<Row>()
            + self.key.bytes() * 2
            + self.text.len()
            + self.cells.len() * size_of::<u16>();
        for span in &self.styles {
            if span.column >= cols
                || !valid_color(span.style.foreground)
                || !valid_color(span.style.background)
                || !span.style.underline_color.is_none_or(valid_color)
                || span.hyperlink.as_ref().is_some_and(|uri| uri.len() > 65536)
            {
                return Err(Error::Invalid);
            }
            bytes += size_of::<StyleSpan>() + span.hyperlink.as_ref().map_or(0, String::len);
        }
        Ok(bytes)
    }
}

fn valid_cell_text(text: &str, width: usize) -> bool {
    let mut characters = text.chars();
    match characters.next() {
        None => width == 0,
        Some(first) => {
            let base_width = if first == '\t' {
                Some(1)
            } else if first.is_control() {
                None
            } else {
                first.width()
            };
            base_width == Some(width)
                && characters
                    .all(|character| !character.is_control() && character.width() == Some(0))
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    event: FrameKind,
    #[serde(deserialize_with = "id")]
    pane_id: Uuid,
    #[serde(deserialize_with = "id")]
    run_id: Uuid,
    sequence: String,
    rows: Vec<Row>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Commit<'a> {
    event: FrameKind,
    #[serde(deserialize_with = "id")]
    pane_id: Uuid,
    #[serde(deserialize_with = "id")]
    run_id: Uuid,
    sequence: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    exit: Option<Exit>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    error: Option<String>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    #[serde(default, borrow, rename = "graphics")]
    graphics: Option<&'a serde_json::value::RawValue>,
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    #[serde(default, rename = "graphics")]
    _graphics: Option<serde::de::IgnoredAny>,
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    #[serde(skip)]
    _lifetime: std::marker::PhantomData<&'a ()>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Exit {
    #[serde(rename = "code", deserialize_with = "Deserialize::deserialize")]
    _code: Option<i32>,
    #[serde(rename = "signal", deserialize_with = "Deserialize::deserialize")]
    _signal: Option<i32>,
    #[serde(rename = "leader_reaped")]
    _leader_reaped: bool,
    #[serde(rename = "io_drained")]
    _io_drained: bool,
    #[serde(rename = "timed_out")]
    _timed_out: bool,
    #[serde(rename = "group_signal_error")]
    _group_signal_error: bool,
}

#[derive(Clone, Default)]
struct RetainedRow {
    row: Option<Arc<Row>>,
    bytes: usize,
}

struct Pending {
    header: Box<Begin>,
    sequence: u64,
    rows: HashMap<RowKey, RetainedRow>,
    missing_rows: usize,
    wrong_width: bool,
    wire_bytes: usize,
    retained_bytes: usize,
    snapshot_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BufferKind {
    Normal,
    Alternate,
}

pub struct Snapshot {
    pub(crate) header: Box<Begin>,
    rows: HashMap<RowKey, RetainedRow>,
    sequence: u64,
    finished: bool,
    failed: bool,
    retained_bytes: usize,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    graphics: Option<crate::graphics::GraphicsSnapshot>,
}

impl Snapshot {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn graphics(&self) -> Option<&crate::graphics::GraphicsSnapshot> {
        self.graphics.as_ref()
    }
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn target(&self) -> Target {
        self.header.owner()
    }

    pub fn input_modes(&self) -> &InputModes {
        &self.header.input
    }

    pub fn sequence(&self) -> u64 {
        self.sequence
    }
    pub fn finished(&self) -> bool {
        self.finished
    }
    pub fn failed(&self) -> bool {
        self.failed
    }

    pub(crate) fn buffer_kind(&self) -> BufferKind {
        if self.header.alternate_active {
            BufferKind::Alternate
        } else {
            BufferKind::Normal
        }
    }

    pub(crate) fn buffer(&self) -> &Buffer {
        if self.header.alternate_active {
            &self.header.alternate
        } else {
            &self.header.normal
        }
    }

    pub(crate) fn row(&self, key: &RowKey) -> Option<&Row> {
        self.rows.get(key)?.row.as_deref()
    }
}

pub struct Projection {
    owner: Target,
    pending: Option<Pending>,
    current: Option<Snapshot>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    graphics_budget: Option<Arc<crate::graphics::GraphicsBudget>>,
}

impl Projection {
    pub fn new(owner: Target) -> Self {
        Self {
            owner,
            current: None,
            pending: None,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            graphics_budget: None,
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn with_graphics(
        owner: Target,
        budget: Arc<crate::graphics::GraphicsBudget>,
    ) -> Self {
        let mut projection = Self::new(owner);
        projection.graphics_budget = Some(budget);
        projection
    }

    pub fn current(&self) -> Option<&Snapshot> {
        self.current.as_ref()
    }

    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn discard(&mut self) {
        self.pending = None;
    }

    pub fn receive(&mut self, input: &[u8]) -> Result<Option<&Snapshot>, Error> {
        let result = validate_frame(input)
            .and_then(|()| decode::<EventTag>(input))
            .and_then(|tag| self.apply(tag.event, input));
        self.complete(result)
    }

    #[cfg(any(target_os = "linux", target_os = "windows", test))]
    pub(crate) fn receive_kind(
        &mut self,
        kind: FrameKind,
        input: &[u8],
    ) -> Result<Option<&Snapshot>, Error> {
        let result = validate_frame(input).and_then(|()| self.apply(kind, input));
        self.complete(result)
    }

    fn complete(&mut self, result: Result<bool, Error>) -> Result<Option<&Snapshot>, Error> {
        match result {
            Ok(true) => Ok(self.current()),
            Ok(false) => Ok(None),
            Err(error) => {
                self.discard();
                Err(error)
            }
        }
    }

    fn apply(&mut self, kind: FrameKind, input: &[u8]) -> Result<bool, Error> {
        match kind {
            FrameKind::TerminalBegin => self.begin(decode(input)?, input.len()).map(|()| false),
            FrameKind::TerminalRows => self.rows(decode(input)?, input.len()).map(|()| false),
            FrameKind::TerminalCommit => self.commit(decode(input)?, input.len()).map(|()| true),
        }
    }

    fn matches(&self, pane_id: Uuid, run_id: Uuid) -> bool {
        self.owner == Target { pane_id, run_id }
    }

    fn begin(&mut self, header: Box<Begin>, bytes: usize) -> Result<(), Error> {
        let sequence = sequence(&header.sequence)?;
        let base = header
            .base_sequence
            .as_deref()
            .map(self::sequence)
            .transpose()?;
        let previous = self.current.as_ref().map(Snapshot::sequence);
        if header.event != FrameKind::TerminalBegin
            || self.pending.is_some()
            || self.owner != header.owner()
            || !header.valid()
            || previous != base
            || previous.is_some_and(|value| value >= sequence)
            || self.current.as_ref().is_some_and(Snapshot::finished)
        {
            return Err(Error::Invalid);
        }
        let row_count = header.normal.lines.len() + header.alternate.lines.len();
        let header_bytes = bytes * 2 + row_count * (size_of::<RowKey>() + size_of::<usize>());
        let mut pending = Pending {
            header,
            sequence,
            rows: HashMap::with_capacity(row_count),
            missing_rows: 0,
            wrong_width: false,
            wire_bytes: bytes,
            retained_bytes: 0,
            snapshot_bytes: header_bytes,
        };
        for key in pending
            .header
            .normal
            .lines
            .iter()
            .chain(&pending.header.alternate.lines)
        {
            let retained = self
                .current
                .as_ref()
                .and_then(|snapshot| snapshot.rows.get(key))
                .cloned()
                .unwrap_or_default();
            if let Some(row) = &retained.row {
                pending.wrong_width |= row.cells.len() != pending.header.cols;
            } else {
                pending.missing_rows += 1;
            }
            pending.snapshot_bytes += retained.bytes;
            if pending.rows.insert(key.clone(), retained).is_some() {
                return Err(Error::Invalid);
            }
        }
        let retained_bytes = self
            .current
            .as_ref()
            .map_or(0, |frame| frame.retained_bytes)
            + header_bytes;
        if retained_bytes > RETAINED_BYTES {
            return Err(Error::Limit);
        }
        pending.retained_bytes = retained_bytes;
        self.pending = Some(pending);
        Ok(())
    }

    fn transaction(&mut self, encoded: &str, bytes: usize) -> Result<&mut Pending, Error> {
        let pending = self.pending.as_mut().ok_or(Error::Invalid)?;
        if sequence(encoded)? != pending.sequence {
            return Err(Error::Invalid);
        }
        pending.wire_bytes += bytes;
        if pending.wire_bytes > TRANSACTION_BYTES {
            return Err(Error::Limit);
        }
        Ok(pending)
    }

    fn rows(&mut self, batch: Batch, bytes: usize) -> Result<(), Error> {
        if batch.event != FrameKind::TerminalRows || !self.matches(batch.pane_id, batch.run_id) {
            return Err(Error::Invalid);
        }
        let pending = self.transaction(&batch.sequence, bytes)?;
        for row in batch.rows {
            let retained = pending.rows.get_mut(&row.key).ok_or(Error::Invalid)?;
            if retained.row.is_some() {
                return Err(Error::Invalid);
            }
            let cost = row.validate(pending.header.cols)?;
            pending.retained_bytes += cost;
            if pending.retained_bytes > RETAINED_BYTES {
                return Err(Error::Limit);
            }
            *retained = RetainedRow {
                row: Some(Arc::new(row)),
                bytes: cost,
            };
            pending.snapshot_bytes += cost;
            pending.missing_rows -= 1;
        }
        Ok(())
    }

    fn commit(&mut self, commit: Commit<'_>, bytes: usize) -> Result<(), Error> {
        if commit.event != FrameKind::TerminalCommit
            || !self.matches(commit.pane_id, commit.run_id)
            || commit.error.as_ref().is_some_and(|error| {
                error.is_empty()
                    || error.len() > 64
                    || !error
                        .bytes()
                        .all(|value| value == b'_' || value.is_ascii_lowercase())
            })
        {
            return Err(Error::Invalid);
        }
        self.transaction(&commit.sequence, bytes)?;
        let pending = self.pending.take().ok_or(Error::Invalid)?;
        if pending.missing_rows != 0 || pending.wrong_width {
            return Err(Error::Invalid);
        }
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let graphics = self.graphics_budget.as_ref().and_then(|budget| {
            commit.graphics.and_then(|raw| {
                crate::graphics::parse(
                    raw,
                    &pending.header,
                    budget,
                    self.current.as_ref().and_then(Snapshot::graphics),
                )
            })
        });
        self.current = Some(Snapshot {
            header: pending.header,
            rows: pending.rows,
            sequence: pending.sequence,
            finished: commit.exit.is_some() || commit.error.is_some(),
            failed: commit.error.is_some(),
            retained_bytes: pending.snapshot_bytes,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            graphics,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests;
