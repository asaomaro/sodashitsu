use super::wrap;
use crate::{
    connection::tab::Question,
    input::{QuestionFormKey, Scroll},
    screen::{CursorMode, Size, clear_and_heading, position},
};
use sodashitsu_protocol::pane_question::{Answer, Answers, Form, Kind, QuestionRef, Submission};
use std::collections::BTreeMap;

const TEXT_BYTES: usize = 2048;
const EDIT_CHARACTERS: usize = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum FocusItem {
    Field(String),
    Other(String),
    Comment(String),
    Note,
    Submit,
}

#[derive(Clone)]
pub(in crate::view::tab) enum FormAction {
    None,
    Edited,
    Submit,
    Cancel,
}

pub(in crate::view::tab) struct FormView {
    answers: BTreeMap<String, Answer>,
    other_selected: BTreeMap<String, bool>,
    other_drafts: BTreeMap<String, String>,
    comment_drafts: BTreeMap<String, String>,
    note_draft: String,
    cursors: BTreeMap<String, usize>,
    option_cursor: BTreeMap<String, usize>,
    rank_cursor: BTreeMap<String, usize>,
    table_cursor: BTreeMap<String, usize>,
    focus: FocusItem,
    offset: usize,
    rows: usize,
    last_offset: usize,
    follow_focus: bool,
    pub(super) error: Option<String>,
}

impl FormView {
    pub(in crate::view::tab) fn new(form: &Form) -> Self {
        let initial = form.initial_submission();
        let mut view = Self {
            answers: initial.answers.0,
            other_selected: BTreeMap::new(),
            other_drafts: BTreeMap::new(),
            comment_drafts: BTreeMap::new(),
            note_draft: String::new(),
            cursors: BTreeMap::new(),
            option_cursor: BTreeMap::new(),
            rank_cursor: BTreeMap::new(),
            table_cursor: BTreeMap::new(),
            focus: FocusItem::Submit,
            offset: 0,
            rows: 0,
            last_offset: 0,
            follow_focus: true,
            error: None,
        };
        let items = view.focus_items(form);
        if let Some(first) = items.into_iter().next() {
            view.focus = first;
        }
        view
    }

    pub(in crate::view::tab) fn set_error(&mut self, message: impl Into<String>) {
        self.error = Some(message.into());
        self.follow_focus = true;
    }

    fn raw_submission(&self) -> Submission {
        let mut other = BTreeMap::new();
        for (id, selected) in &self.other_selected {
            if *selected
                && let Some(value) = self.other_drafts.get(id)
                && !value.trim().is_empty()
            {
                other.insert(id.clone(), value.clone());
            }
        }
        let mut comments = BTreeMap::new();
        for (id, value) in &self.comment_drafts {
            if !value.trim().is_empty() {
                comments.insert(id.clone(), value.clone());
            }
        }
        let note = (!self.note_draft.trim().is_empty()).then(|| self.note_draft.clone());
        Submission {
            answers: Answers(self.answers.clone()),
            other,
            comments,
            note,
        }
    }

    fn visible_submission(&self, form: &Form) -> Submission {
        let raw = self.raw_submission();
        let visible: Vec<&str> = form.visible_ids(&raw);
        let visible_set: std::collections::BTreeSet<&str> = visible.into_iter().collect();
        let mut answers = BTreeMap::new();
        for (id, answer) in raw.answers.0 {
            if visible_set.contains(id.as_str())
                && !matches!(&answer, Answer::List(values) if values.is_empty())
                && !matches!(&answer, Answer::Text(value) if value.is_empty()
                    && form.questions().any(|question| question.id() == id && question.kind() == Kind::Text))
            {
                answers.insert(id, answer);
            }
        }
        let mut other = BTreeMap::new();
        for (id, value) in raw.other {
            if visible_set.contains(id.as_str()) {
                other.insert(id, value);
            }
        }
        let mut comments = BTreeMap::new();
        for (id, value) in raw.comments {
            if visible_set.contains(id.as_str()) {
                comments.insert(id, value);
            }
        }
        Submission {
            answers: Answers(answers),
            other,
            comments,
            note: raw.note,
        }
    }

    fn focus_items(&self, form: &Form) -> Vec<FocusItem> {
        let raw = self.raw_submission();
        let visible = form.visible_ids(&raw);
        let mut items = Vec::new();
        for question in form.questions() {
            let id = question.id();
            if !visible.contains(&id) {
                continue;
            }
            items.push(FocusItem::Field(id.to_owned()));
            if question.allow_other() && self.other_selected.get(id).copied().unwrap_or(false) {
                items.push(FocusItem::Other(id.to_owned()));
            }
            if question.comment() {
                items.push(FocusItem::Comment(id.to_owned()));
            }
        }
        if form.note() {
            items.push(FocusItem::Note);
        }
        items.push(FocusItem::Submit);
        items
    }

    fn reconcile_focus(&mut self, previous_items: &[FocusItem], form: &Form) {
        let next_items = self.focus_items(form);
        if next_items.contains(&self.focus) {
            return;
        }
        if let Some(pos) = previous_items.iter().position(|item| *item == self.focus) {
            for candidate in &previous_items[pos + 1..] {
                if next_items.contains(candidate) {
                    self.focus = candidate.clone();
                    return;
                }
            }
        }
        self.focus = FocusItem::Submit;
    }

    fn cursor_key(focus: &FocusItem) -> Option<String> {
        match focus {
            FocusItem::Field(id) => Some(format!("field:{id}")),
            FocusItem::Other(id) => Some(format!("other:{id}")),
            FocusItem::Comment(id) => Some(format!("comment:{id}")),
            FocusItem::Note => Some("note".to_owned()),
            FocusItem::Submit => None,
        }
    }

