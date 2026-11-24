use crate::input::BranchKey;

const MAX_BRANCH_BYTES: usize = 128;

pub(super) struct Draft {
    text: String,
    cursor: usize,
    invalid: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Edit {
    Changed,
    Moved,
    PreviousPage,
    NextPage,
    ToggleNotice,
    Confirm,
    Cancel,
}

impl Draft {
    pub(super) fn new(suggested: String) -> Self {
        Self {
            cursor: suggested.len(),
            text: suggested,
            invalid: false,
        }
    }

    pub(super) fn text(&self) -> &str {
        &self.text
    }

    pub(super) fn cursor(&self) -> usize {
        self.cursor
    }

    pub(super) fn branch(&self) -> Option<&str> {
        if self.invalid {
            return None;
        }
        let value = self.text.trim();
        sodashitsu_management_client::agent_fork::worktree::valid_branch(value).then_some(value)
    }

    pub(super) fn edit(&mut self, key: BranchKey) -> Edit {
        let left = self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(self.cursor, |(at, _)| at);
        let right = self.cursor
            + self.text[self.cursor..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        match key {
            BranchKey::Confirm => return Edit::Confirm,
            BranchKey::Cancel => return Edit::Cancel,
            BranchKey::PageUp => return Edit::PreviousPage,
            BranchKey::PageDown => return Edit::NextPage,
            BranchKey::ToggleNotice => return Edit::ToggleNotice,
            BranchKey::Left | BranchKey::Right | BranchKey::Home | BranchKey::End => {
                self.cursor = match key {
                    BranchKey::Left => left,
                    BranchKey::Right => right,
                    BranchKey::Home => 0,
                    BranchKey::End => self.text.len(),
                    _ => unreachable!("only movement keys reach cursor updates"),
                };
                return Edit::Moved;
            }
            BranchKey::Invalid => {
                self.invalid = true;
                return Edit::Changed;
            }
            BranchKey::Insert(value) => {
                if self.text.len() + value.len() > MAX_BRANCH_BYTES
                    || value.chars().any(char::is_control)
                {
                    self.invalid = true;
                    return Edit::Changed;
                }
                self.text.insert_str(self.cursor, &value);
                self.cursor += value.len();
            }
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
        }
        self.invalid = false;
        Edit::Changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes() {
        let mut draft = Draft::new("新規/branch".into());
        assert_eq!(draft.edit(BranchKey::Home), Edit::Moved);
        draft.edit(BranchKey::Right);
        assert_eq!(draft.cursor(), '新'.len_utf8());
        assert_eq!(draft.edit(BranchKey::Delete), Edit::Changed);
        draft.edit(BranchKey::Insert("画面".into()));
        assert_eq!(draft.branch(), Some("新画面/branch"));
        assert_eq!(draft.edit(BranchKey::ToggleNotice), Edit::ToggleNotice);
        assert_eq!(draft.branch(), Some("新画面/branch"));
        for invalid in ["line\nline".into(), "\x1b[2J".into(), "x".repeat(128)] {
            draft.edit(BranchKey::Insert(invalid));
            assert_eq!(draft.text(), "新画面/branch");
            assert_eq!(draft.branch(), None);
        }
        draft.edit(BranchKey::Clear);
        draft.edit(BranchKey::Insert("worktree/test".into()));
        assert_eq!(draft.branch(), Some("worktree/test"));
        assert_eq!(draft.edit(BranchKey::Confirm), Edit::Confirm);
        assert_eq!(draft.edit(BranchKey::Cancel), Edit::Cancel);
    }
}
