use crate::{
    connection::tab::TabConnection,
    input::Scroll,
    screen::{CursorMode, Size, clear_and_heading, position},
};
use sodashitsu_protocol::notifications::live::LiveNotice;
use unicode_width::UnicodeWidthChar;

pub(super) struct WaitingView {
    pub(super) selected: Option<LiveNotice>,
    offset: usize,
    visible: usize,
}

impl WaitingView {
    pub(super) fn new(rows: &[LiveNotice]) -> Self {
        Self {
            selected: rows.first().copied(),
            offset: 0,
            visible: 0,
        }
    }

    fn index(&self, rows: &[LiveNotice]) -> Option<usize> {
        let current = self.selected?;
        rows.iter().position(|entry| *entry == current)
    }

    pub(super) fn chosen(&self) -> Option<LiveNotice> {
        (self.visible > 0).then_some(self.selected).flatten()
    }

    pub(super) fn choose(&mut self, rows: &[LiveNotice], movement: Scroll) {
        if rows.is_empty() {
            self.selected = None;
            return;
        }
        let previous = self.index(rows);
        let last = rows.len() - 1;
        let page = self.visible.saturating_sub(1).max(1);
        let index = match movement {
            Scroll::Up => previous
                .and_then(|index| index.checked_sub(1))
                .unwrap_or(last),
            Scroll::Down => previous.map_or(0, |index| (index + 1) % rows.len()),
            Scroll::PageUp => previous.unwrap_or(last).saturating_sub(page),
            Scroll::PageDown => previous.map_or(0, |index| (index + page).min(last)),
        };
        self.selected = Some(rows[index]);
    }

    pub(super) fn frame(
        &mut self,
        size: Size,
        connection: &TabConnection,
        cursor: CursorMode,
    ) -> String {
        let rows = connection.waiting_rows();
        let mut output =
            clear_and_heading(size, &format!("Waiting for input ({})", rows.len()), cursor);
        let index = self.index(rows);
        if index.is_none() {
            self.selected = None;
        }
        let compact = size.columns < 23;
        let height = if compact { 2 } else { 1 };
        self.visible = if size.columns >= 10 {
            size.rows.saturating_sub(2) / height
        } else {
            0
        };
        self.offset = self.offset.min(rows.len().saturating_sub(self.visible));
        if let Some(index) = index {
            if index < self.offset {
                self.offset = index;
            } else if index >= self.offset + self.visible {
                self.offset = (index + 1).saturating_sub(self.visible);
            }
        }
        for (line, notice) in rows.iter().skip(self.offset).take(self.visible).enumerate() {
            position(&mut output, 0, line * height + 1);
            let pane = notice.target.pane_id.simple().to_string();
            let mark = if self.selected == Some(*notice) {
                ">"
            } else {
                " "
            };
            let name = connection.waiting_label(notice.target.pane_id);
            if compact {
                let row = format!("{mark} {}", &pane[..8]);
                clip(&mut output, &row, size.columns);
                if let Some(label) = name {
                    position(&mut output, 0, line * height + 2);
                    let tab = label.tab_id.simple().to_string();
                    let tab = format!("t {}", &tab[..8]);
                    clip(&mut output, &tab, size.columns);
                }
                continue;
            }
            let line = match name {
                Some(label) if label.visible => {
                    let tab = label.tab_id.simple().to_string();
                    let pane_label = label.pane.as_deref().unwrap_or("");
                    format!(
                        "{mark} {} tab {} {pane_label} {}",
                        &pane[..8],
                        &tab[..8],
                        label.tab
                    )
                }
                Some(label) => {
                    let tab = label.tab_id.simple().to_string();
                    format!("{mark} {} tab {} (hidden by zoom)", &pane[..8], &tab[..8])
                }
                None => format!("{mark} {}", &pane[..8]),
            };
            clip(&mut output, &line, size.columns);
        }
        if size.rows > 1 {
            position(&mut output, 0, size.rows - 1);
            clip(
                &mut output,
                "Up/Down  Enter opens  Esc closes",
                size.columns,
            );
        }
        output
    }
}

fn clip(output: &mut String, text: &str, mut remaining: usize) {
    for character in text.chars() {
        let Some(width) = character.width() else {
            continue;
        };
        if width > remaining {
            break;
        }
        remaining -= width;
        output.push(character);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::notifications::{Kind, Notice, Target};
    use uuid::Uuid;

    fn row(pane: u128, notice: u128) -> LiveNotice {
        LiveNotice {
            target: Target {
                workspace_id: Uuid::from_u128(1),
                pane_id: Uuid::from_u128(pane),
                run_id: Uuid::from_u128(90),
            },
            notice: Notice {
                notice_id: Uuid::from_u128(notice),
                kind: Kind::Waiting,
            },
        }
    }

    #[test]
    fn same_rank_cannot_select_a_different_live_notice() {
        let first = row(2, 10);
        let second = row(3, 14);
        let mut view = WaitingView::new(&[first, second]);
        assert_eq!(view.index(&[second, first]), Some(1));
        let replacement = row(2, 11);
        assert_eq!(view.index(&[replacement, second]), None);
        view.choose(&[replacement, second], Scroll::Down);
        assert_eq!(view.selected, Some(replacement));
    }
}
