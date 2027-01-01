//! Paint verified tab projections and optionally operate one of those runs.
use super::{
    ClipboardJob, ClipboardResult, Error, Exit, Outer, RECONNECT_TIME, SEND_TIME, Stop,
    clipboard_notice, expiry, keyboard, retry_transport,
};
use crate::{
    connection::{
        self, Endpoint, KEEPALIVE_INTERVAL, TabScope,
        tab::{DecisionDisplay, Question, Stamp, TabConnection, TabEvent},
    },
    graphics,
    input::{
        Action, BranchKey, ForkKey, GitKey, GraphKey, HistoryKey, LocalWorkspaceKey, MachineKey,
        Overlay, QuestionFormInput, QuestionKey, ScheduleKey, TabManagementKey, ToolsPanelKey,
        WaitingKey, WorkspaceKey,
    },
    interactive::{Interactive, Job, LocalAction, Owner, PaneMouse},
    navigation::{Cycle, PaneDirection, TabEdit, TabMove, pane_in_direction},
    projection::Projection,
    screen::{
        CursorMode, TabBarChrome, Viewport, clear_and_heading, clear_and_tab_bar_chrome,
        paint_sidebar, paint_system_footer, pane_body_visible, pane_cursor_visible,
        pane_frame_heading, refresh_tab_bar_chrome, visible_body_with_viewport, workspace_picker,
    },
    tab_layout::{PaneBox, arrange_in, chrome_regions},
    tty::{ImageScope, Terminal},
};
use futures_util::FutureExt;
use sodashitsu_management_client::agent_fork::Location;
use sodashitsu_protocol::{
    notifications::{Status, live::LiveNotice},
    pane_invocation::Target,
};
use std::{
    borrow::Cow,
    collections::{HashMap, VecDeque},
    future::{Future, pending},
    ops::AsyncFnOnce,
    sync::Arc,
    time::Duration,
};
use tokio::time::{Instant, Interval, MissedTickBehavior, interval_at, sleep_until, timeout};
use uuid::Uuid;

mod file_transfer;
mod layout_restore;
mod machine;
mod pane_arrangement;
mod pane_management;
mod pane_transfer;
mod scrollback;
mod tab_management;
mod workspace_management;
mod workspace_organization;
use scrollback::{BrowsePhase, BrowseSession, CopyIntent, ForwardGesture, FrameWitness};
mod questions;
use questions::QuestionView;
mod git;
mod graph;
mod history;
mod inbox;
mod local_inspection;
mod local_work;
mod local_workspace;
mod schedule;
mod session_tools;
mod tools_panel;
mod waiting;
use waiting::WaitingView;
mod agent_fork;
use agent_fork::{ForkWatch, finish_view};

const RESTORE_TAB_TIME: Duration = Duration::from_secs(20);
const WORKSPACE_CHOICE_TIME: Duration = Duration::from_secs(3);
const OVERLAY_QUEUED_EVENTS: usize = 512;
const OVERLAY_QUEUED_BYTES: usize = 16 * crate::projection::FRAME_BYTES;

pub(super) async fn run(
    terminal: &Terminal,
    connection: TabConnection,
    stop: Stop,
    resize: super::ResizeSignal,
    quit_prefix: bool,
    cursor_mode: CursorMode,
    input: Option<Interactive>,
    upload: (Endpoint, &str),
    source: &mut crate::file_source::FileSourceHost,
) -> Result<Exit, Error> {
    let signals = Signals {
        stop,
        resize,
        quit_prefix,
        input,
        cycle: None,
        pane_direction: None,
        tab_move: None,
        workspace_key: None,
        machine_key: None,
        machine_unknown: false,
        machine_cancel_enabled: false,
        machine_realm: None,
        remote: false,
        git_supported: true,
        question_key: None,
        question_form_keys: Vec::new(),
        waiting_key: None,
        fork_key: None,
        fork_branch_keys: Vec::new(),
        schedule_keys: Vec::new(),
        history_key: None,
        git_keys: Vec::new(),
        tools_panel_keys: Vec::new(),
        workspace_persistent: local_workspace::WorkspacePersistent::default(),
        workspace_report: std::sync::Arc::default(),
        local_workspace_keys: Vec::new(),
        workspace_file: local_workspace::FileBackground::default(),
        workspace_project: local_workspace::ProjectBackground::default(),
        local_work: local_work::Background::default(),
        session_tools_draft: None,
        local_work_keys: Vec::new(),
        local_inspection_keys: Vec::new(),
        graph_keys: Vec::new(),
        window_actions: Vec::new(),
        tab_management_keys: Vec::new(),
        file_toggle: None,
        file_origin: None,
        file_result: None,
        file_report: std::sync::Arc::default(),
        edit_tab: None,
        restore_by: None,
        frame_resized: false,
    };
    let mut viewer = new_viewer(
        terminal,
        connection,
        signals,
        upload.0,
        upload.1,
        cursor_mode,
        "Local".into(),
        source,
    );
    viewer.machine_enabled = upload.0.supports_machine_selection();
    viewer.drive().await
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ContextMenuKind {
    Pane,
    Tab,
    Workspace,
    Screens,
}

#[derive(Clone, Copy, Debug)]
struct ContextMenuState {
    kind: ContextMenuKind,
    x: usize,
    y: usize,
    selected: usize,
    target_id: Option<Uuid>,
}

fn read_os_clipboard_text() -> Option<String> {
    let candidates: &[(&str, &[&str])] = if std::env::var_os("WSL_DISTRO_NAME").is_some()
        || std::path::Path::new("/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe")
            .is_file()
    {
        &[
            (
                "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe",
                &[
                    "-NoProfile",
                    "-NonInteractive",
                    "-InputFormat",
                    "None",
                    "-Command",
                    "Get-Clipboard -Raw",
                ],
            ),
            ("wl-paste", &["--no-newline"]),
            ("xclip", &["-o", "-selection", "clipboard"]),
        ]
    } else if cfg!(target_os = "macos") {
        &[("pbpaste", &[])]
    } else {
        &[
            ("wl-paste", &["--no-newline"]),
            ("xclip", &["-o", "-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--output"]),
        ]
    };
    for (bin, args) in candidates {
        if let Ok(out) = std::process::Command::new(bin)
            .args(*args)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            && out.status.success()
        {
            let s = String::from_utf8_lossy(&out.stdout)
                .replace("\r\n", "\n")
                .trim_end_matches('\0')
                .to_owned();
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

impl ContextMenuKind {
    fn title(self) -> &'static str {
        match self {
            Self::Pane => "ペイン操作",
            Self::Tab => "タブ操作",
            Self::Workspace => "ワークスペース操作",
            Self::Screens => "画面切替",
        }
    }

    fn items(self) -> &'static [&'static str] {
        match self {
            Self::Pane => &[
                "貼り付け",
                "右に分割 (│)",
                "下に分割 (─)",
                "ズーム切替 (□)",
                "ペイン名変更",
                "ペインを閉じる (×)",
                "設定を開く",
                "背景透過 切替",
            ],
            Self::Tab => &["タブ名変更", "新しいタブを追加", "タブを閉じる"],
            Self::Workspace => &[
                "ワークスペース名変更",
                "新しいタブを追加",
                "ワークスペースを追加",
                "ワークスペース整理",
                "ワークスペースを閉じる",
            ],
            Self::Screens => &[
                "予約 (Schedule)",
                "履歴 (History)",
                "接続 (Connections)",
                "利用状況 (Usage)",
                "会話 (Conversation)",
                "拡張機能 (Extensions)",
                "設定 (Settings)",
            ],
        }
    }
}

fn new_viewer<'a>(
    terminal: &'a Terminal,
    connection: TabConnection,
    signals: Signals,
    endpoint: Endpoint,
    session: &'a str,
    cursor_mode: CursorMode,
    machine_label: String,
    source: &'a mut crate::file_source::FileSourceHost,
) -> Viewer<'a> {
    let panes = projections(&connection, terminal);
    let active = signals
        .input
        .is_some()
        .then_some(connection.initial_focus)
        .filter(|pane| panes.contains_key(pane));
    Viewer {
        source,
        file: None,
        file_release_pending: false,
        file_seal_pending: false,
        file_sealed_socket: false,
        restore_witness_pending: None,
        terminal,
        connection,
        connection_epoch: Uuid::new_v4(),
        browse: BrowsePhase::Off,
        witness: None,
        forward_gesture: None,
        defer_action_redraw: false,
        action_redraw_needed: false,
        panes,
        boxes: Vec::new(),
        active,
        require_pane_choice: false,
        queued: VecDeque::new(),
        overlay_restore_by: None,
        clipboard: None,
        presenting: false,
        focus_after_draw: None,
        focus_waiting_notice: None,
        waiting_origin: None,
        fork_watch: None,
        fork_result_to_display: None,
        pending_fork_notice: None,
        worktree_entry: None,
        resume_transition: None,
        history_return_pending: false,
        tab_return: None,
        workspace_return: None,
        organization_unknown: None,
        organization_observed: false,
        waiting_handoff: false,
        endpoint,
        session,
        signals,
        cursor_mode,
        machine_enabled: true,
        machine_label,
        machine_pending: false,
        pane_management_pending: None,
        layout_pending: None,
        arrangement_stopped_selection: None,
        outer_notify: crate::notify::Tracker::from_env(),
        agent_notify_initialized: false,
        prev_agent_notify_states: std::collections::BTreeMap::new(),
        tab_scroll: 0,
        sidebar_dragging: false,
        agents_divider_drag: None,
        sidebar_scrollbar_drag: None,
        last_sidebar_border_click: None,
        divider_drag: None,
        pane_drag: None,
        tab_drag: None,
        context_menu: None,
        onboarding_open: !cfg!(test)
            && std::env::var_os("SODA_TUI_SKIP_ONBOARDING").is_none()
            && !crate::screen::onboarding_seen(),
        modal_mode: ModalMode::Normal,
        last_click: None,
        pending_initial_pty_sync: true,
        terminal_focused: true,
        last_pty_resize: std::collections::BTreeMap::new(),
        last_spinner_tick: Instant::now(),
    }
}

fn history_queue_safe(queue: &VecDeque<TabEvent>) -> bool {
    queue.iter().all(|event| {
        matches!(
            event,
            TabEvent::WaitingChanged
                | TabEvent::MetadataChanged
                | TabEvent::FileChanged
                | TabEvent::QuestionChanged
        )
    })
}

fn frame_queue_safe(queue: &VecDeque<TabEvent>, target: Target) -> bool {
    !queue.iter().any(|event| {
        matches!(event, TabEvent::ProjectionsPaused)
            || matches!(event, TabEvent::Frame(owner, _, _) if *owner == target)
    })
}

fn overlay_heartbeat() -> Interval {
    let mut heartbeat = interval_at(Instant::now() + KEEPALIVE_INTERVAL, KEEPALIVE_INTERVAL);
    heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    heartbeat
}

fn projections(connection: &TabConnection, terminal: &Terminal) -> HashMap<Uuid, Pane> {
    connection
        .targets()
        .map(|target| {
            (
                target.pane_id,
                Pane {
                    target,
                    projection: Projection::with_graphics(target, terminal.graphics_budget()),
                    painted: false,
                    acknowledged: None,
                },
            )
        })
        .collect()
}

struct Pane {
    target: Target,
    projection: Projection,
    painted: bool,
    acknowledged: Option<u64>,
}

struct Viewer<'a> {
    source: &'a mut crate::file_source::FileSourceHost,
    file: Option<file_transfer::Transfer>,
    file_release_pending: bool,
    file_seal_pending: bool,
    file_sealed_socket: bool,
    restore_witness_pending: Option<Owner>,
    terminal: &'a Terminal,
    connection: TabConnection,
    connection_epoch: Uuid,
    browse: BrowsePhase,
    witness: Option<FrameWitness>,
    forward_gesture: Option<ForwardGesture>,
    defer_action_redraw: bool,
    action_redraw_needed: bool,
    panes: HashMap<Uuid, Pane>,
    boxes: Vec<PaneBox>,
    active: Option<Uuid>,
    require_pane_choice: bool,
    queued: VecDeque<TabEvent>,
    overlay_restore_by: Option<Instant>,
    clipboard: Option<ClipboardUpload>,
    presenting: bool,
    focus_after_draw: Option<Uuid>,
    focus_waiting_notice: Option<LiveNotice>,
    waiting_origin: Option<crate::navigation::TabScope>,
    fork_watch: Option<ForkWatch>,
    fork_result_to_display: Option<Cow<'static, str>>,
    pending_fork_notice: Option<Cow<'static, str>>,
    worktree_entry: Option<WorktreeOrigin>,
    resume_transition: Option<history::Transition>,
    history_return_pending: bool,
    tab_return: Option<tab_management::Return>,
    workspace_return: Option<workspace_management::Return>,
    organization_unknown: Option<(
        sodashitsu_protocol::workspace_organization::Op,
        Option<Uuid>,
    )>,
    organization_observed: bool,
    waiting_handoff: bool,
    endpoint: Endpoint,
    session: &'a str,
    signals: Signals,
    cursor_mode: CursorMode,
    machine_enabled: bool,
    machine_label: String,
    machine_pending: bool,
    pane_management_pending: Option<pane_management::Pending>,
    layout_pending: Option<layout_restore::Pending>,
    arrangement_stopped_selection: Option<Uuid>,
    outer_notify: crate::notify::Tracker,
    agent_notify_initialized: bool,
    prev_agent_notify_states: std::collections::BTreeMap<Uuid, crate::screen::AgentDisplayState>,
    tab_scroll: usize,
    sidebar_dragging: bool,
    agents_divider_drag: Option<(usize, bool)>,
    sidebar_scrollbar_drag: Option<(bool, usize, usize, usize)>,
    last_sidebar_border_click: Option<Instant>,
    divider_drag: Option<DividerDrag>,
    pane_drag: Option<PaneDrag>,
    tab_drag: Option<TabDrag>,
    context_menu: Option<ContextMenuState>,
    onboarding_open: bool,
    modal_mode: ModalMode,
    last_click: Option<(Uuid, crate::scrollback::CellPos, Instant, u8)>,
    pending_initial_pty_sync: bool,
    terminal_focused: bool,
    last_pty_resize: std::collections::BTreeMap<Uuid, (Uuid, u16, u16, Instant)>,
    last_spinner_tick: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModalMode {
    Normal,
    Resize,
    Navigate,
}

#[derive(Clone, Copy)]
struct DividerDrag {
    divider: crate::tab_layout::Divider,
    grab: isize,
    start: usize,
    moved: bool,
    last_ratio: Option<f64>,
    last_sent: Option<Instant>,
}

#[derive(Clone, Copy)]
struct PaneDrag {
    pane_id: Uuid,
    start_x: usize,
    start_y: usize,
    last_x: usize,
    last_y: usize,
    moved: bool,
}

#[derive(Clone, Copy)]
struct TabDrag {
    tab_id: Uuid,
    start_x: usize,
    moved: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ScopedTarget {
    target: Target,
    realm: Option<connection::machine::MachineRealm>,
}

struct ClipboardUpload {
    owner: ScopedTarget,
    job: ClipboardJob,
}

struct WorktreeOrigin {
    scope: TabScope,
    source: Location,
    path: String,
}

struct Signals {
    stop: Stop,
    resize: super::ResizeSignal,
    quit_prefix: bool,
    input: Option<Interactive>,
    cycle: Option<Cycle>,
    pane_direction: Option<PaneDirection>,
    tab_move: Option<TabMove>,
    workspace_key: Option<WorkspaceKey>,
    machine_key: Option<MachineKey>,
    machine_unknown: bool,
    machine_cancel_enabled: bool,
    machine_realm: Option<connection::machine::MachineRealm>,
    remote: bool,
    git_supported: bool,
    question_key: Option<QuestionKey>,
    question_form_keys: Vec<QuestionFormInput>,
    waiting_key: Option<WaitingKey>,
    fork_key: Option<ForkKey>,
    fork_branch_keys: Vec<BranchKey>,
    schedule_keys: Vec<ScheduleKey>,
    history_key: Option<HistoryKey>,
    git_keys: Vec<GitKey>,
    tools_panel_keys: Vec<ToolsPanelKey>,
    workspace_persistent: local_workspace::WorkspacePersistent,
    workspace_report: std::sync::Arc<std::sync::Mutex<Option<super::WorkspaceExitReport>>>,
    local_workspace_keys: Vec<LocalWorkspaceKey>,
    workspace_file: local_workspace::FileBackground,
    workspace_project: local_workspace::ProjectBackground,
    local_work: local_work::Background,
    session_tools_draft: Option<session_tools::Draft>,
    local_work_keys: Vec<LocalWorkspaceKey>,
    local_inspection_keys: Vec<LocalWorkspaceKey>,
    graph_keys: Vec<GraphKey>,
    window_actions: Vec<Action>,
    tab_management_keys: Vec<TabManagementKey>,
    file_toggle: Option<Owner>,
    file_origin: Option<Owner>,
    file_result: Option<file_transfer::DisplayResult>,
    file_report: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    edit_tab: Option<TabEdit>,
    restore_by: Option<Instant>,
    frame_resized: bool,
}

enum Event {
    Socket(TabEvent),
    Outer(Outer),
    Clipboard(ClipboardResult),
    SendInput,
    Resize(bool),
    Control,
    WaitingDecisionExpired,
    ForkStatus(Option<Cow<'static, str>>),
    Search,
    Keepalive,
    SpinnerTick,
    NotifyDebounce,
    WorkspaceFile(local_workspace::FileCompletion),
    WorkspaceProject(local_workspace::ProjectResult),
    LocalWork(local_work::Completion),
    File(file_transfer::FileEvent),
}

fn file_stop_reason(outcome: &Result<Exit, Error>) -> &'static str {
    match outcome {
        Ok(_) => "interrupted",
        Err(Error::Connection(connection::Error::Unauthorized)) => "authorization expired",
        Err(Error::Connection(
            connection::Error::MachineChanged
            | connection::Error::PaneUnavailable
            | connection::Error::TabUnavailable,
        ))
        | Err(Error::PaneFailed) => "target changed",
        _ => "connection lost",
    }
}

fn finish_file_view(result: Result<Exit, Error>, outcome: Option<String>) -> Result<Exit, Error> {
    match (result, outcome) {
        (Err(error), Some(outcome)) => Err(Error::FileDisplay {
            outcome,
            error: Box::new(error),
        }),
        (Ok(exit), Some(outcome)) => Ok(Exit::FileOutcome {
            outcome,
            exit: Box::new(exit),
        }),
        (result, None) => result,
    }
}

enum OverlayEvent {
    Redraw,
    WaitingChanged,
    Activity,
    Exit(Exit),
}

fn question_form_batch(
    view: &mut questions::form::FormView,
    form: &sodashitsu_protocol::pane_question::Form,
    keys: Vec<QuestionFormInput>,
    repaint: bool,
) -> (bool, Option<bool>) {
    use questions::form::FormAction;
    let mut edited = false;
    let mut decision = None;
    for input in keys {
        match view.key(form, input.key) {
            FormAction::None => {}
            FormAction::Edited => edited = true,
            FormAction::Submit if input.fresh => decision = Some(true),
            FormAction::Cancel if input.fresh => decision = Some(false),
            FormAction::Submit | FormAction::Cancel => {}
        }
    }
    (edited, if edited || repaint { None } else { decision })
}

#[derive(Clone, Copy)]
enum Destination {
    Tab(TabMove),
    Workspace(Uuid),
}

impl Signals {
    fn handle_outer(&mut self, event: Outer) -> Option<Exit> {
        let input_pending = self
            .input
            .as_ref()
            .is_some_and(|input| input.reply_by().is_some());
        let action = match event {
            Outer::Quit => return Some(Exit::Quit),
            Outer::Bytes(bytes) => self.input.as_mut()?.read(&bytes),
            Outer::DecodeTimeout => self.input.as_mut()?.expire(),
        };
        self.handle_action(action, input_pending)
    }

    fn handle_action(&mut self, action: Option<LocalAction>, input_pending: bool) -> Option<Exit> {
        if self.remote
            && matches!(
                &action,
                Some(
                    LocalAction::Workspace(_)
                        | LocalAction::MoveTab(_)
                        | LocalAction::EditTab(_)
                        | LocalAction::Question(_)
                        | LocalAction::Waiting(_)
                        | LocalAction::Fork(_)
                        | LocalAction::ForkBranch(_)
                        | LocalAction::Schedule(_)
                        | LocalAction::History(_)
                )
            )
        {
            if let Some(input) = self.input.as_mut() {
                input.set_priority_notice(Some(Cow::Borrowed("unavailable on remote machine")));
            }
            return None;
        }
        match action {
            Some(LocalAction::Quit) => Some(Exit::Quit),
            Some(LocalAction::FileToggle) => {
                if self.file_toggle.take().is_some() {
                    if let Some(input) = self.input.as_mut() {
                        input.file_opening(false);
                        input.quarantine_batch_tail();
                    }
                    return None;
                }
                self.file_toggle = self.file_origin;
                if self.file_toggle.is_none() {
                    if let Some(input) = self.input.as_mut() {
                        input.file_opening(false);
                        input.set_notice(Some("No painted running pane"));
                    }
                }
                None
            }
            Some(LocalAction::Question(key)) => {
                self.question_key = Some(key);
                None
            }
            Some(LocalAction::QuestionForm(keys)) => {
                self.question_form_keys.extend(keys);
                None
            }
            Some(LocalAction::Waiting(key)) => {
                self.waiting_key = Some(key);
                if key == WaitingKey::Open {
                    if let Some(input) = self.input.as_mut() {
                        input.suspend_input();
                    }
                }
                None
            }
            Some(LocalAction::Fork(key)) => {
                self.fork_key = Some(key);
                if key == ForkKey::Open
                    && let Some(input) = self.input.as_mut()
                {
                    input.suspend_input();
                }
                None
            }
            Some(LocalAction::History(key)) => {
                self.history_key = Some(key);
                if key == HistoryKey::Open
                    && let Some(input) = self.input.as_mut()
                {
                    input.suspend_input();
                }
                None
            }
            Some(LocalAction::TabManagement(keys)) => {
                let supported = self.input.as_ref().is_some_and(|input| {
                    input.decoder.file_transfer_open()
                        || (!self.remote && input.tab_management_enabled())
                });
                if !supported {
                    if let Some(input) = self.input.as_mut() {
                        let workspace = keys.iter().any(|key| {
                            matches!(
                                key,
                                TabManagementKey::WorkspaceAdd
                                    | TabManagementKey::WorkspaceRename
                                    | TabManagementKey::WorkspaceClose
                                    | TabManagementKey::WorkspaceOrganize
                            )
                        });
                        input.set_priority_notice(Some(Cow::Borrowed(
                            if keys.iter().any(|k| {
                                matches!(
                                    k,
                                    TabManagementKey::PaneRename
                                        | TabManagementKey::PaneClose
                                        | TabManagementKey::PaneArrange
                                        | TabManagementKey::PaneTransfer
                                )
                            }) {
                                pane_management::UNAVAILABLE
                            } else if workspace {
                                workspace_management::UNAVAILABLE
                            } else {
                                tab_management::UNAVAILABLE
                            },
                        )));
                    }
                    return None;
                }
                if keys.iter().any(|key| {
                    matches!(
                        key,
                        TabManagementKey::Add
                            | TabManagementKey::Rename
                            | TabManagementKey::Close
                            | TabManagementKey::WorkspaceOrganize
                            | TabManagementKey::WorkspaceAdd
                            | TabManagementKey::WorkspaceRename
                            | TabManagementKey::WorkspaceClose
                            | TabManagementKey::PaneRename
                            | TabManagementKey::PaneClose
                            | TabManagementKey::PaneArrange
                            | TabManagementKey::PaneTransfer
                    )
                }) {
                    self.cycle = None;
                    self.pane_direction = None;
                    if let Some(input) = self.input.as_mut() {
                        input.suspend_input();
                    }
                }
                self.tab_management_keys.extend(keys);
                None
            }
            Some(LocalAction::LocalInspection(keys)) => {
                if keys.contains(&LocalWorkspaceKey::Open) {
                    if self.remote {
                        if let Some(input) = self.input.as_mut() {
                            input.set_priority_notice(Some(Cow::Borrowed(
                                "Project references unavailable on remote machine",
                            )));
                        }
                        return None;
                    }
                    if let Some(input) = self.input.as_mut() {
                        input.suspend_input();
                    }
                }
                self.local_inspection_keys.extend(keys);
                None
            }
            Some(LocalAction::LocalWork(keys)) => {
                if keys.contains(&LocalWorkspaceKey::Open) {
                    if self.remote {
                        if let Some(input) = self.input.as_mut() {
                            input.set_priority_notice(Some(Cow::Borrowed(
                                "Work binding unavailable on remote machine",
                            )));
                        }
                        return None;
                    }
                    if let Some(input) = self.input.as_mut() {
                        input.suspend_input();
                    }
                }
                self.local_work_keys.extend(keys);
                None
            }
            Some(LocalAction::LocalWorkspace(keys)) => {
                if keys.contains(&LocalWorkspaceKey::Open) {
                    if self.remote {
                        if let Some(input) = self.input.as_mut() {
                            input.set_priority_notice(Some(Cow::Borrowed(
                                "Local workspace unavailable on remote machine",
                            )));
                        }
                        return None;
                    }
                    if let Some(input) = self.input.as_mut() {
                        input.suspend_input();
                    }
                }
                self.local_workspace_keys.extend(keys);
                None
            }
            Some(LocalAction::Git(keys)) => {
                if keys.contains(&GitKey::Open) && !self.git_supported {
                    if let Some(input) = self.input.as_mut() {
                        input.set_priority_notice(Some(Cow::Borrowed(
                            "Git unavailable on this machine",
                        )));
                    }
                    return None;
                }
                if keys.contains(&GitKey::Open)
                    && let Some(input) = self.input.as_mut()
                {
                    input.suspend_input();
                }
                self.git_keys.extend(keys);
                None
            }
            Some(LocalAction::ToolsPanel(keys)) => {
                if keys.iter().any(|k| matches!(k, ToolsPanelKey::Open(_)))
                    && let Some(input) = self.input.as_mut()
                {
                    input.suspend_input();
                }
                self.tools_panel_keys.extend(keys);
                None
            }
            Some(LocalAction::Graph(keys)) => {
                if keys.contains(&GraphKey::Open) {
                    if self.remote {
                        if let Some(input) = self.input.as_mut() {
                            input.set_priority_notice(Some(Cow::Borrowed(
                                "Graph unavailable on remote machine",
                            )));
                        }
                        return None;
                    }
                    if let Some(input) = self.input.as_mut() {
                        input.suspend_input();
                    }
                }
                self.graph_keys.extend(keys);
                None
            }
            Some(LocalAction::Window(actions)) => {
                let cost = |action: &Action| match action {
                    Action::Key(bytes) | Action::Paste(bytes) => bytes.len(),
                    _ => 128,
                };
                let mut used: usize = self.window_actions.iter().map(cost).sum();
                for action in actions {
                    let bytes = cost(&action);
                    if self.window_actions.len() >= 64 || used.saturating_add(bytes) > 64 * 1024 {
                        if let Some(input) = self.input.as_mut() {
                            input.set_priority_notice(Some(Cow::Borrowed(
                                "window input queue full",
                            )));
                        }
                        break;
                    }
                    used += bytes;
                    self.window_actions.push(action);
                }
                None
            }
            Some(LocalAction::Schedule(keys)) => {
                if keys.iter().any(|key| matches!(key, ScheduleKey::Open))
                    && let Some(input) = self.input.as_mut()
                {
                    input.suspend_input();
                }
                self.schedule_keys.extend(keys);
                None
            }
            Some(LocalAction::ForkBranch(keys)) => {
                self.fork_branch_keys.extend(keys);
                None
            }
            Some(LocalAction::Machine(key)) => {
                self.machine_key = Some(key);
                if key == MachineKey::Open && input_pending {
                    self.machine_unknown = true;
                }
                None
            }
            Some(LocalAction::Workspace(key)) => {
                self.workspace_key = Some(key);
                if key == WorkspaceKey::Open {
                    self.tab_move = None;
                    self.cycle = None;
                    self.pane_direction = None;
                    if let Some(input) = self.input.as_mut() {
                        input.suspend_input();
                    }
                }
                None
            }
            Some(LocalAction::MoveTab(movement)) => {
                self.tab_move = Some(movement);
                self.cycle = None;
                self.pane_direction = None;
                if let Some(input) = self.input.as_mut() {
                    input.suspend_input();
                }
                None
            }
            Some(LocalAction::EditTab(edit)) => {
                self.edit_tab = Some(edit);
                self.cycle = None;
                self.pane_direction = None;
                if let Some(input) = self.input.as_mut() {
                    input.suspend_input();
                }
                None
            }
            Some(LocalAction::FocusDirection(direction)) => {
                self.pane_direction = Some(direction);
                self.cycle = None;
                if let Some(input) = self.input.as_mut() {
                    input.suspend_input();
                }
                None
            }
            Some(LocalAction::Cycle(direction)) => {
                self.cycle = Some(direction);
                if let Some(input) = self.input.as_mut() {
                    input.suspend_input();
                }
                None
            }
            None => None,
        }
    }

    fn reply_by(&self) -> Option<Instant> {
        self.input.as_ref().and_then(Interactive::reply_by)
    }

    async fn guard(
        &mut self,
        terminal: &Terminal,
        effect: impl Future<Output = Result<(), Error>>,
    ) -> Result<Option<Exit>, Error> {
        tokio::pin!(effect);
        let mut prefer_effect = false;
        loop {
            let reply_by = self.reply_by();
            tokio::select! {
                biased;
                _ = self.stop.wait() => return Ok(Some(Exit::Signal)),
                _ = expiry(self.restore_by) => return Err(Error::ProjectionTimeout),
                _ = expiry(reply_by) => return Err(Error::InputTimeout),
                outer = keyboard(terminal, &mut self.quit_prefix, self.input.as_ref(), prefer_effect) => {
                    if let Some(exit) = self.handle_outer(outer?) {
                        return Ok(Some(exit));
                    }
                    if self.machine_cancel_enabled && self.machine_key.take() == Some(MachineKey::Cancel) {
                        return Err(Error::MachineCancel);
                    }
                    prefer_effect = true;
                }
                result = &mut effect => return result.map(|()| None),
            }
        }
    }

    async fn guard_frame(
        &mut self,
        terminal: &Terminal,
        effect: impl Future<Output = Result<(), Error>>,
    ) -> Result<Option<Exit>, Error> {
        self.frame_resized = false;
        tokio::pin!(effect);
        let mut prefer_effect = false;
        loop {
            let reply_by = self.reply_by();
            tokio::select! {
                biased;
                _ = self.stop.wait() => return Ok(Some(Exit::Signal)),
                _ = self.resize.recv() => {
                    terminal.resized().await.map_err(|_| Error::TerminalIo)?;
                    self.frame_resized = true;
                    return Err(Error::ProjectionTimeout);
                },
                _ = expiry(self.restore_by) => return Err(Error::ProjectionTimeout),
                _ = expiry(reply_by) => return Err(Error::InputTimeout),
                outer = keyboard(terminal, &mut self.quit_prefix, self.input.as_ref(), prefer_effect) => {
                    if let Some(exit) = self.handle_outer(outer?) { return Ok(Some(exit)); }
                    if self.machine_cancel_enabled && self.machine_key.take() == Some(MachineKey::Cancel) {
                        return Err(Error::MachineCancel);
                    }
                    prefer_effect = true;
                }
                result = &mut effect => return result.map(|()| None),
            }
        }
    }
    async fn guard_ack(
        &mut self,
        terminal: &Terminal,
        effect: impl Future<Output = Result<(), Error>>,
    ) -> Result<Option<Exit>, Error> {
        self.frame_resized = false;
        tokio::pin!(effect);
        let mut prefer_effect = false;
        loop {
            let reply_by = self.reply_by();
            tokio::select! {
                biased;
                _ = self.stop.wait() => return Ok(Some(Exit::Signal)),
                _ = self.resize.recv() => {
                    terminal.resized().await.map_err(|_| Error::TerminalIo)?;
                    self.frame_resized = true;
                },
                _ = expiry(self.restore_by) => return Err(Error::ProjectionTimeout),
                _ = expiry(reply_by) => return Err(Error::InputTimeout),
                outer = keyboard(terminal, &mut self.quit_prefix, self.input.as_ref(), prefer_effect) => {
                    if let Some(exit) = self.handle_outer(outer?) { return Ok(Some(exit)); }
                    if self.machine_cancel_enabled && self.machine_key.take() == Some(MachineKey::Cancel) {
                        return Err(Error::MachineCancel);
                    }
                    prefer_effect = true;
                },
                result = &mut effect => return result.map(|()| None),
            }
        }
    }
}

impl Viewer<'_> {
    async fn drive(self) -> Result<Exit, Error> {
        let report = self.signals.file_report.clone();
        let workspace_report = self.signals.workspace_report.clone();
        let result = if self.machine_enabled {
            machine::drive(self).await
        } else {
            self.drive_ordinary().await
        };
        let outcome = report.lock().expect("file report lock").take();
        let result = finish_file_view(result, outcome);
        let workspace_outcome = workspace_report
            .lock()
            .expect("workspace report lock")
            .take();
        match (result, workspace_outcome) {
            (Ok(exit), Some(report)) => Ok(Exit::WorkspaceOutcome {
                report,
                exit: Box::new(exit),
            }),
            (Err(error), Some(report)) => Err(Error::WorkspaceDisplay {
                report,
                error: Box::new(error),
            }),
            (result, None) => result,
        }
    }

