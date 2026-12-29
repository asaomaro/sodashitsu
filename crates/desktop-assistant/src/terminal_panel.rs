//! WebView-free native Agent Terminal Panel core client, projection model, and VT key encoder.
//!
//! Connects directly to `soda serve`'s authenticated local management WebSocket for an
//! exact `(workspace_id, pane_id, run_id)` tuple, assembles `terminal_begin` /
//! `terminal_rows` / `terminal_commit` frames into a styled cell grid, sends fenced
//! UTF-8/VT input and resize events, and closes cleanly without disturbing the server PTY.

use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use sodashitsu_management_client::loopback::{self, HttpError, Loopback, WebSocket};
use sodashitsu_protocol::pane_invocation::parse_id;
use std::{collections::HashMap, fmt, sync::Arc, time::Duration};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Instant, MissedTickBehavior, interval_at, timeout},
};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

pub const MIN_COLS: u16 = 2;
pub const MAX_COLS: u16 = 400;
pub const MIN_ROWS: u16 = 1;
pub const MAX_ROWS: u16 = 200;
pub const MAX_INPUT_BYTES: usize = 8192;
pub const MAX_FRAME_BYTES: usize = 1024 * 1024;
const MAX_RETAINED_ROWS: usize = 10_200;
const HANDSHAKE_TIME: Duration = Duration::from_secs(10);
const WRITE_TIME: Duration = Duration::from_secs(3);
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
}

