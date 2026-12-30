//! Keep input local to one painted run and one request in flight.
use crate::{
    connection::{Error as ConnectionError, INPUT_REQUEST_BYTES, PendingInput},
    input::{
        Action, BranchKey, CLIPBOARD_KEY, Decoder, ForkKey, GitKey, GraphKey, HistoryKey,
        LocalWorkspaceKey, MachineKey, Overlay, PASTE_OVERHEAD, QuestionFormInput, QuestionFormKey,
        QuestionKey, ScheduleKey, TabManagementKey, ToolsPanelKey, WaitingKey, WorkspaceKey,
    },
    navigation::{Cycle, PaneDirection, TabEdit, TabMove},
    view::Error,
};
use sodashitsu_protocol::clipboard_image::MAX_PATH_BYTES;
use sodashitsu_terminal::render::InputModes;
use std::{borrow::Cow, collections::VecDeque, time::Duration};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Utf8Bytes;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Owner {
    pub(crate) realm: Option<crate::connection::machine::MachineRealm>,
    pub(crate) connection_epoch: uuid::Uuid,
    pub(crate) scope: crate::navigation::TabScope,
    pub(crate) target: sodashitsu_protocol::pane_invocation::Target,
    pub(crate) buffer: crate::scrollback::BufferKind,
}

