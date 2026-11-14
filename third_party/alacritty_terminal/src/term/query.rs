//! Borrowed Mirror query events. No palette, URL, host service or output queue lives here.
use crate::event::{Event, EventListener};
use crate::grid::Dimensions;
use crate::term::cell::Flags;
use crate::term::{Term, TermMode};
use vte::XtermParams;
use vte::ansi::{Handler, Mode, PrivateMode};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum MouseProtocol { #[default] None, X10, Vt200, Drag, Any }
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum MouseEncoding { #[default] Default, Sgr, SgrPixels }

#[derive(Debug, Default)]
pub(super) struct QueryState {
    pub mouse: MouseProtocol,
    pub encoding: MouseEncoding,
    pub cursor_blink: bool,
    pub convert_eol: bool,
    pub synchronized: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuerySnapshot {
    pub cols: usize,
    pub rows: usize,
    pub cursor_x: usize,
    pub cursor_y: usize,
    pub scroll_top: usize,
    /// Exclusive native bottom; also the 1-based bottom used in query responses.
    pub scroll_bottom: usize,
    pub mode: TermMode,
    pub mouse: MouseProtocol,
    pub encoding: MouseEncoding,
    pub cursor_blink: bool,
    pub convert_eol: bool,
    pub synchronized: bool,
    pub protected: bool,
}

#[derive(Debug)]
pub enum MirrorEvent<'a> {
    Csi { params: &'a XtermParams, intermediates: &'a [u8], action: char, state: QuerySnapshot },
    Osc { raw: &'a [u8], success: bool, bell: bool },
    Dcs { raw: &'a [u8], success: bool, state: QuerySnapshot },
    Mode2031(bool),
    Reset,
}

impl<T: EventListener> Term<T> {
    /// Enable query events before input, paired with Processor::new_xterm.
    /// The listener owns compatible replies; no native fallback reply is sent for these queries.
    pub fn enable_mirror_queries(&mut self) {
        self.enable_xterm_compatibility();
        if self.mirror_queries.is_none() { self.mirror_queries = Some(QueryState::default()); }
    }

    fn query_snapshot(&self) -> QuerySnapshot {
        let q = self.mirror_queries.as_ref().expect("explicit Mirror query mode");
        QuerySnapshot {
            cols: self.columns(), rows: self.screen_lines(),
            cursor_x: self.grid.cursor.point.column.0 + usize::from(self.grid.cursor.input_needs_wrap),
            cursor_y: self.grid.cursor.point.line.0 as usize,
            scroll_top: self.scroll_region.start.0 as usize,
            scroll_bottom: self.scroll_region.end.0 as usize,
            mode: self.mode, mouse: q.mouse, encoding: q.encoding,
            cursor_blink: q.cursor_blink, convert_eol: q.convert_eol,
            synchronized: q.synchronized,
            protected: self.grid.cursor.template.flags().contains(Flags::PROTECTED),
        }
    }

    pub(super) fn mirror_csi(&mut self, params: &XtermParams, i: &[u8], action: char) -> bool {
        if self.mirror_queries.is_none() { return false; }
        match (action, i) {
            ('h' | 'l', []) | ('h' | 'l', [b'?']) => {
                let enable = action == 'h';
                if i == b"?" && params.iter().any(|p| p.value == 2031 && p.subparams.is_empty()) {
                    self.event_proxy.send_mirror_event(MirrorEvent::Mode2031(enable));
                }
                for p in params.iter() {
                    if p.value > u16::MAX as u32 { continue; }
                    if i == b"?" {
                        if p.value == 2031 { continue; }
                        if enable { self.set_private_mode(PrivateMode::from(p.value as u16)); }
                        else { self.unset_private_mode(PrivateMode::from(p.value as u16)); }
                    } else if enable { self.set_mode(Mode::from(p.value as u16)); }
                    else { self.unset_mode(Mode::from(p.value as u16)); }
                }
                true
            },
            ('q', [b'"']) => {
                match params.iter().next().map(|p| p.value).unwrap_or(0) {
                    1 => self.grid.cursor.template.insert_flags(Flags::PROTECTED),
                    0 | 2 => self.grid.cursor.template.remove_flags(Flags::PROTECTED),
                    _ => (),
                }
                true
            },
            ('c', []) | ('c', [b'>']) | ('c', [b'='])
            | ('n', []) | ('n', [b'?']) | ('p', [b'$']) | ('p', [b'?', b'$'])
            | ('t', []) | ('u', [b'?']) | ('m', [b'?']) | ('q', [b'>']) => {
                self.event_proxy.send_mirror_event(MirrorEvent::Csi {
                    params, intermediates: i, action, state: self.query_snapshot(),
                });
                true
            },
            _ => false,
        }
    }

    pub(super) fn mirror_private_mode(&mut self, raw: u16, enable: bool) -> bool {
        let Some(q) = self.mirror_queries.as_mut() else { return false; };
        match raw {
            3 | 1005 | 1015 => true,
            9 | 1000 | 1002 | 1003 => {
                q.mouse = if !enable { MouseProtocol::None } else { match raw {
                    9 => MouseProtocol::X10, 1000 => MouseProtocol::Vt200,
                    1002 => MouseProtocol::Drag, _ => MouseProtocol::Any,
                }};
                self.mode.remove(TermMode::MOUSE_MODE);
                if enable { self.mode.insert(match q.mouse {
                    MouseProtocol::X10 | MouseProtocol::Vt200 => TermMode::MOUSE_REPORT_CLICK,
                    MouseProtocol::Drag => TermMode::MOUSE_DRAG,
                    MouseProtocol::Any => TermMode::MOUSE_MOTION,
                    MouseProtocol::None => TermMode::NONE,
                }); }
                self.event_proxy.send_event(Event::MouseCursorDirty);
                true
            },
            1006 | 1016 => {
                q.encoding = if !enable { MouseEncoding::Default }
                    else if raw == 1006 { MouseEncoding::Sgr } else { MouseEncoding::SgrPixels };
                self.mode.remove(TermMode::SGR_MOUSE | TermMode::UTF8_MOUSE);
                if enable { self.mode.insert(TermMode::SGR_MOUSE); }
                true
            },
            66 => { self.mode.set(TermMode::APP_KEYPAD, enable); true },
            12 => {
                q.cursor_blink = enable;
                self.config.default_cursor_style.blinking = enable;
                self.event_proxy.send_event(Event::CursorBlinkingChange);
                true
            },
            2026 => { q.synchronized = enable; true },
            2031 => {
                self.event_proxy.send_mirror_event(MirrorEvent::Mode2031(enable));
                true
            },
            _ => false,
        }
    }

    pub(super) fn mirror_osc(&mut self, raw: &[u8], success: bool, bell: bool) -> bool {
        if self.mirror_queries.is_none() { return false; }
        if !success { return true; }
        let end = raw.iter().position(|b| *b == b';').unwrap_or(raw.len());
        let mut number = 0u32;
        if end == 0 { return false; }
        for &b in &raw[..end] {
            if !b.is_ascii_digit() { return false; }
            let Some(next) = number.checked_mul(10).and_then(|n| n.checked_add(u32::from(b - b'0'))) else { return false; };
            number = next;
        }
        if matches!(number, 0 | 2 | 4 | 7 | 9 | 10 | 11 | 12) {
            self.event_proxy.send_mirror_event(MirrorEvent::Osc { raw, success, bell });
            true
        } else { false }
    }

    pub(super) fn mirror_dcs(&mut self, raw: &[u8], success: bool) {
        if self.mirror_queries.is_some() {
            self.event_proxy.send_mirror_event(MirrorEvent::Dcs { raw, success, state: self.query_snapshot() });
        }
    }

    pub(super) fn mirror_esc(&mut self, i: &[u8], byte: u8) -> bool {
        if self.mirror_queries.is_none() || !i.is_empty() { return false; }
        if byte == b'c' { self.event_proxy.send_mirror_event(MirrorEvent::Reset); }
        byte == b'Z'
    }
}