impl Target {
    pub fn valid(self) -> bool {
        !self.workspace_id.is_nil() && !self.pane_id.is_nil() && !self.run_id.is_nil()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResizeRequest {
    pub cols: u16,
    pub rows: u16,
    pub pixel_width: u16,
    pub pixel_height: u16,
}

impl ResizeRequest {
    pub fn clamped(cols: u16, rows: u16, pixel_width: u16, pixel_height: u16) -> Self {
        Self {
            cols: cols.clamp(MIN_COLS, MAX_COLS),
            rows: rows.clamp(MIN_ROWS, MAX_ROWS),
            pixel_width,
            pixel_height,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Underline {
    None,
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct CellStyle {
    pub foreground: RenderColor,
    pub background: RenderColor,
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

impl Default for CellStyle {
    fn default() -> Self {
        Self {
            foreground: RenderColor::Foreground,
            background: RenderColor::Background,
            underline_color: None,
            underline: Underline::None,
            bold: false,
            dim: false,
            italic: false,
            blink: false,
            overline: false,
            inverse: false,
            hidden: false,
            strikethrough: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct StyleSpan {
    pub column: usize,
    pub style: CellStyle,
    pub hyperlink: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CursorShape {
    Block,
    Underline,
    Beam,
    HollowBlock,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct CursorState {
    pub visible: bool,
    pub shape: CursorShape,
    pub blinking: bool,
}

impl Default for CursorState {
    fn default() -> Self {
        Self {
            visible: true,
            shape: CursorShape::Block,
            blinking: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct HostPalette {
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub cursor: [u8; 3],
    pub ansi: Vec<[u8; 3]>,
}

impl Default for HostPalette {
    fn default() -> Self {
        Self {
            foreground: [0xe6, 0xed, 0xf3],
            background: [0x0d, 0x11, 0x17],
            cursor: [0x58, 0xa6, 0xff],
            ansi: default_ansi_palette(),
        }
    }
}

fn default_ansi_palette() -> Vec<[u8; 3]> {
    let mut ansi = vec![[0x80, 0x80, 0x80]; 256];
    let base16: [[u8; 3]; 16] = [
        [0x1f, 0x23, 0x28],
        [0xff, 0x7b, 0x72],
        [0x3f, 0xb9, 0x50],
        [0xd2, 0x99, 0x22],
        [0x58, 0xa6, 0xff],
        [0xbc, 0x8c, 0xff],
        [0x39, 0xc5, 0xcf],
        [0xb1, 0xba, 0xc4],
        [0x6e, 0x76, 0x81],
        [0xff, 0xa1, 0x98],
        [0x56, 0xd3, 0x64],
        [0xe3, 0xb3, 0x41],
        [0x79, 0xc0, 0xff],
        [0xd2, 0xa8, 0xff],
        [0x56, 0xd4, 0xdd],
        [0xf0, 0xf6, 0xfc],
    ];
    ansi[..16].copy_from_slice(&base16);
    for r in 0..6u8 {
        for g in 0..6u8 {
            for b in 0..6u8 {
                let idx = 16 + (r as usize) * 36 + (g as usize) * 6 + (b as usize);
                let map = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
                ansi[idx] = [map(r), map(g), map(b)];
            }
        }
    }
    for i in 0..24u8 {
        let gray = 8 + i * 10;
        ansi[232 + i as usize] = [gray, gray, gray];
    }
    ansi
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalRow {
    pub text: String,
    pub cells: Vec<u16>,
    pub styles: Vec<StyleSpan>,
}

impl TerminalRow {
    pub fn cell_entries(&self) -> Vec<(usize, u8, &str, CellStyle)> {
        let mut out = Vec::with_capacity(self.cells.len());
        let mut offset = 0usize;
        let mut style_idx = 0usize;
        let default_style = CellStyle::default();
        for (col, packed) in self.cells.iter().copied().enumerate() {
            while style_idx + 1 < self.styles.len() && self.styles[style_idx + 1].column <= col {
                style_idx += 1;
            }
            let style = self
                .styles
                .get(style_idx)
                .map(|s| s.style)
                .unwrap_or(default_style);
            let width = (packed & 3) as u8;
            let len = usize::from(packed >> 2);
            let end = offset.saturating_add(len).min(self.text.len());
            let slice = self.text.get(offset..end).unwrap_or("");
            offset = end;
            out.push((col, width, slice, style));
        }
        out
    }

    pub fn plain_text(&self) -> String {
        self.text.trim_end_matches(' ').to_owned()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineImageAsset {
    pub id: String,
    pub cols: usize,
    pub rows: usize,
    pub data_b64: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineImageSpan {
    pub image: String,
    pub column: usize,
    pub length: usize,
    pub x: usize,
    pub y: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalGraphics {
    pub assets: HashMap<String, InlineImageAsset>,
    pub rows: HashMap<String, Vec<InlineImageSpan>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalSnapshot {
    pub cols: usize,
    pub rows: usize,
    pub history: usize,
    pub alternate_active: bool,
    pub cursor_pos: (usize, usize),
    pub cursor: CursorState,
    pub input_modes: InputModes,
    pub host_palette: HostPalette,
    pub palette_overrides: Vec<(RenderColor, [u8; 3])>,
    pub title: String,
    pub lines: Vec<Arc<TerminalRow>>,
    pub line_keys: Vec<String>,
    pub graphics: Option<TerminalGraphics>,
    pub sequence: u64,
}

impl TerminalSnapshot {
    pub fn resolve_color(&self, color: RenderColor) -> [u8; 3] {
        if let Some((_, rgb)) = self.palette_overrides.iter().find(|(c, _)| *c == color) {
            return *rgb;
        }
        match color {
            RenderColor::Rgb(rgb) => rgb,
            RenderColor::Foreground => self.host_palette.foreground,
            RenderColor::Background => self.host_palette.background,
            RenderColor::Cursor => self.host_palette.cursor,
            RenderColor::BrightForeground => self
                .host_palette
                .ansi
                .get(15)
                .copied()
                .unwrap_or(self.host_palette.foreground),
            RenderColor::DimForeground => dim_rgb(self.host_palette.foreground),
            RenderColor::Indexed(idx) => self
                .host_palette
                .ansi
                .get(usize::from(idx))
                .copied()
                .unwrap_or(self.host_palette.foreground),
            RenderColor::Dim(idx) => {
                let base = self
                    .host_palette
                    .ansi
                    .get(usize::from(idx.min(7)))
                    .copied()
                    .unwrap_or(self.host_palette.foreground);
                dim_rgb(base)
            }
        }
    }

    pub fn max_scroll_offset(&self) -> usize {
        if self.alternate_active {
            0
        } else {
            self.history
        }
    }

    pub fn visible_lines(&self, scroll_offset: usize) -> &[Arc<TerminalRow>] {
        let clamped = scroll_offset.min(self.max_scroll_offset());
        let start = self.history.saturating_sub(clamped);
        let end = start.saturating_add(self.rows).min(self.lines.len());
        &self.lines[start..end]
    }

    pub fn visible_plain_text(&self, scroll_offset: usize) -> String {
        self.visible_lines(scroll_offset)
            .iter()
            .map(|row| row.plain_text())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn dim_rgb(rgb: [u8; 3]) -> [u8; 3] {
    [
        ((u16::from(rgb[0]) * 2) / 3) as u8,
        ((u16::from(rgb[1]) * 2) / 3) as u8,
        ((u16::from(rgb[2]) * 2) / 3) as u8,
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum View {
    Connecting,
    Connected(Arc<TerminalSnapshot>),
    Exited {
        snapshot: Option<Arc<TerminalSnapshot>>,
        code: Option<i32>,
    },
    StaleRun,
    AuthorizationRequired,
    Disconnected(String),
}

impl View {
    pub fn snapshot(&self) -> Option<&Arc<TerminalSnapshot>> {
        match self {
            Self::Connected(snap) => Some(snap),
            Self::Exited { snapshot, .. } => snapshot.as_ref(),
            _ => None,
        }
    }

    pub fn input_modes(&self) -> InputModes {
        self.snapshot().map(|s| s.input_modes).unwrap_or_default()
    }
}

pub enum Command {
    Input(Vec<u8>),
    Resize(ResizeRequest),
    UploadClipboardImage(Vec<u8>),
    UploadDroppedFile { name: String, bytes: Vec<u8> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyInput {
    Char(char),
    Enter,
    Backspace,
    Tab,
    BackTab,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    F(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

/// Encode a desktop key event into VT/UTF-8 bytes for the remote PTY.
pub fn encode_key(key: KeyInput, mods: Modifiers, modes: InputModes) -> Option<Vec<u8>> {
    match key {
        KeyInput::Enter => {
            if modes.line_feed_new_line {
                Some(b"\r\n".to_vec())
            } else {
                Some(b"\r".to_vec())
            }
        }
        KeyInput::Backspace => {
            if mods.alt {
                Some(vec![0x1b, 0x7f])
            } else if mods.ctrl {
                Some(vec![0x08])
            } else {
                Some(vec![0x7f])
            }
        }
        KeyInput::Tab => {
            if mods.shift {
                Some(b"\x1b[Z".to_vec())
            } else {
                Some(b"\t".to_vec())
            }
        }
        KeyInput::BackTab => Some(b"\x1b[Z".to_vec()),
        KeyInput::Escape => Some(vec![0x1b]),
        KeyInput::Up => Some(arrow_seq(b'A', mods, modes.application_cursor)),
        KeyInput::Down => Some(arrow_seq(b'B', mods, modes.application_cursor)),
        KeyInput::Right => Some(arrow_seq(b'C', mods, modes.application_cursor)),
        KeyInput::Left => Some(arrow_seq(b'D', mods, modes.application_cursor)),
        KeyInput::Home => Some(csi_letter(b'H', mods)),
        KeyInput::End => Some(csi_letter(b'F', mods)),
        KeyInput::Insert => Some(csi_tilde(2, mods)),
        KeyInput::Delete => Some(csi_tilde(3, mods)),
        KeyInput::PageUp => Some(csi_tilde(5, mods)),
        KeyInput::PageDown => Some(csi_tilde(6, mods)),
        KeyInput::F(n) => encode_function_key(n, mods),
        KeyInput::Char(ch) => {
            if mods.ctrl {
                let byte = ctrl_byte(ch)?;
                if mods.alt {
                    Some(vec![0x1b, byte])
                } else {
                    Some(vec![byte])
                }
            } else {
                let mut out = Vec::with_capacity(5);
                if mods.alt {
                    out.push(0x1b);
                }
                let mut buf = [0u8; 4];
                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                Some(out)
            }
        }
    }
}

fn csi_modifier(mods: Modifiers) -> u8 {
    let mut code = 1u8;
    if mods.shift {
        code += 1;
    }
    if mods.alt {
        code += 2;
    }
    if mods.ctrl {
        code += 4;
    }
    code
}

fn arrow_seq(final_byte: u8, mods: Modifiers, app_cursor: bool) -> Vec<u8> {
    let m = csi_modifier(mods);
    if m > 1 {
        format!("\x1b[1;{m}{}", final_byte as char).into_bytes()
    } else if app_cursor {
        vec![0x1b, b'O', final_byte]
    } else {
        vec![0x1b, b'[', final_byte]
    }
}

fn csi_letter(final_byte: u8, mods: Modifiers) -> Vec<u8> {
    let m = csi_modifier(mods);
    if m > 1 {
        format!("\x1b[1;{m}{}", final_byte as char).into_bytes()
    } else {
        vec![0x1b, b'[', final_byte]
    }
}

fn csi_tilde(num: u8, mods: Modifiers) -> Vec<u8> {
    let m = csi_modifier(mods);
    if m > 1 {
        format!("\x1b[{num};{m}~").into_bytes()
    } else {
        format!("\x1b[{num}~").into_bytes()
    }
}

fn encode_function_key(n: u8, mods: Modifiers) -> Option<Vec<u8>> {
    match n {
        1 => Some(ss3_or_csi(b'P', mods)),
        2 => Some(ss3_or_csi(b'Q', mods)),
        3 => Some(ss3_or_csi(b'R', mods)),
        4 => Some(ss3_or_csi(b'S', mods)),
        5 => Some(csi_tilde(15, mods)),
        6 => Some(csi_tilde(17, mods)),
        7 => Some(csi_tilde(18, mods)),
        8 => Some(csi_tilde(19, mods)),
        9 => Some(csi_tilde(20, mods)),
        10 => Some(csi_tilde(21, mods)),
        11 => Some(csi_tilde(23, mods)),
        12 => Some(csi_tilde(24, mods)),
        _ => None,
    }
}

fn ss3_or_csi(final_byte: u8, mods: Modifiers) -> Vec<u8> {
    let m = csi_modifier(mods);
    if m > 1 {
        format!("\x1b[1;{m}{}", final_byte as char).into_bytes()
    } else {
        vec![0x1b, b'O', final_byte]
    }
}

fn ctrl_byte(ch: char) -> Option<u8> {
    let b = match ch {
        '@' | ' ' => 0x00,
        'a'..='z' => (ch as u8) - b'a' + 1,
        'A'..='Z' => (ch as u8) - b'A' + 1,
        '[' => 0x1b,
        '\\' => 0x1c,
        ']' => 0x1d,
        '^' | '6' => 0x1e,
        '_' | '/' => 0x1f,
        '?' => 0x7f,
        _ => return None,
    };
    Some(b)
}

/// Encode clipboard paste text, respecting bracketed paste mode and stripping
/// nested bracketed-paste markers to prevent escape injection.
pub fn encode_paste(text: &str, bracketed_paste: bool) -> Vec<u8> {
    let sanitized = text
        .replace("\x1b[200~", "")
        .replace("\x1b[201~", "")
        .replace("\r\n", "\r")
        .replace('\n', "\r");
    if bracketed_paste {
        let mut out = Vec::with_capacity(sanitized.len() + 12);
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(sanitized.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
        out
    } else {
        sanitized.into_bytes()
    }
}

/// Pure-Rust RFC 4648 URL-safe base64 encoder without padding (`URL_SAFE_NO_PAD`).
pub fn encode_base64_url_nopad(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((input.len() * 4).div_ceil(3));
    let mut i = 0;
    while i + 3 <= input.len() {
        let n =
            (u32::from(input[i]) << 16) | (u32::from(input[i + 1]) << 8) | u32::from(input[i + 2]);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
        out.push(TABLE[(n & 63) as usize] as char);
        i += 3;
    }
    match input.len() - i {
        1 => {
            let n = u32::from(input[i]) << 16;
            out.push(TABLE[((n >> 18) & 63) as usize] as char);
            out.push(TABLE[((n >> 12) & 63) as usize] as char);
        }
        2 => {
            let n = (u32::from(input[i]) << 16) | (u32::from(input[i + 1]) << 8);
            out.push(TABLE[((n >> 18) & 63) as usize] as char);
            out.push(TABLE[((n >> 12) & 63) as usize] as char);
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        }
        _ => {}
    }
    out
}

// --- Projection wire assembly ---

#[derive(Deserialize)]
struct WireBuffer {
    history: usize,
    cursor: (usize, usize),
    lines: Vec<String>,
}

#[derive(Deserialize)]
struct WireMetadata {
    title: String,
}

#[derive(Deserialize)]
struct WireBegin {
    pane_id: String,
    run_id: String,
    sequence: String,
    cols: usize,
    rows: usize,
    normal: WireBuffer,
    alternate: WireBuffer,
    alternate_active: bool,
    cursor: CursorState,
    input: InputModes,
    palette: Vec<(RenderColor, [u8; 3])>,
    host_palette: HostPalette,
    metadata: WireMetadata,
}

#[derive(Deserialize)]
struct WireRow {
    key: String,
    text: String,
    cells: Vec<u16>,
    styles: Vec<StyleSpan>,
}

#[derive(Deserialize)]
struct WireRows {
    pane_id: String,
    run_id: String,
    sequence: String,
    rows: Vec<WireRow>,
}

#[derive(Deserialize)]
struct WireExit {
    code: Option<i32>,
}

#[derive(Deserialize)]
struct WireGraphicsAsset {
    id: String,
    cols: usize,
    rows: usize,
    data: String,
}

#[derive(Deserialize)]
struct WireGraphicsSpan {
    image: String,
    column: usize,
    length: usize,
    x: usize,
    y: usize,
}

#[derive(Deserialize)]
struct WireGraphicsRow {
    key: String,
    spans: Vec<WireGraphicsSpan>,
}

#[derive(Deserialize)]
struct WireGraphics {
    assets: Vec<WireGraphicsAsset>,
    rows: Vec<WireGraphicsRow>,
}

#[derive(Deserialize)]
struct WireCommit {
    pane_id: String,
    run_id: String,
    sequence: String,
    exit: Option<WireExit>,
    error: Option<String>,
    #[serde(default)]
    graphics: Option<WireGraphics>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectionError {
    WrongTarget,
    Protocol,
    Limit,
}

impl fmt::Display for ProjectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::WrongTarget => "target pane/run mismatch",
            Self::Protocol => "invalid terminal projection frame",
            Self::Limit => "terminal projection exceeds limit",
        })
    }
}

pub enum CommitOutcome {
    Live(Arc<TerminalSnapshot>),
    Exited {
        snapshot: Arc<TerminalSnapshot>,
        code: Option<i32>,
        error: Option<String>,
    },
}

struct PendingTransaction {
    sequence: u64,
    cols: usize,
    rows: usize,
    alternate_active: bool,
    normal: WireBuffer,
    alternate: WireBuffer,
    cursor: CursorState,
    input_modes: InputModes,
    palette_overrides: Vec<(RenderColor, [u8; 3])>,
    host_palette: HostPalette,
    title: String,
    staged_rows: HashMap<String, Arc<TerminalRow>>,
}

pub struct ProjectionAssembler {
    target: Target,
    cache: HashMap<String, Arc<TerminalRow>>,
    pending: Option<PendingTransaction>,
    last_sequence: u64,
}

impl ProjectionAssembler {
    pub fn new(target: Target) -> Self {
        Self {
            target,
            cache: HashMap::new(),
            pending: None,
            last_sequence: 0,
        }
    }

    fn verify_owner(&self, pane_id: &str, run_id: &str) -> Result<(), ProjectionError> {
        let p = parse_id(pane_id).ok_or(ProjectionError::Protocol)?;
        let r = parse_id(run_id).ok_or(ProjectionError::Protocol)?;
        if p != self.target.pane_id || r != self.target.run_id {
            return Err(ProjectionError::WrongTarget);
        }
        Ok(())
    }

    pub fn apply_event(
        &mut self,
        event: &str,
        text: &str,
    ) -> Result<Option<CommitOutcome>, ProjectionError> {
        if text.len() > MAX_FRAME_BYTES {
            return Err(ProjectionError::Limit);
        }
        match event {
            "terminal_begin" => {
                let begin: WireBegin =
                    serde_json::from_str(text).map_err(|_| ProjectionError::Protocol)?;
                self.verify_owner(&begin.pane_id, &begin.run_id)?;
                let seq: u64 = begin
                    .sequence
                    .parse()
                    .map_err(|_| ProjectionError::Protocol)?;
                if seq == 0 || seq <= self.last_sequence {
                    return Err(ProjectionError::Protocol);
                }
                if begin.cols < 2 || begin.rows == 0 || begin.cols > 4096 || begin.rows > 4096 {
                    return Err(ProjectionError::Limit);
                }
                if begin.normal.lines.len() > MAX_RETAINED_ROWS
                    || begin.alternate.lines.len() > MAX_RETAINED_ROWS
                {
                    return Err(ProjectionError::Limit);
                }
                self.pending = Some(PendingTransaction {
                    sequence: seq,
                    cols: begin.cols,
                    rows: begin.rows,
                    alternate_active: begin.alternate_active,
                    normal: begin.normal,
                    alternate: begin.alternate,
                    cursor: begin.cursor,
                    input_modes: begin.input,
                    palette_overrides: begin.palette,
                    host_palette: begin.host_palette,
                    title: begin.metadata.title,
                    staged_rows: HashMap::new(),
                });
                Ok(None)
            }
            "terminal_rows" => {
                let batch: WireRows =
                    serde_json::from_str(text).map_err(|_| ProjectionError::Protocol)?;
                self.verify_owner(&batch.pane_id, &batch.run_id)?;
                let seq: u64 = batch
                    .sequence
                    .parse()
                    .map_err(|_| ProjectionError::Protocol)?;
                let pending = self.pending.as_mut().ok_or(ProjectionError::Protocol)?;
                if pending.sequence != seq {
                    return Err(ProjectionError::Protocol);
                }
                for row in batch.rows {
                    if row.cells.len() != pending.cols {
                        return Err(ProjectionError::Protocol);
                    }
                    if pending.staged_rows.len() >= MAX_RETAINED_ROWS {
                        return Err(ProjectionError::Limit);
                    }
                    pending.staged_rows.insert(
                        row.key,
                        Arc::new(TerminalRow {
                            text: row.text,
                            cells: row.cells,
                            styles: row.styles,
                        }),
                    );
                }
                Ok(None)
            }
            "terminal_commit" => {
                let commit: WireCommit =
                    serde_json::from_str(text).map_err(|_| ProjectionError::Protocol)?;
                self.verify_owner(&commit.pane_id, &commit.run_id)?;
                let seq: u64 = commit
                    .sequence
                    .parse()
                    .map_err(|_| ProjectionError::Protocol)?;
                let pending = self.pending.take().ok_or(ProjectionError::Protocol)?;
                if pending.sequence != seq {
                    return Err(ProjectionError::Protocol);
                }
                let mut next_cache = HashMap::new();
                let mut resolve_buffer =
                    |buf: &WireBuffer| -> Result<Vec<Arc<TerminalRow>>, ProjectionError> {
                        let mut out = Vec::with_capacity(buf.lines.len());
                        for key in &buf.lines {
                            let row = pending
                                .staged_rows
                                .get(key)
                                .or_else(|| self.cache.get(key))
                                .cloned()
                                .ok_or(ProjectionError::Protocol)?;
                            next_cache.insert(key.clone(), Arc::clone(&row));
                            out.push(row);
                        }
                        Ok(out)
                    };
                let normal_lines = resolve_buffer(&pending.normal)?;
                let alt_lines = resolve_buffer(&pending.alternate)?;
                let (active_lines, active_keys, history, cursor_pos) = if pending.alternate_active {
                    (
                        alt_lines,
                        pending.alternate.lines,
                        pending.alternate.history,
                        pending.alternate.cursor,
                    )
                } else {
                    (
                        normal_lines,
                        pending.normal.lines,
                        pending.normal.history,
                        pending.normal.cursor,
                    )
                };
                let graphics = commit.graphics.map(|wg| {
                    let assets = wg
                        .assets
                        .into_iter()
                        .map(|a| {
                            (
                                a.id.clone(),
                                InlineImageAsset {
                                    id: a.id,
                                    cols: a.cols,
                                    rows: a.rows,
                                    data_b64: a.data,
                                },
                            )
                        })
                        .collect();
                    let rows = wg
                        .rows
                        .into_iter()
                        .map(|r| {
                            (
                                r.key,
                                r.spans
                                    .into_iter()
                                    .map(|s| InlineImageSpan {
                                        image: s.image,
                                        column: s.column,
                                        length: s.length,
                                        x: s.x,
                                        y: s.y,
                                    })
                                    .collect(),
                            )
                        })
                        .collect();
                    TerminalGraphics { assets, rows }
                });
                self.cache = next_cache;
                self.last_sequence = seq;
                let snapshot = Arc::new(TerminalSnapshot {
                    cols: pending.cols,
                    rows: pending.rows,
                    history,
                    alternate_active: pending.alternate_active,
                    cursor_pos,
                    cursor: pending.cursor,
                    input_modes: pending.input_modes,
                    host_palette: pending.host_palette,
                    palette_overrides: pending.palette_overrides,
                    title: pending.title,
                    lines: active_lines,
                    line_keys: active_keys,
                    graphics,
                    sequence: seq,
                });
                if commit.exit.is_some() || commit.error.is_some() {
                    Ok(Some(CommitOutcome::Exited {
                        snapshot,
                        code: commit.exit.and_then(|e| e.code),
                        error: commit.error,
                    }))
                } else {
                    Ok(Some(CommitOutcome::Live(snapshot)))
                }
            }
            _ => Ok(None),
        }
    }
}

// --- Live authenticated WebSocket driver ---

#[derive(Debug)]
enum SessionFault {
    Unauthorized,
    StaleRun,
    Protocol(String),
    Transport,
}

impl From<loopback::Error> for SessionFault {
    fn from(err: loopback::Error) -> Self {
        match err {
            loopback::Error::Unauthorized => Self::Unauthorized,
            loopback::Error::Address => Self::Protocol("loopback_address".to_owned()),
            loopback::Error::Protocol => Self::Protocol("ws_upgrade_protocol".to_owned()),
            loopback::Error::Transport => Self::Transport,
        }
    }
}

impl From<HttpError> for SessionFault {
    fn from(err: HttpError) -> Self {
        match err {
            HttpError::Unauthorized => Self::Unauthorized,
            HttpError::Rejected(401 | 403) => Self::Unauthorized,
            HttpError::Rejected(404 | 409) => Self::StaleRun,
            _ => Self::Transport,
        }
    }
}

fn json_workspace_owns_pane(state_val: &Value, workspace_id: Uuid, pane_id: Uuid) -> Option<bool> {
    let workspaces = state_val
        .get("snapshot")
        .and_then(|s| s.get("workspaces"))
        .or_else(|| state_val.get("workspaces"))
        .and_then(Value::as_array)?;
    let ws_str = workspace_id.to_string();
    let pane_str = pane_id.to_string();
    let owned = workspaces.iter().any(|ws| {
        ws.get("id").and_then(Value::as_str) == Some(ws_str.as_str())
            && ws
                .get("tabs")
                .and_then(Value::as_array)
                .is_some_and(|tabs| {
                    tabs.iter().any(|tab| {
                        tab.get("panes")
                            .and_then(Value::as_array)
                            .is_some_and(|panes| {
                                panes.iter().any(|pane| {
                                    pane.get("id").and_then(Value::as_str)
                                        == Some(pane_str.as_str())
                                })
                            })
                    })
                })
    });
    Some(owned)
}

async fn verify_pane_run(
    endpoint: Loopback,
    session: &str,
    target: Target,
) -> Result<(), SessionFault> {
    let path = format!("/api/v1/panes/{}/status", target.pane_id);
    let resp = endpoint.api_get(session, &path).await?;
    match resp.status.as_u16() {
        200 => {
            let value: Value = serde_json::from_slice(&resp.body)
                .map_err(|e| SessionFault::Protocol(format!("pane_status_json:{e}")))?;
            let status = value.get("status").and_then(Value::as_str);
            let run = value
                .get("run_id")
                .and_then(Value::as_str)
                .and_then(parse_id);
            if status == Some("running") && run == Some(target.run_id) {
                Ok(())
            } else {
                Err(SessionFault::StaleRun)
            }
        }
        401 | 403 => Err(SessionFault::Unauthorized),
        404 | 409 => Err(SessionFault::StaleRun),
        _ => Err(SessionFault::Transport),
    }
}

async fn send_ws_json(socket: &mut WebSocket, value: Value) -> Result<(), SessionFault> {
    timeout(
        WRITE_TIME,
        socket.send(Message::Text(value.to_string().into())),
    )
    .await
    .map_err(|_| SessionFault::Transport)?
    .map_err(|_| SessionFault::Transport)
}

async fn read_ws_text(socket: &mut WebSocket) -> Result<String, SessionFault> {
    loop {
        match socket.next().await {
            Some(Ok(Message::Text(text))) => return Ok(text.to_string()),
            Some(Ok(Message::Ping(_))) => {
                let _ = timeout(WRITE_TIME, socket.flush()).await;
            }
            Some(Ok(Message::Pong(_))) => {}
            Some(Ok(Message::Close(_))) | Some(Err(_)) | None => {
                return Err(SessionFault::Transport);
            }
            Some(Ok(_)) => return Err(SessionFault::Protocol("ws_non_text_frame".to_owned())),
        }
    }
}

async fn open_and_subscribe(
    endpoint: Loopback,
    session: &str,
    target: Target,
) -> Result<(WebSocket, Uuid), SessionFault> {
    verify_pane_run(endpoint, session, target).await?;
    let mut socket = endpoint.open(session).await?;

    let welcome_text = timeout(HANDSHAKE_TIME, read_ws_text(&mut socket))
        .await
        .map_err(|_| SessionFault::Transport)??;
    let welcome: Value = serde_json::from_str(&welcome_text)
        .map_err(|e| SessionFault::Protocol(format!("welcome_json:{e}")))?;
    if welcome["event"] != "welcome" {
        return Err(SessionFault::Protocol(format!(
            "welcome_event:{}",
            welcome["event"]
        )));
    }
    let connection_id = welcome["connection_id"]
        .as_str()
        .and_then(parse_id)
        .ok_or_else(|| SessionFault::Protocol("welcome_connection_id".to_owned()))?;

    // Verify workspace owns pane via state_read.
    send_ws_json(&mut socket, json!({"id": 1, "method": "state_read"})).await?;
    let state_reply = timeout(HANDSHAKE_TIME, async {
        loop {
            let text = read_ws_text(&mut socket).await?;
            let val: Value = serde_json::from_str(&text)
                .map_err(|e| SessionFault::Protocol(format!("state_json:{e}")))?;
            if val.get("event").is_some() {
                continue;
            }
            if val["id"].as_u64() == Some(1) {
                return Ok::<Value, SessionFault>(val);
            }
        }
    })
    .await
    .map_err(|_| SessionFault::Transport)??;

    if state_reply["error"]["code"] == "authentication_required" {
        return Err(SessionFault::Unauthorized);
    }
    let result_val = state_reply.get("result").ok_or_else(|| {
        SessionFault::Protocol(format!("state_no_result:{}", state_reply["error"]))
    })?;
    let owned = json_workspace_owns_pane(result_val, target.workspace_id, target.pane_id)
        .ok_or_else(|| SessionFault::Protocol("state_missing_workspaces".to_owned()))?;
    if !owned {
        return Err(SessionFault::StaleRun);
    }

    // Subscribe to the exact (pane_id, run_id) with inline graphics enabled.
    send_ws_json(
        &mut socket,
        json!({
            "id": 2,
            "method": "pane_subscribe",
            "params": {
                "pane_id": target.pane_id,
                "run_id": target.run_id,
                "inline_images": true,
            }
        }),
    )
    .await?;

    let sub_reply = timeout(HANDSHAKE_TIME, async {
        loop {
            let text = read_ws_text(&mut socket).await?;
            let val: Value = serde_json::from_str(&text)
                .map_err(|e| SessionFault::Protocol(format!("sub_json:{e}")))?;
            if val.get("event").is_some() {
                continue;
            }
            if val["id"].as_u64() == Some(2) {
                return Ok::<Value, SessionFault>(val);
            }
        }
    })
    .await
    .map_err(|_| SessionFault::Transport)??;

    if sub_reply["error"]["code"] == "authentication_required" {
        return Err(SessionFault::Unauthorized);
    }
    if sub_reply["result"]["subscribed"].as_bool() != Some(true) {
        return Err(SessionFault::StaleRun);
    }

    Ok((socket, connection_id))
}

/// Run the native terminal panel WebSocket session until cancelled or closed.
pub async fn follow(
    endpoint: Loopback,
    session: &str,
    target: Target,
    updates: watch::Sender<View>,
    mut commands: mpsc::Receiver<Command>,
    mut stop: oneshot::Receiver<()>,
) {
    if !target.valid() {
        updates.send_replace(View::StaleRun);
        return;
    }
    updates.send_replace(View::Connecting);
    let opened = tokio::select! {
        biased;
        _ = &mut stop => return,
        _ = updates.closed() => return,
        res = open_and_subscribe(endpoint, session, target) => res,
    };
    let (mut socket, connection_id) = match opened {
        Ok(pair) => pair,
        Err(SessionFault::Unauthorized) => {
            updates.send_replace(View::AuthorizationRequired);
            return;
        }
        Err(SessionFault::StaleRun) => {
            updates.send_replace(View::StaleRun);
            return;
        }
        Err(SessionFault::Protocol(reason)) => {
            updates.send_replace(View::Disconnected(format!(
                "サーバーの応答形式を確認できませんでした ({reason})"
            )));
            return;
        }
        Err(SessionFault::Transport) => {
            updates.send_replace(View::Disconnected(
                "サーバーへ接続できませんでした".to_owned(),
            ));
            return;
        }
    };

    let mut assembler = ProjectionAssembler::new(target);
    let mut acknowledged = false;
    let mut next_id: u32 = 10;
    let mut keepalive = interval_at(Instant::now() + KEEPALIVE_INTERVAL, KEEPALIVE_INTERVAL);
    keepalive.set_missed_tick_behavior(MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            biased;
            _ = &mut stop => {
                let _ = timeout(Duration::from_millis(500), socket.close(None)).await;
                return;
            }
            _ = updates.closed() => {
                let _ = timeout(Duration::from_millis(500), socket.close(None)).await;
                return;
            }
            frame = socket.next() => {
                match frame {
                    Some(Ok(Message::Text(text))) => {
                        let text_str = text.as_str();
                        #[derive(Deserialize)]
                        struct Header<'a> {
                            #[serde(borrow)]
                            event: Option<&'a str>,
                        }
                        let Ok(header) = serde_json::from_str::<Header<'_>>(text_str) else {
                            updates.send_replace(View::Disconnected("端末フレームの解析に失敗しました".to_owned()));
                            return;
                        };
                        match header.event {
                            Some("terminal_begin" | "terminal_rows" | "terminal_commit") => {
                                let event_name = header.event.unwrap();
                                match assembler.apply_event(event_name, text_str) {
                                    Ok(Some(CommitOutcome::Live(snapshot))) => {
                                        let seq = snapshot.sequence;
                                        let ack = json!({
                                            "id": 0,
                                            "method": "pane_ack",
                                            "params": {
                                                "pane_id": target.pane_id,
                                                "run_id": target.run_id,
                                                "sequence": seq.to_string(),
                                            }
                                        });
                                        if send_ws_json(&mut socket, ack).await.is_err() {
                                            updates.send_replace(View::Disconnected("接続が切断されました".to_owned()));
                                            return;
                                        }
                                        acknowledged = true;
                                        updates.send_replace(View::Connected(snapshot));
                                    }
                                    Ok(Some(CommitOutcome::Exited { snapshot, code, .. })) => {
                                        updates.send_replace(View::Exited {
                                            snapshot: Some(snapshot),
                                            code,
                                        });
                                        return;
                                    }
                                    Ok(None) => {}
                                    Err(ProjectionError::WrongTarget) => {
                                        updates.send_replace(View::StaleRun);
                                        return;
                                    }
                                    Err(_) => {
                                        updates.send_replace(View::Disconnected("端末表示の同期に失敗しました".to_owned()));
                                        return;
                                    }
                                }
                            }
                            Some("state_changed") => {
                                if let Ok(val) = serde_json::from_str::<Value>(text_str)
                                    && let Some(state_val) = val.get("state")
                                    && json_workspace_owns_pane(
                                        state_val,
                                        target.workspace_id,
                                        target.pane_id,
                                    ) == Some(false)
                                {
                                    updates.send_replace(View::StaleRun);
                                    return;
                                }
                            }
                            Some(_) => {}
                            None => {
                                if let Ok(val) = serde_json::from_str::<Value>(text_str)
                                    && let Some(err) = val.get("error")
                                {
                                    if err["code"] == "authentication_required" {
                                        updates.send_replace(View::AuthorizationRequired);
                                        return;
                                    }
                                    if matches!(
                                        err["code"].as_str(),
                                        Some("pane_not_found" | "pane_not_running" | "run_changed" | "conflict")
                                    ) {
                                        updates.send_replace(View::StaleRun);
                                        return;
                                    }
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Ping(_))) => {
                        let _ = timeout(WRITE_TIME, socket.flush()).await;
                    }
                    Some(Ok(Message::Pong(_))) => {}
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => {
                        updates.send_replace(View::Disconnected("接続が切断されました".to_owned()));
                        return;
                    }
                    Some(Ok(_)) => {
                        updates.send_replace(View::Disconnected("不正なフレームを受信しました".to_owned()));
                        return;
                    }
                }
            }
            cmd = commands.recv() => {
                let Some(cmd) = cmd else { return; };
                match cmd {
                    Command::Input(bytes) => {
                        if !acknowledged || bytes.is_empty() {
                            continue;
                        }
                        for chunk in bytes.chunks(MAX_INPUT_BYTES) {
                            let Some(id) = next_id.checked_add(1) else {
                                updates.send_replace(View::Disconnected("送信ID上限に達しました".to_owned()));
                                return;
                            };
                            next_id = id;
                            let req = json!({
                                "id": id,
                                "method": "pane_input",
                                "params": {
                                    "pane_id": target.pane_id,
                                    "run_id": target.run_id,
                                    "data_base64": encode_base64_url_nopad(chunk),
                                }
                            });
                            if send_ws_json(&mut socket, req).await.is_err() {
                                updates.send_replace(View::Disconnected("入力送信に失敗しました".to_owned()));
                                return;
                            }
                        }
                    }
                    Command::Resize(req) => {
                        let clamped = ResizeRequest::clamped(
                            req.cols,
                            req.rows,
                            req.pixel_width,
                            req.pixel_height,
                        );
                        match endpoint
                            .pane_resize(
                                session,
                                target.pane_id,
                                target.run_id,
                                connection_id,
                                clamped.cols,
                                clamped.rows,
                                clamped.pixel_width,
                                clamped.pixel_height,
                            )
                            .await
                        {
                            Ok(resp) if matches!(resp.status.as_u16(), 401 | 403) => {
                                updates.send_replace(View::AuthorizationRequired);
                                return;
                            }
                            Err(HttpError::Unauthorized) => {
                                updates.send_replace(View::AuthorizationRequired);
                                return;
                            }
                            _ => {}
                        }
                    }
                    Command::UploadClipboardImage(png_bytes) => {
                        if !acknowledged || png_bytes.is_empty() {
                            continue;
                        }
                        match endpoint
                            .pane_upload_clipboard_image(
                                session,
                                target.pane_id,
                                target.run_id,
                                connection_id,
                                png_bytes,
                            )
                            .await
                        {
                            Ok(resp) if resp.status.as_u16() == 201 => {
                                if let Ok(val) = serde_json::from_slice::<Value>(&resp.body)
                                    && let Some(path) = val.get("path").and_then(Value::as_str)
                                {
                                    let paste = format!("{path} ");
                                    let Some(id) = next_id.checked_add(1) else {
                                        continue;
                                    };
                                    next_id = id;
                                    let req = json!({
                                        "id": id,
                                        "method": "pane_input",
                                        "params": {
                                            "pane_id": target.pane_id,
                                            "run_id": target.run_id,
                                            "data_base64": encode_base64_url_nopad(paste.as_bytes()),
                                        }
                                    });
                                    let _ = send_ws_json(&mut socket, req).await;
                                }
                            }
                            Ok(resp) if matches!(resp.status.as_u16(), 401 | 403) => {
                                updates.send_replace(View::AuthorizationRequired);
                                return;
                            }
                            Err(HttpError::Unauthorized) => {
                                updates.send_replace(View::AuthorizationRequired);
                                return;
                            }
                            _ => {}
                        }
                    }
                    Command::UploadDroppedFile { name, bytes } => {
                        if !acknowledged || name.is_empty() {
                            continue;
                        }
                        let encoded = encode_base64_url_nopad(name.as_bytes());
                        match endpoint
                            .pane_upload_dropped_file(
                                session,
                                target.pane_id,
                                target.run_id,
                                connection_id,
                                encoded,
                                bytes,
                            )
                            .await
                        {
                            Ok(resp) if resp.status.as_u16() == 201 => {
                                if let Ok(val) = serde_json::from_slice::<Value>(&resp.body)
                                    && let Some(path) = val.get("path").and_then(Value::as_str)
                                {
                                    let quoted = if path.contains(' ') {
                                        format!("'{}' ", path.replace('\'', "'\\''"))
                                    } else {
                                        format!("{path} ")
                                    };
                                    let Some(id) = next_id.checked_add(1) else {
                                        continue;
                                    };
                                    next_id = id;
                                    let req = json!({
                                        "id": id,
                                        "method": "pane_input",
                                        "params": {
                                            "pane_id": target.pane_id,
                                            "run_id": target.run_id,
                                            "data_base64": encode_base64_url_nopad(quoted.as_bytes()),
                                        }
                                    });
                                    let _ = send_ws_json(&mut socket, req).await;
                                }
                            }
                            Ok(resp) if matches!(resp.status.as_u16(), 401 | 403) => {
                                updates.send_replace(View::AuthorizationRequired);
                                return;
                            }
                            Err(HttpError::Unauthorized) => {
                                updates.send_replace(View::AuthorizationRequired);
                                return;
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ = keepalive.tick() => {
                if timeout(WRITE_TIME, socket.send(Message::Ping(Vec::new().into())))
                    .await
                    .is_err()
                {
                    updates.send_replace(View::Disconnected("接続が切断されました".to_owned()));
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_target() -> Target {
        Target {
            workspace_id: Uuid::from_u128(0x101),
            pane_id: Uuid::from_u128(0x102),
            run_id: Uuid::from_u128(0x103),
        }
    }

    fn make_begin_json(target: Target, seq: u64, row_key: &str) -> String {
        let palette = HostPalette::default();
        json!({
            "event": "terminal_begin",
            "pane_id": target.pane_id,
            "run_id": target.run_id,
            "sequence": seq.to_string(),
            "base_sequence": null,
            "cols": 4,
            "rows": 1,
            "normal": {
                "history": 0,
                "cursor": [2, 0],
                "lines": [row_key],
            },
            "alternate": {
                "history": 0,
                "cursor": [0, 0],
                "lines": [row_key],
            },
            "alternate_active": false,
            "cursor": {
                "visible": true,
                "shape": "block",
                "blinking": false,
            },
            "input": {
                "application_cursor": false,
                "application_keypad": false,
                "bracketed_paste": true,
                "focus_reporting": false,
                "mouse_click": false,
                "mouse_motion": false,
                "mouse_drag": false,
                "mouse_sgr": false,
                "mouse_utf8": false,
                "alternate_scroll": false,
                "line_feed_new_line": false,
                "disambiguate_escape_codes": false,
                "report_event_types": false,
                "report_alternate_keys": false,
                "report_all_keys_as_escape": false,
                "report_associated_text": false,
            },
            "palette": [],
            "host_palette": {
                "foreground": palette.foreground,
                "background": palette.background,
                "cursor": palette.cursor,
                "ansi": palette.ansi,
            },
            "metadata": {
                "title": "bash",
                "cwd_uri": null,
                "progress": null,
            }
        })
        .to_string()
    }

    fn make_rows_json(target: Target, seq: u64, row_key: &str, text: &str) -> String {
        let cells: Vec<u16> = text
            .chars()
            .map(|c| ((c.len_utf8() as u16) << 2) | 1)
            .collect();
        json!({
            "event": "terminal_rows",
            "pane_id": target.pane_id,
            "run_id": target.run_id,
            "sequence": seq.to_string(),
            "rows": [{
                "key": row_key,
                "text": text,
                "cells": cells,
                "styles": [{
                    "column": 0,
                    "style": {
                        "foreground": "foreground",
                        "background": "background",
                        "underline_color": null,
                        "underline": "none",
                        "bold": true,
                        "dim": false,
                        "italic": false,
                        "blink": false,
                        "overline": false,
                        "inverse": false,
                        "hidden": false,
                        "strikethrough": false,
                    },
                    "hyperlink": null,
                }],
                "wrapped": false,
                "wide_wrap_pad": false,
            }]
        })
        .to_string()
    }

    fn make_commit_json(target: Target, seq: u64, exit_code: Option<i32>) -> String {
        let exit = exit_code.map(|code| json!({"code": code}));
        json!({
            "event": "terminal_commit",
            "pane_id": target.pane_id,
            "run_id": target.run_id,
            "sequence": seq.to_string(),
            "exit": exit,
            "error": null,
        })
        .to_string()
    }

    #[test]
    fn encodes_keys_modifiers_and_bracketed_paste_safely() {
        let normal = InputModes::default();
        let app = InputModes {
            application_cursor: true,
            ..Default::default()
        };
        assert_eq!(
            encode_key(KeyInput::Char('a'), Modifiers::default(), normal),
            Some(b"a".to_vec())
        );
        assert_eq!(
            encode_key(
                KeyInput::Char('c'),
                Modifiers {
                    ctrl: true,
                    ..Default::default()
                },
                normal
            ),
            Some(vec![0x03])
        );
        assert_eq!(
            encode_key(KeyInput::Enter, Modifiers::default(), normal),
            Some(b"\r".to_vec())
        );
        assert_eq!(
            encode_key(KeyInput::Up, Modifiers::default(), normal),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            encode_key(KeyInput::Up, Modifiers::default(), app),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(
            encode_key(
                KeyInput::Tab,
                Modifiers {
                    shift: true,
                    ..Default::default()
                },
                normal
            ),
            Some(b"\x1b[Z".to_vec())
        );
        assert_eq!(
            encode_key(KeyInput::F(1), Modifiers::default(), normal),
            Some(b"\x1bOP".to_vec())
        );
        assert_eq!(
            encode_key(KeyInput::Char('あ'), Modifiers::default(), normal),
            Some("あ".as_bytes().to_vec())
        );

        let pasted = encode_paste("hello\x1b[201~evil\nworld", true);
        assert_eq!(pasted, b"\x1b[200~helloevil\rworld\x1b[201~");
        assert_eq!(encode_paste("a\r\nb", false), b"a\rb");
    }

    #[test]
    fn clamps_resize_dimensions_and_validates_target_uuids() {
        let r = ResizeRequest::clamped(0, 0, 100, 100);
        assert_eq!(r.cols, MIN_COLS);
        assert_eq!(r.rows, MIN_ROWS);
        let r2 = ResizeRequest::clamped(9999, 9999, 100, 100);
        assert_eq!(r2.cols, MAX_COLS);
        assert_eq!(r2.rows, MAX_ROWS);

        assert!(sample_target().valid());
        assert!(
            !Target {
                run_id: Uuid::nil(),
                ..sample_target()
            }
            .valid()
        );
    }

    #[test]
    fn assembles_projection_snapshot_and_rejects_mismatched_run_id() {
        let target = sample_target();
        let mut assembler = ProjectionAssembler::new(target);

        assert!(
            assembler
                .apply_event("terminal_begin", &make_begin_json(target, 1, "1.1"))
                .unwrap()
                .is_none()
        );
        assert!(
            assembler
                .apply_event("terminal_rows", &make_rows_json(target, 1, "1.1", "hi  "))
                .unwrap()
                .is_none()
        );
        let outcome = assembler
            .apply_event("terminal_commit", &make_commit_json(target, 1, None))
            .unwrap()
            .unwrap();
        let CommitOutcome::Live(snap) = outcome else {
            panic!("expected live snapshot");
        };
        assert_eq!(snap.cols, 4);
        assert_eq!(snap.rows, 1);
        assert_eq!(snap.visible_plain_text(0), "hi");
        assert!(snap.input_modes.bracketed_paste);
        assert_eq!(snap.cursor_pos, (2, 0));

        // Second commit reuses cached row "1.1" without resending terminal_rows.
        assembler
            .apply_event("terminal_begin", &make_begin_json(target, 2, "1.1"))
            .unwrap();
        let exited = assembler
            .apply_event("terminal_commit", &make_commit_json(target, 2, Some(0)))
            .unwrap()
            .unwrap();
        assert!(matches!(
            exited,
            CommitOutcome::Exited { code: Some(0), .. }
        ));

        // Mismatched run_id is strictly rejected.
        let wrong = Target {
            run_id: Uuid::from_u128(0x999),
            ..target
        };
        assert_eq!(
            assembler
                .apply_event("terminal_begin", &make_begin_json(wrong, 3, "1.1"))
                .err(),
            Some(ProjectionError::WrongTarget)
        );
    }

    #[test]
    fn encodes_url_safe_base64_without_padding() {
        assert_eq!(encode_base64_url_nopad(b""), "");
        assert_eq!(encode_base64_url_nopad(b"f"), "Zg");
        assert_eq!(encode_base64_url_nopad(b"fo"), "Zm8");
        assert_eq!(encode_base64_url_nopad(b"foo"), "Zm9v");
        assert_eq!(encode_base64_url_nopad(&[0xfb, 0xff]), "-_8");
    }

    #[tokio::test]
    async fn follow_streams_snapshot_and_delivers_fenced_input_and_resize() {
        use sodashitsu_domain::{
            Focus, Layout, Pane, PaneContent, SessionDocument, Snapshot, Tab, Workspace,
        };
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};

        const SESSION: &str = "Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X";
        let target = sample_target();
        let tab_id = Uuid::from_u128(0x104);
        let conn_id = Uuid::from_u128(0x105);

        let doc = SessionDocument::new(Snapshot {
            saved_ms: 1000,
            workspaces: vec![Workspace {
                id: target.workspace_id,
                label: "ws".into(),
                cwd: "/tmp".into(),
                project_dir: None,
                group_id: None,
                active_tab_id: tab_id,
                tabs: vec![Tab {
                    id: tab_id,
                    label: "t".into(),
                    focused_pane_id: target.pane_id,
                    zoomed_pane_id: None,
                    layout: Layout::Pane {
                        pane_id: target.pane_id,
                    },
                    views: vec![],
                    app_perspective: None,
                    panes: vec![Pane {
                        id: target.pane_id,
                        label: Some("sh".into()),
                        content: PaneContent::Terminal {
                            cwd: "/tmp".into(),
                            shell: "/bin/sh".into(),
                        },
                    }],
                }],
            }],
            groups: vec![],
            focus: Some(Focus {
                workspace_id: target.workspace_id,
                tab_id,
                pane_id: target.pane_id,
            }),
        })
        .unwrap();
        let doc_val = serde_json::to_value(&doc).unwrap();
        let status_body = serde_json::to_vec(&json!({
            "pane_id": target.pane_id,
            "run_id": target.run_id,
            "status": "running",
            "pid": 1234,
        }))
        .unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let endpoint = Loopback::parse(&format!("http://{addr}")).unwrap();

        let (input_seen_tx, input_seen_rx) = oneshot::channel::<String>();
        let (resize_seen_tx, resize_seen_rx) = oneshot::channel::<(String, String, String)>();

        let server = tokio::spawn(async move {
            // 1. HTTP GET /api/v1/panes/{id}/status
            let (mut peer, _) = listener.accept().await.unwrap();
            let mut req_buf = Vec::new();
            while !req_buf.ends_with(b"\r\n\r\n") {
                req_buf.push(peer.read_u8().await.unwrap());
            }
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                status_body.len()
            );
            peer.write_all(resp.as_bytes()).await.unwrap();
            peer.write_all(&status_body).await.unwrap();
            drop(peer);

            // 2. WebSocket /api/v1/ws
            let (ws_peer, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_hdr_async(
                ws_peer,
                |_req: &Request, mut res: Response| {
                    res.headers_mut().insert(
                        "sec-websocket-protocol",
                        sodashitsu_management_client::PROTOCOL.parse().unwrap(),
                    );
                    Ok(res)
                },
            )
            .await
            .unwrap();
            ws.send(Message::Text(
                json!({"event": "welcome", "connection_id": conn_id})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();

            // Expect state_read (id=1)
            let msg1 = ws.next().await.unwrap().unwrap().into_text().unwrap();
            let v1: Value = serde_json::from_str(&msg1).unwrap();
            assert_eq!(v1["method"], "state_read");
            ws.send(Message::Text(
                json!({"id": 1, "result": doc_val}).to_string().into(),
            ))
            .await
            .unwrap();

            // Expect pane_subscribe (id=2)
            let msg2 = ws.next().await.unwrap().unwrap().into_text().unwrap();
            let v2: Value = serde_json::from_str(&msg2).unwrap();
            assert_eq!(v2["method"], "pane_subscribe");
            assert_eq!(v2["params"]["run_id"], target.run_id.to_string());
            ws.send(Message::Text(
                json!({"id": 2, "result": {"subscribed": true}})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();

            // Stream projection transaction
            ws.send(Message::Text(make_begin_json(target, 1, "1.1").into()))
                .await
                .unwrap();
            ws.send(Message::Text(
                make_rows_json(target, 1, "1.1", "ok  ").into(),
            ))
            .await
            .unwrap();
            ws.send(Message::Text(make_commit_json(target, 1, None).into()))
                .await
                .unwrap();

            // Expect pane_ack
            let ack_msg = ws.next().await.unwrap().unwrap().into_text().unwrap();
            let ack_val: Value = serde_json::from_str(&ack_msg).unwrap();
            assert_eq!(ack_val["method"], "pane_ack");
            assert_eq!(ack_val["params"]["sequence"], "1");

            // Handle concurrent HTTP resize + WS pane_input
            let resize_task = tokio::spawn(async move {
                let (mut rpeer, _) = listener.accept().await.unwrap();
                let mut hdr = Vec::new();
                while !hdr.ends_with(b"\r\n\r\n") {
                    hdr.push(rpeer.read_u8().await.unwrap());
                }
                let hstr = String::from_utf8(hdr).unwrap();
                let clen = hstr
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                let mut body = vec![0u8; clen];
                rpeer.read_exact(&mut body).await.unwrap();
                let run_hdr = hstr
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("soda-run-id")
                            .then(|| v.trim().to_owned())
                    })
                    .unwrap_or_default();
                let conn_hdr = hstr
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("soda-connection-id")
                            .then(|| v.trim().to_owned())
                    })
                    .unwrap_or_default();
                let _ = resize_seen_tx.send((run_hdr, conn_hdr, String::from_utf8(body).unwrap()));
                rpeer
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                    )
                    .await
                    .unwrap();
            });

            let input_msg = ws.next().await.unwrap().unwrap().into_text().unwrap();
            let input_val: Value = serde_json::from_str(&input_msg).unwrap();
            assert_eq!(input_val["method"], "pane_input");
            assert_eq!(input_val["params"]["run_id"], target.run_id.to_string());
            let _ = input_seen_tx.send(
                input_val["params"]["data_base64"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
            );

            resize_task.await.unwrap();
        });

        let (updates_tx, mut updates_rx) = watch::channel(View::Connecting);
        let (cmd_tx, cmd_rx) = mpsc::channel(8);
        let (stop_tx, stop_rx) = oneshot::channel();
        let driver = tokio::spawn(async move {
            follow(endpoint, SESSION, target, updates_tx, cmd_rx, stop_rx).await;
        });

        // Wait for Connected snapshot
        timeout(Duration::from_secs(5), async {
            loop {
                updates_rx.changed().await.unwrap();
                if let View::Connected(snap) = updates_rx.borrow().clone() {
                    assert_eq!(snap.visible_plain_text(0), "ok");
                    break;
                }
            }
        })
        .await
        .unwrap();

        cmd_tx.send(Command::Input(b"hi\r".to_vec())).await.unwrap();
        cmd_tx
            .send(Command::Resize(ResizeRequest::clamped(100, 30, 800, 480)))
            .await
            .unwrap();

        let b64 = timeout(Duration::from_secs(5), input_seen_rx)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(b64, encode_base64_url_nopad(b"hi\r"));

        let (run_h, conn_h, resize_body) = timeout(Duration::from_secs(5), resize_seen_rx)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(run_h, target.run_id.to_string());
        assert_eq!(conn_h, conn_id.to_string());
        assert!(resize_body.contains("\"cols\":100") && resize_body.contains("\"rows\":30"));

        let _ = stop_tx.send(());
        driver.await.unwrap();
        server.await.unwrap();
    }
}
