pub(super) mod form;

use crate::{
    connection::tab::Question,
    input::Scroll,
    screen::{CursorMode, Size, clear_and_heading, position},
};
use unicode_width::UnicodeWidthChar;

#[derive(Default)]
pub(super) struct QuestionView {
    pub(super) selected: Option<usize>,
    pub(super) error: Option<String>,
    offset: usize,
    rows: usize,
    last_offset: usize,
}

impl QuestionView {
    pub(super) fn scroll(&mut self, movement: Scroll) -> bool {
        let previous = self.offset;
        let page = self.rows.saturating_sub(1).max(1);
        self.offset = match movement {
            Scroll::Up => previous.saturating_sub(1),
            Scroll::Down => (previous + 1).min(self.last_offset),
            Scroll::PageUp => previous.saturating_sub(page),
            Scroll::PageDown => (previous + page).min(self.last_offset),
        };
        self.offset != previous
    }

    pub(super) fn frame(&mut self, size: Size, question: &Question, cursor: CursorMode) -> String {
        let choice = question
            .choice()
            .expect("single-choice overlay requires a terminal single-choice form");
        let origin = question.origin();
        let mut lines = Vec::new();
        let columns = size.columns.max(1);
        let pane = origin
            .pane_label
            .clone()
            .unwrap_or_else(|| origin.pane_id.to_string());
        let source = format!(
            "From {} / {} / {}",
            origin.workspace_label, origin.tab_label, pane
        );
        let instructions = "Choose 1-9, then Enter. Esc cancels. Up/Down or Page Up/Down scroll.";
        let fields = [
            Some(choice.title),
            Some(source.as_str()),
            choice.intro,
            Some(choice.label),
            choice.help,
        ];
        for text in fields.into_iter().flatten() {
            wrap(&mut lines, text, columns);
        }
        for (index, option) in choice.choices().enumerate() {
            let marker = if self.selected == Some(index) {
                ">"
            } else {
                " "
            };
            wrap(
                &mut lines,
                &format!("{marker}{}. {}", index + 1, option.label),
                columns,
            );
        }
        if let Some(error) = &self.error {
            wrap(&mut lines, error, columns);
        }
        wrap(&mut lines, instructions, columns);
        self.rows = size.rows.saturating_sub(1);
        self.last_offset = lines.len().saturating_sub(self.rows);
        self.offset = self.offset.min(self.last_offset);
        let mut heading = self.selected.map_or_else(
            || "Question".to_owned(),
            |index| format!("{} selected", index + 1),
        );
        if self.last_offset > 0 {
            heading.push_str(&format!(" | {}/{}", self.offset + 1, self.last_offset + 1));
        }
        let mut output = clear_and_heading(size, &heading, cursor);
        for (index, line) in lines.iter().skip(self.offset).take(self.rows).enumerate() {
            position(&mut output, 0, index + 1);
            output.push_str(line);
        }
        output
    }
}

pub(super) fn wrap(lines: &mut Vec<String>, text: &str, columns: usize) {
    for text in text.split('\n') {
        let mut line = String::new();
        let mut used = 0;
        for mut character in text.chars() {
            if character == '\t' {
                character = ' ';
            }
            let Some(mut width) = character.width() else {
                continue;
            };
            if width > columns {
                character = '�';
                width = 1;
            }
            if used + width > columns {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            if width != 0 || !line.is_empty() {
                line.push(character);
                used += width;
            }
        }
        lines.push(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn question_text_wraps_to_cells_and_only_prints_text() {
        let mut lines = Vec::new();
        wrap(&mut lines, "短いe\u{301}次\n\x1b[31m\t字\u{0085}x", 4);
        assert_eq!(lines, ["短い", "e\u{301}次", "[31m", " 字x"]);
    }
}
