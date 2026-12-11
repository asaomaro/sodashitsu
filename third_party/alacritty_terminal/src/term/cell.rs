use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use bitflags::bitflags;
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

use crate::grid::{self, GridCell};
use crate::index::Column;
use crate::term::InlineImageTile;
use crate::vte::ansi::{Color, Hyperlink as VteHyperlink, NamedColor};

mod storage;
pub use self::storage::Cell;

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    #[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
    pub struct Flags: u32 {
        const INVERSE                   = 0b0000_0000_0000_0001;
        const BOLD                      = 0b0000_0000_0000_0010;
        const ITALIC                    = 0b0000_0000_0000_0100;
        const BOLD_ITALIC               = 0b0000_0000_0000_0110;
        const UNDERLINE                 = 0b0000_0000_0000_1000;
        const WRAPLINE                  = 0b0000_0000_0001_0000;
        const WIDE_CHAR                 = 0b0000_0000_0010_0000;
        const WIDE_CHAR_SPACER          = 0b0000_0000_0100_0000;
        const DIM                       = 0b0000_0000_1000_0000;
        const DIM_BOLD                  = 0b0000_0000_1000_0010;
        const HIDDEN                    = 0b0000_0001_0000_0000;
        const STRIKEOUT                 = 0b0000_0010_0000_0000;
        const LEADING_WIDE_CHAR_SPACER  = 0b0000_0100_0000_0000;
        const DOUBLE_UNDERLINE          = 0b0000_1000_0000_0000;
        const UNDERCURL                 = 0b0001_0000_0000_0000;
        const DOTTED_UNDERLINE          = 0b0010_0000_0000_0000;
        const DASHED_UNDERLINE          = 0b0100_0000_0000_0000;
        const BLINK                     = 1 << 15;
        const OVERLINE                  = 1 << 16;
        const ALL_UNDERLINES            = Self::UNDERLINE.bits() | Self::DOUBLE_UNDERLINE.bits()
                                        | Self::UNDERCURL.bits() | Self::DOTTED_UNDERLINE.bits()
                                        | Self::DASHED_UNDERLINE.bits();
    }
}

/// Counter for hyperlinks without explicit ID.
static HYPERLINK_ID_SUFFIX: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Hyperlink {
    inner: Arc<HyperlinkInner>,
}

impl Hyperlink {
    pub fn new<T: ToString>(id: Option<T>, uri: String) -> Self {
        let inner = Arc::new(HyperlinkInner::new(id, uri));
        Self { inner }
    }

    pub fn id(&self) -> &str {
        &self.inner.id
    }

    pub fn uri(&self) -> &str {
        &self.inner.uri
    }
}

impl From<VteHyperlink> for Hyperlink {
    fn from(value: VteHyperlink) -> Self {
        Self::new(value.id, value.uri)
    }
}

impl From<Hyperlink> for VteHyperlink {
    fn from(val: Hyperlink) -> Self {
        VteHyperlink {
            id: Some(val.id().to_owned()),
            uri: val.uri().to_owned(),
        }
    }
}

#[derive(Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
struct HyperlinkInner {
    /// Identifier for the given hyperlink.
    id: String,

    /// Resource identifier of the hyperlink.
    uri: String,
}

impl HyperlinkInner {
    pub fn new<T: ToString>(id: Option<T>, uri: String) -> Self {
        let id = match id {
            Some(id) => id.to_string(),
            None => {
                let mut id = HYPERLINK_ID_SUFFIX
                    .fetch_add(1, Ordering::Relaxed)
                    .to_string();
                id.push_str("_alacritty");
                id
            }
        };

        Self { id, uri }
    }
}

/// Trait for determining if a reset should be performed.
pub trait ResetDiscriminant<T> {
    /// Value based on which equality for the reset will be determined.
    fn discriminant(&self) -> T;
}

impl<T: Copy> ResetDiscriminant<T> for T {
    fn discriminant(&self) -> T {
        *self
    }
}

impl ResetDiscriminant<Color> for Cell {
    fn discriminant(&self) -> Color {
        self.bg()
    }
}

