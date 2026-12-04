//! State for a session tools window, tied to a single source and screen.
use super::local_work::state::Owner as PaneOwner;
use super::local_workspace::editor::Editor;
use super::local_workspace::render;
use crate::{
    connection::session_tools::{Connection, Request},
    input::{LocalWorkspaceKey, Overlay},
};
use serde_json::{Value, json};
use sodashitsu_management_client::{CallError, Method};
use sodashitsu_protocol::session_tools::{Note, NoteFields, Notes, ReportRef};
use std::sync::atomic::Ordering;
use tokio::{
    sync::oneshot,
    time::{Duration, Instant, Interval},
};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Owner {
    pane: PaneOwner,
    screen: Uuid,
    source: ReportRef,
}

pub(super) struct Draft {
    owner: Owner,
    previous: Option<(Uuid, u64)>,
    baseline: NoteFields,
    title: Editor,
    body: Editor,
    tags: Editor,
    group: Editor,
    authority: bool,
    unknown: bool,
}

impl Draft {
    fn new(owner: Owner, note: Option<&Note>) -> Option<Self> {
        let fields = note.map(|n| n.fields.clone()).unwrap_or(NoteFields {
            title: String::new(),
            body: String::new(),
            tags: vec![],
            group: String::new(),
        });
        Some(Self {
            owner,
            previous: note.map(|n| (n.id, n.revision)),
            title: Editor::with_limit(fields.title.clone(), 800)?,
            body: Editor::with_limit(fields.body.clone(), 128 * 1024)?,
            tags: Editor::with_limit(fields.tags.join(", "), 5000)?,
            group: Editor::with_limit(fields.group.clone(), 400)?,
            baseline: fields,
            authority: true,
            unknown: false,
        })
    }
    fn fields(&self) -> NoteFields {
        NoteFields {
            title: self.title.text().into(),
            body: self.body.text().into(),
            tags: self
                .tags
                .text()
                .split([',', '、'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
            group: self.group.text().into(),
        }
    }
    fn dirty(&self) -> bool {
        self.fields() != self.baseline
    }
    fn can_save(&self, owner: &Owner) -> bool {
        self.authority
            && !self.unknown
            && &self.owner == owner
            && self.fields().normalize().is_some()
    }
    fn retire(&mut self) {
        self.authority = false;
    }
}

fn draft_status(draft: &Draft) -> String {
    let mut status = String::new();
    if draft.unknown {
        status.push_str("Unknown ");
    }
    if !draft.authority {
        status.push_str("Retired ");
    }
    if draft.dirty() {
        status.push_str("Unsaved ");
    } else if !draft.unknown && draft.authority {
        status.push_str("Saved ");
    }
    status
}

fn heading(owner: &Owner, todos: bool, draft: Option<&Draft>) -> String {
    let status = draft
        .filter(|_| !todos)
        .map(draft_status)
        .unwrap_or_default();
    let target = draft
        .filter(|_| !todos)
        .map_or(&owner.pane, |d| &d.owner.pane);
    let pane = target.pane.to_string();
    let run = target.run.to_string();
    format!("{status}p:{} r:{}", &pane[..8], &run[..8])
}

fn rows<'a>(notes: &'a Notes, query: &str) -> Vec<&'a Note> {
    let query = query.to_lowercase();
    let mut rows: Vec<_> = notes
        .notes
        .iter()
        .filter(|n| {
            query.is_empty()
                || [&n.fields.title, &n.fields.body, &n.fields.group]
                    .into_iter()
                    .chain(n.fields.tags.iter())
                    .any(|v| v.to_lowercase().contains(&query))
        })
        .collect();
    rows.sort_by(|a, b| {
        a.fields
            .group
            .cmp(&b.fields.group)
            .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
            .then_with(|| a.id.cmp(&b.id))
    });
    rows
}

#[derive(Clone, Copy)]
enum Operation {
    Read,
    Save,
    Delete,
}

#[derive(Debug, PartialEq, Eq)]
enum CloseAction {
    Close,
    Confirm,
    Wait,
}

