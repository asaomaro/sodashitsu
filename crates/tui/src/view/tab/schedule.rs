//! Local schedule overlay state. Network operations are emitted as explicit intents.
use crate::{
    input::ScheduleKey,
    screen::{CursorMode, Size, clear_and_heading, position},
};
use unicode_width::UnicodeWidthChar;
use uuid::Uuid;

#[derive(Clone)]
pub(super) struct Row {
    pub id: Uuid,
    pub label: String,
    pub enabled: bool,
    pub detail: String,
}

#[derive(Clone)]
pub(super) struct Target {
    pub id: Uuid,
    pub label: String,
}

#[derive(Clone, Default)]
pub(super) struct Draft {
    pub id: Option<Uuid>,
    pub label: String,
    pub at: String,
    pub original_ms: Option<u64>,
    pub time_edited: bool,
    pub interval: bool,
    pub every_minutes: String,
    pub timeout_seconds: String,
    pub agent: bool,
    pub target: Option<Uuid>,
    pub body: String,
    pub enabled: bool,
}

#[derive(Clone)]
pub(super) struct HistoryRow {
    pub id: Uuid,
    pub label: String,
    pub detail: String,
}

pub(super) enum Intent {
    Close,
    Refresh,
    New,
    Edit(Uuid),
    Save(Draft),
    Toggle(Uuid),
    Run(Uuid),
    Delete(Uuid),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    List,
    Edit,
    History,
}