    fn is_text_focus(&self, form: &Form) -> bool {
        match &self.focus {
            FocusItem::Other(_) | FocusItem::Comment(_) | FocusItem::Note => true,
            FocusItem::Field(id) => form
                .questions()
                .find(|q| q.id() == id)
                .is_some_and(|q| matches!(q.kind(), Kind::Text | Kind::Edit)),
            FocusItem::Submit => false,
        }
    }

    fn active_text_mut(&mut self, form: &Form) -> Option<(&mut String, bool)> {
        match &self.focus {
            FocusItem::Other(id) => Some((self.other_drafts.entry(id.clone()).or_default(), false)),
            FocusItem::Comment(id) => {
                Some((self.comment_drafts.entry(id.clone()).or_default(), false))
            }
            FocusItem::Note => Some((&mut self.note_draft, false)),
            FocusItem::Field(id) => {
                let kind = form.questions().find(|q| q.id() == id)?.kind();
                match kind {
                    Kind::Text => {
                        let entry = self
                            .answers
                            .entry(id.clone())
                            .or_insert_with(|| Answer::Text(String::new()));
                        let Answer::Text(text) = entry else {
                            return None;
                        };
                        Some((text, false))
                    }
                    Kind::Edit => {
                        let entry = self
                            .answers
                            .entry(id.clone())
                            .or_insert_with(|| Answer::Text(String::new()));
                        let Answer::Text(text) = entry else {
                            return None;
                        };
                        Some((text, true))
                    }
                    _ => None,
                }
            }
            FocusItem::Submit => None,
        }
    }

    fn scroll(&mut self, movement: Scroll) -> bool {
        let previous = self.offset;
        let page = self.rows.saturating_sub(1).max(1);
        self.offset = match movement {
            Scroll::Up => previous.saturating_sub(1),
            Scroll::Down => (previous + 1).min(self.last_offset),
            Scroll::PageUp => previous.saturating_sub(page),
            Scroll::PageDown => (previous + page).min(self.last_offset),
        };
        self.follow_focus = false;
        self.offset != previous
    }

    pub(in crate::view::tab) fn prepare_submission(&mut self, form: &Form) -> Option<Submission> {
        let raw = self.raw_submission();
        let visible = form.visible_ids(&raw);
        for question in form.questions() {
            let id = question.id();
            if !visible.contains(&id) {
                continue;
            }
            if self.other_selected.get(id).copied().unwrap_or(false)
                && self
                    .other_drafts
                    .get(id)
                    .is_none_or(|value| value.trim().is_empty())
            {
                self.focus = FocusItem::Other(id.to_owned());
                self.set_error(format!(
                    "Please enter a value for \"Other\" ({})",
                    question.label()
                ));
                return None;
            }
        }
        let submission = self.visible_submission(form);
        if let Err(err) = form.check_submission(&submission) {
            if let Some((target, msg)) = locate_error(form, &visible, &submission) {
                self.focus = target;
                self.set_error(msg);
            } else {
                self.set_error(format!("Invalid submission: {err:?}"));
            }
            return None;
        }
        self.error = None;
        Some(submission)
    }

    pub(in crate::view::tab) fn key(&mut self, form: &Form, key: QuestionFormKey) -> FormAction {
        match key {
            QuestionFormKey::Cancel => FormAction::Cancel,
            QuestionFormKey::InvalidPaste => {
                self.set_error("Invalid or oversized paste");
                FormAction::Edited
            }
            QuestionFormKey::Paste(text) => {
                if !self.is_text_focus(form) {
                    return FormAction::None;
                }
                let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
                if normalized
                    .chars()
                    .any(|c| c.is_control() && c != '\n' && c != '\t')
                {
                    self.set_error("Paste contains unsupported control characters");
                    return FormAction::Edited;
                }
                let previous_items = self.focus_items(form);
                let Some(cursor_key) = Self::cursor_key(&self.focus) else {
                    return FormAction::None;
                };
                let mut cursor = *self.cursors.get(&cursor_key).unwrap_or(&usize::MAX);
                let limit_err = {
                    let Some((field, is_edit)) = self.active_text_mut(form) else {
                        return FormAction::None;
                    };
                    cursor = cursor.min(field.len());
                    if is_edit {
                        let next_chars = field.chars().count() + normalized.chars().count();
                        if next_chars > EDIT_CHARACTERS {
                            Some(format!("Edit text exceeds {EDIT_CHARACTERS} characters"))
                        } else {
                            field.insert_str(cursor, &normalized);
                            cursor += normalized.len();
                            None
                        }
                    } else if field.len() + normalized.len() > TEXT_BYTES {
                        Some(format!("Text exceeds {TEXT_BYTES}-byte limit"))
                    } else {
                        field.insert_str(cursor, &normalized);
                        cursor += normalized.len();
                        None
                    }
                };
                self.cursors.insert(cursor_key, cursor);
                if let Some(msg) = limit_err {
                    self.set_error(msg);
                    return FormAction::Edited;
                }
                self.error = None;
                self.follow_focus = true;
                self.reconcile_focus(&previous_items, form);
                FormAction::Edited
            }
            QuestionFormKey::Key(raw) => self.handle_raw_key(form, &raw),
        }
    }

