//! One paced management connection for a tab and its selected runs.
use super::{
    ClipboardTarget, Endpoint, Error, INPUT_REQUEST_BYTES, OPEN_DEADLINE, PendingInput,
    SessionDocument, Socket, Subscribed, Welcome, decode, json, load_state, loopback,
    pane_input_request, parse_document, parse_id, read_text, receive_reply, response, send_json,
};
use crate::{
    navigation::{Cycle, TabMove, TabScope, WorkspaceChoice, collect, workspace_choices},
    projection::FrameKind,
};
use futures_util::SinkExt;
use serde::Deserialize;
use serde_json::value::RawValue;
use sodashitsu_domain::Layout;
use sodashitsu_protocol::notifications::{
    self, Status,
    live::{self, LiveNotice},
};
use sodashitsu_protocol::pane_invocation::Target;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
    time::Duration,
};
use tokio::time::{Instant, timeout};
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes};
use uuid::Uuid;

mod inbox;
mod waiting;
pub(crate) use inbox::InboxStatus;
use waiting::Waiting;
pub(crate) use waiting::{DecisionDisplay, WaitingLabel};
mod graph;
pub(crate) use graph::{receipt_advances, receipt_matches};
mod questions;
pub(crate) use questions::Question;
use questions::Questions;

const MAX_SUBSCRIPTIONS: usize = 64;
// Match the paced control lane already used by the Vue client.
const CONTROL_SPACING: Duration = Duration::from_millis(80);
const WRITE_TIME: Duration = Duration::from_millis(600);
const REPLY_TIME: Duration = Duration::from_secs(3);
const FIRST_PROJECTION_TIME: Duration = Duration::from_secs(5);

fn sort_inbox(rows: &mut [LiveNotice]) {
    rows.sort_by(|a, b| {
        b.notice
            .occurred_at
            .cmp(&a.notice.occurred_at)
            .then_with(|| a.notice.notice_id.cmp(&b.notice.notice_id))
    });
}

fn project_dir(document: &SessionDocument, workspace: Uuid) -> Result<Option<String>, Error> {
    document
        .snapshot()
        .workspaces
        .iter()
        .find(|w| w.id == workspace)
        .map(|w| w.project_dir.clone())
        .ok_or(Error::TabUnavailable)
}

fn snapshot_focus(document: &SessionDocument) -> Option<(Uuid, Uuid, Uuid)> {
    document
        .snapshot()
        .focus
        .as_ref()
        .map(|f| (f.workspace_id, f.tab_id, f.pane_id))
}

fn tab_label(document: &SessionDocument, scope: TabScope) -> Result<String, Error> {
    document
        .snapshot()
        .workspaces
        .iter()
        .find(|workspace| workspace.id == scope.workspace)
        .and_then(|workspace| workspace.tabs.iter().find(|tab| tab.id == scope.tab))
        .map(|tab| tab.label.clone())
        .ok_or(Error::TabUnavailable)
}

fn workspace_label(document: &SessionDocument, scope: TabScope) -> Result<String, Error> {
    document
        .snapshot()
        .workspaces
        .iter()
        .find(|w| w.id == scope.workspace)
        .map(|w| w.label.clone())
        .ok_or(Error::TabUnavailable)
}

fn pane_labels(
    document: &SessionDocument,
    scope: TabScope,
) -> Result<HashMap<Uuid, Option<String>>, Error> {
    document
        .snapshot()
        .workspaces
        .iter()
        .find(|w| w.id == scope.workspace)
        .and_then(|w| w.tabs.iter().find(|t| t.id == scope.tab))
        .map(|t| t.panes.iter().map(|p| (p.id, p.label.clone())).collect())
        .ok_or(Error::TabUnavailable)
}

#[derive(Clone, PartialEq)]
pub(crate) struct TabSelection {
    pub(crate) scope: TabScope,
    pub(crate) layout: Layout,
    pub(crate) zoom: Option<Uuid>,
    pub(crate) workspace_label: String,
    pub(crate) workspaces: Vec<(Uuid, String)>,
    pub(crate) tabs: Vec<(Uuid, String)>,
    terminals: HashSet<Uuid>,
}

impl TabSelection {
    fn read(document: &SessionDocument, id: Uuid) -> Result<(Self, Uuid), Error> {
        let (workspace, tab) = document
            .snapshot()
            .workspaces
            .iter()
            .find_map(|workspace| {
                workspace
                    .tabs
                    .iter()
                    .find(|tab| tab.id == id)
                    .map(|tab| (workspace, tab))
            })
            .ok_or(Error::TabUnavailable)?;
        let workspace_label = if workspace.label.trim().is_empty() {
            sodashitsu_domain::default_workspace_label(&workspace.cwd)
        } else {
            workspace.label.clone()
        };
        let workspaces = document
            .snapshot()
            .workspaces
            .iter()
            .map(|ws| {
                let label = if ws.label.trim().is_empty() {
                    sodashitsu_domain::default_workspace_label(&ws.cwd)
                } else {
                    ws.label.clone()
                };
                (ws.id, label)
            })
            .collect();
        let tabs = workspace
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let label = if t.label.trim().is_empty() {
                    (i + 1).to_string()
                } else {
                    t.label.clone()
                };
                (t.id, label)
            })
            .collect();
        let selection = Self {
            scope: TabScope {
                workspace: workspace.id,
                tab: tab.id,
            },
            layout: tab.layout.clone(),
            zoom: tab.zoomed_pane_id,
            workspace_label,
            workspaces,
            tabs,
            terminals: tab
                .panes
                .iter()
                .filter(|pane| pane.content.terminal().is_some())
                .map(|pane| pane.id)
                .collect(),
        };
        Ok((selection, tab.focused_pane_id))
    }

    fn terminal_order(&self) -> Vec<Uuid> {
        let mut order = Vec::with_capacity(self.terminals.len());
        if let Some(pane) = self.zoom {
            if self.terminals.contains(&pane) {
                order.push(pane);
            }
        } else {
            collect(&self.layout, &self.terminals, &mut order);
        }
        order
    }

    pub(crate) fn verify(&self, document: &SessionDocument) -> Result<(), Error> {
        let next = Self::read(document, self.scope.tab)?.0;
        if next.scope == self.scope
            && next.layout == self.layout
            && next.zoom == self.zoom
            && next.terminals == self.terminals
        {
            Ok(())
        } else {
            Err(Error::TabUnavailable)
        }
    }

    /// Accepts live in-tab layout geometry updates (split resize, pane swap, pane edge move)
    /// and tab/workspace chrome updates without tearing down the connection, as long as the
    /// tab scope, zoom state, and set of terminal panes are unchanged.
    pub(crate) fn accept_layout_or_chrome_update(
        &mut self,
        document: &SessionDocument,
    ) -> Result<bool, Error> {
        let (next, _) = Self::read(document, self.scope.tab)?;
        if next == *self {
            return Ok(false);
        }
        if next.scope == self.scope
            && next.zoom == self.zoom
            && next.terminals == self.terminals
        {
            *self = next;
            return Ok(true);
        }
        Err(Error::TabUnavailable)
    }

    pub(crate) fn is_terminal(&self, pane: Uuid) -> bool {
        self.terminals.contains(&pane)
    }

    fn layout_digest(&self) -> Result<[u8; 32], Error> {
        sodashitsu_domain::terminal_layout_digest(
            &self.layout,
            self.zoom,
            self.terminals.iter().copied(),
        )
        .map_err(|_| Error::Protocol)
    }
}

enum TabRequest {
    Exact(Uuid),
    Move(TabScope, TabMove),
    Workspace(TabScope, Uuid),
    Waiting(LiveNotice, Uuid),
    ForkChild(sodashitsu_management_client::agent_fork::Location),
}

fn tab_for_terminal(document: &SessionDocument, workspace_id: Uuid, pane_id: Uuid) -> Option<Uuid> {
    let workspace = document
        .snapshot()
        .workspaces
        .iter()
        .find(|workspace| workspace.id == workspace_id)?;
    workspace
        .tabs
        .iter()
        .find(|tab| {
            tab.zoomed_pane_id.is_none_or(|zoom| zoom == pane_id)
                && tab
                    .panes
                    .iter()
                    .any(|pane| pane.id == pane_id && pane.content.terminal().is_some())
        })
        .map(|tab| tab.id)
}

fn tab_for_move(
    document: &SessionDocument,
    scope: TabScope,
    movement: TabMove,
) -> Result<Option<Uuid>, Error> {
    let workspace = document
        .snapshot()
        .workspaces
        .iter()
        .find(|workspace| workspace.id == scope.workspace)
        .ok_or(Error::TabUnavailable)?;
    let tabs = &workspace.tabs;
    let from = tabs
        .iter()
        .position(|tab| tab.id == scope.tab)
        .ok_or(Error::TabUnavailable)?;
    let index = match movement {
        TabMove::Relative(Cycle::Next) => (from + 1) % tabs.len(),
        TabMove::Relative(Cycle::Previous) => (from + tabs.len() - 1) % tabs.len(),
        TabMove::Number(number @ 1..=9) => usize::from(number) - 1,
        TabMove::Number(_) => return Ok(None),
    };
    Ok(tabs
        .get(index)
        .map(|tab| tab.id)
        .filter(|id| *id != scope.tab))
}

fn tab_for_workspace(
    document: &SessionDocument,
    from: TabScope,
    selected: Uuid,
) -> Result<Option<Uuid>, Error> {
    let workspaces = &document.snapshot().workspaces;
    if !workspaces.iter().any(|workspace| {
        workspace.id == from.workspace && workspace.tabs.iter().any(|tab| tab.id == from.tab)
    }) {
        return Err(Error::TabUnavailable);
    }
    if selected == from.workspace {
        return Ok(None);
    }
    workspaces
        .iter()
        .find(|workspace| workspace.id == selected)
        .map(|workspace| Some(workspace.active_tab_id))
        .ok_or(Error::TabUnavailable)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    pub(crate) target: Target,
    pub(crate) sequence: u64,
}

pub(crate) enum TabEvent {
    Subscribed,
    ProjectionsPaused,
    Frame(Target, FrameKind, Utf8Bytes),
    Confirmed(Stamp),
    InputReply(Utf8Bytes),
    WaitingChanged,
    MetadataChanged,
    FileChanged,
    QuestionChanged,
}

impl TabEvent {
    pub(crate) fn wire_bytes(&self) -> usize {
        match self {
            Self::Frame(_, _, text) | Self::InputReply(text) => text.len(),
            Self::Subscribed
            | Self::ProjectionsPaused
            | Self::Confirmed(_)
            | Self::WaitingChanged
            | Self::MetadataChanged
            | Self::FileChanged
            | Self::QuestionChanged => 0,
        }
    }
}

struct Subscription {
    target: Target,
    subscribed: bool,
    confirmed: bool,
    acknowledged: Option<u64>,
}

impl Subscription {
    fn painted(&self, target: Target) -> bool {
        self.target == target && self.subscribed && self.confirmed && self.acknowledged.is_some()
    }

    fn accepts_input(&self, target: Target, bytes: &[u8]) -> bool {
        self.painted(target) && !bytes.is_empty() && bytes.len() <= INPUT_REQUEST_BYTES
    }
}

#[derive(Clone, Copy)]
enum Control {
    Subscribe(Target),
    Confirm(Stamp),
    PauseProjections,
}

struct Pending {
    id: u32,
    command: Control,
    deadline: Instant,
}

