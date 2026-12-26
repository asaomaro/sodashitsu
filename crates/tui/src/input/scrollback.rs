//! Bounded SGR mouse reports and encoding for the current pane modes.

use sodashitsu_terminal::render::InputModes;

/// Identifies a completed outer frame; values must never be reused by its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DrawEpoch(pub(crate) u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MouseKind {
    Down,
    Up,
    Move,
    Wheel,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Modifiers {
    pub(crate) shift: bool,
    pub(crate) alt: bool,
    pub(crate) ctrl: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OuterMouse {
    pub(crate) epoch: DrawEpoch,
    /// Zero-based outer terminal coordinates.
    pub(crate) x: usize,
    pub(crate) y: usize,
    pub(crate) kind: MouseKind,
    /// 0–2 buttons, 3 for no button, 64–67 for wheel directions.
    pub(crate) button: u8,
    pub(crate) modifiers: Modifiers,
}

impl OuterMouse {
    /// Accept only complete, canonical, bounded SGR reports. The caller must
    /// separately verify that the epoch at the initial ESC is still published.
    pub(crate) fn parse(bytes: &[u8], epoch: DrawEpoch) -> Option<Self> {
        let bytes = bytes.strip_prefix(b"\x1b[<")?;
        let (&end, params) = bytes.split_last()?;
        if !matches!(end, b'M' | b'm') {
            return None;
        }
        let mut fields = params.split(|&b| b == b';');
        let number = |field: &[u8]| -> Option<usize> {
            if field.is_empty() || field.len() > 5 || !field.iter().all(u8::is_ascii_digit) {
                return None;
            }
            field.iter().try_fold(0usize, |n, b| {
                n.checked_mul(10)?.checked_add(usize::from(b - b'0'))
            })
        };
        let cb = number(fields.next()?)?;
        let x = number(fields.next()?)?.checked_sub(1)?;
        let y = number(fields.next()?)?.checked_sub(1)?;
        if fields.next().is_some() || cb > 127 {
            return None;
        }
        let base = (cb & !(4 | 8 | 16)) as u8;
        let (kind, button) = match (end, base) {
            (b'm', 0..=2) => (MouseKind::Up, base),
            (b'M', 0..=2) => (MouseKind::Down, base),
            (b'M', 32..=35) => (MouseKind::Move, base - 32),
            (b'M', 64..=67) => (MouseKind::Wheel, base),
            _ => return None,
        };
        Some(Self {
            epoch,
            x,
            y,
            kind,
            button,
            modifiers: Modifiers {
                shift: cb & 4 != 0,
                alt: cb & 8 != 0,
                ctrl: cb & 16 != 0,
            },
        })
    }

    /// Encode after the Viewer has revalidated owner, epoch, geometry and modes.
    /// Coordinates here are zero-based pane-local cells, not outer coordinates.
    pub(crate) fn encode(self, modes: &InputModes, col: usize, row: usize) -> Option<Vec<u8>> {
        let tracking = modes.mouse_click || modes.mouse_drag || modes.mouse_motion;
        if !tracking
            || self.kind == MouseKind::Move
                && !modes.mouse_motion
                && !(modes.mouse_drag && self.button < 3)
        {
            return None;
        }
        let base = match self.kind {
            MouseKind::Move => 32 + self.button,
            MouseKind::Up if !modes.mouse_sgr => 3,
            _ => self.button,
        };
        let cb = usize::from(base)
            + usize::from(self.modifiers.shift) * 4
            + usize::from(self.modifiers.alt) * 8
            + usize::from(self.modifiers.ctrl) * 16;
        let col = col.checked_add(1)?;
        let row = row.checked_add(1)?;
        if modes.mouse_sgr {
            return Some(
                format!(
                    "\x1b[<{cb};{col};{row}{}",
                    if self.kind == MouseKind::Up { 'm' } else { 'M' }
                )
                .into_bytes(),
            );
        }
        let limit = if modes.mouse_utf8 { 2015 } else { 223 };
        if col > limit || row > limit {
            return None;
        }
        let mut result = b"\x1b[M".to_vec();
        for value in [cb + 32, col + 32, row + 32] {
            if modes.mouse_utf8 {
                let mut buf = [0; 4];
                result.extend_from_slice(
                    char::from_u32(value as u32)?
                        .encode_utf8(&mut buf)
                        .as_bytes(),
                );
            } else {
                result.push(u8::try_from(value).ok()?);
            }
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::test_modes;

    #[test]
    fn sgr_is_bounded_and_retains_epoch() {
        let mouse = OuterMouse::parse(b"\x1b[<36;12;8M", DrawEpoch(7)).unwrap();
        assert_eq!(
            (mouse.x, mouse.y, mouse.kind, mouse.button),
            (11, 7, MouseKind::Move, 0)
        );
        assert!(mouse.modifiers.shift);
        assert_eq!(mouse.epoch, DrawEpoch(7));
        for bytes in [
            b"\x1b[<0;0;1M".as_slice(),
            b"\x1b[<0;1;1;1M",
            b"\x1b[<128;1;1M",
            b"\x1b[<0;999999;1M",
            b"\x1b[<64;1;1m",
        ] {
            assert!(OuterMouse::parse(bytes, DrawEpoch(1)).is_none());
        }
    }

    #[test]
    fn encodes_only_supported_tracking_and_coordinate_ranges() {
        let event = OuterMouse::parse(b"\x1b[<0;1;1M", DrawEpoch(1)).unwrap();
        let mut modes = test_modes(false, false, false);
        assert!(event.encode(&modes, 0, 0).is_none());
        modes.mouse_click = true;
        assert_eq!(
            event.encode(&modes, 222, 0).unwrap(),
            b"\x1b[M \xff!".to_vec()
        );
        assert!(event.encode(&modes, 223, 0).is_none());
        modes.mouse_utf8 = true;
        assert!(event.encode(&modes, 2014, 0).is_some());
        assert!(event.encode(&modes, 2015, 0).is_none());
        modes.mouse_sgr = true;
        assert_eq!(event.encode(&modes, 223, 4).unwrap(), b"\x1b[<0;224;5M");
    }
}

/// Translate local browsing input without retaining terminal or projection state.
pub(crate) fn browse_key(bytes: &[u8], editing: bool) -> Option<crate::scrollback::BrowseCommand> {
    use crate::scrollback::{
        BrowseCommand as C, Direction as D, MoveUnit as M, SearchCommand as S, SelectionKind as K,
    };
    if editing {
        return match bytes {
            b"\x1b" => Some(C::Cancel),
            b"\r" | b"\n" => Some(C::Confirm),
            b"\x7f" | b"\x08" => Some(C::Search(S::Backspace)),
            b"\x15" => Some(C::Search(S::Clear)),
            _ => std::str::from_utf8(bytes)
                .ok()
                .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                .map(|s| C::Search(S::Insert(s.to_owned()))),
        };
    }
    let (unit, direction) = match bytes {
        b"h" | b"\x1b[D" | b"\x1bOD" => (M::Character, D::Backward),
        b"l" | b"\x1b[C" | b"\x1bOC" => (M::Character, D::Forward),
        b"k" | b"\x1b[A" | b"\x1bOA" => (M::Line, D::Backward),
        b"j" | b"\x1b[B" | b"\x1bOB" => (M::Line, D::Forward),
        b"\x1b[5~" | b"\x02" => (M::Page, D::Backward),
        b"\x1b[6~" | b"\x06" => (M::Page, D::Forward),
        b"\x15" => (M::HalfPage, D::Backward),
        b"\x04" => (M::HalfPage, D::Forward),
        b"g" => (M::Buffer, D::Backward),
        b"G" => (M::Buffer, D::Forward),
        b"0" | b"\x1b[H" | b"\x1bOH" | b"\x1b[1~" | b"\x1b[7~" => (M::LineStart, D::Backward),
        b"^" => (M::LineNonBlank, D::Backward),
        b"$" | b"\x1b[F" | b"\x1bOF" | b"\x1b[4~" | b"\x1b[8~" => (M::LineEnd, D::Forward),
        b"w" => (M::Word, D::Forward),
        b"b" => (M::Word, D::Backward),
        b"e" => (M::WordEnd, D::Forward),
        b"W" => (M::BigWord, D::Forward),
        b"B" => (M::BigWord, D::Backward),
        b"E" => (M::BigWordEnd, D::Forward),
        b"{" => (M::Paragraph, D::Backward),
        b"}" => (M::Paragraph, D::Forward),
        b"v" | b" " => return Some(C::StartSelection(K::Character)),
        b"V" => return Some(C::StartSelection(K::Line)),
        b"/" => return Some(C::Search(S::Start(D::Forward))),
        b"?" => return Some(C::Search(S::Start(D::Backward))),
        b"n" => return Some(C::Search(S::Repeat { reverse: false })),
        b"N" => return Some(C::Search(S::Repeat { reverse: true })),
        b"y" | b"\r" | b"\n" => return Some(C::Confirm),
        b"\x1b" => return Some(C::Cancel),
        b"q" => return Some(C::Exit),
        _ => return None,
    };
    Some(C::Move { unit, direction })
}