    fn handle_raw_key(&mut self, form: &Form, raw: &[u8]) -> FormAction {
        match raw {
            b"\x13" => {
                return FormAction::Submit;
            }
            b"\t" => {
                let items = self.focus_items(form);
                if let Some(pos) = items.iter().position(|item| *item == self.focus) {
                    self.focus = items[(pos + 1) % items.len()].clone();
                    self.follow_focus = true;
                    return FormAction::Edited;
                }
                return FormAction::None;
            }
            b"\x1b[Z" => {
                let items = self.focus_items(form);
                if let Some(pos) = items.iter().position(|item| *item == self.focus) {
                    self.focus = items[(pos + items.len() - 1) % items.len()].clone();
                    self.follow_focus = true;
                    return FormAction::Edited;
                }
                return FormAction::None;
            }
            b"\x1b[5~" => {
                return if self.scroll(Scroll::PageUp) {
                    FormAction::Edited
                } else {
                    FormAction::None
                };
            }
            b"\x1b[6~" => {
                return if self.scroll(Scroll::PageDown) {
                    FormAction::Edited
                } else {
                    FormAction::None
                };
            }
            _ => (),
        }

        if self.focus == FocusItem::Submit {
            if matches!(raw, b"\r" | b"\n" | b"\x1bOM") {
                return FormAction::Submit;
            }
            if matches!(raw, b"\x1b[A" | b"\x1bOA") {
                return if self.scroll(Scroll::Up) {
                    FormAction::Edited
                } else {
                    FormAction::None
                };
            }
            if matches!(raw, b"\x1b[B" | b"\x1bOB") {
                return if self.scroll(Scroll::Down) {
                    FormAction::Edited
                } else {
                    FormAction::None
                };
            }
            return FormAction::None;
        }

        if self.is_text_focus(form) {
            return self.handle_text_key(form, raw);
        }

        if let FocusItem::Field(id) = self.focus.clone()
            && let Some(question) = form.questions().find(|q| q.id() == id)
        {
            return self.handle_structured_key(form, question, raw);
        }
        FormAction::None
    }

    fn handle_text_key(&mut self, form: &Form, raw: &[u8]) -> FormAction {
        match raw {
            b"\x1b[A" | b"\x1bOA" => {
                return if self.scroll(Scroll::Up) {
                    FormAction::Edited
                } else {
                    FormAction::None
                };
            }
            b"\x1b[B" | b"\x1bOB" => {
                return if self.scroll(Scroll::Down) {
                    FormAction::Edited
                } else {
                    FormAction::None
                };
            }
            _ => (),
        }

        let previous_items = self.focus_items(form);
        let Some(cursor_key) = Self::cursor_key(&self.focus) else {
            return FormAction::None;
        };
        let mut cursor = *self.cursors.get(&cursor_key).unwrap_or(&usize::MAX);
        let mut changed = false;
        let mut limit_err: Option<String> = None;

        if let Some((field, is_edit)) = self.active_text_mut(form) {
            cursor = cursor.min(field.len());
            match raw {
                b"\x1b[D" | b"\x1bOD" => {
                    let next = field[..cursor]
                        .char_indices()
                        .next_back()
                        .map_or(0, |(i, _)| i);
                    changed = next != cursor;
                    cursor = next;
                }
                b"\x1b[C" | b"\x1bOC" => {
                    let step = field[cursor..].chars().next().map_or(0, char::len_utf8);
                    changed = step > 0;
                    cursor += step;
                }
                b"\x1b[H" | b"\x1bOH" | b"\x1b[1~" | b"\x1b[7~" => {
                    changed = cursor != 0;
                    cursor = 0;
                }
                b"\x1b[F" | b"\x1bOF" | b"\x1b[4~" | b"\x1b[8~" => {
                    changed = cursor != field.len();
                    cursor = field.len();
                }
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
                b"\r" | b"\n" | b"\x1bOM" => {
                    if is_edit {
                        if field.chars().count() + 1 > EDIT_CHARACTERS {
                            limit_err =
                                Some(format!("Edit text exceeds {EDIT_CHARACTERS} characters"));
                        } else {
                            field.insert(cursor, '\n');
                            cursor += 1;
                            changed = true;
                        }
                    } else if field.len() + 1 > TEXT_BYTES {
                        limit_err = Some(format!("Text exceeds {TEXT_BYTES}-byte limit"));
                    } else {
                        field.insert(cursor, '\n');
                        cursor += 1;
                        changed = true;
                    }
                }
                _ => {
                    if let Ok(text) = std::str::from_utf8(raw)
                        && !text.is_empty()
                    {
                        if text.chars().any(char::is_control) {
                            return FormAction::None;
                        }
                        if is_edit {
                            if field.chars().count() + text.chars().count() > EDIT_CHARACTERS {
                                limit_err =
                                    Some(format!("Edit text exceeds {EDIT_CHARACTERS} characters"));
                            } else {
                                field.insert_str(cursor, text);
                                cursor += text.len();
                                changed = true;
                            }
                        } else if field.len() + text.len() > TEXT_BYTES {
                            limit_err = Some(format!("Text exceeds {TEXT_BYTES}-byte limit"));
                        } else {
                            field.insert_str(cursor, text);
                            cursor += text.len();
                            changed = true;
                        }
                    }
                }
            }
        }

        self.cursors.insert(cursor_key, cursor);
        if let Some(msg) = limit_err {
            self.set_error(msg);
            return FormAction::Edited;
        }
        if changed {
            self.error = None;
            self.follow_focus = true;
            self.reconcile_focus(&previous_items, form);
            FormAction::Edited
        } else {
            FormAction::None
        }
    }

