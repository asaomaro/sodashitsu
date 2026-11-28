//! Keep input local to one painted run and one request in flight.
use crate::{
    connection::{Error as ConnectionError, INPUT_REQUEST_BYTES, PendingInput},
    input::{
        Action, BranchKey, CLIPBOARD_KEY, Decoder, ForkKey, GitKey, HistoryKey, MachineKey,
        Overlay, PASTE_OVERHEAD, QuestionKey, ScheduleKey, WaitingKey, WorkspaceKey,
    },
    navigation::{Cycle, PaneDirection, TabEdit, TabMove},
    view::Error,
};
use sodashitsu_protocol::clipboard_image::MAX_PATH_BYTES;
use sodashitsu_terminal::render::InputModes;
use std::{borrow::Cow, collections::VecDeque, time::Duration};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Utf8Bytes;

const QUEUE_BYTES: usize = 64 * 1024;
const QUEUE_JOBS: usize = 32;
const INPUT_DELAY: Duration = Duration::from_millis(5);
const REPLY_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Job {
    Keys(Vec<u8>),
    Paste(Vec<u8>),
    Clipboard,
}

impl Job {
    fn bytes(&self) -> usize {
        match self {
            Self::Keys(bytes) | Self::Paste(bytes) => bytes.len(),
            Self::Clipboard => MAX_PATH_BYTES + PASTE_OVERHEAD,
        }
    }
}

pub(crate) enum LocalAction {
    Quit,
    Cycle(Cycle),
    FocusDirection(PaneDirection),
    MoveTab(TabMove),
    Workspace(WorkspaceKey),
    Machine(MachineKey),
    Question(QuestionKey),
    Waiting(WaitingKey),
    Fork(ForkKey),
    ForkBranch(Vec<BranchKey>),
    Schedule(Vec<ScheduleKey>),
    History(HistoryKey),
    Git(Vec<GitKey>),
    EditTab(TabEdit),
}

pub(crate) struct Interactive {
    pub(crate) decoder: Decoder,
    modes: Option<InputModes>,
    before_ready: usize,
    queue: VecDeque<Job>,
    bytes: usize,
    working_bytes: usize,
    waiting: Option<(PendingInput, Instant)>,
    workspace_tabs: bool,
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
            waiting: None,
            workspace_tabs: false,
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

    pub(crate) fn begin_overlay(&mut self, overlay: Overlay, pending: usize) {
        self.suspend_input();
        self.decoder.set_overlay(overlay);
        self.before_ready = pending;
    }

    pub(crate) fn allow_machine_reopen(&mut self) {
        self.decoder.allow_machine_reopen();
    }

    pub(crate) fn input_idle(&self) -> bool {
        self.bytes == 0 && !self.decoder.input_unfinished()
    }

    pub(crate) fn begin_switch(&mut self) {
        self.suspend_input();
        self.bytes = 0;
        self.working_bytes = 0;
        self.waiting = None;
        self.next_input = Instant::now();
    }

    pub(crate) fn suspend_input(&mut self) {
        self.decoder.discard_input();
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

    pub(crate) fn read(&mut self, bytes: &[u8]) -> Option<LocalAction> {
        let now = Instant::now();
        let before_ready = self.before_ready.min(bytes.len());
        if before_ready != 0 {
            self.before_ready -= before_ready;
            let previous = self.decoder.feed(&bytes[..before_ready], false, now);
            if let Some(action) = self.route(previous) {
                return Some(action);
            }
        }
        let eligible = self.is_ready() || self.navigation_only || self.decoder.overlay_open();
        let actions = self.decoder.feed(&bytes[before_ready..], eligible, now);
        self.route(actions)
    }

    pub(crate) fn expire(&mut self) -> Option<LocalAction> {
        let actions = self.decoder.expire(Instant::now());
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
            if let Action::Git(key) = action {
                if self.workspace_tabs {
                    return Some(LocalAction::Git(vec![key]));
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
                Action::Paste(bytes) => self.enqueue(Job::Paste(bytes)),
                Action::Clipboard => self.enqueue(Job::Clipboard),
                Action::PasteLimit => self.set_notice(Some("paste too large")),
                Action::PasteInvalid => self.set_notice(Some("invalid paste text")),
                Action::Quit => unreachable!("local quit was consumed"),
                Action::Cycle(direction) => return Some(LocalAction::Cycle(direction)),
                Action::FocusDirection(direction) if self.workspace_tabs => {
                    return Some(LocalAction::FocusDirection(direction));
                }
                Action::FocusDirection(_) => (),
                Action::MoveTab(_) => unreachable!("local tab action was consumed"),
                Action::Machine(_) => unreachable!("machine action was consumed"),
                Action::Workspace(_) => unreachable!("local workspace action was consumed"),
                Action::Question(_) => unreachable!("local question action was consumed"),
                Action::Waiting(_) => unreachable!("local waiting action was consumed"),
                Action::Fork(_) => unreachable!("local fork action was consumed"),
                Action::ForkBranch(_) => unreachable!("branch action outside its overlay"),
                Action::Schedule(_) => unreachable!("schedule action already consumed"),
                Action::History(_) => unreachable!("history action already consumed"),
                Action::Git(_) => unreachable!("git action already consumed"),
                Action::EditTab(edit) if self.workspace_tabs => {
                    return Some(LocalAction::EditTab(edit));
                }
                Action::EditTab(_) => (),
            }
        }
        None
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
        Some(job)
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
            None => vec![CLIPBOARD_KEY],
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

    fn finish_input(&mut self) {
        self.bytes -= std::mem::take(&mut self.working_bytes);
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
        assert!(input.read(b"\x02N").is_none());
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
    }
}