pub(crate) struct TabConnection {
    local: bool,
    inline_images: bool,
    socket: Socket,
    connection_id: Uuid,
    pub(crate) selection: TabSelection,
    pub(crate) initial_focus: Uuid,
    pub(crate) label: String,
    pub(crate) workspace_label: String,
    pub(crate) pane_labels: HashMap<Uuid, Option<String>>,
    snapshot_focus: Option<(Uuid, Uuid, Uuid)>,
    pub(crate) project_dir: Option<String>,
    pub(crate) project_generation: u64,
    subscriptions: HashMap<Uuid, Subscription>,
    remaining: VecDeque<Target>,
    starting: Option<(Target, Instant)>,
    validation: Option<Stamp>,
    pending: Option<Pending>,
    projections_paused: bool,
    // The graph retains the management connection even if its origin tab closes.
    graph_active: bool,
    graph_metadata: SessionDocument,
    graph: graph::Channel,
    input_id: Option<u32>,
    waiting: Option<Waiting>,
    inbox: inbox::Inbox,
    waiting_labels: HashMap<Uuid, WaitingLabel>,
    questions: Option<Questions>,
    next_send: Instant,
    next_id: u32,
    file_lane: super::dropped_file::FileLane,
    agent_display_states: std::collections::BTreeMap<Uuid, crate::screen::AgentDisplayState>,
    agent_display_observed: std::collections::BTreeSet<Uuid>,
    agent_display_labels: std::collections::BTreeMap<Uuid, String>,
    agent_meta: std::collections::BTreeMap<Uuid, crate::screen::PaneAgentMeta>,
    all_pane_runs: std::collections::BTreeMap<Uuid, (Uuid, Uuid)>,
    agent_display_done_meta: std::collections::BTreeMap<Uuid, (Uuid, Uuid, Uuid, u64)>,
    agent_display_seen_queue: std::collections::VecDeque<(Uuid, Uuid, Uuid, Uuid, u64)>,
    agent_display_seen_pending_id: Option<u32>,
    agent_display_sub_id: Option<Uuid>,
    agent_display_pending_id: Option<u32>,
    agent_display_targets: Vec<(Uuid, Uuid, Uuid)>,
    agent_display_retry_after: Option<Instant>,
    agent_display_failures: u8,
    agent_display_unsupported: bool,
}

pub(crate) struct PaneChoice {
    pub pane_id: Uuid,
    pub target: Option<Target>,
}
pub(crate) struct PaneChoices {
    pub selection: TabSelection,
    pub rows: Vec<PaneChoice>,
}
#[derive(Clone)]
pub(crate) struct TabRestore {
    pub selection: TabSelection,
    pub targets: Vec<Target>,
    pub active: Option<Target>,
    pub stopped_selection: Option<Uuid>,
}

impl TabRestore {
    pub(crate) fn pane_return_proof(&self) -> Option<sodashitsu_protocol::local_tui::TabProof> {
        use sodashitsu_protocol::local_tui::{DisplayedRun, TabProof};
        let selected = self.active.map(|t| t.pane_id).or_else(|| {
            self.targets
                .is_empty()
                .then_some(self.stopped_selection)
                .flatten()
        })?;
        if !self.selection.terminal_order().contains(&selected) {
            return None;
        }
        let mut runs: Vec<_> = self
            .targets
            .iter()
            .map(|t| DisplayedRun {
                pane_id: t.pane_id,
                run_id: t.run_id,
            })
            .collect();
        runs.sort_unstable_by_key(|r| r.pane_id);
        Some(TabProof {
            workspace_id: self.selection.scope.workspace,
            tab_id: self.selection.scope.tab,
            layout_digest: self.selection.layout_digest().ok()?,
            runs,
            selected_pane_id: selected,
        })
    }
}

fn pane_proof_runs_match(
    selection: &TabSelection,
    targets: Vec<Target>,
    proof: &sodashitsu_protocol::local_tui::TabProof,
) -> bool {
    let mut actual: Vec<_> = targets.iter().map(|t| (t.pane_id, t.run_id)).collect();
    let mut expected: Vec<_> = proof.runs.iter().map(|r| (r.pane_id, r.run_id)).collect();
    actual.sort_unstable();
    expected.sort_unstable();
    actual == expected
        && selection.terminal_order().contains(&proof.selected_pane_id)
        && (actual.is_empty()
            || actual
                .iter()
                .any(|(pane, _)| *pane == proof.selected_pane_id))
}

fn verify_restore_parts(
    selection: &TabSelection,
    targets: Vec<Target>,
    expected: &TabRestore,
) -> Result<(), Error> {
    if *selection != expected.selection {
        return Err(Error::TabUnavailable);
    }
    if targets.len() != expected.targets.len()
        || expected
            .targets
            .iter()
            .any(|target| !targets.contains(target))
    {
        return Err(Error::PaneUnavailable);
    }
    if let Some(active) = expected.active {
        if !targets.contains(&active) {
            return Err(Error::PaneUnavailable);
        }
    } else if !expected.targets.is_empty() {
        return Err(Error::PaneUnavailable);
    }
    Ok(())
}

impl Endpoint {
    pub(crate) async fn read_selection_state(
        &self,
        session: &str,
    ) -> Result<SessionDocument, Error> {
        timeout(OPEN_DEADLINE, async {
            Ok(self.read_tab_state(session).await?.2)
        })
        .await
        .map_err(|_| Error::Transport)?
    }
    pub(crate) async fn tab_management_context(
        &self,
        session: &str,
        expected: &TabSelection,
    ) -> Result<(Vec<Uuid>, bool), Error> {
        let document = self.read_selection_state(session).await?;
        expected.verify(&document)?;
        let workspace = document
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == expected.scope.workspace)
            .ok_or(Error::TabUnavailable)?;
        let tab = workspace
            .tabs
            .iter()
            .find(|t| t.id == expected.scope.tab)
            .ok_or(Error::TabUnavailable)?;
        Ok((
            tab.panes.iter().map(|p| p.id).collect(),
            workspace.tabs.len() == 1,
        ))
    }

    pub(crate) async fn pane_choices(
        &self,
        session: &str,
        state: &SessionDocument,
        tab: TabScope,
    ) -> Result<PaneChoices, Error> {
        let (selection, _) = TabSelection::read(state, tab.tab)?;
        if selection.scope != tab {
            return Err(Error::TabUnavailable);
        }
        let panes = selection.terminal_order();
        if panes.len() > MAX_SUBSCRIPTIONS {
            return Err(Error::TabUnavailable);
        }
        let rows = timeout(OPEN_DEADLINE, async {
            let mut rows = Vec::new();
            for pane_id in panes {
                let target = match self.current_run(pane_id, session).await {
                    Ok(target) => Some(target),
                    Err(Error::PaneUnavailable) => None,
                    Err(error) => return Err(error),
                };
                rows.push(PaneChoice { pane_id, target });
            }
            Ok(rows)
        })
        .await
        .map_err(|_| Error::Transport)??;
        Ok(PaneChoices { selection, rows })
    }
    pub(crate) async fn connect_selected_tab(
        &self,
        session: &str,
        expected: &TabSelection,
        target: Target,
    ) -> Result<TabConnection, Error> {
        let mut connection = self.connect_tab(expected.scope.tab, session).await?;
        if connection.selection != *expected {
            return Err(Error::TabUnavailable);
        }
        if !connection.contains_target(target) {
            return Err(Error::PaneUnavailable);
        }
        connection.initial_focus = target.pane_id;
        Ok(connection)
    }
    pub(crate) async fn connect_restored_tab(
        &self,
        session: &str,
        expected: &TabRestore,
    ) -> Result<TabConnection, Error> {
        let mut connection = self
            .connect_tab(expected.selection.scope.tab, session)
            .await?;
        connection.verify_restore(expected)?;
        if let Some(active) = expected.active {
            connection.initial_focus = active.pane_id;
        }
        Ok(connection)
    }
    pub(crate) async fn git_project(
        &self,
        session: &str,
        workspace: Uuid,
    ) -> Result<Option<String>, Error> {
        if !self.git_supported() {
            return Err(Error::RemoteUnsupported);
        }
        let (_, _, document) = timeout(OPEN_DEADLINE, self.read_tab_state(session))
            .await
            .map_err(|_| Error::Transport)??;
        project_dir(&document, workspace)
    }
    pub(crate) async fn connect_tab(
        &self,
        id: Uuid,
        session: &str,
    ) -> Result<TabConnection, Error> {
        self.request_tab(TabRequest::Exact(id), session)
            .await?
            .ok_or(Error::TabUnavailable)
    }

    pub(crate) async fn move_tab(
        &self,
        from: TabScope,
        movement: TabMove,
        session: &str,
    ) -> Result<Option<TabConnection>, Error> {
        if self.remote.is_some() {
            return Err(Error::RemoteUnsupported);
        }
        if self.local.is_none() {
            return Err(Error::Address);
        }
        self.request_tab(TabRequest::Move(from, movement), session)
            .await
    }

    pub(crate) async fn enter_workspace(
        &self,
        from: TabScope,
        selected: Uuid,
        session: &str,
    ) -> Result<Option<TabConnection>, Error> {
        if self.remote.is_some() {
            return Err(Error::RemoteUnsupported);
        }
        if self.local.is_none() {
            return Err(Error::Address);
        }
        self.request_tab(TabRequest::Workspace(from, selected), session)
            .await
    }

    pub(crate) async fn open_waiting_notice(
        &self,
        notice: LiveNotice,
        expected_tab: Uuid,
        session: &str,
    ) -> Result<Option<TabConnection>, Error> {
        if self.remote.is_some() {
            return Err(Error::RemoteUnsupported);
        }
        if self.local.is_none() {
            return Err(Error::Address);
        }
        self.request_tab(TabRequest::Waiting(notice, expected_tab), session)
            .await
    }

    pub(crate) async fn connect_fork_child(
        &self,
        child: sodashitsu_management_client::agent_fork::Location,
        session: &str,
    ) -> Result<Option<TabConnection>, Error> {
        if self.remote.is_some() {
            return Err(Error::RemoteUnsupported);
        }
        if self.local.is_none() {
            return Err(Error::Address);
        }
        self.request_tab(TabRequest::ForkChild(child), session)
            .await
    }

    pub(crate) async fn workspace_choices(
        &self,
        current: Uuid,
        session: &str,
    ) -> Result<Vec<WorkspaceChoice>, Error> {
        if self.remote.is_some() {
            return Err(Error::RemoteUnsupported);
        }
        if self.local.is_none() {
            return Err(Error::Address);
        }
        let (_, _, document) = timeout(OPEN_DEADLINE, self.read_tab_state(session))
            .await
            .map_err(|_| Error::Transport)??;
        Ok(workspace_choices(&document, current))
    }

    async fn request_tab(
        &self,
        request: TabRequest,
        session: &str,
    ) -> Result<Option<TabConnection>, Error> {
        loopback::validate_session(session)?;
        timeout(OPEN_DEADLINE, self.open_tab(request, session))
            .await
            .map_err(|_| Error::Transport)?
    }

    pub(crate) async fn read_tab_state(
        &self,
        session: &str,
    ) -> Result<(Socket, Uuid, SessionDocument), Error> {
        let mut socket = self.open_socket(session).await?;
        let welcome = read_text(&mut socket).await?;
        let event: Welcome<'_> = decode(welcome.as_bytes())?;
        if event.event != "welcome" {
            return Err(Error::Protocol);
        }
        let connection_id = parse_id(event.connection_id).ok_or(Error::Protocol)?;
        send_json(&mut socket, json!({"id":1,"method":"state_read"})).await?;
        let text = receive_reply(&mut socket, 1, &mut None).await?;
        let document = parse_document(response(&text, 1)?.get())?;
        Ok((socket, connection_id, document))
    }

    async fn open_tab(
        &self,
        request: TabRequest,
        session: &str,
    ) -> Result<Option<TabConnection>, Error> {
        let (socket, connection_id, document) = self.read_tab_state(session).await?;
        let navigating = !matches!(request, TabRequest::Exact(_));
        let require_run = matches!(request, TabRequest::Move(..));
        let mut required_target = None;
        let id = match request {
            TabRequest::Exact(id) => id,
            TabRequest::Move(from, movement) => {
                let Some(id) = tab_for_move(&document, from, movement)? else {
                    return Ok(None);
                };
                id
            }
            TabRequest::Workspace(from, selected) => {
                let Some(id) = tab_for_workspace(&document, from, selected)? else {
                    return Ok(None);
                };
                id
            }
            TabRequest::Waiting(notice, expected_tab) => {
                let target = notice.target;
                let Some(id) = tab_for_terminal(&document, target.workspace_id, target.pane_id)
                else {
                    return Ok(None);
                };
                if id != expected_tab {
                    return Ok(None);
                }
                required_target = Some(Target {
                    pane_id: target.pane_id,
                    run_id: target.run_id,
                });
                id
            }
            TabRequest::ForkChild(child) => {
                let Some(id) = tab_for_terminal(&document, child.workspace_id, child.pane_id)
                else {
                    return Ok(None);
                };
                required_target = Some(Target {
                    pane_id: child.pane_id,
                    run_id: child.run_id,
                });
                id
            }
        };
        let (selection, initial_focus) = TabSelection::read(&document, id)?;
        let mut remaining = VecDeque::new();
        let mut subscriptions = HashMap::new();
        for pane in selection.terminal_order() {
            let target = match self.current_run(pane, session).await {
                Ok(target) => target,
                Err(Error::PaneUnavailable) => continue,
                Err(error) => return Err(error),
            };
            if remaining.len() >= MAX_SUBSCRIPTIONS {
                return Err(Error::TabUnavailable);
            }
            remaining.push_back(target);
            subscriptions.insert(
                pane,
                Subscription {
                    target,
                    subscribed: false,
                    confirmed: false,
                    acknowledged: None,
                },
            );
        }
        if require_run && remaining.is_empty() {
            return Ok(None);
        }
        // The saved focus can be outside a zoomed layout or currently stopped.
        let initial_focus = if let Some(target) = required_target {
            if subscriptions
                .get(&target.pane_id)
                .is_none_or(|entry| entry.target != target)
            {
                return Ok(None);
            }
            target.pane_id
        } else if navigating && !subscriptions.contains_key(&initial_focus) {
            remaining
                .front()
                .map(|target| target.pane_id)
                .or(selection.zoom)
                .unwrap_or(initial_focus)
        } else {
            initial_focus
        };
        let mut all_pane_runs = std::collections::BTreeMap::new();
        let mut agent_display_states = std::collections::BTreeMap::new();
        let mut agent_display_observed = std::collections::BTreeSet::new();
        let mut agent_display_labels = std::collections::BTreeMap::new();
        let mut agent_meta = std::collections::BTreeMap::new();
        let mut agent_display_done_meta = std::collections::BTreeMap::new();
        for (&pane_id, entry) in &subscriptions {
            all_pane_runs.insert(pane_id, (selection.scope.workspace, entry.target.run_id));
        }
        if self.remote.is_none()
            && let Ok(vm) = self
                .api_json(hyper::Method::GET, "/api/v1/view-model", session, None)
                .await
        {
            ingest_view_model_into(
                &vm,
                &mut all_pane_runs,
                &mut agent_display_observed,
                &mut agent_display_states,
                &mut agent_display_labels,
                &mut agent_meta,
                &mut agent_display_done_meta,
                true,
            );
        }
        let waiting_labels = waiting::labels(&document, selection.scope.workspace);
        let project_dir = project_dir(&document, selection.scope.workspace)?;
        let label = tab_label(&document, selection.scope)?;
        let workspace_label = workspace_label(&document, selection.scope)?;
        let pane_labels = pane_labels(&document, selection.scope)?;
        Ok(Some(TabConnection {
            local: self.remote.is_none(),
            inline_images: self.inline_images,
            socket,
            connection_id,
            selection,
            initial_focus,
            label,
            workspace_label,
            pane_labels,
            snapshot_focus: snapshot_focus(&document),
            project_dir,
            project_generation: 0,
            subscriptions,
            remaining,
            starting: None,
            validation: None,
            pending: None,
            projections_paused: false,
            graph_active: false,
            graph_metadata: document.clone(),
            graph: graph::Channel::default(),
            input_id: None,
            waiting: None,
            inbox: inbox::Inbox::default(),
            waiting_labels,
            questions: None,
            next_send: Instant::now() + CONTROL_SPACING,
            next_id: 2,
            file_lane: Default::default(),
            agent_display_states,
            agent_display_observed,
            agent_display_labels,
            agent_meta,
            all_pane_runs,
            agent_display_done_meta,
            agent_display_seen_queue: std::collections::VecDeque::new(),
            agent_display_seen_pending_id: None,
            agent_display_sub_id: None,
            agent_display_pending_id: None,
            agent_display_targets: Vec::new(),
            agent_display_retry_after: None,
            agent_display_failures: 0,
            agent_display_unsupported: false,
        }))
    }
}

