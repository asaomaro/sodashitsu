//! Normal-session conversation binding and memo UI. Sent work belongs to Signals.
pub(super) mod state;
use super::local_workspace::{editor::Editor, render};
use crate::{
    connection::{Endpoint, local_work::WorkError},
    input::{LocalWorkspaceKey, Overlay},
};
use serde_json::{Value, json};
use sodashitsu_protocol::work_memory as memory;
use sodashitsu_workspace_files::Version;
use state::{Draft, Meta, Outcome, Owner, Persistent};
use std::time::Duration;
use tokio::{task::JoinHandle, time::Instant};
use uuid::Uuid;

pub(super) struct Completion {
    meta: Meta,
    outcome: Outcome,
    checked: bool,
}
#[derive(Default)]
pub(super) struct Background {
    state: Persistent,
    pending: Option<(Meta, JoinHandle<Completion>)>,
    owner: Option<Owner>,
    pub(super) notice: String,
}
impl Background {
    pub(super) async fn poll(&mut self) -> Completion {
        match self.pending.as_mut() {
            Some((meta, job)) => job.await.unwrap_or_else(|_| Completion {
                meta: meta.clone(),
                outcome: Outcome::Unknown,
                checked: false,
            }),
            None => std::future::pending().await,
        }
    }
}
struct ReadJob(JoinHandle<Result<ReadReply, WorkError>>);
impl Drop for ReadJob {
    fn drop(&mut self) {
        self.0.abort();
    }
}
impl ReadJob {
    async fn poll(job: &mut Option<Self>) -> Result<ReadReply, WorkError> {
        match job {
            Some(job) => (&mut job.0).await.unwrap_or(Err(WorkError::Unknown)),
            None => std::future::pending().await,
        }
    }
}
#[derive(Clone)]
struct Context {
    id: Uuid,
    target: Uuid,
    revision: Uuid,
    expires: Instant,
}
impl Context {
    fn from(value: &Value, started: Instant) -> Option<Self> {
        Some(Self {
            id: id(value, "context_id")?,
            target: id(value, "target_workspace_id")?,
            revision: id(value, "revision")?,
            expires: started
                + Duration::from_millis(value.get("expires_in_ms")?.as_u64()?.saturating_sub(25)),
        })
    }
}
struct Observed {
    owner: Owner,
    context: Context,
    name: String,
    text: String,
    version: Option<String>,
}
enum ReadReply {
    Status(Value),
    Candidates(Vec<(Uuid, String)>),
    Prepared(Value),
    Listed(Context, Vec<String>),
    Read(Observed),
    Validated(Uuid),
}
enum Query {
    Validate {
        context: Uuid,
        target: Uuid,
        revision: Uuid,
    },
    Status,
    Candidates,
    Prepare {
        intent: &'static str,
        revision: Option<Uuid>,
        target: Option<Uuid>,
    },
    List(Uuid),
    Read {
        revision: Uuid,
        name: String,
    },
}
fn id(value: &Value, key: &str) -> Option<Uuid> {
    value.get(key)?.as_str()?.parse().ok()
}
fn short(id: Uuid) -> String {
    id.to_string()[..8].to_owned()
}
fn failure(error: WorkError) -> String {
    match error {
        WorkError::NotSent => "Before send: cannot verify target".into(),
        WorkError::Changed => "Source or physical connection changed".into(),
        WorkError::Rejected(code) => format!("Rejected: {code}; refresh explicitly"),
        WorkError::Unknown => "Response unavailable; observe current state explicitly".into(),
    }
}
fn read_job(endpoint: Endpoint, session: String, owner: Owner, query: Query) -> ReadJob {
    ReadJob(tokio::spawn(async move {
        let started = Instant::now();
        let exchange = async {
            let connection = owner.connection_id;
            match query {
                Query::Status => Ok(ReadReply::Status(
                    endpoint
                        .work_binding(&session, connection, owner.body("read"), None)
                        .await?,
                )),
                Query::Candidates => {
                    let document = endpoint
                        .read_selection_state(&session)
                        .await
                        .map_err(|_| WorkError::Unknown)?;
                    let rows = document
                        .snapshot()
                        .workspaces
                        .iter()
                        .filter_map(|w| w.project_dir.as_ref().map(|path| (w.id, path.clone())))
                        .collect();
                    Ok(ReadReply::Candidates(rows))
                }
                Query::Prepare {
                    intent,
                    revision,
                    target,
                } => {
                    let mut body = owner.body("prepare");
                    body["intent"] = json!(intent);
                    body["expected_revision"] = json!(revision);
                    if let Some(target) = target {
                        body["target_workspace_id"] = json!(target);
                    }
                    Ok(ReadReply::Prepared(
                        endpoint
                            .work_binding(&session, connection, body, None)
                            .await?,
                    ))
                }
                Query::Validate {
                    context,
                    target,
                    revision,
                } => {
                    let mut body = owner.body("check");
                    body["context_id"] = json!(context);
                    body["expected_revision"] = json!(revision);
                    endpoint
                        .work_binding(&session, connection, body, Some(target))
                        .await?;
                    Ok(ReadReply::Validated(context))
                }
                Query::List(revision) | Query::Read { revision, .. } => {
                    let mut body = owner.body("prepare");
                    body["intent"] = json!("memory");
                    body["expected_revision"] = json!(revision);
                    let prepared = endpoint
                        .work_binding(&session, connection, body, None)
                        .await?;
                    let context = Context::from(&prepared, started).ok_or(WorkError::Unknown)?;
                    let mut body = owner.body("list");
                    body["context_id"] = json!(context.id);
                    body["binding_revision"] = json!(revision);
                    match query {
                        Query::Read { name, .. } => {
                            body["action"] = json!("read");
                            body["name"] = json!(name);
                            match endpoint.work_memory(&session, connection, body).await? {
                                memory::Reply::Read {
                                    name,
                                    text,
                                    content_version,
                                } => {
                                    // The response may have waited while the live run/report/PJ changed.
                                    verify_observation(&endpoint, &session, &owner, &context)
                                        .await?;
                                    Ok(ReadReply::Read(Observed {
                                        owner,
                                        context,
                                        name: name.as_str().into(),
                                        text: text.as_str().into(),
                                        version: Some(content_version.as_str().into()),
                                    }))
                                }
                                _ => Err(WorkError::Unknown),
                            }
                        }
                        _ => match endpoint.work_memory(&session, connection, body).await? {
                            memory::Reply::Listed(names) => {
                                verify_observation(&endpoint, &session, &owner, &context).await?;
                                Ok(ReadReply::Listed(
                                    context,
                                    names.into_iter().map(|n| n.as_str().to_owned()).collect(),
                                ))
                            }
                            _ => Err(WorkError::Unknown),
                        },
                    }
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(15), exchange)
            .await
            .unwrap_or(Err(WorkError::Unknown))
    }))
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Status,
    Candidates,
    Confirm,
    List,
    Name,
    Read,
    Edit,
    Records,
    RecordDetails,
    Dirty,
    Replace,
    Retained,
    DiscardDraft,
    Invalid,
}
struct Screen {
    id: Uuid,
    owner: Owner,
    page: Page,
    back: Page,
    selected: usize,
    scroll: (usize, usize),
    status: Option<Value>,
    prepared: Option<Value>,
    candidates: Vec<(Uuid, String)>,
    names: Vec<String>,
    context: Option<Context>,
    observed: Option<Observed>,
    input: String,
    notice: String,
}
impl Screen {
    fn new(owner: Owner) -> Self {
        Self {
            id: Uuid::new_v4(),
            owner,
            page: Page::Status,
            back: Page::Status,
            selected: 0,
            scroll: (0, 0),
            status: None,
            prepared: None,
            candidates: vec![],
            names: vec![],
            context: None,
            observed: None,
            input: String::new(),
            notice: String::new(),
        }
    }
    fn revision(&self) -> Option<Uuid> {
        self.status.as_ref().and_then(|v| id(v, "revision"))
    }
    fn bound_revision(&self) -> Option<Uuid> {
        self.status
            .as_ref()
            .filter(|v| v["status"] == "bound")
            .and_then(|v| id(v, "revision"))
    }
    fn transition(&mut self, page: Page) {
        self.page = page;
        self.selected = 0;
        self.scroll = (0, 0);
    }
    fn open_records(&mut self) {
        if !matches!(self.page, Page::Records | Page::RecordDetails) {
            self.back = self.page;
        }
        self.transition(Page::Records);
    }
    fn heading(&self, draft: Option<&Draft>) -> String {
        let owner = if matches!(self.page, Page::Dirty | Page::Retained | Page::DiscardDraft) {
            draft.map(|d| &d.owner).unwrap_or(&self.owner)
        } else {
            &self.owner
        };
        let mut heading = format!(
            "w:{} p:{} r:{}",
            short(owner.workspace),
            short(owner.pane),
            short(owner.run)
        );
        if matches!(self.page, Page::Edit | Page::Dirty | Page::Retained) {
            if let Some(d) = draft {
                heading.push_str(&format!(
                    " ->{} rev:{} {} expected:{}",
                    short(d.target),
                    short(d.binding_revision),
                    d.name,
                    d.expected.as_deref().map(|s| &s[..8]).unwrap_or("new")
                ));
            }
        }
        heading
    }
    fn rows(&self, p: &Persistent) -> Vec<String> {
        match self.page {
            Page::Status => {
                let mut rows = vec![
                    format!("Workspace {}", self.owner.workspace),
                    format!("Pane {} / run {}", self.owner.pane, self.owner.run),
                ];
                if let Some(v) = &self.status {
                    rows.extend([
                        format!(
                            "Status {} / report {} / engine {}",
                            v["status"], v["report_state"], v["engine"]
                        ),
                        format!("Revision {}", v["revision"]),
                        format!(
                            "Target {} {}",
                            v["target_workspace_id"],
                            v.get("stale_reason").unwrap_or(&Value::Null)
                        ),
                    ]);
                }
                rows
            }
            Page::Candidates => self
                .candidates
                .iter()
                .map(|(id, path)| format!("{} {}", id, path))
                .collect(),
            Page::Confirm => self
                .prepared
                .as_ref()
                .map(|v| {
                    vec![
                        format!("{} workspace {}", v["intent"], v["workspace_id"]),
                        format!("Pane {} / run {}", v["pane_id"], v["run_id"]),
                        format!("Expected revision {}", v["expected_revision"]),
                        format!(
                            "Target {}",
                            v.get("project")
                                .and_then(|p| p.get("workspace_id"))
                                .or_else(|| v.get("target_workspace_id"))
                                .unwrap_or(&Value::Null)
                        ),
                        format!(
                            "Project {}",
                            v.get("project")
                                .and_then(|p| p.get("path"))
                                .and_then(Value::as_str)
                                .unwrap_or("(clear existing binding)")
                        ),
                        "y: confirm / n, Esc: cancel (separate key only)".into(),
                    ]
                })
                .unwrap_or_default(),
            Page::List => self.names.clone(),
            Page::Name => vec![format!("Name: {}", self.input)],
            Page::Read => self
                .observed
                .as_ref()
                .map(|o| {
                    vec![format!(
                        "{} / target {} / version {}",
                        o.name,
                        o.context.target,
                        o.version.as_deref().unwrap_or("new")
                    )]
                    .into_iter()
                    .chain(o.text.lines().map(str::to_owned))
                    .collect()
                })
                .unwrap_or_default(),
            Page::Records => p
                .records
                .iter()
                .map(|r| {
                    format!(
                        "{} {} {} p:{} target:{} rev:{}",
                        outcome_label(&r.outcome),
                        r.meta.action,
                        r.meta.name.as_deref().unwrap_or(""),
                        short(r.meta.owner.pane),
                        r.meta.target.map(short).unwrap_or_default(),
                        r.meta.binding_revision.map(short).unwrap_or_default()
                    )
                })
                .chain(p.draft.as_ref().map(|d| {
                    format!(
                        "Draft {} / p:{} unsaved:{} retired:{} (v: view; d: discard...)",
                        d.name,
                        short(d.owner.pane),
                        d.dirty(),
                        !d.authority
                    )
                }))
                .collect(),
            Page::Dirty => vec![
                "Unsaved memo: Enter keeps draft (default)".into(),
                "h: retain with original target and close / d: discard and close".into(),
            ],
            Page::Replace => vec![
                "Replace the existing retained/unsaved draft?".into(),
                "Enter, n, Esc: keep existing / separate y: replace explicitly".into(),
            ],
            Page::Invalid => vec![
                "Source or physical connection changed; old authority retired".into(),
                "r: explicitly select current source / Ctrl+R: records / Esc: close".into(),
            ],
            Page::RecordDetails => p
                .records
                .get(self.selected)
                .map(|r| record_details(&r.meta, &r.outcome))
                .unwrap_or_default(),
            Page::DiscardDraft => p
                .draft
                .as_ref()
                .map(|d| {
                    vec![
                        format!("Discard {} from workspace {}", d.name, d.owner.workspace),
                        format!("Pane {} / run {}", d.owner.pane, d.owner.run),
                        format!("Target {} / binding {}", d.target, d.binding_revision),
                        "Separate y: discard / Enter, n, Esc: retain".into(),
                    ]
                })
                .unwrap_or_default(),
            Page::Edit | Page::Retained => vec![],
        }
    }
    fn help(&self) -> &'static str {
        match self.page {
            Page::Status => {
                "b bind / c clear / m memos / N session notes / T agent ToDo / r refresh / Esc close"
            }
            Page::Candidates => "Up/Down/Page: choose / Enter: prepare / Esc back",
            Page::Confirm => "Separate y: confirm / n, Esc cancel / Enter does not confirm",
            Page::List => "Up/Down/Page: choose / Enter read / n new / Ctrl+R records / Esc back",
            Page::Name => "Enter: new memo / Esc cancel (ASCII portable name, 128 bytes)",
            Page::Read => "e edit / a explicitly adopt / Esc back",
            Page::DiscardDraft => "Separate y: discard draft / Enter, n, Esc: retain",
            Page::Retained => "Read-only retained draft / Esc back",
            Page::Edit => "Ctrl+S: save once / Enter, Tab, paste: text / Ctrl+R records / Esc back",
            Page::RecordDetails => "r: observe current / Esc: records",
            Page::Records => {
                "Enter: details / r: observe current / a: adopt observed / v: retained draft / d: discard record/draft / Esc back"
            }
            Page::Dirty => "Choose explicitly; Enter keeps draft",
            Page::Replace => "Choose explicitly; Enter keeps editing",
            Page::Invalid => "r select current / Ctrl+R records / Esc close",
        }
    }
}

impl super::Viewer<'_> {
    pub(super) fn local_work_owner(&self) -> Option<Owner> {
        if self.signals.remote || self.signals.machine_realm.is_some() {
            return None;
        }
        let scope = self.connection.selection.scope;
        let pane = self.active?;
        let run = self.panes.get(&pane)?.target.run_id;
        Some(Owner {
            auth: self.signals.local_work.state.auth,
            connection_epoch: self.connection_epoch,
            connection_id: self.connection.management_connection_id(),
            workspace: scope.workspace,
            tab: scope.tab,
            pane,
            run,
            project_generation: self.connection.project_generation,
        })
    }
    pub(super) fn observe_local_work_owner(&mut self) {
        let owner = self.local_work_owner();
        let background = &mut self.signals.local_work;
        if background.owner != owner {
            background.state.active_screen = None;
        }
        background.state.retire(owner.as_ref());
        background.owner = owner;
    }
    pub(super) fn accept_local_work(&mut self, completion: Completion) {
        let current = self.local_work_owner();
        let background = &mut self.signals.local_work;
        background.pending = None;
        let label = format!(
            "{} {:?}; Ctrl+R to inspect",
            completion.meta.action, completion.outcome
        );
        let adopted = background.state.record(
            completion.meta,
            completion.outcome,
            completion.checked,
            current.as_ref(),
        );
        background.notice = if adopted {
            "Saved (same context checked)".into()
        } else {
            label
        };
    }
    fn start_local_work(&mut self, meta: Meta, body: Value, memo: bool) -> bool {
        let background = &mut self.signals.local_work;
        if background.pending.is_some() || !background.state.room() {
            background.notice = "Inspect/discard records before another change".into();
            return false;
        }
        let endpoint = self.endpoint;
        let session = self.session.to_owned();
        let job_meta = meta.clone();
        let job = tokio::spawn(async move {
            let connection = meta.owner.connection_id;
            let target = sodashitsu_protocol::pane_invocation::Target {
                pane_id: meta.owner.pane,
                run_id: meta.owner.run,
            };
            let current = endpoint
                .verify_git_run(&session, meta.owner.pane, Some(target))
                .await;
            let result = if !matches!(current, Ok(true)) {
                Err(WorkError::NotSent)
            } else if memo {
                endpoint
                    .work_memory(&session, connection, body)
                    .await
                    .and_then(|reply| match reply {
                        memory::Reply::Written {
                            content_version, ..
                        } => Ok(Some(content_version.as_str().to_owned())),
                        _ => Err(WorkError::Unknown),
                    })
            } else {
                endpoint
                    .work_binding(&session, connection, body, None)
                    .await
                    .map(|_| None)
            };
            let mut checked = false;
            let outcome = match result {
                Ok(version) => {
                    if memo {
                        let mut check = meta.owner.body("check");
                        check["context_id"] = json!(meta.context);
                        check["expected_revision"] = json!(meta.binding_revision);
                        checked = endpoint
                            .work_binding(&session, connection, check, meta.target)
                            .await
                            .is_ok();
                    }
                    Outcome::Committed { version }
                }
                Err(WorkError::NotSent | WorkError::Changed) => Outcome::BeforeSend,
                Err(WorkError::Rejected(code)) => Outcome::Rejected(code),
                Err(WorkError::Unknown) => Outcome::Unknown,
            };
            Completion {
                meta,
                outcome,
                checked,
            }
        });
        background.pending = Some((job_meta, job));
        background.notice = "Sending once; result remains tracked after closing".into();
        true
    }
    pub(super) async fn show_local_work(&mut self) -> Result<Option<super::Exit>, super::Error> {
        let Some(initial) = self.local_work_owner() else {
            if let Some(input) = self.signals.input.as_mut() {
                input.set_priority_notice(Some(std::borrow::Cow::Borrowed(
                    "Select a running local pane before opening work",
                )));
            }
            let exit = self.redraw_after_action().await?;
            self.resume_input()?;
            return Ok(exit);
        };
        let original = self.panes.get(&initial.pane).map(|p| p.target);
        let tab = initial.tab;
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        let mut heartbeat = super::overlay_heartbeat();
        let mut screen = Screen::new(initial);
        self.signals.local_work.state.active_screen = Some(screen.id);
        let mut read = Some(read_job(
            self.endpoint,
            self.session.to_owned(),
            screen.owner.clone(),
            Query::Status,
        ));
        let mut boundary = true;
        loop {
            let current = self.local_work_owner();
            if current.as_ref() != Some(&screen.owner) && screen.page != Page::Invalid {
                read = None;
                screen.context = None;
                screen.prepared = None;
                screen.observed = None;
                self.signals.local_work.state.retire(None);
                if screen.page != Page::Dirty {
                    screen.transition(Page::Invalid);
                }
                boundary = true;
            }
            let size = self.terminal.size().map_err(|_| super::Error::TerminalIo)?;
            let p = &self.signals.local_work.state;
            let heading = screen.heading(p.draft.as_ref());
            let mut adequate =
                size.columns >= 80 && size.rows >= 8 && heading.len() <= size.columns;
            let rows = screen.rows(p);
            if matches!(screen.page, Page::Confirm | Page::DiscardDraft) {
                adequate &= rows.len() <= size.rows.saturating_sub(4)
                    && rows
                        .iter()
                        .all(|row| row.len() <= size.columns.saturating_sub(2));
            }
            let notice = if !adequate {
                "Resize: target must be fully visible before saving"
            } else if read.is_some() {
                "Reading; Esc cancels this read"
            } else if !screen.notice.is_empty() {
                &screen.notice
            } else {
                &self.signals.local_work.notice
            };
            let frame = render::frame_named(
                size,
                self.cursor_mode,
                "Local work",
                &heading,
                screen.help(),
                notice,
                &rows,
                matches!(screen.page, Page::Candidates | Page::List | Page::Records)
                    .then_some(screen.selected),
                (matches!(screen.page, Page::Edit | Page::Retained))
                    .then(|| p.draft.as_ref().map(|d| &d.editor))
                    .flatten(),
                &mut screen.scroll,
            );
            let exit = if boundary {
                boundary = false;
                self.write_overlay(&frame, Overlay::LocalWork).await?
            } else {
                self.write(&frame, None).await?
            };
            if exit.is_some() {
                self.signals.local_work.state.active_screen = None;
                return Ok(exit);
            }
            let keys = std::mem::take(&mut self.signals.local_work_keys);
            let single = keys.len() == 1;
            let mut repaint = false;
            for key in keys {
                let quit = matches!(key, LocalWorkspaceKey::Quit);
                let cancel = matches!(key, LocalWorkspaceKey::Cancel)
                    || matches!(&key,LocalWorkspaceKey::Key(k) if k==b"\x1b"||k==b"\x03");
                let bytes = match &key {
                    LocalWorkspaceKey::Key(k) => k.as_slice(),
                    _ => b"",
                };
                if quit || cancel {
                    read = None;
                    if screen.page == Page::Dirty {
                        screen.transition(dirty_resume_page(
                            &screen,
                            &self.signals.local_work.state,
                            current.as_ref(),
                        ));
                    } else if should_prompt_dirty(
                        &screen,
                        &self.signals.local_work.state,
                        quit,
                        true,
                        bytes,
                    ) {
                        screen.back = Page::Edit;
                        screen.transition(Page::Dirty);
                    } else if quit || matches!(screen.page, Page::Status | Page::Invalid) {
                        self.signals.local_work.state.active_screen = None;
                        if quit {
                            return Ok(Some(super::Exit::Quit));
                        }
                        return self
                            .local_workspace_restore(original, tab, &mut heartbeat)
                            .await;
                    } else {
                        screen.transition(match screen.page {
                            Page::Candidates | Page::Confirm | Page::List => Page::Status,
                            Page::Name | Page::Read => Page::List,
                            Page::Edit => Page::Read,
                            Page::Records => screen.back,
                            Page::Replace => Page::Read,
                            Page::Retained | Page::DiscardDraft | Page::RecordDetails => {
                                Page::Records
                            }
                            _ => Page::Status,
                        });
                    }
                    boundary = true;
                    break;
                }
                if bytes == b"\x12" {
                    read = None;
                    screen.open_records();
                    boundary = true;
                    break;
                }
                if screen.page == Page::Invalid {
                    if bytes == b"r" {
                        if let Some(owner) = current.clone() {
                            screen = Screen::new(owner);
                            self.signals.local_work.state.active_screen = Some(screen.id);
                            read = Some(read_job(
                                self.endpoint,
                                self.session.to_owned(),
                                screen.owner.clone(),
                                Query::Status,
                            ));
                            boundary = true;
                        }
                    }
                    break;
                }
                if screen.page == Page::Status && matches!(bytes, b"N" | b"T") {
                    read = None;
                    screen.notice.clear();
                    self.signals.local_work.notice.clear();
                    if let Some(exit) = self
                        .show_session_tools(bytes == b"T", &mut heartbeat)
                        .await?
                    {
                        return Ok(Some(exit));
                    }
                    boundary = true;
                    break;
                }
                if read.is_some() {
                    continue;
                }
                let mut query = None;
                match screen.page {
                    Page::Status => match bytes {
                        b"r" => query = Some(Query::Status),
                        b"b" if should_prompt_dirty(
                            &screen,
                            &self.signals.local_work.state,
                            false,
                            false,
                            bytes,
                        ) =>
                        {
                            screen.transition(Page::Dirty);
                            boundary = true;
                        }
                        b"b" => {
                            screen.transition(Page::Candidates);
                            query = Some(Query::Candidates);
                            boundary = true;
                        }
                        b"c" if should_prompt_dirty(
                            &screen,
                            &self.signals.local_work.state,
                            false,
                            false,
                            bytes,
                        ) =>
                        {
                            screen.transition(Page::Dirty);
                            boundary = true;
                        }
                        b"c" => {
                            if let Some(revision) = screen.revision() {
                                query = Some(Query::Prepare {
                                    intent: "clear",
                                    revision: Some(revision),
                                    target: None,
                                });
                            }
                        }
                        b"m" => {
                            if let Some(revision) = screen.bound_revision() {
                                query = Some(Query::List(revision));
                            }
                        }
                        _ => {}
                    },
                    Page::Candidates => {
                        move_selection(
                            &mut screen.selected,
                            screen.candidates.len(),
                            bytes,
                            size.rows.saturating_sub(4),
                        );
                        if bytes == b"\r" {
                            if let Some((target, _)) = screen.candidates.get(screen.selected) {
                                query = Some(Query::Prepare {
                                    intent: "set",
                                    revision: screen.revision(),
                                    target: Some(*target),
                                });
                            }
                        }
                    }
                    Page::Confirm => {
                        if bytes == b"n" {
                            screen.prepared = None;
                            screen.transition(Page::Status);
                            boundary = true;
                        } else if bytes == b"y" && single && adequate {
                            if let Some(value) = screen.prepared.take() {
                                let intent = value["intent"].as_str().unwrap_or("");
                                if let (Some(context), Some(revision)) =
                                    (id(&value, "context_id"), value.get("expected_revision"))
                                {
                                    let mut body = screen.owner.body(intent);
                                    body["context_id"] = json!(context);
                                    body["expected_revision"] = revision.clone();
                                    let target =
                                        value.get("project").and_then(|v| id(v, "workspace_id"));
                                    if let Some(target) = target {
                                        body["target_workspace_id"] = json!(target);
                                    }
                                    let meta = Meta {
                                        owner: screen.owner.clone(),
                                        screen: screen.id,
                                        context,
                                        target,
                                        binding_revision: revision
                                            .as_str()
                                            .and_then(|s| s.parse().ok()),
                                        name: None,
                                        expected: None,
                                        submitted_sha256: None,
                                        draft_generation: None,
                                        edit_revision: 0,
                                        action: intent.into(),
                                    };
                                    if self.local_work_owner().as_ref() == Some(&screen.owner) {
                                        if self.start_local_work(meta, body, false) {
                                            screen.notice.clear();
                                        }
                                    }
                                }
                            }
                            screen.transition(Page::Status);
                            boundary = true;
                        }
                    }
                    Page::List => {
                        move_selection(
                            &mut screen.selected,
                            screen.names.len(),
                            bytes,
                            size.rows.saturating_sub(4),
                        );
                        if bytes == b"\r" {
                            if let (Some(context), Some(name)) =
                                (&screen.context, screen.names.get(screen.selected))
                            {
                                query = Some(Query::Read {
                                    revision: context.revision,
                                    name: name.clone(),
                                });
                            }
                        } else if bytes == b"n" {
                            screen.input.clear();
                            screen.transition(Page::Name);
                            boundary = true;
                        }
                    }
                    Page::Name => {
                        if bytes == b"\r" {
                            if memory::Name::new(screen.input.clone()).is_ok() {
                                if let Some(context) = screen.context.clone() {
                                    screen.observed = Some(Observed {
                                        owner: screen.owner.clone(),
                                        context,
                                        name: screen.input.clone(),
                                        text: String::new(),
                                        version: None,
                                    });
                                    query = request_adoption(
                                        &mut screen,
                                        &mut self.signals.local_work.state,
                                    );
                                    boundary = true;
                                }
                            } else {
                                screen.notice = "Invalid portable memo name".into();
                            }
                        } else {
                            edit_name(&mut screen.input, &key);
                        }
                    }
                    Page::Read => {
                        if bytes == b"e" || bytes == b"a" {
                            query =
                                request_adoption(&mut screen, &mut self.signals.local_work.state);
                            boundary = true;
                        }
                    }
                    Page::Replace => {
                        if bytes == b"y" && single && adequate {
                            query = adoption_query(&screen);
                            boundary = true;
                        } else if bytes == b"n" || bytes == b"\r" {
                            screen.transition(Page::Read);
                            boundary = true;
                        }
                    }
                    Page::Edit => {
                        if bytes == b"\x13" {
                            if adequate
                                && self.local_work_owner().as_ref() == Some(&screen.owner)
                                && self.signals.local_work.pending.is_none()
                                && self.signals.local_work.state.room()
                            {
                                if let Some(d) =
                                    self.signals.local_work.state.draft.as_ref().filter(|d| {
                                        d.can_save()
                                            && d.owner == screen.owner
                                            && d.screen == screen.id
                                    })
                                {
                                    let mut body = d.owner.body("write");
                                    body["context_id"] = json!(d.context);
                                    body["binding_revision"] = json!(d.binding_revision);
                                    body["name"] = json!(d.name);
                                    body["expected_version"] = json!(d.expected);
                                    body["text"] = json!(d.editor.text());
                                    let meta = Meta {
                                        owner: d.owner.clone(),
                                        screen: screen.id,
                                        context: d.context,
                                        target: Some(d.target),
                                        binding_revision: Some(d.binding_revision),
                                        name: Some(d.name.clone()),
                                        expected: d.expected.clone(),
                                        submitted_sha256: Some(
                                            Version::of(d.editor.text().as_bytes()).as_str().into(),
                                        ),
                                        draft_generation: Some(d.generation),
                                        edit_revision: d.revision,
                                        action: "write".into(),
                                    };
                                    if self.start_local_work(meta, body, true) {
                                        screen.notice.clear();
                                        self.signals
                                            .local_work
                                            .state
                                            .draft
                                            .as_mut()
                                            .unwrap()
                                            .attempted = true;
                                    }
                                }
                            } else {
                                screen.notice =
                                    "Save unavailable: inspect records, verify target or resize"
                                        .into();
                            }
                        } else if let Some(d) =
                            self.signals.local_work.state.draft.as_mut().filter(|d| {
                                d.authority && d.owner == screen.owner && d.screen == screen.id
                            })
                        {
                            if edit_document(&mut d.editor, &key) {
                                d.changed();
                            }
                        }
                    }
                    Page::Records | Page::RecordDetails => {
                        let p = &mut self.signals.local_work.state;
                        if screen.page == Page::Records {
                            move_selection(
                                &mut screen.selected,
                                p.records.len() + usize::from(p.draft.is_some()),
                                bytes,
                                size.rows.saturating_sub(4),
                            );
                        }
                        if bytes == b"\r"
                            && screen.page == Page::Records
                            && screen.selected < p.records.len()
                        {
                            screen.page = Page::RecordDetails;
                            boundary = true;
                        } else if bytes == b"r" {
                            if let Some(record) = p.records.get(screen.selected) {
                                let m = &record.meta;
                                if (m.owner.workspace, m.owner.pane, m.owner.run)
                                    == (screen.owner.workspace, screen.owner.pane, screen.owner.run)
                                {
                                    if let (Some(revision), Some(name)) =
                                        (m.binding_revision, m.name.clone())
                                    {
                                        query = Some(Query::Read { revision, name });
                                    } else {
                                        query = Some(Query::Status);
                                    }
                                } else {
                                    screen.notice="Record belongs to another source; reselect its pane explicitly".into();
                                }
                            }
                        } else if bytes == b"a" {
                            query = request_adoption(&mut screen, p);
                            boundary = true;
                        } else if bytes == b"d" && single {
                            boundary = request_record_discard(
                                &mut screen,
                                p,
                                self.signals.local_work.pending.is_some(),
                            );
                        } else if bytes == b"v" {
                            // Retained text is rendered through the same safe editor, with no write authority.
                            if p.draft.is_some() {
                                screen.transition(Page::Retained);
                                boundary = true;
                            }
                        }
                    }
                    Page::Dirty => {
                        if bytes == b"\r" {
                            screen.transition(dirty_resume_page(
                                &screen,
                                &self.signals.local_work.state,
                                current.as_ref(),
                            ));
                            boundary = true;
                        } else if bytes == b"h" || bytes == b"d" {
                            if bytes == b"d" {
                                self.signals.local_work.state.draft = None;
                            }
                            self.signals.local_work.state.active_screen = None;
                            return self
                                .local_workspace_restore(original, tab, &mut heartbeat)
                                .await;
                        }
                    }
                    Page::DiscardDraft => {
                        if confirm_discard(
                            &mut screen,
                            &mut self.signals.local_work.state,
                            bytes,
                            single,
                            adequate,
                        ) {
                            boundary = true;
                        }
                    }
                    Page::Retained | Page::Invalid => {}
                }
                if let Some(query) = query {
                    screen.notice.clear();
                    if !matches!(query, Query::Validate { .. }) {
                        screen.observed = None;
                    }
                    read = Some(read_job(
                        self.endpoint,
                        self.session.to_owned(),
                        screen.owner.clone(),
                        query,
                    ));
                    boundary = true;
                }
                if boundary {
                    if let Some(input) = self.signals.input.as_mut() {
                        input.quarantine_batch_tail();
                    }
                    break;
                }
                repaint = true;
            }
            if repaint || boundary {
                continue;
            }
            tokio::select! {
                result=ReadJob::poll(&mut read)=>{
                    read=None;
                    if self.local_work_owner().as_ref()!=Some(&screen.owner){continue;}
                    match result {
                        Ok(ReadReply::Validated(context))=>{if screen.observed.as_ref().is_some_and(|o|o.context.id==context){adopt_observed(&mut screen,&mut self.signals.local_work.state);}},
                        Ok(ReadReply::Status(value))=>{screen.status=Some(value);screen.transition(Page::Status);},
                        Ok(ReadReply::Candidates(rows))=>{screen.candidates=rows;screen.transition(Page::Candidates);},
                        Ok(ReadReply::Prepared(value))=>{screen.prepared=Some(value);screen.transition(Page::Confirm);},
                        Ok(ReadReply::Listed(context,names))=>{screen.context=Some(context);screen.names=names;screen.transition(Page::List);},
                        Ok(ReadReply::Read(observed))=>{screen.observed=Some(observed);screen.transition(Page::Read);},
                        Err(WorkError::Changed)=>{screen.observed=None;screen.context=None;screen.prepared=None;self.signals.local_work.state.retire(None);screen.transition(Page::Invalid);},
                        Err(error)=>{screen.notice=failure(error);},
                    }
                    boundary=true;
                }
                event=self.paused_overlay_event(&mut heartbeat)=>match event {
                    Ok(super::OverlayEvent::Exit(exit))=>{self.signals.local_work.state.active_screen=None;return Ok(Some(exit));},
                    Ok(_)=>{},
                    Err(super::Error::Connection(crate::connection::Error::Transport))=>{self.signals.local_work.state.retire(None);drop(read.take());return self.local_work_recover(original,tab).await;},
                    Err(error)=>{self.signals.local_work.state.retire(None);return Err(error);}
                }
            }
        }
    }
}
fn move_selection(selected: &mut usize, len: usize, key: &[u8], page: usize) {
    let step = page.max(1);
    match key {
        b"\x1b[A" => *selected = selected.saturating_sub(1),
        b"\x1b[B" => *selected = selected.saturating_add(1).min(len.saturating_sub(1)),
        b"\x1b[5~" => *selected = selected.saturating_sub(step),
        b"\x1b[6~" => *selected = selected.saturating_add(step).min(len.saturating_sub(1)),
        _ => {}
    }
}
fn edit_name(input: &mut String, key: &LocalWorkspaceKey) {
    match key {
        LocalWorkspaceKey::Key(bytes) if bytes == b"\x7f" || bytes == b"\x08" => {
            input.pop();
        }
        LocalWorkspaceKey::Key(bytes) | LocalWorkspaceKey::Paste(bytes) => {
            if let Ok(value) = std::str::from_utf8(bytes) {
                if input.len() + value.len() <= memory::NAME_BYTES
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                {
                    input.push_str(value);
                }
            }
        }
        _ => {}
    }
}
pub(super) fn edit_document(editor: &mut Editor, key: &LocalWorkspaceKey) -> bool {
    match key {
        LocalWorkspaceKey::Paste(bytes) => {
            std::str::from_utf8(bytes).is_ok_and(|s| editor.insert(s))
        }
        LocalWorkspaceKey::Key(bytes) => match bytes.as_slice() {
            b"\r" => editor.newline(),
            b"\t" => editor.insert("\t"),
            b"\x7f" | b"\x08" => editor.backspace(),
            b"\x1b[3~" => editor.delete(),
            b"\x1b[A" => {
                editor.move_up();
                false
            }
            b"\x1b[B" => {
                editor.move_down();
                false
            }
            b"\x1b[C" => {
                editor.move_right();
                false
            }
            b"\x1b[D" => {
                editor.move_left();
                false
            }
            b"\x1b[H" | b"\x1b[1~" => {
                editor.move_home();
                false
            }
            b"\x1b[F" | b"\x1b[4~" => {
                editor.move_end();
                false
            }
            _ => std::str::from_utf8(bytes)
                .is_ok_and(|s| !s.chars().any(char::is_control) && editor.insert(s)),
        },
        _ => false,
    }
}
// Only the draft owned by this live screen can return to its editor. Retired
// drafts from another screen remain accessible through Records instead.
fn should_prompt_dirty(
    screen: &Screen,
    p: &Persistent,
    quit: bool,
    cancel: bool,
    bytes: &[u8],
) -> bool {
    if quit && p.draft.as_ref().is_some_and(Draft::dirty) {
        return true;
    }
    let leaving = cancel && matches!(screen.page, Page::Edit | Page::Status);
    let changing_target = screen.page == Page::Status && matches!(bytes, b"b" | b"c");
    (leaving || changing_target) && needs_dirty_decision(screen, p)
}
fn needs_dirty_decision(screen: &Screen, p: &Persistent) -> bool {
    screen.page != Page::Invalid
        && p.draft.as_ref().is_some_and(|d| {
            d.screen == screen.id && d.owner == screen.owner && d.authority && d.dirty()
        })
}
fn dirty_resume_page(screen: &Screen, p: &Persistent, current: Option<&Owner>) -> Page {
    if current != Some(&screen.owner) {
        Page::Invalid
    } else if p
        .draft
        .as_ref()
        .is_some_and(|d| d.owner == screen.owner && d.screen == screen.id && d.authority)
    {
        Page::Edit
    } else {
        Page::Retained
    }
}
fn request_adoption(screen: &mut Screen, p: &mut Persistent) -> Option<Query> {
    if screen.observed.is_none() {
        screen.notice = "Observe a current memo first".into();
        return None;
    }
    if p.draft
        .as_ref()
        .is_some_and(|d| d.dirty() || !d.authority || d.attempted)
    {
        screen.transition(Page::Replace);
        None
    } else {
        adoption_query(screen)
    }
}
fn adoption_query(screen: &Screen) -> Option<Query> {
    let o = screen.observed.as_ref()?;
    (o.owner == screen.owner && Instant::now() < o.context.expires).then_some(Query::Validate {
        context: o.context.id,
        target: o.context.target,
        revision: o.context.revision,
    })
}
fn adopt_observed(screen: &mut Screen, p: &mut Persistent) {
    let Some(o) = screen.observed.as_ref() else {
        return;
    };
    if o.owner != screen.owner || Instant::now() >= o.context.expires {
        screen.notice = "Observation expired; read again".into();
        return;
    }
    p.draft = Draft::new(
        o.owner.clone(),
        screen.id,
        o.context.id,
        o.context.target,
        o.context.revision,
        o.name.clone(),
        o.text.clone(),
        o.version.clone(),
        o.context.expires,
    );
    if p.draft.is_some() {
        screen.transition(Page::Edit);
    }
}

