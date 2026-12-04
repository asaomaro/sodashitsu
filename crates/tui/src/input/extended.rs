//! Convert XTerm's two modified-character formats to ordinary terminal input.

use super::decimal;

const SHIFT: u8 = 1;
const ALT: u8 = 2;
const CONTROL: u8 = 4;
const META: u8 = 8;

pub(super) struct ExtendedKey {
    character: char,
    modifiers: u8,
}

impl ExtendedKey {
    pub(super) fn parse(bytes: &[u8]) -> Option<Self> {
        let [0x1b, b'[', body @ .., end] = bytes else {
            return None;
        };
        let mut fields = body.split(|byte| *byte == b';');
        let first = fields.next()?;
        let (code, modifier) = match *end {
            b'~' if first == b"27" => {
                let modifier = number(fields.next()?)?;
                (number(fields.next()?)?, modifier)
            }
            b'u' => {
                let modifier = match fields.next() {
                    Some(field) => number(field)?,
                    None => 1,
                };
                (number(first)?, modifier)
            }
            _ => return None,
        };
        if fields.next().is_some()
            || !(1..=u32::from(SHIFT | ALT | CONTROL | META) + 1).contains(&modifier)
        {
            return None;
        }
        Some(Self {
            character: char::from_u32(code)?,
            modifiers: (modifier - 1) as u8,
        })
    }

    pub(super) fn encode(&self) -> Option<Vec<u8>> {
        let shift = self.modifiers & SHIFT != 0;
        let ctrl = self.modifiers & CONTROL != 0;
        if self.character == '\t' && shift {
            return Some(b"\x1b[Z".to_vec());
        }
        let key = if shift {
            self.character.to_ascii_uppercase()
        } else {
            self.character
        };
        let mut bytes = Vec::with_capacity(5);
        if self.modifiers & ALT != 0 {
            bytes.push(0x1b);
        }
        match key {
            '\r' | '\t' | '\x1b' => bytes.push(key as u8),
            '\x08' | '\x7f' => bytes.push(if ctrl { 0x08 } else { 0x7f }),
            _ if key.is_control() => return None,
            _ => match ctrl.then(|| control_byte(key)).flatten() {
                Some(control) => bytes.push(control),
                None => bytes.extend_from_slice(key.encode_utf8(&mut [0; 4]).as_bytes()),
            },
        }
        Some(bytes)
    }

    pub(super) fn allows_local_binding(&self) -> bool {
        matches!(
            (self.modifiers, self.character),
            (
                0,
                'q' | 'f'
                    | '\t'
                    | '\r'
                    | '\x1b'
                    | 'n'
                    | 'p'
                    | 'u'
                    | 'd'
                    | 'r'
                    | 'z'
                    | 'v'
                    | '-'
                    | 'h'
                    | 'j'
                    | 'k'
                    | 'l'
                    | 'O'
                    | '0'..='9'
            ) | (SHIFT, '\t' | 'o' | 'O')
                | (CONTROL, 'b' | 'B' | 'n' | 'N' | 'v' | 'V')
        )
    }

    pub(super) fn allows_question_form(&self) -> bool {
        match self.modifiers {
            0 | SHIFT => {
                !self.character.is_control()
                    || matches!(self.character, '\t' | '\r' | '\x1b' | '\x08' | '\x7f')
            }
            CONTROL => self.character.eq_ignore_ascii_case(&'s'),
            _ => false,
        }
    }

    pub(super) fn allows_workspace_open(&self) -> bool {
        self.modifiers == 0 && matches!(self.character, 'w' | 'b' | 'i')
    }

    pub(super) fn allows_local_workspace(&self) -> bool {
        match self.modifiers {
            0 | SHIFT => {
                !self.character.is_control()
                    || matches!(self.character, '\t' | '\r' | '\x1b' | '\x08' | '\x7f')
            }
            CONTROL => matches!(self.character.to_ascii_lowercase(), 's' | 'r' | 'n' | 't'),
            _ => false,
        }
    }

    pub(super) fn allows_file_transfer(&self) -> bool {
        match self.modifiers {
            0 | SHIFT => {
                !self.character.is_control()
                    || matches!(self.character, '\t' | '\r' | '\x1b' | '\x08' | '\x7f')
            }
            CONTROL => {
                self.character.eq_ignore_ascii_case(&'d')
                    || self.character.eq_ignore_ascii_case(&'r')
            }
            _ => false,
        }
    }

    pub(super) fn allows_graph_binding(&self, graph_open: bool, prefix_pending: bool) -> bool {
        (self.modifiers == 0 && prefix_pending && self.character == 'a')
            || (graph_open && self.allows_question_form())
    }

    pub(super) fn graph_window_binding(&self) -> Option<super::WindowKey> {
        match (self.modifiers, self.character) {
            (ALT, '\x1b') => Some(super::WindowKey::Close),
            (CONTROL, '\r' | '\n') => Some(super::WindowKey::ToTab),
            _ => None,
        }
    }

    pub(super) fn allows_graph_window_prefix(&self, pending: bool) -> bool {
        pending && self.modifiers == 0 && self.character == 'g'
    }
}

fn number(field: &[u8]) -> Option<u32> {
    if !decimal(field) {
        return None;
    }
    std::str::from_utf8(field).ok()?.parse().ok()
}

fn control_byte(key: char) -> Option<u8> {
    Some(match key.to_ascii_uppercase() {
        ' ' | '@' | '2' => 0x00,
        '3' => 0x1b,
        '4' => 0x1c,
        '5' => 0x1d,
        '6' => 0x1e,
        '7' | '/' | '-' => 0x1f,
        '8' | '?' => 0x7f,
        letter @ ('A'..='Z' | '['..='_') => (letter as u8) & 0x1f,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Action, Decoder, LocalWorkspaceKey, Overlay};
    use tokio::time::Instant;

    #[test]
    fn workspace_search_controls_match_plain_and_csi_u_keys() {
        for (plain, extended) in [
            (b'\x0e', &b"\x1b[110;5u"[..]),
            (b'\x14', &b"\x1b[116;5u"[..]),
        ] {
            let mut decoder = Decoder::default();
            decoder.set_overlay(Overlay::LocalWorkspace);
            let now = Instant::now();
            let expected = vec![Action::LocalWorkspace(LocalWorkspaceKey::Key(vec![plain]))];
            assert_eq!(decoder.feed(&[plain], true, now), expected);
            assert_eq!(decoder.feed(extended, true, now), expected);
        }
    }
}
