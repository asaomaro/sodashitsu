//! Ephemeral, read-only inspection of the current local project's work files.
use super::local_workspace::{editor::Editor, render};
use crate::{
    connection::{Endpoint, local_workspace::WorkspaceError},
    input::{LocalWorkspaceKey, Overlay},
};
use sodashitsu_work_inspection::{
    self as work, FilePath, Id, InspectReply, InspectRequest, Kind, ReadReply, ReadRequest, Version,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::{task::JoinHandle, time::Instant};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Owner {
    auth: Uuid,
    connection_epoch: Uuid,
    connection_id: Uuid,
    workspace: Uuid,
    tab: Uuid,
    pane: Uuid,
    run: Uuid,
    project: Option<String>,
    project_generation: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    epoch: sodashitsu_apps::Id,
    workspace: sodashitsu_apps::Id,
    revision: sodashitsu_apps::SourceRevision,
}
impl From<&sodashitsu_apps::ProjectCatalog> for Stamp {
    fn from(value: &sodashitsu_apps::ProjectCatalog) -> Self {
        Self {
            epoch: value.epoch(),
            workspace: value.workspace_id(),
            revision: value.source_revision(),
        }
    }
}
#[derive(Clone)]
enum Query {
    List(Kind),
    Read {
        kind: Kind,
        catalogue: Id,
        item: Id,
        path: Option<FilePath>,
        version: Version,
        deadline: Instant,
    },
}
impl Query {
    fn kind(&self) -> Kind {
        match self {
            Self::List(k) | Self::Read { kind: k, .. } => *k,
        }
    }
}
enum ResultValue {
    List(InspectReply, Instant),
    Body(ReadReply),
}
struct Completion {
    owner: Owner,
    screen: Uuid,
    intent: u64,
    kind: Kind,
    before: Stamp,
    after: Stamp,
    value: Result<ResultValue, Failure>,
}
#[derive(Debug)]
enum Failure {
    Changed,
    Expired,
    Request(WorkspaceError),
    Invalid,
}
struct ReadJob(JoinHandle<Completion>);
impl Drop for ReadJob {
    fn drop(&mut self) {
        self.0.abort();
    }
}
impl ReadJob {
    async fn poll(job: &mut Option<Self>) -> Option<Completion> {
        match job {
            Some(job) => (&mut job.0).await.ok(),
            None => std::future::pending().await,
        }
    }
}
fn now_ms() -> Option<u64> {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_millis(),
    )
    .ok()
}
fn deadline(start: Instant, received: Instant, utc: u64, expiry: u64) -> Option<Instant> {
    let remaining = expiry.checked_sub(utc)?;
    if remaining == 0 {
        return None;
    }
    Some(
        (start + Duration::from_millis(work::limits::TTL_MS))
            .min(received + Duration::from_millis(remaining.min(work::limits::TTL_MS))),
    )
}
fn job(
    endpoint: Endpoint,
    session: String,
    owner: Owner,
    screen: Uuid,
    intent: u64,
    query: Query,
) -> ReadJob {
    ReadJob(tokio::spawn(async move {
        let kind = query.kind();
        let start = Instant::now();
        let mut before = None;
        let mut after = None;
        let exchange = async {
            let workspace = sodashitsu_apps::Id::parse(&owner.workspace.to_string())
                .map_err(|_| Failure::Invalid)?;
            let first = endpoint
                .workspace_catalog(&session, owner.connection_id, workspace)
                .await
                .map_err(Failure::Request)?;
            before = Some(Stamp::from(&first));
            let document = endpoint
                .read_selection_state(&session)
                .await
                .map_err(|_| Failure::Changed)?;
            let current = document
                .snapshot()
                .workspaces
                .iter()
                .find(|w| w.id == owner.workspace)
                .ok_or(Failure::Changed)?;
            if current.project_dir != owner.project
                || owner.project.is_none()
                || !current
                    .tabs
                    .iter()
                    .any(|t| t.id == owner.tab && t.panes.iter().any(|p| p.id == owner.pane))
            {
                return Err(Failure::Changed);
            }
            let value = match query {
                Query::List(kind) => {
                    let id =
                        Id::parse(&owner.workspace.to_string()).map_err(|_| Failure::Invalid)?;
                    let request = InspectRequest::new(id, kind).map_err(|_| Failure::Invalid)?;
                    let reply = endpoint
                        .inspection_list(&session, &request)
                        .await
                        .map_err(Failure::Request)?;
                    let received = Instant::now();
                    let expiry = deadline(
                        start,
                        received,
                        now_ms().ok_or(Failure::Invalid)?,
                        reply.expires_at().milliseconds(),
                    )
                    .ok_or(Failure::Expired)?;
                    ResultValue::List(reply, expiry)
                }
                Query::Read {
                    catalogue,
                    item,
                    path,
                    version,
                    deadline,
                    ..
                } => {
                    if Instant::now() >= deadline {
                        return Err(Failure::Expired);
                    }
                    let request = ReadRequest::new(catalogue, item, path.clone())
                        .map_err(|_| Failure::Invalid)?;
                    let reply = endpoint
                        .inspection_read(&session, &request)
                        .await
                        .map_err(Failure::Request)?;
                    if path.is_none() && reply.version() != &version {
                        return Err(Failure::Changed);
                    }
                    if Instant::now() >= deadline {
                        return Err(Failure::Expired);
                    }
                    ResultValue::Body(reply)
                }
            };
            let target = sodashitsu_protocol::pane_invocation::Target {
                pane_id: owner.pane,
                run_id: owner.run,
            };
            if !endpoint
                .verify_git_run(&session, owner.pane, Some(target))
                .await
                .map_err(|_| Failure::Changed)?
            {
                return Err(Failure::Changed);
            }
            let last = endpoint
                .workspace_catalog(&session, owner.connection_id, workspace)
                .await
                .map_err(Failure::Request)?;
            after = Some(Stamp::from(&last));
            Ok(value)
        };
        let value = tokio::time::timeout(Duration::from_secs(15), exchange)
            .await
            .unwrap_or(Err(Failure::Invalid));
        let empty = Stamp {
            epoch: sodashitsu_apps::Id::parse(&owner.workspace.to_string()).unwrap(),
            workspace: sodashitsu_apps::Id::parse(&owner.workspace.to_string()).unwrap(),
            revision: sodashitsu_apps::SourceRevision::new(1).unwrap(),
        };
        Completion {
            owner,
            screen,
            intent,
            kind,
            before: before.unwrap_or(empty),
            after: after.unwrap_or(empty),
            value,
        }
    }))
}
fn accepts(
    c: &Completion,
    owner: Option<&Owner>,
    screen: Uuid,
    intent: u64,
    kind: Option<Kind>,
    now: Instant,
    deadline: Option<Instant>,
) -> bool {
    owner == Some(&c.owner)
        && c.screen == screen
        && c.intent == intent
        && kind == Some(c.kind)
        && (c.value.is_err() || c.before == c.after)
        && deadline.is_none_or(|d| now < d)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Kind,
    LoadingList,
    List,
    Filter,
    Path,
    LoadingBody,
    Body,
    Error,
}
struct Screen {
    id: Uuid,
    owner: Owner,
    intent: u64,
    kind: Option<Kind>,
    page: Page,
    kind_index: usize,
    catalogue: Option<InspectReply>,
    deadline: Option<Instant>,
    selected: usize,
    filter: String,
    input: String,
    utf8: Vec<u8>,
    body: Option<Editor>,
    body_heading: String,
    notice: String,
    scroll: (usize, usize),
}
impl Screen {
    fn new(owner: Owner) -> Self {
        Self {
            id: Uuid::new_v4(),
            owner,
            intent: 0,
            kind: None,
            page: Page::Kind,
            kind_index: 0,
            catalogue: None,
            deadline: None,
            selected: 0,
            filter: String::new(),
            input: String::new(),
            utf8: Vec::new(),
            body: None,
            body_heading: String::new(),
            notice: String::new(),
            scroll: (0, 0),
        }
    }
    fn transition(&mut self, page: Page) {
        self.page = page;
        self.utf8.clear();
        self.scroll = (0, 0);
    }
    fn retire(&mut self) {
        self.intent = self.intent.wrapping_add(1);
        self.catalogue = None;
        self.deadline = None;
        self.body = None;
        self.body_heading.clear();
        self.input.clear();
        self.utf8.clear();
        self.selected = 0;
    }
    fn visible(&self) -> Vec<Row> {
        let Some(c) = &self.catalogue else {
            return vec![];
        };
        let mut rows = Vec::new();
        for r in c.rules() {
            let source = source(r.source());
            let path = r.path().as_str();
            let text = format!("Rule {} | {source} | {path}", &r.id().to_string()[..8]);
            if source.contains(&self.filter) || path.contains(&self.filter) {
                rows.push(Row {
                    id: *r.id(),
                    version: r.version().clone(),
                    skill: false,
                    text,
                });
            }
        }
        for s in c.skills() {
            let source = source(s.source());
            let flags = format!(
                "{}{}{}",
                if *s.name_default() {
                    " name-default"
                } else {
                    ""
                },
                if *s.description_default() {
                    " description-default"
                } else {
                    ""
                },
                if *s.nonstandard_name() {
                    " nonstandard-name"
                } else {
                    ""
                }
            );
            let text = format!(
                "Skill {}{flags} | {source} | {} | {} | {}",
                &s.id().to_string()[..8],
                s.path().as_str(),
                s.name(),
                s.description()
            );
            if source.contains(&self.filter)
                || s.path().as_str().contains(&self.filter)
                || s.name().contains(&self.filter)
                || s.description().contains(&self.filter)
            {
                rows.push(Row {
                    id: *s.id(),
                    version: s.version().clone(),
                    skill: true,
                    text,
                });
            }
        }
        rows
    }
    fn heading(&self) -> String {
        format!(
            "{} | {} | workspace {} | PJ {}",
            match self.page {
                Page::Kind => "Kind",
                Page::LoadingList => "Loading list",
                Page::List => "List",
                Page::Filter => "Filter",
                Page::Path => "Path",
                Page::LoadingBody => "Loading body",
                Page::Body => "Body",
                Page::Error => "Error",
            },
            match self.kind {
                Some(Kind::Codex) => "Codex",
                Some(Kind::Claude) => "Claude Code",
                None => "Choose kind",
            },
            &self.owner.workspace.to_string()[..8],
            self.owner.project.as_deref().unwrap_or("(unset)")
        )
    }
}
fn apply_completion(
    screen: &mut Screen,
    completion: Completion,
    owner: Option<&Owner>,
    now: Instant,
) -> bool {
    if owner != Some(&completion.owner)
        || completion.screen != screen.id
        || completion.intent != screen.intent
        || Some(completion.kind) != screen.kind
    {
        return false;
    }
    if !accepts(
        &completion,
        owner,
        screen.id,
        screen.intent,
        screen.kind,
        now,
        screen.deadline,
    ) {
        screen.retire();
        screen.notice = "Target changed or catalogue expired; Ctrl+R to refresh".into();
        screen.transition(Page::Error);
        return true;
    }
    match completion.value {
        Ok(ResultValue::List(reply, expiry)) if now < expiry => {
            screen.catalogue = Some(reply);
            screen.deadline = Some(expiry);
            screen.selected = 0;
            screen.notice.clear();
            screen.transition(Page::List);
        }
        Ok(ResultValue::Body(reply)) => {
            screen.body_heading = format!(
                "{} | {}",
                screen.body_heading,
                reply.path().as_ref().map(|p| p.as_str()).unwrap_or("main")
            );
            screen.notice = format!("SHA256 {}", reply.version().as_str());
            screen.body = Editor::new(reply.text().as_str().to_owned());
            screen.transition(Page::Body);
        }
        Ok(_) => {
            screen.retire();
            screen.notice = "Catalogue expired".into();
            screen.transition(Page::Error);
        }
        Err(err) => {
            if matches!(&err, Failure::Changed | Failure::Expired)
                || matches!(&err, Failure::Request(WorkspaceError::Rejected(code)) if matches!(code.as_str(), "work_stale" | "work_changed" | "work_unsupported" | "work_not_found" | "authentication_required" | "origin_or_host_rejected"))
            {
                screen.retire();
            }
            screen.notice = failure(err);
            screen.transition(Page::Error);
        }
    }
    true
}