fn close_action(operation: Option<Operation>, retained: bool) -> CloseAction {
    if matches!(operation, Some(Operation::Save | Operation::Delete)) {
        CloseAction::Wait
    } else if retained {
        CloseAction::Confirm
    } else {
        CloseAction::Close
    }
}
type Pending = (Operation, oneshot::Receiver<Result<Value, CallError>>);

fn mark_unknown(draft: Option<&mut Draft>, operation: Operation, notes: &mut Option<Notes>) {
    if matches!(operation, Operation::Save | Operation::Delete) {
        if let Some(draft) = draft {
            draft.unknown = true;
        }
        *notes = None;
    }
}

fn invalidate_draft(draft: Option<&mut Draft>, operation: Option<Operation>) {
    if let Some(draft) = draft {
        if matches!(operation, Some(Operation::Save | Operation::Delete)) {
            draft.unknown = true;
        }
        draft.retire();
    }
}

fn rejected_notice(
    draft: Option<&mut Draft>,
    operation: Operation,
    code: &str,
    notes: &mut Option<Notes>,
) -> String {
    if code == "outcome_unknown" && matches!(operation, Operation::Save | Operation::Delete) {
        mark_unknown(draft, operation, notes);
        "Outcome unknown; refresh current records".into()
    } else {
        format!("Rejected: {code}")
    }
}

fn failure_notice(
    draft: Option<&mut Draft>,
    operation: Operation,
    error: Option<CallError>,
    notes: &mut Option<Notes>,
) -> String {
    match error {
        Some(CallError::Rejected(code)) => rejected_notice(draft, operation, &code, notes),
        Some(CallError::Unsent) => "Request not sent; try again".into(),
        _ => {
            mark_unknown(draft, operation, notes);
            "Outcome unknown; refresh current records".into()
        }
    }
}

fn adopt_read_if_empty(draft: &mut Option<Draft>, owner: &Owner, notes: &Notes, query: &str) {
    if draft.is_none() {
        *draft = Draft::new(owner.clone(), rows(notes, query).first().copied());
    }
}

fn adopt_selected(
    draft: &mut Option<Draft>,
    owner: &Owner,
    notes: Option<&Notes>,
    query: &str,
    selected: usize,
) {
    if notes.is_none() && draft.as_ref().is_some_and(|d| d.unknown) {
        return;
    }
    let choice = notes.and_then(|n| rows(n, query).get(selected).copied());
    *draft = Draft::new(owner.clone(), choice);
}

fn start(conn: &Connection, method: Method, params: Value, op: Operation) -> Option<Pending> {
    let (reply, receive) = oneshot::channel();
    conn.requests
        .try_send(Request {
            method,
            params,
            reply,
        })
        .ok()?;
    Some((op, receive))
}