/// Dynamically allocated cell content.
///
/// This storage is reserved for cell attributes which are rarely set. This allows reducing the
/// allocation required ahead of time for every cell, with some additional overhead when the extra
/// storage is actually required.
#[derive(Default, Debug, Clone, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct CellExtra {
    zerowidth: Vec<char>,
    underline_color: Option<Color>,
    hyperlink: Option<Hyperlink>,
    #[cfg_attr(feature = "serde", serde(skip))]
    inline_image: Option<InlineImageTile>,
}

impl PartialEq for Cell {
    fn eq(&self, other: &Self) -> bool {
        self.c == other.c
            && self.fg() == other.fg()
            && self.bg() == other.bg()
            && self.flags() == other.flags()
            && self.extra() == other.extra()
    }
}

impl Eq for Cell {}

impl fmt::Debug for Cell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cell")
            .field("c", &self.c)
            .field("fg", &self.fg())
            .field("bg", &self.bg())
            .field("flags", &self.flags())
            .field("extra", &self.extra())
            .finish()
    }
}

#[cfg(feature = "serde")]
impl Serialize for Cell {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(rename = "Cell")]
        struct SemanticCell<'a> {
            c: char,
            fg: Color,
            bg: Color,
            flags: Flags,
            extra: Option<&'a CellExtra>,
        }
        SemanticCell {
            c: self.c,
            fg: self.fg(),
            bg: self.bg(),
            flags: self.flags(),
            extra: self.extra(),
        }
        .serialize(serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de> Deserialize<'de> for Cell {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename = "Cell")]
        struct SemanticCell {
            c: char,
            fg: Color,
            bg: Color,
            flags: Flags,
            extra: Option<CellExtra>,
        }
        let cell = SemanticCell::deserialize(deserializer)?;
        Ok(Self::from_parts(
            cell.c, cell.fg, cell.bg, cell.flags, cell.extra,
        ))
    }
}

impl Cell {
    /// Zerowidth characters stored in this cell.
    #[inline]
    pub fn zerowidth(&self) -> Option<&[char]> {
        self.extra().map(|extra| extra.zerowidth.as_slice())
    }

    /// Write a new zerowidth character to this cell.
    #[inline]
    pub fn push_zerowidth(&mut self, character: char) -> bool {
        // Bound dynamic cell content independently of the stream's lifetime.
        if self.zerowidth().is_some_and(|characters| characters.len() >= 64) {
            return false;
        }
        self.with_extra(|extra| {
            extra
                .get_or_insert_with(CellExtra::default)
                .zerowidth
                .push(character);
        });
        true
    }

    /// Remove all wide char data from a cell.
    #[inline(never)]
    pub fn clear_wide(&mut self) {
        self.remove_flags(Flags::WIDE_CHAR);
        if self.extra().is_some() {
            self.with_extra(|extra| {
                let extra = extra.as_mut().expect("checked extra");
                extra.zerowidth = Vec::new();
                extra.inline_image = None;
            });
        }
        self.c = ' ';
    }

    /// Set underline color on the cell.
    pub fn set_underline_color(&mut self, color: Option<Color>) {
        // If we reset color and we don't have zerowidth we should drop extra storage.
        if color.is_none()
            && self
                .extra()
                .is_none_or(|extra| {
                    extra.zerowidth.is_empty() && extra.hyperlink.is_none() && extra.inline_image.is_none()
                })
        {
            self.replace_extra(None);
        } else {
            self.with_extra(|extra| {
                extra.get_or_insert_with(CellExtra::default).underline_color = color;
            });
        }
    }

    /// Underline color stored in this cell.
    #[inline]
    pub fn underline_color(&self) -> Option<Color> {
        self.extra()?.underline_color
    }

    /// Set hyperlink.
    pub fn set_hyperlink(&mut self, hyperlink: Option<Hyperlink>) {
        let should_drop = hyperlink.is_none()
            && self
                .extra()
                .is_none_or(|extra| {
                    extra.zerowidth.is_empty()
                        && extra.underline_color.is_none()
                        && extra.inline_image.is_none()
                });

        if should_drop {
            self.replace_extra(None);
        } else {
            self.with_extra(|extra| {
                extra.get_or_insert_with(CellExtra::default).hyperlink = hyperlink;
            });
        }
    }

