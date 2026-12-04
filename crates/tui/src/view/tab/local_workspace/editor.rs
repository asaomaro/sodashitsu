use unicode_width::UnicodeWidthChar;

const MAX_BYTES: usize = 512 * 1024;

/// Control and bidirectional formatting characters are displayed as one cell.
pub(in crate::view::tab) fn display_char(ch: char) -> char {
    if ch.is_control()
        || matches!(ch, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    {
        '�'
    } else {
        ch
    }
}

/// Cell width used by both the raw editor and its renderer.
pub(in crate::view::tab) fn column_width(ch: char, column: usize) -> usize {
    if ch == '\t' {
        4 - column % 4
    } else {
        UnicodeWidthChar::width(display_char(ch)).unwrap_or(1)
    }
}

/// Raw document bytes are preserved; the cursor is always a UTF-8 boundary and
/// never sits between the two bytes of a CRLF line ending.
#[derive(Clone, Debug)]
pub(in crate::view::tab) struct Editor {
    text: String,
    cursor: usize,
    preferred_column: Option<usize>,
    newline: &'static str,
    max_bytes: usize,
}

impl Editor {
    pub(in crate::view::tab) fn new(text: String) -> Option<Self> {
        Self::with_limit(text, MAX_BYTES)
    }

    pub(in crate::view::tab) fn with_limit(text: String, max_bytes: usize) -> Option<Self> {
        if text.len() > max_bytes {
            return None;
        }
        let newline = match text.find('\n') {
            Some(i) if i > 0 && text.as_bytes()[i - 1] == b'\r' => "\r\n",
            _ => "\n",
        };
        Some(Self {
            text,
            cursor: 0,
            preferred_column: None,
            newline,
            max_bytes,
        })
    }

    pub(in crate::view::tab) fn text(&self) -> &str {
        &self.text
    }
    pub(in crate::view::tab) fn cursor(&self) -> usize {
        self.cursor
    }

    fn repair_crlf_boundary(&mut self) {
        let bytes = self.text.as_bytes();
        if self.cursor > 0
            && self.cursor < bytes.len()
            && bytes[self.cursor - 1] == b'\r'
            && bytes[self.cursor] == b'\n'
        {
            self.cursor += 1;
        }
    }

    pub(in crate::view::tab) fn insert(&mut self, value: &str) -> bool {
        if value.is_empty() || value.len() > self.max_bytes - self.text.len() {
            return false;
        }
        self.text.insert_str(self.cursor, value);
        self.cursor += value.len();
        self.repair_crlf_boundary();
        self.preferred_column = None;
        true
    }

    pub(in crate::view::tab) fn newline(&mut self) -> bool {
        self.insert(self.newline)
    }

    pub(in crate::view::tab) fn backspace(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        let end = self.cursor;
        let start = if end >= 2 && &self.text.as_bytes()[end - 2..end] == b"\r\n" {
            end - 2
        } else {
            self.text[..end].char_indices().next_back().unwrap().0
        };
        self.text.replace_range(start..end, "");
        self.cursor = start;
        self.repair_crlf_boundary();
        self.preferred_column = None;
        true
    }

    pub(in crate::view::tab) fn delete(&mut self) -> bool {
        if self.cursor == self.text.len() {
            return false;
        }
        let start = self.cursor;
        let end = if self.text.as_bytes()[start..].starts_with(b"\r\n") {
            start + 2
        } else {
            start + self.text[start..].chars().next().unwrap().len_utf8()
        };
        self.text.replace_range(start..end, "");
        self.repair_crlf_boundary();
        self.preferred_column = None;
        true
    }

    pub(in crate::view::tab) fn move_left(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.cursor =
            if self.cursor >= 2 && &self.text.as_bytes()[self.cursor - 2..self.cursor] == b"\r\n" {
                self.cursor - 2
            } else {
                self.text[..self.cursor]
                    .char_indices()
                    .next_back()
                    .unwrap()
                    .0
            };
        self.preferred_column = None;
        true
    }

    pub(in crate::view::tab) fn move_right(&mut self) -> bool {
        if self.cursor == self.text.len() {
            return false;
        }
        self.cursor += if self.text.as_bytes()[self.cursor..].starts_with(b"\r\n") {
            2
        } else {
            self.text[self.cursor..].chars().next().unwrap().len_utf8()
        };
        self.preferred_column = None;
        true
    }

    fn line_bounds(&self, cursor: usize) -> (usize, usize) {
        let start = self.text[..cursor].rfind('\n').map_or(0, |i| i + 1);
        let end = self.text[cursor..].find('\n').map_or(self.text.len(), |i| {
            let lf = cursor + i;
            if lf > start && self.text.as_bytes()[lf - 1] == b'\r' {
                lf - 1
            } else {
                lf
            }
        });
        (start, end)
    }

    fn advance_column(column: usize, ch: char) -> usize {
        column + column_width(ch, column)
    }

    pub(in crate::view::tab) fn position(&self) -> (usize, usize) {
        let (start, _) = self.line_bounds(self.cursor);
        let line = self.text[..start].bytes().filter(|&b| b == b'\n').count();
        let column = self.text[start..self.cursor]
            .chars()
            .fold(0, Self::advance_column);
        (line, column)
    }

    fn column_offset(&self, start: usize, end: usize, target: usize) -> usize {
        let mut column = 0;
        let mut offset = start;
        for ch in self.text[start..end].chars() {
            let next = Self::advance_column(column, ch);
            if next > target {
                break;
            }
            column = next;
            offset += ch.len_utf8();
        }
        offset
    }

    fn move_vertical(&mut self, down: bool) -> bool {
        let (start, end) = self.line_bounds(self.cursor);
        let target = self.preferred_column.unwrap_or_else(|| self.position().1);
        let bounds = if down {
            if end == self.text.len() {
                return false;
            }
            let next = if self.text.as_bytes()[end] == b'\r' {
                end + 2
            } else {
                end + 1
            };
            self.line_bounds(next)
        } else {
            if start == 0 {
                return false;
            }
            let previous_end = if start >= 2 && self.text.as_bytes()[start - 2] == b'\r' {
                start - 2
            } else {
                start - 1
            };
            self.line_bounds(previous_end)
        };
        self.cursor = self.column_offset(bounds.0, bounds.1, target);
        self.preferred_column = Some(target);
        true
    }

    pub(in crate::view::tab) fn move_up(&mut self) -> bool {
        self.move_vertical(false)
    }
    pub(in crate::view::tab) fn move_down(&mut self) -> bool {
        self.move_vertical(true)
    }
    pub(in crate::view::tab) fn move_home(&mut self) -> bool {
        let target = self.line_bounds(self.cursor).0;
        let changed = self.cursor != target;
        self.cursor = target;
        self.preferred_column = None;
        changed
    }
    pub(in crate::view::tab) fn move_end(&mut self) -> bool {
        let target = self.line_bounds(self.cursor).1;
        let changed = self.cursor != target;
        self.cursor = target;
        self.preferred_column = None;
        changed
    }
    pub(in crate::view::tab) fn goto_line1based(&mut self, line: usize) -> bool {
        let target = line.saturating_sub(1);
        let mut start = 0;
        for _ in 0..target {
            match self.text[start..].find('\n') {
                Some(i) => start += i + 1,
                None => break,
            }
        }
        let changed = self.cursor != start;
        self.cursor = start;
        self.preferred_column = None;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_capacity_applies_to_existing_text_and_atomic_insertions() {
        assert!(Editor::with_limit("日本".into(), 5).is_none());
        let mut editor = Editor::with_limit("日".into(), 6).unwrap();
        assert!(!editor.insert("日本"));
        assert_eq!(editor.text(), "日");
        assert!(editor.insert("本"));
        assert_eq!(editor.text(), "本日");
        assert!(!editor.insert("\t"));
    }

    #[test]
    fn preserves_mixed_line_endings_and_moves_crlf_atomically() {
        let mut e = Editor::new("a\r\n\t界\nx\r".into()).unwrap();
        assert_eq!(e.text(), "a\r\n\t界\nx\r");
        assert!(e.move_right());
        assert!(e.move_right());
        assert_eq!(e.cursor(), 3);
        assert!(e.backspace());
        assert_eq!(e.text(), "a\t界\nx\r");
        assert!(e.newline());
        assert_eq!(e.text(), "a\r\n\t界\nx\r");
        assert!(e.move_left());
        assert!(e.delete());
        assert_eq!(e.text(), "a\t界\nx\r");
    }

    #[test]
    fn vertical_motion_retains_display_column_across_short_lines() {
        let mut e = Editor::new("\t界z\nx\n\t界z".into()).unwrap();
        assert!(e.move_end());
        assert_eq!(e.position(), (0, 7));
        assert!(e.move_down());
        assert_eq!(e.position(), (1, 1));
        assert!(e.move_down());
        assert_eq!(e.position(), (2, 7));
        assert!(e.move_up());
        assert!(e.move_up());
        assert_eq!(e.position(), (0, 7));
    }

    #[test]
    fn paste_is_atomic_and_preserves_bytes() {
        let mut e = Editor::new("x".repeat(MAX_BYTES - 3)).unwrap();
        assert!(!e.insert("abcd"));
        assert_eq!(e.text().len(), MAX_BYTES - 3);
        assert!(e.insert("\t\r\n"));
        assert!(e.text().starts_with("\t\r\n"));
        assert!(!e.insert("x"));
        assert!(Editor::new("x".repeat(MAX_BYTES + 1)).is_none());
    }

    #[test]
    fn visible_controls_and_bidi_use_the_rendered_cell_width() {
        let mut e = Editor::new("a\u{202e}\r\t界".into()).unwrap();
        assert_eq!(display_char('\u{202e}'), '�');
        assert_eq!(display_char('\r'), '�');
        assert_eq!(column_width('\t', 3), 1);
        assert!(e.move_end());
        assert_eq!(e.position(), (0, 6));
        assert_eq!(e.text(), "a\u{202e}\r\t界");
    }

    #[test]
    fn edits_cannot_leave_cursor_inside_new_crlf() {
        let mut e = Editor::new("\n".into()).unwrap();
        assert!(e.insert("\r"));
        assert_eq!(e.cursor(), 2);
        assert!(e.move_left());
        assert_eq!(e.cursor(), 0);
        let mut e = Editor::new("\rx\n".into()).unwrap();
        assert!(e.move_right());
        assert!(e.delete());
        assert_eq!(e.text(), "\r\n");
        assert_eq!(e.cursor(), 2);
    }
}