impl super::Viewer<'_> {
    pub(super) async fn show_session_tools(
        &mut self,
        todos: bool,
        heartbeat: &mut Interval,
    ) -> Result<Option<super::Exit>, super::Error> {
        let Some(pane) = self.local_work_owner() else {
            return Ok(None);
        };
        let location = json!({"workspace_id":pane.workspace,"pane_id":pane.pane,"run_id":pane.run});
        let Ok((mut conn, watch)) = self
            .endpoint
            .connect_session_tools(self.session, location.clone())
            .await
        else {
            self.signals.local_work.notice =
                "Session tools connection failed; return here and try again".into();
            return Ok(None);
        };
        let source = watch_source(&watch, conn.subscription);
        let Some(source) = source else {
            self.signals.local_work.notice = if watch_has_no_source(&watch, conn.subscription) {
                "No reported session for this pane; return here after a session starts".into()
            } else {
                "Invalid session tools watch response; return here and try again".into()
            };
            return Ok(None);
        };
        let owner = Owner {
            pane,
            screen: Uuid::new_v4(),
            source,
        };
        if let Some(draft) = self.signals.session_tools_draft.as_mut() {
            draft.retire();
        }
        let mut params = location.clone();
        params["source"] = json!(owner.source);
        let mut pending = start(
            &conn,
            if todos {
                Method::AgentSessionTodos
            } else {
                Method::AgentSessionNotes
            },
            params.clone(),
            Operation::Read,
        );
        let mut notes: Option<Notes> = None;
        let mut todo_rows: Vec<String> = vec![];
        let mut query = String::new();
        let mut focus = 0usize;
        let mut selected = 0usize;
        let mut scroll = (0, 0);
        let mut notice = String::new();
        let mut confirm = 0u8;
        let mut refresh = Instant::now() + Duration::from_secs(5);
        let mut boundary = true;
        loop {
            if conn.invalidated.load(Ordering::SeqCst)
                || self.local_work_owner().as_ref() != Some(&owner.pane)
            {
                notes = None;
                todo_rows.clear();
                invalidate_draft(
                    self.signals.session_tools_draft.as_mut(),
                    pending.as_ref().map(|(op, _)| *op),
                );
                notice = "Source or connection changed; draft retained, d discards".into();
            }
            let invalid = conn.invalidated.load(Ordering::SeqCst)
                || self.local_work_owner().as_ref() != Some(&owner.pane);
            let draft = self.signals.session_tools_draft.as_ref();
            let mut lines = if todos {
                todo_rows.clone()
            } else {
                let mut lines = vec![format!("Search: {query}")];
                if let Some(notes) = &notes {
                    lines.extend(rows(notes, &query).iter().map(|n| {
                        format!(
                            "{} [{}] #{}",
                            n.fields.title,
                            n.fields.group,
                            n.fields.tags.join(" #")
                        )
                    }));
                }
                if let Some(d) = draft {
                    lines.extend([
                        format!("Title: {}", d.title.text()),
                        format!("Group: {}", d.group.text()),
                        format!("Tags: {}", d.tags.text()),
                        format!("Body: {}", d.body.text()),
                        format!(
                            "{} {}",
                            draft_status(d),
                            if d.unknown {
                                "Outcome unknown; refresh and select explicitly"
                            } else {
                                ""
                            }
                        ),
                    ]);
                }
                lines
            };
            if lines.is_empty() {
                lines.push("No items".into());
            }
            let size = self.terminal.size().map_err(|_| super::Error::TerminalIo)?;
            let heading = heading(&owner, todos, draft);
            let editor = if !todos && focus == 5 {
                draft.map(|d| &d.body)
            } else {
                None
            };
            let frame = render::frame_named(
                size,
                self.cursor_mode,
                if todos { "Agent ToDo" } else { "Session notes" },
                &heading,
                if todos {
                    "Ctrl+R refresh / Esc close"
                } else {
                    "Tab fields / Ctrl+N new / Ctrl+S save / Ctrl+X delete / Ctrl+R refresh / Esc close"
                },
                &notice,
                &lines,
                (!todos && focus == 1).then_some(selected + 1),
                editor,
                &mut scroll,
            );
            if boundary {
                boundary = false;
                if let Some(exit) = self.write_overlay(&frame, Overlay::LocalWork).await? {
                    return Ok(Some(exit));
                }
            } else if let Some(exit) = self.write(&frame, None).await? {
                return Ok(Some(exit));
            }
            let keys = std::mem::take(&mut self.signals.local_work_keys);
            let mut repaint = false;
            for key in keys {
                let bytes = match &key {
                    LocalWorkspaceKey::Key(b) => b.as_slice(),
                    _ => b"",
                };
                if matches!(key, LocalWorkspaceKey::Cancel | LocalWorkspaceKey::Quit)
                    || bytes == b"\x1b"
                {
                    if confirm != 0 {
                        confirm = 0;
                        notice.clear();
                    } else {
                        let retained = self
                            .signals
                            .session_tools_draft
                            .as_ref()
                            .is_some_and(|d| d.dirty() || d.unknown || !d.authority);
                        match close_action(pending.as_ref().map(|(op, _)| *op), retained) {
                            CloseAction::Wait => notice = "Operation pending".into(),
                            CloseAction::Confirm => {
                                confirm = 1;
                                notice =
                                    "y discard and close / h retain and close / Esc keep editing"
                                        .into();
                            }
                            CloseAction::Close => {
                                self.signals.session_tools_draft = None;
                                return Ok(None);
                            }
                        }
                    }
                    repaint = true;
                    continue;
                }
                if confirm != 0 {
                    if confirm == 1 && bytes == b"h" {
                        if let Some(d) = self.signals.session_tools_draft.as_mut() {
                            d.retire();
                        }
                        return Ok(None);
                    }
                    if bytes == b"y" {
                        if confirm == 1 {
                            self.signals.session_tools_draft = None;
                            return Ok(None);
                        }
                        if confirm == 3 {
                            adopt_selected(
                                &mut self.signals.session_tools_draft,
                                &owner,
                                notes.as_ref(),
                                &query,
                                selected,
                            );
                        }
                        if confirm == 2 && !invalid && pending.is_none() {
                            if let Some(d) = self.signals.session_tools_draft.as_ref() {
                                if let Some((id, revision)) = d.previous {
                                    let mut p = params.clone();
                                    p["previous"] = json!({"id":id,"revision":revision});
                                    pending = start(
                                        &conn,
                                        Method::AgentSessionNoteDelete,
                                        p,
                                        Operation::Delete,
                                    );
                                }
                            }
                        }
                    }
                    confirm = 0;
                    repaint = true;
                    continue;
                }
                if pending.is_some() {
                    continue;
                }
                if invalid
                    && bytes == b"\x12"
                    && self.local_work_owner().as_ref() == Some(&owner.pane)
                {
                    if let Ok((reopened, watch)) = self
                        .endpoint
                        .connect_session_tools(self.session, location.clone())
                        .await
                    {
                        if watch_source(&watch, reopened.subscription).as_ref()
                            == Some(&owner.source)
                            && !reopened.invalidated.load(Ordering::SeqCst)
                            && self.local_work_owner().as_ref() == Some(&owner.pane)
                        {
                            conn = reopened;
                            pending = start(
                                &conn,
                                if todos {
                                    Method::AgentSessionTodos
                                } else {
                                    Method::AgentSessionNotes
                                },
                                params.clone(),
                                Operation::Read,
                            );
                            notice = "Current record requested; select explicitly to adopt".into();
                        }
                    }
                    repaint = true;
                    continue;
                }
                if invalid && bytes == b"d" {
                    self.signals.session_tools_draft = None;
                    repaint = true;
                    continue;
                }
                if invalid {
                    continue;
                }
                match bytes {
                    b"\x12" => {
                        if !todos
                            && self
                                .signals
                                .session_tools_draft
                                .as_ref()
                                .is_some_and(|d| d.dirty() && !d.unknown)
                        {
                            notice = "Unsaved draft; discard before refresh".into();
                        } else {
                            pending = start(
                                &conn,
                                if todos {
                                    Method::AgentSessionTodos
                                } else {
                                    Method::AgentSessionNotes
                                },
                                params.clone(),
                                Operation::Read,
                            );
                        }
                    }
                    b"\x04" if !todos => {
                        confirm = 3;
                        notice =
                            "Discard draft and select current note? y confirms, Esc keeps".into();
                    }
                    b"\x0e" if !todos => {
                        if self
                            .signals
                            .session_tools_draft
                            .as_ref()
                            .is_some_and(|d| d.dirty() || d.unknown || !d.authority)
                        {
                            notice = "Retained draft; Ctrl+D to discard before new".into();
                        } else {
                            self.signals.session_tools_draft = Draft::new(owner.clone(), None);
                            focus = 2;
                        }
                    }
                    b"\x13" if !todos => {
                        if let Some(d) = self
                            .signals
                            .session_tools_draft
                            .as_ref()
                            .filter(|d| d.can_save(&owner))
                        {
                            let mut p = params.clone();
                            p["fields"] = json!(d.fields());
                            if let Some((id, revision)) = d.previous {
                                p["previous"] = json!({"id":id,"revision":revision});
                            }
                            pending =
                                start(&conn, Method::AgentSessionNoteSave, p, Operation::Save);
                        }
                    }
                    b"\x18" if !todos => {
                        if let Some(d) = self
                            .signals
                            .session_tools_draft
                            .as_ref()
                            .filter(|d| d.can_save(&owner) && d.previous.is_some())
                        {
                            confirm = 2;
                            notice = format!(
                                "Delete {} ({})? y confirms, Esc cancels",
                                d.title.text(),
                                d.previous.unwrap().0
                            );
                        }
                    }
                    b"\t" if !todos => focus = (focus + 1) % 6,
                    b"\x1b[Z" if !todos => focus = (focus + 5) % 6,
                    b"\x1b[A" | b"\x1b[B" if !todos && focus == 1 => {
                        if let Some(data) = &notes {
                            let choices = rows(data, &query);
                            let next = if bytes == b"\x1b[A" {
                                selected.saturating_sub(1)
                            } else {
                                (selected + 1).min(choices.len().saturating_sub(1))
                            };
                            if self
                                .signals
                                .session_tools_draft
                                .as_ref()
                                .is_some_and(|d| d.dirty() || d.unknown || !d.authority)
                            {
                                notice =
                                    "Retained draft; Ctrl+D to discard before selecting".into();
                            } else {
                                selected = next;
                                self.signals.session_tools_draft =
                                    Draft::new(owner.clone(), choices.get(selected).copied());
                            }
                        }
                    }
                    b"\x1b[A" if todos => scroll.0 = scroll.0.saturating_sub(1),
                    b"\x1b[B" if todos => {
                        scroll.0 = (scroll.0 + 1).min(lines.len().saturating_sub(1))
                    }
                    _ if !todos && focus == 0 => match &key {
                        LocalWorkspaceKey::Key(b) if b == b"\x7f" => {
                            query.pop();
                        }
                        LocalWorkspaceKey::Key(b) | LocalWorkspaceKey::Paste(b) => {
                            if let Ok(s) = std::str::from_utf8(b) {
                                if query.len() + s.len() <= 1024 && !s.chars().any(char::is_control)
                                {
                                    query.push_str(s);
                                }
                            }
                        }
                        _ => {}
                    },
                    _ if !todos && focus >= 2 => {
                        if let Some(d) = self
                            .signals
                            .session_tools_draft
                            .as_mut()
                            .filter(|d| d.authority && !d.unknown)
                        {
                            let single_line = focus < 5;
                            let allowed = !single_line
                                || match &key {
                                    LocalWorkspaceKey::Paste(b) => {
                                        !b.iter().any(|c| *c == b'\r' || *c == b'\n' || *c == b'\t')
                                    }
                                    LocalWorkspaceKey::Key(b) => b != b"\r" && b != b"\n",
                                    _ => true,
                                };
                            if allowed {
                                let editor = match focus {
                                    2 => &mut d.title,
                                    3 => &mut d.group,
                                    4 => &mut d.tags,
                                    _ => &mut d.body,
                                };
                                super::local_work::edit_document(editor, &key);
                            }
                        }
                    }
                    _ => {}
                }
                repaint = true;
            }
            if repaint {
                continue;
            }
            tokio::select! {
                result = async { match pending.as_mut() { Some((_, rx)) => rx.await.ok(), None => std::future::pending().await } } => {
                    let (op, _) = pending.take().unwrap();
                    if invalid || conn.invalidated.load(Ordering::SeqCst) {
                        notes = None;
                        invalidate_draft(self.signals.session_tools_draft.as_mut(), Some(op));
                        continue;
                    }
                    match result {
                        Some(Ok(value)) if todos => match serde_json::to_vec(&value).ok().and_then(|b| sodashitsu_protocol::session_tools::Todos::parse(&b).ok()).filter(|v| v.source == owner.source) {
                            Some(v) => { todo_rows = v.content.items.iter().map(|item| format!("{:?} {}", item.status, item.text)).collect(); if let Some(reason) = v.content.reason { todo_rows.push(format!("Unavailable: {reason:?}")); } if v.content.partial { todo_rows.push("Partial".into()); } }, None => notice = "Invalid ToDo response".into(),
                        },
                        Some(Ok(value)) => {
                            let parsed = if matches!(op, Operation::Save) { sodashitsu_management_client::parse_session_note_save(value).ok().map(|(n,id)| (n, Some(id))) } else { serde_json::to_vec(&value).ok().and_then(|b| Notes::parse(&b).ok()).map(|n| (n,None)) };
                            if let Some((n, saved)) = parsed.filter(|(n,_)| n.source == owner.source) {
                                if matches!(op, Operation::Save | Operation::Delete) { let note = saved.and_then(|id| n.notes.iter().find(|note| note.id == id)); self.signals.session_tools_draft = Draft::new(owner.clone(), note); }
                                else { adopt_read_if_empty(&mut self.signals.session_tools_draft, &owner, &n, &query); }
                                notes = Some(n); notice.clear();
                            } else { notice = "Invalid notes response; outcome may be unknown".into(); mark_unknown(self.signals.session_tools_draft.as_mut(), op, &mut notes); }
                        }
                        Some(Err(error)) => notice = failure_notice(self.signals.session_tools_draft.as_mut(), op, Some(error), &mut notes),
                        None => notice = failure_notice(self.signals.session_tools_draft.as_mut(), op, None, &mut notes),
                    }
                    refresh = Instant::now() + Duration::from_secs(5); boundary = true;
                }
                _ = conn.changed.recv(), if !invalid => { boundary = true; }
                _ = tokio::time::sleep_until(refresh), if todos && pending.is_none() && !invalid => { pending = start(&conn, Method::AgentSessionTodos, params.clone(), Operation::Read); refresh = Instant::now() + Duration::from_secs(5); }
                event = self.paused_overlay_event(heartbeat) => if let super::OverlayEvent::Exit(exit) = event? { return Ok(Some(exit)); },
            }
        }
    }
}

