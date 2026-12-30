//! Decode the outer TTY before routing any bytes to the selected pane.

use crate::connection::INPUT_REQUEST_BYTES as REQUEST_BYTES;
use crate::navigation::{Cycle, PaneDirection, TabEdit, TabMove};
use sodashitsu_domain::Direction;
use sodashitsu_terminal::render::InputModes;
use std::time::Duration;
use tokio::time::Instant;

mod extended;
pub(crate) mod scrollback;
use extended::ExtendedKey;
use scrollback::{DrawEpoch, OuterMouse};

const BEGIN_PASTE: &[u8] = b"\x1b[200~";
const END_PASTE: &[u8] = b"\x1b[201~";
pub(crate) const PASTE_OVERHEAD: usize = BEGIN_PASTE.len() + END_PASTE.len();
pub(crate) const CLIPBOARD_KEY: u8 = 0x16;
const ESC: u8 = 0x1b;
const PREFIX: u8 = 2;
const ESC_WAIT: Duration = Duration::from_millis(25);
const SEQUENCE_WAIT: Duration = Duration::from_millis(150);
const PREFIX_WAIT: Duration = Duration::from_secs(3);
const MAX_SEQUENCE: usize = 128;
const QUESTION_FORM_PASTE_BYTES: usize = 40_000;
const LOCAL_WORKSPACE_PASTE_BYTES: usize = 512 * 1024;
const LOCAL_WORK_PASTE_BYTES: usize = 256 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Key(Vec<u8>),
    Mouse(OuterMouse),
    BrowseOpen,
    Paste(Vec<u8>),
    Clipboard,
    ClipboardAlt,
    FileToggle,
    PasteLimit,
    PasteInvalid,
    Quit,
    Cycle(Cycle),
    FocusDirection(PaneDirection),
    MoveTab(TabMove),
    Workspace(WorkspaceKey),
    LocalWorkspace(LocalWorkspaceKey),
    LocalWork(LocalWorkspaceKey),
    LocalInspection(LocalWorkspaceKey),
    Machine(MachineKey),
    Question(QuestionKey),
    QuestionForm(QuestionFormKey),
    StaleQuestionForm(QuestionFormKey),
    Waiting(WaitingKey),
    Fork(ForkKey),
    ForkBranch(BranchKey),
    Schedule(ScheduleKey),
    History(HistoryKey),
    Git(GitKey),
    Graph(GraphKey),
    ToolsPanel(ToolsPanelKey),
    Window(WindowKey),
    EditTab(TabEdit),
    TabManagement(TabManagementKey),
    FocusChanged(bool),
    ToggleSidebar,
    EnterResizeMode,
    EnterNavigateMode,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TabManagementKey {
    Add,
    Rename,
    Close,
    WorkspaceOrganize,
    WorkspaceAdd,
    WorkspaceRename,
    WorkspaceClose,
    PaneRename,
    PaneClose,
    PaneArrange,
    PaneTransfer,
    Key(Vec<u8>),
    Paste(Vec<u8>),
    Invalid,
    Cancel,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum GitKey {
    Open,
    Key(Vec<u8>),
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToolsPanelKind {
    Help,
    Goto,
    Monitor,
    Usage,
    Settings,
    Conversation,
    Extensions,
    Notifications,
    Connections,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ToolsPanelKey {
    Open(ToolsPanelKind),
    Key(Vec<u8>),
    Mouse(OuterMouse),
    Cancel,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum GraphKey {
    Open,
    Key(Vec<u8>),
    Paste(Vec<u8>),
    InvalidPaste,
    Mouse(OuterMouse),
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WindowKey {
    Close,
    ToTab,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ForkKey {
    Open,
    Worktree,
    Confirm,
    Cancel,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum BranchKey {
    Insert(String),
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Clear,
    ToggleNotice,
    Invalid,
    Confirm,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HistoryKey {
    Open,
    Up,
    Down,
    Left,
    Right,
    Resume,
    Cancel,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ScheduleKey {
    Open,
    Key(Vec<u8>),
    Paste(String),
    InvalidPaste,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MachineKey {
    Open,
    Up,
    Down,
    Confirm,
    Cancel,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LocalWorkspaceKey {
    Open,
    Key(Vec<u8>),
    Paste(Vec<u8>),
    InvalidPaste,
    Cancel,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorkspaceKey {
    Open,
    Choose(u8),
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuestionKey {
    Choose(usize),
    Confirm,
    Cancel,
    Scroll(Scroll),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum QuestionFormKey {
    Cancel,
    Key(Vec<u8>),
    Paste(String),
    InvalidPaste,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct QuestionFormInput {
    pub(crate) key: QuestionFormKey,
    pub(crate) fresh: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WaitingKey {
    Open,
    Choose(Scroll),
    Defer,
    Resolve,
    Delete,
    Confirm,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scroll {
    Up,
    Down,
    PageUp,
    PageDown,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Overlay {
    #[default]
    None,
    Workspace,
    LocalWorkspace,
    LocalWork,
    LocalInspection,
    Machine,
    Question,
    QuestionForm,
    Waiting,
    Fork,
    ForkBranch,
    Schedule,
    History,
    Git,
    Graph,
    GraphWindow,
    ToolsPanel,
    FileTransfer,
    TabManagementRename,
    TabManagementClose,
    PaneArrangement,
    PaneArrangementReplace,
}

impl Action {
    pub(crate) fn encode(self, modes: &InputModes) -> Self {
        match self {
            Self::Key(mut key) => {
                let final_byte = match key.as_slice() {
                    [ESC, b'[' | b'O', end @ (b'A'..=b'D' | b'F' | b'H')] => Some(*end),
                    b"\x1b[1~" | b"\x1b[7~" => Some(b'H'),
                    b"\x1b[4~" | b"\x1b[8~" => Some(b'F'),
                    _ => None,
                };
                if let Some(end) = final_byte {
                    key.clear();
                    key.extend_from_slice(&[
                        ESC,
                        if modes.application_cursor { b'O' } else { b'[' },
                        end,
                    ]);
                } else if !modes.application_keypad {
                    if let [ESC, b'O', code] = key.as_slice() {
                        if let Some(text) = keypad(*code) {
                            key.clear();
                            key.push(text);
                        }
                    }
                }
                Self::Key(key)
            }
            Self::Paste(body) if modes.bracketed_paste => {
                // Strip embedded END_PASTE (\x1b[201~) to prevent bracketed-paste breakout (herdr encode.ts).
                let sanitized = strip_subslice(&body, END_PASTE);
                if sanitized.len() > REQUEST_BYTES - PASTE_OVERHEAD {
                    return Self::PasteLimit;
                }
                let mut paste = Vec::with_capacity(sanitized.len() + PASTE_OVERHEAD);
                paste.extend_from_slice(BEGIN_PASTE);
                paste.extend_from_slice(&sanitized);
                paste.extend_from_slice(END_PASTE);
                Self::Paste(paste)
            }
            other => other,
        }
    }
}

fn strip_subslice(haystack: &[u8], needle: &[u8]) -> Vec<u8> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return haystack.to_vec();
    }
    let mut out = Vec::with_capacity(haystack.len());
    let mut i = 0;
    while i < haystack.len() {
        if haystack[i..].starts_with(needle) {
            i += needle.len();
        } else {
            out.push(haystack[i]);
            i += 1;
        }
    }
    out
}

fn keypad(code: u8) -> Option<u8> {
    Some(match code {
        b'p'..=b'y' => b'0' + (code - b'p'),
        b'M' => b'\r',
        b'j' => b'*',
        b'k' => b'+',
        b'l' => b',',
        b'm' => b'-',
        b'n' => b'.',
        b'o' => b'/',
        b'X' => b'=',
        _ => return None,
    })
}

#[derive(Default)]
pub(crate) struct Decoder {
    mouse_epoch: Option<DrawEpoch>,
    start_mouse_epoch: Option<DrawEpoch>,
    machine_enabled: bool,
    machine_reopen: bool,
    overlay: Overlay,
    pending: Vec<u8>,
    blocked: usize,
    question_form_stale: usize,
    question_form_drawing: bool,
    pending_until: Option<Instant>,
    prefix: Option<(Instant, bool)>,
    paste: Option<Paste>,
    sequence_tail: Option<SequenceTail>,
    deferred_escape: bool,
    activation_probe_until: Option<Instant>,
}

impl Decoder {
    pub(crate) fn publish_mouse_frame(&mut self, epoch: DrawEpoch) {
        self.mouse_epoch = Some(epoch);
    }

    pub(crate) fn invalidate_mouse_frame(&mut self) {
        self.mouse_epoch = None;
    }

    pub(crate) fn enable_machine(&mut self) {
        self.machine_enabled = true;
    }
    pub(crate) fn set_overlay(&mut self, overlay: Overlay) {
        self.overlay = overlay;
        self.machine_reopen = false;
    }

    pub(crate) fn allow_machine_reopen(&mut self) {
        self.machine_reopen = true;
    }

    pub(crate) fn overlay_open(&self) -> bool {
        self.overlay != Overlay::None
    }

    pub(crate) fn local_workspace_open(&self) -> bool {
        self.overlay == Overlay::LocalWorkspace
    }

    pub(crate) fn local_inspection_open(&self) -> bool {
        self.overlay == Overlay::LocalInspection
    }

    pub(crate) fn local_work_open(&self) -> bool {
        self.overlay == Overlay::LocalWork
    }

    pub(crate) fn git_open(&self) -> bool {
        self.overlay == Overlay::Git
    }

    pub(crate) fn tools_panel_open(&self) -> bool {
        self.overlay == Overlay::ToolsPanel
    }

    pub(crate) fn graph_open(&self) -> bool {
        self.overlay == Overlay::Graph
    }

    pub(crate) fn graph_window_open(&self) -> bool {
        self.overlay == Overlay::GraphWindow
    }

    pub(crate) fn schedule_editing(&self) -> bool {
        self.overlay == Overlay::Schedule
    }

    pub(crate) fn question_form_open(&self) -> bool {
        self.overlay == Overlay::QuestionForm
    }

    pub(crate) fn file_transfer_open(&self) -> bool {
        self.overlay == Overlay::FileTransfer
    }

    pub(crate) fn tab_management_open(&self) -> bool {
        matches!(
            self.overlay,
            Overlay::TabManagementRename
                | Overlay::TabManagementClose
                | Overlay::PaneArrangement
                | Overlay::PaneArrangementReplace
                | Overlay::FileTransfer
        )
    }

    pub(crate) fn tab_management_close_open(&self) -> bool {
        matches!(
            self.overlay,
            Overlay::TabManagementClose | Overlay::PaneArrangementReplace
        )
    }

    pub(crate) fn branch_editing(&self) -> bool {
        self.overlay == Overlay::ForkBranch
    }

    pub(crate) fn discard_input(&mut self) {
        self.question_form_stale = 0;
        self.question_form_drawing = false;
        self.blocked = self.pending.len();
        self.prefix = None;
        self.activation_probe_until = None;
        if let Some(paste) = self.paste.as_mut() {
            paste.eligible = false;
            paste.body = None;
        }
    }

    pub(crate) fn begin_question_form_redraw(&mut self) {
        self.question_form_drawing = true;
        self.question_form_stale = self.pending.len();
    }

    pub(crate) fn finish_question_form_redraw(&mut self, unread: usize) {
        self.question_form_drawing = false;
        self.question_form_stale = self.pending.len().saturating_add(unread);
    }

    pub(crate) fn pasting(&self) -> bool {
        self.paste.is_some()
    }

    pub(crate) fn input_unfinished(&self) -> bool {
        self.pasting() || self.pending.len() > self.blocked
    }

    pub(crate) fn has_local_prefix(&self) -> bool {
        self.prefix.is_some()
    }

    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.activation_probe_until
            .or(self.pending_until)
            .into_iter()
            .chain(self.prefix.map(|(deadline, _)| deadline))
            .min()
    }

    pub(crate) fn feed(&mut self, bytes: &[u8], ready: bool, now: Instant) -> Vec<Action> {
        self.feed_inner(bytes, ready, now, true)
    }

    pub(crate) fn feed_batch(&mut self, bytes: &[u8], ready: bool, now: Instant) -> Vec<Action> {
        self.feed_inner(bytes, ready, now, false)
    }

    fn feed_inner(
        &mut self,
        bytes: &[u8],
        ready: bool,
        now: Instant,
        quarantine_machine: bool,
    ) -> Vec<Action> {
        let mut actions = self.expire(now);
        let mut quarantine = false;
        for byte in bytes {
            if self.pending.is_empty()
                && self.paste.is_none()
                && self.sequence_tail.is_none()
                && *byte == ESC
            {
                self.start_mouse_epoch = if ready && !quarantine {
                    self.mouse_epoch
                } else {
                    None
                };
            }
            self.pending.push(*byte);
            if self.question_form_drawing {
                self.question_form_stale = self.pending.len();
            }
            if !ready || quarantine {
                self.blocked = self.pending.len();
            }
            if quarantine {
                self.drain(now, false, &mut Vec::new());
            } else {
                self.drain(now, false, &mut actions);
                if quarantine_machine && actions.contains(&Action::Machine(MachineKey::Open)) {
                    actions.clear();
                    actions.push(Action::Machine(MachineKey::Open));
                    self.discard_input();
                    quarantine = true;
                }
            }
        }
        actions
    }

    pub(crate) fn expire(&mut self, now: Instant) -> Vec<Action> {
        let mut actions = Vec::new();
        if self.prefix.is_some_and(|(deadline, _)| now >= deadline) {
            self.prefix = None;
        }
        if self.deadline().is_some_and(|deadline| now >= deadline) {
            self.drain(now, true, &mut actions);
        }
        actions
    }

    fn drain(&mut self, now: Instant, mut force: bool, actions: &mut Vec<Action>) {
        let mut consumed = 0;
        while consumed < self.pending.len() {
            let pending = &self.pending[consumed..];
            if let Some(reply) = self.sequence_tail.as_mut() {
                match reply.push(pending[0]) {
                    SequenceStep::Continue => consumed += 1,
                    SequenceStep::Finished => {
                        self.sequence_tail = None;
                        consumed += 1;
                    }
                    SequenceStep::Reread => self.sequence_tail = None,
                }
                continue;
            }
            let (item, length) = match self.paste.as_mut() {
                Some(paste) => {
                    if paste.push(pending[0]) {
                        if let Some(action) = self.paste.take().and_then(Paste::finish) {
                            actions.push(action);
                        }
                    }
                    consumed += 1;
                    continue;
                }
                None => {
                    let blocked = self.blocked.saturating_sub(consumed);
                    let crossed_escape =
                        pending.len() > blocked && ambiguous_escape_prefix(&pending[..blocked]);
                    let parsed = if crossed_escape {
                        self.deferred_escape = true;
                        let deadline = self
                            .activation_probe_until
                            .get_or_insert(now + SEQUENCE_WAIT);
                        if now >= *deadline {
                            // The timer applied to the old candidate. Reread
                            // its new bytes on their own decoder boundaries.
                            force = false;
                            Some((Token::Ignore, blocked))
                        } else {
                            activation_probe(pending, blocked)
                        }
                    } else if self.deferred_escape {
                        deferred_escape(pending, blocked)
                    } else {
                        token(pending, force)
                    };
                    let Some(parsed) = parsed else { break };
                    self.deferred_escape = false;
                    self.activation_probe_until = None;
                    parsed
                }
            };
            let eligible = consumed >= self.blocked;
            match item {
                Token::Paste => {
                    self.paste = Some(Paste::new(
                        eligible,
                        if self.overlay == Overlay::QuestionForm {
                            QUESTION_FORM_PASTE_BYTES
                        } else if self.overlay == Overlay::LocalWorkspace {
                            LOCAL_WORKSPACE_PASTE_BYTES
                        } else if matches!(
                            self.overlay,
                            Overlay::LocalWork | Overlay::LocalInspection
                        ) {
                            LOCAL_WORK_PASTE_BYTES
                        } else {
                            REQUEST_BYTES
                        },
                    ))
                }
                Token::Tail(reply) => self.sequence_tail = Some(reply),
                Token::DeferredCsi => {
                    self.deferred_escape = true;
                    break;
                }
                Token::Key => {
                    if let Some(action) = route_key(
                        &mut self.prefix,
                        now,
                        &pending[..length],
                        eligible,
                        true,
                        self.overlay,
                        self.machine_enabled,
                        self.machine_reopen,
                    ) {
                        actions.push(match action {
                            Action::QuestionForm(key) if consumed < self.question_form_stale => {
                                Action::StaleQuestionForm(key)
                            }
                            other => other,
                        });
                    }
                    if !eligible && force && ambiguous_escape_prefix(&pending[..length]) {
                        // Preserve the boundary if a report starts before activation.
                        self.deferred_escape = true;
                        break;
                    }
                }
                Token::Extended => {
                    let prefix_pending = self.prefix.is_some();
                    if let Some(key) = ExtendedKey::parse(&pending[..length])
                        && self.overlay == Overlay::GraphWindow
                        && let Some(window) = key.graph_window_binding()
                    {
                        self.prefix = None;
                        if eligible {
                            actions.push(Action::Window(window));
                        }
                    } else if let Some(key) = ExtendedKey::parse(&pending[..length])
                        && let Some(bytes) = key.encode()
                        && let Some(action) = route_key(
                            &mut self.prefix,
                            now,
                            &bytes,
                            eligible,
                            key.allows_local_binding()
                                || key.allows_graph_binding(
                                    self.overlay == Overlay::Graph,
                                    prefix_pending,
                                )
                                || (self.overlay == Overlay::GraphWindow
                                    && key.allows_graph_window_prefix(prefix_pending))
                                || (self.overlay == Overlay::QuestionForm
                                    && key.allows_question_form())
                                || (self.overlay == Overlay::FileTransfer
                                    && key.allows_file_transfer())
                                || (matches!(
                                    self.overlay,
                                    Overlay::LocalWorkspace
                                        | Overlay::LocalWork
                                        | Overlay::LocalInspection
                                ) && key.allows_local_workspace())
                                || (self.overlay == Overlay::None
                                    && prefix_pending
                                    && key.allows_workspace_open()),
                            self.overlay,
                            self.machine_enabled,
                            self.machine_reopen,
                        )
                    {
                        actions.push(match action {
                            Action::QuestionForm(key) if consumed < self.question_form_stale => {
                                Action::StaleQuestionForm(key)
                            }
                            other => other,
                        });
                    }
                }
                Token::Mouse => {
                    if eligible
                        && self.start_mouse_epoch.is_some()
                        && self.start_mouse_epoch == self.mouse_epoch
                        && let Some(mouse) =
                            OuterMouse::parse(&pending[..length], self.start_mouse_epoch.unwrap())
                    {
                        actions.push(Action::Mouse(mouse));
                    }
                }
                Token::Focus(focused) => {
                    actions.push(Action::FocusChanged(focused));
                }
                Token::Ignore | Token::Report => {}
            }
            consumed += length;
            if actions.last() == Some(&Action::Machine(MachineKey::Open)) {
                break;
            }
        }
        self.pending.drain(..consumed);
        self.blocked = self.blocked.saturating_sub(consumed);
        self.question_form_stale = self.question_form_stale.saturating_sub(consumed);
        self.pending_until = self
            .pending
            .first()
            .filter(|&&first| first == ESC && !self.deferred_escape)
            .map(|_| {
                now + if self.pending.len() <= 2 {
                    ESC_WAIT
                } else {
                    SEQUENCE_WAIT
                }
            });
    }
}

fn route_key(
    prefix: &mut Option<(Instant, bool)>,
    now: Instant,
    key: &[u8],
    eligible: bool,
    local: bool,
    overlay: Overlay,
    machine_enabled: bool,
    machine_reopen: bool,
) -> Option<Action> {
    if overlay != Overlay::None
        && overlay != Overlay::GraphWindow
        && local
        && eligible
        && key == [ESC]
    {
        *prefix = None;
        return Some(match overlay {
            Overlay::Workspace => Action::Workspace(WorkspaceKey::Cancel),
            Overlay::LocalWorkspace => Action::LocalWorkspace(LocalWorkspaceKey::Cancel),
            Overlay::LocalWork => Action::LocalWork(LocalWorkspaceKey::Cancel),
            Overlay::LocalInspection => Action::LocalInspection(LocalWorkspaceKey::Cancel),
            Overlay::Machine => Action::Machine(MachineKey::Cancel),
            Overlay::Question => Action::Question(QuestionKey::Cancel),
            Overlay::QuestionForm => Action::QuestionForm(QuestionFormKey::Cancel),
            Overlay::Waiting => Action::Waiting(WaitingKey::Cancel),
            Overlay::Fork => Action::Fork(ForkKey::Cancel),
            Overlay::ForkBranch => Action::ForkBranch(BranchKey::Cancel),
            Overlay::Schedule => Action::Schedule(ScheduleKey::Cancel),
            Overlay::History => Action::History(HistoryKey::Cancel),
            Overlay::Git => Action::Git(GitKey::Cancel),
            Overlay::Graph => Action::Graph(GraphKey::Cancel),
            Overlay::ToolsPanel => Action::ToolsPanel(ToolsPanelKey::Cancel),
            Overlay::GraphWindow => unreachable!("window escape is terminal input"),
            Overlay::FileTransfer
            | Overlay::TabManagementRename
            | Overlay::TabManagementClose
            | Overlay::PaneArrangement
            | Overlay::PaneArrangementReplace => Action::TabManagement(TabManagementKey::Cancel),
            Overlay::None => unreachable!("no overlay"),
        });
    }
    if let Some((deadline, eligible_prefix)) = prefix.take() {
        if now < deadline {
            if !local {
                return None;
            }
            if overlay == Overlay::GraphWindow {
                return match key {
                    b"g" if eligible_prefix && eligible => Some(Action::Window(WindowKey::Close)),
                    b"\r" | b"\n" if eligible_prefix && eligible => {
                        Some(Action::Window(WindowKey::ToTab))
                    }
                    b"q" => Some(Action::Quit),
                    _ => None,
                };
            }
            if overlay == Overlay::Machine
                && machine_reopen
                && machine_enabled
                && eligible_prefix
                && eligible
                && key == b"m"
            {
                return Some(Action::Machine(MachineKey::Open));
            }
            if overlay == Overlay::LocalWorkspace {
                return (eligible_prefix && eligible && key == b"q")
                    .then_some(Action::LocalWorkspace(LocalWorkspaceKey::Quit));
            }
            if overlay == Overlay::LocalInspection {
                return (eligible_prefix && eligible && key == b"q")
                    .then_some(Action::LocalInspection(LocalWorkspaceKey::Quit));
            }
            if overlay == Overlay::LocalWork {
                return (eligible_prefix && eligible && key == b"q")
                    .then_some(Action::LocalWork(LocalWorkspaceKey::Quit));
            }
            if overlay != Overlay::None {
                return (key == b"q").then_some(Action::Quit);
            }
            let tab_action_allowed = overlay == Overlay::None && eligible_prefix && eligible;
            return match key {
                b"q" => Some(Action::Quit),
                b"\t" if eligible_prefix && eligible => Some(Action::Cycle(Cycle::Next)),
                b"\x1b[Z" if eligible_prefix && eligible => Some(Action::Cycle(Cycle::Previous)),
                b"n" if eligible_prefix && eligible => {
                    Some(Action::MoveTab(TabMove::Relative(Cycle::Next)))
                }
                b"p" if eligible_prefix && eligible => {
                    Some(Action::MoveTab(TabMove::Relative(Cycle::Previous)))
                }
                b"m" if overlay == Overlay::None
                    && machine_enabled
                    && eligible_prefix
                    && eligible =>
                {
                    Some(Action::Machine(MachineKey::Open))
                }
                b"f" if tab_action_allowed => Some(Action::FileToggle),
                b"[" if tab_action_allowed => Some(Action::BrowseOpen),
                b"u" if tab_action_allowed => Some(Action::Workspace(WorkspaceKey::Open)),
                b"w" if tab_action_allowed => Some(Action::LocalWorkspace(LocalWorkspaceKey::Open)),
                b"L" if tab_action_allowed => Some(Action::LocalWork(LocalWorkspaceKey::Open)),
                b"i" if tab_action_allowed => {
                    Some(Action::LocalInspection(LocalWorkspaceKey::Open))
                }
                b"o" | b"O" if tab_action_allowed => Some(Action::Waiting(WaitingKey::Open)),
                b"F" if tab_action_allowed => Some(Action::Fork(ForkKey::Open)),
                b"S" if tab_action_allowed => Some(Action::Schedule(ScheduleKey::Open)),
                b"H" if tab_action_allowed => Some(Action::History(HistoryKey::Open)),
                b"G" if tab_action_allowed => Some(Action::Git(GitKey::Open)),
                b"a" if tab_action_allowed => Some(Action::Graph(GraphKey::Open)),
                b"?" if tab_action_allowed => Some(Action::ToolsPanel(ToolsPanelKey::Open(
                    ToolsPanelKind::Help,
                ))),
                b"g" if tab_action_allowed => Some(Action::ToolsPanel(ToolsPanelKey::Open(
                    ToolsPanelKind::Goto,
                ))),
                b"r" if tab_action_allowed => Some(Action::EnterResizeMode),
                b"e" if tab_action_allowed => Some(Action::EnterNavigateMode),
                b"R" if tab_action_allowed => Some(Action::ToolsPanel(ToolsPanelKey::Open(
                    ToolsPanelKind::Monitor,
                ))),
                b"$" if tab_action_allowed => Some(Action::ToolsPanel(ToolsPanelKey::Open(
                    ToolsPanelKind::Usage,
                ))),
                b"s" if tab_action_allowed => Some(Action::ToolsPanel(ToolsPanelKey::Open(
                    ToolsPanelKind::Settings,
                ))),
                b"C" if tab_action_allowed => Some(Action::ToolsPanel(ToolsPanelKey::Open(
                    ToolsPanelKind::Conversation,
                ))),
                b"E" if tab_action_allowed => Some(Action::ToolsPanel(ToolsPanelKey::Open(
                    ToolsPanelKind::Extensions,
                ))),
                b"!" if tab_action_allowed => Some(Action::ToolsPanel(ToolsPanelKey::Open(
                    ToolsPanelKind::Notifications,
                ))),
                b"@" if tab_action_allowed => Some(Action::ToolsPanel(ToolsPanelKey::Open(
                    ToolsPanelKind::Connections,
                ))),
                b"U" if tab_action_allowed => {
                    Some(Action::TabManagement(TabManagementKey::WorkspaceOrganize))
                }
                b"N" if tab_action_allowed => {
                    Some(Action::TabManagement(TabManagementKey::WorkspaceAdd))
                }
                b"W" if tab_action_allowed => {
                    Some(Action::TabManagement(TabManagementKey::WorkspaceRename))
                }
                b"D" if tab_action_allowed => {
                    Some(Action::TabManagement(TabManagementKey::WorkspaceClose))
                }
                b"M" if tab_action_allowed => {
                    Some(Action::TabManagement(TabManagementKey::PaneTransfer))
                }
                b"A" if tab_action_allowed => {
                    Some(Action::TabManagement(TabManagementKey::PaneArrange))
                }
                b"P" if tab_action_allowed => {
                    Some(Action::TabManagement(TabManagementKey::PaneRename))
                }
                b"x" if tab_action_allowed => {
                    Some(Action::TabManagement(TabManagementKey::PaneClose))
                }
                b"c" if tab_action_allowed => Some(Action::TabManagement(TabManagementKey::Add)),
                b"," if tab_action_allowed => Some(Action::TabManagement(TabManagementKey::Rename)),
                b"&" if tab_action_allowed => Some(Action::TabManagement(TabManagementKey::Close)),
                b"z" if tab_action_allowed => Some(Action::EditTab(TabEdit::Zoom)),
                b"b" if tab_action_allowed => Some(Action::ToggleSidebar),
                b"v" if tab_action_allowed => {
                    Some(Action::EditTab(TabEdit::Split(Direction::Right)))
                }
                b"-" if tab_action_allowed => {
                    Some(Action::EditTab(TabEdit::Split(Direction::Down)))
                }
                b"h" if tab_action_allowed => Some(Action::FocusDirection(PaneDirection::Left)),
                b"j" if tab_action_allowed => Some(Action::FocusDirection(PaneDirection::Down)),
                b"k" if tab_action_allowed => Some(Action::FocusDirection(PaneDirection::Up)),
                b"l" if tab_action_allowed => Some(Action::FocusDirection(PaneDirection::Right)),
                [digit @ b'1'..=b'9'] if eligible_prefix && eligible => {
                    Some(Action::MoveTab(TabMove::Number(digit - b'0')))
                }
                [PREFIX] if eligible_prefix && eligible => Some(Action::Key(vec![PREFIX])),
                _ => None,
            };
        }
    }
    if local && key == [PREFIX] {
        *prefix = Some((now + PREFIX_WAIT, eligible));
        return None;
    }
    if overlay == Overlay::LocalWorkspace {
        return (local && eligible)
            .then(|| Action::LocalWorkspace(LocalWorkspaceKey::Key(key.to_vec())));
    }
    if overlay == Overlay::LocalInspection {
        return (local && eligible)
            .then(|| Action::LocalInspection(LocalWorkspaceKey::Key(key.to_vec())));
    }
    if overlay == Overlay::LocalWork {
        return (local && eligible)
            .then(|| Action::LocalWork(LocalWorkspaceKey::Key(key.to_vec())));
    }
    if overlay == Overlay::Machine {
        if !local || !eligible {
            return None;
        }
        return match key {
            b"\x1b[A" | b"\x1bOA" => Some(Action::Machine(MachineKey::Up)),
            b"\x1b[B" | b"\x1bOB" => Some(Action::Machine(MachineKey::Down)),
            b"\r" | b"\n" | b"\x1bOM" => Some(Action::Machine(MachineKey::Confirm)),
            _ => None,
        };
    }
    if overlay == Overlay::Question {
        return (local && eligible)
            .then(|| question_key(key))
            .flatten()
            .map(Action::Question);
    }
    if overlay == Overlay::QuestionForm {
        return (local && eligible)
            .then(|| Action::QuestionForm(QuestionFormKey::Key(key.to_vec())));
    }
    if overlay == Overlay::Waiting {
        if !local || !eligible {
            return None;
        }
        let action = match key {
            b"d" => WaitingKey::Defer,
            b"r" => WaitingKey::Resolve,
            b"\x1b[3~" => WaitingKey::Delete,
            _ => match question_key(key)? {
                QuestionKey::Confirm => WaitingKey::Confirm,
                QuestionKey::Scroll(movement) => WaitingKey::Choose(movement),
                _ => return None,
            },
        };
        return Some(Action::Waiting(action));
    }
    if overlay == Overlay::Fork {
        return match (local && eligible, key) {
            (true, b"W") => Some(Action::Fork(ForkKey::Worktree)),
            (true, key) if question_key(key) == Some(QuestionKey::Confirm) => {
                Some(Action::Fork(ForkKey::Confirm))
            }
            _ => None,
        };
    }
    if matches!(
        overlay,
        Overlay::FileTransfer
            | Overlay::TabManagementRename
            | Overlay::TabManagementClose
            | Overlay::PaneArrangement
            | Overlay::PaneArrangementReplace
    ) {
        return (local && eligible).then(|| {
            if key == [3] {
                Action::TabManagement(TabManagementKey::Cancel)
            } else {
                Action::TabManagement(TabManagementKey::Key(key.to_vec()))
            }
        });
    }
    if overlay == Overlay::Git {
        return (local && eligible).then(|| Action::Git(GitKey::Key(key.to_vec())));
    }
    if overlay == Overlay::ToolsPanel {
        return (local && eligible).then(|| Action::ToolsPanel(ToolsPanelKey::Key(key.to_vec())));
    }
    if overlay == Overlay::Graph {
        return (local && eligible).then(|| Action::Graph(GraphKey::Key(key.to_vec())));
    }
    if overlay == Overlay::History {
        if !local || !eligible {
            return None;
        }
        return match key {
            b"\x1b[A" | b"\x1bOA" => Some(Action::History(HistoryKey::Up)),
            b"\x1b[B" | b"\x1bOB" => Some(Action::History(HistoryKey::Down)),
            b"\x1b[D" | b"\x1bOD" => Some(Action::History(HistoryKey::Left)),
            b"\x1b[C" | b"\x1bOC" => Some(Action::History(HistoryKey::Right)),
            b" " => Some(Action::History(HistoryKey::Resume)),
            _ => None,
        };
    }
    if overlay == Overlay::Schedule {
        return (local && eligible).then(|| Action::Schedule(ScheduleKey::Key(key.to_vec())));
    }
    if overlay == Overlay::ForkBranch {
        return (local && eligible)
            .then(|| branch_key(key))
            .flatten()
            .map(Action::ForkBranch);
    }
    if overlay == Overlay::Workspace
        && local
        && eligible
        && let [digit @ b'0'..=b'9'] = key
    {
        return Some(Action::Workspace(WorkspaceKey::Choose(digit - b'0')));
    }
    eligible.then(|| match key {
        [CLIPBOARD_KEY] if local => Action::Clipboard,
        b"\x1bv" | b"\x1bV" if local => Action::ClipboardAlt,
        _ => Action::Key(key.to_vec()),
    })
}

pub(crate) fn branch_key(key: &[u8]) -> Option<BranchKey> {
    Some(match key {
        b"\r" | b"\n" | b"\x1bOM" => BranchKey::Confirm,
        [0x08 | 0x7f] => BranchKey::Backspace,
        [0x0e] => BranchKey::ToggleNotice,
        [0x15] => BranchKey::Clear,
        b"\x1b[3~" => BranchKey::Delete,
        b"\x1b[D" | b"\x1bOD" => BranchKey::Left,
        b"\x1b[C" | b"\x1bOC" => BranchKey::Right,
        b"\x1b[H" | b"\x1bOH" | b"\x1b[1~" | b"\x1b[7~" => BranchKey::Home,
        b"\x1b[F" | b"\x1bOF" | b"\x1b[4~" | b"\x1b[8~" => BranchKey::End,
        b"\x1b[5~" => BranchKey::PageUp,
        b"\x1b[6~" => BranchKey::PageDown,
        _ => {
            let text = std::str::from_utf8(key).ok()?;
            if text.chars().any(char::is_control) {
                return None;
            }
            BranchKey::Insert(text.to_owned())
        }
    })
}

fn question_key(key: &[u8]) -> Option<QuestionKey> {
    Some(match key {
        [digit @ b'1'..=b'9'] => QuestionKey::Choose(usize::from(digit - b'1')),
        b"\r" | b"\n" | b"\x1bOM" => QuestionKey::Confirm,
        b"\x1b[A" | b"\x1bOA" => QuestionKey::Scroll(Scroll::Up),
        b"\x1b[B" | b"\x1bOB" => QuestionKey::Scroll(Scroll::Down),
        b"\x1b[5~" => QuestionKey::Scroll(Scroll::PageUp),
        b"\x1b[6~" => QuestionKey::Scroll(Scroll::PageDown),
        _ => return None,
    })
}

struct Paste {
    body: Option<Vec<u8>>,
    eligible: bool,
    matched: usize,
    limit: usize,
}

impl Paste {
    fn new(eligible: bool, limit: usize) -> Self {
        Self {
            body: eligible.then(Vec::new),
            eligible,
            matched: 0,
            limit,
        }
    }

    fn push(&mut self, byte: u8) -> bool {
        if byte == END_PASTE[self.matched] {
            self.matched += 1;
            return self.matched == END_PASTE.len();
        }
        let held = &END_PASTE[..self.matched];
        self.matched = usize::from(byte == ESC);
        if let Some(body) = &mut self.body {
            if body.len() + held.len() + usize::from(byte != ESC) > self.limit {
                self.body = None;
            } else {
                body.extend_from_slice(held);
                if byte != ESC {
                    body.push(byte);
                }
            }
        }
        false
    }

    fn finish(self) -> Option<Action> {
        if !self.eligible {
            return None;
        }
        Some(match self.body {
            Some(body) if std::str::from_utf8(&body).is_ok() => Action::Paste(body),
            Some(_) => Action::PasteInvalid,
            None => Action::PasteLimit,
        })
    }
}

#[derive(Clone, Copy)]
enum SequenceTail {
    Csi,
    String { osc: bool, escape: bool },
}

enum SequenceStep {
    Continue,
    Finished,
    Reread,
}

impl SequenceTail {
    fn push(&mut self, byte: u8) -> SequenceStep {
        match self {
            Self::Csi => match byte {
                0x20..=0x3f => SequenceStep::Continue,
                0x40..=0x7e => SequenceStep::Finished,
                _ => SequenceStep::Reread,
            },
            Self::String { osc, escape } => {
                if (*osc && byte == 7) || (*escape && byte == b'\\') {
                    return SequenceStep::Finished;
                }
                *escape = byte == ESC;
                SequenceStep::Continue
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Token {
    Key,
    Extended,
    Paste,
    Ignore,
    Report,
    Focus(bool),
    Mouse,
    Tail(SequenceTail),
    DeferredCsi,
}

fn token(bytes: &[u8], force: bool) -> Option<(Token, usize)> {
    let [first, remaining @ ..] = bytes else {
        return None;
    };
    if *first != ESC {
        return character(bytes).or_else(|| force.then_some((Token::Ignore, bytes.len())));
    }
    let [next, tail @ ..] = remaining else {
        return force.then_some((Token::Key, 1));
    };
    match *next {
        b'[' | b'O' => {
            if tail.is_empty() {
                let item = if *next == b'[' {
                    Token::DeferredCsi
                } else {
                    Token::Key
                };
                return force.then_some((item, 2));
            }
            sequence(bytes, force)
        }
        b']' | b'P' | b'_' | b'^' => string_token(bytes, force),
        ESC => {
            if BEGIN_PASTE.starts_with(remaining) || remaining.starts_with(BEGIN_PASTE) {
                if remaining.starts_with(BEGIN_PASTE) || force {
                    return Some((Token::Key, 1));
                }
                return None;
            }
            if tail.first().is_some_and(|byte| matches!(byte, b'[' | b'O')) {
                return token(remaining, force).map(|(item, length)| match item {
                    Token::Key => (Token::Key, length + 1),
                    Token::Extended => (Token::Ignore, length + 1),
                    _ => (Token::Key, 1),
                });
            }
            if tail
                .first()
                .is_some_and(|byte| matches!(byte, b']' | b'P' | b'_' | b'^'))
            {
                return string_token(remaining, force).map(|(item, _)| match item {
                    Token::Key => (Token::Key, 2),
                    _ => (Token::Key, 1),
                });
            }
            (force || !tail.is_empty()).then_some((Token::Key, 2))
        }
        _ => character(remaining).map(|(item, length)| (item, length + 1)),
    }
}

fn ambiguous_escape_prefix(bytes: &[u8]) -> bool {
    matches!(bytes, [ESC] | [ESC, b']' | b'P' | b'_' | b'^']) || bytes.starts_with(b"\x1b[")
}

// A stale Escape can be the start of a late terminal reply or paste marker.
// Keep newly typed bytes available until the whole candidate is confirmed.
fn activation_probe(bytes: &[u8], blocked: usize) -> Option<(Token, usize)> {
    let bytes = &bytes[..bytes.len().min(MAX_SEQUENCE)];
    let reread = Some((Token::Ignore, blocked));
    let body = &bytes[2..];
    match bytes[1] {
        b'[' => match deferred_csi(bytes, blocked) {
            Some((Token::Ignore | Token::Tail(_), _)) => return reread,
            Some((_, length)) if bytes[2..length].iter().any(|&byte| byte < 0x20) => return reread,
            Some(result) => return Some(result),
            None if body.iter().any(|&byte| byte < 0x20) => return reread,
            None => {}
        },
        b']' | b'P' | b'_' | b'^' => match string_token(bytes, false) {
            Some((Token::Tail(_), _)) => {
                let body = body.strip_suffix(&[ESC]).unwrap_or(body);
                if body.iter().any(|&byte| byte < 0x20) {
                    return reread;
                }
            }
            Some((Token::Ignore, length)) => return Some((Token::Ignore, length)),
            Some(_) => return reread,
            None => {}
        },
        _ => return reread,
    }
    (bytes.len() == MAX_SEQUENCE).then_some((Token::Ignore, blocked))
}

// A report can finish after activation or after the key timer. Retain its
// prefix until the parser can identify it or resume with the new bytes.
fn deferred_escape(bytes: &[u8], blocked: usize) -> Option<(Token, usize)> {
    match bytes.get(1)? {
        b'[' => deferred_csi(bytes, blocked),
        b']' | b'P' | b'_' | b'^' => {
            let (item, length) = string_token(bytes, false)?;
            if matches!(item, Token::Key) && blocked == 1 {
                return Some((Token::Ignore, 1));
            }
            Some((item, length))
        }
        _ => Some((Token::Ignore, 1)),
    }
}

fn deferred_csi(bytes: &[u8], blocked: usize) -> Option<(Token, usize)> {
    let (item, length) = sequence(bytes, false)?;
    let known_key = blocked != 1 && known_csi_key(&bytes[..length]);
    if matches!(item, Token::Ignore) || matches!(item, Token::Key) && !known_key {
        return if blocked == 0 {
            Some((Token::Key, 2))
        } else {
            Some((Token::Ignore, blocked.min(length)))
        };
    }
    Some((item, length))
}

fn known_csi_key(bytes: &[u8]) -> bool {
    let [ESC, b'[', body @ .., final_byte] = bytes else {
        return false;
    };
    body.iter()
        .all(|byte| byte.is_ascii_digit() || matches!(*byte, b';' | b':'))
        && (matches!(final_byte, b'A'..=b'D' | b'F' | b'H' | b'P'..=b'S' | b'Z')
            || *final_byte == b'~' && !body.is_empty())
}

fn character(bytes: &[u8]) -> Option<(Token, usize)> {
    let first = *bytes.first()?;
    let width = match first {
        0..=0x7f => 1,
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => return Some((Token::Ignore, 1)),
    };
    if let Some(invalid) = bytes
        .iter()
        .take(width)
        .skip(1)
        .position(|byte| !matches!(byte, 0x80..=0xbf))
    {
        return Some((Token::Ignore, invalid + 1));
    }
    let scalar = bytes.get(..width)?;
    let item = if std::str::from_utf8(scalar).is_ok() {
        Token::Key
    } else {
        Token::Ignore
    };
    Some((item, width))
}

fn sequence(bytes: &[u8], force: bool) -> Option<(Token, usize)> {
    let csi = bytes[1] == b'[';
    let mut end = 2;
    while bytes
        .get(end)
        .is_some_and(|byte| matches!(byte, 0x30..=0x3f))
    {
        end += 1;
    }
    while bytes
        .get(end)
        .is_some_and(|byte| matches!(byte, 0x20..=0x2f))
    {
        end += 1;
    }
    let params = &bytes[2..end];
    let report =
        csi && (params.starts_with(b"?") || params.starts_with(b">") || params.contains(&b'$'));
    if end >= MAX_SEQUENCE {
        return Some((Token::Tail(SequenceTail::Csi), end));
    }
    let Some(&final_byte) = bytes.get(end) else {
        if !force {
            return None;
        }
        if csi {
            return Some((Token::DeferredCsi, end));
        }
        return Some((Token::Key, 1));
    };
    if !(0x40..=0x7e).contains(&final_byte) {
        return Some(if report {
            (Token::Ignore, end)
        } else {
            (Token::Key, 2)
        });
    }
    let length = end + 1;
    if &bytes[..length] == BEGIN_PASTE {
        return Some((Token::Paste, length));
    }
    if params.is_empty() && csi && final_byte == b'M' {
        let mut length = length;
        for _ in 0..3 {
            let Some((_, count)) = character(&bytes[length..]) else {
                return force.then_some((Token::Ignore, bytes.len()));
            };
            length += count;
        }
        return Some((Token::Report, length));
    }
    if csi && params.starts_with(b"<") && matches!(final_byte, b'M' | b'm') {
        return Some((Token::Mouse, length));
    }
    if csi && params.is_empty() && matches!(final_byte, b'I' | b'O') {
        return Some((Token::Focus(final_byte == b'I'), length));
    }
    if csi && (terminal_report(params, final_byte) || &bytes[..length] == END_PASTE) {
        return Some((Token::Report, length));
    }
    if report || csi && params.starts_with(b"<") {
        return Some((Token::Ignore, length));
    }
    let extended = match final_byte {
        b'u' => !params.is_empty(),
        b'~' => {
            matches!(params.strip_prefix(b"27"), Some([] | [b';' | b':', ..]))
                || params.contains(&b':')
        }
        b'A'..=b'D' | b'F' | b'H' | b'P'..=b'S' => params.contains(&b':'),
        _ => false,
    };
    if csi && extended {
        return Some((Token::Extended, length));
    }
    Some((Token::Key, length))
}

fn terminal_report(params: &[u8], final_byte: u8) -> bool {
    if params.is_empty() {
        return matches!(final_byte, b'I' | b'O');
    }
    if let Some(body) = params.strip_prefix(b"<") {
        return matches!(final_byte, b'M' | b'm') && decimal_fields(body, 3);
    }
    let private = matches!(params[0], b'?' | b'>');
    let body = if private { &params[1..] } else { params };
    if final_byte == b'y' {
        return body
            .strip_suffix(b"$")
            .is_some_and(|prefix| decimal_fields(prefix, 2));
    }
    if private {
        return matches!(final_byte, b'c' | b'm' | b'n' | b'u' | b'R')
            && body.split(|byte| *byte == b';').all(decimal);
    }
    match final_byte {
        b'R' => decimal_fields(params, 2),
        b'n' => matches!(params, b"0" | b"3"),
        b't' => {
            matches!(
                params.split(|byte| *byte == b';').next(),
                Some(b"3" | b"4" | b"5" | b"6" | b"8" | b"9")
            ) && decimal_fields(params, 3)
        }
        _ => false,
    }
}

fn decimal_fields(params: &[u8], count: usize) -> bool {
    let mut fields = params.split(|byte| *byte == b';');
    fields.clone().count() == count && fields.all(decimal)
}

fn decimal(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(u8::is_ascii_digit)
}

fn string_token(bytes: &[u8], force: bool) -> Option<(Token, usize)> {
    if let Some(length) = string_reply(bytes) {
        return Some((Token::Ignore, length));
    }
    let Some(&first) = bytes.get(2) else {
        return force.then_some((Token::Key, 2));
    };
    let osc = bytes[1] == b']';
    // Complete strings use the same grammar as the TypeScript decoder. A
    // recognizable response also keeps its frame across TTY read boundaries.
    let recognized = match bytes[1] {
        b']' => first.is_ascii_digit(),
        b'P' => first.is_ascii_digit() || matches!(first, b'$' | b'+' | b'!'),
        b'_' => first == b'G',
        _ => false,
    };
    if recognized {
        return Some((Token::Tail(SequenceTail::String { osc, escape: false }), 2));
    }
    Some((Token::Key, 2))
}

fn string_reply(bytes: &[u8]) -> Option<usize> {
    let osc = bytes[1] == b']';
    if osc && !bytes.get(2).is_some_and(u8::is_ascii_digit) {
        return None;
    }
    for (index, &byte) in bytes.iter().enumerate().skip(2) {
        match byte {
            0x07 if osc => return Some(index + 1),
            ESC if bytes.get(index + 1) == Some(&b'\\') && index > 2 => return Some(index + 2),
            0..=0x1f => return None,
            _ => {}
        }
    }
    None
}

#[cfg(test)]
pub(crate) fn test_modes(cursor: bool, keypad: bool, paste: bool) -> InputModes {
    InputModes {
        application_cursor: cursor,
        application_keypad: keypad,
        bracketed_paste: paste,
        focus_reporting: false,
        mouse_click: false,
        mouse_motion: false,
        mouse_drag: false,
        mouse_sgr: false,
        mouse_utf8: false,
        alternate_scroll: false,
        line_feed_new_line: false,
        disambiguate_escape_codes: false,
        report_event_types: false,
        report_alternate_keys: false,
        report_all_keys_as_escape: false,
        report_associated_text: false,
    }
}

#[cfg(test)]
mod tests;
