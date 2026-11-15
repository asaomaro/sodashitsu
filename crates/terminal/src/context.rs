//! Current host-provided colors, appearance and real cell metrics.
pub use alacritty_terminal::vte::ansi::Rgb;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
    Dark,
    Light,
}
impl Appearance {
    pub(crate) fn report(self) -> &'static str {
        match self {
            Self::Dark => "\x1b[?997;1n",
            Self::Light => "\x1b[?997;2n",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidCellPixels;
impl std::fmt::Display for InvalidCellPixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("cell pixel dimensions must be positive")
    }
}
impl std::error::Error for InvalidCellPixels {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellPixels {
    width: u16,
    height: u16,
}
impl CellPixels {
    pub fn new(width: u16, height: u16) -> Result<Self, InvalidCellPixels> {
        if width == 0 || height == 0 {
            return Err(InvalidCellPixels);
        }
        Ok(Self { width, height })
    }
    pub fn width(self) -> u16 {
        self.width
    }
    pub fn height(self) -> u16 {
        self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    pub ansi: [Rgb; 256],
}
const fn rgb(value: u32) -> Rgb {
    Rgb {
        r: (value >> 16) as u8,
        g: (value >> 8) as u8,
        b: value as u8,
    }
}
impl Default for Palette {
    fn default() -> Self {
        let mut ansi = [Rgb { r: 0, g: 0, b: 0 }; 256];
        ansi[..16].copy_from_slice(
            &[
                0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2,
                0x6272a4, 0xff6e6e, 0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff,
            ]
            .map(rgb),
        );
        let level = [0, 95, 135, 175, 215, 255];
        for r in 0..6 {
            for g in 0..6 {
                for b in 0..6 {
                    ansi[16 + 36 * r + 6 * g + b] = Rgb {
                        r: level[r],
                        g: level[g],
                        b: level[b],
                    };
                }
            }
        }
        for (i, color) in ansi[232..].iter_mut().enumerate() {
            let value = 8 + i as u8 * 10;
            *color = Rgb {
                r: value,
                g: value,
                b: value,
            };
        }
        Self {
            foreground: rgb(0xf8f8f2),
            background: rgb(0x282a36),
            cursor: rgb(0xf8f8f2),
            ansi,
        }
    }
}
impl Palette {
    pub(crate) fn color(&self, index: usize) -> Option<Rgb> {
        use alacritty_terminal::vte::ansi::NamedColor;
        if index < self.ansi.len() {
            Some(self.ansi[index])
        } else if index == NamedColor::Foreground as usize {
            Some(self.foreground)
        } else if index == NamedColor::Background as usize {
            Some(self.background)
        } else if index == NamedColor::Cursor as usize {
            Some(self.cursor)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct QueryContext {
    pub palette: Palette,
    pub appearance: Option<Appearance>,
    pub cell_pixels: Option<CellPixels>,
}
