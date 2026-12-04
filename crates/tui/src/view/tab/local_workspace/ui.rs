//! Pure local workspace screen state and keyboard reducer; no transport or authority.
use super::Draft;
use crate::input::LocalWorkspaceKey;
use sodashitsu_workspace_files as f;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Project,
    List,
    Search,
    PathInput,
    QueryInput,
    ProjectInput,
    Viewer,
    Editor,
    Records,
    Confirm,
    Invalid,
}
#[derive(Clone, Debug)]
enum Confirm {
    Project(Option<String>),
    Discard,
    Quit,
    Forget,
    DiscardRecord,
}
#[derive(Clone, Debug)]
struct Row {
    path: f::FilePath,
    directory: bool,
    line: Option<u32>,
    label: String,
}
pub(super) enum Intent {
    Close,
    Quit,
    ProjectSet(Option<String>),
    List(f::RelativePath),
    Search(f::RelativePath, f::Query, f::SearchMode, bool),
    Read(f::FilePath, Option<u32>),
    Save,
    Status(usize),
    Forget(usize),
    Discard,
    DiscardRecord,
    Records,
    CancelRead,
}
pub(super) struct Step {
    pub intent: Option<Intent>,
    pub boundary: bool,
}
impl Step {
    fn none() -> Self {
        Self {
            intent: None,
            boundary: false,
        }
    }
    fn transition(intent: Option<Intent>) -> Self {
        Self {
            intent,
            boundary: true,
        }
    }
}
pub(super) struct Ui {
    pub page: Page,
    stable: Page,
    records_return: Page,
    viewer_return: Page,
    project_return: Option<Page>,
    confirm_return: Page,
    confirm: Option<Confirm>,
    approve: bool,
    project: Option<String>,
    path: f::RelativePath,
    rows: Vec<Row>,
    pub selected: usize,
    pub scroll: (usize, usize),
    input: String,
    search_mode: f::SearchMode,
    case_sensitive: bool,
    pub notice: String,
    pub loading: bool,
    record_count: usize,
    record_rows: Vec<String>,
}
impl Ui {
    pub fn new(project: Option<String>) -> Self {
        let page = if project.is_some() {
            Page::List
        } else {
            Page::Project
        };
        Self {
            page,
            stable: page,
            records_return: page,
            viewer_return: page,
            project_return: None,
            confirm_return: page,
            confirm: None,
            approve: false,
            project,
            path: f::RelativePath::parse("").unwrap(),
            rows: Vec::new(),
            selected: 0,
            scroll: (0, 0),
            input: String::new(),
            search_mode: f::SearchMode::Name,
            case_sensitive: false,
            notice: String::new(),
            loading: false,
            record_count: 0,
            record_rows: Vec::new(),
        }
    }
    pub fn project(&self) -> Option<&str> {
        self.project.as_deref()
    }
    pub fn path(&self) -> &f::RelativePath {
        &self.path
    }
    pub fn set_project(&mut self, project: Option<String>) {
        self.project = project;
        if self.page == Page::Invalid && self.project.is_none() {
            self.show(Page::Project);
        }
    }
    pub fn set_record_rows(&mut self, rows: Vec<String>) {
        self.record_rows = rows.into_iter().take(2).collect();
        self.record_count = self.record_rows.len();
        if self.page == Page::Records {
            self.selected = self.selected.min(self.record_count.saturating_sub(1));
        }
    }
    fn show(&mut self, page: Page) {
        self.page = page;
        self.stable = page;
        self.selected = 0;
        self.scroll = (0, 0);
        self.loading = false;
    }
    pub fn set_list(&mut self, reply: &f::ListReply) {
        self.path = reply.path().clone();
        self.rows = reply
            .entries()
            .iter()
            .filter_map(|entry| {
                let name = entry.name().as_str();
                let path = if self.path.is_root() {
                    name.to_owned()
                } else {
                    format!("{}/{}", self.path.as_str(), name)
                };
                Some(Row {
                    path: f::FilePath::parse(&path).ok()?,
                    directory: *entry.kind() == f::EntryKind::Directory,
                    line: None,
                    label: format!(
                        "{}{}",
                        name,
                        if *entry.kind() == f::EntryKind::Directory {
                            "/"
                        } else {
                            ""
                        }
                    ),
                })
            })
            .collect();
        self.notice = format!(
            "{} entries{}; skipped {}",
            self.rows.len(),
            if *reply.limited() { " (limited)" } else { "" },
            reply.skipped()
        );
        self.show(Page::List);
    }
    pub fn set_search(&mut self, reply: &f::SearchReply) {
        self.rows = reply
            .matches()
            .iter()
            .map(|hit| Row {
                path: hit.path().clone(),
                directory: false,
                line: *hit.line(),
                label: match (hit.line(), hit.snippet()) {
                    (Some(line), Some(snippet)) => {
                        format!("{}:{} {}", hit.path().as_str(), line, snippet.as_str())
                    }
                    _ => hit.path().as_str().to_owned(),
                },
            })
            .collect();
        self.notice = format!(
            "{} matches{}; skipped {}",
            self.rows.len(),
            if *reply.limited() { " (limited)" } else { "" },
            reply.skipped()
        );
        self.show(Page::Search);
    }
    pub fn set_viewer(&mut self, line: Option<u32>, draft: &mut Draft) {
        self.viewer_return = if self.page == Page::Search {
            Page::Search
        } else {
            Page::List
        };
        if let Some(line) = line {
            draft.editor.goto_line1based(line as usize);
        }
        self.show(Page::Viewer);
    }
    pub fn invalidate(&mut self) {
        self.confirm = None;
        self.approve = false;
        self.input.clear();
        self.project_return = None;
        self.records_return = Page::Invalid;
        self.viewer_return = Page::Invalid;
        self.confirm_return = Page::Invalid;
        self.rows.clear();
        self.path = f::RelativePath::parse("").unwrap();
        self.selected = 0;
        self.scroll = (0, 0);
        self.loading = false;
        self.page = Page::Invalid;
        self.stable = Page::Invalid;
        self.notice = "Target changed; reopen to confirm".into();
    }
    pub fn heading(&self, workspace: &str, id: uuid::Uuid) -> String {
        let id = id.to_string();
        format!(
            "{} {} {} | {} | {}",
            &id[..8],
            id,
            workspace,
            self.project.as_deref().unwrap_or("(no project)"),
            self.path.as_str()
        )
    }
    pub fn help(&self) -> &'static str {
        match self.page {
            Page::Project => "s set  u clear  Enter files  Esc back  Ctrl+R records",
            Page::List | Page::Search => {
                "Enter open  / search  o path  p project  Esc back  Ctrl+R records"
            }
            Page::PathInput | Page::ProjectInput => "Enter confirm  Esc back",
            Page::QueryInput => "Enter search  Ctrl+N mode  Ctrl+T case  Esc back",
            Page::Viewer => "e edit  R reload  Esc back  Ctrl+R records",
            Page::Editor => "Ctrl+S save  Esc back  Ctrl+R records",
            Page::Records => "Left/Right pan  v draft  r check  f forget  d discard  Esc back",
            Page::Confirm => "Left/Right choose  Enter confirm  Esc continue",
            Page::Invalid => "Esc close  Ctrl+R records",
        }
    }
    pub fn rows(&self) -> Vec<String> {
        match self.page {
            Page::Project => vec![format!(
                "Project: {}",
                self.project.as_deref().unwrap_or("(not set)")
            )],
            Page::List | Page::Search => self.rows.iter().map(|r| r.label.clone()).collect(),
            Page::PathInput => vec![format!("Relative path: {}", self.input)],
            Page::ProjectInput => vec![format!("Project path: {}", self.input)],
            Page::QueryInput => vec![
                format!("Search: {}", self.input),
                format!(
                    "Mode: {} | Case sensitive: {}",
                    if self.search_mode == f::SearchMode::Name {
                        "name"
                    } else {
                        "text"
                    },
                    self.case_sensitive
                ),
            ],
            Page::Records => self.record_rows.clone(),
            Page::Confirm => vec![
                match &self.confirm {
                    Some(Confirm::Project(Some(path))) => format!("Set project to {path}?"),
                    Some(Confirm::Project(None)) => "Clear project?".into(),
                    Some(Confirm::Discard) | Some(Confirm::DiscardRecord) => {
                        "Discard changes?".into()
                    }
                    Some(Confirm::Quit) => "Discard changes and quit?".into(),
                    Some(Confirm::Forget) => "Forget local record?".into(),
                    None => String::new(),
                },
                format!(
                    "{}Continue   {}Confirm",
                    if self.approve { "  " } else { "> " },
                    if self.approve { "> " } else { "  " }
                ),
            ],
            _ => Vec::new(),
        }
    }
    pub fn selected(&self) -> Option<usize> {
        matches!(self.page, Page::List | Page::Search | Page::Records).then_some(self.selected)
    }
    pub fn editor_visible(&self) -> bool {
        matches!(self.page, Page::Viewer | Page::Editor)
    }
    fn confirm(&mut self, value: Confirm) -> Step {
        self.confirm_return = self.page;
        self.page = Page::Confirm;
        self.confirm = Some(value);
        self.approve = false;
        Step::transition(None)
    }
    fn input_start(&mut self, page: Page) -> Step {
        self.confirm_return = self.page;
        self.input.clear();
        self.page = page;
        Step::transition(None)
    }
    fn parent_path(&self) -> f::RelativePath {
        f::RelativePath::parse(
            self.path
                .as_str()
                .rsplit_once('/')
                .map_or("", |(parent, _)| parent),
        )
        .unwrap()
    }
    fn back(&mut self, draft: Option<&Draft>) -> Step {
        match self.page {
            Page::Confirm => {
                self.confirm = None;
                self.page = self.confirm_return;
                Step::transition(None)
            }
            Page::PathInput | Page::ProjectInput | Page::QueryInput => {
                self.page = self.confirm_return;
                Step::transition(None)
            }
            Page::Records => {
                self.page = self.records_return;
                Step::transition(None)
            }
            Page::Editor if draft.is_some_and(Draft::dirty) => self.confirm(Confirm::Discard),
            Page::Editor => {
                self.page = Page::Viewer;
                self.stable = Page::Viewer;
                Step::transition(None)
            }
            Page::Viewer => {
                self.page = self.viewer_return;
                self.stable = self.page;
                Step::transition(None)
            }
            Page::Project if self.project_return.is_some() => {
                self.page = self.project_return.take().unwrap();
                self.stable = self.page;
                Step::transition(None)
            }
            Page::Search => {
                self.page = Page::List;
                self.stable = Page::List;
                Step::transition(Some(Intent::List(self.path.clone())))
            }
            Page::List if !self.path.is_root() => {
                Step::transition(Some(Intent::List(self.parent_path())))
            }
            _ => Step::transition(Some(Intent::Close)),
        }
    }
    /// `locked` is computed by the caller from the current authority and save record.
    pub fn key(
        &mut self,
        key: LocalWorkspaceKey,
        mut draft: Option<&mut Draft>,
        locked: bool,
        busy: bool,
        height: usize,
    ) -> Step {
        let bytes = match key {
            LocalWorkspaceKey::Open => return Step::none(),
            LocalWorkspaceKey::InvalidPaste => {
                self.notice = "Paste is invalid or too large".into();
                return Step::none();
            }
            LocalWorkspaceKey::Quit => {
                if draft.as_deref().is_some_and(Draft::dirty) {
                    return self.confirm(Confirm::Quit);
                }
                return Step::transition(Some(Intent::Quit));
            }
            LocalWorkspaceKey::Cancel => {
                if busy
                    && self.page != Page::Records
                    && !matches!(self.confirm.as_ref(), Some(Confirm::Quit))
                {
                    return Step::none();
                }
                return self.back(draft.as_deref());
            }
            LocalWorkspaceKey::Paste(bytes) => {
                if busy {
                    return Step::none();
                }
                if self.page == Page::Editor {
                    if locked {
                        self.notice = "Document is not editable".into();
                        return Step::none();
                    }
                    if let (Some(d), Ok(s)) = (draft.as_deref_mut(), std::str::from_utf8(&bytes)) {
                        if d.editor.insert(s) {
                            d.changed();
                        } else {
                            self.notice = "Paste is empty or too large".into();
                        }
                    } else {
                        self.notice = "Invalid UTF-8 paste".into();
                    }
                } else if matches!(
                    self.page,
                    Page::PathInput | Page::ProjectInput | Page::QueryInput
                ) {
                    if let Ok(s) = std::str::from_utf8(&bytes) {
                        self.add_input(s);
                    } else {
                        self.notice = "Invalid UTF-8 paste".into();
                    }
                }
                return Step::none();
            }
            LocalWorkspaceKey::Key(bytes) => bytes,
        };
        if bytes == b"\x12" {
            if self.page == Page::Records {
                return Step::none();
            }
            self.records_return =
                if self.page == Page::Confirm && self.confirm_return == Page::Records {
                    self.records_return
                } else if self.page == Page::Confirm
                    && matches!(
                        self.confirm_return,
                        Page::PathInput | Page::ProjectInput | Page::QueryInput
                    )
                {
                    self.stable
                } else if self.page == Page::Confirm {
                    self.confirm_return
                } else if matches!(
                    self.page,
                    Page::PathInput | Page::ProjectInput | Page::QueryInput
                ) {
                    self.confirm_return
                } else {
                    self.stable
                };
            self.confirm = None;
            self.input.clear();
            self.page = Page::Records;
            self.selected = 0;
            self.scroll = (0, 0);
            let cancel = self.loading;
            self.loading = false;
            return Step::transition(Some(if cancel {
                Intent::CancelRead
            } else {
                Intent::Records
            }));
        }
        if bytes == b"\x1b" {
            if busy
                && self.page != Page::Records
                && !matches!(self.confirm.as_ref(), Some(Confirm::Quit))
            {
                return Step::none();
            }
            return self.back(draft.as_deref());
        }
        if busy
            && self.page != Page::Records
            && !matches!(self.confirm.as_ref(), Some(Confirm::Quit))
        {
            return Step::none();
        }
        if self.page == Page::Confirm {
            if bytes == b"\x1b[D" || bytes == b"\x1b[C" {
                self.approve = !self.approve;
                return Step::none();
            }
            if bytes == b"\r" || bytes == b"\n" {
                let confirm = self.confirm.take();
                let approve = self.approve;
                self.page = self.confirm_return;
                self.approve = false;
                if !approve {
                    return Step::transition(None);
                }
                return match confirm {
                    Some(Confirm::Project(path)) => {
                        Step::transition(Some(Intent::ProjectSet(path)))
                    }
                    Some(Confirm::Discard) => {
                        self.page = Page::Viewer;
                        self.stable = Page::Viewer;
                        Step::transition(Some(Intent::Discard))
                    }
                    Some(Confirm::Quit) => Step::transition(Some(Intent::Quit)),
                    Some(Confirm::Forget) if !busy => {
                        Step::transition(Some(Intent::Forget(self.selected)))
                    }
                    Some(Confirm::DiscardRecord) => Step::transition(Some(Intent::DiscardRecord)),
                    _ => Step::transition(None),
                };
            }
            return Step::none();
        }
        if matches!(
            self.page,
            Page::PathInput | Page::ProjectInput | Page::QueryInput
        ) {
            if bytes == b"\x7f" || bytes == b"\x08" {
                self.input.pop();
                return Step::none();
            }
            if self.page == Page::QueryInput && bytes == b"\x0e" {
                self.search_mode = if self.search_mode == f::SearchMode::Name {
                    f::SearchMode::Text
                } else {
                    f::SearchMode::Name
                };
                return Step::none();
            }
            if self.page == Page::QueryInput && bytes == b"\x14" {
                self.case_sensitive = !self.case_sensitive;
                return Step::none();
            }
            if bytes == b"\r" || bytes == b"\n" {
                match self.page {
                    Page::ProjectInput => {
                        if f::ProjectDirectory::parse(&self.input).is_ok()
                            && self.input.len() <= sodashitsu_domain::MAX_PROJECT_BYTES
                        {
                            return self.confirm(Confirm::Project(Some(self.input.clone())));
                        }
                        self.notice = "Enter an absolute project path".into();
                    }
                    Page::PathInput => {
                        if let Ok(path) = f::FilePath::parse(&self.input) {
                            self.page = self.confirm_return;
                            return Step::transition(Some(Intent::Read(path, None)));
                        }
                        self.notice = "Enter a project-relative file path".into();
                    }
                    Page::QueryInput => {
                        if let Ok(query) = f::Query::parse(&self.input) {
                            self.page = self.confirm_return;
                            return Step::transition(Some(Intent::Search(
                                self.path.clone(),
                                query,
                                self.search_mode,
                                self.case_sensitive,
                            )));
                        }
                        self.notice = "Enter a valid search query".into();
                    }
                    _ => {}
                }
                return Step::none();
            }
            if let Ok(s) = std::str::from_utf8(&bytes) {
                self.add_input(s);
            }
            return Step::none();
        }
        if matches!(self.page, Page::List | Page::Search | Page::Records) {
            let count = if self.page == Page::Records {
                self.record_count
            } else {
                self.rows.len()
            };
            let shift = height.max(1);
            match bytes.as_slice() {
                b"\x1b[A" => {
                    self.selected = self.selected.saturating_sub(1);
                    return Step::none();
                }
                b"\x1b[B" => {
                    self.selected = self.selected.saturating_add(1).min(count.saturating_sub(1));
                    return Step::none();
                }
                b"\x1b[5~" => {
                    self.selected = self.selected.saturating_sub(shift);
                    return Step::none();
                }
                b"\x1b[6~" => {
                    self.selected = self
                        .selected
                        .saturating_add(shift)
                        .min(count.saturating_sub(1));
                    return Step::none();
                }
                _ => {}
            }
            if self.page == Page::Records {
                if bytes == b"\x1b[C" {
                    self.scroll.1 = self.scroll.1.saturating_add(8);
                    return Step::none();
                }
                if bytes == b"\x1b[D" {
                    self.scroll.1 = self.scroll.1.saturating_sub(8);
                    return Step::none();
                }
                return match bytes.as_slice() {
                    b"v" if draft.is_some() => {
                        self.viewer_return = Page::Records;
                        self.page = Page::Viewer;
                        self.stable = Page::Viewer;
                        Step::transition(None)
                    }
                    b"r" if !busy && count > 0 => {
                        Step::transition(Some(Intent::Status(self.selected)))
                    }
                    b"f" if !busy && count > 0 => self.confirm(Confirm::Forget),
                    b"d" if !busy && draft.is_some() => self.confirm(Confirm::DiscardRecord),
                    _ => Step::none(),
                };
            }
            match bytes.as_slice() {
                b"\r" | b"\n" => {
                    if let Some(row) = self.rows.get(self.selected) {
                        if row.directory {
                            if let Ok(path) = f::RelativePath::parse(row.path.as_str()) {
                                return Step::transition(Some(Intent::List(path)));
                            }
                        } else {
                            return Step::transition(Some(Intent::Read(
                                row.path.clone(),
                                row.line,
                            )));
                        }
                    }
                }
                b"/" => return self.input_start(Page::QueryInput),
                b"o" => return self.input_start(Page::PathInput),
                b"p" => {
                    self.project_return = Some(self.page);
                    self.page = Page::Project;
                    self.stable = Page::Project;
                    return Step::transition(None);
                }
                b"\x7f" | b"\x08" => {
                    return Step::transition(Some(Intent::List(self.parent_path())));
                }
                _ => {}
            }
        }
        if self.page == Page::Project {
            return match bytes.as_slice() {
                b"s" => self.input_start(Page::ProjectInput),
                b"u" => self.confirm(Confirm::Project(None)),
                b"\r" | b"\n" if self.project.is_some() => {
                    Step::transition(Some(Intent::List(f::RelativePath::parse("").unwrap())))
                }
                _ => Step::none(),
            };
        }
        if matches!(self.page, Page::Viewer | Page::Editor) {
            if self.page == Page::Viewer && bytes == b"e" {
                if !locked
                    && draft
                        .as_deref()
                        .is_some_and(|d| d.writable && d.authority && !d.attempted)
                {
                    self.page = Page::Editor;
                    self.stable = Page::Editor;
                    return Step::transition(None);
                }
                self.notice = "Document is not editable".into();
                return Step::none();
            }
            if self.page == Page::Viewer && bytes == b"R" {
                if let Some(d) = draft.as_deref() {
                    return Step::transition(Some(Intent::Read(d.path.clone(), None)));
                }
            }
            if self.page == Page::Editor && bytes == b"\x13" {
                if !locked {
                    return Step::transition(Some(Intent::Save));
                }
                self.notice = "Save is unavailable; check records".into();
                return Step::none();
            }
            if let Some(d) = draft.as_deref_mut() {
                let edit = self.page == Page::Editor && !locked;
                let mut changed = false;
                match bytes.as_slice() {
                    b"\x1b[A" => {
                        d.editor.move_up();
                    }
                    b"\x1b[B" => {
                        d.editor.move_down();
                    }
                    b"\x1b[C" => {
                        d.editor.move_right();
                    }
                    b"\x1b[D" => {
                        d.editor.move_left();
                    }
                    b"\x1b[H" | b"\x1b[1~" => {
                        d.editor.move_home();
                    }
                    b"\x1b[F" | b"\x1b[4~" => {
                        d.editor.move_end();
                    }
                    b"\x1b[5~" => {
                        for _ in 0..height.max(1) {
                            d.editor.move_up();
                        }
                    }
                    b"\x1b[6~" => {
                        for _ in 0..height.max(1) {
                            d.editor.move_down();
                        }
                    }
                    b"\x7f" | b"\x08" if edit => changed = d.editor.backspace(),
                    b"\x1b[3~" if edit => changed = d.editor.delete(),
                    b"\r" | b"\n" if edit => changed = d.editor.newline(),
                    b"\t" if edit => changed = d.editor.insert("\t"),
                    _ if edit => {
                        if let Ok(text) = std::str::from_utf8(&bytes) {
                            if !text.chars().any(char::is_control) {
                                changed = d.editor.insert(text);
                            }
                        }
                    }
                    _ => {}
                }
                if changed {
                    d.changed();
                }
            }
        }
        Step::none()
    }
    fn add_input(&mut self, text: &str) {
        let max = if self.page == Page::QueryInput {
            f::limits::QUERY_BYTES
        } else {
            f::limits::PATH_BYTES
        };
        if text.chars().any(char::is_control) || self.input.len().saturating_add(text.len()) > max {
            self.notice = "Input is invalid or too long".into();
        } else {
            self.input.push_str(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(v: &[u8]) -> LocalWorkspaceKey {
        LocalWorkspaceKey::Key(v.to_vec())
    }
    #[test]
    fn empty_workspace_name_keeps_short_and_full_id_in_heading() {
        let id = uuid::Uuid::parse_str("12345678-1234-4234-8234-123456789abc").unwrap();
        let ui = Ui::new(None);
        let heading = ui.heading("", id);
        assert!(heading.starts_with("12345678 "));
        assert!(heading.contains(&id.to_string()));
    }
    #[test]
    fn invalidation_retires_old_listing_and_project_return() {
        let list = f::ListReply::from_value(serde_json::json!({
            "path":"nested", "entries":[{"name":"sample.txt","kind":"file"}],
            "limited":false, "skipped":0
        }))
        .unwrap();
        let mut ui = Ui::new(Some("/old".into()));
        ui.set_list(&list);
        assert_eq!(ui.rows(), vec!["sample.txt"]);
        assert!(ui.key(key(b"p"), None, false, false, 8).boundary);
        ui.invalidate();
        assert!(ui.rows.is_empty());
        assert!(ui.path().is_root());
        assert_eq!(ui.scroll, (0, 0));
        assert_eq!(ui.selected, 0);
        ui.set_project(None);
        assert_eq!(ui.page, Page::Project);
        assert!(matches!(
            ui.key(LocalWorkspaceKey::Cancel, None, false, false, 8)
                .intent,
            Some(Intent::Close)
        ));

        let mut ui = Ui::new(Some("/old".into()));
        ui.set_list(&list);
        ui.key(key(b"p"), None, false, false, 8);
        ui.invalidate();
        ui.set_project(Some("/new".into()));
        assert_eq!(ui.page, Page::Invalid);
        assert!(ui.rows().is_empty());
        assert!(ui.rows.is_empty());
        assert!(ui.path().is_root());
    }
    #[test]
    fn project_confirmation_starts_with_continue_and_never_submits_on_enter() {
        let mut ui = Ui::new(None);
        ui.key(key(b"s"), None, false, false, 8);
        ui.key(key(b"/tmp/project"), None, false, false, 8);
        let open = ui.key(key(b"\r"), None, false, false, 8);
        assert!(open.boundary && matches!(ui.page, Page::Confirm));
        let result = ui.key(key(b"\r"), None, false, false, 8);
        assert!(result.intent.is_none());
        assert_eq!(ui.page, Page::ProjectInput);
        ui.key(key(b"\r"), None, false, false, 8);
        ui.key(key(b"\x1b[C"), None, false, false, 8);
        let result = ui.key(key(b"\r"), None, false, false, 8);
        assert!(
            matches!(result.intent, Some(Intent::ProjectSet(Some(path))) if path == "/tmp/project")
        );
    }
    #[test]
    fn records_cancels_confirm_and_returns_to_stable_screen() {
        let mut ui = Ui::new(Some("/tmp".into()));
        ui.loading = true;
        let result = ui.key(key(b"\x12"), None, false, true, 8);
        assert!(result.boundary && matches!(result.intent, Some(Intent::CancelRead)));
        assert_eq!(ui.page, Page::Records);
        ui.key(LocalWorkspaceKey::Cancel, None, false, false, 8);
        assert_eq!(ui.page, Page::List);
        ui.page = Page::Project;
        ui.key(key(b"u"), None, false, false, 8);
        ui.key(key(b"\x1b[C"), None, false, false, 8);
        ui.key(key(b"\x12"), None, false, false, 8);
        ui.key(LocalWorkspaceKey::Cancel, None, false, false, 8);
        assert_eq!(ui.page, Page::Project);
        assert!(ui.confirm.is_none());
    }
    #[test]
    fn search_mode_and_case_are_explicit_and_controls_are_not_query_text() {
        let mut ui = Ui::new(Some("/tmp".into()));
        ui.key(key(b"/"), None, false, false, 8);
        ui.key(key(b"\x0e"), None, false, false, 8);
        ui.key(key(b"\x14"), None, false, false, 8);
        ui.key(key("日本".as_bytes()), None, false, false, 8);
        let step = ui.key(key(b"\r"), None, false, false, 8);
        assert!(
            matches!(step.intent, Some(Intent::Search(_,q,f::SearchMode::Text,true)) if q.as_str() == "日本")
        );
    }
    #[test]
    fn status_and_forget_are_disabled_during_http_wait() {
        let mut ui = Ui::new(Some("/tmp".into()));
        ui.set_record_rows(vec!["Save: id".into()]);
        ui.key(key(b"\x12"), None, false, true, 8);
        assert!(ui.key(key(b"r"), None, false, true, 8).intent.is_none());
        assert!(ui.key(key(b"f"), None, false, true, 8).intent.is_none());
        assert!(matches!(
            ui.key(key(b"r"), None, false, false, 8).intent,
            Some(Intent::Status(0))
        ));
    }
    #[test]
    fn dirty_quit_and_discard_default_to_keep_editing() {
        use uuid::Uuid;
        let id = f::Id::parse("11111111-1111-4111-8111-111111111111").unwrap();
        let owner = super::super::WorkspaceOwner {
            auth: Uuid::from_u128(1),
            realm: None,
            connection_id: Uuid::from_u128(2),
            project: Some("/tmp".into()),
            workspace: Uuid::from_u128(3),
            tab: Uuid::from_u128(4),
            pane: Uuid::from_u128(5),
            run: Some(Uuid::from_u128(6)),
            connection_epoch: Uuid::from_u128(7),
            project_generation: 0,
            scope: Some(id),
        };
        let mut draft = Draft {
            owner,
            document: id,
            path: f::FilePath::parse("a").unwrap(),
            editor: super::super::Editor::new("new".into()).unwrap(),
            original: "old".into(),
            baseline: f::Version::of(b"old"),
            revision: 1,
            writable: true,
            attempted: false,
            authority: true,
            expires_at_ms: 100,
        };
        let mut ui = Ui::new(Some("/tmp".into()));
        ui.page = Page::Editor;
        ui.stable = Page::Editor;
        assert!(
            ui.key(LocalWorkspaceKey::Quit, Some(&mut draft), false, false, 8)
                .boundary
        );
        assert!(matches!(
            ui.key(key(b"\r"), Some(&mut draft), false, false, 8).intent,
            None
        ));
        assert_eq!(ui.page, Page::Editor);
        ui.key(LocalWorkspaceKey::Cancel, Some(&mut draft), false, false, 8);
        ui.key(key(b"\x1b[C"), Some(&mut draft), false, false, 8);
        assert!(matches!(
            ui.key(key(b"\r"), Some(&mut draft), false, false, 8).intent,
            Some(Intent::Discard)
        ));
        assert_eq!(draft.editor.text(), "new");
    }
    #[test]
    fn dirty_quit_confirmation_remains_usable_during_mutation() {
        use uuid::Uuid;
        let id = f::Id::parse(&Uuid::from_u128(9).to_string()).unwrap();
        let owner = super::super::WorkspaceOwner {
            auth: Uuid::from_u128(1),
            realm: None,
            connection_id: Uuid::from_u128(2),
            project: Some("/tmp".into()),
            workspace: Uuid::from_u128(3),
            tab: Uuid::from_u128(4),
            pane: Uuid::from_u128(5),
            run: None,
            connection_epoch: Uuid::from_u128(6),
            project_generation: 0,
            scope: Some(id),
        };
        let mut draft = Draft {
            owner,
            document: id,
            path: f::FilePath::parse("a").unwrap(),
            editor: super::super::Editor::new("new".into()).unwrap(),
            original: "old".into(),
            baseline: f::Version::of(b"old"),
            revision: 1,
            writable: true,
            attempted: true,
            authority: true,
            expires_at_ms: 100,
        };
        let mut ui = Ui::new(Some("/tmp".into()));
        ui.page = Page::Editor;
        ui.key(LocalWorkspaceKey::Quit, Some(&mut draft), true, true, 8);
        assert!(
            ui.key(key(b"\r"), Some(&mut draft), true, true, 8)
                .intent
                .is_none()
        );
        assert_eq!(ui.page, Page::Editor);
        ui.key(LocalWorkspaceKey::Quit, Some(&mut draft), true, true, 8);
        ui.key(LocalWorkspaceKey::Cancel, Some(&mut draft), true, true, 8);
        assert_eq!(ui.page, Page::Editor);
        ui.key(LocalWorkspaceKey::Quit, Some(&mut draft), true, true, 8);
        ui.key(key(b"\x1b[C"), Some(&mut draft), true, true, 8);
        assert!(matches!(
            ui.key(key(b"\r"), Some(&mut draft), true, true, 8).intent,
            Some(Intent::Quit)
        ));
    }
}