fn watch_source(watch: &Value, subscription: Uuid) -> Option<ReportRef> {
    let object = watch.as_object().filter(|o| o.len() == 2)?;
    if object.get("subscription_id") != Some(&json!(subscription)) {
        return None;
    }
    let value = object.get("source")?;
    let source: ReportRef = serde_json::from_value(value.clone()).ok()?;
    (source.valid() && json!(source) == *value).then_some(source)
}

fn watch_has_no_source(watch: &Value, subscription: Uuid) -> bool {
    watch.as_object().is_some_and(|object| {
        object.len() == 2
            && object.get("subscription_id") == Some(&json!(subscription))
            && object.get("source") == Some(&Value::Null)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mutation_fixture() -> (Owner, Note, Draft) {
        let owner = Owner {
            pane: PaneOwner {
                auth: Uuid::new_v4(),
                connection_epoch: Uuid::new_v4(),
                connection_id: Uuid::new_v4(),
                workspace: Uuid::new_v4(),
                tab: Uuid::new_v4(),
                pane: Uuid::new_v4(),
                run: Uuid::new_v4(),
                project_generation: 0,
            },
            screen: Uuid::new_v4(),
            source: ReportRef {
                kind: "claude".into(),
                session_id: "session-1".into(),
                report_revision: Uuid::new_v4(),
            },
        };
        let note = Note {
            id: Uuid::new_v4(),
            revision: 7,
            created_at_ms: 0,
            updated_at_ms: 1,
            fields: NoteFields {
                title: "original".into(),
                body: "body".into(),
                tags: vec!["tag".into()],
                group: "group".into(),
            },
        };
        let mut draft = Draft::new(owner.clone(), Some(&note)).unwrap();
        draft.title.insert(" edit");
        (owner, note, draft)
    }

    fn assert_unknown_retained(owner: &Owner, note: &Note, draft: &Draft, fields: &NoteFields) {
        assert_eq!(&draft.fields(), fields);
        assert_eq!(draft.previous, Some((note.id, note.revision)));
        assert_eq!(draft.owner.source, owner.source);
        assert!(draft.unknown);
        assert!(draft_status(draft).contains("Unknown"));
        assert!(!draft.can_save(owner));
    }

    #[test]
    fn server_unknown_mutation_retains_draft_until_explicit_adoption() {
        for op in [Operation::Save, Operation::Delete] {
            let (owner, note, mut draft) = mutation_fixture();
            if matches!(op, Operation::Delete) {
                draft = Draft::new(owner.clone(), Some(&note)).unwrap();
                assert!(!draft.dirty());
            }
            let fields = draft.fields();
            let mut cached = Some(Notes {
                source: owner.source.clone(),
                notes: vec![note.clone()],
            });
            failure_notice(
                Some(&mut draft),
                op,
                Some(CallError::Rejected("outcome_unknown".into())),
                &mut cached,
            );
            assert!(cached.is_none());
            assert_unknown_retained(&owner, &note, &draft, &fields);

            let notes = Notes {
                source: owner.source.clone(),
                notes: vec![note.clone()],
            };
            let mut retained = Some(draft);
            adopt_read_if_empty(&mut retained, &owner, &notes, "");
            assert_unknown_retained(&owner, &note, retained.as_ref().unwrap(), &fields);
            retained = Draft::new(owner.clone(), Some(&note));
            assert!(retained.unwrap().can_save(&owner));
        }
    }

    #[test]
    fn invalidation_of_pending_mutation_retains_unknown_draft() {
        for op in [Operation::Save, Operation::Delete] {
            let (owner, note, mut draft) = mutation_fixture();
            if matches!(op, Operation::Delete) {
                draft = Draft::new(owner.clone(), Some(&note)).unwrap();
                assert!(!draft.dirty());
            }
            let fields = draft.fields();
            invalidate_draft(Some(&mut draft), Some(op));
            assert_unknown_retained(&owner, &note, &draft, &fields);
        }
    }

    #[test]
    fn unknown_requires_fresh_read_before_explicit_adoption() {
        let (owner, note, mut draft) = mutation_fixture();
        let fields = draft.fields();
        draft.unknown = true;
        let mut retained = Some(draft);
        adopt_selected(&mut retained, &owner, None, "", 0);
        assert_unknown_retained(&owner, &note, retained.as_ref().unwrap(), &fields);
        let notes = Notes {
            source: owner.source.clone(),
            notes: vec![note.clone()],
        };
        adopt_read_if_empty(&mut retained, &owner, &notes, "");
        assert_unknown_retained(&owner, &note, retained.as_ref().unwrap(), &fields);
        adopt_selected(&mut retained, &owner, Some(&notes), "", 0);
        assert!(retained.unwrap().can_save(&owner));
    }

    #[test]
    fn read_and_definite_rejection_do_not_mark_unknown() {
        let (owner, _, mut draft) = mutation_fixture();
        let mut notes = None;
        failure_notice(
            Some(&mut draft),
            Operation::Save,
            Some(CallError::Rejected("conflict".into())),
            &mut notes,
        );
        assert!(!draft.unknown);
        assert!(draft.can_save(&owner));
        failure_notice(
            Some(&mut draft),
            Operation::Save,
            Some(CallError::Unsent),
            &mut notes,
        );
        assert!(!draft.unknown);
        assert!(draft.can_save(&owner));
        failure_notice(
            Some(&mut draft),
            Operation::Read,
            Some(CallError::Rejected("outcome_unknown".into())),
            &mut notes,
        );
        assert!(!draft.unknown);
        invalidate_draft(Some(&mut draft), Some(Operation::Read));
        assert!(!draft.unknown);
    }

    #[test]
    fn multiline_editor_keeps_draft_status_and_confirmation_visible() {
        let owner = Owner {
            pane: PaneOwner {
                auth: Uuid::new_v4(),
                connection_epoch: Uuid::new_v4(),
                connection_id: Uuid::new_v4(),
                workspace: Uuid::new_v4(),
                tab: Uuid::new_v4(),
                pane: Uuid::new_v4(),
                run: Uuid::new_v4(),
                project_generation: 0,
            },
            screen: Uuid::new_v4(),
            source: ReportRef {
                kind: "claude".into(),
                session_id: "session-1".into(),
                report_revision: Uuid::new_v4(),
            },
        };
        let mut draft = Draft::new(owner.clone(), None).unwrap();
        draft.title.insert("title");
        draft.body.insert("first\nsecond");
        let frame = |draft: &Draft| {
            render::frame_named(
                crate::screen::Size {
                    columns: 40,
                    rows: 8,
                },
                crate::screen::CursorMode::Cell,
                "Session notes",
                &heading(&owner, false, Some(draft)),
                "help",
                "Confirm? y / Esc",
                &[],
                None,
                Some(&draft.body),
                &mut (0, 0),
            )
        };
        let dirty = frame(&draft);
        assert!(dirty.contains("Unsaved"));
        assert!(dirty.contains("first") && dirty.contains("second"));
        assert!(dirty.contains("Confirm? y / Esc"));
        draft.baseline = draft.fields();
        let saved = frame(&draft);
        assert!(saved.contains("Saved"));
        assert!(saved.contains("first") && saved.contains("second"));
        draft.unknown = true;
        draft.retire();
        let retained = frame(&draft);
        assert!(retained.contains("Unknown Retired"));
        assert!(!retained.contains("Saved"));
    }

    #[test]
    fn draft_cannot_be_reused_after_retirement_or_unknown() {
        let owner = Owner {
            pane: PaneOwner {
                auth: Uuid::new_v4(),
                connection_epoch: Uuid::new_v4(),
                connection_id: Uuid::new_v4(),
                workspace: Uuid::new_v4(),
                tab: Uuid::new_v4(),
                pane: Uuid::new_v4(),
                run: Uuid::new_v4(),
                project_generation: 0,
            },
            screen: Uuid::new_v4(),
            source: ReportRef {
                kind: "claude".into(),
                session_id: "session-1".into(),
                report_revision: Uuid::new_v4(),
            },
        };
        let mut draft = Draft::new(owner.clone(), None).unwrap();
        draft.title.insert("test");
        assert!(draft.can_save(&owner));
        draft.unknown = true;
        assert!(!draft.can_save(&owner));
        draft.unknown = false;
        draft.retire();
        assert!(!draft.can_save(&owner));
        assert!(draft.dirty());
    }

    #[test]
    fn watch_response_requires_matching_subscription_and_exact_source() {
        let sub = Uuid::new_v4();
        let src =
            json!({"kind":"claude","session_id":"session-1","report_revision":Uuid::new_v4()});
        let mut watch = json!({"subscription_id":sub,"source":src});
        assert!(watch_source(&watch, sub).is_some());
        assert!(watch_source(&watch, Uuid::new_v4()).is_none());
        assert!(watch_has_no_source(
            &json!({"subscription_id":sub,"source":null}),
            sub
        ));
        assert!(!watch_has_no_source(
            &json!({"subscription_id":sub,"source":null,"extra":true}),
            sub
        ));
        watch["extra"] = json!(true);
        assert!(watch_source(&watch, sub).is_none());
    }

    #[test]
    fn closing_during_read_preserves_retained_draft_and_mutations_wait() {
        assert_eq!(
            close_action(Some(Operation::Read), true),
            CloseAction::Confirm
        );
        assert_eq!(
            close_action(Some(Operation::Read), false),
            CloseAction::Close
        );
        assert_eq!(close_action(None, true), CloseAction::Confirm);
        assert_eq!(close_action(Some(Operation::Save), true), CloseAction::Wait);
        assert_eq!(
            close_action(Some(Operation::Delete), false),
            CloseAction::Wait
        );
    }

    #[test]
    fn search_matches_body_and_tags_and_sorts_by_group_time_and_id() {
        let source = ReportRef {
            kind: "claude".into(),
            session_id: "session-1".into(),
            report_revision: Uuid::new_v4(),
        };
        let note = |id: u128, group: &str, updated: u64| Note {
            id: Uuid::from_u128(id),
            revision: 1,
            created_at_ms: 0,
            updated_at_ms: updated,
            fields: NoteFields {
                title: "title".into(),
                body: "needle".into(),
                tags: vec!["topic".into()],
                group: group.into(),
            },
        };
        let notes = Notes {
            source,
            notes: vec![
                note(3, "b", 10),
                note(2, "a", 10),
                note(1, "a", 10),
                note(4, "a", 20),
            ],
        };
        let ids: Vec<_> = rows(&notes, "TOPIC").iter().map(|n| n.id).collect();
        assert_eq!(ids, [4, 1, 2, 3].map(Uuid::from_u128));
        assert_eq!(rows(&notes, "needle").len(), 4);
        assert!(rows(&notes, "missing").is_empty());
    }
}