fn confirm_discard(
    screen: &mut Screen,
    p: &mut Persistent,
    key: &[u8],
    single: bool,
    adequate: bool,
) -> bool {
    if key == b"y" && single && adequate {
        p.draft = None;
        screen.transition(Page::Records);
        true
    } else if key == b"n" || key == b"\r" {
        screen.transition(Page::Records);
        true
    } else {
        false
    }
}

fn request_record_discard(screen: &mut Screen, p: &mut Persistent, pending: bool) -> bool {
    if screen.selected < p.records.len() {
        p.records.remove(screen.selected);
        screen.selected = screen.selected.min(p.records.len().saturating_sub(1));
        false
    } else if !pending && p.draft.is_some() {
        screen.transition(Page::DiscardDraft);
        true
    } else {
        false
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (Screen, Persistent) {
        let owner = Owner {
            auth: Uuid::new_v4(),
            connection_epoch: Uuid::new_v4(),
            connection_id: Uuid::new_v4(),
            workspace: Uuid::new_v4(),
            tab: Uuid::new_v4(),
            pane: Uuid::new_v4(),
            run: Uuid::new_v4(),
            project_generation: 0,
        };
        let mut screen = Screen::new(owner.clone());
        screen.page = Page::Records;
        let mut p = Persistent::default();
        let mut draft = Draft::new(
            owner,
            screen.id,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            "MEMORY.md".into(),
            "raw\r\n日本語\t".into(),
            None,
            Instant::now() + Duration::from_secs(60),
        )
        .unwrap();
        draft.editor.insert("unsaved");
        p.draft = Some(draft);
        (screen, p)
    }
    #[test]
    fn dirty_decision_only_applies_to_the_live_screen_owner() {
        let (mut screen, mut p) = fixture();
        screen.page = Page::Status;
        for key in [b"\x1b".as_slice(), b"b", b"c"] {
            assert!(should_prompt_dirty(&screen, &p, false, key == b"\x1b", key));
        }
        assert!(!should_prompt_dirty(&screen, &p, false, false, b"m"));
        screen.page = Page::Invalid;
        assert!(!needs_dirty_decision(&screen, &p));
        screen.page = Page::Status;
        screen.owner.run = Uuid::new_v4();
        assert!(!needs_dirty_decision(&screen, &p));
        screen.owner = p.draft.as_ref().unwrap().owner.clone();
        p.draft.as_mut().unwrap().authority = false;
        assert!(!needs_dirty_decision(&screen, &p));
        p.draft.as_mut().unwrap().authority = true;
        screen.id = Uuid::new_v4();
        assert!(!needs_dirty_decision(&screen, &p));
    }
    #[test]
    fn quit_guards_retired_drafts_and_resume_never_revives_authority() {
        let (mut screen, mut p) = fixture();
        let owner = screen.owner.clone();
        assert!(dirty_resume_page(&screen, &p, Some(&owner)) == Page::Edit);
        p.draft.as_mut().unwrap().authority = false;
        screen.id = Uuid::new_v4();
        screen.page = Page::Invalid;
        assert!(should_prompt_dirty(&screen, &p, true, true, b""));
        assert!(!should_prompt_dirty(&screen, &p, false, true, b"\x1b"));
        assert!(dirty_resume_page(&screen, &p, Some(&owner)) == Page::Retained);
        let mut other = owner.clone();
        other.run = Uuid::new_v4();
        other.pane = Uuid::new_v4();
        assert!(dirty_resume_page(&screen, &p, Some(&other)) == Page::Invalid);
        screen.owner = other.clone();
        assert!(should_prompt_dirty(&screen, &p, true, true, b""));
        assert!(dirty_resume_page(&screen, &p, Some(&other)) == Page::Retained);
        screen.page = Page::Dirty;
        assert!(
            screen
                .heading(p.draft.as_ref())
                .contains(&short(owner.pane))
        );
    }
    #[test]
    fn visible_unsaved_draft_requires_fresh_visible_confirmation_before_discard() {
        let (mut screen, mut p) = fixture();
        assert!(screen.rows(&p).last().unwrap().contains("MEMORY.md"));
        assert!(request_record_discard(&mut screen, &mut p, false));
        assert!(p.draft.is_some());
        assert!(screen.page == Page::DiscardDraft);
        for (key, single, adequate) in [
            (b"y".as_slice(), false, true),
            (b"y", true, false),
            (b"", true, true),
        ] {
            assert!(!confirm_discard(&mut screen, &mut p, key, single, adequate));
            assert!(p.draft.is_some());
        }
        assert!(confirm_discard(&mut screen, &mut p, b"\r", true, true));
        assert!(p.draft.is_some());
        request_record_discard(&mut screen, &mut p, false);
        assert!(confirm_discard(&mut screen, &mut p, b"y", true, true));
        assert!(p.draft.is_none());
    }
    #[test]
    fn pending_change_keeps_draft_and_raw_editor_preserves_bytes() {
        let (mut screen, mut p) = fixture();
        assert!(!request_record_discard(&mut screen, &mut p, true));
        let d = p.draft.as_mut().unwrap();
        let before = d.editor.text().to_owned();
        assert!(!edit_document(
            &mut d.editor,
            &LocalWorkspaceKey::Paste(vec![0xff])
        ));
        assert_eq!(d.editor.text(), before);
        assert!(edit_document(
            &mut d.editor,
            &LocalWorkspaceKey::Paste("次\r\n\t".as_bytes().to_vec())
        ));
        assert!(d.editor.text().contains("次\r\n\t"));
    }
    #[test]
    fn repeated_record_open_keeps_the_original_return_page() {
        let (mut screen, _) = fixture();
        screen.page = Page::Edit;
        screen.open_records();
        assert!(screen.back == Page::Edit);
        screen.open_records();
        assert!(screen.back == Page::Edit);
        screen.page = Page::RecordDetails;
        screen.open_records();
        assert!(screen.back == Page::Edit);
        screen.transition(screen.back);
        assert!(screen.page == Page::Edit);
    }
    #[test]
    fn retained_header_and_record_details_keep_the_original_identity() {
        let (mut screen, p) = fixture();
        let draft = p.draft.as_ref().unwrap();
        let old = short(draft.owner.pane);
        screen.owner.pane = Uuid::new_v4();
        screen.page = Page::Retained;
        assert!(screen.heading(p.draft.as_ref()).contains(&old));
        let hash = "0123456789abcdef".repeat(4);
        let meta = Meta {
            owner: draft.owner.clone(),
            screen: screen.id,
            context: draft.context,
            target: Some(draft.target),
            binding_revision: Some(draft.binding_revision),
            name: Some(draft.name.clone()),
            expected: Some(hash.clone()),
            submitted_sha256: Some(hash.clone()),
            draft_generation: Some(draft.generation),
            edit_revision: 0,
            action: "write".into(),
        };
        let details = record_details(&meta, &Outcome::Unknown).join("\n");
        assert!(details.contains(&draft.owner.pane.to_string()));
        assert!(details.contains(&hash));
        assert!(details.contains("Unknown"));
        assert!(!details.contains(draft.editor.text()));
    }
    #[test]
    fn explicit_observation_adoption_waits_for_server_check_and_rejects_old_owner() {
        let (mut screen, mut p) = fixture();
        let d = p.draft.take().unwrap();
        let context = Context {
            id: d.context,
            target: d.target,
            revision: d.binding_revision,
            expires: d.expires,
        };
        screen.observed = Some(Observed {
            owner: screen.owner.clone(),
            context,
            name: d.name,
            text: d.original,
            version: d.expected,
        });
        assert!(matches!(
            request_adoption(&mut screen, &mut p),
            Some(Query::Validate { .. })
        ));
        assert!(
            p.draft.is_none(),
            "a read observation is not authority before check"
        );
        screen.owner.connection_epoch = Uuid::new_v4();
        assert!(adoption_query(&screen).is_none());
        screen.owner = screen.observed.as_ref().unwrap().owner.clone();
        screen.observed.as_mut().unwrap().context.expires = Instant::now();
        assert!(adoption_query(&screen).is_none());
    }
}

fn outcome_label(outcome: &Outcome) -> String {
    match outcome {
        Outcome::BeforeSend => "Before send".into(),
        Outcome::Rejected(code) => format!("Rejected {code}"),
        Outcome::Unknown => "Unknown".into(),
        Outcome::Committed { .. } => "Committed".into(),
    }
}
fn record_details(m: &Meta, outcome: &Outcome) -> Vec<String> {
    vec![
        format!("{} {}", m.action, outcome_label(outcome)),
        format!("Workspace {}", m.owner.workspace),
        format!("Pane {}", m.owner.pane),
        format!("Run {}", m.owner.run),
        format!("Connection {}", m.owner.connection_id),
        format!("Physical epoch {}", m.owner.connection_epoch),
        format!("Context {}", m.context),
        format!(
            "Target {}",
            m.target.map(|v| v.to_string()).unwrap_or_default()
        ),
        format!(
            "Binding revision {}",
            m.binding_revision
                .map(|v| v.to_string())
                .unwrap_or_default()
        ),
        format!("Name {}", m.name.as_deref().unwrap_or("")),
        format!(
            "Expected content {}",
            m.expected.as_deref().unwrap_or("new")
        ),
        format!(
            "Submitted SHA256 {}",
            m.submitted_sha256.as_deref().unwrap_or("")
        ),
        format!("Result {:?}", outcome),
    ]
}

async fn verify_observation(
    endpoint: &Endpoint,
    session: &str,
    owner: &Owner,
    context: &Context,
) -> Result<(), WorkError> {
    let target = sodashitsu_protocol::pane_invocation::Target {
        pane_id: owner.pane,
        run_id: owner.run,
    };
    match endpoint
        .verify_git_run(session, owner.pane, Some(target))
        .await
    {
        Ok(true) => {}
        Ok(false) => return Err(WorkError::Changed),
        Err(_) => return Err(WorkError::Unknown),
    }
    let mut check = owner.body("check");
    check["context_id"] = json!(context.id);
    check["expected_revision"] = json!(context.revision);
    endpoint
        .work_binding(session, owner.connection_id, check, Some(context.target))
        .await
        .map(|_| ())
        .map_err(|error| match error {
            WorkError::Rejected(ref code)
                if matches!(
                    code.as_str(),
                    "work_changed" | "work_stale" | "work_not_found"
                ) =>
            {
                WorkError::Changed
            }
            other => other,
        })
}
impl super::Viewer<'_> {
    async fn local_work_recover(
        &mut self,
        original: Option<sodashitsu_protocol::pane_invocation::Target>,
        tab: Uuid,
    ) -> Result<Option<super::Exit>, super::Error> {
        self.signals.local_work.state.retire(None);
        self.signals.local_work_keys.clear();
        if let Some(input) = self.signals.input.as_mut() {
            input.begin_switch();
        }
        self.overlay_restore_by = None;
        let endpoint = self.endpoint;
        let session = self.session;
        let mut replacement = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                replacement = Some(
                    tokio::time::timeout(
                        super::RECONNECT_TIME,
                        super::retry_transport(async || endpoint.connect_tab(tab, session).await),
                    )
                    .await
                    .map_err(|_| super::Error::ReconnectTimeout)??,
                );
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let mut next = replacement.ok_or(crate::connection::Error::Protocol)?;
        let same = original.is_some_and(|target| next.targets().any(|current| current == target));
        if same {
            next.initial_focus = original.unwrap().pane_id;
        }
        self.display_tab(next, false, !same).await
    }
}