struct Row {
    id: Id,
    version: Version,
    skill: bool,
    text: String,
}
fn source(s: &work::Source) -> String {
    match s.role() {
        work::Role::Project => format!("project parent {}", s.ancestor().unwrap_or(0)),
        work::Role::User => "user".into(),
        work::Role::Engine => "engine".into(),
        work::Role::Admin => "admin".into(),
    }
}
fn failure(f: Failure) -> String {
    match f {
        Failure::Changed => "Target changed; choose kind again".into(),
        Failure::Expired => "Catalogue expired; refresh".into(),
        Failure::Invalid => "Response unavailable or invalid".into(),
        Failure::Request(WorkspaceError::Rejected(code)) => format!("Rejected: {code}"),
        Failure::Request(_) => "Request unavailable".into(),
    }
}
fn edit(input: &mut String, pending: &mut Vec<u8>, key: &LocalWorkspaceKey, max: usize) {
    match key {
        LocalWorkspaceKey::Key(b) if b == b"\x7f" || b == b"\x08" => {
            pending.clear();
            input.pop();
        }
        LocalWorkspaceKey::Key(b) | LocalWorkspaceKey::Paste(b) => {
            let paste = matches!(key, LocalWorkspaceKey::Paste(_));
            if paste {
                pending.clear();
            }
            pending.extend_from_slice(b);
            match std::str::from_utf8(pending) {
                Ok(s) => {
                    if input.len() + s.len() <= max && !s.chars().any(char::is_control) {
                        input.push_str(s);
                    }
                    pending.clear();
                }
                Err(e) if !paste && e.error_len().is_none() && pending.len() < 4 => (),
                Err(_) => pending.clear(),
            }
        }
        _ => pending.clear(),
    }
}
impl super::Viewer<'_> {
    fn inspection_owner(&self) -> Option<Owner> {
        if self.signals.remote || self.signals.machine_realm.is_some() {
            return None;
        }
        let scope = self.connection.selection.scope;
        let pane = self.active?;
        Some(Owner {
            auth: self.signals.workspace_persistent.auth,
            connection_epoch: self.connection_epoch,
            connection_id: self.connection.management_connection_id(),
            workspace: scope.workspace,
            tab: scope.tab,
            pane,
            run: self.panes.get(&pane)?.target.run_id,
            project: self.connection.project_dir.clone(),
            project_generation: self.connection.project_generation,
        })
    }
    pub(super) async fn show_local_inspection(
        &mut self,
    ) -> Result<Option<super::Exit>, super::Error> {
        let Some(owner) = self.inspection_owner() else {
            if let Some(input) = self.signals.input.as_mut() {
                input.set_priority_notice(Some(std::borrow::Cow::Borrowed(
                    "Select a running local pane before inspecting",
                )));
            }
            let result = self.redraw_after_action().await?;
            self.resume_input()?;
            return Ok(result);
        };
        let original = self.panes.get(&owner.pane).map(|p| p.target);
        let tab = owner.tab;
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        let mut heartbeat = super::overlay_heartbeat();
        let mut screen = Screen::new(owner);
        let mut read: Option<ReadJob> = None;
        let mut boundary = true;
        let mut dirty = true;
        let mut owner_retired = false;
        loop {
            if self.inspection_owner().as_ref() != Some(&screen.owner) && !owner_retired {
                owner_retired = true;
                read = None;
                screen.retire();
                screen.notice = "Target changed; Esc to return".into();
                screen.transition(Page::Error);
                boundary = true;
                dirty = true;
            }
            if screen.deadline.is_some_and(|d| Instant::now() >= d) {
                read = None;
                screen.retire();
                screen.notice = "Catalogue expired; Ctrl+R to refresh".into();
                screen.transition(Page::Error);
                boundary = true;
                dirty = true;
            }
            let size = self.terminal.size().map_err(|_| super::Error::TerminalIo)?;
            let adequate = size.columns >= 12 && size.rows >= 5;
            if dirty {
                let visible = screen.visible();
                let rows = match screen.page {
                    Page::Kind => vec![
                        "Codex".into(),
                        "Claude Code".into(),
                        if screen.owner.project.is_none() {
                            "No project configured".into()
                        } else {
                            "Select a kind to inspect".into()
                        },
                    ],
                    Page::LoadingList => vec!["Reading catalogue...".into()],
                    Page::List => {
                        let mut rows: Vec<String> =
                            visible.iter().map(|r| r.text.clone()).collect();
                        if rows.is_empty() {
                            rows.push("No matches".into());
                        }
                        rows
                    }
                    Page::Filter => vec![format!("Filter: {}", screen.input)],
                    Page::Path => vec![format!("Relative path: {}", screen.input)],
                    Page::LoadingBody => vec!["Reading file...".into()],
                    Page::Body => vec![],
                    Page::Error => vec![screen.notice.clone()],
                };
                let list_notice = if screen.page == Page::List {
                    screen
                        .catalogue
                        .as_ref()
                        .map(|c| {
                            let diagnostics = c
                                .diagnostics()
                                .iter()
                                .map(|d| format!("{:?}:{}", d.code(), d.count()))
                                .collect::<Vec<_>>()
                                .join(",");
                            format!(
                                "partial={} duplicates={} {}",
                                c.partial(),
                                c.duplicates(),
                                diagnostics
                            )
                        })
                        .unwrap_or_default()
                } else {
                    screen.notice.clone()
                };
                let selected = match screen.page {
                    Page::Kind => Some(screen.kind_index),
                    Page::List if !visible.is_empty() => {
                        Some(screen.selected.min(visible.len() - 1))
                    }
                    _ => None,
                };
                let heading = if screen.page == Page::Body {
                    format!("{} | {}", screen.heading(), screen.body_heading)
                } else {
                    screen.heading()
                };
                let help = match screen.page {
                    Page::Kind => "Up/Down Enter select | Esc return",
                    Page::LoadingList | Page::LoadingBody => {
                        "Esc cancel | t kinds | Ctrl+R refresh"
                    }
                    Page::List => {
                        "Enter read | p path | / filter | arrows scroll | t kinds | Ctrl+R | Esc"
                    }
                    Page::Filter | Page::Path => "Enter confirm | Esc cancel",
                    Page::Body => "Arrows/PgUp/PgDn/Home/End scroll | Esc list",
                    Page::Error => "Ctrl+R refresh | t kinds | Esc back",
                };
                let frame = render::frame_named(
                    size,
                    self.cursor_mode,
                    "Work inspection",
                    &heading,
                    help,
                    &list_notice,
                    &rows,
                    selected,
                    if screen.page == Page::Body {
                        screen.body.as_ref()
                    } else {
                        None
                    },
                    &mut screen.scroll,
                );
                let exit = if boundary {
                    boundary = false;
                    self.write_overlay(&frame, Overlay::LocalInspection).await?
                } else {
                    self.write(&frame, None).await?
                };
                if exit.is_some() {
                    return Ok(exit);
                }
                dirty = false;
            }
            let keys = std::mem::take(&mut self.signals.local_inspection_keys);
            for key in keys {
                let cancel = matches!(key, LocalWorkspaceKey::Cancel)
                    || matches!(&key, LocalWorkspaceKey::Key(b) if b == b"\x1b" || b == b"\x03");
                if matches!(key, LocalWorkspaceKey::Quit) {
                    read = None;
                    self.signals.local_inspection_keys.clear();
                    return Ok(Some(super::Exit::Quit));
                }
                if cancel {
                    read = None;
                    screen.intent = screen.intent.wrapping_add(1);
                    match screen.page {
                        Page::LoadingList => {
                            screen.retire();
                            screen.kind = None;
                            screen.transition(Page::Kind);
                        }
                        Page::Filter | Page::Path | Page::LoadingBody | Page::Body => {
                            screen.body = None;
                            screen.transition(Page::List);
                        }
                        Page::Error if screen.catalogue.is_some() => screen.transition(Page::List),
                        _ => {
                            self.signals.local_inspection_keys.clear();
                            return self
                                .local_workspace_restore(original, tab, &mut heartbeat)
                                .await;
                        }
                    }
                    boundary = true;
                    dirty = true;
                    break;
                }
                let input_page = matches!(screen.page, Page::Filter | Page::Path);
                let bytes = match &key {
                    LocalWorkspaceKey::Key(bytes) => bytes.as_slice(),
                    _ => b"",
                };
                if input_page {
                    if bytes == b"\r" || bytes == b"\n" {
                        if !adequate || dirty || !screen.utf8.is_empty() {
                            screen.notice = "Resize or finish text before confirming".into();
                            dirty = true;
                            break;
                        }
                        if screen.page == Page::Filter {
                            let previous = screen.visible().get(screen.selected).map(|r| r.id);
                            screen.filter = std::mem::take(&mut screen.input);
                            let rows = screen.visible();
                            screen.selected = previous
                                .and_then(|id| rows.iter().position(|r| r.id == id))
                                .unwrap_or(0);
                            screen.transition(Page::List);
                        } else {
                            match FilePath::parse(&screen.input) {
                                Ok(path) if path.as_str() != "SKILL.md" => {
                                    let rows = screen.visible();
                                    if let (Some(row), Some(c), Some(deadline), Some(kind)) = (
                                        rows.get(screen.selected),
                                        screen.catalogue.as_ref(),
                                        screen.deadline,
                                        screen.kind,
                                    ) {
                                        screen.body_heading = row.text.clone();
                                        let query = Query::Read {
                                            kind,
                                            catalogue: *c.catalogue_id(),
                                            item: row.id,
                                            path: Some(path),
                                            version: row.version.clone(),
                                            deadline,
                                        };
                                        screen.intent = screen.intent.wrapping_add(1);
                                        read = Some(job(
                                            self.endpoint,
                                            self.session.to_owned(),
                                            screen.owner.clone(),
                                            screen.id,
                                            screen.intent,
                                            query,
                                        ));
                                        screen.transition(Page::LoadingBody);
                                    }
                                }
                                _ => {
                                    screen.notice = "Invalid relative resource path".into();
                                    dirty = true;
                                    continue;
                                }
                            }
                        }
                        boundary = true;
                        dirty = true;
                        break;
                    }
                    edit(
                        &mut screen.input,
                        &mut screen.utf8,
                        &key,
                        if screen.page == Page::Filter {
                            1024
                        } else {
                            4096
                        },
                    );
                    dirty = true;
                    continue;
                }
                if bytes == b"t" {
                    read = None;
                    screen.retire();
                    screen.kind = None;
                    if let Some(owner) = self.inspection_owner() {
                        screen.owner = owner;
                        owner_retired = false;
                    }
                    screen.notice.clear();
                    screen.transition(Page::Kind);
                    boundary = true;
                    dirty = true;
                    break;
                }
                if bytes == b"\x12" {
                    read = None;
                    screen.retire();
                    if let Some(owner) = self.inspection_owner() {
                        screen.owner = owner;
                        owner_retired = false;
                    }
                    if let Some(kind) = screen.kind.filter(|_| {
                        screen.owner.project.is_some()
                            && self.inspection_owner().as_ref() == Some(&screen.owner)
                    }) {
                        read = Some(job(
                            self.endpoint,
                            self.session.to_owned(),
                            screen.owner.clone(),
                            screen.id,
                            screen.intent,
                            Query::List(kind),
                        ));
                        screen.transition(Page::LoadingList);
                        screen.notice.clear();
                    } else {
                        screen.kind = None;
                        screen.transition(Page::Kind);
                    }
                    boundary = true;
                    dirty = true;
                    break;
                }
                match screen.page {
                    Page::Kind => match bytes {
                        b"\x1b[A" | b"\x1b[B" => {
                            screen.kind_index ^= 1;
                            dirty = true;
                        }
                        b"\r" | b"\n" if adequate && !dirty && screen.owner.project.is_some() => {
                            let kind = if screen.kind_index == 0 {
                                Kind::Codex
                            } else {
                                Kind::Claude
                            };
                            screen.kind = Some(kind);
                            screen.retire();
                            read = Some(job(
                                self.endpoint,
                                self.session.to_owned(),
                                screen.owner.clone(),
                                screen.id,
                                screen.intent,
                                Query::List(kind),
                            ));
                            screen.transition(Page::LoadingList);
                            boundary = true;
                            dirty = true;
                            break;
                        }
                        _ => (),
                    },
                    Page::List => {
                        let rows = screen.visible();
                        let count = rows.len();
                        let step = size.rows.saturating_sub(4).max(1);
                        match bytes {
                            b"\x1b[A" => screen.selected = screen.selected.saturating_sub(1),
                            b"\x1b[B" => {
                                screen.selected = screen
                                    .selected
                                    .saturating_add(1)
                                    .min(count.saturating_sub(1))
                            }
                            b"\x1b[C" => screen.scroll.1 = screen.scroll.1.saturating_add(4),
                            b"\x1b[D" => screen.scroll.1 = screen.scroll.1.saturating_sub(4),
                            b"\x1b[5~" => screen.selected = screen.selected.saturating_sub(step),
                            b"\x1b[6~" => {
                                screen.selected = screen
                                    .selected
                                    .saturating_add(step)
                                    .min(count.saturating_sub(1))
                            }
                            b"\x1b[H" | b"\x1b[1~" => screen.selected = 0,
                            b"\x1b[F" | b"\x1b[4~" => screen.selected = count.saturating_sub(1),
                            b"/" => {
                                screen.input = screen.filter.clone();
                                screen.transition(Page::Filter);
                                boundary = true;
                            }
                            b"p" if adequate
                                && !dirty
                                && rows.get(screen.selected).is_some_and(|r| r.skill) =>
                            {
                                screen.input.clear();
                                screen.transition(Page::Path);
                                boundary = true;
                            }
                            b"\r" | b"\n" if adequate && !dirty => {
                                if let (Some(row), Some(c), Some(deadline), Some(kind)) = (
                                    rows.get(screen.selected),
                                    screen.catalogue.as_ref(),
                                    screen.deadline,
                                    screen.kind,
                                ) {
                                    screen.body_heading = row.text.clone();
                                    let query = Query::Read {
                                        kind,
                                        catalogue: *c.catalogue_id(),
                                        item: row.id,
                                        path: None,
                                        version: row.version.clone(),
                                        deadline,
                                    };
                                    screen.intent = screen.intent.wrapping_add(1);
                                    read = Some(job(
                                        self.endpoint,
                                        self.session.to_owned(),
                                        screen.owner.clone(),
                                        screen.id,
                                        screen.intent,
                                        query,
                                    ));
                                    screen.transition(Page::LoadingBody);
                                    boundary = true;
                                }
                            }
                            _ => (),
                        }
                        dirty = true;
                        if boundary {
                            break;
                        }
                    }
                    Page::Body => {
                        if let Some(editor) = screen.body.as_mut() {
                            let step = size.rows.saturating_sub(4).max(1);
                            match bytes {
                                b"\x1b[A" => {
                                    editor.move_up();
                                }
                                b"\x1b[B" => {
                                    editor.move_down();
                                }
                                b"\x1b[C" => {
                                    editor.move_right();
                                }
                                b"\x1b[D" => {
                                    editor.move_left();
                                }
                                b"\x1b[5~" => {
                                    for _ in 0..step {
                                        editor.move_up();
                                    }
                                }
                                b"\x1b[6~" => {
                                    for _ in 0..step {
                                        editor.move_down();
                                    }
                                }
                                b"\x1b[H" | b"\x1b[1~" => {
                                    editor.goto_line1based(1);
                                    editor.move_home();
                                }
                                b"\x1b[F" | b"\x1b[4~" => {
                                    editor.goto_line1based(usize::MAX);
                                    editor.move_end();
                                }
                                _ => (),
                            }
                            dirty = true;
                        }
                    }
                    _ => (),
                }
            }
            if boundary {
                self.signals.local_inspection_keys.clear();
                if let Some(input) = self.signals.input.as_mut() {
                    input.quarantine_batch_tail();
                }
            }
            if dirty {
                continue;
            }
            tokio::select! {
                result = ReadJob::poll(&mut read) => {
                    read = None;
                    if let Some(completion) = result {
                        if apply_completion(&mut screen, completion, self.inspection_owner().as_ref(), Instant::now()) {
                            boundary = true; dirty = true;
                        }
                    } else { screen.notice = "Read cancelled".into(); screen.transition(Page::Error); boundary = true; dirty = true; }
                }
                _ = async { match screen.deadline { Some(d) => tokio::time::sleep_until(d).await, None => std::future::pending().await } } => {},
                event = self.paused_overlay_event(&mut heartbeat) => match event {
                    Ok(super::OverlayEvent::Exit(exit)) => { drop(read.take()); self.signals.local_inspection_keys.clear(); return Ok(Some(exit)); }
                    Ok(super::OverlayEvent::Redraw | super::OverlayEvent::WaitingChanged) => { dirty = true; }
                    Ok(super::OverlayEvent::Activity) => (),
                    Err(super::Error::Connection(crate::connection::Error::Transport)) => { drop(read.take()); self.signals.local_inspection_keys.clear(); return self.local_workspace_recover(original, tab).await; }
                    Err(e) => return Err(e),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn uuid(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }
    fn owner() -> Owner {
        Owner {
            auth: uuid(1),
            connection_epoch: uuid(2),
            connection_id: uuid(3),
            workspace: uuid(4),
            tab: uuid(5),
            pane: uuid(6),
            run: uuid(7),
            project: Some("/project".into()),
            project_generation: 8,
        }
    }
    fn stamp(revision: u64) -> Stamp {
        Stamp {
            epoch: sodashitsu_apps::Id::parse(&uuid(11).to_string()).unwrap(),
            workspace: sodashitsu_apps::Id::parse(&uuid(4).to_string()).unwrap(),
            revision: sodashitsu_apps::SourceRevision::new(revision).unwrap(),
        }
    }
    fn completion(now: Instant) -> Completion {
        let text = work::Text::parse("hello").unwrap();
        let body = ReadReply::new(
            Id::parse(&uuid(12).to_string()).unwrap(),
            Id::parse(&uuid(13).to_string()).unwrap(),
            None,
            Version::of(b"hello"),
            text,
        )
        .unwrap();
        let _ = now;
        Completion {
            owner: owner(),
            screen: uuid(20),
            intent: 4,
            kind: Kind::Codex,
            before: stamp(1),
            after: stamp(1),
            value: Ok(ResultValue::Body(body)),
        }
    }
    #[test]
    fn adoption_requires_every_owner_and_intent_and_global_revision() {
        let now = Instant::now();
        let c = completion(now);
        let original = owner();
        assert!(accepts(
            &c,
            Some(&original),
            uuid(20),
            4,
            Some(Kind::Codex),
            now,
            Some(now + Duration::from_secs(1))
        ));
        let mut owners = Vec::new();
        let mut x = original.clone();
        x.auth = uuid(21);
        owners.push(x);
        let mut x = original.clone();
        x.connection_epoch = uuid(21);
        owners.push(x);
        let mut x = original.clone();
        x.connection_id = uuid(21);
        owners.push(x);
        let mut x = original.clone();
        x.workspace = uuid(21);
        owners.push(x);
        let mut x = original.clone();
        x.tab = uuid(21);
        owners.push(x);
        let mut x = original.clone();
        x.pane = uuid(21);
        owners.push(x);
        let mut x = original.clone();
        x.run = uuid(21);
        owners.push(x);
        let mut x = original.clone();
        x.project = Some("/other".into());
        owners.push(x);
        let mut x = original.clone();
        x.project_generation += 1;
        owners.push(x);
        for different in owners {
            assert!(!accepts(
                &c,
                Some(&different),
                uuid(20),
                4,
                Some(Kind::Codex),
                now,
                None
            ));
        }
        assert!(!accepts(
            &c,
            None,
            uuid(20),
            4,
            Some(Kind::Codex),
            now,
            None
        ));
        assert!(!accepts(
            &c,
            Some(&original),
            uuid(21),
            4,
            Some(Kind::Codex),
            now,
            None
        ));
        assert!(!accepts(
            &c,
            Some(&original),
            uuid(20),
            5,
            Some(Kind::Codex),
            now,
            None
        ));
        assert!(!accepts(
            &c,
            Some(&original),
            uuid(20),
            4,
            Some(Kind::Claude),
            now,
            None
        ));
        assert!(!accepts(
            &c,
            Some(&original),
            uuid(20),
            4,
            Some(Kind::Codex),
            now,
            Some(now)
        ));
        let mut changed = completion(now);
        changed.after = stamp(2);
        assert!(!accepts(
            &changed,
            Some(&original),
            uuid(20),
            4,
            Some(Kind::Codex),
            now,
            None
        ));
        let mut changed = completion(now);
        changed.after.epoch = sodashitsu_apps::Id::parse(&uuid(22).to_string()).unwrap();
        assert!(!accepts(
            &changed,
            Some(&original),
            uuid(20),
            4,
            Some(Kind::Codex),
            now,
            None
        ));
        let mut changed = completion(now);
        changed.after.workspace = sodashitsu_apps::Id::parse(&uuid(22).to_string()).unwrap();
        assert!(!accepts(
            &changed,
            Some(&original),
            uuid(20),
            4,
            Some(Kind::Codex),
            now,
            None
        ));
    }
    #[test]
    fn expiry_is_fixed_by_both_monotonic_bounds() {
        let start = Instant::now();
        let received = start + Duration::from_secs(2);
        assert_eq!(
            deadline(start, received, 1000, 2000),
            Some(received + Duration::from_secs(1))
        );
        assert_eq!(
            deadline(start, received, 1000, 2_000_000),
            Some(start + Duration::from_millis(work::limits::TTL_MS))
        );
        assert_eq!(deadline(start, received, 2000, 2000), None);
    }
    #[test]
    fn input_respects_utf8_and_never_turns_paste_into_commands() {
        let mut text = String::new();
        let mut pending = Vec::new();
        edit(
            &mut text,
            &mut pending,
            &LocalWorkspaceKey::Key(vec![0xe6]),
            1024,
        );
        edit(
            &mut text,
            &mut pending,
            &LocalWorkspaceKey::Key(vec![0x97, 0xa5]),
            1024,
        );
        assert_eq!(text, "日");
        edit(
            &mut text,
            &mut pending,
            &LocalWorkspaceKey::Paste(b"x\ny".to_vec()),
            1024,
        );
        assert_eq!(text, "日");
        edit(
            &mut text,
            &mut pending,
            &LocalWorkspaceKey::Paste(vec![b'x'; 1024]),
            1024,
        );
        assert_eq!(text, "日");
    }
    #[test]
    fn revision_change_retires_pending_body_in_production_adoption() {
        let now = Instant::now();
        let mut screen = Screen::new(owner());
        screen.id = uuid(20);
        screen.intent = 4;
        screen.kind = Some(Kind::Codex);
        screen.page = Page::LoadingBody;
        screen.deadline = Some(now + Duration::from_secs(10));
        let mut changed = completion(now);
        changed.after = stamp(2);
        assert!(apply_completion(&mut screen, changed, Some(&owner()), now));
        assert!(screen.page == Page::Error);
        assert!(screen.body.is_none());
        assert!(screen.deadline.is_none());
        let mut stale = completion(now);
        stale.intent = 3;
        let message = screen.notice.clone();
        assert!(!apply_completion(&mut screen, stale, Some(&owner()), now));
        assert_eq!(screen.notice, message);
    }
    #[test]
    fn reference_rejections_retire_current_catalogue_authority() {
        let now = Instant::now();
        for code in [
            "work_stale",
            "work_changed",
            "work_unsupported",
            "work_not_found",
            "authentication_required",
            "origin_or_host_rejected",
        ] {
            let mut screen = Screen::new(owner());
            screen.id = uuid(20);
            screen.intent = 4;
            screen.kind = Some(Kind::Codex);
            screen.page = Page::LoadingBody;
            screen.deadline = Some(now + Duration::from_secs(10));
            screen.body_heading = "retired resource".into();
            let mut reply = completion(now);
            reply.value = Err(Failure::Request(WorkspaceError::Rejected(code.into())));
            assert!(apply_completion(&mut screen, reply, Some(&owner()), now));
            assert!(screen.page == Page::Error);
            assert!(screen.deadline.is_none(), "{code}");
            assert!(screen.body_heading.is_empty(), "{code}");
        }
    }

    #[test]
    fn list_selection_and_summary_remain_visible_with_many_rows() {
        let rows: Vec<String> = (0..100)
            .map(|n| format!("Skill {n:08} | project | item {n}"))
            .collect();
        let mut scroll = (0, 0);
        let frame = render::frame_named(
            crate::screen::Size {
                columns: 80,
                rows: 8,
            },
            crate::screen::CursorMode::Cell,
            "Work inspection",
            "List | Codex",
            "keys",
            "partial=true duplicates=2 Limit:1",
            &rows,
            Some(90),
            None,
            &mut scroll,
        );
        assert!(frame.contains("item 90"));
        assert!(frame.contains("partial=true duplicates=2 Limit:1"));
        assert!(scroll.0 > 0);
    }
}