#[cfg(test)]
pub(crate) fn test_set_remote(connection: &mut TabConnection) {
    connection.local = false;
}

#[cfg(test)]
pub(crate) fn test_add_target(connection: &mut TabConnection, target: Target) {
    assert!(
        connection
            .subscriptions
            .insert(
                target.pane_id,
                Subscription {
                    target,
                    subscribed: true,
                    confirmed: true,
                    acknowledged: None,
                }
            )
            .is_none()
    );
}

#[cfg(test)]
pub(crate) fn test_connection(
    socket: Socket,
    document: &SessionDocument,
    target: Target,
) -> TabConnection {
    let tab = document.snapshot().workspaces[0].tabs[0].id;
    let selection = TabSelection::read(document, tab).unwrap().0;
    let mut subscriptions = HashMap::new();
    subscriptions.insert(
        target.pane_id,
        Subscription {
            target,
            subscribed: true,
            confirmed: true,
            acknowledged: None,
        },
    );
    TabConnection {
        local: true,
        inline_images: false,
        socket,
        connection_id: Uuid::from_u128(900),
        label: tab_label(document, selection.scope).unwrap(),
        workspace_label: workspace_label(document, selection.scope).unwrap(),
        pane_labels: pane_labels(document, selection.scope).unwrap(),
        snapshot_focus: snapshot_focus(document),
        selection,
        initial_focus: target.pane_id,
        project_dir: None,
        project_generation: 0,
        subscriptions,
        remaining: VecDeque::new(),
        starting: None,
        validation: None,
        pending: None,
        projections_paused: false,
        graph_active: false,
        graph_metadata: document.clone(),
        graph: graph::Channel::default(),
        input_id: None,
        waiting: None,
        inbox: inbox::Inbox::default(),
        waiting_labels: HashMap::new(),
        questions: None,
        next_send: Instant::now(),
        next_id: 2,
        file_lane: Default::default(),
        agent_display_states: std::collections::BTreeMap::new(),
        agent_display_observed: std::collections::BTreeSet::new(),
        agent_display_labels: std::collections::BTreeMap::new(),
        agent_meta: std::collections::BTreeMap::new(),
        all_pane_runs: std::collections::BTreeMap::new(),
        agent_display_done_meta: std::collections::BTreeMap::new(),
        agent_display_seen_queue: std::collections::VecDeque::new(),
        agent_display_seen_pending_id: None,
        agent_display_sub_id: None,
        agent_display_pending_id: None,
        agent_display_targets: Vec::new(),
        agent_display_retry_after: None,
        agent_display_failures: 0,
        agent_display_unsupported: true,
    }
}

fn ingest_view_model_into(
    vm: &serde_json::Value,
    all_pane_runs: &mut std::collections::BTreeMap<Uuid, (Uuid, Uuid)>,
    observed: &mut std::collections::BTreeSet<Uuid>,
    states: &mut std::collections::BTreeMap<Uuid, crate::screen::AgentDisplayState>,
    labels: &mut std::collections::BTreeMap<Uuid, String>,
    meta: &mut std::collections::BTreeMap<Uuid, crate::screen::PaneAgentMeta>,
    done_meta: &mut std::collections::BTreeMap<Uuid, (Uuid, Uuid, Uuid, u64)>,
    overwrite_states: bool,
) {
    use crate::screen::AgentDisplayState;
    if let Some(runs) = vm.get("runningPanes").and_then(|v| v.as_array()) {
        for item in runs {
            let (Some(ws_id), Some(pane_id), Some(run_id)) = (
                item.get("workspaceId")
                    .and_then(|v| v.as_str())
                    .and_then(|s| Uuid::parse_str(s).ok()),
                item.get("paneId")
                    .and_then(|v| v.as_str())
                    .and_then(|s| Uuid::parse_str(s).ok()),
                item.get("runId")
                    .and_then(|v| v.as_str())
                    .and_then(|s| Uuid::parse_str(s).ok()),
            ) else {
                continue;
            };
            if all_pane_runs.contains_key(&pane_id) || all_pane_runs.len() < 64 {
                all_pane_runs.insert(pane_id, (ws_id, run_id));
            }
        }
    }
    if let Some(agents) = vm.get("agents").and_then(|v| v.as_array()) {
        let mut live_observed = std::collections::BTreeSet::new();
        for item in agents {
            let Some(pane_id) = item
                .get("paneId")
                .and_then(|v| v.as_str())
                .and_then(|s| Uuid::parse_str(s).ok())
            else {
                continue;
            };
            let st = match item.get("state").and_then(|v| v.as_str()).unwrap_or("") {
                "blocked" => AgentDisplayState::Blocked,
                "working" => AgentDisplayState::Working,
                "done" => AgentDisplayState::Done,
                "idle" => AgentDisplayState::Idle,
                _ => AgentDisplayState::Unknown,
            };
            live_observed.insert(pane_id);
            observed.insert(pane_id);
            if overwrite_states {
                states.insert(pane_id, st);
            } else {
                states.entry(pane_id).or_insert(st);
            }
            if st == AgentDisplayState::Done {
                if let (Some(ws_id), Some(run_id), Some(agent_id), Some(seq)) = (
                    item.get("workspaceId")
                        .and_then(|v| v.as_str())
                        .and_then(|s| Uuid::parse_str(s).ok()),
                    item.get("runId")
                        .and_then(|v| v.as_str())
                        .and_then(|s| Uuid::parse_str(s).ok()),
                    item.get("agentId")
                        .and_then(|v| v.as_str())
                        .and_then(|s| Uuid::parse_str(s).ok()),
                    item.get("completionSeq").and_then(|v| v.as_u64()),
                ) {
                    if overwrite_states {
                        done_meta.insert(pane_id, (ws_id, run_id, agent_id, seq));
                    } else {
                        done_meta
                            .entry(pane_id)
                            .or_insert((ws_id, run_id, agent_id, seq));
                    }
                }
            } else if overwrite_states {
                done_meta.remove(&pane_id);
            }
            if let Some(pane_label) = item.get("paneLabel").and_then(|v| v.as_str()) {
                let name_or_kind = item
                    .get("name")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| item.get("kindLabel").and_then(|v| v.as_str()));
                let display = match name_or_kind {
                    Some(suffix) => format!("{pane_label} ({suffix})"),
                    None => pane_label.to_owned(),
                };
                labels.insert(pane_id, display);
            }
            let kind = item
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            let kind_label = item
                .get("kindLabel")
                .and_then(|v| v.as_str())
                .unwrap_or(&kind)
                .to_owned();
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            let state_str = item
                .get("state")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_owned();
            let session_id = item
                .get("sessionId")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned);
            meta.insert(
                pane_id,
                crate::screen::PaneAgentMeta {
                    kind,
                    kind_label,
                    name,
                    state_str,
                    session_id,
                },
            );
        }
        if overwrite_states {
            observed.retain(|id| live_observed.contains(id));
            states.retain(|id, _| live_observed.contains(id));
            labels.retain(|id, _| live_observed.contains(id));
            meta.retain(|id, _| live_observed.contains(id));
            done_meta.retain(|id, _| live_observed.contains(id));
        }
    }
}

impl TabConnection {
    pub(crate) fn graph_begin(&mut self) -> Result<(), Error> {
        if !self.local || self.graph_active {
            return Err(Error::Protocol);
        }
        self.graph_active = true;
        Ok(())
    }

    pub(crate) fn graph_metadata(&self) -> &SessionDocument {
        &self.graph_metadata
    }

