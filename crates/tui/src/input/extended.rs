//! Convert XTerm `modifyOtherKeys` and Kitty keyboard protocol sequences to ordinary terminal input.

use super::decimal;

const SHIFT: u8 = 1;
const ALT: u8 = 2;
const CONTROL: u8 = 4;
const META: u8 = 8;
const LOCK_BITS: u8 = 64 | 128;
const MAX_KITTY_MODIFIER: u32 = 256;

enum Kind {
    Char {
        character: char,
        modifiers: u8,
    },
    Functional {
        prefix_num: Option<u32>,
        modifiers: u8,
        final_byte: u8,
    },
}

pub(super) struct ExtendedKey {
    kind: Kind,
}

impl ExtendedKey {
    pub(super) fn parse(bytes: &[u8]) -> Option<Self> {
        let [0x1b, b'[', body @ .., end] = bytes else {
            return None;
        };
        let mut fields = body.split(|byte| *byte == b';');
        let first = fields.next()?;
        match *end {
            b'~' if first == b"27" && !body.contains(&b':') => {
                let modifier = number(fields.next()?)?;
                let code = number(fields.next()?)?;
                if fields.next().is_some()
                    || !(1..=u32::from(SHIFT | ALT | CONTROL | META) + 1).contains(&modifier)
                {
                    return None;
                }
                Some(Self {
                    kind: Kind::Char {
                        character: char::from_u32(code)?,
                        modifiers: (modifier - 1) as u8,
                    },
                })
            }
            b'u' => {
                let (base_char, shifted_char) = parse_codepoint_field(first)?;
                let modifiers = match fields.next() {
                    Some(field) => parse_kitty_modifier(field)?,
                    None => 0,
                };
                if let Some(text) = fields.next()
                    && (!valid_text_field(text) || fields.next().is_some())
                {
                    return None;
                }
                let character = if modifiers == SHIFT {
                    shifted_char.unwrap_or(base_char)
                } else {
                    base_char
                };
                Some(Self {
                    kind: Kind::Char {
                        character,
                        modifiers,
                    },
                })
            }
            b'A'..=b'D' | b'F' | b'H' | b'P'..=b'S' => {
                if number(first)? != 1 {
                    return None;
                }
                let modifiers = parse_kitty_modifier(fields.next()?)?;
                if fields.next().is_some() {
                    return None;
                }
                Some(Self {
                    kind: Kind::Functional {
                        prefix_num: Some(1),
                        modifiers,
                        final_byte: *end,
                    },
                })
            }
            b'~' => {
                let num = number(first)?;
                let modifiers = parse_kitty_modifier(fields.next()?)?;
                if fields.next().is_some() {
                    return None;
                }
                Some(Self {
                    kind: Kind::Functional {
                        prefix_num: Some(num),
                        modifiers,
                        final_byte: b'~',
                    },
                })
            }
            _ => None,
        }
    }