    /// Hyperlink stored in this cell.
    #[inline]
    pub fn hyperlink(&self) -> Option<Hyperlink> {
        self.extra()?.hyperlink.clone()
    }

    /// Graphic occupying this cell, if any.
    #[inline]
    pub fn inline_image(&self) -> Option<&InlineImageTile> {
        self.extra()?.inline_image.as_ref()
    }

    pub(super) fn set_inline_image(&mut self, tile: InlineImageTile) {
        self.with_extra(|extra| extra.get_or_insert_with(CellExtra::default).inline_image = Some(tile));
    }

    pub(super) fn clear_inline_image(&mut self) {
        let should_drop = self.extra().is_none_or(|extra| {
            extra.zerowidth.is_empty()
                && extra.underline_color.is_none()
                && extra.hyperlink.is_none()
        });
        if should_drop {
            self.replace_extra(None);
        } else {
            self.with_extra(|extra| {
                if let Some(extra) = extra.as_mut() {
                    extra.inline_image = None;
                }
            });
        }
    }
}

impl GridCell for Cell {
    #[inline]
    fn is_empty(&self) -> bool {
        (self.c == ' ' || self.c == '\t')
            && self.bg() == Color::Named(NamedColor::Background)
            && self.fg() == Color::Named(NamedColor::Foreground)
            && !self.flags().intersects(
                Flags::INVERSE
                    | Flags::ALL_UNDERLINES
                    | Flags::STRIKEOUT
                    | Flags::WRAPLINE
                    | Flags::WIDE_CHAR_SPACER
                    | Flags::LEADING_WIDE_CHAR_SPACER,
            )
            && self.extra().is_none_or(|extra| extra.zerowidth.is_empty() && extra.inline_image.is_none())
    }

    #[inline]
    fn flags(&self) -> Flags {
        Cell::flags(self)
    }

    #[inline]
    fn set_flags(&mut self, flags: Flags) {
        Cell::set_flags(self, flags);
    }

    #[inline]
    fn reset(&mut self, template: &Self) {
        *self = Cell::from_parts(
            ' ',
            Color::Named(NamedColor::Foreground),
            template.bg(),
            Flags::empty(),
            None,
        );
    }
}

impl From<Color> for Cell {
    #[inline]
    fn from(color: Color) -> Self {
        Self::from_parts(
            ' ',
            Color::Named(NamedColor::Foreground),
            color,
            Flags::empty(),
            None,
        )
    }
}

/// Get the length of occupied cells in a line.
pub trait LineLength {
    /// Calculate the occupied line length.
    fn line_length(&self) -> Column;
}

impl LineLength for grid::Row<Cell> {
    fn line_length(&self) -> Column {
        let mut length = Column(0);

        if self[Column(self.len() - 1)]
            .flags()
            .contains(Flags::WRAPLINE)
        {
            return Column(self.len());
        }

        for (index, cell) in self[..].iter().rev().enumerate() {
            if cell.c != ' ' || cell.extra().map(|extra| extra.zerowidth.is_empty()) == Some(false)
            {
                length = Column(self.len() - index);
                break;
            }
        }

        length
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::mem;

    use crate::grid::Row;
    use crate::index::Column;

    #[test]
    fn cell_size_is_below_cap() {
        // Expected cell size on 64-bit architectures.
        const EXPECTED_CELL_SIZE: usize = 16;

        // Ensure that cell size isn't growing by accident.
        assert!(mem::size_of::<Cell>() <= EXPECTED_CELL_SIZE);
    }

    #[test]
    fn line_length_works() {
        let mut row = Row::<Cell>::new(10);
        row[Column(5)].c = 'a';

        assert_eq!(row.line_length(), Column(6));
    }

    #[test]
    fn line_length_works_with_wrapline() {
        let mut row = Row::<Cell>::new(10);
        row[Column(9)].insert_flags(super::Flags::WRAPLINE);

        assert_eq!(row.line_length(), Column(10));
    }
}