    pub(crate) fn graph_end(&mut self) -> Result<(), Error> {
        self.selection.verify(&self.graph_metadata)?;
        self.snapshot_focus = snapshot_focus(&self.graph_metadata);
        self.label = tab_label(&self.graph_metadata, self.selection.scope)?;
        self.workspace_label = workspace_label(&self.graph_metadata, self.selection.scope)?;
        self.pane_labels = pane_labels(&self.graph_metadata, self.selection.scope)?;
        if self.observes_waiting() {
            self.waiting_labels =
                waiting::labels(&self.graph_metadata, self.selection.scope.workspace);
        }
        let project = project_dir(&self.graph_metadata, self.selection.scope.workspace)?;
        if project != self.project_dir {
            self.project_dir = project;
            self.project_generation = self.project_generation.wrapping_add(1);
        }
        self.graph_active = false;
        Ok(())
    }
    pub(crate) fn enable_questions(&mut self) {
        let local = self.local;
        self.questions.get_or_insert_with(|| Questions::new(local));
    }

    pub(crate) fn observes_questions(&self) -> bool {
        self.questions.is_some()
    }

    pub(crate) fn inherit_questions(&mut self, previous: &Self) {
        self.questions = previous
            .questions
            .as_ref()
            .map(|questions| Questions::new(questions.text()));
    }

    pub(crate) fn active_question(&self) -> Option<Arc<Question>> {
        self.questions.as_ref()?.active()
    }

    pub(crate) fn responding_to_question(&self) -> bool {
        self.questions.as_ref().is_some_and(Questions::responding)
    }

    pub(crate) fn take_question_rejection(&mut self) -> bool {
        self.questions
            .as_mut()
            .is_some_and(Questions::take_rejection)
    }

    pub(crate) async fn respond_to_question(
        &mut self,
        question: Uuid,
        submission: Option<sodashitsu_protocol::pane_question::Submission>,
    ) -> Result<(), Error> {
        let id = self.request_id()?;
        let questions = self.questions.as_mut().ok_or(Error::Protocol)?;
        if let Some(message) = questions.respond(id, question, submission)? {
            self.send(message).await.map_err(|error| {
                if error == Error::Transport {
                    Error::QuestionUnknown
                } else {
                    error
                }
            })?;
            self.next_send = Instant::now() + CONTROL_SPACING;
        }
        Ok(())
    }

    pub(crate) fn enable_waiting(&mut self) {
        if self.waiting.is_none()
            && let Ok(watch_id) = sodashitsu_domain::new_id()
        {
            self.waiting = Some(Waiting::new(live::Selection {
                workspace_id: self.selection.scope.workspace,
                watch_id,
            }));
        }
    }

    pub(crate) fn observes_waiting(&self) -> bool {
        self.waiting.is_some()
    }

    pub(crate) fn inherit_waiting(&mut self, previous: &Self) {
        if let Some(previous) = previous.waiting.as_ref() {
            self.enable_waiting();
            if let Some(waiting) = self.waiting.as_mut() {
                waiting.decisions.inherit(&previous.decisions);
            }
        }
    }

    pub(crate) fn decision_display(&self) -> DecisionDisplay {
        self.waiting
            .as_ref()
            .map_or(DecisionDisplay::Syncing, |waiting| {
                waiting.decisions.display()
            })
    }

    pub(crate) fn waiting_status(&self, row: LiveNotice) -> Option<Status> {
        self.waiting
            .as_ref()
            .and_then(|waiting| waiting.decisions.status(row))
    }

    pub(crate) fn waiting_decision_at(&self) -> Option<Instant> {
        self.waiting
            .as_ref()
            .and_then(|waiting| waiting.decisions.deadline())
    }

    pub(crate) fn expire_waiting_decision(&mut self) {
        if let Some(waiting) = self.waiting.as_mut() {
            waiting.decisions.expire();
        }
    }

    pub(crate) async fn decide_waiting(
        &mut self,
        row: LiveNotice,
        status: Status,
    ) -> Result<bool, Error> {
        if !self
            .waiting
            .as_ref()
            .is_some_and(|waiting| waiting.can_decide(row))
        {
            return Ok(false);
        }
        let id = self.request_id()?;
        let message = self
            .waiting
            .as_mut()
            .and_then(|waiting| waiting.decisions.start(id, row, status, Instant::now()))
            .ok_or(Error::Protocol)?;
        self.send(message).await?;
        self.next_send = Instant::now() + CONTROL_SPACING;
        Ok(true)
    }

    pub(crate) fn waiting_current(&self, notice: LiveNotice) -> Option<bool> {
        let waiting = self.waiting.as_ref()?;
        waiting.is_active().then(|| {
            waiting.rows().contains(&notice)
                && waiting.decisions.status(notice) != Some(Status::Resolved)
        })
    }

    pub(crate) fn waiting_ready(&self) -> bool {
        self.waiting.as_ref().is_some_and(Waiting::is_active)
    }

    pub(crate) fn waiting_count(&self) -> usize {
        self.waiting.as_ref().map_or(0, Waiting::count)
    }

    pub(crate) fn agent_display_states(
        &self,
    ) -> &std::collections::BTreeMap<Uuid, crate::screen::AgentDisplayState> {
        &self.agent_display_states
    }

    pub(crate) fn has_working_agent(&self) -> bool {
        self.agent_display_states
            .values()
            .any(|state| *state == crate::screen::AgentDisplayState::Working)
    }

    pub(crate) fn is_observed_agent(&self, pane_id: Uuid) -> bool {
        self.agent_display_observed.contains(&pane_id)
    }

    pub(crate) fn agent_display_label(&self, pane_id: Uuid) -> Option<&str> {
        self.agent_display_labels.get(&pane_id).map(String::as_str)
    }

    pub(crate) fn pane_agent_meta(&self, pane_id: Uuid) -> Option<&crate::screen::PaneAgentMeta> {
        self.agent_meta.get(&pane_id)
    }

    pub(crate) fn has_untracked_terminal_pane(&self) -> bool {
        if !self.local || self.all_pane_runs.len() >= 64 {
            return false;
        }
        self.graph_metadata
            .snapshot()
            .workspaces
            .iter()
            .flat_map(|ws| ws.tabs.iter())
            .flat_map(|tab| tab.panes.iter())
            .any(|p| {
                p.content.terminal().is_some()
                    && !self.subscriptions.contains_key(&p.id)
                    && !self.all_pane_runs.contains_key(&p.id)
            })
    }

    pub(crate) fn apply_view_model_json(&mut self, vm: &serde_json::Value) {
        ingest_view_model_into(
            vm,
            &mut self.all_pane_runs,
            &mut self.agent_display_observed,
            &mut self.agent_display_states,
            &mut self.agent_display_labels,
            &mut self.agent_meta,
            &mut self.agent_display_done_meta,
            false,
        );
    }

    fn desired_agent_display_targets(&self) -> Vec<(Uuid, Uuid, Uuid)> {
        let ws = self.selection.scope.workspace;
        let mut by_pane: std::collections::BTreeMap<Uuid, (Uuid, Uuid)> =
            self.all_pane_runs.clone();
        for entry in self.subscriptions.values().filter(|entry| entry.subscribed) {
            by_pane.insert(entry.target.pane_id, (ws, entry.target.run_id));
        }
        let mut targets: Vec<(Uuid, Uuid, Uuid)> = by_pane
            .into_iter()
            .map(|(pane_id, (ws_id, run_id))| (ws_id, pane_id, run_id))
            .collect();
        targets.sort();
        targets.truncate(64);
        targets
    }

    pub(crate) fn queue_agent_display_seen(&mut self, pane_id: Uuid) -> bool {
        if !self.local || self.agent_display_unsupported {
            return false;
        }
        let Some((ws_id, run_id, instance_id, completion_seq)) =
            self.agent_display_done_meta.remove(&pane_id)
        else {
            return false;
        };
        if self.agent_display_states.get(&pane_id) == Some(&crate::screen::AgentDisplayState::Done)
        {
            self.agent_display_states
                .insert(pane_id, crate::screen::AgentDisplayState::Idle);
        }
        self.agent_display_seen_queue
            .push_back((ws_id, pane_id, run_id, instance_id, completion_seq));
        true
    }

    fn needs_agent_display_seen(&self) -> bool {
        self.local
            && !self.agent_display_unsupported
            && self.agent_display_seen_pending_id.is_none()
            && !self.agent_display_seen_queue.is_empty()
    }

    async fn send_agent_display_seen(&mut self) -> Result<(), Error> {
        let Some((ws_id, pane_id, run_id, instance_id, completion_seq)) =
            self.agent_display_seen_queue.pop_front()
        else {
            return Ok(());
        };
        let id = self.request_id()?;
        self.send(json!({
            "id": id,
            "method": "agent_display_seen",
            "params": {
                "workspace_id": ws_id,
                "pane_id": pane_id,
                "run_id": run_id,
                "instance_id": instance_id,
                "completion_seq": completion_seq,
            }
        }))
        .await?;
        self.agent_display_seen_pending_id = Some(id);
        self.next_send = Instant::now() + CONTROL_SPACING;
        Ok(())
    }

    fn needs_agent_display_watch(&self) -> bool {
        if !self.local || self.agent_display_unsupported || self.agent_display_pending_id.is_some()
        {
            return false;
        }
        if self
            .agent_display_retry_after
            .is_some_and(|until| Instant::now() < until)
        {
            return false;
        }
        let desired = self.desired_agent_display_targets();
        !desired.is_empty() && desired != self.agent_display_targets
    }

    async fn start_agent_display_watch(&mut self) -> Result<(), Error> {
        let targets = self.desired_agent_display_targets();
        let sub_id = *self.agent_display_sub_id.get_or_insert_with(Uuid::new_v4);
        let id = self.request_id()?;
        let panes: Vec<serde_json::Value> = targets
            .iter()
            .map(|(ws, pane, run)| json!({"workspace_id": ws, "pane_id": pane, "run_id": run}))
            .collect();
        self.send(json!({
            "id": id,
            "method": "agent_display_watch",
            "params": {"subscription_id": sub_id, "panes": panes}
        }))
        .await?;
        self.agent_display_pending_id = Some(id);
        self.agent_display_targets = targets;
        self.next_send = Instant::now() + CONTROL_SPACING;
        Ok(())
    }

