use crate::{
    ResponseRole, Responses,
    metadata::{Metadata, js_trim, parse_osc7, parse_osc9, sanitize_osc},
};
use alacritty_terminal::term::{
    TermMode,
    query::{MirrorEvent, MouseEncoding, MouseProtocol, QuerySnapshot},
};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Appearance {
    #[default]
    Dark,
    Light,
}
impl Appearance {
    fn report(self) -> &'static str {
        match self {
            Self::Dark => "\x1b[?997;1n",
            Self::Light => "\x1b[?997;2n",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CwdPlatform {
    Posix,
    Windows,
}
/// Input accepts #RRGGBB; storage is six validated ASCII bytes, preserving case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HexColor([u8; 6]);
impl HexColor {
    /// Invalid source colors have the legacy black fallback.
    pub fn from_source(s: &str) -> Self {
        let b = s.as_bytes();
        let mut value = *b"000000";
        if b.len() == 7 && b[0] == b'#' && b[1..].iter().all(u8::is_ascii_hexdigit) {
            value.copy_from_slice(&b[1..]);
        }
        Self(value)
    }
    fn report(self) -> String {
        let s = std::str::from_utf8(&self.0).expect("validated ASCII color");
        format!("rgb:{0}{0}/{1}{1}/{2}{2}", &s[..2], &s[2..4], &s[4..])
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub foreground: HexColor,
    pub background: HexColor,
    pub cursor: HexColor,
    pub ansi: [HexColor; 16],
}
impl Default for Palette {
    fn default() -> Self {
        Self {
            foreground: HexColor(*b"f8f8f2"),
            background: HexColor(*b"282a36"),
            cursor: HexColor(*b"f8f8f2"),
            ansi: [
                "#21222c", "#ff5555", "#50fa7b", "#f1fa8c", "#bd93f9", "#ff79c6", "#8be9fd",
                "#f8f8f2", "#6272a4", "#ff6e6e", "#69ff94", "#ffffa5", "#d6acff", "#ff92df",
                "#a4ffff", "#ffffff",
            ]
            .map(HexColor::from_source),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryContext {
    pub palette: Palette,
    pub appearance: Appearance,
    pub cwd_platform: CwdPlatform,
}
impl Default for QueryContext {
    fn default() -> Self {
        Self {
            palette: Palette::default(),
            appearance: Appearance::Dark,
            cwd_platform: if cfg!(windows) {
                CwdPlatform::Windows
            } else {
                CwdPlatform::Posix
            },
        }
    }
}

pub(super) struct State {
    pub role: ResponseRole,
    pub responses: Responses,
    pub context: QueryContext,
    pub metadata: Metadata,
    appearance_enabled: bool,
    last_appearance: Option<Appearance>,
}
impl State {
    pub fn new(context: QueryContext, role: ResponseRole) -> Self {
        Self {
            role,
            responses: Responses::default(),
            context,
            metadata: Metadata::default(),
            appearance_enabled: false,
            last_appearance: None,
        }
    }
    pub fn would_notify(&self) -> bool {
        self.role == ResponseRole::Owner
            && self.appearance_enabled
            && self.last_appearance != Some(self.context.appearance)
    }
    pub fn notify(&mut self) {
        if self.would_notify() {
            self.last_appearance = Some(self.context.appearance);
            self.responses.push(self.context.appearance.report().into());
        }
    }
    pub fn event(&mut self, event: MirrorEvent<'_>) {
        if self.responses.overflow {
            return;
        }
        match event {
            MirrorEvent::Mode2031(enable) => {
                self.appearance_enabled = enable;
                if enable {
                    self.last_appearance = Some(self.context.appearance);
                }
            }
            MirrorEvent::Reset => self.appearance_enabled = false,
            MirrorEvent::Osc { raw, success, .. } => {
                if success {
                    self.osc(raw);
                }
            }
            MirrorEvent::Dcs {
                raw,
                success,
                state,
            } => {
                if success && self.role == ResponseRole::Owner {
                    self.dcs(raw, state);
                }
            }
            MirrorEvent::Csi {
                params,
                intermediates,
                action,
                state,
            } => {
                if self.role == ResponseRole::Replica {
                    return;
                }
                let first = params.iter().next().map_or(0, |p| p.value);
                if action == 'n'
                    && intermediates == b"?"
                    && params
                        .iter()
                        .any(|p| p.value == 996 && p.subparams.is_empty())
                {
                    self.last_appearance = Some(self.context.appearance);
                    self.responses.push(self.context.appearance.report().into());
                }
                let reply = match (action, intermediates) {
                    ('c', []) if first == 0 => Some("\x1b[?1;2c".into()),
                    ('c', [b'>']) if first == 0 => Some("\x1b[>0;276;0c".into()),
                    ('n', []) if first == 5 => Some("\x1b[0n".into()),
                    ('n', []) if first == 6 => Some(format!(
                        "\x1b[{};{}R",
                        state.cursor_y + 1,
                        state.cursor_x + 1
                    )),
                    ('n', [b'?']) if first == 6 => Some(format!(
                        "\x1b[?{};{}R",
                        state.cursor_y + 1,
                        state.cursor_x + 1
                    )),
                    ('p', [b'$']) => Some(format!(
                        "\x1b[{first};{}$y",
                        report_mode(first, false, state)
                    )),
                    ('p', [b'?', b'$']) => Some(format!(
                        "\x1b[?{first};{}$y",
                        report_mode(first, true, state)
                    )),
                    ('t', []) if first == 14 => {
                        Some(format!("\x1b[4;{};{}t", state.rows * 17, state.cols * 9))
                    }
                    ('t', []) if first == 16 => Some("\x1b[6;17;9t".into()),
                    _ => None,
                };
                if let Some(reply) = reply {
                    self.responses.push(reply);
                }
            }
        }
    }
    fn osc(&mut self, raw: &[u8]) {
        let Ok(raw) = std::str::from_utf8(raw) else {
            return;
        };
        let (number, body) = raw.split_once(';').unwrap_or((raw, ""));
        let Ok(number) = number.parse::<u32>() else {
            return;
        };
        if body.encode_utf16().count() > 10_000_000 {
            return;
        }
        match number {
            0 | 2 => self.metadata.title = Arc::from(sanitize_osc(body).as_ref()),
            7 => self.metadata.cwd = parse_osc7(body, self.context.cwd_platform).map(Arc::from),
            9 if body.starts_with("4;") => self.metadata.progress = Some(Arc::from(body)),
            9 if body.starts_with("9;") => {
                if let Some(path) = parse_osc9(body, self.context.cwd_platform) {
                    self.metadata.cwd = Some(Arc::from(path));
                }
            }
            10..=12 if self.role == ResponseRole::Owner && body == "?" => {
                let color = match number {
                    10 => self.context.palette.foreground,
                    11 => self.context.palette.background,
                    _ => self.context.palette.cursor,
                };
                self.responses
                    .push(format!("\x1b]{number};{}\x07", color.report()));
            }
            4 if self.role == ResponseRole::Owner => {
                let mut parts = body.split(';');
                while let (Some(index), Some(query)) = (parts.next(), parts.next()) {
                    if self.responses.overflow {
                        break;
                    }
                    if query != "?" {
                        continue;
                    }
                    if let Some(index) = palette_index(index) {
                        self.responses.push(format!(
                            "\x1b]4;{index};{}\x07",
                            self.context.palette.ansi[index].report()
                        ));
                    }
                }
            }
            _ => (),
        }
    }
    fn dcs(&mut self, raw: &[u8], state: QuerySnapshot) {
        let Ok(raw) = std::str::from_utf8(raw) else {
            return;
        };
        let body = match raw {
            "m" => "0m".into(),
            "\"p" => "61;1\"p".into(),
            "\"q" => format!("{}\"q", u8::from(state.protected)),
            "r" => format!("{};{}r", state.scroll_top + 1, state.scroll_bottom),
            " q" => format!("{} q", 2 - u8::from(state.cursor_blink)),
            _ => {
                self.responses.push("\x1bP0$r\x1b\\".into());
                return;
            }
        };
        self.responses.push(format!("\x1bP1$r{body}\x1b\\"));
    }
}
fn report_mode(p: u32, private: bool, s: QuerySnapshot) -> u8 {
    let flag = |f| s.mode.contains(f);
    let value = |b| if b { 1 } else { 2 };
    if !private {
        return match p {
            2 => 4,
            4 => value(flag(TermMode::INSERT)),
            12 => 3,
            20 => value(s.convert_eol),
            _ => 0,
        };
    }
    match p {
        1 => value(flag(TermMode::APP_CURSOR)),
        3 => 0,
        6 => value(flag(TermMode::ORIGIN)),
        7 => value(flag(TermMode::LINE_WRAP)),
        8 => 3,
        9 => value(s.mouse == MouseProtocol::X10),
        12 => value(s.cursor_blink),
        25 => value(flag(TermMode::SHOW_CURSOR)),
        45 => value(flag(TermMode::REVERSE_WRAP)),
        66 => value(flag(TermMode::APP_KEYPAD)),
        67 | 1005 | 1015 => 4,
        1000 => value(s.mouse == MouseProtocol::Vt200),
        1002 => value(s.mouse == MouseProtocol::Drag),
        1003 => value(s.mouse == MouseProtocol::Any),
        1004 => value(flag(TermMode::FOCUS_IN_OUT)),
        1006 => value(s.encoding == MouseEncoding::Sgr),
        1016 => value(s.encoding == MouseEncoding::SgrPixels),
        1048 => 1,
        47 | 1047 | 1049 => value(flag(TermMode::ALT_SCREEN)),
        2004 => value(flag(TermMode::BRACKETED_PASTE)),
        2026 => value(s.synchronized),
        _ => 0,
    }
}
fn palette_index(s: &str) -> Option<usize> {
    let s = js_trim(s);
    let value = if s.is_empty() {
        0.0
    } else if s.starts_with("0x") || s.starts_with("0X") {
        radix_value(&s[2..], 16)?
    } else if s.starts_with("0o") || s.starts_with("0O") {
        radix_value(&s[2..], 8)?
    } else if s.starts_with("0b") || s.starts_with("0B") {
        radix_value(&s[2..], 2)?
    } else {
        s.parse::<f64>().ok()?
    };
    (value.is_finite() && (0.0..16.0).contains(&value) && value.fract() == 0.0)
        .then_some(value as usize)
}

fn radix_value(digits: &str, radix: u32) -> Option<f64> {
    if digits.starts_with(['+', '-']) {
        return None;
    }
    u64::from_str_radix(digits, radix).ok().map(|n| n as f64)
}