pub(super) struct ScheduleView {
    mode: Mode,
    pub rows: Vec<Row>,
    pub history: Vec<HistoryRow>,
    pub selected: Option<Uuid>,
    pub selected_history: Option<Uuid>,
    pub draft: Draft,
    pub workspaces: Vec<Target>,
    pub agents: Vec<Target>,
    pub error: String,
    field: usize,
    cursor: usize,
    delete_confirm: Option<Uuid>,
    history_scroll: usize,
    edit_generation: u64,
}
impl ScheduleView {
    pub fn new() -> Self {
        Self {
            mode: Mode::List,
            rows: vec![],
            history: vec![],
            selected: None,
            selected_history: None,
            draft: Draft::default(),
            workspaces: vec![],
            agents: vec![],
            error: String::new(),
            field: 0,
            cursor: 0,
            delete_confirm: None,
            history_scroll: 0,
            edit_generation: 0,
        }
    }
    pub fn edit(&mut self, draft: Draft) {
        self.edit_generation = self.edit_generation.wrapping_add(1);
        self.draft = draft;
        self.field = 0;
        self.cursor = self.draft.label.len();
        self.mode = Mode::Edit;
        self.error.clear();
    }
    pub fn show_history_if_list(&mut self, id: Uuid) {
        if self.mode != Mode::Edit {
            self.mode = Mode::History;
            self.selected_history = Some(id);
        }
    }
    pub fn save_generation(&self) -> Option<u64> {
        (self.mode == Mode::Edit).then_some(self.edit_generation)
    }
    pub fn saved_if_generation(&mut self, generation: Option<u64>) {
        if generation.is_some() && generation == self.save_generation() {
            self.mode = Mode::List;
            self.error.clear();
        }
    }
    pub fn update(&mut self, rows: Vec<Row>, history: Vec<HistoryRow>) {
        if self.selected.is_none() {
            self.selected = rows.first().map(|r| r.id);
        }
        if self.selected_history.is_none() {
            self.selected_history = history.first().map(|r| r.id);
        }
        self.rows = rows;
        self.history = history;
    }
    fn move_selection(ids: impl Iterator<Item = Uuid>, selected: &mut Option<Uuid>, forward: bool) {
        let ids: Vec<_> = ids.collect();
        if ids.is_empty() {
            *selected = None;
            return;
        }
        let index = selected.and_then(|id| ids.iter().position(|x| *x == id));
        let next = match (index, forward) {
            (Some(i), true) => (i + 1).min(ids.len() - 1),
            (Some(i), false) => i.saturating_sub(1),
            _ => 0,
        };
        *selected = Some(ids[next]);
    }
    fn targets(&self) -> &[Target] {
        if self.draft.agent {
            &self.agents
        } else {
            &self.workspaces
        }
    }
    fn cycle_target(&mut self, next: bool) {
        let targets = self.targets();
        if targets.is_empty() {
            self.draft.target = None;
            return;
        }
        let index = self
            .draft
            .target
            .and_then(|id| targets.iter().position(|t| t.id == id))
            .unwrap_or(0);
        let index = if next {
            (index + 1) % targets.len()
        } else {
            (index + targets.len() - 1) % targets.len()
        };
        self.draft.target = Some(targets[index].id);
    }
    fn text_field(&mut self) -> Option<&mut String> {
        match self.field {
            0 => Some(&mut self.draft.label),
            3 => Some(&mut self.draft.at),
            4 => Some(&mut self.draft.every_minutes),
            5 => Some(&mut self.draft.timeout_seconds),
            7 => Some(&mut self.draft.body),
            _ => None,
        }
    }
    pub fn key(&mut self, key: ScheduleKey) -> Option<Intent> {
        if matches!(key, ScheduleKey::Cancel) {
            if self.mode == Mode::Edit {
                self.edit_generation = self.edit_generation.wrapping_add(1);
            }
            return match self.mode {
                Mode::List => Some(Intent::Close),
                _ => {
                    self.mode = Mode::List;
                    None
                }
            };
        }
        if let ScheduleKey::Paste(text) = key {
            if self.mode != Mode::Edit {
                return None;
            }
            let multiline = self.field == 7;
            let time_field = self.field == 3;
            let mut cursor = self.cursor;
            let mut changed = false;
            if let Some(field) = self.text_field() {
                cursor = cursor.min(field.len());
                for c in text.replace("\r\n", "\n").replace('\r', "\n").chars() {
                    if (!c.is_control() || (multiline && c == '\n'))
                        && field.len() + c.len_utf8() <= 16 * 1024
                    {
                        field.insert(cursor, c);
                        cursor += c.len_utf8();
                        changed = true;
                    }
                }
            }
            self.cursor = cursor;
            if changed {
                self.edit_generation = self.edit_generation.wrapping_add(1);
            }
            if time_field && changed {
                self.draft.time_edited = true;
            }
            return None;
        }
        let ScheduleKey::Key(raw) = key else {
            return None;
        };
        if self.mode == Mode::Edit {
            match raw.as_slice() {
                b"\x13" => return Some(Intent::Save(self.draft.clone())),
                b"\t" => {
                    self.field = (self.field + 1) % 9;
                    self.cursor = self.text_field().map_or(0, |s| s.len());
                    return None;
                }
                b"\x1b[Z" => {
                    self.field = (self.field + 8) % 9;
                    self.cursor = self.text_field().map_or(0, |s| s.len());
                    return None;
                }
                _ => (),
            }
            if self.field == 1 && matches!(raw.as_slice(), b" " | b"\r" | b"\x1b[C" | b"\x1b[D") {
                self.edit_generation = self.edit_generation.wrapping_add(1);
                self.draft.agent = !self.draft.agent;
                self.draft.target = self.targets().first().map(|t| t.id);
                return None;
            }
            if self.field == 2 && matches!(raw.as_slice(), b" " | b"\r" | b"\x1b[C" | b"\x1b[D") {
                self.edit_generation = self.edit_generation.wrapping_add(1);
                self.draft.interval = !self.draft.interval;
                return None;
            }
            if self.field == 6 && matches!(raw.as_slice(), b" " | b"\r" | b"\x1b[C" | b"\x1b[D") {
                self.edit_generation = self.edit_generation.wrapping_add(1);
                self.cycle_target(raw != b"\x1b[D");
                return None;
            }
            if self.field == 8 && matches!(raw.as_slice(), b" " | b"\r") {
                self.edit_generation = self.edit_generation.wrapping_add(1);
                self.draft.enabled = !self.draft.enabled;
                return None;
            }
            let multiline = self.field == 7;
            let time_field = self.field == 3;
            let mut cursor = self.cursor;
            let mut changed = false;
            if let Some(field) = self.text_field() {
                cursor = cursor.min(field.len());
                match raw.as_slice() {
                    b"\x1b[D" | b"\x1bOD" => {
                        cursor = field[..cursor]
                            .char_indices()
                            .next_back()
                            .map_or(0, |(i, _)| i)
                    }
                    b"\x1b[C" | b"\x1bOC" => {
                        cursor += field[cursor..].chars().next().map_or(0, char::len_utf8)
                    }
                    b"\x1b[H" | b"\x1bOH" => cursor = 0,
                    b"\x1b[F" | b"\x1bOF" => cursor = field.len(),
                    [8 | 127] if cursor > 0 => {
                        let before = field[..cursor]
                            .char_indices()
                            .next_back()
                            .map_or(0, |(i, _)| i);
                        field.drain(before..cursor);
                        cursor = before;
                        changed = true;
                    }
                    b"\x1b[3~" if cursor < field.len() => {
                        let end = cursor + field[cursor..].chars().next().unwrap().len_utf8();
                        field.drain(cursor..end);
                        changed = true;
                    }
                    b"\r" if multiline => {
                        field.insert(cursor, '\n');
                        cursor += 1;
                        changed = true;
                    }
                    _ => {
                        if let Ok(text) = std::str::from_utf8(&raw) {
                            if !text.chars().any(char::is_control)
                                && field.len() + text.len() <= 16 * 1024
                            {
                                field.insert_str(cursor, text);
                                cursor += text.len();
                                changed = !text.is_empty();
                            }
                        }
                    }
                }
            }
            self.cursor = cursor;
            if changed {
                self.edit_generation = self.edit_generation.wrapping_add(1);
            }
            if time_field && changed {
                self.draft.time_edited = true;
            }
            return None;
        }
        if self.mode == Mode::History && raw == b"\x1b[5~" {
            self.history_scroll = self.history_scroll.saturating_sub(5);
            return None;
        }
        if self.mode == Mode::History && raw == b"\x1b[6~" {
            self.history_scroll = self.history_scroll.saturating_add(5);
            return None;
        }
        if raw == b"\x1b[A" || raw == b"\x1b[B" {
            let forward = raw == b"\x1b[B";
            if self.mode == Mode::List {
                Self::move_selection(self.rows.iter().map(|r| r.id), &mut self.selected, forward);
            } else {
                self.history_scroll = 0;
                Self::move_selection(
                    self.history.iter().map(|r| r.id),
                    &mut self.selected_history,
                    forward,
                );
            }
            return None;
        }
        if self.mode == Mode::History {
            return None;
        }
        match raw.as_slice() {
            b"n" => Some(Intent::New),
            b"r" => Some(Intent::Refresh),
            b"\r" => self.selected.map(Intent::Edit),
            b"x" => self.selected.map(Intent::Run),
            b"e" => self.selected.map(Intent::Toggle),
            b" " => {
                self.mode = Mode::History;
                None
            }
            b"\x1b[3~" => {
                if self.delete_confirm == self.selected {
                    self.delete_confirm = None;
                    self.selected.map(Intent::Delete)
                } else {
                    self.delete_confirm = self.selected;
                    self.error = "Press Delete again to delete this schedule".into();
                    None
                }
            }
            _ => None,
        }
    }
    pub fn frame(&self, size: Size, cursor: CursorMode) -> String {
        let mut out = clear_and_heading(size, "Schedules", cursor);
        let mut lines: Vec<String> = Vec::new();
        let mut active_line = None;
        match self.mode {
            Mode::List => {
                lines.push(
                    "n new  Enter edit  e enable  x run  Delete delete  Space history  Esc close"
                        .into(),
                );
                if !self.error.is_empty() {
                    lines.push(self.error.clone());
                }
                let visible = size.rows.saturating_sub(lines.len() + 1).max(1);
                let selected = self
                    .selected
                    .and_then(|id| self.rows.iter().position(|row| row.id == id))
                    .unwrap_or(0);
                let start = selected.saturating_sub(visible.saturating_sub(1));
                for row in self.rows.iter().skip(start).take(visible) {
                    lines.push(format!(
                        "{} {} {}  {}",
                        if self.selected == Some(row.id) {
                            ">"
                        } else {
                            " "
                        },
                        if row.enabled { "[on]" } else { "[off]" },
                        row.label,
                        row.detail
                    ));
                }
            }
            Mode::History => {
                lines.push("History · ↑/↓ select · PgUp/PgDn details · Esc back".into());
                if !self.error.is_empty() {
                    lines.push(self.error.clone());
                }
                if let Some(row) = self
                    .history
                    .iter()
                    .find(|row| self.selected_history == Some(row.id))
                {
                    lines.push(format!("{}  ({})", row.label, row.id));
                    let mut wrapped = Vec::new();
                    for source in row.detail.lines() {
                        let mut line = String::new();
                        let mut width = 0;
                        for c in source.chars().filter(|c| !c.is_control()) {
                            let w = c.width().unwrap_or(0);
                            if width + w > size.columns.max(1) && !line.is_empty() {
                                wrapped.push(std::mem::take(&mut line));
                                width = 0;
                            }
                            line.push(c);
                            width += w;
                        }
                        wrapped.push(line);
                    }
                    let start = self.history_scroll.min(wrapped.len().saturating_sub(1));
                    lines.extend(wrapped.into_iter().skip(start));
                }
            }
            Mode::Edit => {
                let target = self
                    .targets()
                    .iter()
                    .find(|t| Some(t.id) == self.draft.target)
                    .map(|t| t.label.as_str())
                    .unwrap_or("(missing target)");
                let edit_text = |field: usize, value: &str| {
                    let mut text = value.to_owned();
                    if self.field == field {
                        text.insert(self.cursor.min(text.len()), '│');
                    }
                    text
                };
                for (i, text) in [
                    format!("Name: {}", edit_text(0, &self.draft.label)),
                    format!(
                        "Action: {}",
                        if self.draft.agent { "agent" } else { "command" }
                    ),
                    format!(
                        "Trigger: {}",
                        if self.draft.interval {
                            "interval"
                        } else {
                            "once"
                        }
                    ),
                    format!("At: {}", edit_text(3, &self.draft.at)),
                    format!("Every minutes: {}", edit_text(4, &self.draft.every_minutes)),
                    format!(
                        "Timeout seconds: {}",
                        edit_text(5, &self.draft.timeout_seconds)
                    ),
                    format!("Target: {target}"),
                    format!("Body: {}", edit_text(7, &self.draft.body)),
                    format!("Enabled: {}", self.draft.enabled),
                ]
                .into_iter()
                .enumerate()
                {
                    let text = format!("{} {text}", if i == self.field { ">" } else { " " });
                    let marker = if i == self.field {
                        match i {
                            0 => Some("> Name: ".len() + self.cursor),
                            3 => Some("> At: ".len() + self.cursor),
                            4 => Some("> Every minutes: ".len() + self.cursor),
                            5 => Some("> Timeout seconds: ".len() + self.cursor),
                            7 => Some("> Body: ".len() + self.cursor),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    let mut wrapped = Vec::new();
                    let mut line = String::new();
                    let mut width = 0;
                    let mut cursor_line = 0;
                    for (offset, mut c) in text.char_indices() {
                        if c == '\n' {
                            wrapped.push(std::mem::take(&mut line));
                            width = 0;
                            continue;
                        }
                        if c.is_control() {
                            continue;
                        }
                        let mut cells = c.width().unwrap_or(0);
                        if cells > size.columns.max(1) {
                            c = '�';
                            cells = 1;
                        }
                        if width + cells > size.columns.max(1) && !line.is_empty() {
                            wrapped.push(std::mem::take(&mut line));
                            width = 0;
                        }
                        if marker == Some(offset) {
                            cursor_line = wrapped.len();
                        }
                        line.push(c);
                        width += cells;
                    }
                    wrapped.push(line);
                    if i == self.field {
                        active_line = Some(lines.len() + cursor_line);
                    }
                    lines.extend(wrapped);
                }
                lines.push("Tab field · Ctrl+S save · Esc cancel".into());
            }
        }
        if self.mode == Mode::Edit && !self.error.is_empty() {
            lines.insert(0, self.error.clone());
            active_line = active_line.map(|line| line + 1);
        }
        let height = size.rows.saturating_sub(1);
        let start = active_line
            .map_or(0, |line| line.saturating_sub(height / 2))
            .min(lines.len().saturating_sub(height));
        for (i, line) in lines.iter().skip(start).take(height).enumerate() {
            position(&mut out, 0, i + 1);
            let mut remain = size.columns;
            for c in line.chars() {
                if c.is_control() {
                    continue;
                }
                let Some(w) = c.width() else { continue };
                if w > remain {
                    break;
                }
                remain -= w;
                out.push(c);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multiline_paste_and_escape_are_local_to_edit() {
        let mut view = ScheduleView::new();
        view.edit(Draft::default());
        view.field = 7;
        view.key(ScheduleKey::Paste("first\r\nsecond\x1b".into()));
        assert_eq!(view.draft.body, "first\nsecond");
        assert!(view.key(ScheduleKey::Cancel).is_none());
        assert!(matches!(view.key(ScheduleKey::Cancel), Some(Intent::Close)));
    }
    #[test]
    fn delayed_save_and_other_operations_do_not_close_a_new_draft() {
        let mut view = ScheduleView::new();
        view.edit(Draft::default());
        let old_save = view.save_generation();
        view.key(ScheduleKey::Cancel);
        view.edit(Draft::default());
        view.key(ScheduleKey::Key(b"x".to_vec()));
        view.saved_if_generation(old_save);
        assert_eq!(view.draft.label, "x");
        assert!(view.save_generation().is_some());
        // Run/toggle/delete have no save generation and cannot dismiss the editor.
        view.saved_if_generation(None);
        view.show_history_if_list(Uuid::from_u128(9));
        assert!(view.save_generation().is_some());
        let current = view.save_generation();
        view.saved_if_generation(current);
        assert!(view.save_generation().is_none());
    }
    #[test]
    fn save_reply_cannot_close_a_draft_changed_while_saving() {
        let mut view = ScheduleView::new();
        view.edit(Draft::default());
        let pending = view.save_generation();
        view.key(ScheduleKey::Key(b"a".to_vec()));
        view.saved_if_generation(pending);
        assert!(view.save_generation().is_some());
        assert_eq!(view.draft.label, "a");
    }
    #[test]
    fn multiline_body_wraps_and_keeps_the_cursor_line_visible() {
        let mut view = ScheduleView::new();
        view.edit(Draft::default());
        view.field = 7;
        view.key(ScheduleKey::Paste("│one\ntwo\n日本語abc\nlast".into()));
        let rendered = view.frame(
            Size {
                columns: 10,
                rows: 5,
            },
            CursorMode::Cell,
        );
        assert!(rendered.contains("last│"), "{rendered:?}");
        view.cursor = 0;
        let rendered = view.frame(
            Size {
                columns: 10,
                rows: 5,
            },
            CursorMode::Cell,
        );
        assert!(rendered.contains("││"), "{rendered:?}");
        let rendered = view.frame(
            Size {
                columns: 10,
                rows: 12,
            },
            CursorMode::Cell,
        );
        assert!(rendered.contains("two"), "{rendered:?}");
        assert!(rendered.contains("日本語"), "{rendered:?}");
    }
    #[test]
    fn delete_confirmation_is_bound_to_selected_id() {
        let mut view = ScheduleView::new();
        let id = Uuid::from_u128(1);
        view.selected = Some(id);
        assert!(view.key(ScheduleKey::Key(b"\x1b[3~".to_vec())).is_none());
        assert!(
            matches!(view.key(ScheduleKey::Key(b"\x1b[3~".to_vec())), Some(Intent::Delete(found)) if found == id)
        );
    }
}

pub(super) mod data;
pub(super) mod worker;