const QUEUE_BYTES: usize = 64 * 1024;
const QUEUE_JOBS: usize = 32;
const MOUSE_JOBS: usize = 8;
const INPUT_DELAY: Duration = Duration::from_millis(5);
const REPLY_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PaneMouse {
    pub(crate) owner: Owner,
    pub(crate) stamp: crate::connection::tab::Stamp,
    pub(crate) epoch: crate::input::scrollback::DrawEpoch,
    pub(crate) event: crate::input::scrollback::OuterMouse,
    pub(crate) col: usize,
    pub(crate) row: usize,
    pub(crate) modes: InputModes,
    pub(crate) expires: Instant,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Job {
    Keys(Vec<u8>),
    Paste(Vec<u8>),
    Clipboard,
    ClipboardAlt,
    FilePaste,
    Mouse(PaneMouse),
}

impl Job {
    fn bytes(&self) -> usize {
        match self {
            Self::Keys(bytes) | Self::Paste(bytes) => bytes.len(),
            Self::Clipboard | Self::ClipboardAlt => MAX_PATH_BYTES + PASTE_OVERHEAD,
            Self::FilePaste => INPUT_REQUEST_BYTES,
            Self::Mouse(_) => 128,
        }
    }
}

pub(crate) enum LocalAction {
    Quit,
    FileToggle,
    Cycle(Cycle),
    FocusDirection(PaneDirection),
    MoveTab(TabMove),
    Workspace(WorkspaceKey),
    LocalWorkspace(Vec<LocalWorkspaceKey>),
    LocalWork(Vec<LocalWorkspaceKey>),
    LocalInspection(Vec<LocalWorkspaceKey>),
    Machine(MachineKey),
    Question(QuestionKey),
    QuestionForm(Vec<QuestionFormInput>),
    Waiting(WaitingKey),
    Fork(ForkKey),
    ForkBranch(Vec<BranchKey>),
    Schedule(Vec<ScheduleKey>),
    History(HistoryKey),
    Git(Vec<GitKey>),
    ToolsPanel(Vec<ToolsPanelKey>),
    Graph(Vec<GraphKey>),
    Window(Vec<Action>),
    EditTab(TabEdit),
    TabManagement(Vec<TabManagementKey>),
}

pub(crate) struct Interactive {
    pub(crate) decoder: Decoder,
    modes: Option<InputModes>,
    before_ready: usize,
    queue: VecDeque<Job>,
    bytes: usize,
    working_bytes: usize,
    working_mouse: bool,
    working_clipboard_alt: bool,
    waiting: Option<(PendingInput, Instant)>,
    workspace_tabs: bool,
    file_opening: bool,
    browsing: bool,
    draw_generation: u64,
    mouse_before_ready: usize,
    mouse_epoch: Option<crate::input::scrollback::DrawEpoch>,
    navigation_only: bool,
    next_input: Instant,
    notice: Option<Cow<'static, str>>,
    priority_notice: bool,
    repaint: bool,
}

impl Interactive {
    pub(crate) fn new() -> Self {
        Self {
            decoder: Decoder::default(),
            modes: None,
            before_ready: 0,
            queue: VecDeque::new(),
            bytes: 0,
            working_bytes: 0,
            working_mouse: false,
            working_clipboard_alt: false,
            waiting: None,
            workspace_tabs: false,
            file_opening: false,
            browsing: false,
            draw_generation: 0,
            mouse_before_ready: 0,
            mouse_epoch: None,
            navigation_only: false,
            next_input: Instant::now(),
            notice: None,
            priority_notice: false,
            repaint: false,
        }
    }

    pub(crate) fn is_ready(&self) -> bool {
        self.modes.is_some()
    }

    pub(crate) fn enable_workspace_tabs(&mut self) {
        self.workspace_tabs = true;
    }

    pub(crate) fn tab_management_enabled(&self) -> bool {
        self.workspace_tabs
    }

    pub(crate) fn enable_machine(&mut self) {
        self.decoder.enable_machine();
    }

    pub(crate) fn needs_navigation_readiness(&self) -> bool {
        self.workspace_tabs && !self.navigation_only && !self.is_ready()
    }

    pub(crate) fn ready_navigation_only(&mut self, pending: usize) {
        self.navigation_only = true;
        self.before_ready = pending;
    }

    pub(crate) fn file_opening(&mut self, opening: bool) {
        self.file_opening = opening;
    }

    pub(crate) fn begin_overlay(&mut self, overlay: Overlay, pending: usize) {
        self.suspend_input();
        self.decoder.set_overlay(overlay);
        self.before_ready = pending;
    }

    pub(crate) fn begin_question_form_redraw(&mut self) {
        self.decoder.begin_question_form_redraw();
    }

    pub(crate) fn finish_question_form_redraw(&mut self, unread: usize) {
        self.decoder.finish_question_form_redraw(unread);
    }

    pub(crate) fn allow_machine_reopen(&mut self) {
        self.decoder.allow_machine_reopen();
    }

    pub(crate) fn input_idle(&self) -> bool {
        self.bytes == 0 && !self.decoder.input_unfinished()
    }

    pub(crate) fn begin_switch(&mut self) {
        self.file_opening = false;
        self.suspend_input();
        self.bytes = 0;
        self.working_bytes = 0;
        self.working_mouse = false;
        self.waiting = None;
        self.next_input = Instant::now();
    }

    pub(crate) fn suspend_input(&mut self) {
        self.decoder.discard_input();
        self.browsing = false;
        self.mouse_epoch = None;
        self.mouse_before_ready = 0;
        self.decoder.invalidate_mouse_frame();
        self.decoder.set_overlay(Overlay::None);
        self.modes = None;
        self.navigation_only = false;
        self.before_ready = 0;
        self.queue.clear();
        self.bytes = self.working_bytes;
        self.notice = None;
        self.priority_notice = false;
        self.repaint = false;
    }

    pub(crate) fn switch_failed(&mut self) {
        self.set_notice(Some("pane unavailable"));
    }

    pub(crate) fn tab_switch_failed(&mut self) {
        self.set_notice(Some("tab unavailable"));
    }

    pub(crate) fn ready(&mut self, modes: &InputModes, pending: usize) {
        if !self.is_ready() {
            self.before_ready = pending;
        }
        self.modes = Some(modes.clone());
        self.navigation_only = false;
    }

    pub(crate) fn begin_browse(&mut self, pending: usize) {
        self.suspend_input();
        self.browsing = true;
        self.before_ready = pending;
    }

    pub(crate) fn quarantine_batch_tail(&mut self) {
        self.decoder.discard_input();
    }

    pub(crate) fn invalidate_mouse_frame(&mut self) {
        self.mouse_epoch = None;
        self.decoder.invalidate_mouse_frame();
    }

    pub(crate) fn next_draw_epoch(&mut self) -> Option<crate::input::scrollback::DrawEpoch> {
        self.draw_generation = self.draw_generation.checked_add(1)?;
        Some(crate::input::scrollback::DrawEpoch(self.draw_generation))
    }

    pub(crate) fn publish_mouse_frame(
        &mut self,
        epoch: crate::input::scrollback::DrawEpoch,
        pending: usize,
    ) {
        self.mouse_epoch = Some(epoch);
        self.mouse_before_ready = pending;
        if pending == 0 {
            self.decoder.publish_mouse_frame(epoch);
        } else {
            self.decoder.invalidate_mouse_frame();
        }
    }

    /// Preserve physical-read order for Viewer boundary arbitration.
    pub(crate) fn read_batch(&mut self, bytes: &[u8]) -> Vec<Action> {
        if self.file_opening {
            return self
                .decoder
                .feed_batch(bytes, true, Instant::now())
                .into_iter()
                .filter_map(|action| match action {
                    Action::Quit | Action::FileToggle => Some(action),
                    Action::Key(bytes) if bytes == b"\x1b" => Some(Action::FileToggle),
                    _ => None,
                })
                .collect();
        }
        let now = Instant::now();
        let mut actions = Vec::new();
        for byte in bytes {
            let ready = if self.before_ready != 0 {
                self.before_ready -= 1;
                false
            } else {
                self.is_ready()
                    || self.browsing
                    || self.navigation_only
                    || self.decoder.overlay_open()
            };
            let mouse_blocked = self.mouse_before_ready != 0;
            if mouse_blocked {
                self.mouse_before_ready -= 1;
                self.decoder.invalidate_mouse_frame();
            } else if let Some(epoch) = self.mouse_epoch {
                self.decoder.publish_mouse_frame(epoch);
            }
            actions.extend(
                self.decoder
                    .feed_batch(std::slice::from_ref(byte), ready, now),
            );
        }
        if self.mouse_before_ready == 0
            && let Some(epoch) = self.mouse_epoch
        {
            self.decoder.publish_mouse_frame(epoch);
        }
        actions
    }

    pub(crate) fn expire_batch(&mut self) -> Vec<Action> {
        let actions = self.decoder.expire(Instant::now());
        if !self.file_opening {
            return actions;
        }
        actions
            .into_iter()
            .filter_map(|action| match action {
                Action::Quit | Action::FileToggle => Some(action),
                Action::Key(bytes) if bytes == b"\x1b" => Some(Action::FileToggle),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn route_batch_action(&mut self, action: Action) -> Option<LocalAction> {
        self.route(vec![action])
    }

    pub(crate) fn read(&mut self, bytes: &[u8]) -> Option<LocalAction> {
        if self.file_opening {
            let actions = self.read_batch(bytes);
            return self.route(actions);
        }
        if self.workspace_tabs && !self.decoder.overlay_open() {
            let actions = self.read_batch(bytes);
            if let Some(index) = actions.iter().position(|a| *a == Action::FileToggle) {
                for action in actions.into_iter().take(index) {
                    if let Some(local) = self.route(vec![action]) {
                        self.quarantine_batch_tail();
                        return Some(local);
                    }
                }
                self.quarantine_batch_tail();
                self.file_opening = true;
                return Some(LocalAction::FileToggle);
            }
            return self.route(actions);
        }
        let now = Instant::now();
        let close_overlay = self.decoder.tab_management_close_open();
        let before_ready = self.before_ready.min(bytes.len());
        if before_ready != 0 {
            self.before_ready -= before_ready;
            let previous = self.decoder.feed(&bytes[..before_ready], false, now);
            if let Some(action) = self.route(previous) {
                return Self::guard_physical_close(Some(action), close_overlay, bytes);
            }
        }
        let eligible =
            self.is_ready() || self.browsing || self.navigation_only || self.decoder.overlay_open();
        let actions = self.decoder.feed(&bytes[before_ready..], eligible, now);
        let result = self.route(actions);
        Self::guard_physical_close(result, close_overlay, bytes)
    }

    fn guard_physical_close(
        mut action: Option<LocalAction>,
        close_overlay: bool,
        bytes: &[u8],
    ) -> Option<LocalAction> {
        if close_overlay
            && bytes != b"y"
            && let Some(LocalAction::TabManagement(keys)) = action.as_mut()
            && keys.len() == 1
            && matches!(&keys[0], TabManagementKey::Key(key) if key == b"y")
        {
            keys.push(TabManagementKey::Invalid);
        }
        action
    }

    pub(crate) fn expire(&mut self) -> Option<LocalAction> {
        let actions = self.expire_batch();
        self.route(actions)
    }

    fn route(&mut self, actions: Vec<Action>) -> Option<LocalAction> {
        if actions.contains(&Action::Machine(MachineKey::Open)) && self.workspace_tabs {
            self.begin_switch();
            return Some(LocalAction::Machine(MachineKey::Open));
        }
        if actions.contains(&Action::Quit) {
            return Some(LocalAction::Quit);
        }
        if self.decoder.local_workspace_open()
            || self.decoder.local_work_open()
            || self.decoder.local_inspection_open()
        {
            let inspection = self.decoder.local_inspection_open();
            let local_work = self.decoder.local_work_open();
            let keys: Vec<_> = actions
                .into_iter()
                .filter_map(|action| match action {
                    Action::LocalWorkspace(key) => Some(key),
                    Action::LocalWork(key) => Some(key),
                    Action::LocalInspection(key) => Some(key),
                    Action::Paste(bytes) => Some(LocalWorkspaceKey::Paste(bytes)),
                    Action::PasteLimit | Action::PasteInvalid => {
                        Some(LocalWorkspaceKey::InvalidPaste)
                    }
                    _ => None,
                })
                .collect();
            return (!keys.is_empty()).then(|| {
                if inspection {
                    LocalAction::LocalInspection(keys)
                } else if local_work {
                    LocalAction::LocalWork(keys)
                } else {
                    LocalAction::LocalWorkspace(keys)
                }
            });
        }
        if self.decoder.graph_window_open() {
            return (!actions.is_empty()).then_some(LocalAction::Window(actions));
        }
        if self.decoder.tab_management_open() {
            let keys: Vec<_> = actions
                .into_iter()
                .filter_map(|action| match action {
                    Action::TabManagement(key) => Some(key),
                    Action::Paste(bytes) => Some(TabManagementKey::Paste(bytes)),
                    Action::PasteLimit | Action::PasteInvalid => Some(TabManagementKey::Invalid),
                    _ => None,
                })
                .collect();
            return (!keys.is_empty()).then_some(LocalAction::TabManagement(keys));
        }
        if self.decoder.git_open() {
            let keys: Vec<_> = actions
                .into_iter()
                .filter_map(|action| match action {
                    Action::Git(key) => Some(key),
                    _ => None,
                })
                .collect();
            return (!keys.is_empty()).then_some(LocalAction::Git(keys));
        }
        if self.decoder.tools_panel_open() {
            let keys: Vec<_> = actions
                .into_iter()
                .filter_map(|action| match action {
                    Action::ToolsPanel(key) => Some(key),
                    Action::Mouse(mouse) => Some(ToolsPanelKey::Mouse(mouse)),
                    _ => None,
                })
                .collect();
            return (!keys.is_empty()).then_some(LocalAction::ToolsPanel(keys));
        }
        if self.decoder.graph_open() {
            let keys: Vec<_> = actions
                .into_iter()
                .filter_map(|action| match action {
                    Action::Graph(key) => Some(key),
                    Action::Paste(bytes) => Some(GraphKey::Paste(bytes)),
                    Action::PasteLimit | Action::PasteInvalid => Some(GraphKey::InvalidPaste),
                    Action::Mouse(mouse) => Some(GraphKey::Mouse(mouse)),
                    _ => None,
                })
                .collect();
            return (!keys.is_empty()).then_some(LocalAction::Graph(keys));
        }
        if self.decoder.question_form_open() {
            let keys: Vec<_> = actions
                .into_iter()
                .filter_map(|action| match action {
                    Action::QuestionForm(key) => Some(QuestionFormInput { key, fresh: true }),
                    Action::StaleQuestionForm(key) => Some(QuestionFormInput { key, fresh: false }),
                    Action::Paste(bytes) => Some(QuestionFormInput {
                        key: String::from_utf8(bytes)
                            .map_or(QuestionFormKey::InvalidPaste, QuestionFormKey::Paste),
                        fresh: true,
                    }),
                    Action::PasteLimit | Action::PasteInvalid => Some(QuestionFormInput {
                        key: QuestionFormKey::InvalidPaste,
                        fresh: true,
                    }),
                    _ => None,
                })
                .collect();
            return (!keys.is_empty()).then_some(LocalAction::QuestionForm(keys));
        }
        if self.decoder.schedule_editing() {
            let keys: Vec<_> = actions
                .into_iter()
                .filter_map(|action| match action {
                    Action::Schedule(key) => Some(key),
                    Action::Paste(bytes) => Some(
                        String::from_utf8(bytes)
                            .map_or(ScheduleKey::InvalidPaste, ScheduleKey::Paste),
                    ),
                    Action::PasteLimit | Action::PasteInvalid => Some(ScheduleKey::InvalidPaste),
                    _ => None,
                })
                .collect();
            return (!keys.is_empty()).then_some(LocalAction::Schedule(keys));
        }
        if self.decoder.branch_editing() {
            let keys: Vec<_> = actions
                .into_iter()
                .filter_map(|action| match action {
                    Action::ForkBranch(key) => Some(key),
                    Action::Paste(bytes) => {
                        Some(String::from_utf8(bytes).map_or(BranchKey::Invalid, BranchKey::Insert))
                    }
                    Action::PasteLimit | Action::PasteInvalid => Some(BranchKey::Invalid),
                    _ => None,
                })
                .collect();
            return (!keys.is_empty()).then_some(LocalAction::ForkBranch(keys));
        }
        for action in actions {
            if action == Action::FileToggle {
                if self.workspace_tabs {
                    return Some(LocalAction::FileToggle);
                }
                continue;
            }
            if let Action::TabManagement(key) = action {
                if !self.workspace_tabs
                    && matches!(
                        key,
                        TabManagementKey::PaneRename
                            | TabManagementKey::PaneClose
                            | TabManagementKey::PaneArrange
                            | TabManagementKey::PaneTransfer
                    )
                {
                    self.set_priority_notice(Some(std::borrow::Cow::Borrowed(
                        "Pane management is available in local normal soda",
                    )));
                    continue;
                }
                return Some(LocalAction::TabManagement(vec![key]));
            }
            if let Action::LocalWorkspace(key) = action {
                if self.workspace_tabs {
                    self.quarantine_batch_tail();
                    return Some(LocalAction::LocalWorkspace(vec![key]));
                }
                continue;
            }
            if let Action::LocalInspection(key) = action {
                if self.workspace_tabs {
                    self.quarantine_batch_tail();
                    return Some(LocalAction::LocalInspection(vec![key]));
                }
                continue;
            }
            if let Action::LocalWork(key) = action {
                if self.workspace_tabs {
                    self.quarantine_batch_tail();
                    return Some(LocalAction::LocalWork(vec![key]));
                }
                continue;
            }
            if let Action::Git(key) = action {
                if self.workspace_tabs {
                    return Some(LocalAction::Git(vec![key]));
                }
                continue;
            }
            if let Action::ToolsPanel(key) = action {
                if self.workspace_tabs {
                    return Some(LocalAction::ToolsPanel(vec![key]));
                }
                continue;
            }
            if let Action::Graph(key) = action {
                if self.workspace_tabs {
                    return Some(LocalAction::Graph(vec![key]));
                }
                continue;
            }
            if let Action::History(key) = action {
                if self.workspace_tabs {
                    return Some(LocalAction::History(key));
                }
                continue;
            }
            if let Action::Schedule(key) = action {
                if self.workspace_tabs {
                    return Some(LocalAction::Schedule(vec![key]));
                }
                continue;
            }
            if let Action::Machine(key) = action {
                if self.workspace_tabs {
                    return Some(LocalAction::Machine(key));
                }
                continue;
            }
            if let Action::Workspace(key) = action {
                if self.workspace_tabs {
                    return Some(LocalAction::Workspace(key));
                }
                continue;
            }
            if let Action::Question(key) = action {
                return Some(LocalAction::Question(key));
            }
            if let Action::QuestionForm(key) = action {
                return Some(LocalAction::QuestionForm(vec![QuestionFormInput {
                    key,
                    fresh: true,
                }]));
            }
            if let Action::StaleQuestionForm(key) = action {
                return Some(LocalAction::QuestionForm(vec![QuestionFormInput {
                    key,
                    fresh: false,
                }]));
            }
            if let Action::Waiting(key) = action {
                if self.workspace_tabs {
                    return Some(LocalAction::Waiting(key));
                }
                continue;
            }
            if let Action::Fork(key) = action {
                if self.workspace_tabs {
                    return Some(LocalAction::Fork(key));
                }
                continue;
            }
            if self.decoder.overlay_open() {
                continue;
            }
            if let Action::MoveTab(movement) = action {
                if self.workspace_tabs {
                    return Some(LocalAction::MoveTab(movement));
                }
                continue;
            }
            if let Action::Cycle(direction) = action
                && self.navigation_only
            {
                return Some(LocalAction::Cycle(direction));
            }
            let Some(modes) = &self.modes else { continue };
            match action.encode(modes) {
                Action::Key(bytes) => self.enqueue(Job::Keys(bytes)),
                Action::Mouse(_) | Action::BrowseOpen => (),
                Action::Paste(bytes) => self.enqueue(Job::Paste(bytes)),
                Action::Clipboard => self.enqueue(Job::Clipboard),
                Action::ClipboardAlt => self.enqueue(Job::ClipboardAlt),
                Action::PasteLimit => self.set_notice(Some("paste too large")),
                Action::PasteInvalid => self.set_notice(Some("invalid paste text")),
                Action::Quit | Action::FileToggle => unreachable!("local action was consumed"),
                Action::Cycle(direction) => return Some(LocalAction::Cycle(direction)),
                Action::FocusDirection(direction) if self.workspace_tabs => {
                    return Some(LocalAction::FocusDirection(direction));
                }
                Action::FocusDirection(_) => (),
                Action::TabManagement(_) => unreachable!("tab management action was consumed"),
                Action::MoveTab(_) => unreachable!("local tab action was consumed"),
                Action::Machine(_) => unreachable!("machine action was consumed"),
                Action::Workspace(_) => unreachable!("workspace action was consumed"),
                Action::LocalWorkspace(_) => unreachable!("local workspace action was consumed"),
                Action::LocalWork(_) => unreachable!("local work action was consumed"),
                Action::LocalInspection(_) => unreachable!("inspection action was consumed"),
                Action::Question(_) => unreachable!("local question action was consumed"),
                Action::QuestionForm(_) | Action::StaleQuestionForm(_) => {
                    unreachable!("question form action already consumed")
                }
                Action::Waiting(_) => unreachable!("local waiting action was consumed"),
                Action::Fork(_) => unreachable!("local fork action was consumed"),
                Action::ForkBranch(_) => unreachable!("branch action outside its overlay"),
                Action::Schedule(_) => unreachable!("schedule action already consumed"),
                Action::History(_) => unreachable!("history action already consumed"),
                Action::Git(_) => unreachable!("git action already consumed"),
                Action::ToolsPanel(_) => unreachable!("tools panel action already consumed"),
                Action::Graph(_) => unreachable!("graph action already consumed"),
                Action::Window(_) => unreachable!("window action outside its overlay"),
                Action::EditTab(edit) if self.workspace_tabs => {
                    return Some(LocalAction::EditTab(edit));
                }
                Action::EditTab(_)
                | Action::FocusChanged(_)
                | Action::ToggleSidebar
                | Action::EnterResizeMode
                | Action::EnterNavigateMode => (),
            }
        }
        None
    }

    pub(crate) fn enqueue_focus_bytes(&mut self, bytes: &[u8]) {
        if self.is_ready() {
            self.enqueue(Job::Keys(bytes.to_vec()));
        }
    }

    pub(crate) fn enqueue_mouse(&mut self, mouse: PaneMouse) {
        use crate::input::scrollback::MouseKind;
        if mouse.event.kind == MouseKind::Move
            && let Some(Job::Mouse(tail)) = self.queue.back_mut()
            && tail.event.kind == MouseKind::Move
            && tail.owner == mouse.owner
            && tail.epoch == mouse.epoch
        {
            *tail = mouse;
            return;
        }
        let queued = self
            .queue
            .iter()
            .filter(|job| matches!(job, Job::Mouse(_)))
            .count();
        if queued + usize::from(self.working_mouse) >= MOUSE_JOBS {
            self.set_notice(Some("input queue full"));
            return;
        }
        self.enqueue(Job::Mouse(mouse));
    }

    pub(crate) fn window_input(&mut self, action: Action) {
        let Some(modes) = self.modes.as_ref() else {
            return;
        };
        match action.encode(modes) {
            Action::Key(bytes) => self.enqueue(Job::Keys(bytes)),
            Action::Paste(bytes) => self.enqueue(Job::Paste(bytes)),
            Action::Clipboard => self.enqueue(Job::Clipboard),
            Action::ClipboardAlt => self.enqueue(Job::ClipboardAlt),
            Action::PasteLimit => self.set_notice(Some("paste too large")),
            Action::PasteInvalid => self.set_notice(Some("invalid paste text")),
            _ => (),
        }
    }

    pub(crate) fn drop_taken(&mut self) {
        self.finish_input();
    }

    fn enqueue(&mut self, job: Job) {
        let cost = job.bytes();
        if cost == 0 {
            return;
        }
        if cost + self.bytes > QUEUE_BYTES {
            self.set_notice(Some("input queue full"));
            return;
        }
        if let (Some(Job::Keys(tail)), Job::Keys(bytes)) = (self.queue.back_mut(), &job)
            && tail.len() + cost <= INPUT_REQUEST_BYTES
        {
            tail.extend_from_slice(bytes);
            self.bytes += cost;
            return;
        }
        if self.queue.len() + usize::from(self.working_bytes != 0) >= QUEUE_JOBS {
            self.set_notice(Some("input queue full"));
            return;
        }
        self.bytes += cost;
        self.queue.push_back(job);
    }

    pub(crate) fn reserve_file_paste(&mut self) -> bool {
        if self.bytes + INPUT_REQUEST_BYTES > QUEUE_BYTES
            || self.queue.len() + usize::from(self.working_bytes != 0) >= QUEUE_JOBS
        {
            return false;
        }
        self.bytes += INPUT_REQUEST_BYTES;
        self.queue.push_front(Job::FilePaste);
        true
    }

    pub(crate) fn cancel_file_reservation(&mut self) {
        if let Some(index) = self
            .queue
            .iter()
            .position(|job| matches!(job, Job::FilePaste))
        {
            self.queue.remove(index);
            self.bytes -= INPUT_REQUEST_BYTES;
        }
    }

    pub(crate) fn send_at(&self) -> Option<Instant> {
        (self.working_bytes == 0 && !self.queue.is_empty()).then_some(self.next_input)
    }

    pub(crate) fn take(&mut self) -> Option<Job> {
        if self
            .send_at()
            .is_none_or(|deadline| Instant::now() < deadline)
        {
            return None;
        }
        let job = self.queue.pop_front()?;
        self.working_bytes = job.bytes();
        self.working_mouse = matches!(job, Job::Mouse(_));
        self.working_clipboard_alt = matches!(job, Job::ClipboardAlt);
        Some(match job {
            Job::ClipboardAlt => Job::Clipboard,
            other => other,
        })
    }

    pub(crate) fn clipboard_input(&mut self, path: Option<String>) -> Vec<u8> {
        let bytes = match path {
            Some(path) => {
                let modes = self
                    .modes
                    .as_ref()
                    .expect("clipboard requires painted input modes");
                let Action::Paste(bytes) = Action::Paste(path.into_bytes()).encode(modes) else {
                    unreachable!("a validated image path fits in one paste")
                };
                bytes
            }
            None => {
                if self.working_clipboard_alt {
                    b"\x1bv".to_vec()
                } else {
                    vec![CLIPBOARD_KEY]
                }
            }
        };
        self.bytes -= self.working_bytes - bytes.len();
        self.working_bytes = bytes.len();
        bytes
    }

    pub(crate) fn clipboard_failed(&mut self, notice: &'static str) {
        self.finish_input();
        self.set_notice(Some(notice));
    }

    pub(crate) fn sent(&mut self, request: PendingInput) {
        self.waiting = Some((request, Instant::now() + REPLY_TIMEOUT));
    }

    pub(crate) fn reply_by(&self) -> Option<Instant> {
        self.waiting.as_ref().map(|(_, deadline)| *deadline)
    }

    pub(crate) fn accept(&mut self, reply: &Utf8Bytes) -> Result<(), Error> {
        let (request, deadline) = self.waiting.take().ok_or(ConnectionError::Protocol)?;
        if Instant::now() >= deadline {
            return Err(Error::InputTimeout);
        }
        request.accept(reply)?;
        self.finish_input();
        if !self.repaint {
            self.set_notice(None);
        }
        Ok(())
    }

    pub(crate) fn limit_reply_deadline(&mut self, deadline: Instant) {
        if let Some((_, current)) = self.waiting.as_mut() {
            *current = (*current).min(deadline);
        }
    }

    pub(crate) fn accept_file(&mut self, reply: &Utf8Bytes) -> Result<bool, Error> {
        let (request, deadline) = self.waiting.take().ok_or(ConnectionError::Protocol)?;
        if Instant::now() >= deadline {
            return Err(Error::InputTimeout);
        }
        match request.accept(reply) {
            Ok(()) => {
                self.finish_input();
                Ok(true)
            }
            Err(ConnectionError::InputRejected) => {
                self.finish_input();
                Ok(false)
            }
            Err(error) => {
                self.begin_switch();
                Err(error.into())
            }
        }
    }

    fn finish_input(&mut self) {
        self.bytes -= std::mem::take(&mut self.working_bytes);
        self.working_mouse = false;
        self.working_clipboard_alt = false;
        self.next_input = Instant::now() + INPUT_DELAY;
    }

    pub(crate) fn repaint_needed(&self) -> bool {
        self.repaint
    }

    pub(crate) fn consume_repaint(&mut self) {
        self.repaint = false;
    }

    pub(crate) fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub(crate) fn priority_notice(&self) -> Option<&str> {
        self.notice.as_deref().filter(|_| self.priority_notice)
    }

    pub(crate) fn set_notice(&mut self, notice: Option<&'static str>) {
        self.set_heading_notice(notice.map(Cow::Borrowed), false);
    }

    pub(crate) fn set_priority_notice(&mut self, notice: Option<Cow<'static, str>>) {
        self.set_heading_notice(notice, true);
    }

    fn set_heading_notice(&mut self, notice: Option<Cow<'static, str>>, priority: bool) {
        let priority = notice.is_some() && priority;
        if self.notice != notice || self.priority_notice != priority {
            self.notice = notice;
            self.priority_notice = priority;
            self.repaint = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mouse_job(kind: crate::input::scrollback::MouseKind, epoch: u64, col: usize) -> PaneMouse {
        use crate::input::scrollback::{DrawEpoch, Modifiers, OuterMouse};
        use crate::scrollback::BufferKind;
        use uuid::Uuid;
        let target = sodashitsu_protocol::pane_invocation::Target {
            pane_id: Uuid::from_u128(4),
            run_id: Uuid::from_u128(5),
        };
        let owner = Owner {
            realm: None,
            connection_epoch: Uuid::from_u128(1),
            scope: crate::navigation::TabScope {
                workspace: Uuid::from_u128(2),
                tab: Uuid::from_u128(3),
            },
            target,
            buffer: BufferKind::Normal,
        };
        let epoch = DrawEpoch(epoch);
        PaneMouse {
            owner,
            stamp: crate::connection::tab::Stamp {
                target,
                sequence: 1,
            },
            epoch,
            event: OuterMouse {
                epoch,
                x: col,
                y: 0,
                kind,
                button: 0,
                modifiers: Modifiers::default(),
            },
            col,
            row: 0,
            modes: crate::input::test_modes(false, false, false),
            expires: Instant::now() + Duration::from_millis(50),
        }
    }

    #[test]
    fn mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves() {
        use crate::input::scrollback::MouseKind;
        let mut input = Interactive::new();
        input.enqueue_mouse(mouse_job(MouseKind::Down, 1, 0));
        input.enqueue_mouse(mouse_job(MouseKind::Move, 1, 1));
        input.enqueue_mouse(mouse_job(MouseKind::Move, 1, 2));
        assert_eq!(input.queue.len(), 2);
        assert!(matches!(input.queue.back(), Some(Job::Mouse(m)) if m.col == 2));
        input.enqueue(Job::Keys(b"k".to_vec()));
        input.enqueue_mouse(mouse_job(MouseKind::Move, 1, 3));
        input.enqueue_mouse(mouse_job(MouseKind::Move, 2, 4));
        input.enqueue_mouse(mouse_job(MouseKind::Up, 2, 4));
        assert_eq!(input.queue.len(), 6);
        assert!(matches!(input.take(), Some(Job::Mouse(m)) if m.event.kind == MouseKind::Down));
        // One in-flight mouse and four queued mice leave room for three more.
        for col in 5..8 {
            input.enqueue_mouse(mouse_job(MouseKind::Down, 2, col));
        }
        assert_eq!(
            input
                .queue
                .iter()
                .filter(|j| matches!(j, Job::Mouse(_)))
                .count(),
            7
        );
        input.enqueue_mouse(mouse_job(MouseKind::Up, 2, 8));
        assert_eq!(
            input
                .queue
                .iter()
                .filter(|j| matches!(j, Job::Mouse(_)))
                .count(),
            7
        );
        assert_eq!(input.notice.as_deref(), Some("input queue full"));
        input.drop_taken();
        input.enqueue_mouse(mouse_job(MouseKind::Up, 2, 8));
        assert_eq!(
            input
                .queue
                .iter()
                .filter(|j| matches!(j, Job::Mouse(_)))
                .count(),
            8
        );
        input.suspend_input();
        assert!(!input.working_mouse);
        assert!(input.queue.is_empty());
        for col in 0..7 {
            input.enqueue_mouse(mouse_job(MouseKind::Down, 3, col));
        }
        input.enqueue_mouse(mouse_job(MouseKind::Move, 3, 7));
        input.enqueue_mouse(mouse_job(MouseKind::Move, 3, 8));
        assert_eq!(input.queue.len(), 8);
        assert!(matches!(input.queue.back(), Some(Job::Mouse(m)) if m.col == 8));
        input.suspend_input();
        input.enqueue_mouse(mouse_job(MouseKind::Move, 4, 1));
        let mut other_owner = mouse_job(MouseKind::Move, 4, 2);
        other_owner.owner.target.run_id = uuid::Uuid::from_u128(99);
        input.enqueue_mouse(other_owner);
        assert_eq!(input.queue.len(), 2);
    }

    #[test]
    fn batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes() {
        use crate::input::scrollback::{DrawEpoch, MouseKind};
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        input.publish_mouse_frame(DrawEpoch(1), 0);
        let actions = input.read_batch(b"a\x1b[<0;2;3M\x1b[<0;2;3m");
        assert!(
            matches!(&actions[..], [Action::Key(key), Action::Mouse(down), Action::Mouse(up)]
            if key == b"a" && down.kind == MouseKind::Down && up.kind == MouseKind::Up)
        );
        input.publish_mouse_frame(DrawEpoch(2), 4);
        assert!(input.read_batch(b"\x1b[<0;2;3M").is_empty());
        assert!(
            matches!(&input.read_batch(b"\x1b[<0;2;3M")[..], [Action::Mouse(m)] if m.epoch == DrawEpoch(2))
        );
    }

    #[test]
    fn batch_keeps_first_boundary_candidates_in_order() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.enable_machine();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        let actions = input.read_batch(b"a\x02[\x02mb");
        assert!(
            matches!(&actions[..], [Action::Key(a), Action::BrowseOpen, Action::Machine(MachineKey::Open), Action::Key(b)] if a == b"a" && b == b"b")
        );
    }

    #[test]
    fn local_workspace_open_and_modal_keys_are_isolated() {
        let mut input = Interactive::new();
        input.workspace_tabs = true;
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(
            matches!(input.read(b"\x02wignored"), Some(LocalAction::LocalWorkspace(keys))
            if keys == [LocalWorkspaceKey::Open])
        );
        input.begin_overlay(Overlay::LocalWorkspace, 0);
        assert!(input.read(b"\x02").is_none());
        assert!(input.read(b"\t").is_none());
        assert!(input.read(b"\x02").is_none());
        assert!(input.read(b"1").is_none());
        assert!(
            matches!(input.read(b"\x02q"), Some(LocalAction::LocalWorkspace(keys))
            if keys == [LocalWorkspaceKey::Quit])
        );
        assert!(input.take().is_none());
    }

    #[test]
    fn local_workspace_split_paste_and_extended_keys_are_local_and_bounded() {
        let mut input = Interactive::new();
        input.begin_overlay(Overlay::LocalWorkspace, 0);
        assert!(input.read(b"\x1b[200~\xe6").is_none());
        assert!(matches!(input.read(b"\x97\xa5\t\r\n\x1b[201~"),
            Some(LocalAction::LocalWorkspace(keys))
            if keys == [LocalWorkspaceKey::Paste("日\t\r\n".as_bytes().to_vec())]));
        assert!(
            matches!(input.read(b"\x1b[115;5u"), Some(LocalAction::LocalWorkspace(keys))
            if keys == [LocalWorkspaceKey::Key(vec![19])])
        );
        let mut oversized = b"\x1b[200~".to_vec();
        oversized.extend(vec![b'x'; 512 * 1024 + 1]);
        oversized.extend_from_slice(b"\x1b[201~");
        assert!(
            matches!(input.read(&oversized), Some(LocalAction::LocalWorkspace(keys))
            if keys == [LocalWorkspaceKey::InvalidPaste])
        );
        assert!(input.take().is_none());
    }

    #[test]
    fn local_work_opener_is_isolated_and_requires_local_tabs() {
        for opener in [&b"\x02L"[..], &b"\x02\x1b[108;2u"[..]] {
            let mut input = Interactive::new();
            input.enable_workspace_tabs();
            input.ready(&crate::input::test_modes(false, false, false), 0);
            let mut batch = opener.to_vec();
            batch.extend_from_slice(b"ignored\x1b[200~partial");
            assert!(
                matches!(input.read(&batch), Some(LocalAction::LocalWork(keys))
                if keys == [LocalWorkspaceKey::Open])
            );
            input.begin_overlay(Overlay::LocalWork, 0);
            assert!(input.read(b"\x1b[201~").is_none());
            assert!(input.take().is_none());
        }
        let mut fixed = Interactive::new();
        fixed.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(fixed.read(b"\x02L").is_none());
        assert!(fixed.take().is_none());
    }

    #[test]
    fn local_work_controls_and_paste_stay_local_and_bounded() {
        let mut input = Interactive::new();
        input.begin_overlay(Overlay::LocalWork, 0);
        assert!(input.read(b"\x1b[200~\xe6").is_none());
        assert!(
            matches!(input.read(b"\x97\xa5\x1b[201~"), Some(LocalAction::LocalWork(keys))
            if keys == [LocalWorkspaceKey::Paste("日".as_bytes().to_vec())])
        );
        for (plain, extended) in [(19, &b"\x1b[115;5u"[..]), (18, &b"\x1b[114;5u"[..])] {
            assert!(
                matches!(input.read(&[plain]), Some(LocalAction::LocalWork(keys))
                if keys == [LocalWorkspaceKey::Key(vec![plain])])
            );
            assert!(
                matches!(input.read(extended), Some(LocalAction::LocalWork(keys))
                if keys == [LocalWorkspaceKey::Key(vec![plain])])
            );
        }
        for size in [256 * 1024, 256 * 1024 + 1] {
            let mut paste = b"\x1b[200~".to_vec();
            paste.extend(vec![b'x'; size]);
            paste.extend_from_slice(b"\x1b[201~");
            let expected = if size == 256 * 1024 {
                LocalWorkspaceKey::Paste(vec![b'x'; size])
            } else {
                LocalWorkspaceKey::InvalidPaste
            };
            assert!(
                matches!(input.read(&paste), Some(LocalAction::LocalWork(keys))
                if keys == [expected])
            );
        }
        assert!(
            matches!(input.read(b"\x02q"), Some(LocalAction::LocalWork(keys))
            if keys == [LocalWorkspaceKey::Quit])
        );
        assert!(input.take().is_none());
    }

    #[test]
    fn inspection_open_boundaries_and_modal_input_never_reach_the_run() {
        for opener in [&b"\x02i"[..], &b"\x02\x1b[105u"[..]] {
            let mut input = Interactive::new();
            input.enable_workspace_tabs();
            input.ready(&crate::input::test_modes(false, false, false), 0);
            let mut batch = opener.to_vec();
            batch.extend_from_slice(b"ignored\x1b[200~partial");
            assert!(
                matches!(input.read(&batch), Some(LocalAction::LocalInspection(keys))
                if keys == [LocalWorkspaceKey::Open])
            );
            input.begin_overlay(Overlay::LocalInspection, 0);
            assert!(input.read(b"\x1b[201~").is_none());
            assert!(input.read(b"\x1b[200~\xe6").is_none());
            assert!(matches!(input.read(b"\x97\xa5\x1b[201~"),
                Some(LocalAction::LocalInspection(keys))
                if keys == [LocalWorkspaceKey::Paste("日".as_bytes().to_vec())]));
            for key in [&b"\x12"[..], &b"\x1b[114;5u"[..]] {
                assert!(
                    matches!(input.read(key), Some(LocalAction::LocalInspection(keys))
                    if keys == [LocalWorkspaceKey::Key(vec![18])])
                );
            }
            assert!(input.read(b"\x1b[<64;1;1M").is_none());
            assert!(input.take().is_none());
            assert!(
                matches!(input.read(b"\x02q"), Some(LocalAction::LocalInspection(keys))
                if keys == [LocalWorkspaceKey::Quit])
            );
            input.suspend_input();
            assert!(input.read(b"\x1b[200~old").is_none());
            input.ready(&crate::input::test_modes(false, false, false), 0);
            assert!(input.read(b"\x1b[201~fresh").is_none());
            assert!(matches!(input.take(), Some(Job::Keys(bytes)) if bytes == b"fresh"));
        }
        let mut fixed = Interactive::new();
        fixed.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(fixed.read(b"\x02i").is_none());
        assert!(fixed.take().is_none());
    }

    #[test]
    fn machine_open_discards_the_whole_read_and_partial_paste() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.enable_machine();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(matches!(
            input.read("before\u{2}m日本語\u{1b}[200~partial\u{1b}[201~".as_bytes()),
            Some(LocalAction::Machine(MachineKey::Open))
        ));
        assert!(input.take().is_none());
        input.begin_overlay(Overlay::Machine, 0);
        assert!(matches!(
            input.read(b"\x1b[B"),
            Some(LocalAction::Machine(MachineKey::Down))
        ));
        assert!(input.read(b"\x1b[200~hidden\x1b[201~").is_none());
        assert!(input.take().is_none());
    }

    #[test]
    fn machine_open_quarantines_partial_paste_and_utf8_across_reads() {
        for (first, tail) in [
            (b"\x02m\x1b[200~abc".as_slice(), b"tail\x1b[201~".as_slice()),
            (b"\x02m\xe3".as_slice(), b"\x81\x82".as_slice()),
        ] {
            let mut input = Interactive::new();
            input.enable_workspace_tabs();
            input.enable_machine();
            input.ready(&crate::input::test_modes(false, false, false), 0);
            assert!(matches!(
                input.read(first),
                Some(LocalAction::Machine(MachineKey::Open))
            ));
            input.ready(&crate::input::test_modes(false, false, false), 0);
            assert!(input.read(tail).is_none());
            assert!(input.take().is_none());
            input.read(b"x");
            assert_eq!(input.take(), Some(Job::Keys(b"x".to_vec())));
        }
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.enable_machine();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(input.read(b"\x1b[200~\x02m\x1b[201~").is_none());
        assert_eq!(input.take(), Some(Job::Paste(b"\x02m".to_vec())));
    }

    #[test]
    fn machine_picker_and_disconnected_keep_cancel_open_and_quit_local() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.enable_machine();
        input.ready_navigation_only(0);
        assert!(matches!(
            input.read(b"\x02m"),
            Some(LocalAction::Machine(MachineKey::Open))
        ));
        input.begin_overlay(Overlay::Machine, 0);
        assert!(matches!(input.read(b"\x1b"), None));
        let actions = input
            .decoder
            .expire(Instant::now() + Duration::from_secs(1));
        assert!(matches!(
            input.route(actions),
            Some(LocalAction::Machine(MachineKey::Cancel))
        ));
        input.begin_switch();
        assert!(matches!(input.read(b"\x02q"), Some(LocalAction::Quit)));
        assert!(input.take().is_none());
    }

    #[test]
    fn machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.enable_machine();
        assert!(input.read(b"\x02m").is_none());
        input.ready_navigation_only(2);
        assert!(input.read(b"\x02m").is_none());
        assert!(matches!(
            input.read(b"\x02m"),
            Some(LocalAction::Machine(MachineKey::Open))
        ));
        input.begin_overlay(Overlay::Machine, 2);
        input.allow_machine_reopen();
        assert!(input.read(b"\x02m").is_none());
        assert!(matches!(
            input.read(b"\x02m"),
            Some(LocalAction::Machine(MachineKey::Open))
        ));
        input.begin_overlay(Overlay::Machine, 0);
        input.allow_machine_reopen();
        assert!(matches!(input.read(b"\x02q"), Some(LocalAction::Quit)));
        assert!(input.take().is_none());
    }

    #[test]
    fn machine_reopen_requires_both_chord_bytes_to_be_eligible() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.enable_machine();
        input.ready_navigation_only(1);
        assert!(input.read(b"\x02m").is_none());
        assert!(input.read(b"\x02").is_none());
        input.ready_navigation_only(1);
        assert!(input.read(b"m").is_none());
        assert!(matches!(
            input.read(b"\x02m"),
            Some(LocalAction::Machine(MachineKey::Open))
        ));
    }

    #[test]
    fn only_enabled_ready_input_routes_unmodified_tab_navigation_keys() {
        let mut input = Interactive::new();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(input.read(b"\x02n").is_none());
        input.enable_workspace_tabs();
        for (key, expected) in [
            (b"\x02n".as_slice(), TabMove::Relative(Cycle::Next)),
            (b"\x02p".as_slice(), TabMove::Relative(Cycle::Previous)),
            (b"\x029".as_slice(), TabMove::Number(9)),
            (b"\x1b[98;5u\x1b[49u".as_slice(), TabMove::Number(1)),
        ] {
            assert!(
                matches!(input.read(key), Some(LocalAction::MoveTab(actual)) if actual == expected)
            );
        }
        assert!(matches!(
            input.read(b"\x02N"),
            Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::WorkspaceAdd]
        ));
        assert!(input.read(b"\x02\x1b[110;5u").is_none());
        assert!(input.read(b"\x1b[200~\x02n\x1b[201~").is_none());
        assert_eq!(input.take(), Some(Job::Paste(b"\x02n".to_vec())));
        input.begin_switch();
        assert!(input.read(b"\x02p").is_none());
        assert!(matches!(input.read(b"\x02q"), Some(LocalAction::Quit)));
    }

    #[test]
    fn a_painted_stopped_tab_enables_only_local_navigation() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        assert!(input.needs_navigation_readiness());
        input.ready_navigation_only(2);
        assert!(input.read(b"\x02n").is_none());
        assert!(input.read(b"text\x1b[200~PASTE\x1b[201~").is_none());
        assert!(input.take().is_none());
        assert!(matches!(
            input.read(b"\x02n"),
            Some(LocalAction::MoveTab(TabMove::Relative(Cycle::Next)))
        ));
        assert!(matches!(
            input.read(b"\x02\t"),
            Some(LocalAction::Cycle(Cycle::Next))
        ));
        input.suspend_input();
        assert!(input.read(b"\x02n").is_none());
        assert!(input.needs_navigation_readiness());
    }

    #[test]
    fn workspace_picker_consumes_only_local_keys_after_it_is_displayed() {
        let mut input = Interactive::new();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(input.read(b"\x02u").is_none());
        input.enable_workspace_tabs();
        assert!(matches!(
            input.read(b"\x02u"),
            Some(LocalAction::Workspace(WorkspaceKey::Open))
        ));
        input.begin_overlay(Overlay::Workspace, 1);
        assert!(input.read(b"2").is_none());
        assert!(input.read(b"text\x1b[200~3\x1b[201~").is_none());
        assert!(input.read(b"\x1b[51;2u").is_none());
        assert!(input.take().is_none());
        assert!(matches!(
            input.read(b"\x1b[52u"),
            Some(LocalAction::Workspace(WorkspaceKey::Choose(4)))
        ));
        assert!(matches!(input.read(b"\x02q"), Some(LocalAction::Quit)));
        input.suspend_input();
        assert!(input.read(b"5").is_none());
    }

    #[test]
    fn waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary() {
        let mut input = Interactive::new();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(input.read(b"\x02O").is_none());
        input.enable_workspace_tabs();
        for chord in [b"\x02O".as_slice(), b"\x02\x1b[111;2u"] {
            assert!(matches!(
                input.read(chord),
                Some(LocalAction::Waiting(WaitingKey::Open))
            ));
        }
        input.begin_overlay(Overlay::Waiting, 1);
        assert!(input.read(b"\r").is_none());
        assert!(input.read(b"xyz\x1b[200~\r\x1b[201~").is_none());
        assert!(input.take().is_none());
        assert!(matches!(
            input.read(b"\x1b[B"),
            Some(LocalAction::Waiting(WaitingKey::Choose(_)))
        ));
        assert!(matches!(
            input.read(b"\x1b[13u"),
            Some(LocalAction::Waiting(WaitingKey::Confirm))
        ));
        assert!(input.read(b"\x16\x1b[200~dr\x1b[201~").is_none());
        assert!(input.read(b"\x1b[100;3u\x1b[114;9u").is_none());
        assert!(input.take().is_none());
        assert!(matches!(
            input.read(b"d"),
            Some(LocalAction::Waiting(WaitingKey::Defer))
        ));
        assert!(matches!(
            input.read(b"\x1b[114u"),
            Some(LocalAction::Waiting(WaitingKey::Resolve))
        ));
        assert!(matches!(
            input.read(b"\x1b[3~"),
            Some(LocalAction::Waiting(WaitingKey::Delete))
        ));
        input.suspend_input();
        assert!(input.read(b"dr").is_none());
        assert!(input.take().is_none());
    }

    #[test]
    fn fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes() {
        let mut input = Interactive::new();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(input.read(b"\x02F").is_none());
        input.enable_workspace_tabs();
        assert!(matches!(
            input.read(b"\x02F"),
            Some(LocalAction::Fork(ForkKey::Open))
        ));
        input.begin_overlay(Overlay::Fork, 1);
        assert!(input.read(b"\r").is_none());
        assert!(input.read(b"ignored\x1b[200~\rPasted\x1b[201~").is_none());
        assert!(input.read(b"\x1b[13;5u").is_none());
        assert!(input.take().is_none());
        assert!(matches!(
            input.read(b"\x1b[13u"),
            Some(LocalAction::Fork(ForkKey::Confirm))
        ));
        assert!(input.read(b"\x1b").is_none());
        let escape = input.decoder.expire(input.decoder.deadline().unwrap());
        assert!(matches!(
            input.route(escape),
            Some(LocalAction::Fork(ForkKey::Cancel))
        ));
        assert!(input.take().is_none());
    }

    #[test]
    fn history_overlay_routes_keys_and_never_pastes_into_pane() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(matches!(
            input.read(b"\x02H"),
            Some(LocalAction::History(HistoryKey::Open))
        ));
        input.begin_overlay(Overlay::History, 0);
        assert!(matches!(
            input.read(b"\x1b[B"),
            Some(LocalAction::History(HistoryKey::Down))
        ));
        for (sequence, expected) in [
            (b"\x1b[D".as_slice(), HistoryKey::Left),
            (b"\x1bOD".as_slice(), HistoryKey::Left),
            (b"\x1b[C".as_slice(), HistoryKey::Right),
            (b"\x1bOC".as_slice(), HistoryKey::Right),
        ] {
            assert!(
                matches!(input.read(sequence), Some(LocalAction::History(key)) if key == expected)
            );
        }
        assert!(matches!(
            input.read(b" "),
            Some(LocalAction::History(HistoryKey::Resume))
        ));
        assert!(input.read(b"\x1b[200~unsafe\ntext\x1b[201~").is_none());
        assert!(input.take().is_none());
    }

    #[test]
    fn git_overlay_quarantines_paste_mouse_and_preexisting_input() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(matches!(
            input.read(b"\x02G"),
            Some(LocalAction::Git(keys)) if keys == [GitKey::Open]
        ));
        input.begin_overlay(Overlay::Git, 3);
        assert!(input.read(b"old").is_none());
        assert!(
            matches!(input.read(b"\x1b[B"), Some(LocalAction::Git(keys)) if keys == [GitKey::Key(b"\x1b[B".to_vec())])
        );
        assert!(
            matches!(input.read(b"\x1b[C\x1b[C\r"), Some(LocalAction::Git(keys)) if keys == [GitKey::Key(b"\x1b[C".to_vec()), GitKey::Key(b"\x1b[C".to_vec()), GitKey::Key(b"\r".to_vec())])
        );
        assert!(input.read(b"\x1b[200~danger\x1b[201~").is_none());
        assert!(input.read(b"\x1b[<64;3;3M").is_none());
        assert!(input.take().is_none());
        input.suspend_input();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(input.read(b"x").is_none());
        assert!(matches!(input.take(), Some(Job::Keys(bytes)) if bytes == b"x"));
    }

    #[test]
    fn graph_overlay_quarantines_existing_input_and_routes_paste_locally() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(
            matches!(input.read(b"\x02a"), Some(LocalAction::Graph(keys)) if keys == [GraphKey::Open])
        );
        input.begin_overlay(Overlay::Graph, 3);
        assert!(input.read(b"old").is_none());
        assert!(
            matches!(input.read(b"\t"), Some(LocalAction::Graph(keys)) if keys == [GraphKey::Key(vec![b'\t'])])
        );
        assert!(
            matches!(input.read(b"\x1b[200~danger\x1b[201~"), Some(LocalAction::Graph(keys)) if keys == [GraphKey::Paste(b"danger".to_vec())])
        );
        assert!(input.take().is_none());
    }

    #[test]
    fn graph_extended_entry_and_tag_keys_preserve_modifiers() {
        for entry in [&b"\x02\x1b[97u"[..], &b"\x02\x1b[27;1;97~"[..]] {
            let mut input = Interactive::new();
            input.enable_workspace_tabs();
            input.ready(&crate::input::test_modes(false, false, false), 0);
            assert!(
                matches!(input.read(entry), Some(LocalAction::Graph(keys)) if keys == [GraphKey::Open])
            );
            input.begin_overlay(Overlay::Graph, 0);
            assert!(
                matches!(input.read(b"\x1b[116u"), Some(LocalAction::Graph(keys)) if keys == [GraphKey::Key(b"t".to_vec())])
            );
            assert!(
                matches!(input.read(b"\x1b[27;1;116~"), Some(LocalAction::Graph(keys)) if keys == [GraphKey::Key(b"t".to_vec())])
            );
            assert!(input.read(b"\x1b[116;3u").is_none());
            assert!(input.take().is_none());
        }
    }

    #[test]
    fn graph_extended_printable_keys_are_local_form_input() {
        let mut input = Interactive::new();
        input.begin_overlay(Overlay::Graph, 0);
        assert!(
            matches!(input.read(b"\x1b[120u"), Some(LocalAction::Graph(keys)) if keys == [GraphKey::Key(b"x".to_vec())])
        );
        assert!(input.take().is_none());
    }

    #[test]
    fn tools_panel_overlay_routes_sgr_mouse_clicks_and_wheel() {
        use crate::input::scrollback::MouseKind;
        let mut input = Interactive::new();
        input.begin_overlay(Overlay::ToolsPanel, 0);
        let epoch = input.next_draw_epoch().unwrap();
        input.publish_mouse_frame(epoch, 0);
        let click = input.read(b"\x1b[<0;14;2M");
        assert!(matches!(
            click,
            Some(LocalAction::ToolsPanel(ref keys))
                if matches!(keys.as_slice(), [ToolsPanelKey::Mouse(m)] if m.kind == MouseKind::Down && m.x == 13 && m.y == 1)
        ));
        let wheel = input.read(b"\x1b[<65;30;5M");
        assert!(matches!(
            wheel,
            Some(LocalAction::ToolsPanel(ref keys))
                if matches!(keys.as_slice(), [ToolsPanelKey::Mouse(m)] if m.kind == MouseKind::Wheel && m.button == 65)
        ));
    }

    #[test]
    fn graph_window_keeps_split_paste_and_close_in_the_window_batch() {
        let mut input = Interactive::new();
        input.begin_overlay(Overlay::GraphWindow, 0);
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(input.read(b"\x1b[200~hello").is_none());
        assert!(
            matches!(input.read(b" world\x1b[201~\x02g"), Some(LocalAction::Window(actions)) if actions == [Action::Paste(b"hello world".to_vec()), Action::Window(crate::input::WindowKey::Close)])
        );
        assert!(input.take().is_none());
        input.begin_switch();
        assert!(input.read(b"x").is_none());
        assert!(input.take().is_none());
    }

    #[test]
    fn schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(
            matches!(input.read(b"\x02S"), Some(LocalAction::Schedule(keys)) if keys == [ScheduleKey::Open])
        );
        input.begin_overlay(Overlay::Schedule, 0);
        let Some(LocalAction::Schedule(keys)) = input.read(b"x\x1b[200~one\ntwo\x1b[201~\r") else {
            panic!("schedule input");
        };
        assert_eq!(
            keys,
            [
                ScheduleKey::Key(b"x".to_vec()),
                ScheduleKey::Paste("one\ntwo".into()),
                ScheduleKey::Key(b"\r".to_vec())
            ]
        );
        assert!(input.take().is_none());
    }

    #[test]
    fn worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.begin_overlay(Overlay::Fork, 0);
        assert!(matches!(
            input.read(b"W"),
            Some(LocalAction::Fork(ForkKey::Worktree))
        ));
        input.begin_overlay(Overlay::ForkBranch, 1);
        assert!(input.read(b"\r").is_none());
        let Some(LocalAction::ForkBranch(keys)) =
            input.read("\x15名\x1b[200~/test\x1b[201~\r\r".as_bytes())
        else {
            panic!("the branch editor should collect this batch");
        };
        assert_eq!(
            keys,
            [
                BranchKey::Clear,
                BranchKey::Insert("名".into()),
                BranchKey::Insert("/test".into()),
                BranchKey::Confirm,
                BranchKey::Confirm,
            ]
        );
        for toggle in [b"\x0e\r".as_slice(), b"\x1b[110;5u\r".as_slice()] {
            assert!(matches!(
                input.read(toggle),
                Some(LocalAction::ForkBranch(keys)) if keys == [BranchKey::ToggleNotice, BranchKey::Confirm]
            ));
        }
        assert!(matches!(input.read(b"\x1b[200~\x0e\x1b[201~"),
            Some(LocalAction::ForkBranch(keys)) if keys == [BranchKey::Insert("\x0e".into())]));
        assert!(input.take().is_none());
        assert!(input.read(b"\x1b").is_none());
        let escape = input.decoder.expire(input.decoder.deadline().unwrap());
        assert!(
            matches!(input.route(escape), Some(LocalAction::ForkBranch(keys)) if keys == [BranchKey::Cancel])
        );
        input.suspend_input();
        assert!(input.read(b"ignored").is_none());
        assert!(input.take().is_none());
    }

    #[test]
    fn question_keys_use_the_painted_overlay_and_reject_modified_enter() {
        let mut input = Interactive::new();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        input.read(b"QUEUED");
        input.read(b"\x1b[200~1");
        input.begin_overlay(Overlay::Question, 2);
        assert!(input.read(b"2\r\x1b[201~").is_none());
        assert!(input.read(b"ignored\x1b[200~3\r\x1b[201~").is_none());
        assert!(input.take().is_none());
        assert!(matches!(
            input.read(b"4\r"),
            Some(LocalAction::Question(QuestionKey::Choose(3)))
        ));

        input.begin_overlay(Overlay::Question, 1);
        assert!(input.read(b"\r").is_none());
        for key in [b"\x1b[13;2u".as_slice(), b"\x1b[27;5;13~", b"\x1b[13;9u"] {
            assert!(input.read(key).is_none());
        }
        for key in [b"\r".as_slice(), b"\x1b[13u", b"\x1b[27;1;13~"] {
            assert!(matches!(
                input.read(key),
                Some(LocalAction::Question(QuestionKey::Confirm))
            ));
        }
        assert!(matches!(input.read(b"\x02q"), Some(LocalAction::Quit)));
        assert!(input.take().is_none());
    }

    #[test]
    fn question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes() {
        let mut input = Interactive::new();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        input.read(b"QUEUED");
        input.begin_overlay(Overlay::QuestionForm, 2);
        assert!(input.read(b"ab").is_none());
        assert!(input.take().is_none());
        assert!(matches!(
            input.read(b"c\x1b[200~hello\x1b[201~\x13"),
            Some(LocalAction::QuestionForm(keys)) if keys == vec![
                QuestionFormInput { key: QuestionFormKey::Key(b"c".to_vec()), fresh: true },
                QuestionFormInput { key: QuestionFormKey::Paste("hello".into()), fresh: true },
                QuestionFormInput { key: QuestionFormKey::Key(b"\x13".to_vec()), fresh: true },
            ]
        ));
        assert!(input.read(b"\x1b").is_none());
        let deadline = input.decoder.deadline().unwrap();
        let actions = input.decoder.expire(deadline);
        assert!(
            matches!(input.route(actions), Some(LocalAction::QuestionForm(keys)) if keys == vec![QuestionFormInput { key: QuestionFormKey::Cancel, fresh: true }])
        );
        assert!(matches!(input.read(b"\x02q"), Some(LocalAction::Quit)));
    }

    #[test]
    fn question_form_redraw_preserves_edits_and_marks_old_decisions() {
        let mut input = Interactive::new();
        input.begin_overlay(Overlay::QuestionForm, 0);
        input.begin_question_form_redraw();
        let Some(LocalAction::QuestionForm(first)) = input.read(b"abc\x13") else {
            panic!("first read")
        };
        let Some(LocalAction::QuestionForm(second)) = input.read(b"de") else {
            panic!("second read")
        };
        assert!(first.iter().chain(&second).all(|key| !key.fresh));
        assert_eq!(first.len(), 4);
        assert_eq!(second.len(), 2);
        input.finish_question_form_redraw(2);
        let Some(LocalAction::QuestionForm(keys)) = input.read(b"f\x13g\x13") else {
            panic!("unread prefix")
        };
        assert_eq!(
            keys.iter().map(|key| key.fresh).collect::<Vec<_>>(),
            [false, false, true, true]
        );
        assert!(
            matches!(input.read(b"\x13"), Some(LocalAction::QuestionForm(keys)) if keys[0].fresh)
        );
    }

    #[test]
    fn question_form_stale_escape_and_split_extended_key_stay_stale() {
        let mut input = Interactive::new();
        input.begin_overlay(Overlay::QuestionForm, 0);
        input.begin_question_form_redraw();
        assert!(input.read(b"\x1b").is_none());
        input.finish_question_form_redraw(0);
        let deadline = input.decoder.deadline().unwrap();
        let actions = input.decoder.expire(deadline);
        assert!(
            matches!(input.route(actions), Some(LocalAction::QuestionForm(keys)) if keys[0].key == QuestionFormKey::Cancel && !keys[0].fresh)
        );
        input.begin_question_form_redraw();
        assert!(input.read(b"\x1b[115;").is_none());
        input.finish_question_form_redraw(0);
        assert!(
            matches!(input.read(b"5u"), Some(LocalAction::QuestionForm(keys)) if keys[0].key == QuestionFormKey::Key(b"\x13".to_vec()) && !keys[0].fresh)
        );
    }

    #[test]
    fn question_form_long_utf8_paste_across_reads_is_bounded() {
        let mut input = Interactive::new();
        input.begin_overlay(Overlay::QuestionForm, 0);
        let text = "🦀".repeat(9_999);
        assert!(input.read(b"\x1b[200~").is_none());
        for chunk in text.as_bytes().chunks(1000) {
            assert!(input.read(chunk).is_none());
        }
        assert!(
            matches!(input.read(b"\x1b[201~"), Some(LocalAction::QuestionForm(keys)) if keys[0].key == QuestionFormKey::Paste(text))
        );
        assert!(input.read(b"\x1b[200~").is_none());
        for chunk in "🦀".repeat(10_001).as_bytes().chunks(1000) {
            assert!(input.read(chunk).is_none());
        }
        assert!(
            matches!(input.read(b"\x1b[201~"), Some(LocalAction::QuestionForm(keys)) if keys[0].key == QuestionFormKey::InvalidPaste)
        );
    }

    #[test]
    fn question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta() {
        let mut input = Interactive::new();
        input.begin_overlay(Overlay::QuestionForm, 0);
        for (wire, expected) in [
            (b"\x1b[120u".as_slice(), b"x".as_slice()),
            (b"\x1b[12354u", "あ".as_bytes()),
            (b"\x1b[97;2u", b"A"),
            (b"\x1b[127u", b"\x7f"),
            (b"\x1b[27;1;120~", b"x"),
            (b"\x1b[27;2;97~", b"A"),
            (b"\x1b[27;1;127~", b"\x7f"),
            (b"\x1b[115;5u", b"\x13"),
        ] {
            assert!(
                matches!(input.read(wire), Some(LocalAction::QuestionForm(keys))
                if keys.len() == 1 && keys[0].fresh && keys[0].key == QuestionFormKey::Key(expected.to_vec())),
                "{wire:?}"
            );
        }
        for wire in [b"\x1b[120;3u".as_slice(), b"\x1b[120;9u", b"\x1b[27;3;120~"] {
            assert!(input.read(wire).is_none(), "{wire:?}");
        }
    }

    #[test]
    fn workspace_organization_chord_and_input_isolation() {
        let mut input = Interactive::new();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(
            matches!(input.read(b"\x02U"), Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::WorkspaceOrganize])
        );
        input.begin_overlay(Overlay::TabManagementRename, 0);
        assert!(
            matches!(input.read(b"\x1b[200~y\x1b[201~"), Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::Paste(vec![b'y'])])
        );
        assert!(
            matches!(input.read(b"\x03"), Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::Cancel])
        );
        assert!(input.take().is_none());
    }
    #[test]
    fn tab_management_chords_reach_fixed_and_stopped_tabs() {
        let mut input = Interactive::new();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(!input.tab_management_enabled());
        for (chord, expected) in [
            (b"\x02c".as_slice(), TabManagementKey::Add),
            (b"\x02,".as_slice(), TabManagementKey::Rename),
            (b"\x02&".as_slice(), TabManagementKey::Close),
            (b"\x02N".as_slice(), TabManagementKey::WorkspaceAdd),
            (b"\x02W".as_slice(), TabManagementKey::WorkspaceRename),
            (b"\x02D".as_slice(), TabManagementKey::WorkspaceClose),
        ] {
            assert!(
                matches!(input.read(chord), Some(LocalAction::TabManagement(keys)) if keys == vec![expected])
            );
        }
        input.enable_workspace_tabs();
        input.suspend_input();
        input.ready_navigation_only(0);
        assert!(input.tab_management_enabled());
        assert!(
            matches!(input.read(b"\x02c"), Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::Add])
        );
        assert!(input.take().is_none());
    }

    #[test]
    fn fixed_pane_chord_notifies_and_preserves_same_read_input() {
        let mut input = Interactive::new();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(input.read(b"a\x02Pb").is_none());
        assert!(input.priority_notice().is_some());
        assert!(matches!(input.take(), Some(Job::Keys(bytes)) if bytes == b"ab"));
        assert!(input.queue.is_empty());
    }

    #[test]
    fn pane_chord_and_confirmation_batches_are_distinct() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        let actions = input.read_batch(b"\x02xy");
        assert!(matches!(
            actions.first(),
            Some(Action::TabManagement(TabManagementKey::PaneClose))
        ));
        input.quarantine_batch_tail();
        input.begin_overlay(Overlay::TabManagementClose, 0);
        assert!(
            matches!(input.read(b"y"), Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::Key(vec![b'y'])])
        );
        assert!(
            matches!(input.read(b"\x1b[200~y\x1b[201~"), Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::Paste(vec![b'y'])])
        );
    }

    #[test]
    fn arrangement_chord_and_replace_confirmation_require_distinct_reads() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(matches!(
            input.read_batch(b"\x02Ay").first(),
            Some(Action::TabManagement(TabManagementKey::PaneArrange))
        ));
        input.quarantine_batch_tail();
        input.begin_overlay(Overlay::PaneArrangementReplace, 0);
        assert!(
            matches!(input.read(b"y"), Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::Key(b"y".to_vec())])
        );
        assert!(
            matches!(input.read(b"y\x1b[<0;2;3M"), Some(LocalAction::TabManagement(keys)) if keys.contains(&TabManagementKey::Invalid))
        );
        assert!(
            matches!(input.read(b"\x1b[200~y\x1b[201~"), Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::Paste(b"y".to_vec())])
        );
    }

    #[test]
    fn tab_management_overlays_consume_keys_pastes_and_cancel() {
        let mut input = Interactive::new();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        input.read(b"old");
        input.begin_overlay(Overlay::TabManagementRename, 0);
        assert!(
            matches!(input.read(b"\x1b[200~\xe6\x97\xa5\xe6\x9c\xac\x1b[201~"),
            Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::Paste("日本".as_bytes().to_vec())])
        );
        assert!(
            matches!(input.read(b"\r"), Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::Key(vec![b'\r'])])
        );
        assert!(
            matches!(input.read(b"\x03"), Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::Cancel])
        );
        assert!(input.take().is_none());
        assert!(
            matches!(input.read(b"\x1b[200~\xff\x1b[201~"), Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::Invalid])
        );
        let mut too_large = b"\x1b[200~".to_vec();
        too_large.extend(vec![b'x'; 9000]);
        too_large.extend_from_slice(b"\x1b[201~");
        assert!(
            matches!(input.read(&too_large), Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::Invalid])
        );
        input.begin_overlay(Overlay::TabManagementClose, 0);
        assert!(
            matches!(input.read(b"\x1b[200~y\x1b[201~"), Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::Paste(vec![b'y'])])
        );
        assert!(
            matches!(input.read(b"y"), Some(LocalAction::TabManagement(keys)) if keys == vec![TabManagementKey::Key(vec![b'y'])])
        );
        assert!(matches!(input.read(b"\x02q"), Some(LocalAction::Quit)));
        assert!(input.take().is_none());
    }

    #[test]
    fn only_a_painted_workspace_tab_accepts_the_zoom_chord() {
        let mut input = Interactive::new();
        let modes = crate::input::test_modes(false, false, false);
        input.ready(&modes, 0);
        assert!(input.read(b"\x02z").is_none());
        input.enable_workspace_tabs();
        assert!(input.read(b"\x02\x1b[122;2u").is_none());
        assert!(matches!(
            input.read(b"\x02z"),
            Some(LocalAction::EditTab(TabEdit::Zoom))
        ));
        for chord in [b"\x02\x1b[122u".as_slice(), b"\x1b[27;5;98~\x1b[27;1;122~"] {
            assert!(matches!(
                input.read(chord),
                Some(LocalAction::EditTab(TabEdit::Zoom))
            ));
        }
        input.suspend_input();
        input.ready_navigation_only(0);
        assert!(input.read(b"\x02z").is_none());
        assert!(input.take().is_none());
    }

    #[test]
    fn splits_require_a_painted_workspace_tab_and_unmodified_direction_keys() {
        use sodashitsu_domain::Direction;

        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        assert!(input.read(b"\x02v").is_none());
        input.ready(&crate::input::test_modes(false, false, false), 0);
        for (chord, direction) in [
            (b"\x02v".as_slice(), Direction::Right),
            (b"\x02-", Direction::Down),
            (b"\x1b[27;5;98~\x1b[27;1;118~", Direction::Right),
            (b"\x02\x1b[45u", Direction::Down),
        ] {
            assert!(
                matches!(input.read(chord), Some(LocalAction::EditTab(TabEdit::Split(actual)))
                if actual == direction)
            );
        }
        assert!(input.read(b"\x02\x1b[118;2u").is_none());
        assert!(input.read(b"\x02\x1b[45;3u").is_none());
    }

    #[test]
    fn focus_direction_requires_a_running_workspace_view_and_unmodified_keys() {
        use PaneDirection::*;

        let mut input = Interactive::new();
        let modes = crate::input::test_modes(false, false, false);
        input.ready(&modes, 0);
        assert!(input.read(b"\x02l").is_none());
        input.enable_workspace_tabs();
        for (chord, direction) in [
            (b"\x02h".as_slice(), Left),
            (b"\x02j", Down),
            (b"\x02\x1b[107u", Up),
            (b"\x1b[27;5;98~\x1b[27;1;108~", Right),
        ] {
            assert!(
                matches!(input.read(chord), Some(LocalAction::FocusDirection(actual))
                if actual == direction)
            );
        }
        assert!(input.read(b"\x02\x1b[108;2u").is_none());
        input.suspend_input();
        input.ready_navigation_only(0);
        assert!(input.read(b"\x02h").is_none());
    }

    #[test]
    fn ownership_switch_clears_opening_gate_and_new_input_works() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(matches!(
            input.read(b"\x02f"),
            Some(LocalAction::FileToggle)
        ));
        input.begin_switch();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(input.read(b"new").is_none());
        assert_eq!(input.take(), Some(Job::Keys(b"new".to_vec())));
    }

    #[test]
    fn opening_gate_discards_keys_but_keeps_quit_and_cancel() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        input.file_opening(true);
        assert!(input.read(b"discarded").is_none());
        assert!(matches!(
            input.read(b"\x02f"),
            Some(LocalAction::FileToggle)
        ));
        assert!(matches!(input.read(b"\x02q"), Some(LocalAction::Quit)));
        assert!(input.take().is_none());
    }

    #[test]
    fn file_chord_preserves_prior_read_and_reservation_orders_later_input() {
        let mut input = Interactive::new();
        input.enable_workspace_tabs();
        input.ready(&crate::input::test_modes(false, false, false), 0);
        assert!(matches!(
            input.read(b"before\x02ftail"),
            Some(LocalAction::FileToggle)
        ));
        assert_eq!(input.take(), Some(Job::Keys(b"before".to_vec())));
        assert!(!input.input_idle());
        input.drop_taken();
        input.file_opening(false);
        input.next_input = Instant::now();
        assert!(input.reserve_file_paste());
        assert!(input.read(b"after").is_none());
        assert_eq!(input.take(), Some(Job::FilePaste));
        assert!(input.take().is_none());
        input.drop_taken();
        input.next_input = Instant::now();
        assert_eq!(input.take(), Some(Job::Keys(b"after".to_vec())));
    }

    #[test]
    fn cancelling_reserved_file_preserves_only_queued_normal_input() {
        let mut input = Interactive::new();
        assert!(input.reserve_file_paste());
        input.enqueue(Job::Keys(b"later".to_vec()));
        input.cancel_file_reservation();
        assert_eq!(input.bytes, 5);
        assert_eq!(input.take(), Some(Job::Keys(b"later".to_vec())));
    }

    #[test]
    fn file_ack_and_rejection_release_reservation_unknown_discards_old_queue() {
        for (reply, expected) in [
            (r#"{"id":3,"result":{"accepted_bytes":4}}"#, Some(true)),
            (
                r#"{"id":3,"error":{"code":"invalid_request"}}"#,
                Some(false),
            ),
            (r#"{"id":3,"error":{"code":"outcome_unknown"}}"#, None),
        ] {
            let mut input = Interactive::new();
            assert!(input.reserve_file_paste());
            assert_eq!(input.take(), Some(Job::FilePaste));
            input.enqueue(Job::Keys(b"later".to_vec()));
            input.sent(crate::connection::test_pending_input(3, 4));
            let result = input.accept_file(&Utf8Bytes::from(reply.to_owned()));
            assert_eq!(result.ok(), expected);
            input.next_input = Instant::now();
            if expected.is_some() {
                assert_eq!(input.take(), Some(Job::Keys(b"later".to_vec())));
            } else {
                assert!(input.take().is_none());
            }
        }
    }

    #[test]
    fn an_unfinished_outer_paste_is_not_an_idle_input() {
        let mut input = Interactive::new();
        assert!(input.input_idle());
        assert!(input.read(b"\x1b[200~partial").is_none());
        assert!(!input.input_idle());
        assert!(input.read(b"\x1b[201~").is_none());
        assert!(input.input_idle());
    }

    #[test]
    fn queues_at_most_one_active_request_and_bounds_pending_jobs() {
        let mut input = Interactive::new();
        for _ in 0..QUEUE_JOBS {
            input.enqueue(Job::Paste(vec![b'x']));
        }
        assert_eq!(input.queue.len(), QUEUE_JOBS);
        assert_eq!(input.take(), Some(Job::Paste(vec![b'x'])));
        assert_eq!(input.take(), None);
        assert!(input.send_at().is_none());
        input.enqueue(Job::Paste(vec![b'y']));
        assert_eq!(input.queue.len(), QUEUE_JOBS - 1);
        assert_eq!(input.notice(), Some("input queue full"));
        assert!(input.repaint_needed());
    }

    #[test]
    fn selection_pause_preserves_working_capacity_and_discards_queued_input() {
        let mut input = Interactive::new();
        input.enqueue(Job::Keys(b"in flight".to_vec()));
        assert_eq!(input.take(), Some(Job::Keys(b"in flight".to_vec())));
        input.enqueue(Job::Paste(b"old queued paste".to_vec()));
        input.suspend_input();
        assert!(input.queue.is_empty());
        assert_eq!(input.bytes, b"in flight".len());
        assert!(!input.input_idle());
        input.finish_input();
        assert!(input.input_idle());
        assert!(input.take().is_none());
    }

    #[test]
    fn fills_the_byte_limit_without_truncating_or_merging_pastes() {
        let mut input = Interactive::new();
        input.enqueue(Job::Keys(vec![b'a'; INPUT_REQUEST_BYTES - 1]));
        input.enqueue(Job::Keys(vec![b'b']));
        let Some(Job::Keys(first)) = input.queue.front() else {
            panic!("missing batched keys")
        };
        assert_eq!(first.len(), INPUT_REQUEST_BYTES);
        assert_eq!(first.last(), Some(&b'b'));
        for _ in 1..QUEUE_BYTES / INPUT_REQUEST_BYTES {
            input.enqueue(Job::Paste(vec![b'c'; INPUT_REQUEST_BYTES]));
        }
        assert_eq!(input.queue.len(), QUEUE_BYTES / INPUT_REQUEST_BYTES);
        input.enqueue(Job::Paste(vec![b'd']));
        assert_eq!(input.bytes, QUEUE_BYTES);
        assert!(
            input
                .queue
                .iter()
                .skip(1)
                .all(|job| matches!(job, Job::Paste(_)))
        );
        assert_eq!(input.notice(), Some("input queue full"));
    }

    #[test]
    fn clipboard_reserves_its_position_and_releases_unused_capacity() {
        let mut input = Interactive::new();
        input.enqueue(Job::Keys(vec![b'a']));
        input.enqueue(Job::Clipboard);
        input.enqueue(Job::Keys(vec![b'b']));
        assert_eq!(input.take(), Some(Job::Keys(vec![b'a'])));
        input.finish_input();
        input.next_input = Instant::now();
        assert_eq!(input.take(), Some(Job::Clipboard));
        assert!(input.take().is_none());
        assert_eq!(input.clipboard_input(None), vec![CLIPBOARD_KEY]);
        assert_eq!(input.bytes, 2);
        input.finish_input();
        input.next_input = Instant::now();
        assert_eq!(input.take(), Some(Job::Keys(vec![b'b'])));
        input.finish_input();
        input.next_input = Instant::now();
        input.enqueue(Job::ClipboardAlt);
        assert_eq!(input.take(), Some(Job::Clipboard));
        assert_eq!(input.clipboard_input(None), b"\x1bv".to_vec());
        input.finish_input();
    }
}