    async fn drive_ordinary(mut self) -> Result<Exit, Error> {
        let outcome = loop {
            let mut outcome = self.view().await;
            if outcome.is_err()
                || matches!(&outcome, Ok(Exit::Quit | Exit::Signal | Exit::PaneEnded))
            {
                self.seal_file_for_disconnect(file_stop_reason(&outcome));
            }
            if self.file_sealed_socket
                && matches!(
                    &outcome,
                    Err(Error::InputTimeout | Error::Connection(connection::Error::InputUnknown))
                )
            {
                outcome = Err(connection::Error::Transport.into());
            }
            match outcome {
                Ok(Exit::PaneEnded)
                | Err(
                    Error::PaneFailed
                    | Error::Connection(
                        connection::Error::TabUnavailable | connection::Error::PaneUnavailable,
                    ),
                ) if self.worktree_entry.is_some() => {
                    let origin = self.worktree_entry.take().expect("guarded pending entry");
                    match self.restore_worktree_origin(origin).await {
                        Ok(None) => continue,
                        Ok(Some(exit)) => break Ok(exit),
                        Err(error) => break Err(error),
                    }
                }
                Ok(Exit::PaneEnded) => match self.recover_tab_change().await {
                    Ok(None) => continue,
                    Ok(Some(exit)) => break Ok(exit),
                    Err(_) => break Ok(Exit::PaneEnded),
                },
                Err(Error::Connection(
                    connection::Error::TabUnavailable | connection::Error::PaneUnavailable,
                )) => match self.recover_tab_change().await {
                    Ok(None) => continue,
                    Ok(Some(exit)) => break Ok(exit),
                    Err(error) => break Err(error),
                },
                Err(Error::Connection(connection::Error::Transport)) if self.can_reconnect() => {
                    match self.reconnect().await {
                        Ok(None) => continue,
                        Ok(Some(exit)) => break Ok(exit),
                        Err(error) => break Err(error),
                    }
                }
                result => break result,
            }
        };
        self.file_input_ack(None);
        let _ = self.source.retire_current();
        let clipboard = self.clipboard.take().map(|upload| upload.job);
        if let Some(result) = agent_fork::finish_background(self.fork_watch.take(), clipboard).await
        {
            self.fork_result_to_display = Some(result);
        }
        finish_view(outcome, self.fork_result_to_display.take())
    }

    fn can_reconnect(&self) -> bool {
        self.pane_management_pending.is_none()
            && self.layout_pending.is_none()
            && self.signals.restore_by.is_none()
            && self.queued.is_empty()
            && self.overlay_restore_by.is_none()
            && !self.connection.responding_to_question()
            && !self.presenting
            && self.clipboard.is_none()
            && self.signals.cycle.is_none()
            && self.signals.pane_direction.is_none()
            && self.signals.tab_move.is_none()
            && self.signals.workspace_key.is_none()
            && self.signals.waiting_key.is_none()
            && self.signals.history_key.is_none()
            && self.signals.git_keys.is_empty()
            && self.signals.tools_panel_keys.is_empty()
            && self.signals.local_workspace_keys.is_empty()
            && self.signals.local_work_keys.is_empty()
            && self.signals.local_inspection_keys.is_empty()
            && self.signals.graph_keys.is_empty()
            && self.resume_transition.is_none()
            && !self.history_return_pending
            && self.signals.fork_key.is_none()
            && self.signals.schedule_keys.is_empty()
            && self.signals.edit_tab.is_none()
            && !self.signals.quit_prefix
            && self
                .connection
                .is_settled_for_reconnect(self.file_sealed_socket)
            && self
                .panes
                .values()
                .all(|pane| pane.painted && !pane.projection.has_pending())
            && self.signals.input.as_ref().is_none_or(|input| {
                input.input_idle()
                    && !input.decoder.has_local_prefix()
                    && !input.decoder.overlay_open()
                    && (self.file_sealed_socket
                        || self
                            .terminal
                            .pending_input()
                            .is_ok_and(|pending| pending == 0))
            })
    }

    fn retire_readiness_watch(&mut self) {
        drop(self.fork_watch.take_if(|watch| !watch.holds_notice()));
    }

    async fn recover_tab_change(&mut self) -> Result<Option<Exit>, Error> {
        let current_tab = self.connection.selection.scope.tab;
        let current_ws = self.connection.selection.scope.workspace;
        self.suspend_for_switch().await?;
        let endpoint = self.endpoint;
        let session = self.session;
        let mut replacement: Option<Result<TabConnection, connection::Error>> = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                let res = match endpoint.connect_tab(current_tab, session).await {
                    Ok(conn) => Ok(conn),
                    Err(
                        connection::Error::TabUnavailable | connection::Error::PaneUnavailable,
                    ) => {
                        let fallback_tab = endpoint
                            .api_json(hyper::Method::GET, "/api/v1/state", session, None)
                            .await
                            .ok()
                            .and_then(|val| {
                                let wss = val
                                    .get("snapshot")
                                    .and_then(|s| s.get("workspaces"))
                                    .or_else(|| val.get("workspaces"))
                                    .and_then(|w| w.as_array())?;
                                let pick_from_ws = |ws: &serde_json::Value| -> Option<Uuid> {
                                    let tabs = ws.get("tabs")?.as_array()?;
                                    let tab_id_of = |t: &serde_json::Value| -> Option<Uuid> {
                                        t.get("id")
                                            .or_else(|| t.get("tab_id"))
                                            .and_then(|v| v.as_str())
                                            .and_then(|s| Uuid::parse_str(s).ok())
                                    };
                                    if let Some(active) = ws
                                        .get("active_tab_id")
                                        .or_else(|| ws.get("activeTabId"))
                                        .and_then(|v| v.as_str())
                                        .and_then(|s| Uuid::parse_str(s).ok())
                                        && tabs.iter().any(|t| tab_id_of(t) == Some(active))
                                    {
                                        return Some(active);
                                    }
                                    tabs.first().and_then(tab_id_of)
                                };
                                wss.iter()
                                    .find(|ws| {
                                        ws.get("id")
                                            .and_then(|v| v.as_str())
                                            .and_then(|s| Uuid::parse_str(s).ok())
                                            == Some(current_ws)
                                    })
                                    .and_then(pick_from_ws)
                                    .or_else(|| wss.iter().find_map(pick_from_ws))
                            });
                        match fallback_tab {
                            Some(tab_id) => endpoint.connect_tab(tab_id, session).await,
                            None => Err(connection::Error::TabUnavailable),
                        }
                    }
                    Err(e) => Err(e),
                };
                replacement = Some(res);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let next = replacement.ok_or(connection::Error::Protocol)??;
        self.display_tab(next, false, false).await
    }

    async fn reconnect(&mut self) -> Result<Option<Exit>, Error> {
        self.file_input_ack(None);
        self.finish_file(false);
        let _ = self.source.retire_current();
        self.signals.file_origin = None;
        self.signals.file_toggle = None;
        self.restore_witness_pending = None;
        self.file_release_pending = false;
        self.browse = BrowsePhase::Off;
        self.witness = None;
        self.forward_gesture = None;
        self.sidebar_dragging = false;
        self.divider_drag = None;
        self.pane_drag = None;
        self.tab_drag = None;
        self.pending_initial_pty_sync = true;
        self.last_pty_resize.clear();
        self.connection_epoch = Uuid::new_v4();
        self.observe_workspace_owner();
        self.retire_readiness_watch();
        if self.terminal.has_images() {
            self.terminal
                .cleanup_images()
                .await
                .map_err(|_| Error::TerminalIo)?;
        }
        if let Some(input) = self.signals.input.as_mut() {
            input.begin_switch();
        }
        let terminal = self.terminal;
        let size = terminal.size().map_err(|_| Error::TerminalIo)?;
        let heading = clear_and_heading(size, "Reconnecting to the same tab", self.cursor_mode);
        let tab = self.connection.selection.scope.tab;
        let endpoint = self.endpoint;
        let session = self.session;
        let mut replacement = None;
        let exit = self
            .signals
            .guard(terminal, async {
                let reconnect = async {
                    terminal
                        .write(heading.as_bytes())
                        .await
                        .map_err(|_| Error::TerminalIo)?;
                    retry_transport(async || endpoint.connect_tab(tab, session).await)
                        .await
                        .map_err(Error::from)
                };
                replacement = Some(
                    timeout(RECONNECT_TIME, reconnect)
                        .await
                        .map_err(|_| Error::ReconnectTimeout)??,
                );
                Ok(())
            })
            .await?;
        if let Some(exit) = exit {
            return Ok(Some(exit));
        }
        let mut replacement = replacement.ok_or(connection::Error::Protocol)?;
        self.connection.verify_reconnected(&replacement)?;
        replacement.inherit_waiting(&self.connection);
        replacement.inherit_questions(&self.connection);
        replacement.inherit_graph_operation(&self.connection);
        self.connection = replacement;
        self.outer_notify.reset();
        self.file_sealed_socket = false;
        for pane in self.panes.values_mut() {
            pane.projection =
                Projection::with_graphics(pane.target, self.terminal.graphics_budget());
            pane.painted = false;
            pane.acknowledged = None;
        }
        if !self.panes.is_empty() {
            self.signals.restore_by = Some(Instant::now() + RESTORE_TAB_TIME);
        }
        Ok(None)
    }