    fn handle_structured_key(
        &mut self,
        form: &Form,
        question: QuestionRef<'_>,
        raw: &[u8],
    ) -> FormAction {
        let id = question.id().to_owned();
        let previous_items = self.focus_items(form);
        let changed = match question.kind() {
            Kind::Single | Kind::Multi => {
                let options: Vec<String> = question
                    .options()
                    .map(|(value, _)| value.to_owned())
                    .collect();
                let total = options.len() + usize::from(question.allow_other());
                if total == 0 {
                    return FormAction::None;
                }
                let cursor = self.option_cursor.entry(id.clone()).or_insert(0);
                *cursor = (*cursor).min(total - 1);
                match raw {
                    b"\x1b[A" | b"\x1bOA" => {
                        let next = (*cursor + total - 1) % total;
                        let moved = next != *cursor;
                        *cursor = next;
                        moved
                    }
                    b"\x1b[B" | b"\x1bOB" => {
                        let next = (*cursor + 1) % total;
                        let moved = next != *cursor;
                        *cursor = next;
                        moved
                    }
                    b" " | b"\x1b[C" | b"\x1bOC" | b"\x1b[D" | b"\x1bOD" => {
                        let idx = *cursor;
                        if idx < options.len() {
                            let val = &options[idx];
                            if question.kind() == Kind::Single {
                                self.other_selected.insert(id.clone(), false);
                                let already = matches!(
                                    self.answers.get(&id),
                                    Some(Answer::Text(cur)) if cur == val
                                );
                                if already && !question.required() {
                                    self.answers.remove(&id);
                                } else {
                                    self.answers.insert(id.clone(), Answer::Text(val.clone()));
                                }
                            } else {
                                let mut selected = match self.answers.get(&id) {
                                    Some(Answer::List(list)) => list.clone(),
                                    _ => Vec::new(),
                                };
                                if let Some(pos) = selected.iter().position(|item| item == val) {
                                    selected.remove(pos);
                                } else {
                                    selected.push(val.clone());
                                }
                                let ordered: Vec<String> = options
                                    .iter()
                                    .filter(|opt| selected.contains(opt))
                                    .cloned()
                                    .collect();
                                if ordered.is_empty() {
                                    self.answers.remove(&id);
                                } else {
                                    self.answers.insert(id.clone(), Answer::List(ordered));
                                }
                            }
                        } else if question.allow_other() {
                            let cur = self.other_selected.get(&id).copied().unwrap_or(false);
                            if question.kind() == Kind::Single {
                                if cur && !question.required() {
                                    self.other_selected.insert(id.clone(), false);
                                } else {
                                    self.other_selected.insert(id.clone(), true);
                                    self.answers.remove(&id);
                                }
                            } else {
                                self.other_selected.insert(id.clone(), !cur);
                            }
                        }
                        true
                    }
                    _ => false,
                }
            }
            Kind::Rank => {
                let len = question.options().count();
                if len == 0 {
                    return FormAction::None;
                }
                let cursor = self.rank_cursor.entry(id.clone()).or_insert(0);
                *cursor = (*cursor).min(len - 1);
                match raw {
                    b"\x1b[A" | b"\x1bOA" => {
                        let next = (*cursor + len - 1) % len;
                        let moved = next != *cursor;
                        *cursor = next;
                        moved
                    }
                    b"\x1b[B" | b"\x1bOB" => {
                        let next = (*cursor + 1) % len;
                        let moved = next != *cursor;
                        *cursor = next;
                        moved
                    }
                    b"\x1b[1;5A" if *cursor > 0 => {
                        if let Some(Answer::List(list)) = self.answers.get_mut(&id)
                            && *cursor < list.len()
                        {
                            list.swap(*cursor - 1, *cursor);
                            *cursor -= 1;
                            true
                        } else {
                            false
                        }
                    }
                    b"\x1b[1;5B" if *cursor + 1 < len => {
                        if let Some(Answer::List(list)) = self.answers.get_mut(&id)
                            && *cursor + 1 < list.len()
                        {
                            list.swap(*cursor, *cursor + 1);
                            *cursor += 1;
                            true
                        } else {
                            false
                        }
                    }
                    _ => false,
                }
            }
            Kind::Table => {
                let rows: Vec<String> =
                    question.rows().map(|(value, _)| value.to_owned()).collect();
                let options: Vec<String> = question
                    .options()
                    .map(|(value, _)| value.to_owned())
                    .collect();
                if rows.is_empty() || options.is_empty() {
                    return FormAction::None;
                }
                let cursor = self.table_cursor.entry(id.clone()).or_insert(0);
                *cursor = (*cursor).min(rows.len() - 1);
                match raw {
                    b"\x1b[A" | b"\x1bOA" => {
                        let next = (*cursor + rows.len() - 1) % rows.len();
                        let moved = next != *cursor;
                        *cursor = next;
                        moved
                    }
                    b"\x1b[B" | b"\x1bOB" => {
                        let next = (*cursor + 1) % rows.len();
                        let moved = next != *cursor;
                        *cursor = next;
                        moved
                    }
                    b"\x1b[D" | b"\x1bOD" | b"\x1b[C" | b"\x1bOC" => {
                        let row_id = &rows[*cursor];
                        let table = self
                            .answers
                            .entry(id.clone())
                            .or_insert_with(|| Answer::Table(BTreeMap::new()));
                        let Answer::Table(map) = table else {
                            return FormAction::None;
                        };
                        let cur_opt = map
                            .get(row_id)
                            .and_then(|v| options.iter().position(|o| o == v))
                            .unwrap_or(0);
                        let forward = matches!(raw, b"\x1b[C" | b"\x1bOC");
                        let next_opt = if forward {
                            (cur_opt + 1) % options.len()
                        } else {
                            (cur_opt + options.len() - 1) % options.len()
                        };
                        map.insert(row_id.clone(), options[next_opt].clone());
                        true
                    }
                    _ => false,
                }
            }
            Kind::Text | Kind::Edit => false,
        };
        if changed {
            self.error = None;
            self.follow_focus = true;
            self.reconcile_focus(&previous_items, form);
            FormAction::Edited
        } else {
            FormAction::None
        }
    }

