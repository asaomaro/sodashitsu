//! UTF-8 tab label editing, independent from terminal input.
use crate::input::{BranchKey, TabManagementKey};

pub(in crate::view::tab) fn input_key(key: TabManagementKey) -> Option<BranchKey> {
    match key {
        TabManagementKey::Key(bytes) => crate::input::branch_key(&bytes),
        TabManagementKey::Paste(bytes) => {
            Some(String::from_utf8(bytes).map_or(BranchKey::Invalid, BranchKey::Insert))
        }
        TabManagementKey::Invalid => Some(BranchKey::Invalid),
        _ => None,
    }
}

const MAX_LABEL_BYTES: usize = 16 * 1024;

pub(in crate::view::tab) struct Draft {
    text: String,
    cursor: usize,
    invalid: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(in crate::view::tab) enum Edit {
    Changed,
    Confirm,
    Cancel,
}

impl Draft {
    pub(in crate::view::tab) fn new(text: String) -> Self {
        let cursor = text.len();
        Self {
            text,
            cursor,
            invalid: false,
        }
    }
    pub(in crate::view::tab) fn text(&self) -> &str {
        &self.text
    }
    pub(in crate::view::tab) fn cursor(&self) -> usize {
        self.cursor
    }
    pub(in crate::view::tab) fn valid(&self) -> bool {
        !self.invalid
    }
    pub(in crate::view::tab) fn edit(&mut self, key: BranchKey) -> Edit {
        let left = self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(self.cursor, |(i, _)| i);
        let right = self.cursor
            + self.text[self.cursor..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        match key {
            BranchKey::Confirm => return Edit::Confirm,
            BranchKey::Cancel => return Edit::Cancel,
            BranchKey::Left => self.cursor = left,
            BranchKey::Right => self.cursor = right,
            BranchKey::Home => self.cursor = 0,
            BranchKey::End => self.cursor = self.text.len(),
            BranchKey::Backspace => {
                self.text.drain(left..self.cursor);
                self.cursor = left;
            }
            BranchKey::Delete => {
                self.text.drain(self.cursor..right);
            }
            BranchKey::Clear => {
                self.text.clear();
                self.cursor = 0;
            }
            BranchKey::Insert(value) => {
                if self.text.len() + value.len() > MAX_LABEL_BYTES
                    || value.chars().any(char::is_control)
                {
                    self.invalid = true;
                    return Edit::Changed;
                }
                self.text.insert_str(self.cursor, &value);
                self.cursor += value.len();
            }
            BranchKey::Invalid => {
                self.invalid = true;
                return Edit::Changed;
            }
            BranchKey::PageUp | BranchKey::PageDown | BranchKey::ToggleNotice => {
                return Edit::Changed;
            }
        }
        self.invalid = false;
        Edit::Changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_editing_rejects_whole_invalid_insert() {
        let mut draft = Draft::new("日本".into());
        draft.edit(BranchKey::Home);
        draft.edit(BranchKey::Right);
        draft.edit(BranchKey::Delete);
        draft.edit(BranchKey::Insert("語".into()));
        assert_eq!(draft.text(), "日語");
        assert_eq!(draft.cursor(), "日語".len());
        draft.edit(BranchKey::Insert("bad\ninput".into()));
        assert!(!draft.valid());
        assert_eq!(draft.text(), "日語");
        draft.edit(BranchKey::Insert("x".repeat(MAX_LABEL_BYTES)));
        assert_eq!(draft.text(), "日語");
        draft.edit(BranchKey::Clear);
        draft.edit(BranchKey::Insert("x".repeat(MAX_LABEL_BYTES)));
        assert!(draft.valid());
        assert_eq!(draft.edit(BranchKey::Confirm), Edit::Confirm);
    }
}