    pub(super) fn encode(&self) -> Option<Vec<u8>> {
        match self.kind {
            Kind::Functional {
                prefix_num,
                modifiers,
                final_byte,
            } => {
                if modifiers == 0 {
                    return Some(match final_byte {
                        b'P'..=b'S' => vec![0x1b, b'O', final_byte],
                        b'~' => format!("\x1b[{}~", prefix_num?).into_bytes(),
                        _ => vec![0x1b, b'[', final_byte],
                    });
                }
                let m = u32::from(modifiers) + 1;
                Some(match final_byte {
                    b'~' => format!("\x1b[{};{m}~", prefix_num?).into_bytes(),
                    _ => format!("\x1b[1;{m}{}", final_byte as char).into_bytes(),
                })
            }
            Kind::Char {
                character,
                modifiers,
            } => {
                let shift = modifiers & SHIFT != 0;
                let ctrl = modifiers & CONTROL != 0;
                if character == '\t' && shift {
                    return Some(b"\x1b[Z".to_vec());
                }
                let key = if shift {
                    character.to_ascii_uppercase()
                } else {
                    character
                };
                let mut bytes = Vec::with_capacity(5);
                if modifiers & ALT != 0 {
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
        }
    }

    pub(super) fn allows_local_binding(&self) -> bool {
        match self.kind {
            Kind::Functional { .. } => true,
            Kind::Char {
                character,
                modifiers,
            } => matches!(
                (modifiers, character),
                (
                    0,
                    'q' | 'f'
                        | '\t'
                        | '\r'
                        | '\x1b'
                        | 'b'
                        | 'e'
                        | 'n'
                        | 'p'
                        | 'u'
                        | 'd'
                        | 'r'
                        | 'R'
                        | 'L'
                        | 'W'
                        | 'z'
                        | 'v'
                        | '-'
                        | 'h'
                        | 'j'
                        | 'k'
                        | 'l'
                        | 'O'
                        | '0'..='9'
                ) | (SHIFT, '\t' | 'o' | 'O' | 'l' | 'L' | 'r' | 'R' | 'w' | 'W')
                    | (CONTROL, 'b' | 'B' | 'n' | 'N' | 'v' | 'V')
            ),
        }
    }

    pub(super) fn allows_question_form(&self) -> bool {
        match self.kind {
            Kind::Functional { .. } => true,
            Kind::Char {
                character,
                modifiers,
            } => match modifiers {
                0 | SHIFT => {
                    !character.is_control()
                        || matches!(character, '\t' | '\r' | '\x1b' | '\x08' | '\x7f')
                }
                CONTROL => character.eq_ignore_ascii_case(&'s'),
                _ => false,
            },
        }
    }

    pub(super) fn allows_workspace_open(&self) -> bool {
        matches!(
            self.kind,
            Kind::Char {
                modifiers: 0,
                character: 'w' | 'b' | 'i',
            }
        )
    }

    pub(super) fn allows_local_workspace(&self) -> bool {
        match self.kind {
            Kind::Functional { .. } => true,
            Kind::Char {
                character,
                modifiers,
            } => match modifiers {
                0 | SHIFT => {
                    !character.is_control()
                        || matches!(character, '\t' | '\r' | '\x1b' | '\x08' | '\x7f')
                }
                CONTROL => matches!(character.to_ascii_lowercase(), 's' | 'r' | 'n' | 't'),
                _ => false,
            },
        }
    }

    pub(super) fn allows_file_transfer(&self) -> bool {
        match self.kind {
            Kind::Functional { .. } => true,
            Kind::Char {
                character,
                modifiers,
            } => match modifiers {
                0 | SHIFT => {
                    !character.is_control()
                        || matches!(character, '\t' | '\r' | '\x1b' | '\x08' | '\x7f')
                }
                CONTROL => {
                    character.eq_ignore_ascii_case(&'d') || character.eq_ignore_ascii_case(&'r')
                }
                _ => false,
            },
        }
    }

    pub(super) fn allows_graph_binding(&self, graph_open: bool, prefix_pending: bool) -> bool {
        (matches!(
            self.kind,
            Kind::Char {
                modifiers: 0,
                character: 'a',
            }
        ) && prefix_pending)
            || (graph_open && self.allows_question_form())
    }

    pub(super) fn graph_window_binding(&self) -> Option<super::WindowKey> {
        match self.kind {
            Kind::Char {
                modifiers: ALT,
                character: '\x1b',
            } => Some(super::WindowKey::Close),
            Kind::Char {
                modifiers: CONTROL,
                character: '\r' | '\n',
            } => Some(super::WindowKey::ToTab),
            _ => None,
        }
    }

    pub(super) fn allows_graph_window_prefix(&self, pending: bool) -> bool {
        pending
            && matches!(
                self.kind,
                Kind::Char {
                    modifiers: 0,
                    character: 'g',
                }
            )
    }
}

fn parse_codepoint_field(field: &[u8]) -> Option<(char, Option<char>)> {
    let mut parts = field.split(|byte| *byte == b':');
    let code = char::from_u32(number(parts.next()?)?)?;
    let shifted = match parts.next() {
        None | Some(b"") => None,
        Some(part) => Some(char::from_u32(number(part)?)?),
    };
    if let Some(base) = parts.next() {
        if !base.is_empty() {
            char::from_u32(number(base)?)?;
        }
        if parts.next().is_some() {
            return None;
        }
    }
    Some((code, shifted))
}

fn parse_kitty_modifier(field: &[u8]) -> Option<u8> {
    let mut parts = field.split(|byte| *byte == b':');
    let mod_part = parts.next()?;
    let raw_mod = if mod_part.is_empty() {
        1
    } else {
        number(mod_part)?
    };
    if !(1..=MAX_KITTY_MODIFIER).contains(&raw_mod) {
        return None;
    }
    if let Some(event_part) = parts.next() {
        if parts.next().is_some() {
            return None;
        }
        match number(event_part)? {
            1 | 2 => {}
            _ => return None,
        }
    }
    let bits = (raw_mod - 1) as u8;
    // Reject unrepresentable non-lock modifier bits (e.g. Hyper=16, Meta_Kitty=32);
    // strip only CapsLock(64) and NumLock(128) so locked keys still decode normally.
    if bits & !(SHIFT | ALT | CONTROL | META | LOCK_BITS) != 0 {
        return None;
    }
    Some(bits & !LOCK_BITS)
}

fn valid_text_field(field: &[u8]) -> bool {
    if field.is_empty() {
        return true;
    }
    field.split(|byte| *byte == b':').all(|part| {
        number(part)
            .and_then(char::from_u32)
            .is_some_and(|c| !c.is_control())
    })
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

    #[test]
    fn kitty_press_repeat_and_release_filtering() {
        let mut decoder = Decoder::default();
        let now = Instant::now();
        // press (:1), repeat (:2), release (:3 ignored), omitted mod before :3 ignored
        assert_eq!(
            decoder.feed(
                b"\x1b[97;1:1u\x1b[97;1:2u\x1b[97;1:3u\x1b[97;:3u",
                true,
                now
            ),
            vec![Action::Key(b"a".to_vec()), Action::Key(b"a".to_vec())]
        );
    }

    #[test]
    fn kitty_shifted_base_associated_text_and_empty_modifier() {
        let mut decoder = Decoder::default();
        let now = Instant::now();
        // Shift+1 -> '!' via shifted codepoint, Shift+a -> 'A', empty modifier with associated text -> 'a'
        assert_eq!(
            decoder.feed(
                b"\x1b[49:33;2u\x1b[97:65:97;2:1u\x1b[97;;97u\x1b[97;1:1;97u",
                true,
                now
            ),
            vec![
                Action::Key(b"!".to_vec()),
                Action::Key(b"A".to_vec()),
                Action::Key(b"a".to_vec()),
                Action::Key(b"a".to_vec()),
            ]
        );
    }

    #[test]
    fn kitty_lock_bits_stripped_but_hyper_and_meta_preserved() {
        let mut decoder = Decoder::default();
        let now = Instant::now();
        // CapsLock (64 -> mod 65) + NumLock (128 -> mod 129) + Ctrl+b (4+64+1=69)
        assert_eq!(
            decoder.feed(b"\x1b[97;65u\x1b[97;129u", true, now),
            vec![Action::Key(b"a".to_vec()), Action::Key(b"a".to_vec())]
        );
        // Hyper+q (16+1=17) and Meta_Kitty+q (32+1=33) are rejected (never trigger Quit or plain 'q')
        assert_eq!(decoder.feed(b"\x1b[113;17u\x1b[113;33u", true, now), vec![]);
        let mut d1 = Decoder::default();
        assert_eq!(d1.feed(b"\x02\x1b[113;17u", true, now), vec![]);
        let mut d2 = Decoder::default();
        assert_eq!(d2.feed(b"\x02\x1b[113;33u", true, now), vec![]);
    }

    #[test]
    fn kitty_functional_keys_normalize_ss3_csi_and_drop_release() {
        let mut decoder = Decoder::default();
        let now = Instant::now();
        // Up press, Up release (dropped), Shift+Up repeat, F1 press (SS3), Shift+F1 press (CSI), Delete press, Delete release (dropped)
        assert_eq!(
            decoder.feed(
                b"\x1b[1;1:1A\x1b[1;1:3A\x1b[1;2:2A\x1b[1;1:1P\x1b[1;2:1P\x1b[3;1:1~\x1b[3;1:3~",
                true,
                now
            ),
            vec![
                Action::Key(b"\x1b[A".to_vec()),
                Action::Key(b"\x1b[1;2A".to_vec()),
                Action::Key(b"\x1bOP".to_vec()),
                Action::Key(b"\x1b[1;2P".to_vec()),
                Action::Key(b"\x1b[3~".to_vec()),
            ]
        );
        // Overlay local routing receives functional press and ignores release
        decoder.set_overlay(Overlay::LocalWorkspace);
        assert_eq!(
            decoder.feed(b"\x1b[1;1:1B\x1b[1;1:3B", true, now),
            vec![Action::LocalWorkspace(LocalWorkspaceKey::Key(
                b"\x1b[B".to_vec()
            ))]
        );
    }
}