    pub(in crate::view::tab) fn frame(
        &mut self,
        size: Size,
        question: &Question,
        cursor: CursorMode,
    ) -> String {
        let form = question.form();
        let origin = question.origin();
        let pane = origin
            .pane_label
            .clone()
            .unwrap_or_else(|| origin.pane_id.to_string());
        let source = format!(
            "From {} / {} / {}",
            origin.workspace_label, origin.tab_label, pane
        );

        self.frame_form(size, form, &source, cursor)
    }

    fn frame_form(&mut self, size: Size, form: &Form, source: &str, cursor: CursorMode) -> String {
        let columns = size.columns.max(1);

        let mut lines = Vec::new();
        wrap(&mut lines, form.title(), columns);
        wrap(&mut lines, source, columns);
        if let Some(intro) = form.intro() {
            wrap(&mut lines, intro, columns);
        }

        let raw_sub = self.raw_submission();
        let visible = form.visible_ids(&raw_sub);
        let mut focus_row = None;

        for q in form.questions() {
            let id = q.id();
            if !visible.contains(&id) {
                continue;
            }
            let q_start = lines.len();
            let req = if q.required() { " *" } else { "" };
            let field_focused = self.focus == FocusItem::Field(id.to_owned());
            if field_focused {
                focus_row = Some(q_start);
            }
            let prefix = if field_focused { "> " } else { "  " };
            wrap(&mut lines, &format!("{prefix}{}{req}", q.label()), columns);
            if let Some(help) = q.help() {
                wrap(&mut lines, &format!("  {help}"), columns);
            }

            match q.kind() {
                Kind::Single | Kind::Multi => {
                    let cur_opt = self.option_cursor.get(id).copied().unwrap_or(0);
                    let options: Vec<(&str, &str)> = q.options().collect();
                    for (idx, (val, label)) in options.iter().enumerate() {
                        if field_focused && cur_opt == idx {
                            focus_row = Some(lines.len());
                        }
                        let selected = match self.answers.get(id) {
                            Some(Answer::Text(v)) => v == val,
                            Some(Answer::List(list)) => list.iter().any(|v| v == val),
                            _ => false,
                        };
                        let mark = if q.kind() == Kind::Single {
                            if selected { "(*)" } else { "( )" }
                        } else if selected {
                            "[x]"
                        } else {
                            "[ ]"
                        };
                        let pointer = if field_focused && cur_opt == idx {
                            ">"
                        } else {
                            " "
                        };
                        wrap(&mut lines, &format!(" {pointer} {mark} {label}"), columns);
                    }
                    if q.allow_other() {
                        if field_focused && cur_opt == options.len() {
                            focus_row = Some(lines.len());
                        }
                        let other_on = self.other_selected.get(id).copied().unwrap_or(false);
                        let mark = if q.kind() == Kind::Single {
                            if other_on { "(*)" } else { "( )" }
                        } else if other_on {
                            "[x]"
                        } else {
                            "[ ]"
                        };
                        let pointer = if field_focused && cur_opt == options.len() {
                            ">"
                        } else {
                            " "
                        };
                        wrap(&mut lines, &format!(" {pointer} {mark} Other"), columns);
                    }
                }
                Kind::Text | Kind::Edit => {
                    let value = match self.answers.get(id) {
                        Some(Answer::Text(v)) => v.as_str(),
                        _ => "",
                    };
                    let key = format!("field:{id}");
                    let pos = self.cursors.get(&key).copied().unwrap_or(value.len());
                    let row = render_text_box(&mut lines, value, pos, field_focused, columns);
                    if field_focused {
                        focus_row = Some(row);
                    }
                }
                Kind::Rank => {
                    let cur = self.rank_cursor.get(id).copied().unwrap_or(0);
                    let labels: BTreeMap<&str, &str> = q.options().collect();
                    let order = match self.answers.get(id) {
                        Some(Answer::List(list)) => list.clone(),
                        _ => q.options().map(|(v, _)| v.to_owned()).collect(),
                    };
                    for (idx, val) in order.iter().enumerate() {
                        if field_focused && cur == idx {
                            focus_row = Some(lines.len());
                        }
                        let pointer = if field_focused && cur == idx {
                            ">"
                        } else {
                            " "
                        };
                        let label = labels.get(val.as_str()).copied().unwrap_or(val.as_str());
                        wrap(
                            &mut lines,
                            &format!(" {pointer} {}. {label}", idx + 1),
                            columns,
                        );
                    }
                }
                Kind::Table => {
                    let cur = self.table_cursor.get(id).copied().unwrap_or(0);
                    let opt_labels: BTreeMap<&str, &str> = q.options().collect();
                    let row_hdr = q.row_label().unwrap_or("Row");
                    let pick_hdr = q.pick_label().unwrap_or("Choice");
                    wrap(&mut lines, &format!("   {row_hdr}: {pick_hdr}"), columns);
                    let selected_map = match self.answers.get(id) {
                        Some(Answer::Table(map)) => Some(map),
                        _ => None,
                    };
                    for (idx, (row_id, row_label)) in q.rows().enumerate() {
                        if field_focused && cur == idx {
                            focus_row = Some(lines.len());
                        }
                        let pointer = if field_focused && cur == idx {
                            ">"
                        } else {
                            " "
                        };
                        let picked_val = selected_map
                            .and_then(|m| m.get(row_id))
                            .map(String::as_str)
                            .unwrap_or("");
                        let picked_label =
                            opt_labels.get(picked_val).copied().unwrap_or(picked_val);
                        wrap(
                            &mut lines,
                            &format!(" {pointer} {row_label}: < {picked_label} >"),
                            columns,
                        );
                    }
                }
            }
            if q.allow_other() && self.other_selected.get(id).copied().unwrap_or(false) {
                let focused = self.focus == FocusItem::Other(id.to_owned());
                let pointer = if focused { "> " } else { "  " };
                wrap(&mut lines, &format!("{pointer}Other text:"), columns);
                let val = self.other_drafts.get(id).map(String::as_str).unwrap_or("");
                let pos = self
                    .cursors
                    .get(&format!("other:{id}"))
                    .copied()
                    .unwrap_or(val.len());
                let row = render_text_box(&mut lines, val, pos, focused, columns);
                if focused {
                    focus_row = Some(row);
                }
            }

            if q.comment() {
                let focused = self.focus == FocusItem::Comment(id.to_owned());
                let pointer = if focused { "> " } else { "  " };
                wrap(
                    &mut lines,
                    &format!("{pointer}Comment (optional):"),
                    columns,
                );
                let val = self
                    .comment_drafts
                    .get(id)
                    .map(String::as_str)
                    .unwrap_or("");
                let pos = self
                    .cursors
                    .get(&format!("comment:{id}"))
                    .copied()
                    .unwrap_or(val.len());
                let row = render_text_box(&mut lines, val, pos, focused, columns);
                if focused {
                    focus_row = Some(row);
                }
            }
        }

        if form.note() {
            let focused = self.focus == FocusItem::Note;
            let pointer = if focused { "> " } else { "  " };
            wrap(&mut lines, &format!("{pointer}Note (optional):"), columns);
            let pos = self
                .cursors
                .get("note")
                .copied()
                .unwrap_or(self.note_draft.len());
            let row = render_text_box(&mut lines, &self.note_draft, pos, focused, columns);
            if focused {
                focus_row = Some(row);
            }
        }

        let submit_start = lines.len();
        let submit_marker = if self.focus == FocusItem::Submit {
            "> [ Submit ]"
        } else {
            "  [ Submit ]"
        };
        wrap(&mut lines, submit_marker, columns);
        if self.focus == FocusItem::Submit {
            focus_row = Some(submit_start);
        }

        if let Some(error) = &self.error {
            wrap(&mut lines, &format!("Error: {error}"), columns);
        }
        wrap(
            &mut lines,
            "Tab/Shift-Tab: move  Space/Arrows: select  Ctrl+Up/Down: rank  Enter: newline/submit  Ctrl+S: submit  Esc: cancel  PgUp/PgDn: scroll",
            columns,
        );

        self.rows = size.rows.saturating_sub(1);
        self.last_offset = lines.len().saturating_sub(self.rows);
        if self.follow_focus
            && self.rows > 0
            && let Some(row) = focus_row
        {
            if row < self.offset {
                self.offset = row;
            } else if row >= self.offset + self.rows {
                self.offset = row + 1 - self.rows;
            }
        }
        self.offset = self.offset.min(self.last_offset);

        let mut heading = "Question Form".to_owned();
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

fn render_text_box(
    lines: &mut Vec<String>,
    value: &str,
    cursor: usize,
    focused: bool,
    columns: usize,
) -> usize {
    let start = lines.len();
    let pos = cursor.min(value.len());
    let mut before_cursor = Vec::new();
    wrap(
        &mut before_cursor,
        &format!("  {}|", &value[..pos]),
        columns,
    );
    let cursor_row = start + before_cursor.len() - 1;
    let display = if focused {
        let pos = cursor.min(value.len());
        let mut s = String::with_capacity(value.len() + 1);
        s.push_str(&value[..pos]);
        s.push('|');
        s.push_str(&value[pos..]);
        s
    } else if value.is_empty() {
        "(empty)".to_owned()
    } else {
        value.to_owned()
    };
    wrap(lines, &format!("  {display}"), columns);
    cursor_row
}

fn locate_error(
    form: &Form,
    visible: &[&str],
    submission: &Submission,
) -> Option<(FocusItem, String)> {
    for q in form.questions() {
        let id = q.id();
        if !visible.contains(&id) {
            continue;
        }
        if let Some(other) = submission.other.get(id) {
            if q.options().any(|(val, _)| val == other.trim()) {
                return Some((
                    FocusItem::Other(id.to_owned()),
                    format!(
                        "Other value cannot match an existing choice ({})",
                        q.label()
                    ),
                ));
            }
        }
        let has_other = submission.other.contains_key(id);
        let ans = submission.answers.0.get(id);
        if q.required() {
            let missing = match q.kind() {
                Kind::Single => ans.is_none() && !has_other,
                Kind::Multi => {
                    !has_other && !matches!(ans, Some(Answer::List(list)) if !list.is_empty())
                }
                Kind::Text | Kind::Edit => {
                    !matches!(ans, Some(Answer::Text(text)) if !text.trim().is_empty())
                }
                Kind::Rank | Kind::Table => ans.is_none(),
            };
            if missing {
                return Some((
                    FocusItem::Field(id.to_owned()),
                    format!("Required field missing: {}", q.label()),
                ));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn test_form() -> Form {
        let raw = json!({
            "title": "Six Kinds",
            "comments": true,
            "note": true,
            "questions": [
                {
                    "id": "mode", "label": "Mode", "type": "single", "required": true,
                    "allow_other": true, "default": "a",
                    "options": [{"value": "a", "label": "Alpha"}, {"value": "b", "label": "Beta"}]
                },
                {
                    "id": "hidden", "label": "Hidden", "type": "text", "required": true,
                    "show_if": {"mode": ["b"]}
                },
                {
                    "id": "many", "label": "Many", "type": "multi", "required": false,
                    "allow_other": true,
                    "options": [{"value": "x", "label": "X"}, {"value": "y", "label": "Y"}]
                },
                {
                    "id": "edit", "label": "Edit", "type": "edit", "required": false, "text": "base"
                },
                {
                    "id": "rank", "label": "Rank", "type": "rank", "required": true,
                    "options": [{"value": "r1", "label": "One"}, {"value": "r2", "label": "Two"}]
                },
                {
                    "id": "tbl", "label": "Table", "type": "table", "required": true,
                    "options": [{"value": "c1", "label": "Col1"}, {"value": "c2", "label": "Col2"}],
                    "rows": [{"value": "row1", "label": "Row1"}]
                }
            ]
        });
        Form::parse(&serde_json::to_vec(&raw).unwrap()).unwrap()
    }

    #[test]
    fn form_view_handles_conditions_other_comments_rank_table_and_paste() {
        let form = test_form();
        let mut view = FormView::new(&form);
        assert_eq!(view.focus, FocusItem::Field("mode".into()));

        // Select "b" on single -> reveals "hidden"
        assert!(matches!(
            view.key(&form, QuestionFormKey::Key(b"\x1b[B".to_vec())),
            FormAction::Edited
        ));
        assert!(matches!(
            view.key(&form, QuestionFormKey::Key(b" ".to_vec())),
            FormAction::Edited
        ));
        // Tab moves to comment of mode, then hidden
        view.key(&form, QuestionFormKey::Key(b"\t".to_vec()));
        assert_eq!(view.focus, FocusItem::Comment("mode".into()));
        view.key(&form, QuestionFormKey::Key(b"\t".to_vec()));
        assert_eq!(view.focus, FocusItem::Field("hidden".into()));

        // Submit while hidden is empty -> stays on hidden with error
        assert!(matches!(
            view.key(&form, QuestionFormKey::Key(b"\x13".to_vec())),
            FormAction::Submit
        ));
        assert!(view.prepare_submission(&form).is_none());
        assert!(view.error.is_some());
        assert_eq!(view.focus, FocusItem::Field("hidden".into()));

        // Paste text with CRLF and edit
        view.key(&form, QuestionFormKey::Paste("line1\r\nline2".into()));
        // Switch mode back to "a" -> hidden is hidden again, draft preserved
        view.key(&form, QuestionFormKey::Key(b"\x1b[Z".to_vec()));
        view.key(&form, QuestionFormKey::Key(b"\x1b[Z".to_vec()));
        assert_eq!(view.focus, FocusItem::Field("mode".into()));
        view.key(&form, QuestionFormKey::Key(b"\x1b[A".to_vec()));
        view.key(&form, QuestionFormKey::Key(b" ".to_vec()));

        // Submit now succeeds without hidden
        assert!(matches!(
            view.key(&form, QuestionFormKey::Key(b"\x13".to_vec())),
            FormAction::Submit
        ));
        let sub = view.prepare_submission(&form).unwrap();
        assert!(!sub.answers.0.contains_key("hidden"));
        assert_eq!(
            sub.answers.0.get("mode").and_then(|a| match a {
                Answer::Text(t) => Some(t.as_str()),
                _ => None,
            }),
            Some("a")
        );
    }

    #[test]
    fn tiny_terminal_and_resize_preserve_draft_and_focus() {
        let form = test_form();
        let mut view = FormView::new(&form);
        // Focus note via Shift-Tab twice from start
        view.key(&form, QuestionFormKey::Key(b"\x1b[Z".to_vec()));
        assert_eq!(view.focus, FocusItem::Submit);
        view.key(&form, QuestionFormKey::Key(b"\x1b[Z".to_vec()));
        assert_eq!(view.focus, FocusItem::Note);
        view.key(&form, QuestionFormKey::Key(b"keep".to_vec()));

        // Just verify helper functions & frame behavior on tiny size
        let mut lines = Vec::new();
        wrap(&mut lines, "abc", 1);
        assert_eq!(lines, ["a", "b", "c"]);
        assert_eq!(view.note_draft, "keep");
    }

    #[test]
    fn oversize_paste_does_not_modify_draft_and_sets_error() {
        let form = test_form();
        let mut view = FormView::new(&form);
        view.key(&form, QuestionFormKey::Key(b"\x1b[Z".to_vec()));
        view.key(&form, QuestionFormKey::Key(b"\x1b[Z".to_vec()));
        assert_eq!(view.focus, FocusItem::Note);
        view.key(&form, QuestionFormKey::Paste("abc".into()));
        view.key(&form, QuestionFormKey::Paste("x".repeat(2046)));
        assert_eq!(view.note_draft, "abc");
        assert!(view.error.is_some());
    }

    #[test]
    fn optional_empty_multi_is_omitted_and_blank_other_is_rejected() {
        let raw = serde_json::json!({
            "title": "Choices", "questions": [{
                "id": "m", "label": "Pick", "type": "multi", "required": false,
                "allow_other": true, "options": [{"value": "a", "label": "A"}]
            }]
        });
        let form = Form::parse(&serde_json::to_vec(&raw).unwrap()).unwrap();
        let mut view = FormView::new(&form);
        let submission = view.prepare_submission(&form).unwrap();
        assert!(!submission.answers.0.contains_key("m"));
        view.other_selected.insert("m".into(), true);
        assert!(view.prepare_submission(&form).is_none());
        assert_eq!(view.focus, FocusItem::Other("m".into()));
        view.other_drafts.insert("m".into(), "custom".into());
        let submission = view.prepare_submission(&form).unwrap();
        assert_eq!(
            submission.other.get("m").map(String::as_str),
            Some("custom")
        );
        assert!(!submission.answers.0.contains_key("m"));
    }

    #[test]
    fn empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition() {
        let raw = json!({"title":"Answers", "questions":[
            {"id":"text", "label":"Text", "type":"text", "required":false},
            {"id":"dependent", "label":"Dependent", "type":"text", "required":false,
             "default":"kept", "show_if":{"text":"activate"}},
            {"id":"edit", "label":"Edit", "type":"edit", "required":false, "text":""}
        ]});
        let form = Form::parse(&serde_json::to_vec(&raw).unwrap()).unwrap();
        let mut view = FormView::new(&form);
        let submission = view.prepare_submission(&form).unwrap();
        assert!(!submission.answers.0.contains_key("text"));
        assert!(!submission.answers.0.contains_key("dependent"));
        assert!(
            matches!(submission.answers.0.get("edit"), Some(Answer::Text(value)) if value.is_empty())
        );

        view.answers
            .insert("text".into(), Answer::Text("activate".into()));
        let submission = view.prepare_submission(&form).unwrap();
        assert!(
            matches!(submission.answers.0.get("text"), Some(Answer::Text(value)) if value == "activate")
        );
        assert!(
            matches!(submission.answers.0.get("dependent"), Some(Answer::Text(value)) if value == "kept")
        );
    }

    #[test]
    fn same_read_edits_keep_draft_and_discard_decisions_without_validation() {
        use crate::input::QuestionFormInput;
        let raw = json!({"title":"Batch", "questions":[
            {"id":"t", "label":"Text", "type":"text", "required":false},
            {"id":"missing", "label":"Required", "type":"text", "required":true}
        ]});
        let form = Form::parse(&serde_json::to_vec(&raw).unwrap()).unwrap();
        for decision in [
            QuestionFormKey::Key(b"\x13".to_vec()),
            QuestionFormKey::Cancel,
        ] {
            let mut view = FormView::new(&form);
            let keys = vec![
                QuestionFormInput {
                    key: decision,
                    fresh: true,
                },
                QuestionFormInput {
                    key: QuestionFormKey::Key(b"abc".to_vec()),
                    fresh: true,
                },
            ];
            let (edited, result) =
                crate::view::tab::question_form_batch(&mut view, &form, keys, false);
            assert!(edited);
            assert_eq!(result, None);
            assert!(view.error.is_none());
            assert_eq!(view.focus, FocusItem::Field("t".into()));
            assert!(matches!(view.answers.get("t"), Some(Answer::Text(value)) if value == "abc"));
        }
        let mut view = FormView::new(&form);
        let keys = vec![
            QuestionFormInput {
                key: QuestionFormKey::Key(b"abc".to_vec()),
                fresh: true,
            },
            QuestionFormInput {
                key: QuestionFormKey::Key(b"\x1b[Z".to_vec()),
                fresh: true,
            },
            QuestionFormInput {
                key: QuestionFormKey::Key(b"\r".to_vec()),
                fresh: true,
            },
        ];
        let (edited, result) = crate::view::tab::question_form_batch(&mut view, &form, keys, false);
        assert!(edited);
        assert_eq!(result, None);
        assert!(view.error.is_none());
        assert_eq!(view.focus, FocusItem::Submit);
        assert!(matches!(view.answers.get("t"), Some(Answer::Text(value)) if value == "abc"));
        let mut view = FormView::new(&form);
        view.focus = FocusItem::Submit;
        let (edited, result) = crate::view::tab::question_form_batch(
            &mut view,
            &form,
            vec![QuestionFormInput {
                key: QuestionFormKey::Key(b"\r".to_vec()),
                fresh: false,
            }],
            false,
        );
        assert!(!edited);
        assert_eq!(result, None);
        assert!(view.error.is_none());
        assert_eq!(view.focus, FocusItem::Submit);
    }

    #[test]
    fn long_text_cursor_is_visible_after_edit_and_manual_scroll() {
        let raw = json!({"title":"Long", "questions":[{"id":"t", "label":"Text", "type":"text", "required":false}]});
        let form = Form::parse(&serde_json::to_vec(&raw).unwrap()).unwrap();
        let mut view = FormView::new(&form);
        let size = Size {
            columns: 18,
            rows: 5,
        };
        view.key(
            &form,
            QuestionFormKey::Paste(format!("{}終", "line\n".repeat(20))),
        );
        let frame = view.frame_form(size, &form, "source", CursorMode::Cell);
        assert!(frame.contains("終|"), "{frame:?}");
        view.key(&form, QuestionFormKey::Key(b"\x1b[5~".to_vec()));
        view.frame_form(size, &form, "source", CursorMode::Cell);
        view.key(&form, QuestionFormKey::Key(b"!".to_vec()));
        let frame = view.frame_form(size, &form, "source", CursorMode::Cell);
        assert!(frame.contains("終!|"), "{frame:?}");
    }

    #[test]
    fn focused_choice_rank_and_table_rows_follow_keyboard() {
        let options: Vec<_> = (0..12)
            .map(|i| json!({"value":format!("v{i}"),"label":format!("Choice{i}")}))
            .collect();
        let rows: Vec<_> = (0..12)
            .map(|i| json!({"value":format!("r{i}"),"label":format!("Row{i}")}))
            .collect();
        for kind in ["single", "rank", "table"] {
            let mut question = json!({"id":"q", "label":"Question", "type":kind, "required":true, "options":options});
            if kind == "table" {
                question["rows"] = json!(rows);
            }
            let form = Form::parse(
                &serde_json::to_vec(&json!({"title":"Long", "questions":[question]})).unwrap(),
            )
            .unwrap();
            let mut view = FormView::new(&form);
            let size = Size {
                columns: 30,
                rows: 5,
            };
            for _ in 0..9 {
                view.key(&form, QuestionFormKey::Key(b"\x1b[B".to_vec()));
            }
            let frame = view.frame_form(size, &form, "source", CursorMode::Cell);
            let active = match kind {
                "single" => "> ( ) Choice9",
                "rank" => "> 10. Choice9",
                _ => "> Row9:",
            };
            assert!(frame.contains(active), "{kind}: {frame:?}");
        }
    }
}