    async fn view(&mut self) -> Result<Exit, Error> {
        if let Some(exit) = self.redraw().await? {
            return Ok(exit);
        }
        let mut heartbeat = interval_at(Instant::now() + KEEPALIVE_INTERVAL, KEEPALIVE_INTERVAL);
        heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut prefer_socket = false;
        loop {
            let file_heading_before = self.heading();
            self.reconcile_file_owner().await?;
            if self.file_release_pending
                && self.queued.is_empty()
                && self.connection.is_settled()
                && self
                    .panes
                    .values()
                    .all(|pane| !pane.projection.has_pending())
            {
                if let Some(exit) = self.redraw().await? {
                    return Ok(exit);
                }
                if self.file_matches_painted() {
                    self.file_release_pending = false;
                }
            }
            if self.signals.file_toggle.is_some() && self.file_active() {
                self.signals.file_toggle = None;
                if let Some(input) = self.signals.input.as_mut() {
                    input.file_opening(false);
                }
                if !self.file_waiting_ack() {
                    self.cancel_file("cancelled").await?;
                } else if let Some(input) = self.signals.input.as_mut() {
                    input.set_notice(Some("File input reply pending"));
                }
            }
            self.file_replies().await?;
            self.paste_saved_files().await?;
            if let Some(exit) = self.refresh_file_heading(&file_heading_before).await? {
                return Ok(exit);
            }
            if let Some(origin) = self.signals.file_toggle {
                if self
                    .owner()
                    .is_none_or(|current| !file_transfer::same_target(origin, current))
                {
                    self.signals.file_toggle = None;
                    if let Some(input) = self.signals.input.as_mut() {
                        input.file_opening(false);
                        input.set_notice(Some("Selected pane changed"));
                    }
                } else if self
                    .signals
                    .input
                    .as_ref()
                    .is_some_and(|i| i.input_idle() && i.reply_by().is_none())
                    && self.connection.is_settled()
                    && self.queued.is_empty()
                    && self
                        .witness
                        .as_ref()
                        .is_some_and(|w| file_transfer::same_target(origin, w.owner))
                {
                    self.signals.file_toggle = None;
                    if let Some(exit) = self.file_editor().await? {
                        return Ok(exit);
                    }
                    continue;
                }
            }
            if let BrowsePhase::Returning { owner, .. } = self.browse {
                if self.owner() != Some(owner) {
                    self.browse = match self.owner() {
                        Some(owner) => BrowsePhase::Returning {
                            owner,
                            after: crate::input::scrollback::DrawEpoch(0),
                        },
                        None => BrowsePhase::Off,
                    };
                    self.invalidate_frame();
                }
            }
            if let Some(origin) = self.restore_witness_pending {
                if self
                    .owner()
                    .is_none_or(|current| !file_transfer::same_target(origin, current))
                {
                    self.restore_witness_pending = None;
                    if let Some(input) = self.signals.input.as_mut() {
                        input.begin_switch();
                    }
                } else if !self.restoration_target_visible() {
                    self.restore_witness_pending = None;
                    self.resume_input()?;
                }
            }
            if (matches!(self.browse, BrowsePhase::Returning { .. })
                || self.file_phase_returning()
                || self.restore_witness_pending.is_some())
                && self.witness.is_none()
                && self.queued.is_empty()
                && self
                    .panes
                    .values()
                    .all(|pane| !pane.projection.has_pending())
                && self.connection.is_settled()
                && self
                    .active
                    .and_then(|id| self.panes.get(&id))
                    .is_some_and(|pane| {
                        pane.painted
                            && pane
                                .projection
                                .current()
                                .is_some_and(|s| pane.acknowledged == Some(s.sequence()))
                    })
                && self.signals.restore_by.is_none()
            {
                if let Some(exit) = self.redraw().await? {
                    return Ok(exit);
                }
                // Recheck a pending file chord immediately after the new
                // witness is published; no further socket event is needed.
                if self.witness.is_some() {
                    continue;
                }
            }
            if self
                .pane_management_pending
                .as_ref()
                .is_some_and(|p| p.awaiting_draw)
                && self.signals.restore_by.is_none()
                && self.queued.is_empty()
                && self.connection.is_settled()
                && self.panes.values().all(|pane| {
                    !pane.projection.has_pending()
                        && pane.painted
                        && pane
                            .projection
                            .current()
                            .is_some_and(|s| pane.acknowledged == Some(s.sequence()))
                })
            {
                if let Some(exit) = self.finish_pane_management().await? {
                    return Ok(exit);
                }
            }
            if self
                .layout_pending
                .as_ref()
                .is_some_and(|p| p.awaiting_draw())
                && self.signals.restore_by.is_none()
                && self.queued.is_empty()
                && self.connection.is_settled()
                && self.panes.values().all(|p| {
                    !p.projection.has_pending()
                        && p.painted
                        && p.projection
                            .current()
                            .is_some_and(|s| p.acknowledged == Some(s.sequence()))
                })
            {
                if let Some(exit) = self.finish_arrangement().await? {
                    return Ok(exit);
                }
            }
            if self.machine_pending {
                if self.signals.machine_key.take() == Some(MachineKey::Cancel) {
                    return Err(Error::MachineCancel);
                }
                if self.panes.values().all(|p| {
                    p.painted
                        && p.projection
                            .current()
                            .is_some_and(|s| p.acknowledged == Some(s.sequence()))
                }) {
                    return Err(Error::MachineReady);
                }
            }
            if self
                .signals
                .machine_key
                .take_if(|key| *key == MachineKey::Open)
                .is_some()
            {
                return Err(Error::MachineSelection);
            }
            if self.history_return_pending
                && (self.active.is_none()
                    || self
                        .signals
                        .input
                        .as_ref()
                        .is_none_or(Interactive::is_ready))
            {
                self.history_return_pending = false;
                if let Some(exit) = self.redraw().await? {
                    return Ok(exit);
                }
            }
            if self.overlay_restore_by.is_some() {
                self.resume_input()?;
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && self.signals.restore_by.is_none()
                && self.overlay_restore_by.is_none()
                && self.queued.is_empty()
                && self.connection.is_settled()
                && self
                    .signals
                    .graph_keys
                    .iter()
                    .any(|key| *key == GraphKey::Open)
            {
                self.signals.graph_keys.clear();
                if self.endpoint.supports_machine_selection() {
                    if let Some(exit) = self.show_graph().await? {
                        return Ok(exit);
                    }
                }
                continue;
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && self.signals.restore_by.is_none()
                && self.overlay_restore_by.is_none()
                && self.queued.is_empty()
                && self.connection.is_settled()
                && !self.file_active()
                && !self.file_release_pending
                && self
                    .signals
                    .local_inspection_keys
                    .iter()
                    .any(|key| *key == LocalWorkspaceKey::Open)
            {
                self.signals.local_inspection_keys.clear();
                if let Some(exit) = self.show_local_inspection().await? {
                    return Ok(exit);
                }
                continue;
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && self.signals.restore_by.is_none()
                && self.overlay_restore_by.is_none()
                && self.queued.is_empty()
                && self.connection.is_settled()
                && !self.file_active()
                && !self.file_release_pending
                && self
                    .signals
                    .local_work_keys
                    .iter()
                    .any(|key| *key == LocalWorkspaceKey::Open)
            {
                self.signals.local_work_keys.clear();
                if let Some(exit) = self.show_local_work().await? {
                    return Ok(exit);
                }
                continue;
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && self.signals.restore_by.is_none()
                && self.overlay_restore_by.is_none()
                && self.queued.is_empty()
                && self.connection.is_settled()
                && !self.file_active()
                && !self.file_release_pending
                && self
                    .signals
                    .local_workspace_keys
                    .iter()
                    .any(|key| *key == LocalWorkspaceKey::Open)
            {
                self.signals.local_workspace_keys.clear();
                if let Some(exit) = self.show_local_workspace().await? {
                    return Ok(exit);
                }
                continue;
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && self.signals.restore_by.is_none()
                && self.overlay_restore_by.is_none()
                && self.queued.is_empty()
                && self.connection.is_settled()
                && self.signals.git_keys.iter().any(|key| *key == GitKey::Open)
            {
                self.signals.git_keys.clear();
                if let Some(exit) = self.show_git().await? {
                    return Ok(exit);
                }
                continue;
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && self.signals.restore_by.is_none()
                && self.overlay_restore_by.is_none()
                && self.queued.is_empty()
                && self.connection.is_settled()
                && let Some(kind) = self
                    .signals
                    .tools_panel_keys
                    .iter()
                    .find_map(|key| match key {
                        ToolsPanelKey::Open(kind) => Some(*kind),
                        _ => None,
                    })
            {
                self.signals.tools_panel_keys.clear();
                if let Some(exit) = self.show_tools_panel(kind).await? {
                    return Ok(exit);
                }
                continue;
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && self
                    .signals
                    .workspace_key
                    .take_if(|key| *key == WorkspaceKey::Open)
                    .is_some()
                && let Some(exit) = self.pick_workspace().await?
            {
                return Ok(exit);
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && let Some(movement) = self.signals.tab_move.take()
                && let Some(exit) = self.switch_to(Destination::Tab(movement)).await?
            {
                return Ok(exit);
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && self.signals.restore_by.is_none()
                && self.overlay_restore_by.is_none()
                && self.queued.is_empty()
                && self.connection.is_settled()
                && !self.signals.tab_management_keys.is_empty()
            {
                let keys = std::mem::take(&mut self.signals.tab_management_keys);
                if let Some(key) = keys.into_iter().find(|key| {
                    matches!(
                        key,
                        TabManagementKey::Add
                            | TabManagementKey::Rename
                            | TabManagementKey::Close
                            | TabManagementKey::WorkspaceOrganize
                            | TabManagementKey::WorkspaceAdd
                            | TabManagementKey::WorkspaceRename
                            | TabManagementKey::WorkspaceClose
                            | TabManagementKey::PaneRename
                            | TabManagementKey::PaneClose
                            | TabManagementKey::PaneArrange
                            | TabManagementKey::PaneTransfer
                    )
                }) {
                    let exit = if matches!(key, TabManagementKey::WorkspaceOrganize) {
                        self.organize_workspaces().await?
                    } else if matches!(key, TabManagementKey::PaneTransfer) {
                        self.begin_transfer().await?
                    } else if matches!(key, TabManagementKey::PaneArrange) {
                        self.begin_arrangement().await?
                    } else if matches!(
                        key,
                        TabManagementKey::PaneRename | TabManagementKey::PaneClose
                    ) {
                        self.manage_displayed_pane(key).await?
                    } else if matches!(
                        key,
                        TabManagementKey::WorkspaceAdd
                            | TabManagementKey::WorkspaceRename
                            | TabManagementKey::WorkspaceClose
                    ) {
                        self.manage_displayed_workspace(key).await?
                    } else {
                        self.manage_displayed_tab(key).await?
                    };
                    if let Some(exit) = exit {
                        return Ok(exit);
                    }
                }
                continue;
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && let Some(edit) = self.signals.edit_tab.take()
                && let Some(exit) = self.edit_displayed_tab(edit).await?
            {
                return Ok(exit);
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && let Some(direction) = self.signals.pane_direction.take()
                && let Some(exit) = self.focus_direction(direction).await?
            {
                return Ok(exit);
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && let Some(direction) = self.signals.cycle.take()
                && let Some(exit) = self.focus_next(direction).await?
            {
                return Ok(exit);
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && self.signals.restore_by.is_none()
                && self.overlay_restore_by.is_none()
                && self.queued.is_empty()
                && self.connection.is_settled()
                && self
                    .signals
                    .fork_key
                    .take_if(|key| *key == ForkKey::Open)
                    .is_some()
            {
                if let Some(exit) = self.show_fork().await? {
                    return Ok(exit);
                }
                continue;
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && self.signals.restore_by.is_none()
                && self.overlay_restore_by.is_none()
                && self.queued.is_empty()
                && self.connection.is_settled()
                && self
                    .signals
                    .history_key
                    .take_if(|key| *key == HistoryKey::Open)
                    .is_some()
            {
                if let Some(exit) = self.show_history().await? {
                    return Ok(exit);
                }
                continue;
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && self.signals.restore_by.is_none()
                && self.overlay_restore_by.is_none()
                && self.queued.is_empty()
                && self.connection.is_settled()
                && self
                    .signals
                    .schedule_keys
                    .iter()
                    .any(|key| matches!(key, ScheduleKey::Open))
            {
                self.signals.schedule_keys.clear();
                if let Some(exit) = self.show_schedule().await? {
                    return Ok(exit);
                }
                continue;
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && self.signals.restore_by.is_none()
                && self.overlay_restore_by.is_none()
                && self.queued.is_empty()
                && self.connection.is_settled()
                && self
                    .signals
                    .waiting_key
                    .take_if(|key| *key == WaitingKey::Open)
                    .is_some()
            {
                if let Some(exit) = self.show_waiting().await? {
                    return Ok(exit);
                }
                continue;
            }
            if self.layout_pending.is_none()
                && self.signals.reply_by().is_none()
                && self.signals.restore_by.is_none()
                && self.overlay_restore_by.is_none()
                && self.queued.is_empty()
                && self.connection.is_settled()
                && let Some(question) = self.connection.active_question()
            {
                if let Some(exit) = self.show_question(question).await? {
                    return Ok(exit);
                }
                continue;
            }
            let file_source = self
                .file
                .as_ref()
                .and_then(file_transfer::Transfer::waiting_for_source);
            let file_deadline = self.file.as_ref().and_then(file_transfer::Transfer::timer);
            let file_pace = self.file.as_ref().and_then(file_transfer::Transfer::pace);
            let control = self.connection.control_at();
            let waiting_decision = self.connection.waiting_decision_at();
            let reply_by = self.signals.reply_by();
            let input = self.signals.input.as_ref();
            let send_at = if self.file_release_pending {
                None
            } else {
                input.and_then(Interactive::send_at)
            };
            let repaint = self.pending_fork_notice.is_some()
                || self.terminal.image_repaint_needed()
                || input.is_some_and(Interactive::repaint_needed);
            let local_prefix = input.is_some_and(|input| input.decoder.has_local_prefix());
            let spinner_due = (self.connection.has_working_agent()
                && self.context_menu.is_none()
                && matches!(self.browse, BrowsePhase::Off))
            .then(|| self.last_spinner_tick + Duration::from_millis(90));
            let notify_due = self
                .connection
                .waiting_ready()
                .then(|| self.outer_notify.next_debounce_deadline())
                .flatten()
                .map(Instant::from_std);
            let event = tokio::select! {
                biased;
                _ = self.signals.stop.wait() => return Ok(Exit::Signal),
                _ = expiry(self.signals.restore_by) => return Err(Error::ProjectionTimeout),
                _ = expiry(self.overlay_restore_by) => return Err(Error::ProjectionTimeout),
                _ = expiry(reply_by) => { self.file_input_ack(None); return Err(Error::InputTimeout); },
                _ = self.signals.resize.recv() => Event::Resize(true),
                outer = keyboard(self.terminal, &mut self.signals.quit_prefix, input, prefer_socket) => {
                    Event::Outer(outer?)
                }
                _ = expiry(file_deadline) => Event::File(file_transfer::FileEvent::Deadline),
                _ = expiry(file_pace) => Event::File(file_transfer::FileEvent::Pace),
                result = async { match file_source { Some(id) => self.source.poll_reply(id).await, None => pending().await } } => Event::File(file_transfer::FileEvent::Source(result)),
                result = async { match self.file.as_mut() { Some(file) => file.local_event().await, None => pending().await } } => Event::File(result),
                _ = expiry(control) => Event::Control,
                _ = expiry(waiting_decision) => Event::WaitingDecisionExpired,
                _ = heartbeat.tick() => Event::Keepalive,
                _ = expiry(spinner_due) => Event::SpinnerTick,
                _ = expiry(notify_due) => Event::NotifyDebounce,
                event = async {
                    match self.queued.pop_front() {
                        Some(event) => Ok(event),
                        None => self.connection.receive().await,
                    }
                } => Event::Socket(event?),
                result = self.signals.workspace_file.poll() => Event::WorkspaceFile(result),
                result = self.signals.workspace_project.poll() => Event::WorkspaceProject(result),
                result = self.signals.local_work.poll() => Event::LocalWork(result),
                // A ready scope change or an unfinished local chord takes
                // priority over releasing a completed image to the pane.
                result = async {
                    match self.clipboard.as_mut() {
                        Some(upload) => upload.job.wait().await,
                        None => pending().await,
                    }
                }, if !local_prefix => Event::Clipboard(result),
                result = async {
                    match self.fork_watch.as_mut() {
                        Some(watch) => watch.result().await,
                        None => pending().await,
                    }
                } => Event::ForkStatus(result),
                _ = expiry(send_at) => Event::SendInput,
                _ = async {}, if matches!(&self.browse, BrowsePhase::Open(session) if session.search.is_some()) => Event::Search,
                _ = async {}, if repaint => Event::Resize(false),
            };
            prefer_socket = matches!(event, Event::Outer(_));
            let exit = match event {
                Event::Outer(outer) => self.handle_normal_outer(outer).await?,
                Event::WorkspaceFile(result) => {
                    self.accept_workspace_file_result(result);
                    None
                }
                Event::LocalWork(result) => {
                    self.accept_local_work(result);
                    None
                }
                Event::WorkspaceProject(result) => {
                    self.accept_workspace_project_result(result);
                    None
                }
                Event::File(event) => self.handle_file_event(event).await?,
                Event::Clipboard(result) => {
                    self.finish_clipboard(result).await?;
                    None
                }
                Event::SendInput => {
                    self.send_input().await?;
                    None
                }
                Event::Search => self.step_browse_search().await?,
                Event::Resize(resized) => {
                    self.terminal.consume_image_repaint();
                    if resized {
                        self.terminal
                            .resized()
                            .await
                            .map_err(|_| Error::TerminalIo)?;
                    }
                    let exit = self.redraw().await?;
                    if exit.is_none() && resized {
                        self.sync_pty_sizes_to_tui().await;
                    }
                    exit
                }
                Event::WaitingDecisionExpired => {
                    self.connection.expire_waiting_decision();
                    None
                }
                Event::ForkStatus(result) => {
                    let selected = self
                        .fork_watch
                        .take()
                        .is_some_and(|watch| watch.holds_notice());
                    self.fork_result_to_display = result.clone();
                    if selected {
                        self.pending_fork_notice = result;
                    } else {
                        self.fork_notice(result);
                    }
                    None
                }
                Event::Keepalive => {
                    self.signals
                        .guard(self.terminal, async {
                            self.connection.keepalive().await.map_err(Error::from)
                        })
                        .await?
                }
                Event::SpinnerTick => self.repaint_spinner_chrome().await?,
                Event::NotifyDebounce => self.deliver_outer_notifications().await?,
                Event::Control => {
                    self.signals
                        .guard(self.terminal, async {
                            self.connection.send_control().await.map_err(Error::from)
                        })
                        .await?
                }
                Event::Socket(TabEvent::Subscribed | TabEvent::QuestionChanged) => None,
                Event::Socket(TabEvent::ProjectionsPaused) => {
                    return Err(connection::Error::Protocol.into());
                }
                Event::Socket(TabEvent::MetadataChanged) => {
                    self.observe_workspace_owner();
                    if let Some(exit) = self.deliver_outer_notifications().await? {
                        return Ok(exit);
                    }
                    if self.connection.has_untracked_terminal_pane() {
                        self.refresh_cross_workspace_runs().await;
                    }
                    let prev_boxes: Vec<(Uuid, usize, usize)> = self
                        .boxes
                        .iter()
                        .map(|b| (b.pane, b.area.width, b.area.height))
                        .collect();
                    let exit = self.redraw().await?;
                    if exit.is_none() && self.terminal_focused {
                        let next_boxes: Vec<(Uuid, usize, usize)> = self
                            .boxes
                            .iter()
                            .map(|b| (b.pane, b.area.width, b.area.height))
                            .collect();
                        if next_boxes != prev_boxes {
                            self.sync_pty_sizes_to_tui().await;
                        }
                    }
                    exit
                }
                Event::Socket(TabEvent::FileChanged) => None,
                Event::Socket(TabEvent::WaitingChanged) => {
                    if let Some(exit) = self.deliver_outer_notifications().await? {
                        return Ok(exit);
                    }
                    if self.signals.restore_by.is_some() && self.focus_waiting_notice.is_some() {
                        self.finish_switch().await?
                    } else {
                        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                        let status = self.heading();
                        crate::screen::set_single_pane_tab(self.boxes.len() <= 1);
                        let chrome = TabBarChrome {
                            workspace_label: &self.connection.selection.workspace_label,
                            tabs: &self.connection.selection.tabs,
                            active_tab: self.connection.selection.scope.tab,
                            zoomed: self.connection.selection.zoom.is_some(),
                            mode_badge: self.current_mode_badge(),
                            tab_scroll: self.tab_scroll,
                            status: &status,
                        };
                        let heading = refresh_tab_bar_chrome(size, &chrome);
                        self.write(&heading, None).await?
                    }
                }
                Event::Socket(TabEvent::InputReply(reply)) => {
                    self.handle_input_reply(reply).await?
                }
                Event::Socket(TabEvent::Confirmed(stamp)) => {
                    let exit = self.present(stamp).await?;
                    if exit.is_none() && self.pending_initial_pty_sync {
                        self.pending_initial_pty_sync = false;
                        self.sync_pty_sizes_to_tui().await;
                    }
                    exit
                }
                Event::Socket(TabEvent::Frame(target, kind, text)) => {
                    self.invalidate_frame();
                    let pane = self
                        .panes
                        .get_mut(&target.pane_id)
                        .ok_or(super::connection::Error::Protocol)?;
                    let Some(snapshot) = pane.projection.receive_kind(kind, text.as_bytes())?
                    else {
                        if self.signals.restore_by.is_some()
                            && self.focus_waiting_notice.is_some()
                            && self.queued.is_empty()
                            && let Some(exit) = self.finish_switch().await?
                        {
                            return Ok(exit);
                        }
                        continue;
                    };
                    if snapshot.failed() {
                        return Err(Error::PaneFailed);
                    }
                    if snapshot.finished() {
                        return Ok(Exit::PaneEnded);
                    }
                    let stamp = Stamp {
                        target,
                        sequence: snapshot.sequence(),
                    };
                    if self.connection.is_confirmed(target)? {
                        self.present(stamp).await?
                    } else {
                        self.connection.confirm(stamp)?;
                        None
                    }
                }
            };
            if let Some(exit) = exit {
                return Ok(exit);
            }
            if self.signals.restore_by.is_some()
                && self.focus_waiting_notice.is_some()
                && self.queued.is_empty()
                && let Some(exit) = self.finish_switch().await?
            {
                return Ok(exit);
            }
        }
    }

    async fn handle_file_event(
        &mut self,
        event: file_transfer::FileEvent,
    ) -> Result<Option<Exit>, Error> {
        let before = self.heading();
        if matches!(event, file_transfer::FileEvent::Deadline) {
            self.cancel_file("deadline").await?;
        } else {
            self.file_event(event).await?;
        }
        self.refresh_file_heading(&before).await
    }

    async fn refresh_file_heading(&mut self, previous: &str) -> Result<Option<Exit>, Error> {
        let current = self.heading();
        if current == previous {
            return Ok(None);
        }
        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
        crate::screen::set_single_pane_tab(self.boxes.len() <= 1);
        let chrome = TabBarChrome {
            workspace_label: &self.connection.selection.workspace_label,
            tabs: &self.connection.selection.tabs,
            active_tab: self.connection.selection.scope.tab,
            zoomed: self.connection.selection.zoom.is_some(),
            mode_badge: self.current_mode_badge(),
            tab_scroll: self.tab_scroll,
            status: &current,
        };
        self.write(&refresh_tab_bar_chrome(size, &chrome), None)
            .await
    }

    async fn handle_input_reply(
        &mut self,
        reply: tokio_tungstenite::tungstenite::Utf8Bytes,
    ) -> Result<Option<Exit>, Error> {
        if self.file_waiting_ack() {
            let accepted = self
                .signals
                .input
                .as_mut()
                .ok_or(super::connection::Error::Protocol)?
                .accept_file(&reply);
            self.file_input_ack(accepted.as_ref().ok().copied());
            accepted?;
            self.redraw().await
        } else {
            self.signals
                .input
                .as_mut()
                .ok_or(super::connection::Error::Protocol)?
                .accept(&reply)?;
            Ok(None)
        }
    }

    async fn handle_normal_outer(&mut self, outer: Outer) -> Result<Option<Exit>, Error> {
        if matches!(outer, Outer::Quit) {
            return Ok(Some(Exit::Quit));
        }
        if self.layout_pending.is_some() {
            if let Some(input) = self.signals.input.as_mut() {
                let actions = match outer {
                    Outer::Bytes(bytes) => input.read_batch(&bytes),
                    Outer::DecodeTimeout => input.expire_batch(),
                    Outer::Quit => unreachable!(),
                };
                if actions.contains(&Action::Quit) {
                    return Ok(Some(Exit::Quit));
                }
            }
            return Ok(None);
        }
        let Some(input) = self.signals.input.as_mut() else {
            return Ok(None);
        };
        let prefix_before = input.decoder.has_local_prefix();
        let actions = match outer {
            Outer::Bytes(bytes) => input.read_batch(&bytes),
            Outer::DecodeTimeout => input.expire_batch(),
            Outer::Quit => unreachable!(),
        };
        let prefix_changed = input.decoder.has_local_prefix() != prefix_before;
        if prefix_changed && actions.is_empty() {
            return self.repaint_tab_bar().await;
        }
        let boundary = actions.iter().position(|action| self.is_boundary(action));
        if let Some(index) = boundary {
            if matches!(actions.get(index), Some(Action::FileToggle))
                && self
                    .signals
                    .input
                    .as_ref()
                    .is_some_and(Interactive::tab_management_enabled)
            {
                let mut iter = actions.into_iter();
                for action in iter.by_ref().take(index) {
                    if let Some(exit) = self.handle_batch_action(action).await? {
                        return Ok(Some(exit));
                    }
                }
                let cancelling_open = self.signals.file_toggle.take().is_some();
                if let Some(input) = self.signals.input.as_mut() {
                    input.quarantine_batch_tail();
                    input.file_opening(!cancelling_open);
                }
                if cancelling_open {
                    return Ok(None);
                }
                self.signals.file_toggle = self.signals.file_origin;
                if self.signals.file_toggle.is_none() {
                    if let Some(input) = self.signals.input.as_mut() {
                        input.file_opening(false);
                        input.set_notice(Some("No painted running pane"));
                    }
                }
                return Ok(None);
            }
            if let Some(input) = self.signals.input.as_mut() {
                input.quarantine_batch_tail();
            }
            let action = actions
                .into_iter()
                .nth(index)
                .expect("index from same batch");
            let exit = self.handle_batch_action(action).await?;
            if exit.is_none() && prefix_changed {
                return self.repaint_tab_bar().await;
            }
            return Ok(exit);
        }
        self.defer_action_redraw = true;
        for action in actions {
            if let Some(exit) = self.handle_batch_action(action).await? {
                self.defer_action_redraw = false;
                return Ok(Some(exit));
            }
        }
        self.defer_action_redraw = false;
        if std::mem::take(&mut self.action_redraw_needed) {
            return self.redraw().await;
        }
        if prefix_changed {
            return self.repaint_tab_bar().await;
        }
        Ok(None)
    }

    async fn redraw_after_action(&mut self) -> Result<Option<Exit>, Error> {
        if self.defer_action_redraw {
            self.action_redraw_needed = true;
            Ok(None)
        } else {
            self.redraw().await
        }
    }

    fn is_boundary(&self, action: &Action) -> bool {
        use crate::scrollback::{BrowseCommand as C, SearchCommand as S};
        match action {
            Action::FileToggle
                if !self
                    .signals
                    .input
                    .as_ref()
                    .is_some_and(Interactive::tab_management_enabled) =>
            {
                false
            }
            Action::BrowseOpen => self.witness.is_some() && matches!(self.browse, BrowsePhase::Off),
            Action::Git(GitKey::Open) if !self.signals.git_supported => false,
            Action::TabManagement(_) if !self.tab_management_supported() => false,
            Action::MoveTab(_) if !self.tab_management_supported() => false,
            Action::Mouse(_) if self.file_active() => false,
            Action::Mouse(mouse) => {
                let Some(w) = self.witness.as_ref().filter(|w| w.epoch == mouse.epoch) else {
                    return false;
                };
                let hit = w.geometry.hit(mouse.x, mouse.y);
                let app_forward = matches!(hit, Some(crate::screen::BodyHit::Body { .. }))
                    && !mouse.modifiers.shift
                    && ((w.modes.mouse_click || w.modes.mouse_drag || w.modes.mouse_motion)
                        || (w.owner.buffer == crate::scrollback::BufferKind::Alternate
                            && mouse.kind == crate::input::scrollback::MouseKind::Wheel
                            && matches!(mouse.button, 64 | 65)));
                matches!(self.browse, BrowsePhase::Off)
                    && hit.is_some()
                    && !app_forward
                    && (mouse.kind == crate::input::scrollback::MouseKind::Wheel
                        && mouse.button == 64
                        || mouse.kind == crate::input::scrollback::MouseKind::Down
                            && mouse.button == 0)
            }
            Action::Key(_)
                if self.onboarding_open
                    || self.context_menu.is_some()
                    || self.modal_mode != ModalMode::Normal =>
            {
                true
            }
            Action::Key(_) | Action::Paste(_) | Action::Clipboard | Action::ClipboardAlt if matches!(&self.browse, BrowsePhase::Open(session) if session.wheel_view) => {
                false
            }
            Action::Key(bytes) if matches!(self.browse, BrowsePhase::Open(_)) => {
                let BrowsePhase::Open(session) = &self.browse else {
                    unreachable!()
                };
                matches!(
                    crate::input::scrollback::browse_key(bytes, session.browse.search_editing()),
                    Some(C::Confirm | C::Cancel | C::Exit | C::Search(S::Start(_)))
                )
            }
            Action::Key(_)
            | Action::Paste(_)
            | Action::PasteLimit
            | Action::PasteInvalid
            | Action::Clipboard
            | Action::ClipboardAlt
            | Action::FocusChanged(_) => false,
            _ => true,
        }
    }

    async fn repaint_spinner_chrome(&mut self) -> Result<Option<Exit>, Error> {
        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
        self.last_spinner_tick = Instant::now();
        if size.columns < 20 || size.rows < 5 {
            return Ok(None);
        }
        let (sidebar_area, _, _) = chrome_regions(size);
        let waiting_panes: Vec<Uuid> = self
            .connection
            .visible_waiting_rows()
            .iter()
            .map(|r| r.target.pane_id)
            .collect();
        self.last_spinner_tick = Instant::now();
        let mut out = String::with_capacity(2048);
        out.push_str("\x1b7\x1b[?25l");
        if let Some(sb) = sidebar_area {
            let sidebar_panes = self.sidebar_pane_entries();
            let ws_states = self.workspace_agent_states(&waiting_panes);
            paint_sidebar(
                &mut out,
                sb,
                &self.connection.selection.workspaces,
                self.connection.selection.scope.workspace,
                &sidebar_panes,
                self.active,
                &waiting_panes,
                self.connection.agent_display_states(),
                &ws_states,
            );
        }
        let zoomed = self.connection.selection.zoom.is_some();
        for entry in &self.boxes {
            let state = if waiting_panes.contains(&entry.pane) {
                Some(crate::screen::AgentDisplayState::Blocked)
            } else {
                self.connection
                    .agent_display_states()
                    .get(&entry.pane)
                    .copied()
            };
            if state != Some(crate::screen::AgentDisplayState::Working) {
                continue;
            }
            let title = self.pane_heading_text(entry.pane);
            let focused = self.active == Some(entry.pane);
            let meta = self.connection.pane_agent_meta(entry.pane);
            let statusline_on = crate::screen::pane_statusline_enabled()
                && (state.is_some() || meta.is_some());
            let body = entry.area.pane_body_with_statusline(statusline_on);
            let cropped = self
                .panes
                .get(&entry.pane)
                .and_then(|p| p.projection.current())
                .is_some_and(|s| s.header.cols > body.width || s.header.rows > body.height);
            pane_frame_heading(
                &mut out,
                entry.area,
                &title,
                focused,
                zoomed,
                state,
                cropped,
                meta.map(|m| m.kind.as_str()),
                meta.is_some_and(|m| m.session_id.is_some()),
            );
        }
        let show_cursor = self.native_cursor()
            && self
                .active
                .and_then(|id| self.panes.get(&id))
                .and_then(|p| p.projection.current())
                .is_some_and(|s| s.header.cursor.visible);
        if show_cursor {
            out.push_str("\x1b8\x1b[?25h");
        } else {
            out.push_str("\x1b8");
        }
        self.write(&out, None).await
    }

    async fn repaint_tab_bar(&mut self) -> Result<Option<Exit>, Error> {
        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
        let status = self.heading();
        crate::screen::set_single_pane_tab(self.boxes.len() <= 1);
        let chrome = TabBarChrome {
            workspace_label: &self.connection.selection.workspace_label,
            tabs: &self.connection.selection.tabs,
            active_tab: self.connection.selection.scope.tab,
            zoomed: self.connection.selection.zoom.is_some(),
            mode_badge: self.current_mode_badge(),
            tab_scroll: self.tab_scroll,
            status: &status,
        };
        let heading = refresh_tab_bar_chrome(size, &chrome);
        self.write(&heading, None).await
    }

    fn pane_statusline_active(&self, pane_id: Uuid) -> bool {
        crate::screen::pane_statusline_enabled()
            && (self.connection.pane_agent_meta(pane_id).is_some()
                || self.connection.is_observed_agent(pane_id)
                || self
                    .connection
                    .agent_display_states()
                    .contains_key(&pane_id))
    }

    async fn sync_pty_sizes_to_tui(&mut self) {
        if self.signals.remote {
            return;
        }
        let connection_id = self.connection.management_connection_id();
        let now = Instant::now();
        let targets: Vec<(Uuid, Uuid, u16, u16)> = self
            .boxes
            .iter()
            .filter_map(|entry| {
                let pane = self.panes.get(&entry.pane)?;
                let body = entry
                    .area
                    .pane_body_with_statusline(self.pane_statusline_active(entry.pane));
                if body.width < 2 || body.height < 2 || body.width > 4096 || body.height > 4096 {
                    return None;
                }
                if body.width.saturating_mul(body.height) > 1_000_000 {
                    return None;
                }
                let cols = body.width as u16;
                let rows = body.height as u16;
                if let Some(current) = pane.projection.current()
                    && current.header.cols == usize::from(cols)
                    && current.header.rows == usize::from(rows)
                {
                    return None;
                }
                if let Some(&(last_run, last_cols, last_rows, at)) =
                    self.last_pty_resize.get(&entry.pane)
                    && last_run == pane.target.run_id
                    && last_cols == cols
                    && last_rows == rows
                    && now.duration_since(at) < Duration::from_millis(200)
                {
                    return None;
                }
                Some((entry.pane, pane.target.run_id, cols, rows))
            })
            .collect();
        for (pane_id, run_id, cols, rows) in targets {
            self.last_pty_resize
                .insert(pane_id, (run_id, cols, rows, Instant::now()));
            let _ = self
                .endpoint
                .resize_pane(self.session, connection_id, pane_id, run_id, cols, rows)
                .await;
        }
    }

    fn current_mode_badge(&self) -> Option<&'static str> {
        if self.modal_mode == ModalMode::Resize {
            Some("RESIZE")
        } else if self.modal_mode == ModalMode::Navigate {
            Some("NAVIGATE")
        } else if matches!(&self.browse, BrowsePhase::Open(session) if !session.wheel_view) {
            Some("COPY")
        } else if self
            .signals
            .input
            .as_ref()
            .is_some_and(|i| i.decoder.has_local_prefix())
        {
            Some("PREFIX")
        } else {
            None
        }
    }

    fn open_browse(&mut self) -> Result<bool, Error> {
        let Some(w) = self.witness.clone() else {
            return Ok(false);
        };
        if self.owner() != Some(w.owner) {
            return Ok(false);
        }
        let Some(snapshot) = self
            .panes
            .get(&w.owner.target.pane_id)
            .and_then(|p| p.projection.current())
        else {
            return Ok(false);
        };
        let browse = crate::scrollback::Browse::open(
            snapshot,
            w.geometry.first_row,
            w.geometry.first_col,
            w.geometry.body.width,
            w.geometry.body.height,
        );
        let pending = self
            .terminal
            .pending_input()
            .map_err(|_| Error::TerminalIo)?;
        if let Some(input) = self.signals.input.as_mut() {
            input.begin_browse(pending);
        }
        self.forward_gesture = None;
        self.browse = BrowsePhase::Open(BrowseSession {
            owner: w.owner,
            browse,
            search: None,
            copy: None,
            anchor: None,
            select_unit: crate::scrollback::SelectUnit::Character,
            transient_click: false,
            gesture_columns: snapshot.header.cols,
            rail_grab: None,
            rail_binding: None,
            wheel_view: false,
        });
        Ok(true)
    }

    async fn cancel_clipboard_for_browse(&mut self) {
        if let Some(upload) = self.clipboard.take() {
            if let Some(input) = self.signals.input.as_mut() {
                input.suspend_input();
            }
            upload.job.cancel().await;
            if let Some(input) = self.signals.input.as_mut() {
                input.clipboard_failed("image paste cancelled");
            }
        }
    }

    async fn handle_batch_action(&mut self, action: Action) -> Result<Option<Exit>, Error> {
        use crate::scrollback::{BrowseCommand as C, SearchCommand as S};
        match action {
            Action::ToggleSidebar => {
                let _ = crate::screen::toggle_sidebar();
                let exit = self.redraw().await?;
                if exit.is_none() {
                    self.resume_input()?;
                    self.sync_pty_sizes_to_tui().await;
                }
                return Ok(exit);
            }
            Action::EnterResizeMode => {
                self.modal_mode = if self.modal_mode == ModalMode::Resize {
                    ModalMode::Normal
                } else {
                    ModalMode::Resize
                };
                return self.redraw_after_action().await;
            }
            Action::EnterNavigateMode => {
                self.modal_mode = if self.modal_mode == ModalMode::Navigate {
                    ModalMode::Normal
                } else {
                    ModalMode::Navigate
                };
                return self.redraw_after_action().await;
            }
            Action::FocusChanged(focused) => {
                self.terminal_focused = focused;
                let cleared_pane_drag =
                    !focused && self.pane_drag.as_ref().is_some_and(|drag| drag.moved);
                if !focused {
                    self.sidebar_dragging = false;
                    self.divider_drag = None;
                    self.pane_drag = None;
                    self.tab_drag = None;
                    self.forward_gesture = None;
                }
                if let Some(w) = self.witness.as_ref()
                    && w.modes.focus_reporting
                    && let Some(input) = self.signals.input.as_mut()
                {
                    let seq: &[u8] = if focused { b"\x1b[I" } else { b"\x1b[O" };
                    input.enqueue_focus_bytes(seq);
                }
                if focused {
                    self.sync_pty_sizes_to_tui().await;
                }
                if cleared_pane_drag {
                    return self.redraw_after_action().await;
                }
                return Ok(None);
            }
            Action::LocalWorkspace(LocalWorkspaceKey::Open)
            | Action::LocalWork(LocalWorkspaceKey::Open)
            | Action::LocalInspection(LocalWorkspaceKey::Open)
                if self.file_active() || self.file_release_pending =>
            {
                if let Some(input) = self.signals.input.as_mut() {
                    input.set_notice(Some("Finish file transfer first"));
                }
                return self.redraw_after_action().await;
            }
            Action::TabManagement(key) if !self.tab_management_supported() => {
                if let Some(input) = self.signals.input.as_mut() {
                    let workspace = matches!(
                        key,
                        TabManagementKey::WorkspaceAdd
                            | TabManagementKey::WorkspaceRename
                            | TabManagementKey::WorkspaceClose
                            | TabManagementKey::PaneRename
                            | TabManagementKey::PaneClose
                            | TabManagementKey::PaneArrange
                            | TabManagementKey::PaneTransfer
                    );
                    input.set_priority_notice(Some(Cow::Borrowed(
                        if matches!(
                            key,
                            TabManagementKey::PaneRename
                                | TabManagementKey::PaneClose
                                | TabManagementKey::PaneArrange
                                | TabManagementKey::PaneTransfer
                        ) {
                            pane_management::UNAVAILABLE
                        } else if workspace {
                            workspace_management::UNAVAILABLE
                        } else {
                            tab_management::UNAVAILABLE
                        },
                    )));
                }
                let _ = key;
                return self.redraw_after_action().await;
            }
            Action::Git(GitKey::Open) if !self.signals.git_supported => {
                let pending = self
                    .signals
                    .input
                    .as_ref()
                    .is_some_and(|input| input.reply_by().is_some());
                let local = self
                    .signals
                    .input
                    .as_mut()
                    .and_then(|input| input.route_batch_action(Action::Git(GitKey::Open)));
                return Ok(self.signals.handle_action(local, pending));
            }
            Action::BrowseOpen => {
                if matches!(self.browse, BrowsePhase::Off) && self.witness.is_some() {
                    self.cancel_clipboard_for_browse().await;
                }
                if matches!(self.browse, BrowsePhase::Off) && self.open_browse()? {
                    return self.redraw_after_action().await;
                }
            }
            Action::Mouse(_) if self.file_active() => return Ok(None),
            Action::Mouse(mouse) => return self.handle_mouse(mouse).await,
            Action::Key(bytes) if self.modal_mode == ModalMode::Resize => {
                let step = match bytes.as_slice() {
                    b"h" | b"\x1b[D" | b"\x1bOD" => {
                        Some((sodashitsu_domain::Direction::Right, -0.05_f64))
                    }
                    b"l" | b"\x1b[C" | b"\x1bOC" => {
                        Some((sodashitsu_domain::Direction::Right, 0.05_f64))
                    }
                    b"k" | b"\x1b[A" | b"\x1bOA" => {
                        Some((sodashitsu_domain::Direction::Down, -0.05_f64))
                    }
                    b"j" | b"\x1b[B" | b"\x1bOB" => {
                        Some((sodashitsu_domain::Direction::Down, 0.05_f64))
                    }
                    b"\x1b" | b"\r" | b"\n" | b"r" | b"q" | b"\x03" => {
                        self.modal_mode = ModalMode::Normal;
                        return self.redraw_after_action().await;
                    }
                    _ => return Ok(None),
                };
                if let Some((dir, delta)) = step
                    && let Some(active) = self.active
                    && let Some((split_id, ratio)) = crate::tab_layout::find_enclosing_split(
                        &self.connection.selection.layout,
                        active,
                        dir,
                    )
                {
                    let next_ratio = (ratio + delta).clamp(0.05, 0.95);
                    let payload = serde_json::json!({
                        "op": "resize_split",
                        "split_id": split_id,
                        "ratio": next_ratio,
                    });
                    let _ = self.endpoint.tui_layout_drag(self.session, &payload).await;
                }
                return Ok(None);
            }
            Action::Key(bytes) if self.modal_mode == ModalMode::Navigate => {
                match bytes.as_slice() {
                    b"\x1b[A" | b"\x1bOA" | b"K" => {
                        let workspaces = &self.connection.selection.workspaces;
                        if let Some(pos) = workspaces
                            .iter()
                            .position(|(id, _)| *id == self.connection.selection.scope.workspace)
                            && !workspaces.is_empty()
                        {
                            let next = (pos + workspaces.len() - 1) % workspaces.len();
                            let ws_id = workspaces[next].0;
                            if ws_id != self.connection.selection.scope.workspace {
                                return self.switch_to(Destination::Workspace(ws_id)).await;
                            }
                        }
                        return Ok(None);
                    }
                    b"\x1b[B" | b"\x1bOB" | b"J" => {
                        let workspaces = &self.connection.selection.workspaces;
                        if let Some(pos) = workspaces
                            .iter()
                            .position(|(id, _)| *id == self.connection.selection.scope.workspace)
                            && !workspaces.is_empty()
                        {
                            let next = (pos + 1) % workspaces.len();
                            let ws_id = workspaces[next].0;
                            if ws_id != self.connection.selection.scope.workspace {
                                return self.switch_to(Destination::Workspace(ws_id)).await;
                            }
                        }
                        return Ok(None);
                    }
                    b"h" | b"\x1b[D" | b"\x1bOD" => {
                        self.signals.pane_direction = Some(crate::navigation::PaneDirection::Left);
                        return Ok(None);
                    }
                    b"l" | b"\x1b[C" | b"\x1bOC" => {
                        self.signals.pane_direction = Some(crate::navigation::PaneDirection::Right);
                        return Ok(None);
                    }
                    b"k" => {
                        self.signals.pane_direction = Some(crate::navigation::PaneDirection::Up);
                        return Ok(None);
                    }
                    b"j" => {
                        self.signals.pane_direction = Some(crate::navigation::PaneDirection::Down);
                        return Ok(None);
                    }
                    b"z" | b"b" => {
                        let _ = crate::screen::toggle_sidebar();
                        let exit = self.redraw_after_action().await?;
                        if exit.is_none() {
                            self.sync_pty_sizes_to_tui().await;
                        }
                        return Ok(exit);
                    }
                    b"\x1b" | b"\r" | b"\n" | b"e" | b"q" | b"\x03" => {
                        self.modal_mode = ModalMode::Normal;
                        return self.redraw_after_action().await;
                    }
                    _ => return Ok(None),
                }
            }
            Action::Paste(_) | Action::Clipboard | Action::ClipboardAlt
                if self.modal_mode != ModalMode::Normal =>
            {
                return Ok(None);
            }
            Action::Key(bytes) if self.onboarding_open => {
                match bytes.as_slice() {
                    b"\r" | b"\n" | b"\x1b" | b"\x1b[C" | b"\x1bOC" | b"l" => {
                        self.onboarding_open = false;
                        crate::screen::mark_onboarding_seen();
                        return self.redraw_after_action().await;
                    }
                    _ => return Ok(None),
                }
            }
            Action::Key(bytes) if self.context_menu.is_some() => {
                if let Some(mut menu) = self.context_menu {
                    let count = menu.kind.items().len().max(1);
                    match bytes.as_slice() {
                        b"\x1b" | b"q" | b"Q" => {
                            self.context_menu = None;
                            return self.redraw_after_action().await;
                        }
                        b"\x1b[A" | b"\x1bOA" | b"k" => {
                            menu.selected = if menu.selected == 0 {
                                count - 1
                            } else {
                                menu.selected - 1
                            };
                            self.context_menu = Some(menu);
                            return self.redraw_after_action().await;
                        }
                        b"\x1b[B" | b"\x1bOB" | b"j" => {
                            menu.selected = (menu.selected + 1) % count;
                            self.context_menu = Some(menu);
                            return self.redraw_after_action().await;
                        }
                        b"\r" | b"\n" => {
                            self.context_menu = None;
                            return self
                                .execute_context_menu_item(menu.kind, menu.selected, menu.target_id)
                                .await;
                        }
                        _ => return Ok(None),
                    }
                }
            }
            Action::Key(_) | Action::Paste(_) | Action::Clipboard | Action::ClipboardAlt if matches!(&self.browse, BrowsePhase::Open(session) if session.wheel_view) =>
            {
                // TS Sodashitsu / herdr: typing while scrolled back returns to the live
                // view and the input reaches the pane (no copy mode is involved).
                self.browse = BrowsePhase::Off;
                self.invalidate_frame();
                if let Some(exit) = self.redraw().await? {
                    return Ok(Some(exit));
                }
                self.resume_input()?;
                let pending = self
                    .signals
                    .input
                    .as_ref()
                    .is_some_and(|input| input.reply_by().is_some());
                let local = self
                    .signals
                    .input
                    .as_mut()
                    .and_then(|input| input.route_batch_action(action));
                if let Some(exit) = self.redraw().await? {
                    return Ok(Some(exit));
                }
                self.resume_input()?;
                return Ok(self.signals.handle_action(local, pending));
            }
            Action::Key(bytes) if matches!(self.browse, BrowsePhase::Open(_)) => {
                let BrowsePhase::Open(session) = &self.browse else {
                    unreachable!()
                };
                if let Some(command) =
                    crate::input::scrollback::browse_key(&bytes, session.browse.search_editing())
                {
                    return self.apply_browse_command(command).await;
                }
            }
            Action::Paste(bytes) if matches!(self.browse, BrowsePhase::Open(_)) => {
                let BrowsePhase::Open(session) = &self.browse else {
                    unreachable!()
                };
                if session.browse.search_editing()
                    && let Ok(text) = String::from_utf8(bytes)
                {
                    if !text.chars().any(char::is_control) {
                        return self.apply_browse_command(C::Search(S::Insert(text))).await;
                    }
                }
            }
            action => {
                if matches!(self.browse, BrowsePhase::Open(_)) {
                    if matches!(
                        action,
                        Action::Key(_)
                            | Action::Paste(_)
                            | Action::Clipboard
                            | Action::ClipboardAlt
                            | Action::PasteInvalid
                            | Action::PasteLimit
                    ) {
                        return Ok(None);
                    }
                    self.browse = BrowsePhase::Off;
                    self.invalidate_frame();
                }
                let pending = self
                    .signals
                    .input
                    .as_ref()
                    .is_some_and(|input| input.reply_by().is_some());
                let local = self
                    .signals
                    .input
                    .as_mut()
                    .and_then(|input| input.route_batch_action(action));
                if let Some(exit) = self.redraw().await? {
                    return Ok(Some(exit));
                }
                self.resume_input()?;
                return Ok(self.signals.handle_action(local, pending));
            }
        }
        Ok(None)
    }

    async fn step_browse_search(&mut self) -> Result<Option<Exit>, Error> {
        use crate::scrollback::SearchStep;
        let owner = self.owner();
        let BrowsePhase::Open(session) = &mut self.browse else {
            return Ok(None);
        };
        let Some((sequence, mut job)) = session.search.take() else {
            return Ok(None);
        };
        let Some(snapshot) = self
            .panes
            .get(&session.owner.target.pane_id)
            .and_then(|p| p.projection.current())
        else {
            return Ok(None);
        };
        let step = if owner != Some(session.owner) || snapshot.sequence() != sequence {
            SearchStep::Stale
        } else {
            job.step(snapshot)
        };
        match step {
            SearchStep::More => {
                session.search = Some((sequence, job));
                Ok(None)
            }
            SearchStep::Found(range) => {
                session.browse.accept_match(snapshot, range);
                self.redraw_after_action().await
            }
            other => {
                session.browse.search_status(&other);
                self.redraw_after_action().await
            }
        }
    }

    async fn refresh_cross_workspace_runs(&mut self) {
        if self.signals.remote {
            return;
        }
        if let Ok(Ok(vm)) = tokio::time::timeout(
            Duration::from_millis(500),
            self.endpoint
                .api_json(hyper::Method::GET, "/api/v1/view-model", self.session, None),
        )
        .await
        {
            self.connection.apply_view_model_json(&vm);
        }
    }

    fn workspace_agent_states(
        &self,
        waiting_panes: &[Uuid],
    ) -> std::collections::BTreeMap<Uuid, crate::screen::AgentDisplayState> {
        use crate::screen::AgentDisplayState;
        let rank = |s: AgentDisplayState| -> u8 {
            match s {
                AgentDisplayState::Blocked => 0,
                AgentDisplayState::Working => 1,
                AgentDisplayState::Done => 2,
                AgentDisplayState::Idle => 3,
                AgentDisplayState::Unknown => 4,
            }
        };
        let mut out: std::collections::BTreeMap<Uuid, AgentDisplayState> =
            std::collections::BTreeMap::new();
        for ws in &self.connection.graph_metadata().snapshot().workspaces {
            let mut best: Option<AgentDisplayState> = None;
            for tab in &ws.tabs {
                for pane in &tab.panes {
                    let st = if waiting_panes.contains(&pane.id) {
                        Some(AgentDisplayState::Blocked)
                    } else if self.connection.is_observed_agent(pane.id) {
                        self.connection
                            .agent_display_states()
                            .get(&pane.id)
                            .copied()
                    } else {
                        None
                    };
                    if let Some(s) = st
                        && best.is_none_or(|cur| rank(s) < rank(cur))
                    {
                        best = Some(s);
                    }
                }
            }
            if let Some(b) = best {
                out.insert(ws.id, b);
            }
        }
        out
    }

    fn sidebar_pane_entries(&self) -> Vec<(Uuid, String)> {
        let waiting_panes: std::collections::HashSet<Uuid> = self
            .connection
            .visible_waiting_rows()
            .iter()
            .map(|r| r.target.pane_id)
            .collect();
        let mut entries: Vec<(Uuid, String)> = Vec::new();
        for ws in &self.connection.graph_metadata().snapshot().workspaces {
            let ws_label = if ws.label.trim().is_empty() {
                sodashitsu_domain::default_workspace_label(&ws.cwd)
            } else {
                ws.label.clone()
            };
            for (tab_idx, tab) in ws.tabs.iter().enumerate() {
                let tab_label = if tab.label.trim().is_empty() {
                    (tab_idx + 1).to_string()
                } else {
                    tab.label.clone()
                };
                for pane in &tab.panes {
                    if pane.content.terminal().is_none() {
                        continue;
                    }
                    if !self.connection.is_observed_agent(pane.id)
                        && !waiting_panes.contains(&pane.id)
                    {
                        continue;
                    }
                    let label =
                        if let Some(canonical) = self.connection.agent_display_label(pane.id) {
                            canonical.to_owned()
                        } else if let Some(explicit) = pane
                            .label
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                        {
                            format!("{ws_label} {explicit}")
                        } else {
                            format!("{ws_label} {tab_label}")
                        };
                    entries.push((pane.id, label));
                }
            }
        }
        entries
    }

    async fn execute_context_menu_item(
        &mut self,
        kind: ContextMenuKind,
        idx: usize,
        target_id: Option<Uuid>,
    ) -> Result<Option<Exit>, Error> {
        if let Some(tid) = target_id {
            match kind {
                ContextMenuKind::Tab if tid != self.connection.selection.scope.tab => {
                    self.tab_return = None;
                    self.suspend_for_switch().await?;
                    let endpoint = self.endpoint;
                    let session = self.session;
                    let mut replacement = None;
                    let exit = self
                        .signals
                        .guard(self.terminal, async {
                            replacement = Some(endpoint.connect_tab(tid, session).await);
                            Ok(())
                        })
                        .await?;
                    if exit.is_some() {
                        return Ok(exit);
                    }
                    if let Some(Ok(conn)) = replacement {
                        if let Some(exit) = self.display_tab(conn, true, false).await? {
                            return Ok(Some(exit));
                        }
                    }
                }
                ContextMenuKind::Workspace if tid != self.connection.selection.scope.workspace => {
                    if let Some(exit) = self.switch_to(Destination::Workspace(tid)).await? {
                        return Ok(Some(exit));
                    }
                }
                _ => {}
            }
        }
        match (kind, idx) {
            (ContextMenuKind::Pane, 0) => {
                let pending = self
                    .signals
                    .input
                    .as_ref()
                    .is_some_and(|input| input.reply_by().is_some());
                let action = if let Some(text) = read_os_clipboard_text()
                    && !text.is_empty()
                {
                    Action::Paste(text.into_bytes())
                } else {
                    Action::Clipboard
                };
                let local = self
                    .signals
                    .input
                    .as_mut()
                    .and_then(|input| input.route_batch_action(action));
                if let Some(exit) = self.redraw().await? {
                    return Ok(Some(exit));
                }
                self.resume_input()?;
                return Ok(self.signals.handle_action(local, pending));
            }
            (ContextMenuKind::Pane, 1) => {
                return self
                    .edit_displayed_tab(TabEdit::Split(sodashitsu_domain::Direction::Right))
                    .await;
            }
            (ContextMenuKind::Pane, 2) => {
                return self
                    .edit_displayed_tab(TabEdit::Split(sodashitsu_domain::Direction::Down))
                    .await;
            }
            (ContextMenuKind::Pane, 3) => {
                return self.edit_displayed_tab(TabEdit::Zoom).await;
            }
            (ContextMenuKind::Pane, 4) => {
                self.signals
                    .tab_management_keys
                    .push(TabManagementKey::PaneRename);
                return Ok(None);
            }
            (ContextMenuKind::Pane, 5) => {
                self.signals
                    .tab_management_keys
                    .push(TabManagementKey::PaneClose);
                return Ok(None);
            }
            (ContextMenuKind::Pane, 6) => {
                self.signals
                    .tools_panel_keys
                    .push(ToolsPanelKey::Open(crate::input::ToolsPanelKind::Settings));
                return Ok(None);
            }
            (ContextMenuKind::Pane, _) => {
                let _ = crate::screen::toggle_transparent_bg();
            }
            (ContextMenuKind::Tab, 0) => {
                if self.tab_management_supported() {
                    self.signals
                        .tab_management_keys
                        .push(TabManagementKey::Rename);
                }
                return Ok(None);
            }
            (ContextMenuKind::Tab, 1) => {
                if self.tab_management_supported() {
                    self.signals.tab_management_keys.push(TabManagementKey::Add);
                }
                return Ok(None);
            }
            (ContextMenuKind::Tab, _) => {
                if self.tab_management_supported() {
                    self.signals
                        .tab_management_keys
                        .push(TabManagementKey::Close);
                }
                return Ok(None);
            }
            (ContextMenuKind::Workspace, 0) => {
                if self.tab_management_supported() {
                    self.signals
                        .tab_management_keys
                        .push(TabManagementKey::WorkspaceRename);
                }
                return Ok(None);
            }
            (ContextMenuKind::Workspace, 1) => {
                if self.tab_management_supported() {
                    self.signals.tab_management_keys.push(TabManagementKey::Add);
                }
                return Ok(None);
            }
            (ContextMenuKind::Workspace, 2) => {
                if self.tab_management_supported() {
                    self.signals
                        .tab_management_keys
                        .push(TabManagementKey::WorkspaceAdd);
                }
                return Ok(None);
            }
            (ContextMenuKind::Workspace, 3) => {
                if self.tab_management_supported() {
                    self.signals
                        .tab_management_keys
                        .push(TabManagementKey::WorkspaceOrganize);
                }
                return Ok(None);
            }
            (ContextMenuKind::Workspace, _) => {
                if self.tab_management_supported() {
                    self.signals
                        .tab_management_keys
                        .push(TabManagementKey::WorkspaceClose);
                }
                return Ok(None);
            }
            (ContextMenuKind::Screens, 0) => {
                self.signals.schedule_keys.push(ScheduleKey::Open);
                return Ok(None);
            }
            (ContextMenuKind::Screens, 1) => {
                self.signals.history_key = Some(HistoryKey::Open);
                return Ok(None);
            }
            (ContextMenuKind::Screens, 2) => {
                self.signals.tools_panel_keys.push(ToolsPanelKey::Open(
                    crate::input::ToolsPanelKind::Connections,
                ));
                return Ok(None);
            }
            (ContextMenuKind::Screens, 3) => {
                self.signals
                    .tools_panel_keys
                    .push(ToolsPanelKey::Open(crate::input::ToolsPanelKind::Usage));
                return Ok(None);
            }
            (ContextMenuKind::Screens, 4) => {
                self.signals.tools_panel_keys.push(ToolsPanelKey::Open(
                    crate::input::ToolsPanelKind::Conversation,
                ));
                return Ok(None);
            }
            (ContextMenuKind::Screens, 5) => {
                self.signals.tools_panel_keys.push(ToolsPanelKey::Open(
                    crate::input::ToolsPanelKind::Extensions,
                ));
                return Ok(None);
            }
            (ContextMenuKind::Screens, _) => {
                self.signals
                    .tools_panel_keys
                    .push(ToolsPanelKey::Open(crate::input::ToolsPanelKind::Settings));
                return Ok(None);
            }
        }
        let exit = self.redraw().await?;
        if exit.is_none() {
            self.resume_input()?;
        }
        Ok(exit)
    }

    async fn handle_mouse(
        &mut self,
        mouse: crate::input::scrollback::OuterMouse,
    ) -> Result<Option<Exit>, Error> {
        if self.layout_pending.is_some() {
            return Ok(None);
        }
        use crate::input::scrollback::MouseKind;
        use crate::screen::BodyHit;
        use crate::scrollback::{BrowseCommand, SelectUnit};
        let Some(w) = self.witness.clone() else {
            if mouse.kind == MouseKind::Up {
                self.sidebar_dragging = false;
                self.divider_drag = None;
                self.pane_drag = None;
                self.tab_drag = None;
            }
            return Ok(None);
        };
        if mouse.kind == MouseKind::Down {
            // A fresh mouse-down after an out-of-window release clears any stale drag state.
            self.sidebar_dragging = false;
            self.agents_divider_drag = None;
            self.sidebar_scrollbar_drag = None;
            self.divider_drag = None;
            self.pane_drag = None;
            self.tab_drag = None;
        }
        let has_active_drag = self.sidebar_dragging
            || self.agents_divider_drag.is_some()
            || self.sidebar_scrollbar_drag.is_some()
            || self.divider_drag.is_some()
            || self.pane_drag.is_some()
            || self.tab_drag.is_some();
        if (mouse.epoch != w.epoch || self.owner() != Some(w.owner))
            && !(has_active_drag && matches!(mouse.kind, MouseKind::Move | MouseKind::Up))
        {
            return Ok(None);
        }
        // Context menu hover highlight.
        if let Some(menu) = &mut self.context_menu
            && mouse.kind == MouseKind::Move
            && let Ok(sz) = self.terminal.size()
            && let Some(idx) = crate::screen::context_menu_hit_test(
                sz,
                menu.x,
                menu.y,
                menu.kind.items(),
                mouse.x,
                mouse.y,
            )
            && menu.selected != idx
        {
            menu.selected = idx;
            let exit = self.redraw().await?;
            if exit.is_none() {
                self.resume_input()?;
            }
            return Ok(exit);
        }
        // Floating context menu interaction (click item to run, click outside to dismiss).
        if let Some(menu) = self.context_menu
            && mouse.kind == MouseKind::Down
        {
            self.context_menu = None;
            let hit = self.terminal.size().ok().and_then(|sz| {
                crate::screen::context_menu_hit_test(
                    sz,
                    menu.x,
                    menu.y,
                    menu.kind.items(),
                    mouse.x,
                    mouse.y,
                )
            });
            if let Some(idx) = hit {
                return self
                    .execute_context_menu_item(menu.kind, idx, menu.target_id)
                    .await;
            }
            let exit = self.redraw().await?;
            if exit.is_none() {
                self.resume_input()?;
            }
            return Ok(exit);
        }
        // Right-click opens context menu (Tab on row 0, Workspace in sidebar, Pane in body; Shift bypasses app capture).
        if mouse.kind == MouseKind::Down
            && mouse.button == 2
            && (mouse.y == 0
                || mouse.modifiers.shift
                || (!w.modes.mouse_click && !w.modes.mouse_drag && !w.modes.mouse_motion))
        {
            let mut target_id = None;
            let kind = if mouse.y == 0 {
                if let Ok(sz) = self.terminal.size() {
                    let status = self.heading();
                    let chrome = TabBarChrome {
                        workspace_label: &self.connection.selection.workspace_label,
                        tabs: &self.connection.selection.tabs,
                        active_tab: self.connection.selection.scope.tab,
                        zoomed: self.connection.selection.zoom.is_some(),
                        mode_badge: self.current_mode_badge(),
                        tab_scroll: self.tab_scroll,
                        status: &status,
                    };
                    if let Some(crate::screen::TabBarHit::Tab(tid)) =
                        crate::screen::tab_bar_hit(sz.columns, &chrome, mouse.x)
                    {
                        target_id = Some(tid);
                    }
                }
                ContextMenuKind::Tab
            } else if let Ok(sz) = self.terminal.size()
                && let (Some(sb), _, _) = chrome_regions(sz)
                && mouse.x >= sb.column
                && mouse.x < sb.column + sb.width
                && mouse.y >= sb.row
                && mouse.y < sb.row + sb.height
            {
                let sidebar_panes = self.sidebar_pane_entries();
                let waiting_panes: Vec<Uuid> = self
                    .connection
                    .visible_waiting_rows()
                    .iter()
                    .map(|r| r.target.pane_id)
                    .collect();
                if let Some(crate::screen::SidebarHit::Workspace(ws_id)) =
                    crate::screen::sidebar_hit_test(
                        sb,
                        mouse.x,
                        mouse.y,
                        &self.connection.selection.workspaces,
                        &sidebar_panes,
                        &waiting_panes,
                        self.connection.agent_display_states(),
                    )
                {
                    target_id = Some(ws_id);
                }
                ContextMenuKind::Workspace
            } else {
                if let Some(hit_pane) = self
                    .boxes
                    .iter()
                    .find(|entry| {
                        mouse.x >= entry.area.column
                            && mouse.x < entry.area.column + entry.area.width
                            && mouse.y >= entry.area.row
                            && mouse.y < entry.area.row + entry.area.height
                    })
                    .map(|entry| entry.pane)
                    && self.panes.contains_key(&hit_pane)
                    && self.active != Some(hit_pane)
                {
                    self.active = Some(hit_pane);
                    self.require_pane_choice = false;
                    self.arrangement_stopped_selection = None;
                }
                ContextMenuKind::Pane
            };
            self.context_menu = Some(ContextMenuState {
                kind,
                x: mouse.x,
                y: if mouse.y == 0 { 1 } else { mouse.y },
                selected: 0,
                target_id,
            });
            let exit = self.redraw().await?;
            if exit.is_none() {
                self.resume_input()?;
            }
            return Ok(exit);
        }
        // Active split-divider drag-to-resize (herdr `PaneSplit` / TS `mouse.ts` 50ms throttle).
        if let Some(mut drag) = self.divider_drag {
            let at = match drag.divider.direction {
                sodashitsu_domain::Direction::Right => mouse.x,
                sodashitsu_domain::Direction::Down => mouse.y,
            };
            let origin = match drag.divider.direction {
                sodashitsu_domain::Direction::Right => drag.divider.area.column,
                sodashitsu_domain::Direction::Down => drag.divider.area.row,
            };
            let total = match drag.divider.direction {
                sodashitsu_domain::Direction::Right => drag.divider.area.width,
                sodashitsu_domain::Direction::Down => drag.divider.area.height,
            };
            let gap = usize::from(drag.divider.has_gap);
            let usable = total.saturating_sub(gap);
            if at != drag.start {
                drag.moved = true;
            }
            if drag.moved && usable > 0 {
                let pos = (at as isize - drag.grab - origin as isize).max(1) as f64;
                drag.last_ratio = Some((pos / usable as f64).clamp(0.05, 0.95));
            }
            let done = mouse.kind == MouseKind::Up;
            let should_send = done
                || drag
                    .last_sent
                    .is_none_or(|t| t.elapsed() >= Duration::from_millis(50));
            if should_send && let Some(ratio) = drag.last_ratio {
                drag.last_sent = Some(Instant::now());
                let payload = serde_json::json!({
                    "op": "resize_split",
                    "split_id": drag.divider.split_id,
                    "ratio": ratio,
                });
                let _ = self.endpoint.tui_layout_drag(self.session, &payload).await;
            }
            self.divider_drag = if done { None } else { Some(drag) };
            return Ok(None);
        }
        // Active pane-header drag-to-reposition / swap / cross-tab / cross-workspace (TS `paneName` drag).
        if let Some(mut drag) = self.pane_drag {
            drag.last_x = mouse.x;
            drag.last_y = mouse.y;
            if mouse.x.abs_diff(drag.start_x) > 1 || mouse.y != drag.start_y {
                drag.moved = true;
            }
            if mouse.kind == MouseKind::Up {
                self.pane_drag = None;
                if drag.moved
                    && let Ok(sz) = self.terminal.size()
                {
                    if mouse.y == 0 {
                        let heading = self.heading();
                        crate::screen::set_single_pane_tab(self.boxes.len() <= 1);
                        let chrome = TabBarChrome {
                            workspace_label: &self.connection.selection.workspace_label,
                            tabs: &self.connection.selection.tabs,
                            active_tab: self.connection.selection.scope.tab,
                            zoomed: self.connection.selection.zoom.is_some(),
                            mode_badge: self.current_mode_badge(),
                            tab_scroll: self.tab_scroll,
                            status: &heading,
                        };
                        if let Some(crate::screen::TabBarHit::Tab(target_tab)) =
                            crate::screen::tab_bar_hit(sz.columns, &chrome, mouse.x)
                            && target_tab != self.connection.selection.scope.tab
                        {
                            let payload = serde_json::json!({
                                "op": "move_terminal_pane",
                                "source": drag.pane_id,
                                "workspace_id": self.connection.selection.scope.workspace,
                                "tab_id": target_tab,
                            });
                            if self
                                .endpoint
                                .tui_layout_drag(self.session, &payload)
                                .await
                                .is_ok()
                            {
                                self.tab_return = None;
                                self.suspend_for_switch().await?;
                                let endpoint = self.endpoint;
                                let session = self.session;
                                let mut replacement = None;
                                let exit = self
                                    .signals
                                    .guard(self.terminal, async {
                                        replacement =
                                            Some(endpoint.connect_tab(target_tab, session).await);
                                        Ok(())
                                    })
                                    .await?;
                                if exit.is_some() {
                                    return Ok(exit);
                                }
                                if let Some(Ok(conn)) = replacement {
                                    return self.display_tab(conn, true, false).await;
                                }
                                self.resume_input()?;
                                return Ok(None);
                            }
                        }
                    } else if let (Some(sb), _, _) = chrome_regions(sz)
                        && mouse.x >= sb.column
                        && mouse.x < sb.column + sb.width
                        && mouse.y >= sb.row
                        && mouse.y < sb.row + sb.height
                    {
                        let sidebar_panes = self.sidebar_pane_entries();
                        let waiting_panes: Vec<Uuid> = self
                            .connection
                            .visible_waiting_rows()
                            .iter()
                            .map(|r| r.target.pane_id)
                            .collect();
                        if let Some(crate::screen::SidebarHit::Workspace(ws_id)) =
                            crate::screen::sidebar_hit_test(
                                sb,
                                mouse.x,
                                mouse.y,
                                &self.connection.selection.workspaces,
                                &sidebar_panes,
                                &waiting_panes,
                                self.connection.agent_display_states(),
                            )
                        {
                            let payload = serde_json::json!({
                                "op": "move_terminal_pane",
                                "source": drag.pane_id,
                                "workspace_id": ws_id,
                                "tab_id": serde_json::Value::Null,
                            });
                            if self
                                .endpoint
                                .tui_layout_drag(self.session, &payload)
                                .await
                                .is_ok()
                            {
                                return self.switch_to(Destination::Workspace(ws_id)).await;
                            }
                        }
                    } else if let Some(target_box) = self.boxes.iter().copied().find(|entry| {
                        entry.pane != drag.pane_id
                            && mouse.x >= entry.area.column
                            && mouse.x < entry.area.column + entry.area.width
                            && mouse.y >= entry.area.row
                            && mouse.y < entry.area.row + entry.area.height
                    }) {
                        let zone =
                            crate::tab_layout::drop_zone_at(target_box.area, mouse.x, mouse.y);
                        let payload = match zone {
                            crate::tab_layout::DropZone::Center => serde_json::json!({
                                "op": "swap_panes",
                                "source": drag.pane_id,
                                "target": target_box.pane,
                            }),
                            edge => {
                                let edge_str = match edge {
                                    crate::tab_layout::DropZone::Left => "left",
                                    crate::tab_layout::DropZone::Right => "right",
                                    crate::tab_layout::DropZone::Up => "up",
                                    crate::tab_layout::DropZone::Down => "down",
                                    crate::tab_layout::DropZone::Center => "right",
                                };
                                serde_json::json!({
                                    "op": "move_pane_to_edge",
                                    "source": drag.pane_id,
                                    "target": target_box.pane,
                                    "edge": edge_str,
                                })
                            }
                        };
                        let _ = self.endpoint.tui_layout_drag(self.session, &payload).await;
                    }
                }
                let exit = self.redraw().await?;
                if exit.is_none() {
                    self.resume_input()?;
                }
                return Ok(exit);
            } else {
                self.pane_drag = Some(drag);
                if drag.moved {
                    let exit = self.redraw().await?;
                    if exit.is_none() {
                        self.resume_input()?;
                    }
                    return Ok(exit);
                }
            }
            return Ok(None);
        }
        // Active tab-bar drag-to-reorder (herdr `ClientChromeDrag::Tab` / TS `dropTab`).
        if let Some(mut drag) = self.tab_drag {
            if mouse.x.abs_diff(drag.start_x) > 1 {
                drag.moved = true;
            }
            if mouse.kind == MouseKind::Up {
                self.tab_drag = None;
                if drag.moved
                    && mouse.y == 0
                    && let Ok(sz) = self.terminal.size()
                {
                    let heading = self.heading();
                    crate::screen::set_single_pane_tab(self.boxes.len() <= 1);
                    let chrome = TabBarChrome {
                        workspace_label: &self.connection.selection.workspace_label,
                        tabs: &self.connection.selection.tabs,
                        active_tab: self.connection.selection.scope.tab,
                        zoomed: self.connection.selection.zoom.is_some(),
                        mode_badge: self.current_mode_badge(),
                        tab_scroll: self.tab_scroll,
                        status: &heading,
                    };
                    let before_id = match crate::screen::tab_bar_hit(sz.columns, &chrome, mouse.x) {
                        Some(crate::screen::TabBarHit::Tab(target_tab)) => {
                            if target_tab == drag.tab_id {
                                return Ok(None);
                            }
                            let tabs = &self.connection.selection.tabs;
                            let from_idx = tabs.iter().position(|(id, _)| *id == drag.tab_id);
                            let to_idx = tabs.iter().position(|(id, _)| *id == target_tab);
                            match (from_idx, to_idx) {
                                (Some(f), Some(t)) if t > f => tabs.get(t + 1).map(|(id, _)| *id),
                                _ => Some(target_tab),
                            }
                        }
                        Some(
                            crate::screen::TabBarHit::AddTab | crate::screen::TabBarHit::AddView,
                        ) => None,
                        _ => return Ok(None),
                    };
                    let payload = serde_json::json!({
                        "op": "move_tab",
                        "tab_id": drag.tab_id,
                        "before_id": before_id,
                    });
                    let _ = self.endpoint.tui_layout_drag(self.session, &payload).await;
                }
            } else {
                self.tab_drag = Some(drag);
            }
            return Ok(None);
        }
        // Wheel on tab bar switches previous/next tab (herdr & TS `mouse.ts:801`).
        if mouse.kind == MouseKind::Wheel
            && matches!(mouse.button, 64 | 65)
            && let Ok(sz) = self.terminal.size()
            && let (Some(sb), _, _) = chrome_regions(sz)
            && mouse.x >= sb.column
            && mouse.x < sb.column + sb.width
            && mouse.y >= sb.row
            && mouse.y < sb.row + sb.height
        {
            let delta = if mouse.button == 65 { 3isize } else { -3isize };
            let sidebar_panes = self.sidebar_pane_entries();
            let ws_count = self.connection.selection.workspaces.len();
            let spaces_end =
                crate::screen::spaces_divider_row(sb, ws_count, !sidebar_panes.is_empty());
            let in_agents = (mouse.y - sb.row) >= spaces_end;
            let total = if in_agents {
                sidebar_panes.len()
            } else {
                ws_count
            };
            crate::screen::scroll_sidebar(in_agents, delta, total);
            let exit = self.redraw().await?;
            if exit.is_none() {
                self.resume_input()?;
            }
            return Ok(exit);
        }
        if mouse.kind == MouseKind::Wheel && mouse.y == 0 && matches!(mouse.button, 64 | 65) {
            let tabs = &self.connection.selection.tabs;
            if tabs.len() > 1
                && let Some(cur) = tabs
                    .iter()
                    .position(|(id, _)| *id == self.connection.selection.scope.tab)
            {
                let next_idx = if mouse.button == 65 {
                    (cur + 1) % tabs.len()
                } else {
                    (cur + tabs.len() - 1) % tabs.len()
                };
                let target_tab = tabs[next_idx].0;
                self.tab_return = None;
                self.suspend_for_switch().await?;
                let endpoint = self.endpoint;
                let session = self.session;
                let mut replacement = None;
                let exit = self
                    .signals
                    .guard(self.terminal, async {
                        replacement = Some(endpoint.connect_tab(target_tab, session).await);
                        Ok(())
                    })
                    .await?;
                if exit.is_some() {
                    return Ok(exit);
                }
                if let Some(Ok(conn)) = replacement {
                    return self.display_tab(conn, true, false).await;
                }
                self.resume_input()?;
            }
            return Ok(None);
        }
        // Left-click handling for top tab bar, sidebar (collapse, workspace switch, tab switch),
        // Sidebar right-border drag to resize sidebar width (TS `sidebar.ts` parity).
        if mouse.kind == MouseKind::Up
            && let Some((_start_y, moved)) = self.agents_divider_drag.take()
        {
            if moved {
                if let Ok(sz) = self.terminal.size()
                    && let (Some(sb), _, _) = chrome_regions(sz)
                {
                    let spaces_start =
                        sb.row + crate::screen::switcher_rows(sb.width.saturating_sub(1)) + 1;
                    let rows = mouse.y.saturating_sub(spaces_start).max(1);
                    crate::screen::set_spaces_rows_persist(rows);
                }
            } else {
                let _ = crate::screen::toggle_agents_collapsed();
                let exit = self.redraw().await?;
                if exit.is_none() {
                    self.resume_input()?;
                }
                return Ok(exit);
            }
            return Ok(None);
        }
        if mouse.kind == MouseKind::Move
            && let Some((start_y, moved)) = self.agents_divider_drag
        {
            if !moved && mouse.y == start_y {
                return Ok(None);
            }
            self.agents_divider_drag = Some((start_y, true));
            if !crate::screen::spaces_collapsed()
                && !crate::screen::agents_collapsed()
                && let Ok(sz) = self.terminal.size()
                && let (Some(sb), _, _) = chrome_regions(sz)
            {
                let spaces_start =
                    sb.row + crate::screen::switcher_rows(sb.width.saturating_sub(1)) + 1;
                let rows = mouse.y.saturating_sub(spaces_start).max(1);
                crate::screen::set_spaces_rows(rows);
                let exit = self.redraw().await?;
                if exit.is_none() {
                    self.resume_input()?;
                }
                return Ok(exit);
            }
            return Ok(None);
        }
        if mouse.kind == MouseKind::Up && self.sidebar_scrollbar_drag.is_some() {
            self.sidebar_scrollbar_drag = None;
            return Ok(None);
        }
        if mouse.kind == MouseKind::Move
            && let Some((agents, track_start_y, visible, total)) = self.sidebar_scrollbar_drag
        {
            let rel = mouse
                .y
                .saturating_sub(track_start_y)
                .min(visible.saturating_sub(1));
            let max_scroll = total.saturating_sub(visible);
            let denom = visible.saturating_sub(1).max(1);
            let offset = (rel * max_scroll + denom / 2) / denom;
            crate::screen::set_sidebar_scroll(agents, offset, total, visible);
            let exit = self.redraw().await?;
            if exit.is_none() {
                self.resume_input()?;
            }
            return Ok(exit);
        }
        if mouse.kind == MouseKind::Up && self.sidebar_dragging {
            self.sidebar_dragging = false;
            crate::screen::set_sidebar_width(crate::screen::sidebar_width());
            self.sync_pty_sizes_to_tui().await;
            return Ok(None);
        }
        if mouse.kind == MouseKind::Move && self.sidebar_dragging {
            let next_w = (mouse.x + 1).clamp(14, 48);
            if next_w != crate::screen::sidebar_width() {
                crate::screen::set_sidebar_width_preview(next_w);
                let exit = self.redraw().await?;
                if exit.is_none() {
                    self.resume_input()?;
                }
                return Ok(exit);
            }
            return Ok(None);
        }
        // pane header action buttons ([⋮][+][│][─][□][×]), and pane focus.
        if mouse.kind == MouseKind::Down && mouse.button == 0 {
            if let Ok(sz) = self.terminal.size()
                && let (_, _, Some(fr)) = chrome_regions(sz)
                && mouse.y == fr
                && mouse.x <= 3
            {
                self.signals
                    .tools_panel_keys
                    .push(ToolsPanelKey::Open(crate::input::ToolsPanelKind::Settings));
                return Ok(None);
            }
            if mouse.y == 0
                && let Ok(sz) = self.terminal.size()
            {
                let heading = self.heading();
                crate::screen::set_single_pane_tab(self.boxes.len() <= 1);
                let chrome = TabBarChrome {
                    workspace_label: &self.connection.selection.workspace_label,
                    tabs: &self.connection.selection.tabs,
                    active_tab: self.connection.selection.scope.tab,
                    zoomed: self.connection.selection.zoom.is_some(),
                    mode_badge: self.current_mode_badge(),
                    tab_scroll: self.tab_scroll,
                    status: &heading,
                };
                match crate::screen::tab_bar_hit(sz.columns, &chrome, mouse.x) {
                    Some(crate::screen::TabBarHit::Tab(target_tab)) => {
                        if target_tab != self.connection.selection.scope.tab {
                            self.tab_return = None;
                            self.suspend_for_switch().await?;
                            let endpoint = self.endpoint;
                            let session = self.session;
                            let mut replacement = None;
                            let exit = self
                                .signals
                                .guard(self.terminal, async {
                                    replacement =
                                        Some(endpoint.connect_tab(target_tab, session).await);
                                    Ok(())
                                })
                                .await?;
                            if exit.is_some() {
                                return Ok(exit);
                            }
                            if let Some(Ok(conn)) = replacement {
                                let exit = self.display_tab(conn, true, false).await?;
                                if exit.is_none() {
                                    self.tab_drag = Some(TabDrag {
                                        tab_id: target_tab,
                                        start_x: mouse.x,
                                        moved: false,
                                    });
                                }
                                return Ok(exit);
                            }
                            self.resume_input()?;
                        } else {
                            self.tab_drag = Some(TabDrag {
                                tab_id: target_tab,
                                start_x: mouse.x,
                                moved: false,
                            });
                        }
                        return Ok(None);
                    }
                    Some(crate::screen::TabBarHit::Switch) => {
                        self.signals
                            .tools_panel_keys
                            .push(ToolsPanelKey::Open(crate::input::ToolsPanelKind::Goto));
                        return Ok(None);
                    }
                    Some(crate::screen::TabBarHit::AddTab) => {
                        if self.tab_management_supported() {
                            self.signals.tab_management_keys.push(TabManagementKey::Add);
                        }
                        return Ok(None);
                    }
                    Some(crate::screen::TabBarHit::AddView) => {
                        self.signals.tools_panel_keys.push(ToolsPanelKey::Open(
                            crate::input::ToolsPanelKind::Extensions,
                        ));
                        return Ok(None);
                    }
                    Some(crate::screen::TabBarHit::ScrollLeft) => {
                        self.tab_scroll = self.tab_scroll.saturating_sub(1);
                        let exit = self.redraw().await?;
                        if exit.is_none() {
                            self.resume_input()?;
                        }
                        return Ok(exit);
                    }
                    Some(crate::screen::TabBarHit::ScrollRight) => {
                        if self.tab_scroll + 1 < self.connection.selection.tabs.len() {
                            self.tab_scroll += 1;
                            let exit = self.redraw().await?;
                            if exit.is_none() {
                                self.resume_input()?;
                            }
                            return Ok(exit);
                        }
                        return Ok(None);
                    }
                    Some(crate::screen::TabBarHit::ExpandSidebar) => {
                        let _ = crate::screen::toggle_sidebar();
                        let exit = self.redraw().await?;
                        if exit.is_none() {
                            self.resume_input()?;
                        }
                        return Ok(exit);
                    }
                    _ => {}
                }
            }
            if let Ok(sz) = self.terminal.size()
                && let (Some(sb), _, _) = chrome_regions(sz)
                && mouse.x >= sb.column
                && mouse.x < sb.column + sb.width
                && mouse.y >= sb.row
                && mouse.y < sb.row + sb.height
            {
                let sidebar_panes = self.sidebar_pane_entries();
                let waiting_panes: Vec<Uuid> = self
                    .connection
                    .visible_waiting_rows()
                    .iter()
                    .map(|r| r.target.pane_id)
                    .collect();
                match crate::screen::sidebar_hit_test(
                    sb,
                    mouse.x,
                    mouse.y,
                    &self.connection.selection.workspaces,
                    &sidebar_panes,
                    &waiting_panes,
                    self.connection.agent_display_states(),
                ) {
                    Some(crate::screen::SidebarHit::Collapse) => {
                        let _ = crate::screen::toggle_sidebar();
                        let exit = self.redraw().await?;
                        if exit.is_none() {
                            self.resume_input()?;
                            self.sync_pty_sizes_to_tui().await;
                        }
                        return Ok(exit);
                    }
                    Some(crate::screen::SidebarHit::ScreenGraph) => {
                        if self.signals.remote {
                            if let Some(input) = self.signals.input.as_mut() {
                                input.set_priority_notice(Some(Cow::Borrowed(
                                    "Graph unavailable on remote machine",
                                )));
                            }
                            return Ok(None);
                        }
                        if let Some(input) = self.signals.input.as_mut() {
                            input.suspend_input();
                        }
                        self.signals.graph_keys.push(GraphKey::Open);
                        return Ok(None);
                    }
                    Some(crate::screen::SidebarHit::ScreenMonitor) => {
                        if let Some(input) = self.signals.input.as_mut() {
                            input.suspend_input();
                        }
                        self.signals
                            .tools_panel_keys
                            .push(ToolsPanelKey::Open(crate::input::ToolsPanelKind::Usage));
                        return Ok(None);
                    }
                    Some(crate::screen::SidebarHit::ScreenSchedule) => {
                        self.context_menu = Some(ContextMenuState {
                            kind: ContextMenuKind::Screens,
                            x: mouse.x,
                            y: mouse.y + 1,
                            selected: 0,
                            target_id: None,
                        });
                        let exit = self.redraw().await?;
                        if exit.is_none() {
                            self.resume_input()?;
                        }
                        return Ok(exit);
                    }
                    Some(crate::screen::SidebarHit::Settings) => {
                        if let Some(input) = self.signals.input.as_mut() {
                            input.suspend_input();
                        }
                        self.signals
                            .tools_panel_keys
                            .push(ToolsPanelKey::Open(crate::input::ToolsPanelKind::Settings));
                        return Ok(None);
                    }
                    Some(crate::screen::SidebarHit::Notifications) => {
                        if let Some(input) = self.signals.input.as_mut() {
                            input.suspend_input();
                        }
                        self.signals.tools_panel_keys.push(ToolsPanelKey::Open(
                            crate::input::ToolsPanelKind::Notifications,
                        ));
                        return Ok(None);
                    }
                    Some(crate::screen::SidebarHit::NewWorkspace) => {
                        if self.tab_management_supported() {
                            self.signals
                                .tab_management_keys
                                .push(TabManagementKey::WorkspaceAdd);
                        }
                        return Ok(None);
                    }
                    Some(crate::screen::SidebarHit::ToggleSpaces) => {
                        let _ = crate::screen::toggle_spaces_collapsed();
                        let exit = self.redraw().await?;
                        if exit.is_none() {
                            self.resume_input()?;
                        }
                        return Ok(exit);
                    }
                    Some(crate::screen::SidebarHit::ToggleSpacesSort) => {
                        let _ = crate::screen::toggle_workspace_sort();
                        let exit = self.redraw().await?;
                        if exit.is_none() {
                            self.resume_input()?;
                        }
                        return Ok(exit);
                    }
                    Some(crate::screen::SidebarHit::ToggleAgents) => {
                        let _ = crate::screen::toggle_agents_collapsed();
                        let exit = self.redraw().await?;
                        if exit.is_none() {
                            self.resume_input()?;
                        }
                        return Ok(exit);
                    }
                    Some(crate::screen::SidebarHit::ToggleAgentsSort) => {
                        let _ = crate::screen::toggle_agent_sort();
                        let exit = self.redraw().await?;
                        if exit.is_none() {
                            self.resume_input()?;
                        }
                        return Ok(exit);
                    }
                    Some(crate::screen::SidebarHit::AgentsDivider) => {
                        self.agents_divider_drag = Some((mouse.y, false));
                        return Ok(None);
                    }
                    Some(crate::screen::SidebarHit::Scrollbar {
                        agents,
                        row,
                        visible,
                        total,
                    }) => {
                        let max_scroll = total.saturating_sub(visible);
                        let denom = visible.saturating_sub(1).max(1);
                        let offset = (row * max_scroll + denom / 2) / denom;
                        crate::screen::set_sidebar_scroll(agents, offset, total, visible);
                        let track_start_y = mouse.y.saturating_sub(row);
                        self.sidebar_scrollbar_drag = Some((agents, track_start_y, visible, total));
                        let exit = self.redraw().await?;
                        if exit.is_none() {
                            self.resume_input()?;
                        }
                        return Ok(exit);
                    }
                    Some(crate::screen::SidebarHit::ResizeBorder) => {
                        let now = Instant::now();
                        let dbl = self
                            .last_sidebar_border_click
                            .is_some_and(|t| now.duration_since(t) <= Duration::from_millis(350));
                        self.last_sidebar_border_click = Some(now);
                        if dbl {
                            crate::screen::set_sidebar_width(crate::tab_layout::SIDEBAR_WIDTH);
                            let exit = self.redraw().await?;
                            if exit.is_none() {
                                self.resume_input()?;
                                self.sync_pty_sizes_to_tui().await;
                            }
                            return Ok(exit);
                        }
                        self.sidebar_dragging = true;
                        return Ok(None);
                    }
                    Some(crate::screen::SidebarHit::Workspace(ws_id)) => {
                        if ws_id != self.connection.selection.scope.workspace {
                            return self.switch_to(Destination::Workspace(ws_id)).await;
                        }
                        return Ok(None);
                    }
                    Some(crate::screen::SidebarHit::AgentPane(pane_id)) => {
                        if self.panes.contains_key(&pane_id) {
                            if self.active != Some(pane_id) {
                                self.active = Some(pane_id);
                                self.require_pane_choice = false;
                                self.arrangement_stopped_selection = None;
                                let exit = self.redraw().await?;
                                if exit.is_none() {
                                    self.resume_input()?;
                                }
                                return Ok(exit);
                            }
                            return Ok(None);
                        }
                        if let Some(target_tab) = self
                            .connection
                            .graph_metadata()
                            .snapshot()
                            .workspaces
                            .iter()
                            .find_map(|ws| {
                                ws.tabs.iter().find_map(|t| {
                                    t.panes.iter().any(|p| p.id == pane_id).then_some(t.id)
                                })
                            })
                        {
                            self.tab_return = None;
                            self.suspend_for_switch().await?;
                            let endpoint = self.endpoint;
                            let session = self.session;
                            let mut replacement = None;
                            let exit = self
                                .signals
                                .guard(self.terminal, async {
                                    replacement =
                                        Some(endpoint.connect_tab(target_tab, session).await);
                                    Ok(())
                                })
                                .await?;
                            if exit.is_some() {
                                return Ok(exit);
                            }
                            if let Some(Ok(mut conn)) = replacement {
                                if conn.selection.is_terminal(pane_id) {
                                    conn.initial_focus = pane_id;
                                }
                                return self.display_tab(conn, true, false).await;
                            }
                            self.resume_input()?;
                            return Ok(None);
                        }
                        if let Some(target_ws) = self
                            .connection
                            .visible_waiting_rows()
                            .iter()
                            .find(|r| r.target.pane_id == pane_id)
                            .map(|r| r.target.workspace_id)
                        {
                            return self.switch_to(Destination::Workspace(target_ws)).await;
                        }
                        return Ok(None);
                    }
                    Some(crate::screen::SidebarHit::ScreenTerminal) | None => {
                        return Ok(None);
                    }
                }
            }
            // Check scrollbar rail BEFORE split-divider grab so borderless rail clicks aren't stolen.
            let hit_on_rail =
                matches!(w.geometry.hit(mouse.x, mouse.y), Some(BodyHit::Rail { .. }));
            // Check split-divider grab before pane body/frame (herdr `PaneSplit` / TS `dividerAt`).
            if !hit_on_rail && let Ok(sz) = self.terminal.size() {
                let (_, main_area, _) = chrome_regions(sz);
                let divs = crate::tab_layout::dividers_in(
                    &self.connection.selection.layout,
                    self.connection.selection.zoom,
                    main_area,
                );
                if let Some(div) = crate::tab_layout::divider_at(&divs, mouse.x, mouse.y) {
                    let start = match div.direction {
                        sodashitsu_domain::Direction::Right => mouse.x,
                        sodashitsu_domain::Direction::Down => mouse.y,
                    };
                    let edge = match div.direction {
                        sodashitsu_domain::Direction::Right => div.x,
                        sodashitsu_domain::Direction::Down => div.y,
                    };
                    self.divider_drag = Some(DividerDrag {
                        divider: div,
                        grab: start as isize - edge as isize,
                        start,
                        moved: false,
                        last_ratio: None,
                        last_sent: None,
                    });
                    return Ok(None);
                }
            }
            if let Some(hit_box) = self.boxes.iter().copied().find(|entry| {
                mouse.x >= entry.area.column
                    && mouse.x < entry.area.column + entry.area.width
                    && mouse.y >= entry.area.row
                    && mouse.y < entry.area.row + entry.area.height
            }) && self.panes.contains_key(&hit_box.pane)
            {
                let focus_changed = Some(hit_box.pane) != self.active;
                if focus_changed {
                    self.active = Some(hit_box.pane);
                    self.require_pane_choice = false;
                    self.arrangement_stopped_selection = None;
                }
                // Check pane top header button clicks using exact shared `pane_header_buttons()` layout.
                if mouse.y == hit_box.area.row {
                    let zoomed = self.connection.selection.zoom.is_some();
                    let meta = self.connection.pane_agent_meta(hit_box.pane).cloned();
                    let has_agent = meta.is_some()
                        || self
                            .connection
                            .agent_display_states()
                            .contains_key(&hit_box.pane);
                    let buttons = crate::screen::pane_header_buttons(
                        hit_box.area,
                        has_agent,
                        zoomed,
                        meta.as_ref().map(|m| m.kind.as_str()),
                        meta.as_ref().is_some_and(|m| m.session_id.is_some()),
                    );
                    if let Some(btn) = buttons
                        .into_iter()
                        .find(|b| mouse.x >= b.x && mouse.x < b.x + b.w)
                    {
                        use crate::screen::PaneHeaderButton;
                        match btn.action {
                            PaneHeaderButton::Close => {
                                self.signals
                                    .tab_management_keys
                                    .push(TabManagementKey::PaneClose);
                                return Ok(None);
                            }
                            PaneHeaderButton::Zoom => {
                                return self.edit_displayed_tab(TabEdit::Zoom).await;
                            }
                            PaneHeaderButton::SplitDown => {
                                return self
                                    .edit_displayed_tab(TabEdit::Split(
                                        sodashitsu_domain::Direction::Down,
                                    ))
                                    .await;
                            }
                            PaneHeaderButton::SplitRight => {
                                return self
                                    .edit_displayed_tab(TabEdit::Split(
                                        sodashitsu_domain::Direction::Right,
                                    ))
                                    .await;
                            }
                            PaneHeaderButton::AddView => {
                                if self.tab_management_supported() {
                                    self.signals.tab_management_keys.push(TabManagementKey::Add);
                                }
                                return Ok(None);
                            }
                            PaneHeaderButton::Menu | PaneHeaderButton::AgentMore => {
                                self.context_menu = Some(ContextMenuState {
                                    kind: ContextMenuKind::Pane,
                                    x: mouse.x,
                                    y: mouse.y + 1,
                                    selected: 0,
                                    target_id: None,
                                });
                                let exit = self.redraw().await?;
                                if exit.is_none() {
                                    self.resume_input()?;
                                }
                                return Ok(exit);
                            }
                            PaneHeaderButton::Info
                            | PaneHeaderButton::Messages
                            | PaneHeaderButton::Summary
                            | PaneHeaderButton::Notes
                            | PaneHeaderButton::Todos => {
                                self.signals.tools_panel_keys.push(ToolsPanelKey::Open(
                                    crate::input::ToolsPanelKind::Conversation,
                                ));
                                return Ok(None);
                            }
                            PaneHeaderButton::Usage => {
                                self.signals.tools_panel_keys.push(ToolsPanelKey::Open(
                                    crate::input::ToolsPanelKind::Usage,
                                ));
                                return Ok(None);
                            }
                            PaneHeaderButton::Compact => {
                                if let Some(pane) = self.panes.get(&hit_box.pane) {
                                    let target = pane.target;
                                    self.send_bytes(target, b"/compact\r").await?;
                                }
                                return Ok(None);
                            }
                            PaneHeaderButton::Permissions => {
                                if let Some(pane) = self.panes.get(&hit_box.pane) {
                                    let target = pane.target;
                                    let kind =
                                        meta.as_ref().map(|m| m.kind.as_str()).unwrap_or("");
                                    if kind == "claude" {
                                        self.send_bytes(target, b"\x1b[Z").await?;
                                    } else {
                                        self.send_bytes(target, b"/permissions\r").await?;
                                    }
                                }
                                return Ok(None);
                            }
                            PaneHeaderButton::Fork => {
                                self.signals.fork_key = Some(ForkKey::Open);
                                return Ok(None);
                            }
                        }
                    }
                    // Dragging non-button portion of pane top border initiates pane-header DnD.
                    self.pane_drag = Some(PaneDrag {
                        pane_id: hit_box.pane,
                        start_x: mouse.x,
                        start_y: mouse.y,
                        last_x: mouse.x,
                        last_y: mouse.y,
                        moved: false,
                    });
                    if focus_changed {
                        let exit = self.redraw().await?;
                        if exit.is_none() {
                            self.resume_input()?;
                        }
                        return Ok(exit);
                    }
                    return Ok(None);
                }
                if focus_changed {
                    let exit = self.redraw().await?;
                    if exit.is_none() {
                        self.resume_input()?;
                    }
                    return Ok(exit);
                }
            }
        }
        if mouse.kind == MouseKind::Up
            && let BrowsePhase::Open(session) = &mut self.browse
        {
            session.rail_grab = None;
            session.rail_binding = None;
        }
        // A rail grab owns the gesture until release, even when the pointer
        // leaves either side of the rail. Never turn a body drag into a rail drag.
        if mouse.kind == MouseKind::Move
            && let BrowsePhase::Open(session) = &mut self.browse
        {
            let matches_binding = session.rail_binding.is_some_and(|(rail, total)| {
                w.geometry.rail == Some(rail)
                    && self
                        .panes
                        .get(&session.owner.target.pane_id)
                        .and_then(|p| p.projection.current())
                        .is_some_and(|snapshot| snapshot.buffer().lines.len() == total)
            });
            if session.rail_grab.is_some() && !matches_binding {
                session.rail_grab = None;
                session.rail_binding = None;
            }
        }
        let rail_drag = if mouse.kind == MouseKind::Move && mouse.button == 0 {
            if let BrowsePhase::Open(session) = &self.browse {
                session
                    .rail_grab
                    .zip(session.rail_binding)
                    .and_then(|(_, (rail, total))| {
                        let current = self
                            .panes
                            .get(&session.owner.target.pane_id)?
                            .projection
                            .current()?;
                        (w.geometry.rail == Some(rail)
                            && current.buffer().lines.len() == total
                            && rail.height != 0)
                            .then(|| BodyHit::Rail {
                                row: mouse.y.saturating_sub(rail.row).min(rail.height - 1),
                            })
                    })
            } else {
                None
            }
        } else {
            None
        };
        let (w, hit) = if let Some(hit) = rail_drag.or_else(|| w.geometry.hit(mouse.x, mouse.y)) {
            (w, hit)
        } else {
            // Wheel over an unfocused split pane focuses it and immediately applies the scroll.
            if mouse.kind == MouseKind::Wheel
                && matches!(mouse.button, 64 | 65)
                && let Some(hit_box) = self.boxes.iter().copied().find(|entry| {
                    mouse.x >= entry.area.column
                        && mouse.x < entry.area.column + entry.area.width
                        && mouse.y >= entry.area.row
                        && mouse.y < entry.area.row + entry.area.height
                })
                && self.panes.contains_key(&hit_box.pane)
                && Some(hit_box.pane) != self.active
            {
                self.active = Some(hit_box.pane);
                self.require_pane_choice = false;
                self.arrangement_stopped_selection = None;
                if let Some(exit) = self.redraw().await? {
                    return Ok(Some(exit));
                }
                self.resume_input()?;
                if let Some(new_w) = self.witness.clone()
                    && let Some(new_hit) = new_w.geometry.hit(mouse.x, mouse.y)
                {
                    (new_w, new_hit)
                } else {
                    return Ok(None);
                }
            } else {
                if mouse.kind == MouseKind::Up
                    && let BrowsePhase::Open(session) = &mut self.browse
                {
                    session.anchor = None;
                    session.select_unit = SelectUnit::Character;
                    session.transient_click = false;
                }
                return Ok(None);
            }
        };
        if matches!(&self.browse, BrowsePhase::Open(session) if session.browse.search_editing()) {
            return Ok(None);
        }
        // Intercept Ctrl+LeftClick BEFORE app mouse-capture forwarding (herdr & TS mouse.ts parity).
        if mouse.modifiers.ctrl
            && mouse.kind == MouseKind::Down
            && mouse.button == 0
            && let BodyHit::Body { row, col } = hit
            && let Some(snapshot) = self
                .panes
                .get(&w.owner.target.pane_id)
                .and_then(|p| p.projection.current())
            && let Some(key) = snapshot.buffer().lines.get(row)
            && let Some(line_row) = snapshot.row(key)
        {
            // 1. Check OSC 8 hyperlink span at clicked column first.
            let mut found_url: Option<String> = line_row
                .styles
                .iter()
                .rev()
                .find(|s| s.column <= col)
                .and_then(|s| s.hyperlink.as_deref())
                .filter(|uri| uri.starts_with("https://") || uri.starts_with("http://"))
                .map(str::to_owned);
            // 2. Otherwise join soft-wrapped logical line and scan for http(s):// URL at cursor.
            if found_url.is_none() {
                let lines = &snapshot.buffer().lines;
                let mut start_row = row;
                while start_row > 0
                    && snapshot
                        .row(&lines[start_row - 1])
                        .is_some_and(|r| r.wrapped())
                {
                    start_row -= 1;
                }
                let mut end_row = row;
                while end_row + 1 < lines.len()
                    && snapshot.row(&lines[end_row]).is_some_and(|r| r.wrapped())
                {
                    end_row += 1;
                }
                let mut text = String::new();
                let mut target_idx = 0usize;
                for r_idx in start_row..=end_row {
                    if let Some(lr) = snapshot.row(&lines[r_idx]) {
                        let mut char_col = 0usize;
                        for (w_cell, s) in lr.columns() {
                            if w_cell == 0 {
                                continue;
                            }
                            if r_idx == row && char_col <= col {
                                target_idx = text.len();
                            }
                            text.push_str(s);
                            char_col += w_cell as usize;
                        }
                    }
                }
                for scheme in ["https://", "http://"] {
                    let mut search_from = 0usize;
                    while let Some(rel) = text[search_from..].find(scheme) {
                        let start = search_from + rel;
                        let end = text[start..]
                            .find(|c: char| {
                                c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '`')
                            })
                            .map_or(text.len(), |d| start + d);
                        let url = text[start..end].trim_end_matches(|c: char| {
                            matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']')
                        });
                        if target_idx >= start && target_idx < start + url.len() {
                            found_url = Some(url.to_owned());
                            break;
                        }
                        search_from = end;
                    }
                    if found_url.is_some() {
                        break;
                    }
                }
            }
            if let Some(url) = found_url {
                let opener = if cfg!(target_os = "macos") {
                    "open"
                } else {
                    "xdg-open"
                };
                let _ = std::process::Command::new(opener)
                    .arg(&url)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
                return Ok(None);
            }
        }
        let mut opened_transiently = false;
        if matches!(self.browse, BrowsePhase::Off) {
            let app = w.modes.mouse_click || w.modes.mouse_drag || w.modes.mouse_motion;
            let alternate_wheel = w.owner.buffer == crate::scrollback::BufferKind::Alternate
                && mouse.kind == MouseKind::Wheel
                && matches!(mouse.button, 64 | 65);
            if (app || alternate_wheel)
                && !mouse.modifiers.shift
                && let BodyHit::Body { row, col } = hit
            {
                if app {
                    match mouse.kind {
                        MouseKind::Down => {
                            self.forward_gesture = Some(ForwardGesture {
                                owner: w.owner,
                                geometry: w.geometry,
                                modes: w.modes.clone(),
                                button: mouse.button,
                                sent: false,
                            })
                        }
                        MouseKind::Move if mouse.button == 3 && w.modes.mouse_motion => {}
                        MouseKind::Move | MouseKind::Up => {
                            let valid = self.forward_gesture.as_ref().is_some_and(|g| {
                                g.owner == w.owner
                                    && g.geometry == w.geometry
                                    && g.modes == w.modes
                                    && g.button == mouse.button
                            });
                            if !valid {
                                self.forward_gesture = None;
                                return Ok(None);
                            }
                            if mouse.kind == MouseKind::Up {
                                self.forward_gesture = None;
                            }
                        }
                        MouseKind::Wheel => {}
                    }
                }
                let Some(snapshot) = self
                    .panes
                    .get(&w.owner.target.pane_id)
                    .and_then(|p| p.projection.current())
                else {
                    return Ok(None);
                };
                let Some(row) = row.checked_sub(snapshot.buffer().history) else {
                    return Ok(None);
                };
                if let Some(input) = self.signals.input.as_mut() {
                    input.enqueue_mouse(PaneMouse {
                        owner: w.owner,
                        stamp: w.stamp,
                        epoch: w.epoch,
                        event: mouse,
                        col,
                        row,
                        modes: w.modes,
                        expires: Instant::now() + Duration::from_millis(50),
                    });
                }
                return Ok(None);
            }
            if !(mouse.kind == MouseKind::Wheel && mouse.button == 64
                || mouse.kind == MouseKind::Down && mouse.button == 0)
            {
                return Ok(None);
            }
            self.cancel_clipboard_for_browse().await;
            if !self.open_browse()? {
                return Ok(None);
            }
            if mouse.kind == MouseKind::Wheel
                && let BrowsePhase::Open(session) = &mut self.browse
            {
                session.wheel_view = true;
            }
            opened_transiently = true;
        }
        match (hit, mouse.kind) {
            (BodyHit::Body { row, col }, MouseKind::Down) if mouse.button == 0 => {
                let Some(snapshot) = self
                    .panes
                    .get(&w.owner.target.pane_id)
                    .and_then(|p| p.projection.current())
                else {
                    return Ok(None);
                };
                let Some(key) = snapshot.buffer().lines.get(row).cloned() else {
                    return Ok(None);
                };
                let position = crate::scrollback::CellPos { row: key, col };
                let now = Instant::now();
                let pane_id = w.owner.target.pane_id;
                let click_count = match &self.last_click {
                    Some((prev_pane, prev_pos, prev_time, prev_count))
                        if *prev_pane == pane_id
                            && *prev_pos == position
                            && now.duration_since(*prev_time) <= Duration::from_millis(350) =>
                    {
                        (*prev_count % 3) + 1
                    }
                    _ => 1,
                };
                self.last_click = Some((pane_id, position.clone(), now, click_count));
                let unit = match click_count {
                    2 => SelectUnit::Word,
                    3 => SelectUnit::Line,
                    _ => SelectUnit::Character,
                };
                if let BrowsePhase::Open(session) = &mut self.browse {
                    session.anchor = Some(position);
                    session.gesture_columns = snapshot.header.cols;
                    session.select_unit = unit;
                    session.transient_click = opened_transiently;
                    session.rail_grab = None;
                    session.rail_binding = None;
                }
                if unit != SelectUnit::Character {
                    return self
                        .apply_browse_command(BrowseCommand::SelectRange {
                            from: (row, col),
                            to: (row, col),
                            unit,
                        })
                        .await;
                }
                self.redraw_after_action().await
            }
            (BodyHit::Body { row, col }, MouseKind::Move | MouseKind::Up) => {
                if mouse.kind == MouseKind::Move && mouse.button != 0 {
                    return Ok(None);
                }
                let (anchor, unit, transient_click) = match &self.browse {
                    BrowsePhase::Open(session) => (
                        session.anchor.as_ref().and_then(|anchor| {
                            let snapshot = self
                                .panes
                                .get(&session.owner.target.pane_id)?
                                .projection
                                .current()?;
                            let row = snapshot
                                .buffer()
                                .lines
                                .iter()
                                .position(|key| *key == anchor.row)?;
                            Some((row, anchor.col))
                        }),
                        session.select_unit,
                        session.transient_click,
                    ),
                    _ => (None, SelectUnit::Character, false),
                };
                if mouse.kind == MouseKind::Up
                    && let BrowsePhase::Open(session) = &mut self.browse
                {
                    session.anchor = None;
                    session.transient_click = false;
                }
                if let Some(from) = anchor {
                    if from != (row, col) {
                        let exit = self
                            .apply_browse_command(BrowseCommand::SelectRange {
                                from,
                                to: (row, col),
                                unit,
                            })
                            .await?;
                        if exit.is_some() {
                            return Ok(exit);
                        }
                        if mouse.kind == MouseKind::Up && crate::screen::copy_on_select_enabled() {
                            return self.apply_browse_command(BrowseCommand::Confirm).await;
                        }
                        return Ok(None);
                    } else if mouse.kind == MouseKind::Up
                        && unit != SelectUnit::Character
                        && crate::screen::copy_on_select_enabled()
                    {
                        return self.apply_browse_command(BrowseCommand::Confirm).await;
                    } else if mouse.kind == MouseKind::Up
                        && transient_click
                        && unit == SelectUnit::Character
                    {
                        // Single click without drag exits only transient browse opened by this click.
                        return self.apply_browse_command(BrowseCommand::Cancel).await;
                    }
                }
                Ok(None)
            }
            (_, MouseKind::Wheel) if matches!(mouse.button, 64 | 65) => {
                let top = if mouse.button == 64 {
                    w.geometry.first_row.saturating_sub(3)
                } else {
                    w.geometry.first_row.saturating_add(3)
                };
                let at_bottom = mouse.button == 65
                    && self
                        .panes
                        .get(&w.owner.target.pane_id)
                        .and_then(|p| p.projection.current())
                        .is_some_and(|snapshot| {
                            top >= snapshot
                                .buffer()
                                .lines
                                .len()
                                .saturating_sub(w.geometry.body.height)
                        });
                if at_bottom
                    && matches!(&self.browse, BrowsePhase::Open(session) if session.wheel_view)
                {
                    return self.leave_browse(None).await;
                }
                self.apply_browse_command(BrowseCommand::ScrollTo { top })
                    .await
            }
            (BodyHit::Rail { row }, MouseKind::Down | MouseKind::Move) if mouse.button == 0 => {
                let Some(snapshot) = self
                    .panes
                    .get(&w.owner.target.pane_id)
                    .and_then(|p| p.projection.current())
                else {
                    return Ok(None);
                };
                let max = snapshot
                    .buffer()
                    .lines
                    .len()
                    .saturating_sub(w.geometry.body.height);
                let max_top = w
                    .geometry
                    .rail
                    .map_or(0, |r| r.height)
                    .saturating_sub(w.geometry.thumb_len);
                let grab = if let BrowsePhase::Open(session) = &mut self.browse {
                    if mouse.kind == MouseKind::Down {
                        session.anchor = None;
                        session.select_unit = SelectUnit::Character;
                        session.transient_click = false;
                        self.last_click = None;
                        let grab = if row >= w.geometry.thumb_top
                            && row < w.geometry.thumb_top + w.geometry.thumb_len
                        {
                            row - w.geometry.thumb_top
                        } else {
                            w.geometry.thumb_len / 2
                        };
                        session.rail_grab = Some(grab);
                        session.rail_binding = w
                            .geometry
                            .rail
                            .map(|area| (area, snapshot.buffer().lines.len()));
                    }
                    let Some(grab) = session.rail_grab else {
                        return Ok(None);
                    };
                    grab
                } else {
                    w.geometry.thumb_len / 2
                };
                let top = if max_top == 0 {
                    0
                } else {
                    let desired = row.saturating_sub(grab).min(max_top);
                    (desired.saturating_mul(max) + max_top / 2) / max_top
                };
                self.apply_browse_command(BrowseCommand::ScrollTo { top })
                    .await
            }
            _ => Ok(None),
        }
    }

    async fn apply_browse_command(
        &mut self,
        command: crate::scrollback::BrowseCommand,
    ) -> Result<Option<Exit>, Error> {
        use crate::scrollback::BrowseEffect;
        let Some(w) = self.witness.clone() else {
            return Ok(None);
        };
        if self.owner() != Some(w.owner) {
            return Ok(None);
        }
        let Some(snapshot) = self
            .panes
            .get(&w.owner.target.pane_id)
            .and_then(|p| p.projection.current())
        else {
            return Ok(None);
        };
        let BrowsePhase::Open(session) = &mut self.browse else {
            return Ok(None);
        };
        if session.owner != w.owner {
            return Ok(None);
        }
        session.search = None;
        let effect = session.browse.apply(
            snapshot,
            w.geometry.body.width,
            w.geometry.body.height,
            command,
        );
        match effect {
            BrowseEffect::Unchanged => Ok(None),
            BrowseEffect::Redraw => self.redraw_after_action().await,
            BrowseEffect::Search(job) => {
                session.search = Some((snapshot.sequence(), job));
                self.redraw_after_action().await
            }
            BrowseEffect::Exit => self.leave_browse(None).await,
            BrowseEffect::Copy(candidate) => self.copy_candidate(w, candidate).await,
        }
    }

    async fn leave_browse(&mut self, notice: Option<&'static str>) -> Result<Option<Exit>, Error> {
        let Some(w) = self.witness.clone() else {
            return Ok(None);
        };
        if let Some(input) = self.signals.input.as_mut() {
            input.suspend_input();
            if let Some(notice) = notice {
                input.set_priority_notice(Some(Cow::Borrowed(notice)));
            }
        }
        self.browse = BrowsePhase::Returning {
            owner: w.owner,
            after: w.epoch,
        };
        self.invalidate_frame();
        self.redraw().await
    }

    async fn copy_candidate(
        &mut self,
        witness: FrameWitness,
        candidate: crate::scrollback::CopyCandidate,
    ) -> Result<Option<Exit>, Error> {
        let BrowsePhase::Open(session) = &mut self.browse else {
            return Ok(None);
        };
        session.copy = Some(CopyIntent {
            owner: witness.owner,
            stamp: witness.stamp,
            epoch: witness.epoch,
            candidate,
        });
        let terminal = self.terminal;
        let Ok(guard) = timeout(Duration::from_millis(50), terminal.copy_writer()).await else {
            if let BrowsePhase::Open(session) = &mut self.browse {
                session.copy = None;
            }
            return Ok(None);
        };
        let BrowsePhase::Open(session) = &mut self.browse else {
            return Ok(None);
        };
        let Some(intent) = session.copy.take() else {
            return Ok(None);
        };
        if intent.owner != witness.owner
            || intent.stamp != witness.stamp
            || intent.epoch != witness.epoch
        {
            return Ok(None);
        }
        let candidate = intent.candidate;
        if self.signals.stop.wait().now_or_never().is_some() {
            return Ok(Some(Exit::Signal));
        }
        while let Some(event) = self.connection.receive().now_or_never() {
            let event = event?;
            if self.queued.len() >= OVERLAY_QUEUED_EVENTS
                || self
                    .queued
                    .iter()
                    .map(TabEvent::wire_bytes)
                    .sum::<usize>()
                    .saturating_add(event.wire_bytes())
                    > OVERLAY_QUEUED_BYTES
            {
                return Err(connection::Error::Protocol.into());
            }
            self.queued.push_back(event);
        }
        let no_input = terminal.pending_input().map_err(|_| Error::TerminalIo)? == 0;
        let valid = no_input && self.queued.is_empty()
            && terminal.size().is_ok_and(|s| witness.size == (s.columns, s.rows))
            && self.panes.values().all(|pane| !pane.projection.has_pending())
            && self.owner() == Some(witness.owner)
            && self.witness.as_ref().is_some_and(|w| w.epoch == witness.epoch && w.stamp == witness.stamp)
            && self.panes.get(&witness.owner.target.pane_id).and_then(|p| p.projection.current())
                .is_some_and(|snapshot| snapshot.sequence() == witness.stamp.sequence && matches!(&self.browse, BrowsePhase::Open(session)
                    if session.owner == witness.owner && session.browse.validates_copy(snapshot, &candidate.proof)));
        if !valid {
            return Ok(None);
        }
        if candidate.text.trim().is_empty() {
            return self.leave_browse(None).await;
        }
        let outcome = terminal
            .send_osc52(guard, &candidate.text)
            .await
            .map_err(|_| Error::TerminalIo)?;
        match outcome {
            crate::tty::Osc52Outcome::NotSent => {
                if let Some(input) = self.signals.input.as_mut() {
                    input.set_priority_notice(Some(Cow::Borrowed("copy was not sent")));
                }
                self.redraw().await
            }
            crate::tty::Osc52Outcome::Sent => {
                let notice = if crate::clipboard::write_text(&candidate.text).await {
                    "copy sent to terminal and OS clipboard"
                } else {
                    "copy sent to terminal; clipboard storage unconfirmed"
                };
                self.leave_browse(Some(notice)).await
            }
            crate::tty::Osc52Outcome::Unknown => {
                self.leave_browse(Some("copy partially sent; clipboard outcome unknown"))
                    .await
            }
        }
    }

    fn reconcile_browse(&mut self) {
        let current = self.owner();
        let BrowsePhase::Open(session) = &mut self.browse else {
            return;
        };
        if current != Some(session.owner) {
            if let Some(input) = self.signals.input.as_mut() {
                input.suspend_input();
            }
            self.browse = match current {
                Some(owner) => BrowsePhase::Returning {
                    owner,
                    after: crate::input::scrollback::DrawEpoch(0),
                },
                None => BrowsePhase::Off,
            };
            return;
        }
        if let (Some(snapshot), Some(entry)) = (
            self.panes
                .get(&session.owner.target.pane_id)
                .and_then(|p| p.projection.current()),
            self.boxes
                .iter()
                .find(|entry| entry.pane == session.owner.target.pane_id),
        ) {
            let valid = |pos: &crate::scrollback::CellPos| {
                pos.col < snapshot.header.cols && snapshot.buffer().lines.contains(&pos.row)
            };
            let lost = session.gesture_columns != snapshot.header.cols
                || session.anchor.as_ref().is_some_and(|pos| !valid(pos))
                || self.last_click.as_ref().is_some_and(|(pane, pos, _, _)| {
                    *pane == session.owner.target.pane_id && !valid(pos)
                });
            if lost {
                session.anchor = None;
                self.last_click = None;
                session.select_unit = crate::scrollback::SelectUnit::Character;
                session.transient_click = false;
            }
            let statusline_on = crate::screen::pane_statusline_enabled()
                && (self.connection.pane_agent_meta(entry.pane).is_some()
                    || self.connection.is_observed_agent(entry.pane)
                    || self
                        .connection
                        .agent_display_states()
                        .contains_key(&entry.pane));
            let body_area = entry.area.pane_body_with_statusline(statusline_on);
            let geometry = visible_body_with_viewport(
                snapshot,
                body_area,
                Viewport::Browse(session.browse.view(snapshot)),
            )
            .geometry();
            let rail = geometry.rail;
            if session.rail_binding.is_some_and(|(area, total)| {
                Some(area) != rail || total != snapshot.buffer().lines.len()
            }) {
                session.rail_grab = None;
                session.rail_binding = None;
            }
            session
                .browse
                .reconcile(snapshot, geometry.body.width, geometry.body.height);
            if session
                .search
                .as_ref()
                .is_some_and(|(sequence, _)| *sequence != snapshot.sequence())
            {
                session.search = None;
                session
                    .browse
                    .search_status(&crate::scrollback::SearchStep::Stale);
            }
        }
    }

    fn viewport_for<'b>(
        &'b self,
        pane: Uuid,
        snapshot: &crate::projection::Snapshot,
    ) -> Viewport<'b> {
        if let BrowsePhase::Open(session) = &self.browse {
            if self.active == Some(pane) && session.owner.target.pane_id == pane {
                return Viewport::Browse(session.browse.view(snapshot));
            }
        }
        Viewport::Live {
            rail: self.active == Some(pane) && self.signals.input.is_some(),
        }
    }

    fn invalidate_frame(&mut self) {
        if self
            .forward_gesture
            .as_ref()
            .is_some_and(|gesture| !gesture.sent)
        {
            self.forward_gesture = None;
        }
        self.witness = None;
        if let Some(input) = self.signals.input.as_mut() {
            input.invalidate_mouse_frame();
        }
    }

    fn owner(&self) -> Option<Owner> {
        let pane = self.panes.get(&self.active?)?;
        let snapshot = pane.projection.current()?;
        Some(Owner {
            realm: self.signals.machine_realm,
            connection_epoch: self.connection_epoch,
            scope: self.connection.selection.scope,
            target: pane.target,
            buffer: snapshot.buffer_kind(),
        })
    }

    fn restoration_target_visible(&self) -> bool {
        self.signals.input.is_some()
            && self.active.is_some_and(|pane| {
                self.panes.contains_key(&pane)
                    && self
                        .boxes
                        .iter()
                        .any(|entry| entry.pane == pane && entry.area.can_show_content())
            })
    }

    fn publish_frame(&mut self) -> Result<(), Error> {
        while let Some(event) = self.connection.receive().now_or_never() {
            let event = event?;
            if self.queued.len() >= OVERLAY_QUEUED_EVENTS
                || self
                    .queued
                    .iter()
                    .map(TabEvent::wire_bytes)
                    .sum::<usize>()
                    .saturating_add(event.wire_bytes())
                    > OVERLAY_QUEUED_BYTES
            {
                return Err(connection::Error::Protocol.into());
            }
            self.queued.push_back(event);
        }
        if !self.queued.is_empty()
            || self
                .panes
                .values()
                .any(|pane| pane.projection.has_pending())
        {
            return Ok(());
        }
        let Some(owner) = self.owner() else {
            return Ok(());
        };
        let Some(pane) = self.panes.get(&owner.target.pane_id) else {
            return Ok(());
        };
        let Some(snapshot) = pane.projection.current() else {
            return Ok(());
        };
        if !pane.painted
            || pane.acknowledged != Some(snapshot.sequence())
            || !self.queued.is_empty()
        {
            return Ok(());
        }
        let Some(entry) = self
            .boxes
            .iter()
            .find(|entry| entry.pane == owner.target.pane_id)
        else {
            return Ok(());
        };
        let area = entry
            .area
            .pane_body_with_statusline(self.pane_statusline_active(entry.pane));
        let geometry =
            visible_body_with_viewport(snapshot, area, self.viewport_for(entry.pane, snapshot))
                .geometry();
        let stamp = Stamp {
            target: owner.target,
            sequence: snapshot.sequence(),
        };
        let modes = snapshot.input_modes().clone();
        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
        let Some(input) = self.signals.input.as_mut() else {
            return Ok(());
        };
        let Some(epoch) = input.next_draw_epoch() else {
            return Err(Error::TerminalIo);
        };
        self.signals.file_origin = Some(owner);
        self.restore_witness_pending = None;
        self.witness = Some(FrameWitness {
            owner,
            stamp,
            epoch,
            size: (size.columns, size.rows),
            geometry,
            modes,
        });
        if self.terminal.mouse_enabled() {
            let pending = self
                .terminal
                .pending_input()
                .map_err(|_| Error::TerminalIo)?;
            input.publish_mouse_frame(epoch, pending);
        }
        Ok(())
    }

    async fn redraw(&mut self) -> Result<Option<Exit>, Error> {
        self.invalidate_frame();
        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
        if size.columns < 20 || size.rows < 5 {
            self.pending_fork_notice = None;
            if let Some(input) = self.signals.input.as_mut() {
                input.consume_repaint();
            }
            let msg = "端末が小さすぎます";
            let row = (size.rows / 2).max(1);
            let mut out = String::from("\x1b[?25l\x1b[0m\x1b[2J");
            out.push_str(&format!("\x1b[{row};1H{msg}"));
            return self.write(&out, None).await;
        }
        if let Some(result) = self.pending_fork_notice.clone() {
            // Input can reset during a display switch before the receipt is written.
            self.fork_notice(Some(result));
        }
        let (sidebar_area, main_area, footer_row) = chrome_regions(size);
        self.boxes = arrange_in(
            &self.connection.selection.layout,
            self.connection.selection.zoom,
            main_area,
        );
        crate::screen::set_single_pane_tab(self.boxes.len() <= 1);
        if self
            .boxes
            .iter()
            .any(|entry| self.panes.contains_key(&entry.pane) && !entry.area.can_show_content())
        {
            return Err(Error::TabTooSmall);
        }
        if self.signals.input.is_some() && self.active.is_none() && !self.require_pane_choice {
            self.active = self
                .boxes
                .iter()
                .find(|entry| self.panes.contains_key(&entry.pane))
                .map(|entry| entry.pane);
        }
        self.reconcile_browse();
        let heading = self.heading();
        if let Some(input) = self.signals.input.as_mut() {
            input.consume_repaint();
        }
        if !matches!(self.terminal.image_mode(), graphics::GraphicsMode::Text)
            || self.terminal.has_images()
        {
            let exit = self.draw_graphics_frame(None, None).await?;
            if exit.is_none() {
                self.pending_fork_notice = None;
                if self.fork_result_to_display.as_ref().is_some_and(|result| {
                    matches!(result, Cow::Borrowed(_))
                        && result != super::FORK_OUTCOME_UNKNOWN
                        && self
                            .signals
                            .input
                            .as_ref()
                            .and_then(Interactive::priority_notice)
                            == Some(result.as_ref())
                }) {
                    self.fork_result_to_display = None;
                }
            }
            if exit.is_none() {
                self.publish_frame()?;
                self.resume_input()?;
            }
            return Ok(exit);
        }
        crate::screen::set_single_pane_tab(self.boxes.len() <= 1);
        let chrome = TabBarChrome {
            workspace_label: &self.connection.selection.workspace_label,
            tabs: &self.connection.selection.tabs,
            active_tab: self.connection.selection.scope.tab,
            zoomed: self.connection.selection.zoom.is_some(),
            mode_badge: self.current_mode_badge(),
            tab_scroll: self.tab_scroll,
            status: &heading,
        };
        let any_painted = self.boxes.iter().any(|entry| {
            self.panes
                .get(&entry.pane)
                .is_some_and(|pane| pane.painted && pane.projection.current().is_some())
        });
        let clear_screen = crate::screen::pane_gaps_enabled() || !any_painted;
        let mut output = String::from("\x1b[?2026h");
        output.push_str(&clear_and_tab_bar_chrome(
            size,
            &chrome,
            self.cursor_mode,
            clear_screen,
        ));
        let waiting_panes: Vec<Uuid> = self
            .connection
            .visible_waiting_rows()
            .iter()
            .map(|r| r.target.pane_id)
            .collect();
        if let Some(sb) = sidebar_area {
            if let Some(active_idx) = self
                .connection
                .selection
                .workspaces
                .iter()
                .position(|(id, _)| *id == self.connection.selection.scope.workspace)
            {
                let approx_rows = sb.height.saturating_sub(10).max(1);
                crate::screen::fit_spaces_scroll(active_idx, approx_rows);
            }
            let sidebar_panes = self.sidebar_pane_entries();
            let ws_states = self.workspace_agent_states(&waiting_panes);
            paint_sidebar(
                &mut output,
                sb,
                &self.connection.selection.workspaces,
                self.connection.selection.scope.workspace,
                &sidebar_panes,
                self.active,
                &waiting_panes,
                self.connection.agent_display_states(),
                &ws_states,
            );
        }
        if let Some(fr) = footer_row {
            paint_system_footer(&mut output, size, fr, self.boxes.len());
        }
        let zoomed = self.connection.selection.zoom.is_some();
        for entry in &self.boxes {
            let focused = self.active == Some(entry.pane);
            let title = self.pane_heading_text(entry.pane);
            let state = if waiting_panes.contains(&entry.pane) {
                Some(crate::screen::AgentDisplayState::Blocked)
            } else {
                self.connection
                    .agent_display_states()
                    .get(&entry.pane)
                    .copied()
            };
            let meta = self.connection.pane_agent_meta(entry.pane);
            let statusline_on = crate::screen::pane_statusline_enabled()
                && (state.is_some() || meta.is_some());
            let body = entry.area.pane_body_with_statusline(statusline_on);
            let cropped = self
                .panes
                .get(&entry.pane)
                .and_then(|p| p.projection.current())
                .is_some_and(|s| s.header.cols > body.width || s.header.rows > body.height);
            pane_frame_heading(
                &mut output,
                entry.area,
                &title,
                focused,
                zoomed,
                state,
                cropped,
                meta.map(|m| m.kind.as_str()),
                meta.is_some_and(|m| m.session_id.is_some()),
            );
            crate::screen::paint_pane_statusline(
                &mut output,
                entry.area,
                &title,
                focused,
                state,
                meta,
                statusline_on,
            );
        }
        for index in 0..self.boxes.len() {
            let entry = self.boxes[index];
            if let Some(snapshot) =
                self.panes
                    .get(&entry.pane)
                    .filter(|pane| {
                        pane.painted
                            && pane.projection.current().is_some_and(|snapshot| {
                                pane.acknowledged == Some(snapshot.sequence())
                            })
                    })
                    .and_then(|pane| pane.projection.current())
            {
                let body = visible_body_with_viewport(
                    snapshot,
                    entry
                        .area
                        .pane_body_with_statusline(self.pane_statusline_active(entry.pane)),
                    self.viewport_for(entry.pane, snapshot),
                );
                pane_body_visible(&mut output, &body, self.highlight_cursor(entry.pane))?;
            } else if !clear_screen {
                // Blank only the newly-added/unpainted pane's body area so existing panes stay intact.
                let body_area = entry
                    .area
                    .pane_body_with_statusline(self.pane_statusline_active(entry.pane));
                let pal = crate::screen::current_palette();
                let blank = " ".repeat(body_area.width);
                output.push_str(pal.bg);
                output.push_str(pal.fg);
                for r in 0..body_area.height {
                    let row = body_area.row + r + 1;
                    let col = body_area.column + 1;
                    use std::fmt::Write as _;
                    let _ = write!(output, "\x1b[{row};{col}H{blank}");
                }
                output.push_str("\x1b[0m");
            }
        }
        crate::screen::paint_pane_dividers(&mut output, &self.boxes, self.active);
        if let Some(drag) = self.pane_drag
            && drag.moved
            && let Some(target_box) = self.boxes.iter().copied().find(|entry| {
                entry.pane != drag.pane_id
                    && drag.last_x >= entry.area.column
                    && drag.last_x < entry.area.column + entry.area.width
                    && drag.last_y >= entry.area.row
                    && drag.last_y < entry.area.row + entry.area.height
            })
        {
            let zone = crate::tab_layout::drop_zone_at(target_box.area, drag.last_x, drag.last_y);
            crate::screen::paint_drop_zone(&mut output, target_box.area, zone);
        }
        if crate::screen::notify_toast_enabled()
            && let Some(msg) = self
                .signals
                .input
                .as_ref()
                .and_then(Interactive::priority_notice)
        {
            crate::screen::paint_floating_toast(&mut output, size, msg);
        }
        if self.onboarding_open {
            crate::screen::paint_onboarding_modal(&mut output, size);
        }
        if let Some(menu) = self.context_menu {
            crate::screen::paint_context_menu(
                &mut output,
                size,
                menu.x,
                menu.y,
                menu.kind.title(),
                menu.kind.items(),
                menu.selected,
            );
        }
        if self.native_cursor() {
            self.place_painted_cursor(&mut output);
        }
        output.push_str("\x1b[?2026l");
        if let Some(exit) = self.write(&output, None).await? {
            return Ok(Some(exit));
        }
        self.pending_fork_notice = None;
        if self.fork_result_to_display.as_ref().is_some_and(|result| {
            matches!(result, Cow::Borrowed(_))
                && result != super::FORK_OUTCOME_UNKNOWN
                && self
                    .signals
                    .input
                    .as_ref()
                    .and_then(Interactive::priority_notice)
                    == Some(result.as_ref())
        }) {
            self.fork_result_to_display = None;
        }
        self.publish_frame()?;
        self.resume_input()?;
        Ok(None)
    }

    fn heading(&self) -> String {
        let tab = self.connection.selection.scope.tab;
        if self.history_return_pending || self.waiting_handoff {
            return format!(
                "Restoring terminal / Sodashitsu tab {}",
                &tab.simple().to_string()[..8]
            );
        }
        let count = self.connection.waiting_count();
        let priority = self
            .signals
            .input
            .as_ref()
            .and_then(Interactive::priority_notice);
        let mut heading = String::new();
        if self.signals.remote
            && let Some(priority) = priority
        {
            heading.push_str(priority);
            heading.push_str(" / ");
        }
        if let Some(file) = self.file.as_ref() {
            heading.push_str(&file.heading());
            heading.push_str(" / ");
        } else if let Some(result) = self.signals.file_result.as_ref() {
            heading.push_str(&result.heading);
            heading.push_str(" / ");
        } else if self
            .signals
            .input
            .as_ref()
            .is_some_and(Interactive::tab_management_enabled)
        {
            heading.push_str("Ctrl+B f: files / ");
        }
        if self.machine_enabled {
            heading.push_str(&format!("{} / Ctrl+B m / ", self.machine_label));
        }
        if let Some(pane) = self.arrangement_stopped_selection {
            heading.push_str(&format!(
                "Selected stopped {} / ",
                &pane.simple().to_string()[..8]
            ));
        }
        if self.require_pane_choice {
            heading.push_str("Ctrl+B Tab / ");
        }
        if !self.signals.remote
            && let Some(priority) = priority
        {
            heading.push_str(priority);
            heading.push_str(" / ");
        }
        if count != 0 {
            let completed =
                self.connection.visible_waiting_rows().iter().any(|row| {
                    row.notice.kind == sodashitsu_protocol::notifications::Kind::Completed
                });
            heading.push_str(&format!(
                "{} {count} / ",
                if completed { "notices" } else { "waiting" }
            ));
        }
        let workspace_heading = if self.connection.workspace_label.is_empty() {
            String::new()
        } else {
            format!("workspace {} / ", self.connection.workspace_label)
        };
        let short = tab.simple().to_string();
        let tab_heading = if self.connection.label.is_empty() {
            format!("Sodashitsu tab {}", &short[..8])
        } else {
            format!("Sodashitsu tab {} ({})", self.connection.label, &short[..8])
        };
        match self.active {
            Some(pane) => {
                heading.push_str(&format!(
                    "input {} / {workspace_heading}{tab_heading}",
                    &pane.simple().to_string()[..8]
                ));
            }
            None if self.signals.input.is_some() && !self.require_pane_choice => {
                heading.push_str("no running pane / ");
                heading.push_str(&workspace_heading);
                heading.push_str(&tab_heading);
            }
            None => {
                heading.push_str(&workspace_heading);
                heading.push_str(&tab_heading);
                heading.push_str(" / view");
            }
        }
        if self.connection.decision_display() == DecisionDisplay::Blocked {
            heading.push_str(" / decision outcome unknown");
        }
        if priority.is_none()
            && let Some(notice) = self.signals.input.as_ref().and_then(Interactive::notice)
        {
            heading.push_str(" / ");
            heading.push_str(notice);
        }
        heading
    }

    fn native_cursor(&self) -> bool {
        !self.waiting_handoff
            && !matches!(self.browse, BrowsePhase::Open(_))
            && self.active.is_some()
            && matches!(self.cursor_mode, CursorMode::Terminal)
    }

    fn highlight_cursor(&self, pane: Uuid) -> bool {
        !self.history_return_pending
            && !self.waiting_handoff
            && self.active == Some(pane)
            && matches!(self.cursor_mode, CursorMode::Cell)
    }

    fn place_painted_cursor(&self, output: &mut String) {
        if self.history_return_pending || self.waiting_handoff {
            return;
        }
        let Some(active) = self.active else {
            return;
        };
        let Some(area) = self.boxes.iter().find(|entry| entry.pane == active) else {
            return;
        };
        if let Some(snapshot) = self
            .panes
            .get(&active)
            .filter(|pane| {
                pane.painted
                    && pane
                        .projection
                        .current()
                        .is_some_and(|snapshot| pane.acknowledged == Some(snapshot.sequence()))
            })
            .and_then(|pane| pane.projection.current())
        {
            self.place_cursor_for(output, active, snapshot, area.area);
        }
    }

    fn place_cursor_for(
        &self,
        output: &mut String,
        pane: Uuid,
        snapshot: &crate::projection::Snapshot,
        area: crate::tab_layout::Area,
    ) {
        if !area.can_show_content() {
            return;
        }
        let body = visible_body_with_viewport(
            snapshot,
            area.pane_body_with_statusline(self.pane_statusline_active(pane)),
            self.viewport_for(pane, snapshot),
        );
        pane_cursor_visible(output, &body);
    }

    async fn reconcile_file_owner(&mut self) -> Result<(), Error> {
        if !(self.file_active() || self.file_release_pending) || self.file_matches_owner() {
            return Ok(());
        }
        if self.file_waiting_ack() {
            // The old socket still owns the pending pane-input reply. Retire
            // the file and its queue, then reconnect before accepting input
            // for the new owner; a late ACK must stay on the old socket.
            self.seal_file_for_disconnect("target changed");
            return Err(connection::Error::Transport.into());
        }
        if self.file_active() {
            self.file_input_ack(None);
            self.cancel_file("target changed").await?;
        }
        if let Some(input) = self.signals.input.as_mut() {
            input.begin_switch();
        }
        self.file_release_pending = false;
        self.file_seal_pending = false;
        // A switch may already have painted the new owner before the old
        // file reservation is retired. Redraw it after discarding old input.
        self.invalidate_frame();
        self.restore_witness_pending = if self.restoration_target_visible() {
            self.owner()
        } else {
            None
        };
        if self.restore_witness_pending.is_none() {
            self.resume_input()?;
        }
        Ok(())
    }

    async fn focus_next(&mut self, direction: Cycle) -> Result<Option<Exit>, Error> {
        if let Some(upload) = self.clipboard.take() {
            upload.job.cancel().await;
            if let Some(input) = self.signals.input.as_mut() {
                input.begin_switch();
            }
        }
        let visible = self
            .boxes
            .iter()
            .map(|entry| entry.pane)
            .filter(|pane| self.panes.contains_key(pane))
            .collect::<Vec<_>>();
        if visible.is_empty() {
            self.resume_input()?;
            return Ok(None);
        }
        let current = visible.iter().position(|&pane| Some(pane) == self.active);
        self.active = Some(match (direction, current) {
            (Cycle::Next, Some(index)) => visible[(index + 1) % visible.len()],
            (Cycle::Previous, Some(index)) => visible[(index + visible.len() - 1) % visible.len()],
            (Cycle::Next, None) => visible[0],
            (Cycle::Previous, None) => visible[visible.len() - 1],
        });
        self.require_pane_choice = false;
        self.arrangement_stopped_selection = None;
        let exit = self.redraw().await?;
        if exit.is_none() {
            self.resume_input()?;
        }
        Ok(exit)
    }

    async fn suspend_for_switch(&mut self) -> Result<(), Error> {
        self.signals.file_origin = None;
        self.signals.file_toggle = None;
        self.restore_witness_pending = None;
        if self.file_waiting_ack() {
            self.file_input_ack(None);
            self.finish_file(false);
        } else if self.file_active() {
            if let Err(error) = self.cancel_file("selection changed").await {
                self.seal_file_for_disconnect("connection lost");
                return Err(error);
            }
        }
        self.preserve_file_result();
        self.file_seal_pending = false;
        let _ = self.source.retire_current();
        self.file_release_pending = false;
        self.browse = BrowsePhase::Off;
        self.witness = None;
        self.forward_gesture = None;
        self.sidebar_dragging = false;
        self.divider_drag = None;
        self.pane_drag = None;
        self.tab_drag = None;
        self.pending_initial_pty_sync = true;
        self.last_pty_resize.clear();
        if let Some(upload) = self.clipboard.take() {
            upload.job.cancel().await;
        }
        if let Some(input) = self.signals.input.as_mut() {
            input.begin_switch();
        }
        if self.terminal.has_images() {
            self.terminal
                .cleanup_images()
                .await
                .map_err(|_| Error::TerminalIo)?;
        }
        Ok(())
    }

    async fn focus_direction(&mut self, direction: PaneDirection) -> Result<Option<Exit>, Error> {
        let selection = &self.connection.selection;
        let target = self
            .active
            .filter(|_| selection.zoom.is_none() && self.connection.is_settled())
            .and_then(|active| {
                let running = self.panes.keys().copied().collect();
                pane_in_direction(&selection.layout, active, direction, &running)
            });
        let Some(target) = target else {
            self.resume_input()?;
            return Ok(None);
        };
        self.suspend_for_switch().await?;
        self.active = Some(target);
        self.arrangement_stopped_selection = None;
        self.focus_after_draw = (!self.signals.remote).then_some(target);
        self.signals.restore_by = Some(Instant::now() + RESTORE_TAB_TIME);
        match self.redraw().await? {
            Some(exit) => Ok(Some(exit)),
            None => self.finish_switch().await,
        }
    }

    async fn pause_for_overlay(&mut self) -> Result<Option<Exit>, Error> {
        self.overlay_restore_by = Some(Instant::now() + RESTORE_TAB_TIME);
        self.suspend_for_switch().await?;
        self.signals.guard(self.terminal, async {
            self.connection.pause_projections().await?;
            loop {
                let deadline = self.connection.control_at().ok_or(connection::Error::Protocol)?;
                tokio::select! {
                    biased;
                    _ = expiry(Some(deadline)) => return Err(connection::Error::Transport.into()),
                    event = self.connection.receive() => match event? {
                        TabEvent::ProjectionsPaused => return Ok(()),
                        TabEvent::QuestionChanged | TabEvent::WaitingChanged | TabEvent::MetadataChanged | TabEvent::FileChanged => {}
                        _ => return Err(connection::Error::Protocol.into()),
                    }
                }
            }
        }).await
    }

    async fn write_overlay(
        &mut self,
        frame: &str,
        overlay: Overlay,
    ) -> Result<Option<Exit>, Error> {
        self.browse = BrowsePhase::Off;
        self.forward_gesture = None;
        self.invalidate_frame();
        self.signals.question_key = None;
        self.signals.question_form_keys.clear();
        self.signals.waiting_key = None;
        self.signals
            .input
            .as_mut()
            .ok_or(connection::Error::Protocol)?
            .suspend_input();
        if let Some(exit) = self.write(frame, None).await? {
            return Ok(Some(exit));
        }
        let pending = self
            .terminal
            .pending_input()
            .map_err(|_| Error::TerminalIo)?;
        self.signals
            .input
            .as_mut()
            .ok_or(connection::Error::Protocol)?
            .begin_overlay(overlay, pending);
        Ok(None)
    }

    async fn paused_overlay_event(
        &mut self,
        heartbeat: &mut Interval,
    ) -> Result<OverlayEvent, Error> {
        let control = self.connection.control_at();
        let waiting_decision = self.connection.waiting_decision_at();
        tokio::select! {
            biased;
            _ = self.signals.stop.wait() => Ok(OverlayEvent::Exit(Exit::Signal)),
            _ = expiry(control) => {
                self.connection.send_control().await?;
                Ok(OverlayEvent::Activity)
            }
            _ = expiry(waiting_decision) => {
                self.connection.expire_waiting_decision();
                Ok(OverlayEvent::WaitingChanged)
            }
            _ = self.signals.resize.recv() => {
                self.terminal.resized().await.map_err(|_| Error::TerminalIo)?;
                Ok(OverlayEvent::Redraw)
            },
            _ = heartbeat.tick() => {
                self.connection.keepalive().await?;
                Ok(OverlayEvent::Activity)
            }
            event = async {
                match self.queued.pop_front() {
                    Some(event) => Ok(event),
                    None => self.connection.receive().await,
                }
            } => match event? {
                TabEvent::QuestionChanged => Ok(OverlayEvent::Activity),
                TabEvent::MetadataChanged => {
                    self.observe_workspace_owner();
                    if let Some(exit) = self.deliver_outer_notifications().await? {
                        return Ok(OverlayEvent::Exit(exit));
                    }
                    Ok(OverlayEvent::WaitingChanged)
                }
                TabEvent::WaitingChanged => {
                    if let Some(exit) = self.deliver_outer_notifications().await? {
                        return Ok(OverlayEvent::Exit(exit));
                    }
                    Ok(OverlayEvent::WaitingChanged)
                }
                TabEvent::FileChanged => Ok(OverlayEvent::Activity),
                _ => Err(connection::Error::Protocol.into()),
            },
            outer = keyboard(self.terminal, &mut self.signals.quit_prefix, self.signals.input.as_ref(), false) => {
                Ok(self.signals.handle_outer(outer?).map_or(OverlayEvent::Activity, OverlayEvent::Exit))
            }
            result = self.signals.local_work.poll() => {
                self.accept_local_work(result);
                Ok(OverlayEvent::Activity)
            }
            result = self.signals.workspace_project.poll() => {
                self.accept_workspace_project_result(result);
                Ok(OverlayEvent::Activity)
            }
            result = self.signals.workspace_file.poll() => {
                self.accept_workspace_file_result(result);
                Ok(OverlayEvent::Activity)
            }
        }
    }

    async fn resume_paused_tab(&mut self) -> Result<Option<Exit>, Error> {
        self.signals.question_key = None;
        self.signals.question_form_keys.clear();
        self.signals.waiting_key = None;
        if let Some(input) = self.signals.input.as_mut() {
            input.suspend_input();
        }
        self.connection.resume_projections()?;
        self.panes = projections(&self.connection, self.terminal);
        self.queued.clear();
        self.overlay_restore_by = None;
        self.signals.restore_by = Some(Instant::now() + RESTORE_TAB_TIME);
        match self.redraw().await? {
            Some(exit) => Ok(Some(exit)),
            None => self.finish_switch().await,
        }
    }

    async fn show_question(&mut self, question: Arc<Question>) -> Result<Option<Exit>, Error> {
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        if question.choice().is_none() {
            return self.show_question_form(question).await;
        }
        let mut form = QuestionView::default();
        if let Some(choice) = question.choice()
            && let Some(sodashitsu_protocol::pane_question::Answer::Text(default)) = question
                .form()
                .initial_submission()
                .answers
                .0
                .get(choice.question_id)
        {
            form.selected = choice.choices().position(|option| option.value == default);
        }
        let mut repaint = true;
        let mut heartbeat = overlay_heartbeat();
        while self
            .connection
            .active_question()
            .is_some_and(|current| current.id() == question.id())
        {
            if self.connection.take_question_rejection() {
                form.error = Some("The server rejected this answer; please correct it.".to_owned());
                repaint = true;
            }
            if repaint {
                let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                let frame = form.frame(size, &question, self.cursor_mode);
                if let Some(exit) = self.write_overlay(&frame, Overlay::Question).await? {
                    return Ok(Some(exit));
                }
                repaint = false;
                continue;
            }
            match self.paused_overlay_event(&mut heartbeat).await? {
                OverlayEvent::Exit(exit) => return Ok(Some(exit)),
                OverlayEvent::Redraw => repaint = true,
                OverlayEvent::WaitingChanged | OverlayEvent::Activity => {}
            }
            let Some(key) = self.signals.question_key.take() else {
                continue;
            };
            if self.connection.responding_to_question() {
                continue;
            }
            match key {
                QuestionKey::Choose(index)
                    if index < question.choice().unwrap().choices().len() =>
                {
                    form.selected = Some(index);
                    form.error = None;
                    repaint = true;
                }
                QuestionKey::Choose(_) => (),
                QuestionKey::Scroll(movement) => repaint |= form.scroll(movement),
                QuestionKey::Confirm if form.selected.is_some() => {
                    let choice = question.choice().unwrap();
                    let value = choice.choices().nth(form.selected.unwrap()).unwrap().value;
                    let mut submission = question.form().initial_submission();
                    submission.answers.0.insert(
                        choice.question_id.to_owned(),
                        sodashitsu_protocol::pane_question::Answer::Text(value.to_owned()),
                    );
                    self.connection
                        .respond_to_question(question.id(), Some(submission))
                        .await?;
                }
                QuestionKey::Confirm => (),
                QuestionKey::Cancel => {
                    self.connection
                        .respond_to_question(question.id(), None)
                        .await?
                }
            }
        }
        self.resume_paused_tab().await
    }

    async fn show_question_form(&mut self, question: Arc<Question>) -> Result<Option<Exit>, Error> {
        use questions::form::FormView;
        let mut form = FormView::new(question.form());
        let mut repaint = true;
        let mut initial = true;
        let mut heartbeat = overlay_heartbeat();
        while self
            .connection
            .active_question()
            .is_some_and(|current| current.id() == question.id())
        {
            if self.connection.take_question_rejection() {
                form.set_error("The server rejected this answer; please correct it.");
                repaint = true;
            }
            if repaint {
                let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                let frame = form.frame(size, &question, self.cursor_mode);
                if initial {
                    if let Some(exit) = self.write_overlay(&frame, Overlay::QuestionForm).await? {
                        return Ok(Some(exit));
                    }
                    initial = false;
                } else {
                    self.signals
                        .input
                        .as_mut()
                        .ok_or(connection::Error::Protocol)?
                        .begin_question_form_redraw();
                    if let Some(exit) = self.write(&frame, None).await? {
                        return Ok(Some(exit));
                    }
                    let unread = self
                        .terminal
                        .pending_input()
                        .map_err(|_| Error::TerminalIo)?;
                    self.signals
                        .input
                        .as_mut()
                        .ok_or(connection::Error::Protocol)?
                        .finish_question_form_redraw(unread);
                }
                repaint = false;
            }
            if self.signals.question_form_keys.is_empty() {
                match self.paused_overlay_event(&mut heartbeat).await? {
                    OverlayEvent::Exit(exit) => return Ok(Some(exit)),
                    OverlayEvent::Redraw => repaint = true,
                    OverlayEvent::WaitingChanged | OverlayEvent::Activity => {}
                }
            }
            let keys = std::mem::take(&mut self.signals.question_form_keys);
            if self.connection.responding_to_question() {
                continue;
            }
            let (edited, decision) = question_form_batch(&mut form, question.form(), keys, repaint);
            repaint |= edited;
            if let Some(submit) = decision {
                if submit {
                    if let Some(submission) = form.prepare_submission(question.form()) {
                        self.connection
                            .respond_to_question(question.id(), Some(submission))
                            .await?;
                    } else {
                        repaint = true;
                    }
                } else {
                    self.connection
                        .respond_to_question(question.id(), None)
                        .await?;
                }
            }
        }
        self.resume_paused_tab().await
    }

    async fn show_schedule(&mut self) -> Result<Option<Exit>, Error> {
        use crate::connection::schedules::Change;
        use schedule::{
            Intent, ScheduleView, data,
            worker::{self, Command, Event},
        };
        use sodashitsu_schedules::{Document, Draft, Id};
        use tokio::sync::mpsc;
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        let (commands, command_rx) = mpsc::channel(2);
        let (event_tx, mut events) = mpsc::channel(2);
        tokio::spawn(worker::run(
            self.endpoint,
            self.session.to_owned(),
            command_rx,
            event_tx,
        ));
        let mut screen = ScheduleView::new();
        let mut document: Option<Document> = None;
        let mut heartbeat = overlay_heartbeat();
        let mut repaint = true;
        let mut painted = false;
        let mut busy = false;
        let mut pending_save = None;
        let mut connected = false;
        let mut events_open = true;
        loop {
            if repaint {
                let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                let frame = screen.frame(size, self.cursor_mode);
                let exit = if painted {
                    self.write(&frame, None).await?
                } else {
                    self.write_overlay(&frame, Overlay::Schedule).await?
                };
                if let Some(exit) = exit {
                    return Ok(Some(exit));
                }
                painted = true;
                repaint = false;
            }
            tokio::select! {
                event = events.recv(), if events_open => match event {
                    Some(Event::Snapshot(next, targets)) => { connected = true; if screen.error == "Schedule connection unavailable; reconnecting" { screen.error.clear(); } data::apply_targets(&mut screen, targets); data::apply_document(&mut screen, &next); document = Some(next); repaint = true; }
                    Some(Event::Changed(result, run)) => {
                        busy = false;
                        let completed_save = pending_save.take();
                        match result {
                            Ok(id) => { if screen.error == "Sending…" { screen.error.clear(); } screen.saved_if_generation(completed_save); if run { screen.show_history_if_list(id.uuid()); } },
                            Err(error) => screen.error = format!("Schedule operation: {error:?}"),
                        }
                        repaint = true;
                    },
                    Some(Event::Disconnected) => { connected = false; if !screen.error.contains("OutcomeUnknown") { screen.error = "Schedule connection unavailable; reconnecting".into(); } repaint = true; },
                    None => { events_open = false; connected = false; screen.error = "Schedule connection unavailable".into(); repaint = true; }
                },
                event = self.paused_overlay_event(&mut heartbeat) => match event? {
                    OverlayEvent::Exit(exit) => return Ok(Some(exit)),
                    OverlayEvent::Redraw | OverlayEvent::WaitingChanged => repaint = true,
                    OverlayEvent::Activity => (),
                }
            }
            let keys = std::mem::take(&mut self.signals.schedule_keys);
            for key in keys {
                let Some(intent) = screen.key(key) else {
                    repaint = true;
                    continue;
                };
                let save_generation = if matches!(&intent, Intent::Save(_)) {
                    screen.save_generation()
                } else {
                    None
                };
                let action = match intent {
                    Intent::Close => {
                        let _ = commands.try_send(Command::Close);
                        return self.resume_paused_tab().await;
                    }
                    Intent::Refresh => {
                        let _ = commands.try_send(Command::Refresh);
                        continue;
                    }
                    Intent::New => {
                        match data::editor(
                            None,
                            self.active,
                            self.connection.selection.scope.workspace,
                            &screen.agents,
                        ) {
                            Ok(draft) => screen.edit(draft),
                            Err(error) => screen.error = error.into(),
                        };
                        repaint = true;
                        continue;
                    }
                    Intent::Edit(id) => {
                        if let Some(job) = document
                            .as_ref()
                            .and_then(|d| Id::new(id).ok().and_then(|id| d.job(id)))
                        {
                            match data::editor(
                                Some((job.id(), job.draft())),
                                self.active,
                                self.connection.selection.scope.workspace,
                                &screen.agents,
                            ) {
                                Ok(draft) => screen.edit(draft),
                                Err(error) => screen.error = error.into(),
                            }
                        };
                        repaint = true;
                        continue;
                    }
                    Intent::Save(draft) => {
                        let targets = if draft.agent {
                            &screen.agents
                        } else {
                            &screen.workspaces
                        };
                        match data::definition(&draft, targets) {
                            Ok(definition) => match draft.id.and_then(|id| Id::new(id).ok()) {
                                Some(id) => Some(Change::Update(id, definition)),
                                None => Some(Change::Create(definition)),
                            },
                            Err(error) => {
                                screen.error = error.into();
                                None
                            }
                        }
                    }
                    Intent::Toggle(id) => document
                        .as_ref()
                        .and_then(|d| Id::new(id).ok().and_then(|id| d.job(id)))
                        .and_then(|job| {
                            let d = job.draft();
                            Draft::new(
                                d.label().to_owned(),
                                !d.enabled(),
                                d.trigger(),
                                d.action().clone(),
                                u32::try_from(d.timeout().as_secs()).ok()?,
                            )
                            .ok()
                            .map(|value| Change::Update(job.id(), value))
                        }),
                    Intent::Run(id) => Id::new(id).ok().map(Change::Run),
                    Intent::Delete(id) => Id::new(id).ok().map(Change::Delete),
                };
                if action.is_some() && !connected {
                    screen.error = "Schedule connection unavailable".into();
                }
                if let Some(action) = action
                    && !busy
                    && connected
                {
                    if commands.try_send(Command::Change(action)).is_ok() {
                        busy = true;
                        pending_save = save_generation;
                        screen.error = "Sending…".into();
                    }
                }
                repaint = true;
            }
        }
    }

    async fn show_waiting(&mut self) -> Result<Option<Exit>, Error> {
        if self.machine_enabled
            && self.endpoint.supports_machine_selection()
            && !self.signals.remote
        {
            return self.show_inbox().await;
        }
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        let mut list = WaitingView::new(&self.connection.visible_waiting_rows());
        let mut repaint = true;
        let mut heartbeat = overlay_heartbeat();
        loop {
            if repaint {
                let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                let frame = list.frame(size, &self.connection, self.cursor_mode);
                if let Some(exit) = self.write_overlay(&frame, Overlay::Waiting).await? {
                    return Ok(Some(exit));
                }
                repaint = false;
                continue;
            }
            let event = match self.paused_overlay_event(&mut heartbeat).await {
                Err(Error::Connection(connection::Error::Transport)) => {
                    self.signals.waiting_key = None;
                    self.signals.quit_prefix = false;
                    return self.reconnect().await;
                }
                event => event?,
            };
            match event {
                OverlayEvent::Exit(exit) => return Ok(Some(exit)),
                OverlayEvent::WaitingChanged | OverlayEvent::Redraw => {
                    repaint = true;
                    continue;
                }
                OverlayEvent::Activity => {}
            }
            match self.signals.waiting_key.take() {
                Some(WaitingKey::Cancel) => return self.resume_paused_tab().await,
                Some(WaitingKey::Choose(movement)) => {
                    list.choose(&self.connection.visible_waiting_rows(), movement);
                    repaint = true;
                }
                Some(key @ (WaitingKey::Defer | WaitingKey::Resolve)) => {
                    if let Some(selected) = list.chosen() {
                        let status = if key == WaitingKey::Defer {
                            Status::Deferred
                        } else {
                            Status::Resolved
                        };
                        match self.connection.decide_waiting(selected, status).await {
                            Ok(sent) => repaint = sent,
                            Err(connection::Error::Transport) => return self.reconnect().await,
                            Err(error) => return Err(error.into()),
                        }
                    }
                }
                Some(WaitingKey::Confirm) => {
                    if matches!(
                        self.connection.decision_display(),
                        DecisionDisplay::Saving | DecisionDisplay::Unconfirmed
                    ) {
                        continue;
                    }
                    if let Some(selected) = list.chosen().filter(|selected| {
                        self.connection.visible_waiting_rows().contains(selected)
                            && self
                                .connection
                                .waiting_label(selected.target.pane_id)
                                .is_some_and(|label| label.visible)
                    }) {
                        let tab = self
                            .connection
                            .waiting_label(selected.target.pane_id)
                            .map(|label| label.tab_id)
                            .ok_or(connection::Error::Protocol)?;
                        return self.open_waiting(selected, tab).await;
                    }
                }
                Some(WaitingKey::Open | WaitingKey::Delete) | None => {}
            }
        }
    }

    async fn show_inbox(&mut self) -> Result<Option<Exit>, Error> {
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        self.connection.open_inbox().await?;
        let mut list = inbox::InboxView::new();
        let mut repaint = true;
        let mut heartbeat = overlay_heartbeat();
        loop {
            if repaint {
                let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                let frame = list.frame(size, &self.connection, self.cursor_mode);
                if let Some(exit) = self.write_overlay(&frame, Overlay::Waiting).await? {
                    return Ok(Some(exit));
                }
                repaint = false;
                continue;
            }
            let event = match self.paused_overlay_event(&mut heartbeat).await {
                Err(Error::Connection(connection::Error::Transport)) => {
                    self.signals.waiting_key = None;
                    self.signals.quit_prefix = false;
                    return self.reconnect().await;
                }
                event => event?,
            };
            match event {
                OverlayEvent::Exit(exit) => return Ok(Some(exit)),
                OverlayEvent::WaitingChanged | OverlayEvent::Redraw => {
                    list.invalidate();
                    repaint = true;
                    continue;
                }
                OverlayEvent::Activity => {}
            }
            match self.signals.waiting_key.take() {
                Some(WaitingKey::Cancel) => {
                    self.connection.close_inbox().await?;
                    return self.resume_paused_tab().await;
                }
                Some(WaitingKey::Choose(movement)) => {
                    list.choose(&self.connection, movement);
                    repaint = true;
                }
                Some(key @ (WaitingKey::Defer | WaitingKey::Resolve | WaitingKey::Delete)) => {
                    if let Some(selected) = list.chosen(&self.connection) {
                        let status = if key == WaitingKey::Defer {
                            Status::Deferred
                        } else {
                            Status::Resolved
                        };
                        match self.connection.decide_inbox(selected.notice, status).await {
                            Ok(sent) => repaint = sent,
                            Err(connection::Error::Transport) => return self.reconnect().await,
                            Err(error) => return Err(error.into()),
                        }
                    }
                }
                Some(WaitingKey::Confirm) => {
                    if matches!(
                        self.connection.decision_display(),
                        DecisionDisplay::Saving
                            | DecisionDisplay::Unconfirmed
                            | DecisionDisplay::Blocked
                    ) {
                        continue;
                    }
                    if let Some(selected) = list.chosen(&self.connection) {
                        self.connection.close_inbox().await?;
                        return self.open_waiting(selected.notice, selected.tab_id).await;
                    }
                }
                Some(WaitingKey::Open) | None => {}
            }
        }
    }

    async fn open_waiting(
        &mut self,
        notice: LiveNotice,
        expected_tab: Uuid,
    ) -> Result<Option<Exit>, Error> {
        self.suspend_for_switch().await?;
        let endpoint = self.endpoint;
        let session = self.session;
        let mut replacement = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                replacement = Some(
                    endpoint
                        .open_waiting_notice(notice, expected_tab, session)
                        .await,
                );
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        match replacement.ok_or(connection::Error::Protocol)? {
            Ok(Some(connection)) => {
                self.focus_waiting_notice = Some(notice);
                self.waiting_handoff = true;
                self.waiting_origin = Some(self.connection.selection.scope);
                self.display_tab(connection, true, false).await
            }
            Ok(None)
            | Err(connection::Error::TabUnavailable | connection::Error::PaneUnavailable) => {
                self.resume_paused_tab().await
            }
            Err(error) => Err(error.into()),
        }
    }

    async fn pick_workspace(&mut self) -> Result<Option<Exit>, Error> {
        self.overlay_restore_by = Some(Instant::now() + RESTORE_TAB_TIME);
        self.suspend_for_switch().await?;
        let endpoint = self.endpoint;
        let current = self.connection.selection.scope.workspace;
        let session = self.session;
        let mut choices = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                choices = Some(endpoint.workspace_choices(current, session).await?);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let mut choices = choices.ok_or(connection::Error::Protocol)?;
        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
        choices.truncate(size.rows.saturating_sub(1));
        if choices.is_empty() || size.columns < 2 {
            self.resume_input()?;
            return Ok(None);
        }
        let frame = workspace_picker(size, &choices, self.cursor_mode);
        if let Some(exit) = self.write(&frame, None).await? {
            return Ok(Some(exit));
        }
        let input = self
            .signals
            .input
            .as_mut()
            .ok_or(connection::Error::Protocol)?;
        input.begin_overlay(
            Overlay::Workspace,
            self.terminal
                .pending_input()
                .map_err(|_| Error::TerminalIo)?,
        );
        let deadline = Instant::now() + WORKSPACE_CHOICE_TIME;
        let mut queued_bytes = self.queued.iter().map(TabEvent::wire_bytes).sum::<usize>();
        let selected = loop {
            let control = self.connection.control_at();
            tokio::select! {
                biased;
                _ = self.signals.stop.wait() => return Ok(Some(Exit::Signal)),
                _ = self.signals.resize.recv() => {
                    self.terminal.resized().await.map_err(|_| Error::TerminalIo)?;
                    break None;
                },
                _ = sleep_until(deadline) => break None,
                _ = expiry(control) => self.connection.send_control().await?,
                event = self.connection.receive() => {
                    // Keep reading revocation and scope changes while paint is suspended.
                    let event = event?;
                    self.queue_overlay_event(event, &mut queued_bytes)?;
                }
                outer = keyboard(self.terminal, &mut self.signals.quit_prefix, self.signals.input.as_ref(), false) => {
                    if let Some(exit) = self.signals.handle_outer(outer?) {
                        return Ok(Some(exit));
                    }
                }
            }
            match self.signals.workspace_key.take() {
                Some(WorkspaceKey::Choose(number)) => {
                    break usize::from(number)
                        .checked_sub(1)
                        .and_then(|index| choices.get(index))
                        .map(|choice| choice.id);
                }
                Some(WorkspaceKey::Cancel) => break None,
                Some(WorkspaceKey::Open) | None => (),
            }
        };
        if let Some(input) = self.signals.input.as_mut() {
            input.suspend_input();
        }
        if let Some(selected) = selected {
            self.switch_to(Destination::Workspace(selected)).await
        } else {
            self.restore_after_overlay().await
        }
    }

    async fn restore_after_overlay(&mut self) -> Result<Option<Exit>, Error> {
        let exit = self.redraw().await?;
        if exit.is_none() {
            self.resume_input()?;
        }
        Ok(exit)
    }

    fn queue_overlay_event(&mut self, event: TabEvent, bytes: &mut usize) -> Result<(), Error> {
        *bytes += event.wire_bytes();
        if self.queued.len() == OVERLAY_QUEUED_EVENTS || *bytes > OVERLAY_QUEUED_BYTES {
            return Err(connection::Error::Protocol.into());
        }
        self.queued.push_back(event);
        Ok(())
    }

    async fn switch_to(&mut self, destination: Destination) -> Result<Option<Exit>, Error> {
        self.tab_return = None;
        self.suspend_for_switch().await?;
        let endpoint = self.endpoint;
        let from = self.connection.selection.scope;
        let session = self.session;
        let mut replacement = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                replacement = Some(match destination {
                    Destination::Tab(movement) => endpoint.move_tab(from, movement, session).await,
                    Destination::Workspace(selected) => {
                        endpoint.enter_workspace(from, selected, session).await
                    }
                });
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        match replacement.ok_or(connection::Error::Protocol)? {
            Ok(Some(connection)) => self.display_tab(connection, true, false).await,
            Ok(None) => {
                if matches!(destination, Destination::Workspace(_)) {
                    return self.restore_after_overlay().await;
                }
                self.resume_input()?;
                Ok(None)
            }
            Err(
                connection::Error::TabUnavailable
                | connection::Error::PaneUnavailable
                | connection::Error::Transport,
            ) => {
                if let Some(input) = self.signals.input.as_mut() {
                    input.tab_switch_failed();
                }
                if matches!(destination, Destination::Workspace(_)) {
                    return self.restore_after_overlay().await;
                }
                self.resume_input()?;
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    async fn edit_displayed_tab(&mut self, edit: TabEdit) -> Result<Option<Exit>, Error> {
        let Some(pane) = self.active.filter(|_| self.connection.is_settled()) else {
            self.resume_input()?;
            return Ok(None);
        };
        self.suspend_for_switch().await?;
        // After the request, the old layout cannot be used for idle recovery.
        self.signals.restore_by = Some(Instant::now() + RESTORE_TAB_TIME);
        let from = &self.connection;
        let (connection_id, proof) = from.focus_request(pane)?;
        let endpoint = self.endpoint;
        let session = self.session;
        let mut replacement = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                let split = match edit {
                    TabEdit::Zoom => {
                        endpoint
                            .toggle_tab_zoom(session, connection_id, &proof)
                            .await?;
                        None
                    }
                    TabEdit::Split(direction) => Some(
                        endpoint
                            .split_tab(session, connection_id, &proof, direction)
                            .await?,
                    ),
                };
                let next = endpoint
                    .connect_tab(from.selection.scope.tab, session)
                    .await?;
                match split {
                    Some(split) => from.verify_split(&next, split)?,
                    None => from.verify_zoomed(&next, pane)?,
                }
                replacement = Some(next);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        self.display_tab(
            replacement.ok_or(connection::Error::Protocol)?,
            false,
            self.require_pane_choice,
        )
        .await
    }

    async fn display_tab(
        &mut self,
        connection: TabConnection,
        save_focus: bool,
        require_pane_choice: bool,
    ) -> Result<Option<Exit>, Error> {
        self.display_tab_with_stopped(connection, save_focus, require_pane_choice, None)
            .await
    }

    async fn display_tab_with_stopped(
        &mut self,
        mut connection: TabConnection,
        save_focus: bool,
        require_pane_choice: bool,
        stopped: Option<Uuid>,
    ) -> Result<Option<Exit>, Error> {
        self.arrangement_stopped_selection = stopped;
        if self.connection.selection.scope != connection.selection.scope {
            self.tab_return = None;
        }
        if self.workspace_return.as_ref().is_some_and(|origin| {
            !workspace_management::keeps_return(origin.child, connection.selection.scope.workspace)
        }) {
            self.workspace_return = None;
        }
        self.retire_readiness_watch();
        self.panes = projections(&connection, self.terminal);
        let pane = connection.initial_focus;
        self.active = (!require_pane_choice && self.panes.contains_key(&pane)).then_some(pane);
        self.require_pane_choice = require_pane_choice;
        self.focus_after_draw = save_focus.then_some(pane);
        connection.inherit_waiting(&self.connection);
        connection.inherit_questions(&self.connection);
        connection.inherit_graph_operation(&self.connection);
        if self.connection.selection.scope.workspace != connection.selection.scope.workspace {
            self.outer_notify.reset();
        }
        self.connection = connection;
        self.connection_epoch = Uuid::new_v4();
        self.observe_workspace_owner();
        self.browse = BrowsePhase::Off;
        self.witness = None;
        self.queued.clear();
        self.overlay_restore_by = None;
        self.signals.restore_by = Some(Instant::now() + RESTORE_TAB_TIME);
        match self.redraw().await? {
            Some(exit) => Ok(Some(exit)),
            None => self.finish_switch().await,
        }
    }

    async fn deliver_outer_notifications(&mut self) -> Result<Option<Exit>, Error> {
        let toast_on = crate::screen::notify_toast_enabled();
        let desktop_on = crate::screen::notify_desktop_enabled();
        let sound_on = crate::screen::notify_sound_enabled();

        let mut agent_msgs: Vec<String> = Vec::new();
        let mut agent_notified_panes: std::collections::HashSet<Uuid> =
            std::collections::HashSet::new();
        {
            use crate::screen::AgentDisplayState;
            let states: Vec<(Uuid, AgentDisplayState)> = self
                .connection
                .agent_display_states()
                .iter()
                .map(|(&id, &st)| (id, st))
                .collect();
            if !self.agent_notify_initialized {
                for (id, st) in states {
                    self.prev_agent_notify_states.insert(id, st);
                }
                self.agent_notify_initialized = true;
            } else {
                for (pane_id, state) in states {
                    let prev = self.prev_agent_notify_states.insert(pane_id, state);
                    if self.terminal_focused && self.active == Some(pane_id) {
                        continue;
                    }
                    let label = self
                        .connection
                        .agent_display_label(pane_id)
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(|| self.pane_heading_text(pane_id));
                    if state == AgentDisplayState::Done && prev != Some(AgentDisplayState::Done) {
                        agent_msgs.push(format!("完了: {label}"));
                        agent_notified_panes.insert(pane_id);
                    } else if state == AgentDisplayState::Blocked
                        && prev != Some(AgentDisplayState::Blocked)
                    {
                        agent_msgs.push(format!("入力待ち: {label}"));
                        agent_notified_panes.insert(pane_id);
                    }
                }
            }
        }
        if !agent_msgs.is_empty() {
            if toast_on
                && let Some(input) = self.signals.input.as_mut()
                && let Some(last) = agent_msgs.last()
            {
                input.set_priority_notice(Some(Cow::Owned(last.clone())));
            }
            for msg in &agent_msgs {
                if desktop_on {
                    let seq = format!("\x1b]9;{msg}\x07");
                    if let Some(exit) = self.write(&seq, None).await? {
                        return Ok(Some(exit));
                    }
                }
                if sound_on && let Some(exit) = self.write("\x07", None).await? {
                    return Ok(Some(exit));
                }
            }
        }

        if !self.connection.waiting_ready() {
            return Ok(None);
        }
        let rows = self.connection.visible_waiting_rows();
        let active = self.active;
        let events: Vec<_> = self
            .outer_notify
            .observe_events(
                &rows,
                |row| self.connection.waiting_status(*row).is_none(),
                active,
                |pane_id| {
                    self.connection
                        .waiting_label(pane_id)
                        .and_then(|label| label.pane.clone())
                        .unwrap_or_else(|| pane_id.to_string()[..8].to_owned())
                },
                std::time::Instant::now(),
            )
            .into_iter()
            .filter(|ev| !agent_notified_panes.contains(&ev.pane_id))
            .collect();
        if toast_on && let Some(input) = self.signals.input.as_mut() {
            if !events.is_empty() && agent_msgs.is_empty() {
                input.set_priority_notice(Some(Cow::Owned(format!(
                    "待機中のエージェント ({} 件) — Ctrl-B o で移動",
                    rows.len().max(1)
                ))));
            } else if rows.is_empty()
                && input
                    .priority_notice()
                    .is_some_and(|n| n.starts_with("待機中のエージェント"))
            {
                input.set_priority_notice(None);
            }
        }
        if !desktop_on && !sound_on {
            return Ok(None);
        }
        for ev in events {
            if desktop_on
                && let Some(seq) = ev.sequence
                && let Some(exit) = self.write(&seq, None).await?
            {
                return Ok(Some(exit));
            }
            if sound_on {
                if let Some(exit) = self.write("\x07", None).await? {
                    return Ok(Some(exit));
                }
            }
        }
        Ok(None)
    }

    fn resume_input(&mut self) -> Result<(), Error> {
        if self.pane_management_pending.is_some() || self.layout_pending.is_some() {
            return Ok(());
        }
        if matches!(self.browse, BrowsePhase::Open(_)) {
            return Ok(());
        }
        if let BrowsePhase::Returning { owner, after } = &self.browse {
            let valid = self
                .witness
                .as_ref()
                .is_some_and(|w| w.owner == *owner && w.epoch.0 > after.0);
            if !valid {
                return Ok(());
            }
            self.browse = BrowsePhase::Off;
        }
        if self.machine_pending {
            return Ok(());
        }
        if self.overlay_restore_by.is_some() {
            if !self.queued.is_empty() || self.panes.values().any(|p| p.projection.has_pending()) {
                return Ok(());
            }
            self.overlay_restore_by = None;
        }
        if self.signals.cycle.is_some()
            || self.signals.pane_direction.is_some()
            || self.signals.tab_move.is_some()
            || self.signals.workspace_key.is_some()
            || self.signals.waiting_key.is_some()
            || self.signals.history_key.is_some()
            || !self.signals.git_keys.is_empty()
            || !self.signals.tools_panel_keys.is_empty()
            || !self.signals.local_workspace_keys.is_empty()
            || !self.signals.local_work_keys.is_empty()
            || !self.signals.local_inspection_keys.is_empty()
            || self.signals.fork_key.is_some()
            || !self.signals.schedule_keys.is_empty()
            || self.signals.edit_tab.is_some()
            || !self.signals.tab_management_keys.is_empty()
            || self.signals.restore_by.is_some()
        {
            return Ok(());
        }
        if self.restore_witness_pending.is_some() {
            return Ok(());
        }
        if self.file_phase_returning() {
            self.reserve_file();
            if self.file_phase_returning() {
                return Ok(());
            }
        }
        let Some(input) = self.signals.input.as_mut() else {
            return Ok(());
        };
        if (self.panes.is_empty() || self.require_pane_choice) && input.needs_navigation_readiness()
        {
            let pending = self
                .terminal
                .pending_input()
                .map_err(|_| Error::TerminalIo)?;
            input.ready_navigation_only(pending);
            return Ok(());
        }
        let Some(snapshot) = self
            .active
            .and_then(|pane| self.panes.get(&pane))
            .filter(|pane| {
                pane.painted
                    && pane
                        .projection
                        .current()
                        .is_some_and(|snapshot| pane.acknowledged == Some(snapshot.sequence()))
            })
            .and_then(|pane| pane.projection.current())
        else {
            return Ok(());
        };
        let pending = if input.is_ready() {
            0
        } else {
            self.terminal
                .pending_input()
                .map_err(|_| Error::TerminalIo)?
        };
        input.ready(snapshot.input_modes(), pending);
        Ok(())
    }

    async fn send_input(&mut self) -> Result<(), Error> {
        if self.layout_pending.is_some() {
            return Ok(());
        }
        if let Some(active) = self.active {
            self.connection.queue_agent_display_seen(active);
        }
        let Some(input) = self.signals.input.as_mut() else {
            return Ok(());
        };
        let Some(job) = input.take() else {
            return Ok(());
        };
        if matches!(job, Job::Clipboard) && self.signals.remote {
            input.clipboard_failed("image paste unavailable on remote machine");
            input.set_priority_notice(Some(Cow::Borrowed(
                "image paste unavailable on remote machine",
            )));
            return Ok(());
        }
        if let Job::Mouse(mouse) = job {
            let valid = self
                .signals
                .input
                .as_ref()
                .is_some_and(Interactive::is_ready)
                && matches!(self.browse, BrowsePhase::Off)
                && self.queued.is_empty()
                && self
                    .panes
                    .values()
                    .all(|pane| !pane.projection.has_pending())
                && Instant::now() < mouse.expires
                && self.owner() == Some(mouse.owner)
                && self.witness.as_ref().is_some_and(|w| {
                    w.owner == mouse.owner
                        && w.stamp == mouse.stamp
                        && w.epoch == mouse.epoch
                        && w.modes == mouse.modes
                        && self
                            .terminal
                            .size()
                            .is_ok_and(|s| w.size == (s.columns, s.rows))
                });
            if valid {
                let alternate_wheel = mouse.owner.buffer
                    == crate::scrollback::BufferKind::Alternate
                    && !mouse.modes.mouse_click
                    && !mouse.modes.mouse_motion
                    && !mouse.modes.mouse_drag
                    && mouse.event.kind == crate::input::scrollback::MouseKind::Wheel;
                let bytes = if alternate_wheel {
                    let prefix = if mouse.modes.application_cursor {
                        b'O'
                    } else {
                        b'['
                    };
                    let end = if mouse.event.button == 64 { b'A' } else { b'B' };
                    Some([0x1b, prefix, end].repeat(3))
                } else {
                    mouse.event.encode(&mouse.modes, mouse.col, mouse.row)
                };
                if let Some(bytes) = bytes {
                    self.send_bytes(mouse.owner.target, &bytes).await?;
                    if mouse.event.kind == crate::input::scrollback::MouseKind::Down {
                        if let Some(gesture) = self.forward_gesture.as_mut() {
                            if gesture.owner == mouse.owner && gesture.button == mouse.event.button
                            {
                                gesture.sent = true;
                            }
                        }
                    }
                    return Ok(());
                }
            }
            if let Some(input) = self.signals.input.as_mut() {
                input.drop_taken();
            }
            return Ok(());
        }
        let target = self.active_target()?;
        match job {
            Job::Keys(bytes) | Job::Paste(bytes) => self.send_bytes(target, &bytes).await?,
            Job::FilePaste => {
                self.start_file();
            }
            Job::Mouse(_) => unreachable!(),
            Job::Clipboard | Job::ClipboardAlt => {
                let scope = self.connection.clipboard_target(target)?;
                self.clipboard = Some(ClipboardUpload {
                    owner: ScopedTarget {
                        target,
                        realm: self.signals.machine_realm,
                    },
                    job: ClipboardJob::start(self.endpoint, self.session, scope),
                });
            }
        }
        Ok(())
    }

    fn active_target(&self) -> Result<Target, Error> {
        Ok(self
            .active
            .and_then(|pane| self.panes.get(&pane))
            .filter(|pane| {
                pane.painted
                    && pane
                        .projection
                        .current()
                        .is_some_and(|snapshot| pane.acknowledged == Some(snapshot.sequence()))
            })
            .ok_or(super::connection::Error::PaneUnavailable)?
            .target)
    }

    async fn send_bytes(&mut self, target: Target, bytes: &[u8]) -> Result<(), Error> {
        let input = self
            .signals
            .input
            .as_mut()
            .ok_or(super::connection::Error::Protocol)?;
        let request = self
            .connection
            .input(target, bytes)
            .await
            .map_err(|error| {
                if error == connection::Error::Transport {
                    connection::Error::InputUnknown
                } else {
                    error
                }
            })?;
        input.sent(request);
        Ok(())
    }

    async fn finish_clipboard(&mut self, result: ClipboardResult) -> Result<(), Error> {
        let upload = self
            .clipboard
            .take()
            .ok_or(super::connection::Error::Protocol)?;
        if upload.owner
            != (ScopedTarget {
                target: self.active_target()?,
                realm: self.signals.machine_realm,
            })
        {
            return Err(super::connection::Error::PaneUnavailable.into());
        }
        let input = self
            .signals
            .input
            .as_mut()
            .ok_or(super::connection::Error::Protocol)?;
        match result {
            Ok(path) => {
                let bytes = input.clipboard_input(path);
                self.send_bytes(upload.owner.target, &bytes).await?;
            }
            Err(error) => input.clipboard_failed(clipboard_notice(error)?),
        }
        Ok(())
    }

    async fn present(&mut self, stamp: Stamp) -> Result<Option<Exit>, Error> {
        self.invalidate_frame();
        self.presenting = true;
        let deadline = self
            .connection
            .initial_deadline(stamp.target)
            .map_or(Instant::now() + SEND_TIME, |at| {
                at.min(Instant::now() + SEND_TIME)
            });
        let resized_during_ack;
        loop {
            let result = write_then_ack(
                self,
                stamp,
                "",
                async |viewer, stamp, _| {
                    let exit = viewer
                        .draw_graphics_frame(Some(stamp), Some(deadline))
                        .await?;
                    if exit.is_none() {
                        viewer.validate_frame_queue(stamp)?;
                        if Instant::now() >= deadline {
                            return Err(Error::ProjectionTimeout);
                        }
                        if viewer.signals.stop.wait().now_or_never().is_some() {
                            return Ok(Some(Exit::Signal));
                        }
                        if viewer.signals.resize.recv().now_or_never().is_some() {
                            viewer
                                .terminal
                                .resized()
                                .await
                                .map_err(|_| Error::TerminalIo)?;
                            viewer.signals.frame_resized = true;
                            return Err(Error::ProjectionTimeout);
                        }
                    }
                    Ok(exit)
                },
                async |viewer, stamp| {
                    if viewer.signals.machine_cancel_enabled {
                        viewer
                            .signals
                            .guard_ack(viewer.terminal, async {
                                viewer.connection.ack(stamp).await.map_err(Error::from)?;
                                Ok(())
                            })
                            .await
                    } else {
                        let (result, resized) =
                            super::ack_with_resize(viewer.connection.ack(stamp), async {
                                viewer.signals.resize.recv().await;
                            })
                            .await;
                        viewer.signals.frame_resized = resized;
                        result.map_err(Error::from)?;
                        Ok(None)
                    }
                },
            )
            .await;
            match result {
                Err(Error::ProjectionTimeout)
                    if self.signals.frame_resized && Instant::now() < deadline =>
                {
                    continue;
                }
                Err(error) => return Err(error),
                Ok(Some(exit)) => return Ok(Some(exit)),
                Ok(None) => {
                    resized_during_ack = self.signals.frame_resized;
                    break;
                }
            }
        }
        let pane = self
            .panes
            .get_mut(&stamp.target.pane_id)
            .ok_or(connection::Error::Protocol)?;
        pane.painted = true;
        pane.acknowledged = Some(stamp.sequence);
        self.presenting = false;
        if self.signals.stop.wait().now_or_never().is_some() {
            return Ok(Some(Exit::Signal));
        }
        if resized_during_ack {
            self.terminal
                .resized()
                .await
                .map_err(|_| Error::TerminalIo)?;
            if let Some(exit) = self.redraw().await? {
                return Ok(Some(exit));
            }
        }
        if self.signals.restore_by.is_some() {
            return self.finish_switch().await;
        }
        // Any pane's frame invalidates the witness. Revalidate the active
        // pane after every ACK, including the last non-active pane's ACK.
        // If a queued event delays publication, the normal restore path
        // retries after the queue and pending projections have drained.
        if self.restoration_target_visible() {
            self.restore_witness_pending = self.owner();
        }
        self.publish_frame()?;
        if self.active == Some(stamp.target.pane_id) {
            self.resume_input()?;
        }
        Ok(None)
    }

    async fn draw_graphics_frame(
        &mut self,
        pending: Option<Stamp>,
        initial: Option<Instant>,
    ) -> Result<Option<Exit>, Error> {
        let limit = Instant::now() + SEND_TIME;
        let deadline = initial.map_or(limit, |at| at.min(limit));
        loop {
            if Instant::now() >= deadline {
                return Err(Error::ProjectionTimeout);
            }
            let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
            let (_, main_area, _) = chrome_regions(size);
            self.boxes = arrange_in(
                &self.connection.selection.layout,
                self.connection.selection.zoom,
                main_area,
            );
            crate::screen::set_single_pane_tab(self.boxes.len() <= 1);
            if self
                .boxes
                .iter()
                .any(|entry| self.panes.contains_key(&entry.pane) && !entry.area.can_show_content())
            {
                return Err(Error::TabTooSmall);
            }
            if let Some(stamp) = pending {
                let visible = self
                    .boxes
                    .iter()
                    .any(|entry| entry.pane == stamp.target.pane_id);
                let current = self
                    .panes
                    .get(&stamp.target.pane_id)
                    .filter(|pane| pane.target == stamp.target)
                    .and_then(|pane| pane.projection.current())
                    .is_some_and(|snapshot| snapshot.sequence() == stamp.sequence);
                if !visible || !current {
                    return Err(connection::Error::Protocol.into());
                }
            }
            self.reconcile_browse();
            let result = self.draw_graphics_frame_once(pending, deadline).await;
            if self.signals.frame_resized && Instant::now() < deadline {
                continue;
            }
            return result;
        }
    }

    fn validate_frame_queue(&mut self, stamp: Stamp) -> Result<(), Error> {
        while let Some(event) = self.connection.receive().now_or_never() {
            let event = event?;
            if self.queued.len() >= OVERLAY_QUEUED_EVENTS
                || self
                    .queued
                    .iter()
                    .map(TabEvent::wire_bytes)
                    .sum::<usize>()
                    .saturating_add(event.wire_bytes())
                    > OVERLAY_QUEUED_BYTES
            {
                return Err(connection::Error::Protocol.into());
            }
            self.queued.push_back(event);
        }
        if !frame_queue_safe(&self.queued, stamp.target) {
            return Err(connection::Error::Protocol.into());
        }
        Ok(())
    }

    fn pane_heading_text(&self, pane: Uuid) -> String {
        if let BrowsePhase::Open(session) = &self.browse {
            if session.owner.target.pane_id == pane {
                if let (Some(snapshot), Some(entry)) = (
                    self.panes.get(&pane).and_then(|p| p.projection.current()),
                    self.boxes.iter().find(|b| b.pane == pane),
                ) {
                    return session.browse.heading(snapshot, entry.area.width);
                }
            }
        }
        if matches!(self.browse, BrowsePhase::Returning { .. }) && self.active == Some(pane) {
            return "LIVE…".into();
        }
        let (lead, label) = if self.arrangement_stopped_selection == Some(pane) {
            ("> ", "selected stopped")
        } else if self.active == Some(pane) {
            ("> ", "active")
        } else if self.panes.contains_key(&pane) {
            ("", "terminal")
        } else if self.connection.selection.is_terminal(pane) {
            ("", "stopped")
        } else {
            ("", "app")
        };
        let name = self
            .connection
            .pane_labels
            .get(&pane)
            .and_then(Option::as_deref)
            .filter(|s| !s.trim().is_empty());
        let osc_title = self
            .panes
            .get(&pane)
            .and_then(|p| p.projection.current())
            .map(|s| s.header.title().trim())
            .filter(|s| !s.is_empty());
        let fallback_cwd = self
            .connection
            .graph_metadata()
            .snapshot()
            .workspaces
            .iter()
            .flat_map(|w| w.tabs.iter())
            .flat_map(|t| t.panes.iter())
            .find(|p| p.id == pane)
            .and_then(|p| p.content.terminal())
            .map(|(cwd, _)| cwd)
            .filter(|s| !s.is_empty());
        if let Some(name) = name {
            if let Some(title) = osc_title {
                format!("{name} · {title}")
            } else {
                name.to_owned()
            }
        } else if let Some(title) = osc_title {
            title.to_owned()
        } else if let Some(cwd) = fallback_cwd {
            cwd.to_owned()
        } else {
            format!("{lead}{} {label}", &pane.simple().to_string()[..8])
        }
    }

    async fn draw_graphics_frame_once(
        &mut self,
        pending: Option<Stamp>,
        deadline: Instant,
    ) -> Result<Option<Exit>, Error> {
        use std::fmt::Write;
        let terminal = self.terminal;
        let size = terminal.size().map_err(|_| Error::TerminalIo)?;
        let mode = terminal.image_mode();
        let pane_update = pending.filter(|_| {
            matches!(
                mode,
                graphics::GraphicsMode::Kitty
                    | graphics::GraphicsMode::HalfBlock
                    | graphics::GraphicsMode::Text
            ) && !terminal.has_sixel()
        });
        let mut bodies = Vec::new();
        for entry in &self.boxes {
            if pane_update.is_some_and(|stamp| stamp.target.pane_id != entry.pane) {
                continue;
            }
            if let Some(pane) = self.panes.get(&entry.pane) {
                if let Some(snapshot) = pane.projection.current() {
                    let eligible = pane.acknowledged == Some(snapshot.sequence())
                        || pending.is_some_and(|stamp| {
                            stamp.target == pane.target && stamp.sequence == snapshot.sequence()
                        });
                    if eligible {
                        bodies.push(
                            visible_body_with_viewport(
                                snapshot,
                                entry
                                    .area
                                    .pane_body_with_statusline(self.pane_statusline_active(entry.pane)),
                                self.viewport_for(entry.pane, snapshot),
                            ),
                        );
                    }
                }
            }
        }
        let scope = pane_update.map_or(ImageScope::Screen, |stamp| ImageScope::Pane(stamp.target));
        let plan = graphics::plan(mode, &bodies, &terminal.free_kitty_ids(scope));
        let owners = plan
            .marks
            .iter()
            .map(|mark| (mark.target, mark.kitty_ids.clone()))
            .collect();
        drop(bodies);
        let guard = tokio::time::timeout_at(deadline, terminal.frame_writer())
            .await
            .map_err(|_| Error::ProjectionTimeout)?;
        let (prefix, token) = terminal
            .begin_frame(scope, plan.kitty_ids, plan.paints_sixel)
            .map_err(|_| Error::TerminalIo)?;
        let result = async {
            let waiting_panes: Vec<Uuid> = self
                .connection
                .visible_waiting_rows()
                .iter()
                .map(|r| r.target.pane_id)
                .collect();
            let mut heading = if pane_update.is_some() {
                if self.native_cursor() {
                    String::from("\x1b[?25l")
                } else {
                    String::new()
                }
            } else {
                let status = self.heading();
                crate::screen::set_single_pane_tab(self.boxes.len() <= 1);
                let chrome = TabBarChrome {
                    workspace_label: &self.connection.selection.workspace_label,
                    tabs: &self.connection.selection.tabs,
                    active_tab: self.connection.selection.scope.tab,
                    zoomed: self.connection.selection.zoom.is_some(),
                    mode_badge: self.current_mode_badge(),
                    tab_scroll: self.tab_scroll,
                    status: &status,
                };
                let clear_screen = crate::screen::pane_gaps_enabled()
                    || !self.boxes.iter().all(|entry| {
                        self.panes.get(&entry.pane).is_some_and(|pane| {
                            pane.projection.current().is_some_and(|snapshot| {
                                pane.acknowledged == Some(snapshot.sequence())
                                    || pending.is_some_and(|stamp| {
                                        stamp.target == pane.target
                                            && stamp.sequence == snapshot.sequence()
                                    })
                            })
                        })
                    });
                let mut out =
                    clear_and_tab_bar_chrome(size, &chrome, self.cursor_mode, clear_screen);
                let (sidebar_area, _, footer_row) = chrome_regions(size);
                if let Some(sb) = sidebar_area {
                    let sidebar_panes = self.sidebar_pane_entries();
                    let ws_states = self.workspace_agent_states(&waiting_panes);
                    paint_sidebar(
                        &mut out,
                        sb,
                        &self.connection.selection.workspaces,
                        self.connection.selection.scope.workspace,
                        &sidebar_panes,
                        self.active,
                        &waiting_panes,
                        self.connection.agent_display_states(),
                        &ws_states,
                    );
                }
                if let Some(fr) = footer_row {
                    paint_system_footer(&mut out, size, fr, self.boxes.len());
                }
                crate::screen::paint_pane_dividers(&mut out, &self.boxes, self.active);
                out
            };
            let zoomed = self.connection.selection.zoom.is_some();
            for entry in &self.boxes {
                if pane_update.is_some_and(|stamp| stamp.target.pane_id != entry.pane) {
                    continue;
                }
                if pane_update.is_some() {
                    let _ = write!(
                        heading,
                        "\x1b[{};{}H\x1b[{}X",
                        entry.area.row + 1,
                        entry.area.column + 1,
                        entry.area.width
                    );
                }
                let title = self.pane_heading_text(entry.pane);
                let focused = self.active == Some(entry.pane);
                let state = if waiting_panes.contains(&entry.pane) {
                    Some(crate::screen::AgentDisplayState::Blocked)
                } else {
                    self.connection
                        .agent_display_states()
                        .get(&entry.pane)
                        .copied()
                };
                let meta = self.connection.pane_agent_meta(entry.pane);
                let statusline_on = crate::screen::pane_statusline_enabled()
                    && (state.is_some() || meta.is_some());
                let body = entry.area.pane_body_with_statusline(statusline_on);
                let cropped = self
                    .panes
                    .get(&entry.pane)
                    .and_then(|p| p.projection.current())
                    .is_some_and(|s| s.header.cols > body.width || s.header.rows > body.height);
                pane_frame_heading(
                    &mut heading,
                    entry.area,
                    &title,
                    focused,
                    zoomed,
                    state,
                    cropped,
                    meta.map(|m| m.kind.as_str()),
                    meta.is_some_and(|m| m.session_id.is_some()),
                );
                crate::screen::paint_pane_statusline(
                    &mut heading,
                    entry.area,
                    &title,
                    focused,
                    state,
                    meta,
                    statusline_on,
                );
            }
            let mut frame = String::with_capacity(heading.len() + 4096);
            frame.push_str("\x1b[?2026h");
            frame.push_str(&prefix);
            frame.push_str(&heading);
            for index in 0..self.boxes.len() {
                let entry = self.boxes[index];
                if pane_update.is_some_and(|stamp| stamp.target.pane_id != entry.pane) {
                    continue;
                }
                if let Some(pane) = self.panes.get(&entry.pane) {
                    if let Some(snapshot) = pane.projection.current() {
                        let eligible = pane.acknowledged == Some(snapshot.sequence())
                            || pending.is_some_and(|stamp| {
                                stamp.target == pane.target && stamp.sequence == snapshot.sequence()
                            });
                        if eligible {
                            let visible = visible_body_with_viewport(
                                snapshot,
                                entry
                                    .area
                                    .pane_body_with_statusline(self.pane_statusline_active(entry.pane)),
                                self.viewport_for(entry.pane, snapshot),
                            );
                            pane_body_visible(
                                &mut frame,
                                &visible,
                                self.highlight_cursor(entry.pane),
                            )?;
                        }
                    }
                }
            }
            for mark in &plan.marks {
                for &(column, row) in &mark.cells {
                    let _ = write!(frame, "\x1b[0m\x1b[{};{}H*", row + 1, column + 1);
                }
                if mark.heading {
                    if let Some(entry) = self
                        .boxes
                        .iter()
                        .find(|entry| entry.pane == mark.target.pane_id)
                    {
                        if super::heading_width(
                            &self.pane_heading_text(entry.pane),
                            entry.area.width,
                        ) < entry.area.width
                        {
                            let _ = write!(
                                frame,
                                "\x1b[0m\x1b[{};{}H*",
                                entry.area.row + 1,
                                entry.area.column + entry.area.width
                            );
                        }
                    }
                }
            }
            frame.push_str(&plan.output);
            if let Some(drag) = self.pane_drag
                && drag.moved
                && let Some(target_box) = self.boxes.iter().copied().find(|entry| {
                    entry.pane != drag.pane_id
                        && drag.last_x >= entry.area.column
                        && drag.last_x < entry.area.column + entry.area.width
                        && drag.last_y >= entry.area.row
                        && drag.last_y < entry.area.row + entry.area.height
                })
            {
                let zone =
                    crate::tab_layout::drop_zone_at(target_box.area, drag.last_x, drag.last_y);
                crate::screen::paint_drop_zone(&mut frame, target_box.area, zone);
            }
            if crate::screen::notify_toast_enabled()
                && let Some(msg) = self
                    .signals
                    .input
                    .as_ref()
                    .and_then(Interactive::priority_notice)
            {
                crate::screen::paint_floating_toast(&mut frame, size, msg);
            }
            if self.onboarding_open {
                crate::screen::paint_onboarding_modal(&mut frame, size);
            }
            if let Some(menu) = self.context_menu {
                crate::screen::paint_context_menu(
                    &mut frame,
                    size,
                    menu.x,
                    menu.y,
                    menu.kind.title(),
                    menu.kind.items(),
                    menu.selected,
                );
            }
            let mut ime_anchor = String::new();
            if self.native_cursor() {
                if let Some(stamp) =
                    pending.filter(|stamp| self.active == Some(stamp.target.pane_id))
                {
                    if let (Some(entry), Some(snapshot)) = (
                        self.boxes
                            .iter()
                            .find(|entry| entry.pane == stamp.target.pane_id),
                        self.panes
                            .get(&stamp.target.pane_id)
                            .and_then(|pane| pane.projection.current()),
                    ) {
                        self.place_cursor_for(&mut ime_anchor, entry.pane, snapshot, entry.area);
                    }
                } else {
                    self.place_painted_cursor(&mut ime_anchor);
                }
            }
            frame.push_str(&ime_anchor);
            frame.push_str("\x1b[?2026l");
            // Repeat cursor CUP after closing DEC 2026 so IME candidate windows anchor accurately (herdr Screen.ts).
            if !ime_anchor.is_empty() {
                frame.push_str(&ime_anchor);
            }
            self.write_graphics_piece(&guard, &frame, deadline).await
        }
        .await;
        drop(guard);
        let same_size = terminal
            .size()
            .is_ok_and(|now| now.columns == size.columns && now.rows == size.rows);
        if matches!(&result, Ok(None)) && same_size && Instant::now() < deadline {
            terminal.finish_frame(token, owners);
            terminal
                .flush_resize_query()
                .map_err(|_| Error::TerminalIo)?;
            return result;
        }
        terminal.abort_frame(token);
        if !same_size && !self.signals.frame_resized {
            terminal.resized().await.map_err(|_| Error::TerminalIo)?;
            self.signals.frame_resized = true;
        }
        terminal
            .cleanup_images()
            .await
            .map_err(|_| Error::TerminalIo)?;
        match result {
            Ok(None) => Err(Error::ProjectionTimeout),
            other => other,
        }
    }

    async fn write_graphics_piece(
        &mut self,
        guard: &tokio::sync::MutexGuard<'_, ()>,
        output: &str,
        deadline: Instant,
    ) -> Result<Option<Exit>, Error> {
        let terminal = self.terminal;
        let downgraded;
        let payload = if crate::screen::use_256_color() {
            downgraded = crate::screen::downgrade_truecolor_sgr(output);
            downgraded.as_bytes()
        } else {
            output.as_bytes()
        };
        let draw = async {
            let write = terminal.write_frame_part(guard, payload);
            tokio::pin!(write);
            tokio::select! {
                biased;
                event = self.connection.receive(), if self.queued.is_empty() => {
                    self.queued.push_back(event?);
                    write.await
                }
                result = &mut write => result,
            }
            .map_err(|_| Error::TerminalIo)
        };
        self.signals
            .guard_frame(terminal, async {
                tokio::select! {
                    biased;
                    _ = sleep_until(deadline) => Err(Error::ProjectionTimeout),
                    result = draw => result,
                }
            })
            .await
    }

    async fn finish_switch(&mut self) -> Result<Option<Exit>, Error> {
        if self.signals.restore_by.is_none() || !self.connection.is_settled() {
            return Ok(None);
        }
        if let Some(transition) = self
            .resume_transition
            .as_ref()
            .filter(|transition| !transition.selected)
        {
            let source = transition.source;
            let child = transition.child;
            let valid = transition.valid()
                && self.active.is_none()
                && self.connection.selection.scope.workspace == child.workspace_id
                && self.connection.selection.scope.tab == child.tab_id
                && self
                    .connection
                    .targets()
                    .any(|target| target.pane_id == child.pane_id && target.run_id == child.run_id)
                && self
                    .endpoint
                    .verify_history_source(source, self.session)
                    .await
                    .unwrap_or(false)
                && self
                    .resume_transition
                    .as_ref()
                    .is_some_and(history::Transition::valid);
            if valid {
                // AddTab already committed the child's focus. A second write here
                // could overwrite a selection made by another client in the meantime.
                self.focus_after_draw = None;
                if let Some(transition) = self.resume_transition.as_mut() {
                    transition.selected = true;
                }
            } else {
                let origin = self
                    .resume_transition
                    .take()
                    .expect("resume transition")
                    .origin;
                self.focus_after_draw = None;
                return Box::pin(self.restore_history_uncertain(
                    origin,
                    "Resume launched; child selection not confirmed",
                ))
                .await;
            }
        }
        if self
            .resume_transition
            .as_ref()
            .is_some_and(|transition| !transition.valid())
        {
            let origin = self
                .resume_transition
                .take()
                .expect("resume transition")
                .origin;
            self.focus_after_draw = None;
            return Box::pin(self.restore_history_uncertain(
                origin,
                "Resume launched; child selection not confirmed",
            ))
            .await;
        }
        if let Some(pane) = self.focus_after_draw {
            let endpoint = self.endpoint;
            let session = self.session;
            let (connection, mut focus) = self.connection.focus_request(pane)?;
            focus.waiting_notice_id = self
                .focus_waiting_notice
                .map(|notice| notice.notice.notice_id);
            let exit = self
                .signals
                .guard(self.terminal, async {
                    let save = endpoint.save_tab_focus(session, connection, &focus);
                    tokio::pin!(save);
                    tokio::select! {
                        biased;
                        event = self.connection.receive(), if self.queued.is_empty() => {
                            self.queued.push_back(event?);
                            save.await.map_err(Error::from)
                        }
                        result = &mut save => result.map_err(Error::from),
                    }
                })
                .await;
            let exit = match exit {
                Err(Error::Connection(connection::Error::TabUnavailable))
                    if self.focus_waiting_notice.is_some() =>
                {
                    self.focus_after_draw = None;
                    self.focus_waiting_notice = None;
                    self.waiting_handoff = false;
                    let origin = self
                        .waiting_origin
                        .take()
                        .ok_or(connection::Error::Protocol)?;
                    return Box::pin(
                        self.restore_history_uncertain(origin, "Notification no longer current"),
                    )
                    .await;
                }
                result => result?,
            };
            if exit.is_some() {
                return Ok(exit);
            }
            self.focus_after_draw = None;
        }
        if let Some(notice) = self.focus_waiting_notice {
            if !self.queued.is_empty() {
                return Ok(None);
            }
            match self.connection.waiting_current(notice) {
                None => return Ok(None),
                Some(false) => {
                    self.focus_waiting_notice = None;
                    self.waiting_handoff = false;
                    let origin = self
                        .waiting_origin
                        .take()
                        .ok_or(connection::Error::Protocol)?;
                    return Box::pin(
                        self.restore_history_uncertain(origin, "Notification no longer current"),
                    )
                    .await;
                }
                Some(true) => {
                    self.focus_waiting_notice = None;
                    self.waiting_origin = None;
                }
            }
        }
        let final_runs_current = if let Some(transition) = self.resume_transition.as_ref() {
            let source = transition.source;
            let child = transition.child;
            let child = sodashitsu_management_client::agent_fork::Location::new(
                child.workspace_id,
                child.pane_id,
                child.run_id,
            );
            transition.valid()
                && history_queue_safe(&self.queued)
                && self
                    .panes
                    .values()
                    .all(|pane| !pane.projection.has_pending())
                && self
                    .endpoint
                    .verify_history_source(source, self.session)
                    .await
                    .unwrap_or(false)
                && match child {
                    Some(child) => self
                        .endpoint
                        .verify_history_source(child, self.session)
                        .await
                        .unwrap_or(false),
                    None => false,
                }
                && self
                    .resume_transition
                    .as_ref()
                    .is_some_and(history::Transition::valid)
                && history_queue_safe(&self.queued)
                && self
                    .panes
                    .values()
                    .all(|pane| !pane.projection.has_pending())
        } else {
            true
        };
        let show_resumed = match self.resume_transition.as_ref() {
            Some(transition) if final_runs_current && transition.valid() && transition.selected => {
                self.active = Some(transition.child.pane_id);
                self.arrangement_stopped_selection = None;
                self.require_pane_choice = false;
                true
            }
            Some(_) => {
                let origin = self
                    .resume_transition
                    .take()
                    .expect("resume transition")
                    .origin;
                return Box::pin(self.restore_history_uncertain(
                    origin,
                    "Resume launched; child selection not confirmed",
                ))
                .await;
            }
            None => false,
        };
        self.resume_transition = None;
        self.signals.restore_by = None;
        self.worktree_entry = None;
        if !show_resumed
            && !self.waiting_handoff
            && self.restoration_target_visible()
            && self.owner().is_some()
        {
            self.invalidate_frame();
            self.restore_witness_pending = self.owner();
            self.publish_frame()?;
        }
        self.resume_input()?;
        if show_resumed || self.waiting_handoff {
            self.waiting_handoff = false;
            return self.redraw().await;
        }
        Ok(None)
    }

    async fn write(
        &mut self,
        output: &str,
        initial_deadline: Option<Instant>,
    ) -> Result<Option<Exit>, Error> {
        if output.is_empty() {
            return Ok(None);
        }
        let terminal = self.terminal;
        let limit = Instant::now() + SEND_TIME;
        let deadline = initial_deadline.map_or(limit, |initial| initial.min(limit));
        if Instant::now() >= deadline {
            return Err(Error::ProjectionTimeout);
        }
        // Bracket frame writes with DEC Mode 2026 Synchronized Output so terminals
        // commit the complete frame atomically without flicker or tearing.
        let downgraded;
        let payload = if crate::screen::use_256_color() {
            downgraded = crate::screen::downgrade_truecolor_sgr(output);
            downgraded.as_str()
        } else {
            output
        };
        let mut synced = Vec::with_capacity(payload.len() + 32);
        synced.extend_from_slice(b"\x1b[?2026h");
        synced.extend_from_slice(payload.as_bytes());
        synced.extend_from_slice(b"\x1b[?2026l");
        // Repeat trailing cursor CUP after closing DEC 2026 so IME candidate windows anchor accurately.
        // Strip trailing DECTCEM (`\x1b[?25h`) emitted by `pane_cursor_visible` so CUP is found.
        let trimmed = payload.strip_suffix("\x1b[?25h").unwrap_or(payload);
        if let Some(esc_pos) = trimmed.rfind("\x1b[") {
            let tail = &trimmed[esc_pos..];
            if tail.ends_with('H')
                && tail.len() <= 20
                && tail[2..tail.len() - 1]
                    .bytes()
                    .all(|b| b.is_ascii_digit() || b == b';')
            {
                synced.extend_from_slice(tail.as_bytes());
            }
        }
        let draw = async {
            let write = terminal.write(&synced);
            tokio::pin!(write);
            tokio::select! {
                biased;
                event = self.connection.receive(), if self.queued.is_empty() => {
                    self.queued.push_back(event?);
                    write.await
                }
                result = &mut write => result,
            }
            .map_err(|_| Error::TerminalIo)
        };
        self.signals
            .guard(terminal, async {
                tokio::select! {
                    biased;
                    _ = sleep_until(deadline) => Err(Error::TerminalIo),
                    result = draw => result,
                }
            })
            .await
    }
}

async fn write_then_ack<T>(
    context: &mut T,
    stamp: Stamp,
    frame: &str,
    write: impl AsyncFnOnce(&mut T, Stamp, &str) -> Result<Option<Exit>, Error>,
    ack: impl AsyncFnOnce(&mut T, Stamp) -> Result<Option<Exit>, Error>,
) -> Result<Option<Exit>, Error> {
    if let Some(exit) = write(context, stamp, frame).await? {
        return Ok(Some(exit));
    }
    ack(context, stamp).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use tokio::sync::oneshot;

    #[tokio::test]
    async fn graphics_frame_writes_the_tty_tail_before_acknowledging() {
        use rustix::fs::{OFlags, fcntl_setfl};
        let pair = rustix_openpty::openpty(None, None).unwrap();
        fcntl_setfl(&pair.controller, OFlags::NONBLOCK).unwrap();
        fcntl_setfl(&pair.user, OFlags::NONBLOCK).unwrap();
        let terminal = Terminal::test_terminal(pair.user).unwrap();
        let target = Target {
            pane_id: Uuid::from_u128(41),
            run_id: Uuid::from_u128(42),
        };
        let stamp = Stamp {
            target,
            sequence: 1,
        };
        let (_, token) = terminal
            .begin_frame(ImageScope::Pane(target), vec![2], false)
            .unwrap();
        let mut frame = "x".repeat(256 * 1024);
        let tail = b"\x1b[7;16H\x1b[?25h";
        frame.push_str(std::str::from_utf8(tail).unwrap());
        let acked = Cell::new(false);
        let mut context = ();
        let render = write_then_ack(
            &mut context,
            stamp,
            &frame,
            async |_, _, output| {
                let guard = terminal.frame_writer().await;
                terminal
                    .write_frame_part(&guard, output.as_bytes())
                    .await
                    .map_err(|_| Error::TerminalIo)?;
                drop(guard);
                terminal.finish_frame(token, vec![(target, vec![2])]);
                Ok(None)
            },
            async |_, _| {
                acked.set(true);
                Ok(None)
            },
        );
        tokio::pin!(render);
        tokio::select! {
            _ = &mut render => panic!("the undrained PTY unexpectedly accepted the frame"),
            _ = tokio::time::sleep(Duration::from_millis(20)) => {},
        }
        assert!(!acked.get());
        let mut output = Vec::new();
        let mut done = false;
        loop {
            let mut bytes = [0; 8192];
            match rustix::io::read(&pair.controller, &mut bytes) {
                Ok(length) => output.extend_from_slice(&bytes[..length]),
                Err(error) if error == rustix::io::Errno::AGAIN => {}
                Err(error) => panic!("PTY read: {error}"),
            }
            if output.windows(tail.len()).any(|window| window == tail) {
                break;
            }
            tokio::select! {
                result = &mut render => { result.unwrap(); done = true; break; },
                _ = tokio::time::sleep(Duration::from_millis(1)) => {},
            }
        }
        if !done {
            render.await.unwrap();
        }
        // The kernel may report the write complete just before the controller drains its tail.
        while !output.windows(tail.len()).any(|window| window == tail) {
            let mut bytes = [0; 8192];
            if let Ok(length) = rustix::io::read(&pair.controller, &mut bytes) {
                output.extend_from_slice(&bytes[..length]);
            } else {
                tokio::task::yield_now().await;
            }
        }
        assert!(acked.get());
    }

    #[test]
    fn history_admission_rejects_queued_run_events() {
        let mut queue = VecDeque::new();
        assert!(history_queue_safe(&queue));
        queue.push_back(TabEvent::QuestionChanged);
        assert!(history_queue_safe(&queue));
        queue.push_back(TabEvent::InputReply(
            tokio_tungstenite::tungstenite::Utf8Bytes::from_static("{}"),
        ));
        assert!(!history_queue_safe(&queue));
    }

    #[test]
    fn frame_queue_allows_another_pane_but_rejects_same_owner_or_pause() {
        use crate::projection::FrameKind;
        let first = Target {
            pane_id: Uuid::from_u128(1),
            run_id: Uuid::from_u128(2),
        };
        let other = Target {
            pane_id: Uuid::from_u128(3),
            run_id: Uuid::from_u128(4),
        };
        let mut queue = VecDeque::from([TabEvent::Frame(
            other,
            FrameKind::TerminalBegin,
            "{}".into(),
        )]);
        assert!(frame_queue_safe(&queue, first));
        queue.push_back(TabEvent::Frame(
            first,
            FrameKind::TerminalBegin,
            "{}".into(),
        ));
        assert!(!frame_queue_safe(&queue, first));
        queue.pop_back();
        queue.push_back(TabEvent::ProjectionsPaused);
        assert!(!frame_queue_safe(&queue, first));
    }

    #[tokio::test]
    async fn graphics_frame_failure_or_signal_never_acknowledges() {
        let stamp = Stamp {
            target: Target {
                pane_id: Uuid::from_u128(11),
                run_id: Uuid::from_u128(12),
            },
            sequence: 1,
        };
        for signal in [false, true] {
            let acked = Cell::new(false);
            let mut context = ();
            let result = write_then_ack(
                &mut context,
                stamp,
                "partial",
                async |_, _, _| {
                    if signal {
                        Ok(Some(Exit::Signal))
                    } else {
                        Err(Error::ProjectionTimeout)
                    }
                },
                async |_, _| {
                    acked.set(true);
                    Ok(None)
                },
            )
            .await;
            if signal {
                assert!(matches!(result, Ok(Some(Exit::Signal))));
            } else {
                assert!(matches!(result, Err(Error::ProjectionTimeout)));
            }
            assert!(!acked.get());
        }
    }

    #[tokio::test]
    async fn ack_waits_for_the_cursor_tail_of_the_same_frame() {
        let stamp = Stamp {
            target: Target {
                pane_id: Uuid::from_u128(1),
                run_id: Uuid::from_u128(2),
            },
            sequence: 3,
        };
        let caret = "\x1b[7;16H\x1b[?25h";
        let frame = format!("pane body{caret}");
        let (started, mut entered) = oneshot::channel();
        let (release, unblocked) = oneshot::channel();
        let written = Cell::new(false);
        let acked = Cell::new(None);
        let mut context = ();
        let written_ref = &written;
        let render = write_then_ack(
            &mut context,
            stamp,
            &frame,
            async move |_, received, output| {
                assert_eq!(received, stamp);
                assert!(output.ends_with(caret));
                started.send(()).unwrap();
                unblocked.await.unwrap();
                written_ref.set(true);
                Ok(None)
            },
            async |_, received| {
                assert!(written.get(), "ACK preceded the cursor write");
                acked.set(Some(received));
                Ok(None)
            },
        );
        tokio::pin!(render);
        tokio::select! {
            result = &mut render => panic!("render ended while the cursor was pending: {result:?}"),
            result = &mut entered => result.unwrap(),
        }
        assert_eq!(acked.get(), None);
        release.send(()).unwrap();
        assert!(render.await.unwrap().is_none());
        assert_eq!(acked.get(), Some(stamp));
    }
}
