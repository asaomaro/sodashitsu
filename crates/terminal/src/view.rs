//! Borrowed observation; inspecting inactive buffers never swaps or mutates them.
use crate::{Error, Session};
use alacritty_terminal::{
    grid::{Dimensions, Grid},
    index::{Column, Line},
    term::{
        TermMode,
        cell::{Cell as NativeCell, Flags},
    },
    vte::ansi::Color as NativeColor,
};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Default,
    Standard(u8),
    Indexed(u8),
    Rgb(u8, u8, u8),
    /// Native named colors other than default foreground/background; not wire colors.
    OtherNamed(u16),
}
fn color(c: NativeColor) -> Color {
    use alacritty_terminal::vte::ansi::NamedColor;
    match c {
        NativeColor::Spec(c) => Color::Rgb(c.r, c.g, c.b),
        NativeColor::Indexed(n) => Color::Indexed(n),
        NativeColor::Named(n) if (n as u16) < 16 => Color::Standard(n as u8),
        NativeColor::Named(NamedColor::Foreground | NamedColor::Background) => Color::Default,
        NativeColor::Named(n) => Color::OtherNamed(n as u16),
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attributes {
    pub foreground: Color,
    pub background: Color,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub blink: bool,
    pub overline: bool,
    pub inverse: bool,
    pub hidden: bool,
    pub strikethrough: bool,
    pub underline_color: Option<Color>,
    /// Diagnostic native flags, including underline style/wide/wrap. Not a wire format.
    pub native_flags: u32,
}
#[derive(Clone, Copy)]
pub struct CellRef<'a>(pub(crate) &'a NativeCell);
impl<'a> CellRef<'a> {
    pub fn character(self) -> char {
        self.0.c
    }
    pub fn zero_width(self) -> impl Iterator<Item = char> + 'a {
        self.0.zerowidth().unwrap_or_default().iter().copied()
    }
    pub fn is_leading_wide_char_spacer(self) -> bool {
        self.0.flags().contains(Flags::LEADING_WIDE_CHAR_SPACER)
    }
    pub fn width(self) -> u8 {
        if self.0.flags().contains(Flags::WIDE_CHAR_SPACER) {
            0
        } else if self.0.flags().contains(Flags::WIDE_CHAR) {
            2
        } else {
            1
        }
    }
    /// Native glyph and combining characters; wide spacers carry no text.
    pub fn text(self) -> String {
        let mut s = if self.width() == 0 {
            String::new()
        } else {
            self.character().to_string()
        };
        s.extend(self.zero_width());
        s
    }
    pub fn attributes(self) -> Attributes {
        let c = self.0;
        Attributes {
            foreground: color(c.fg()),
            background: color(c.bg()),
            bold: c.flags().contains(Flags::BOLD),
            dim: c.flags().contains(Flags::DIM),
            italic: c.flags().contains(Flags::ITALIC),
            underline: c.flags().intersects(Flags::ALL_UNDERLINES),
            blink: c.flags().contains(Flags::BLINK),
            overline: c.flags().contains(Flags::OVERLINE),
            inverse: c.flags().contains(Flags::INVERSE),
            hidden: c.flags().contains(Flags::HIDDEN),
            strikethrough: c.flags().contains(Flags::STRIKEOUT),
            underline_color: c.underline_color().map(color),
            native_flags: c.flags().bits(),
        }
    }
    pub fn hyperlink(self) -> Option<String> {
        self.0.hyperlink().map(|h| h.uri().to_owned())
    }
    pub fn to_owned(self) -> CellData {
        CellData {
            text: self.text(),
            width: self.width(),
            attributes: self.attributes(),
            hyperlink: self.hyperlink(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellData {
    pub text: String,
    pub width: u8,
    pub attributes: Attributes,
    pub hyperlink: Option<String>,
}
#[derive(Clone, Copy)]
pub struct BufferView<'a> {
    pub(crate) grid: &'a Grid<NativeCell>,
}
impl<'a> BufferView<'a> {
    /// Native history is indexed with negative rows; visible rows start at zero.
    pub fn line_range(self) -> Range<i32> {
        -(self.grid.history_size() as i32)..self.grid.screen_lines() as i32
    }
    pub fn history_lines(self) -> usize {
        self.grid.history_size()
    }
    pub fn columns(self) -> usize {
        self.grid.columns()
    }
    pub fn rows(self) -> usize {
        self.grid.screen_lines()
    }
    pub fn cursor(self) -> (usize, usize) {
        (
            self.grid.cursor.point.column.0 + usize::from(self.grid.cursor.input_needs_wrap),
            self.grid.cursor.point.line.0 as usize,
        )
    }
    pub fn cell(self, line: i32, column: usize) -> Option<CellRef<'a>> {
        if !self.line_range().contains(&line) || column >= self.columns() {
            return None;
        }
        Some(CellRef(&self.grid[Line(line)][Column(column)]))
    }
    /// Bounded UTF-8 suffix of the current buffer's logical lines.
    pub fn logical_tail(self, max_lines: usize, max_bytes: usize) -> Vec<String> {
        const MAX_SCANNED_CELLS: usize = 1024 * 1024;
        let mut budget = max_bytes.min(16 * 1024);
        let mut scanned = 0;
        let mut exhausted = false;
        let mut output = Vec::new();
        let mut rows = self.line_range().rev().peekable();
        while output.len() < max_lines.min(500) && budget != 0 && !exhausted {
            let Some(mut row) = rows.next() else { break };
            let mut reversed = Vec::new();
            loop {
                for col in (0..self.columns()).rev() {
                    scanned += 1;
                    if scanned > MAX_SCANNED_CELLS {
                        exhausted = true;
                        break;
                    }
                    let Some(cell) = self.cell(row, col) else {
                        continue;
                    };
                    if cell.width() == 0 {
                        continue;
                    }
                    let combining: Vec<_> = cell.zero_width().collect();
                    let character = cell.character();
                    if reversed.is_empty() && combining.is_empty() && character == ' ' {
                        continue;
                    }
                    for ch in combining
                        .into_iter()
                        .rev()
                        .chain(std::iter::once(character))
                    {
                        let Some(next) = budget.checked_sub(ch.len_utf8()) else {
                            exhausted = true;
                            break;
                        };
                        budget = next;
                        reversed.push(ch);
                    }
                    if exhausted {
                        break;
                    }
                }
                if exhausted
                    || !rows
                        .peek()
                        .is_some_and(|next| self.wrapped(*next) == Some(true))
                {
                    break;
                }
                row = rows.next().expect("a wrapping row was inspected");
            }
            if !reversed.is_empty() || !output.is_empty() {
                output.push(reversed.into_iter().rev().collect());
                budget = budget.saturating_sub(1);
            }
        }
        output.reverse();
        output
    }

    /// Native end-of-row cell marker, rather than canonical wrapped-from-previous state.
    pub fn wrapped(self, line: i32) -> Option<bool> {
        self.cell(line, self.columns() - 1)
            .map(|c| c.0.flags().contains(Flags::WRAPLINE))
    }
}
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub(crate) session: &'a Session,
}
impl Session {
    pub fn view(&self) -> View<'_> {
        View { session: self }
    }
}
impl<'a> View<'a> {
    pub fn alternate_active(self) -> bool {
        self.session.term.mode().contains(TermMode::ALT_SCREEN)
    }
    pub fn active(self) -> BufferView<'a> {
        BufferView {
            grid: self.session.term.grid(),
        }
    }
    pub fn normal(self) -> BufferView<'a> {
        BufferView {
            grid: if self.alternate_active() {
                self.session.term.inactive_grid()
            } else {
                self.session.term.grid()
            },
        }
    }
    pub fn alternate(self) -> BufferView<'a> {
        BufferView {
            grid: if self.alternate_active() {
                self.session.term.grid()
            } else {
                self.session.term.inactive_grid()
            },
        }
    }
    pub fn bracketed_paste(self) -> bool {
        self.session.term.mode().contains(TermMode::BRACKETED_PASTE)
    }
    pub fn application_cursor_keys(self) -> bool {
        self.session.term.mode().contains(TermMode::APP_CURSOR)
    }
    pub fn cursor_visible(self) -> bool {
        self.session.term.mode().contains(TermMode::SHOW_CURSOR)
    }
    pub fn input_modes(self) -> crate::render::InputModes {
        crate::render::InputModes::read(*self.session.term.mode())
    }
    /// Native diagnostic flags, not a product wire or persistence format.
    pub fn native_mode_bits(self) -> u32 {
        self.session.term.mode().bits()
    }
    /// An owned visible diagnostic projection. Uses O(cols*rows) allocations; prefer borrowed reads.
    pub fn projection(self) -> Result<Projection, Error> {
        let b = self.active();
        // Prevent a shared large hyperlink from being copied into every cell's owned value.
        // This is an output payload/metadata budget, not an exact allocator/RSS bound.
        let mut cost = b
            .rows()
            .checked_mul(std::mem::size_of::<Vec<CellData>>())
            .and_then(|n| {
                n.checked_add(
                    b.rows()
                        .checked_mul(b.columns())?
                        .checked_mul(std::mem::size_of::<CellData>())?,
                )
            })
            .ok_or(Error::ObservationBudget)?;
        for y in 0..b.rows() as i32 {
            for x in 0..b.columns() {
                let c = b.cell(y, x).expect("visible cell");
                let text = usize::from(c.width() != 0) * c.character().len_utf8()
                    + c.zero_width().map(char::len_utf8).sum::<usize>();
                let link = c.0.hyperlink().map_or(0, |h| h.uri().len());
                cost = cost
                    .checked_add(text)
                    .and_then(|n| n.checked_add(link))
                    .ok_or(Error::ObservationBudget)?;
                if cost > 8 * 1024 * 1024 {
                    return Err(Error::ObservationBudget);
                }
            }
        }
        Ok(Projection {
            dimensions: (b.columns(), b.rows()),
            cursor: b.cursor(),
            cells: (0..b.rows() as i32)
                .map(|y| {
                    (0..b.columns())
                        .map(|x| b.cell(y, x).expect("visible cell").to_owned())
                        .collect()
                })
                .collect(),
            bracketed_paste: self.bracketed_paste(),
            application_cursor_keys: self.application_cursor_keys(),
            alternate: self.alternate_active(),
        })
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Projection {
    pub dimensions: (usize, usize),
    pub cursor: (usize, usize),
    pub cells: Vec<Vec<CellData>>,
    pub bracketed_paste: bool,
    pub application_cursor_keys: bool,
    pub alternate: bool,
}