    fn apply_agent_display_rows(&mut self, rows: &[serde_json::Value]) -> bool {
        use crate::screen::AgentDisplayState;
        let mut changed = false;
        for row in rows {
            let Some(pane_id) = row
                .get("pane_id")
                .and_then(|v| v.as_str())
                .and_then(|s| Uuid::parse_str(s).ok())
            else {
                continue;
            };
            let status = row.get("status").and_then(|v| v.as_str()).unwrap_or("");
            let next = if status == "observed" {
                let agent = row.get("agent");
                let state = agent
                    .and_then(|a| a.get("state"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown");
                let completion_seq = agent
                    .and_then(|a| a.get("completion_seq"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let seen_seq = agent
                    .and_then(|a| a.get("seen_seq"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let resolved = match state {
                    "blocked" => AgentDisplayState::Blocked,
                    "working" => AgentDisplayState::Working,
                    "idle" if completion_seq > seen_seq => AgentDisplayState::Done,
                    "idle" => AgentDisplayState::Idle,
                    _ => AgentDisplayState::Unknown,
                };
                if resolved == AgentDisplayState::Done {
                    if let (Some(ws_id), Some(run_id), Some(inst_id)) = (
                        row.get("workspace_id")
                            .and_then(|v| v.as_str())
                            .and_then(|s| Uuid::parse_str(s).ok()),
                        row.get("run_id")
                            .and_then(|v| v.as_str())
                            .and_then(|s| Uuid::parse_str(s).ok()),
                        agent
                            .and_then(|a| a.get("id"))
                            .and_then(|v| v.as_str())
                            .and_then(|s| Uuid::parse_str(s).ok()),
                    ) {
                        self.agent_display_done_meta
                            .insert(pane_id, (ws_id, run_id, inst_id, completion_seq));
                    }
                } else {
                    self.agent_display_done_meta.remove(&pane_id);
                }
                let kind = agent
                    .and_then(|a| a.get("kind"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !kind.is_empty() {
                    let entry = self.agent_meta.entry(pane_id).or_default();
                    if entry.kind != kind {
                        entry.kind = kind.to_owned();
                        if entry.kind_label.is_empty() {
                            entry.kind_label = kind.to_owned();
                        }
                        changed = true;
                    }
                    if entry.state_str != state {
                        entry.state_str = state.to_owned();
                        changed = true;
                    }
                }
                if self.agent_display_observed.insert(pane_id) {
                    changed = true;
                }
                Some(resolved)
            } else {
                self.agent_display_done_meta.remove(&pane_id);
                self.agent_meta.remove(&pane_id);
                if self.agent_display_observed.remove(&pane_id) {
                    changed = true;
                }
                None
            };
            match next {
                Some(s) => {
                    if self.agent_display_states.insert(pane_id, s) != Some(s) {
                        changed = true;
                    }
                }
                None => {
                    if self.agent_display_states.remove(&pane_id).is_some() {
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    pub(crate) fn visible_waiting_rows(&self) -> Vec<LiveNotice> {
        self.waiting.as_ref().map_or_else(Vec::new, |waiting| {
            waiting
                .rows()
                .iter()
                .copied()
                .filter(|row| waiting.decisions.status(*row) != Some(Status::Resolved))
                .collect()
        })
    }

    pub(crate) async fn open_inbox(&mut self) -> Result<(), Error> {
        let id = self.request_id()?;
        let watch = sodashitsu_domain::new_id().map_err(|_| Error::Protocol)?;
        let message = self.inbox.open(id, watch).ok_or(Error::Protocol)?;
        self.send(message).await
    }
    pub(crate) async fn close_inbox(&mut self) -> Result<(), Error> {
        let id = self.request_id()?;
        if let Some(message) = self.inbox.close(id) {
            self.send(message).await?;
        }
        Ok(())
    }
    pub(crate) fn inbox_status(&self) -> InboxStatus {
        self.inbox.status()
    }
    pub(crate) fn inbox_rows(&self) -> Vec<LiveNotice> {
        let mut rows: Vec<_> = self
            .inbox
            .rows()
            .iter()
            .copied()
            .filter(|row| self.waiting_status(*row) != Some(Status::Resolved))
            .collect();
        sort_inbox(&mut rows);
        rows
    }
    pub(crate) async fn decide_inbox(
        &mut self,
        row: LiveNotice,
        status: Status,
    ) -> Result<bool, Error> {
        if self.inbox.status() != InboxStatus::Ready
            || !self.inbox_rows().contains(&row)
            || !self.waiting_editable()
        {
            return Ok(false);
        }
        let id = self.request_id()?;
        let message = self
            .waiting
            .as_mut()
            .and_then(|waiting| waiting.decisions.start(id, row, status, Instant::now()))
            .ok_or(Error::Protocol)?;
        self.send(message).await?;
        self.next_send = Instant::now() + CONTROL_SPACING;
        Ok(true)
    }

    pub(crate) fn waiting_editable(&self) -> bool {
        self.waiting
            .as_ref()
            .is_some_and(|waiting| waiting.decisions.editable())
    }

    pub(crate) fn waiting_identities(&self) -> Vec<(Uuid, Uuid, Uuid)> {
        self.waiting_labels
            .iter()
            .map(|(pane, label)| (label.workspace_id, label.tab_id, *pane))
            .collect()
    }

    pub(crate) fn waiting_label(&self, pane: Uuid) -> Option<&WaitingLabel> {
        self.waiting_labels.get(&pane)
    }

    pub(crate) fn targets(&self) -> impl Iterator<Item = Target> + '_ {
        self.subscriptions.values().map(|entry| entry.target)
    }

    pub(crate) fn focus_fork_child(
        &mut self,
        scope: TabScope,
        child: sodashitsu_management_client::agent_fork::Location,
    ) -> bool {
        let current = self.selection.scope == scope
            && scope.workspace == child.workspace_id
            && self.contains_target(Target {
                pane_id: child.pane_id,
                run_id: child.run_id,
            });
        if current {
            self.initial_focus = child.pane_id;
        }
        current
    }

    pub(crate) fn arrangement_screen(
        &self,
        selected: Uuid,
        active: Option<Target>,
    ) -> Result<sodashitsu_protocol::local_tui::ArrangementScreen, Error> {
        if !self.is_settled() {
            return Err(Error::PaneUnavailable);
        }
        self.arrangement_state(selected, active)
    }

    fn arrangement_state(
        &self,
        selected: Uuid,
        active: Option<Target>,
    ) -> Result<sodashitsu_protocol::local_tui::ArrangementScreen, Error> {
        use sodashitsu_protocol::local_tui::{ArrangementScreen, DisplayedRun, TabManagementFocus};
        if !self.selection.terminal_order().contains(&selected) {
            return Err(Error::PaneUnavailable);
        }
        let mut visible_runs: Vec<_> = self
            .targets()
            .map(|t| DisplayedRun {
                pane_id: t.pane_id,
                run_id: t.run_id,
            })
            .collect();
        visible_runs.sort_unstable_by_key(|r| r.pane_id);
        let input = active.map(|t| DisplayedRun {
            pane_id: t.pane_id,
            run_id: t.run_id,
        });
        let selected_run = visible_runs.iter().find(|r| r.pane_id == selected);
        if input.as_ref() != selected_run {
            return Err(Error::PaneUnavailable);
        }
        Ok(ArrangementScreen {
            workspace_id: self.selection.scope.workspace,
            tab_id: self.selection.scope.tab,
            selected_pane_id: selected,
            layout_digest: self.selection.layout_digest()?,
            visible_runs,
            input,
            saved_focus: self.snapshot_focus.map(|(workspace_id, tab_id, pane_id)| {
                TabManagementFocus {
                    workspace_id,
                    tab_id,
                    pane_id,
                }
            }),
        })
    }

    pub(crate) fn arrangement_peer_ids(&self, source: Uuid) -> Vec<Uuid> {
        let mut order = Vec::new();
        collect(
            &self.selection.layout,
            &self.selection.terminals,
            &mut order,
        );
        order.retain(|id| *id != source);
        order
    }

    pub(crate) fn verify_arrangement_screen(
        &mut self,
        expected: &sodashitsu_protocol::local_tui::ArrangementScreen,
    ) -> Result<(), Error> {
        let active = expected.input.as_ref().map(|r| Target {
            pane_id: r.pane_id,
            run_id: r.run_id,
        });
        if self.arrangement_state(expected.selected_pane_id, active)? != *expected {
            return Err(Error::PaneUnavailable);
        }
        self.initial_focus = expected.selected_pane_id;
        Ok(())
    }

    pub(crate) fn restore_proof(&self, active: Option<Target>) -> TabRestore {
        TabRestore {
            selection: self.selection.clone(),
            targets: self.targets().collect(),
            active,
            stopped_selection: Some(self.selection.zoom.unwrap_or(self.initial_focus)),
        }
    }
    pub(crate) fn verify_pane_proof(
        &mut self,
        proof: &sodashitsu_protocol::local_tui::TabProof,
    ) -> Result<(), Error> {
        if self.selection.scope.workspace != proof.workspace_id
            || self.selection.scope.tab != proof.tab_id
            || self.selection.layout_digest()? != proof.layout_digest
        {
            return Err(Error::TabUnavailable);
        }
        if !pane_proof_runs_match(&self.selection, self.targets().collect(), proof) {
            return Err(Error::PaneUnavailable);
        }
        self.initial_focus = proof.selected_pane_id;
        Ok(())
    }

    pub(crate) fn verify_restore(&self, expected: &TabRestore) -> Result<(), Error> {
        verify_restore_parts(&self.selection, self.targets().collect(), expected)
    }
    pub(crate) fn verify_reconnected(&self, replacement: &Self) -> Result<(), Error> {
        if self.selection != replacement.selection {
            return Err(Error::TabUnavailable);
        }
        if self.subscriptions.len() != replacement.subscriptions.len()
            || replacement.targets().any(|target| {
                self.subscriptions
                    .get(&target.pane_id)
                    .is_none_or(|previous| previous.target != target)
            })
        {
            return Err(Error::PaneUnavailable);
        }
        Ok(())
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn verify_zoomed(&self, replacement: &Self, pane: Uuid) -> Result<(), Error> {
        let before = &self.selection;
        let after = &replacement.selection;
        let expected_zoom = (before.zoom != Some(pane)).then_some(pane);
        if after.scope != before.scope
            || after.layout != before.layout
            || after.terminals != before.terminals
            || after.zoom != expected_zoom
            || replacement.initial_focus != pane
        {
            return Err(Error::TabUnavailable);
        }
        let shown = self
            .subscriptions
            .get(&pane)
            .ok_or(Error::PaneUnavailable)?;
        if !replacement.contains_target(shown.target) {
            return Err(Error::PaneUnavailable);
        }
        Ok(())
    }

    pub(crate) fn management_connection_id(&self) -> Uuid {
        self.connection_id
    }

    pub(crate) fn management_snapshot_focus(&self) -> Option<(Uuid, Uuid, Uuid)> {
        self.snapshot_focus
    }

    pub(crate) fn verify_management_focus(
        &self,
        expected: Option<(Uuid, Uuid, Uuid)>,
    ) -> Result<(), Error> {
        if self.snapshot_focus != expected {
            return Err(Error::TabUnavailable);
        }
        Ok(())
    }

    pub(crate) fn verify_managed_child(
        &self,
        workspace: Uuid,
        tab: Uuid,
        added: sodashitsu_protocol::local_tui::TabSplit,
    ) -> Result<(), Error> {
        self.verify_management_focus(Some((workspace, tab, added.selected.pane_id)))?;
        if self.selection.scope != (TabScope { workspace, tab })
            || self.selection.layout_digest()? != added.layout_digest
            || self.initial_focus != added.selected.pane_id
            || self.targets().count() != 1
            || !self.contains_target(Target {
                pane_id: added.selected.pane_id,
                run_id: added.selected.run_id,
            })
        {
            return Err(Error::TabUnavailable);
        }
        Ok(())
    }

    pub(crate) fn verify_split(
        &self,
        replacement: &Self,
        split: sodashitsu_protocol::local_tui::TabSplit,
    ) -> Result<(), Error> {
        let selected = split.selected;
        if replacement.selection.scope != self.selection.scope
            || self.selection.is_terminal(selected.pane_id)
            || replacement.selection.layout_digest()? != split.layout_digest
            || replacement.initial_focus != selected.pane_id
        {
            return Err(Error::TabUnavailable);
        }
        let new_target = Target {
            pane_id: selected.pane_id,
            run_id: selected.run_id,
        };
        if !replacement.contains_target(new_target)
            || !self
                .targets()
                .all(|target| replacement.contains_target(target))
        {
            return Err(Error::PaneUnavailable);
        }
        Ok(())
    }

    fn contains_target(&self, target: Target) -> bool {
        self.subscriptions
            .get(&target.pane_id)
            .is_some_and(|entry| entry.target == target)
    }

    pub(crate) fn is_settled(&self) -> bool {
        self.is_settled_for_reconnect(false)
    }

    // The sole outstanding pane input may be the sealed file paste. The old
    // socket is discarded immediately after this reconnect eligibility check.
    pub(crate) fn is_settled_for_reconnect(&self, sealed_file_input: bool) -> bool {
        !self.projections_paused
            && self.remaining.is_empty()
            && self.starting.is_none()
            && self.validation.is_none()
            && self.pending.is_none()
            && (self.input_id.is_none() || sealed_file_input)
            && self
                .subscriptions
                .values()
                .all(|entry| entry.painted(entry.target))
    }

    pub(crate) async fn pause_projections(&mut self) -> Result<(), Error> {
        if !self.is_settled() {
            return Err(Error::Protocol);
        }
        self.send_projection_control(Control::PauseProjections)
            .await
    }

    pub(crate) fn resume_projections(&mut self) -> Result<(), Error> {
        if !self.projections_paused {
            return Err(Error::Protocol);
        }
        self.remaining = self
            .selection
            .terminal_order()
            .into_iter()
            .filter_map(|pane| {
                self.subscriptions.get_mut(&pane).map(|subscription| {
                    subscription.subscribed = false;
                    subscription.confirmed = false;
                    subscription.acknowledged = None;
                    subscription.target
                })
            })
            .collect();
        self.projections_paused = false;
        Ok(())
    }

    pub(crate) fn focus_request(
        &self,
        pane: Uuid,
    ) -> Result<(Uuid, sodashitsu_protocol::local_tui::TabFocus), Error> {
        use sodashitsu_protocol::local_tui::{DisplayedRun, TabFocus};
        let selected = if self.subscriptions.is_empty() {
            pane == self.selection.zoom.unwrap_or(self.initial_focus)
        } else {
            self.subscriptions.contains_key(&pane)
        };
        if !self.is_settled() || !selected {
            return Err(Error::PaneUnavailable);
        }
        let selection = &self.selection;
        let runs = self
            .targets()
            .map(|target| DisplayedRun {
                pane_id: target.pane_id,
                run_id: target.run_id,
            })
            .collect();
        Ok((
            self.connection_id,
            TabFocus {
                workspace_id: selection.scope.workspace,
                tab_id: selection.scope.tab,
                pane_id: pane,
                layout_digest: selection.layout_digest()?,
                runs,
                waiting_notice_id: None,
            },
        ))
    }

    fn subscription(&self, target: Target) -> Result<&Subscription, Error> {
        self.subscriptions
            .get(&target.pane_id)
            .filter(|entry| entry.target == target && entry.subscribed)
            .ok_or(Error::Protocol)
    }

    pub(crate) fn is_confirmed(&self, target: Target) -> Result<bool, Error> {
        Ok(self.subscription(target)?.confirmed)
    }

    pub(crate) fn initial_deadline(&self, target: Target) -> Option<Instant> {
        self.starting
            .filter(|(initial, _)| *initial == target)
            .map(|(_, deadline)| deadline)
    }

    pub(crate) fn confirm(&mut self, stamp: Stamp) -> Result<(), Error> {
        if self.is_confirmed(stamp.target)?
            || self
                .starting
                .is_none_or(|(target, _)| target != stamp.target)
            || self.validation.is_some()
            || self
                .pending
                .as_ref()
                .is_some_and(|request| matches!(request.command, Control::Confirm(_)))
        {
            return Err(Error::Protocol);
        }
        self.validation = Some(stamp);
        Ok(())
    }

    pub(crate) fn control_at(&self) -> Option<Instant> {
        let control = self
            .pending
            .as_ref()
            .map(|pending| pending.deadline)
            .or_else(|| {
                (self.validation.is_some()
                    || (self.starting.is_none()
                        && (!self.remaining.is_empty()
                            || self.waiting.as_ref().is_some_and(|waiting| {
                                waiting.can_start() || waiting.decisions.can_progress()
                            })
                            || self.questions.as_ref().is_some_and(Questions::can_progress)
                            || self.needs_agent_display_seen()
                            || self.needs_agent_display_watch())))
                .then_some(self.next_send)
            });
        control
            .into_iter()
            .chain(self.starting.map(|(_, deadline)| deadline))
            .chain(
                self.questions
                    .as_ref()
                    .and_then(Questions::pending)
                    .map(|(_, deadline)| deadline),
            )
            .min()
    }

    pub(crate) async fn send_control(&mut self) -> Result<(), Error> {
        if self
            .questions
            .as_ref()
            .and_then(Questions::pending)
            .is_some_and(|(_, deadline)| Instant::now() >= deadline)
        {
            return Err(if self.responding_to_question() {
                Error::QuestionUnknown
            } else {
                Error::Transport
            });
        }
        if self.pending.is_some()
            || self
                .starting
                .is_some_and(|(_, deadline)| Instant::now() >= deadline)
        {
            return Err(Error::Transport);
        }
        let command = if let Some(stamp) = self.validation.take() {
            Control::Confirm(stamp)
        } else if self.starting.is_some() {
            return Err(Error::Protocol);
        } else if self
            .questions
            .as_ref()
            .is_some_and(Questions::needs_registration)
        {
            // A newly painted pane can immediately run sodactl ask. The WS must
            // register its screen before giving that pane a usable projection.
            return self.progress_questions().await;
        } else if let Some(target) = self.remaining.pop_front() {
            Control::Subscribe(target)
        } else if self.waiting.as_ref().is_some_and(Waiting::can_start) {
            return self.start_waiting().await;
        } else if self
            .waiting
            .as_ref()
            .is_some_and(|waiting| waiting.decisions.can_progress())
        {
            let id = self.request_id()?;
            let message = self
                .waiting
                .as_mut()
                .and_then(|waiting| waiting.decisions.progress(id))
                .ok_or(Error::Protocol)?;
            self.send(message).await?;
            self.next_send = Instant::now() + CONTROL_SPACING;
            return Ok(());
        } else if self.questions.as_ref().is_some_and(Questions::can_progress) {
            return self.progress_questions().await;
        } else if self.needs_agent_display_seen() {
            return self.send_agent_display_seen().await;
        } else if self.needs_agent_display_watch() {
            return self.start_agent_display_watch().await;
        } else {
            return self.progress_questions().await;
        };
        self.send_projection_control(command).await
    }

    async fn send_projection_control(&mut self, command: Control) -> Result<(), Error> {
        let id = self.request_id()?;
        let message = match command {
            Control::Subscribe(target) => {
                let mut params = json!({"pane_id":target.pane_id,"run_id":target.run_id});
                if self.inline_images {
                    params["inline_images"] = json!(true);
                }
                json!({"id":id, "method":"pane_subscribe", "params":params})
            }
            Control::Confirm(stamp) => {
                json!({"id":id,"method":"pane_confirm","params":stamp.params()})
            }
            Control::PauseProjections => json!({"id":id,"method":"pane_unsubscribe_all"}),
        };
        self.send(message).await?;
        let now = Instant::now();
        if let Control::Subscribe(target) = command {
            self.starting = Some((target, now + FIRST_PROJECTION_TIME));
        }
        self.next_send = now + CONTROL_SPACING;
        self.pending = Some(Pending {
            id,
            command,
            deadline: now + REPLY_TIME,
        });
        Ok(())
    }

    async fn start_waiting(&mut self) -> Result<(), Error> {
        let id = self.request_id()?;
        let selection = self
            .waiting
            .as_mut()
            .and_then(|waiting| waiting.start(id))
            .ok_or(Error::Protocol)?;
        self.send(json!({"id":id,"method":live::SUBSCRIBE,"params":selection}))
            .await?;
        self.next_send = Instant::now() + CONTROL_SPACING;
        Ok(())
    }

    async fn progress_questions(&mut self) -> Result<(), Error> {
        let id = self.request_id()?;
        let message = self
            .questions
            .as_mut()
            .and_then(|questions| questions.progress(id))
            .ok_or(Error::Protocol)?;
        self.send(message).await?;
        self.next_send = Instant::now() + CONTROL_SPACING;
        Ok(())
    }

    pub(crate) async fn receive(&mut self) -> Result<TabEvent, Error> {
        loop {
            let text = read_text(&mut self.socket).await.map_err(|error| {
                if error == Error::Transport && self.responding_to_question() {
                    Error::QuestionUnknown
                } else {
                    error
                }
            })?;
            let header: PacketHeader<'_> = decode(text.as_bytes())?;
            let event = header.event.unwrap_or_default();
            if let Some(frame) = FrameKind::from_event(event) {
                let target = header.frame_target()?;
                self.subscription(target)?;
                if self
                    .pending
                    .as_ref()
                    .is_some_and(|pending| matches!(pending.command, Control::PauseProjections))
                {
                    // The ordered stream may still contain frames from before the pause reply.
                    continue;
                }
                if self.projections_paused {
                    return Err(Error::Protocol);
                }
                return Ok(TabEvent::Frame(target, frame, text));
            }
            match event {
                "agent_display_changed" => {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text)
                        && let Some(rows) = val.get("rows").and_then(|v| v.as_array())
                        && self.apply_agent_display_rows(rows)
                    {
                        return Ok(TabEvent::MetadataChanged);
                    }
                }
                "graph_settings_changed" => {
                    if self.graph.changed(&text) {
                        return Ok(TabEvent::MetadataChanged);
                    }
                }
                "graph_remote_catalog_changed" => {
                    if self.graph.catalog_changed(&text) {
                        return Ok(TabEvent::MetadataChanged);
                    }
                }
                "state_changed" => {
                    let document = load_state(&text)?;
                    // The graph joins names by all three IDs and must observe the
                    // complete document before checking the former tab selection.
                    self.graph_metadata = document.clone();
                    let live_panes: std::collections::HashSet<Uuid> = document
                        .snapshot()
                        .workspaces
                        .iter()
                        .flat_map(|ws| ws.tabs.iter())
                        .flat_map(|tab| tab.panes.iter())
                        .map(|p| p.id)
                        .collect();
                    self.all_pane_runs.retain(|id, _| live_panes.contains(id));
                    self.agent_display_observed
                        .retain(|id| live_panes.contains(id));
                    self.agent_display_states
                        .retain(|id, _| live_panes.contains(id));
                    self.agent_display_labels
                        .retain(|id, _| live_panes.contains(id));
                    self.agent_meta.retain(|id, _| live_panes.contains(id));
                    self.agent_display_done_meta
                        .retain(|id, _| live_panes.contains(id));
                    if self.graph_active {
                        return Ok(TabEvent::MetadataChanged);
                    }
                    let selection_changed = self
                        .selection
                        .accept_layout_or_chrome_update(&document)?;
                    self.snapshot_focus = snapshot_focus(&document);
                    let label = tab_label(&document, self.selection.scope)?;
                    let workspace_label = workspace_label(&document, self.selection.scope)?;
                    let pane_labels = pane_labels(&document, self.selection.scope)?;
                    let label_changed = selection_changed
                        || self.label != label
                        || self.workspace_label != workspace_label
                        || self.pane_labels != pane_labels;
                    self.pane_labels = pane_labels;
                    self.workspace_label = workspace_label;
                    self.label = label;
                    let project = project_dir(&document, self.selection.scope.workspace)?;
                    let changed = self.project_dir != project;
                    if changed {
                        self.project_dir = project;
                        self.project_generation = self.project_generation.wrapping_add(1);
                    }
                    let mut waiting_changed = false;
                    if self.observes_waiting() {
                        let labels = waiting::labels(&document, self.selection.scope.workspace);
                        if labels != self.waiting_labels {
                            self.waiting_labels = labels;
                            if self.inbox.status() != InboxStatus::Closed
                                || self
                                    .waiting
                                    .as_ref()
                                    .is_some_and(|waiting| !waiting.rows().is_empty())
                            {
                                waiting_changed = true;
                            }
                        }
                    }
                    if label_changed {
                        return Ok(TabEvent::MetadataChanged);
                    }
                    if changed || waiting_changed {
                        return Ok(TabEvent::WaitingChanged);
                    }
                }
                notifications::inbox::CHANGED => {
                    if self.inbox.changed(&text) {
                        return Ok(TabEvent::WaitingChanged);
                    }
                }
                live::CHANGED => {
                    if self
                        .waiting
                        .as_mut()
                        .is_some_and(|waiting| waiting.changed(&text))
                    {
                        return Ok(TabEvent::WaitingChanged);
                    }
                }
                notifications::CHANGED => {
                    if self
                        .waiting
                        .as_mut()
                        .is_some_and(|waiting| waiting.decisions.changed(&text))
                    {
                        return Ok(TabEvent::WaitingChanged);
                    }
                }
                questions::CHANGED => {
                    let questions = self.questions.as_mut().ok_or(Error::Protocol)?;
                    questions.changed();
                    return Ok(TabEvent::QuestionChanged);
                }
                "" => {
                    if take_input_reply(&mut self.input_id, &text)? {
                        return Ok(TabEvent::InputReply(text));
                    }
                    let id = reply_id(&text)?;
                    if self.agent_display_seen_pending_id == Some(id) {
                        self.agent_display_seen_pending_id = None;
                        let _ = response(&text, id);
                        continue;
                    }
                    if self.agent_display_pending_id == Some(id) {
                        self.agent_display_pending_id = None;
                        match response(&text, id) {
                            Ok(body) => {
                                self.agent_display_failures = 0;
                                self.agent_display_retry_after = None;
                                if let Ok(val) =
                                    serde_json::from_str::<serde_json::Value>(body.get())
                                    && let Some(rows) = val.get("rows").and_then(|v| v.as_array())
                                    && self.apply_agent_display_rows(rows)
                                {
                                    return Ok(TabEvent::MetadataChanged);
                                }
                            }
                            Err(_) => {
                                let unsupported = text.contains("\"method_not_found\"")
                                    || text.contains("\"unsupported\"")
                                    || text.contains("\"unknown_method\"");
                                if unsupported {
                                    self.agent_display_unsupported = true;
                                } else {
                                    self.agent_display_failures =
                                        self.agent_display_failures.saturating_add(1).min(5);
                                    let secs = (1u64 << self.agent_display_failures).min(30);
                                    self.agent_display_retry_after =
                                        Some(Instant::now() + Duration::from_secs(secs));
                                    self.agent_display_targets.clear();
                                }
                            }
                        }
                        continue;
                    }
                    if let Some(wake) = self.file_lane.reply(id, &text)? {
                        if wake {
                            return Ok(TabEvent::FileChanged);
                        }
                        continue;
                    }
                    if self.graph.forms.reply(id, &text) {
                        return Ok(TabEvent::MetadataChanged);
                    }
                    if self
                        .graph
                        .reply(id, response(&text, id).ok().map(|body| body.get()))
                    {
                        return Ok(TabEvent::MetadataChanged);
                    }
                    if let Some(changed) = self
                        .inbox
                        .reply(id, response(&text, id).ok().map(|body| body.get()))?
                    {
                        if changed {
                            return Ok(TabEvent::WaitingChanged);
                        }
                        continue;
                    }
                    if let Some(waiting) = self.waiting.as_mut()
                        && let Some(id) = waiting.pending()
                        && id == reply_id(&text)?
                    {
                        let was_active = waiting.is_active();
                        if waiting.accept_reply(response(&text, id).ok())
                            || (!was_active && waiting.is_active())
                        {
                            return Ok(TabEvent::WaitingChanged);
                        }
                        continue;
                    }
                    if let Some(waiting) = self.waiting.as_mut() {
                        let id = reply_id(&text)?;
                        if waiting.decisions.waiting_for(id) {
                            waiting.decisions.reply(id, &text, Instant::now());
                            return Ok(TabEvent::WaitingChanged);
                        }
                    }
                    if let Some(questions) = self.questions.as_mut()
                        && let Some((id, _)) = questions.pending()
                        && id == reply_id(&text)?
                    {
                        questions.reply(response(&text, id))?;
                        return Ok(TabEvent::QuestionChanged);
                    }
                    return self.reply(&text);
                }
                _ => return Err(Error::Protocol),
            }
        }
    }

    fn reply(&mut self, text: &Utf8Bytes) -> Result<TabEvent, Error> {
        let request = self.pending.take().ok_or(Error::Protocol)?;
        if Instant::now() >= request.deadline {
            return Err(Error::Transport);
        }
        let result = response(text, request.id)?.get();
        match request.command {
            Control::Subscribe(target) => {
                if !decode::<Subscribed>(result.as_bytes())?.subscribed {
                    return Err(Error::PaneUnavailable);
                }
                let entry = self
                    .subscriptions
                    .get_mut(&target.pane_id)
                    .ok_or(Error::Protocol)?;
                entry.subscribed = true;
                Ok(TabEvent::Subscribed)
            }
            Control::Confirm(stamp) => {
                let _ = self
                    .selection
                    .accept_layout_or_chrome_update(&parse_document(result)?)?;
                let entry = self
                    .subscriptions
                    .get_mut(&stamp.target.pane_id)
                    .ok_or(Error::Protocol)?;
                entry.confirmed = true;
                Ok(TabEvent::Confirmed(stamp))
            }
            Control::PauseProjections => {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Unsubscribed {
                    unsubscribed: bool,
                }
                if !decode::<Unsubscribed>(result.as_bytes())?.unsubscribed {
                    return Err(Error::Protocol);
                }
                self.projections_paused = true;
                Ok(TabEvent::ProjectionsPaused)
            }
        }
    }

    pub(crate) async fn ack(&mut self, stamp: Stamp) -> Result<(), Error> {
        let entry = self.subscription(stamp.target)?;
        if !entry.confirmed
            || stamp.sequence == 0
            || entry
                .acknowledged
                .is_some_and(|previous| previous >= stamp.sequence)
        {
            return Err(Error::Protocol);
        }
        let deadline = self.initial_deadline(stamp.target);
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(Error::Transport);
        }
        // Once started, do not cancel and retry this ACK: the websocket may
        // already have accepted it even if a deadline or resize arrives.
        self.send(json!({"id":0,"method":"pane_ack","params":stamp.params()}))
            .await?;
        if deadline.is_some() {
            self.starting = None;
        }
        self.subscriptions
            .get_mut(&stamp.target.pane_id)
            .ok_or(Error::Protocol)?
            .acknowledged = Some(stamp.sequence);
        Ok(())
    }

    pub(crate) async fn keepalive(&mut self) -> Result<(), Error> {
        timeout(
            WRITE_TIME,
            self.socket.send(Message::Ping(Default::default())),
        )
        .await
        .map_err(|_| Error::Transport)?
        .map_err(|_| Error::Transport)
    }

    pub(crate) async fn input(
        &mut self,
        target: Target,
        bytes: &[u8],
    ) -> Result<PendingInput, Error> {
        let subscription = self.subscriptions.get(&target.pane_id);
        if self.input_id.is_some()
            || subscription.is_none_or(|entry| !entry.accepts_input(target, bytes))
        {
            return Err(Error::InputRejected);
        }
        let id = self.request_id()?;
        let (pending, message) = pane_input_request(id, target, bytes);
        self.send(message).await?;
        self.input_id = Some(id);
        Ok(pending)
    }

    pub(crate) fn clipboard_target(&self, target: Target) -> Result<ClipboardTarget, Error> {
        if !self.subscription(target)?.painted(target) {
            return Err(Error::PaneUnavailable);
        }
        Ok(ClipboardTarget::new(self.connection_id, target))
    }

    fn request_id(&mut self) -> Result<u32, Error> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(Error::Protocol)?;
        Ok(id)
    }

    pub(crate) fn file_available(&self) -> bool {
        self.file_lane.available()
    }

    pub(crate) fn file_retire(&mut self, bundle: Uuid) {
        self.file_lane.retire(bundle);
    }

    pub(crate) fn file_reply(&mut self) -> Option<super::dropped_file::FileReply> {
        self.file_lane.take()
    }

    pub(crate) async fn file_send(
        &mut self,
        bundle: Uuid,
        transfer: Uuid,
        kind: super::dropped_file::FileKind,
        params: serde_json::Value,
    ) -> Result<(), Error> {
        use super::dropped_file::FileKind;
        if self.local {
            return Err(Error::RemoteUnsupported);
        }
        if params.get("transfer_id").and_then(|v| v.as_str()) != Some(transfer.to_string().as_str())
        {
            return Err(Error::Protocol);
        }
        use sodashitsu_protocol::dropped_file::remote;
        let valid = match kind {
            FileKind::Begin => remote::Begin::parse(params.clone()).is_ok(),
            FileKind::Chunk { next_offset } => {
                remote::Chunk::parse(params.clone()).is_ok_and(|chunk| {
                    chunk.offset.checked_add(chunk.bytes.len() as u64) == Some(next_offset)
                })
            }
            FileKind::Commit | FileKind::Cancel => remote::Selection::parse(params.clone()).is_ok(),
        };
        if !valid {
            return Err(Error::Protocol);
        }
        let method = match kind {
            FileKind::Begin => "dropped_file_begin",
            FileKind::Chunk { .. } => "dropped_file_chunk",
            FileKind::Commit => "dropped_file_commit",
            FileKind::Cancel => "dropped_file_cancel",
        };
        let id = self.request_id()?;
        self.file_lane.register(id, bundle, transfer, kind)?;
        self.send(json!({"id": id, "method": method, "params": params}))
            .await
    }

    async fn send(&mut self, value: serde_json::Value) -> Result<(), Error> {
        timeout(WRITE_TIME, send_json(&mut self.socket, value))
            .await
            .map_err(|_| Error::Transport)?
    }
}

fn take_input_reply(input_id: &mut Option<u32>, text: &Utf8Bytes) -> Result<bool, Error> {
    if let Some(expected) = *input_id
        && expected == reply_id(text)?
    {
        input_id.take();
        return Ok(true);
    }
    Ok(false)
}

fn reply_id(text: &Utf8Bytes) -> Result<u32, Error> {
    #[derive(Deserialize)]
    struct ReplyId {
        id: u32,
    }
    Ok(decode::<ReplyId>(text.as_bytes())?.id)
}

impl Stamp {
    fn params(self) -> serde_json::Value {
        json!({
            "pane_id":self.target.pane_id,
            "run_id":self.target.run_id,
            "sequence":self.sequence.to_string()
        })
    }
}

#[derive(Deserialize)]
struct PacketHeader<'a> {
    #[serde(borrow)]
    event: Option<&'a str>,
    #[serde(borrow)]
    pane_id: Option<&'a RawValue>,
    #[serde(borrow)]
    run_id: Option<&'a RawValue>,
}

impl PacketHeader<'_> {
    fn frame_target(&self) -> Result<Target, Error> {
        let pane_id = self.pane_id.ok_or(Error::Protocol)?;
        let run_id = self.run_id.ok_or(Error::Protocol)?;
        Ok(Target {
            pane_id: decode(pane_id.get().as_bytes())?,
            run_id: decode(run_id.get().as_bytes())?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_domain::{Group, Snapshot, Workspace};

    #[tokio::test]
    async fn retired_file_reply_does_not_steal_input_or_frames_on_real_socket() {
        use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = async {
            let (socket, _) = listener.accept().await.unwrap();
            tokio_tungstenite::accept_hdr_async(socket, |_: &Request, mut response: Response| {
                response.headers_mut().insert(
                    "sec-websocket-protocol",
                    sodashitsu_management_client::PROTOCOL.parse().unwrap(),
                );
                Ok(response)
            })
            .await
            .unwrap()
        };
        let endpoint =
            sodashitsu_management_client::loopback::Loopback::parse(&format!("http://{address}"))
                .unwrap();
        let (socket, mut peer) = tokio::join!(
            endpoint.open("Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X"),
            server
        );
        let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let target = Target {
            pane_id: workspace.tabs[0].panes[0].id,
            run_id: Uuid::new_v4(),
        };
        let document = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            focus: None,
            groups: vec![],
        })
        .unwrap();
        let mut connection = test_connection(socket.unwrap(), &document, target);
        let bundle = Uuid::new_v4();
        let transfer = Uuid::new_v4();
        connection
            .file_lane
            .register(
                2,
                bundle,
                transfer,
                super::super::dropped_file::FileKind::Chunk { next_offset: 4 },
            )
            .unwrap();
        connection.file_retire(bundle);
        connection.input_id = Some(3);
        peer.send(Message::Text(
            json!({"id":2,"result":{"next_offset":4}})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        peer.send(Message::Text(
            json!({"id":3,"result":{"accepted_bytes":1}})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        peer.send(Message::Text(
            json!({"event":"terminal_begin","pane_id":target.pane_id,"run_id":target.run_id})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        assert!(matches!(
            connection.receive().await.unwrap(),
            TabEvent::InputReply(_)
        ));
        assert!(connection.file_available());
        assert!(
            matches!(connection.receive().await.unwrap(), TabEvent::Frame(actual, FrameKind::TerminalBegin, _) if actual == target)
        );
    }

    #[tokio::test]
    async fn arrangement_candidate_can_verify_before_paint_without_replacing_expected_run() {
        use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = async {
            let (socket, _) = listener.accept().await.unwrap();
            tokio_tungstenite::accept_hdr_async(socket, |_: &Request, mut response: Response| {
                response.headers_mut().insert(
                    "sec-websocket-protocol",
                    sodashitsu_management_client::PROTOCOL.parse().unwrap(),
                );
                Ok(response)
            })
            .await
            .unwrap()
        };
        let endpoint =
            sodashitsu_management_client::loopback::Loopback::parse(&format!("http://{address}"))
                .unwrap();
        let (socket, _server) = tokio::join!(
            endpoint.open("Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X"),
            server
        );
        let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let pane = workspace.tabs[0].panes[0].id;
        let document = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            focus: None,
            groups: vec![],
        })
        .unwrap();
        let target = Target {
            pane_id: pane,
            run_id: Uuid::new_v4(),
        };
        let mut candidate = test_connection(socket.unwrap(), &document, target);
        assert!(!candidate.is_settled());
        assert!(candidate.arrangement_screen(pane, Some(target)).is_err());
        let expected = candidate.arrangement_state(pane, Some(target)).unwrap();
        assert!(candidate.verify_arrangement_screen(&expected).is_ok());
        let mut wrong = expected.clone();
        wrong.input.as_mut().unwrap().run_id = Uuid::new_v4();
        wrong.visible_runs[0].run_id = wrong.input.as_ref().unwrap().run_id;
        assert!(candidate.verify_arrangement_screen(&wrong).is_err());
        assert_eq!(expected.input.unwrap().run_id, target.run_id);
    }

    #[test]
    fn label_metadata_does_not_change_selection_proof() {
        let mut workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let tab = workspace.tabs[0].id;
        let scope = TabScope {
            workspace: workspace.id,
            tab,
        };
        let document = |workspace| {
            SessionDocument::new(Snapshot {
                saved_ms: 0,
                workspaces: vec![workspace],
                focus: None,
                groups: vec![],
            })
            .unwrap()
        };
        let before = document(workspace.clone());
        let selection = TabSelection::read(&before, tab).unwrap().0;
        workspace.tabs[0].label = "名前\u{1b}".into();
        let pane = workspace.tabs[0].panes[0].id;
        workspace.tabs[0].panes[0].label = Some("明示名".into());
        let after = document(workspace);
        assert_eq!(tab_label(&after, scope).unwrap(), "名前\u{1b}");
        assert_eq!(pane_labels(&before, scope).unwrap().get(&pane), Some(&None));
        assert_eq!(
            pane_labels(&after, scope).unwrap().get(&pane),
            Some(&Some("明示名".into()))
        );
        assert!(selection.verify(&after).is_ok());
    }

    #[test]
    fn pane_candidate_does_not_replace_original_run_proof() {
        let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let tab = workspace.tabs[0].id;
        let pane = workspace.tabs[0].panes[0].id;
        let doc = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            focus: None,
            groups: vec![],
        })
        .unwrap();
        let selection = TabSelection::read(&doc, tab).unwrap().0;
        let old = Target {
            pane_id: pane,
            run_id: Uuid::from_u128(1),
        };
        let new = Target {
            pane_id: pane,
            run_id: Uuid::from_u128(2),
        };
        let proof = sodashitsu_protocol::local_tui::TabProof {
            workspace_id: selection.scope.workspace,
            tab_id: tab,
            layout_digest: selection.layout_digest().unwrap(),
            selected_pane_id: pane,
            runs: vec![sodashitsu_protocol::local_tui::DisplayedRun {
                pane_id: pane,
                run_id: old.run_id,
            }],
        };
        assert!(pane_proof_runs_match(&selection, vec![old], &proof));
        assert!(
            !pane_proof_runs_match(&selection, vec![new], &proof),
            "a newly connected run cannot replace the actor's original run"
        );
    }

    #[test]
    fn restore_empty_and_changed_run_require_explicit_selection() {
        let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let tab = workspace.tabs[0].id;
        let pane = workspace.tabs[0].panes[0].id;
        let document = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            focus: None,
            groups: vec![],
        })
        .unwrap();
        let selection = TabSelection::read(&document, tab).unwrap().0;
        let empty = TabRestore {
            selection: selection.clone(),
            targets: vec![],
            active: None,
            stopped_selection: Some(pane),
        };
        let old = Target {
            pane_id: pane,
            run_id: Uuid::from_u128(1),
        };
        let new = Target {
            run_id: Uuid::from_u128(2),
            ..old
        };
        assert_eq!(verify_restore_parts(&selection, vec![], &empty), Ok(()));
        assert_eq!(empty.pane_return_proof().unwrap().selected_pane_id, pane);
        assert_eq!(
            verify_restore_parts(&selection, vec![new], &empty),
            Err(Error::PaneUnavailable)
        );
        let saved = TabRestore {
            selection: selection.clone(),
            targets: vec![old],
            active: Some(old),
            stopped_selection: None,
        };
        assert_eq!(verify_restore_parts(&selection, vec![old], &saved), Ok(()));
        assert_eq!(
            verify_restore_parts(&selection, vec![new], &saved),
            Err(Error::PaneUnavailable)
        );
    }

    #[test]
    fn one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early() {
        let target = Target {
            pane_id: Uuid::from_u128(11),
            run_id: Uuid::from_u128(12),
        };
        let raw = json!({"event":"terminal_rows", "pane_id": target.pane_id,
            "run_id":target.run_id,"rows":[]})
        .to_string();
        let header: PacketHeader<'_> = decode(raw.as_bytes()).unwrap();
        assert_eq!(header.event, Some("terminal_rows"));
        assert_eq!(header.frame_target().unwrap(), target);

        for raw in [
            br#"{"event":"terminal_begin","pane_id":[]} "#.as_slice(),
            br#"{"event":"terminal_commit","run_id":null}"#,
        ] {
            let header: PacketHeader<'_> = decode(raw).unwrap();
            assert!(matches!(header.frame_target(), Err(Error::Protocol)));
        }
        assert!(
            decode::<PacketHeader<'_>>(
                br#"{"event":"terminal_rows","pane_id":null,"pane_id":null}"#
            )
            .is_err()
        );
        let header: PacketHeader<'_> =
            decode(br#"{"event":"state_changed","pane_id":{"other":true}}"#).unwrap();
        assert_eq!(header.event, Some("state_changed"));
    }

    #[test]
    fn an_exact_terminal_is_located_in_its_workspace_even_when_not_active() {
        let mut workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let first = workspace.active_tab_id;
        let mut selected = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let tab = selected.tabs.remove(0);
        let expected = tab.id;
        let workspace_id = workspace.id;
        let pane_id = tab.panes[0].id;
        assert_ne!(first, expected);
        workspace.tabs.push(tab);
        let document = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            focus: None,
            groups: vec![],
        })
        .unwrap();
        assert_eq!(
            tab_for_terminal(&document, workspace_id, pane_id),
            Some(expected)
        );
        assert_eq!(
            tab_for_terminal(&document, Uuid::from_u128(53), pane_id),
            None
        );
    }

    #[test]
    fn workspace_choices_use_the_rendered_order_and_keep_the_shown_identity() {
        let create = |folder: &str| Workspace::single(folder.into(), "/bin/sh".into()).unwrap();
        let group = Group {
            id: Uuid::from_u128(100),
            label: "Project".into(),
            collapsed: true,
        };
        let mut current = create("/tmp/current");
        current.group_id = Some(group.id);
        let mut hidden = create("/tmp/hidden");
        hidden.group_id = Some(group.id);
        let mut selected = create("/tmp/fallback");
        selected.label = "Visible title".into();
        let latest = create("/tmp/latest").tabs.pop().unwrap();
        selected.active_tab_id = latest.id;
        selected.tabs.push(latest);
        let plain = create("/tmp/plain");
        let scope = TabScope {
            workspace: current.id,
            tab: current.active_tab_id,
        };
        let make_doc = |workspaces| {
            SessionDocument::new(Snapshot {
                saved_ms: 0,
                workspaces,
                focus: None,
                groups: vec![group.clone()],
            })
            .unwrap()
        };
        let shown = make_doc(vec![
            plain.clone(),
            selected.clone(),
            hidden.clone(),
            current.clone(),
        ]);
        let items = workspace_choices(&shown, current.id);
        assert_eq!(
            items
                .iter()
                .map(|item| (item.id, item.title.as_str()))
                .collect::<Vec<_>>(),
            [
                (current.id, "current"),
                (plain.id, "plain"),
                (selected.id, "Visible title")
            ],
        );
        let after = make_doc(vec![
            selected.clone(),
            current.clone(),
            plain.clone(),
            hidden.clone(),
        ]);
        let target = items[2].id;
        assert_eq!(
            tab_for_workspace(&after, scope, target),
            Ok(Some(selected.active_tab_id))
        );
        assert_eq!(tab_for_workspace(&after, scope, current.id), Ok(None));
        assert_eq!(
            tab_for_workspace(&make_doc(vec![current, plain, hidden]), scope, target),
            Err(Error::TabUnavailable)
        );
    }

    #[test]
    fn tab_selection_uses_the_current_workspaces_order_and_wraps() {
        let workspace = || Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let mut owner = workspace();
        let other = workspace();
        let first = owner.tabs[0].id;
        let second = workspace().tabs.pop().unwrap();
        let second_id = second.id;
        owner.tabs.push(second);
        let from = TabScope {
            workspace: owner.id,
            tab: first,
        };
        let invalid = TabScope {
            workspace: other.id,
            tab: first,
        };
        let document = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![other, owner],
            focus: None,
            groups: vec![],
        })
        .unwrap();
        for action in [
            TabMove::Relative(Cycle::Next),
            TabMove::Relative(Cycle::Previous),
            TabMove::Number(2),
        ] {
            assert_eq!(tab_for_move(&document, from, action), Ok(Some(second_id)));
        }
        for action in [TabMove::Number(0), TabMove::Number(1), TabMove::Number(9)] {
            assert_eq!(tab_for_move(&document, from, action), Ok(None));
        }
        assert_eq!(
            tab_for_move(&document, invalid, TabMove::Number(1)),
            Err(Error::TabUnavailable)
        );
    }

    #[test]
    fn unrelated_tabs_do_not_rebind_the_selected_geometry() {
        let chosen = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let other = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let tab = chosen.tabs[0].id;
        let pane = chosen.tabs[0].panes[0].id;
        let document = |chosen, other| {
            SessionDocument::new(Snapshot {
                saved_ms: 0,
                workspaces: vec![chosen, other],
                focus: None,
                groups: vec![],
            })
            .unwrap()
        };
        let initial = document(chosen.clone(), other.clone());
        let (selection, initial_focus) = TabSelection::read(&initial, tab).unwrap();
        assert_eq!(initial_focus, pane);
        assert_eq!(selection.terminal_order(), [pane]);
        let mut changed_other = other;
        changed_other.tabs[0].label = "after".into();
        assert!(
            selection
                .verify(&document(chosen.clone(), changed_other.clone()))
                .is_ok()
        );
        let mut zoomed = chosen;
        zoomed.tabs[0].zoomed_pane_id = Some(pane);
        assert_eq!(
            selection.verify(&document(zoomed, changed_other)),
            Err(Error::TabUnavailable)
        );
    }

    #[test]
    fn input_requires_the_acknowledged_target_and_run() {
        let target = Target {
            pane_id: Uuid::from_u128(1),
            run_id: Uuid::from_u128(2),
        };
        let mut entry = Subscription {
            target,
            subscribed: true,
            confirmed: true,
            acknowledged: None,
        };
        assert!(!entry.accepts_input(target, b"before paint"));
        entry.acknowledged = Some(1);
        assert!(entry.accepts_input(target, b"after ACK"));
        assert!(!entry.accepts_input(
            Target {
                run_id: Uuid::from_u128(3),
                ..target
            },
            b"new run"
        ));
        assert!(!entry.accepts_input(target, &[]));
    }

    #[test]
    fn input_and_control_replies_do_not_consume_one_another() {
        let mut id = Some(3);
        assert!(!take_input_reply(&mut id, &r#"{"id":4,"result":{}}"#.into()).unwrap());
        assert_eq!(id, Some(3));
        let reply = r#"{"id":3,"result":{"accepted_bytes":3}}"#.into();
        assert!(take_input_reply(&mut id, &reply).unwrap());
        assert_eq!(id, None);
        PendingInput { id: 3, bytes: 3 }.accept(&reply).unwrap();
        assert!(!take_input_reply(&mut id, &reply).unwrap());
    }
}
