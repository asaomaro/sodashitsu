//! Unified TUI tools panels: Help (`Ctrl-B ?`), Goto (`Ctrl-B g`), Resource Monitor (`Ctrl-B r`),
//! Usage (`Ctrl-B $`), Settings (`Ctrl-B s`), Conversation/Subagents (`Ctrl-B C`), and
//! Extensions (`Ctrl-B E`).

use super::{OverlayEvent, Viewer, overlay_heartbeat};
use crate::{
    connection::Endpoint,
    input::{Overlay, ToolsPanelKey, ToolsPanelKind},
    screen::{CursorMode, Size},
    view::{Error, Exit},
};
use hyper::Method;
use serde_json::{Value, json};
use std::fmt::Write as _;
use uuid::Uuid;

const ALL_KINDS: [ToolsPanelKind; 9] = [
    ToolsPanelKind::Help,
    ToolsPanelKind::Goto,
    ToolsPanelKind::Monitor,
    ToolsPanelKind::Usage,
    ToolsPanelKind::Settings,
    ToolsPanelKind::Conversation,
    ToolsPanelKind::Extensions,
    ToolsPanelKind::Notifications,
    ToolsPanelKind::Connections,
];

#[derive(Clone, Debug)]
struct GotoEntry {
    workspace_label: String,
    tab_label: String,
    pane_label: String,
    cwd: String,
    tab_id: Uuid,
    pane_id: Uuid,
    state: Option<crate::screen::AgentDisplayState>,
}

#[derive(Clone, Debug, Default)]
struct InteractiveSettings {
    assistant_enabled: bool,
    assistant_supported: bool,
    vscode_enabled: bool,
    vscode_allow_input: bool,
    vscode_allow_fit: bool,
    auto_resume_enabled: bool,
    endpoint_required: bool,
    desktop_enabled: bool,
    desktop_allow_input: bool,
    desktop_allow_elevated: bool,
    desktop_allow_monitors: bool,
    desktop_allow_virtual_display: bool,
    desktop_allow_microphone: bool,
    desktop_allow_system_audio: bool,
    desktop_allow_clipboard: bool,
    desktop_allow_display_resize: bool,
    desktop_allow_unlock: bool,
    hooks: [(String, String); 7],
}

#[derive(Clone, Debug)]
struct ExtensionEntry {
    key: String,
    name: String,
    state: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingAction {
    ToggleSetting(usize, usize),
    RestartExtension,
    ReloadExtensions,
    ShowExtensionLog,
}

#[derive(Clone, Debug)]
struct PanelPayload {
    kind: ToolsPanelKind,
    lines: Vec<String>,
    goto_entries: Vec<GotoEntry>,
    settings: Option<InteractiveSettings>,
    extensions: Vec<ExtensionEntry>,
    notice: Option<String>,
}

struct PanelState {
    kind: ToolsPanelKind,
    scroll: usize,
    selected: usize,
    settings_section: usize,
    filter: String,
    help_searching: bool,
    goto_searching: bool,
    goto_state_filter: Option<crate::screen::AgentDisplayState>,
    lines: Vec<String>,
    goto_entries: Vec<GotoEntry>,
    settings: InteractiveSettings,
    extensions: Vec<ExtensionEntry>,
    extension_log_lines: Vec<String>,
    notice: String,
    dirty_fetch: bool,
    pending_action: Option<PendingAction>,
    jump_target: Option<(Uuid, Uuid)>,
    open_graph_on_close: bool,
}

const SETTINGS_SECTIONS: [&str; 6] = [
    "端末版・表示",
    "テーマ(17種)",
    "通知・操作",
    "デスクトップ共有",
    "VSCode共有",
    "エージェント連携",
];

const THEME_IDS: [(&str, &str); 19] = [
    ("dracula", "Dracula (暗)"),
    ("tokyo-night", "Tokyo Night (暗)"),
    ("catppuccin", "Catppuccin Mocha (暗)"),
    ("nord", "Nord (暗)"),
    ("gruvbox", "Gruvbox Dark (暗)"),
    ("one-dark", "One Dark (暗)"),
    ("solarized", "Solarized Dark (暗)"),
    ("kanagawa", "Kanagawa (暗)"),
    ("rose-pine", "Rosé Pine (暗)"),
    ("vesper", "Vesper (暗)"),
    ("catppuccin-latte", "Catppuccin Latte (明)"),
    ("tokyo-night-day", "Tokyo Night Day (明)"),
    ("gruvbox-light", "Gruvbox Light (明)"),
    ("one-light", "One Light (明)"),
    ("solarized-light", "Solarized Light (明)"),
    ("kanagawa-lotus", "Kanagawa Lotus (明)"),
    ("rose-pine-dawn", "Rosé Pine Dawn (明)"),
    ("sodashitsu-assistant", "Sodashitsu (明)"),
    ("sodashitsu-assistant-dark", "Sodashitsu Dark (暗)"),
];

impl PanelState {
    fn settings_row_count(&self) -> usize {
        match self.settings_section % SETTINGS_SECTIONS.len() {
            0 => 12, // TUI/Display (+paneGaps +tabBarPosition +hideSingle +rightClock)
            1 => 20, // transparentBg + 19 themes
            2 => 6,  // Notify (toast/desktop/sound) + copyOnSelect + confirmClose + forwardBell
            3 => 11, // 10 desktop sharing toggles + endpoint auth
            4 => 3,  // VSCode sharing
            _ => 9,  // Agent integrations (auto-resume + assistant + 7 CLI hooks)
        }
    }

    fn new(kind: ToolsPanelKind) -> Self {
        let mut s = Self {
            kind,
            scroll: 0,
            selected: 0,
            settings_section: 0,
            filter: String::new(),
            help_searching: false,
            goto_searching: false,
            goto_state_filter: None,
            lines: Vec::new(),
            goto_entries: Vec::new(),
            settings: InteractiveSettings::default(),
            extensions: Vec::new(),
            extension_log_lines: Vec::new(),
            notice: String::new(),
            dirty_fetch: kind != ToolsPanelKind::Help,
            pending_action: None,
            jump_target: None,
            open_graph_on_close: false,
        };
        if kind == ToolsPanelKind::Help {
            s.lines = help_lines();
        }
        s
    }

    fn switch_kind(&mut self, next: ToolsPanelKind) {
        self.kind = next;
        self.scroll = 0;
        self.selected = 0;
        self.filter.clear();
        self.help_searching = false;
        self.goto_searching = false;
        self.goto_state_filter = None;
        self.extension_log_lines.clear();
        self.notice.clear();
        if next == ToolsPanelKind::Help {
            self.lines = help_lines();
            self.dirty_fetch = false;
        } else {
            self.lines.clear();
            self.dirty_fetch = true;
        }
    }

    fn filtered_goto(&self) -> Vec<&GotoEntry> {
        let q = self.filter.trim().to_ascii_lowercase();
        self.goto_entries
            .iter()
            .filter(|e| {
                let state_ok = match self.goto_state_filter {
                    None => true,
                    Some(want) => e.state == Some(want),
                };
                state_ok
                    && (q.is_empty()
                        || e.workspace_label.to_ascii_lowercase().contains(&q)
                        || e.tab_label.to_ascii_lowercase().contains(&q)
                        || e.pane_label.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }

    /// Returns `true` when the overlay should close.
    fn handle_key(&mut self, key: ToolsPanelKey) -> bool {
        match key {
            ToolsPanelKey::Cancel => {
                if self.kind == ToolsPanelKind::Help
                    && (!self.filter.is_empty() || self.help_searching)
                {
                    self.help_searching = false;
                    self.filter.clear();
                    self.lines = help_lines();
                    self.scroll = 0;
                    self.notice.clear();
                    return false;
                }
                if self.kind == ToolsPanelKind::Goto
                    && (self.goto_searching
                        || !self.filter.is_empty()
                        || self.goto_state_filter.is_some())
                {
                    self.goto_searching = false;
                    self.filter.clear();
                    self.goto_state_filter = None;
                    self.selected = 0;
                    self.notice.clear();
                    return false;
                }
                return true;
            }
            ToolsPanelKey::Open(kind) => {
                self.switch_kind(kind);
                return false;
            }
            ToolsPanelKey::Mouse(_) => {
                return false;
            }
            ToolsPanelKey::Key(bytes) => {
                // Tab / Shift-Tab cycles panels
                if bytes == b"\t" {
                    let idx = ALL_KINDS.iter().position(|k| *k == self.kind).unwrap_or(0);
                    self.switch_kind(ALL_KINDS[(idx + 1) % ALL_KINDS.len()]);
                    return false;
                }
                if bytes == b"\x1b[Z" {
                    let idx = ALL_KINDS.iter().position(|k| *k == self.kind).unwrap_or(0);
                    self.switch_kind(ALL_KINDS[(idx + ALL_KINDS.len() - 1) % ALL_KINDS.len()]);
                    return false;
                }

                // Goto state filter (a/b/w/d/i) & `/` incremental search
                if self.kind == ToolsPanelKind::Goto {
                    match bytes.as_slice() {
                        b"\r" | b"\n" => {
                            let filtered = self.filtered_goto();
                            if let Some(entry) = filtered.get(self.selected) {
                                self.jump_target = Some((entry.tab_id, entry.pane_id));
                                return true;
                            }
                            return false;
                        }
                        b"\x1b[A" | b"\x1bOA" => {
                            self.selected = self.selected.saturating_sub(1);
                            return false;
                        }
                        b"\x1b[B" | b"\x1bOB" => {
                            let max = self.filtered_goto().len().saturating_sub(1);
                            self.selected = (self.selected + 1).min(max);
                            return false;
                        }
                        b"k" if !self.goto_searching => {
                            self.selected = self.selected.saturating_sub(1);
                            return false;
                        }
                        b"j" if !self.goto_searching => {
                            let max = self.filtered_goto().len().saturating_sub(1);
                            self.selected = (self.selected + 1).min(max);
                            return false;
                        }
                        b"/" if !self.goto_searching => {
                            self.goto_searching = true;
                            return false;
                        }
                        b"a" if !self.goto_searching => {
                            self.goto_state_filter = None;
                            self.selected = 0;
                            return false;
                        }
                        b"b" if !self.goto_searching => {
                            self.goto_state_filter =
                                Some(crate::screen::AgentDisplayState::Blocked);
                            self.selected = 0;
                            return false;
                        }
                        b"w" if !self.goto_searching => {
                            self.goto_state_filter =
                                Some(crate::screen::AgentDisplayState::Working);
                            self.selected = 0;
                            return false;
                        }
                        b"d" if !self.goto_searching => {
                            self.goto_state_filter = Some(crate::screen::AgentDisplayState::Done);
                            self.selected = 0;
                            return false;
                        }
                        b"i" if !self.goto_searching => {
                            self.goto_state_filter = Some(crate::screen::AgentDisplayState::Idle);
                            self.selected = 0;
                            return false;
                        }
                        b"\x7f" | b"\x08" => {
                            self.filter.pop();
                            self.selected = 0;
                            return false;
                        }
                        b"q" | b"Q" | b"r" | [b'1'..=b'9'] if !self.goto_searching => {
                            // Fall through to common ToolsPanel close/refresh/panel-switch bindings
                        }
                        _ => {
                            if self.goto_searching
                                && let Ok(text) = std::str::from_utf8(&bytes)
                                && text.chars().all(|c| !c.is_control())
                                && self.filter.len() < 80
                            {
                                self.filter.push_str(text);
                                self.selected = 0;
                            }
                            return false;
                        }
                    }
                }

                // Help `/` incremental search filter (TS HelpDialog.ts / Herdr parity)
                if self.kind == ToolsPanelKind::Help && (self.help_searching || bytes == b"/") {
                    if bytes == b"/" && !self.help_searching {
                        self.help_searching = true;
                        if self.filter.is_empty() {
                            self.filter.push('/');
                        }
                        self.notice = "検索: / (入力で絞込・Enterで確定・Escで解除)".into();
                        return false;
                    }
                    match bytes.as_slice() {
                        b"\x1b" => {
                            self.help_searching = false;
                            self.filter.clear();
                            self.lines = help_lines();
                            self.scroll = 0;
                            self.notice.clear();
                            return false;
                        }
                        b"\r" | b"\n" => {
                            self.help_searching = false;
                            if self.filter == "/" {
                                self.filter.clear();
                                self.lines = help_lines();
                                self.notice.clear();
                            } else if !self.filter.is_empty() {
                                self.notice = format!(
                                    "検索中: {} ({}件・j/kでスクロール・Escで解除)",
                                    self.filter,
                                    self.lines.len()
                                );
                            }
                            return false;
                        }
                        b"\x7f" | b"\x08" => {
                            self.filter.pop();
                            let query = self.filter.trim_start_matches('/').to_ascii_lowercase();
                            self.lines = if query.is_empty() {
                                help_lines()
                            } else {
                                help_lines()
                                    .into_iter()
                                    .filter(|l| l.to_ascii_lowercase().contains(&query))
                                    .collect()
                            };
                            self.scroll = 0;
                            if self.filter.is_empty() {
                                self.help_searching = false;
                                self.notice.clear();
                            } else {
                                self.notice =
                                    format!("検索: {} ({}件)", self.filter, self.lines.len());
                            }
                            return false;
                        }
                        _ => {
                            if let Ok(text) = std::str::from_utf8(&bytes)
                                && text.chars().all(|c| !c.is_control())
                                && self.filter.len() < 80
                            {
                                self.filter.push_str(text);
                                let query =
                                    self.filter.trim_start_matches('/').to_ascii_lowercase();
                                self.lines = help_lines()
                                    .into_iter()
                                    .filter(|l| l.to_ascii_lowercase().contains(&query))
                                    .collect();
                                self.scroll = 0;
                                self.notice =
                                    format!("検索: {} ({}件)", self.filter, self.lines.len());
                                return false;
                            }
                        }
                    }
                }

                // General navigation across Help / Monitor / Usage / Settings / Conversation / Extensions
                match bytes.as_slice() {
                    b"q" | b"Q" => return true,
                    b"r" if self.kind != ToolsPanelKind::Help => {
                        self.dirty_fetch = true;
                        self.extension_log_lines.clear();
                        self.notice = "更新中...".into();
                    }
                    b"R" if self.kind == ToolsPanelKind::Extensions => {
                        self.pending_action = Some(PendingAction::ReloadExtensions);
                        self.notice = "全拡張機能を再読込中...".into();
                    }
                    b"R" if self.kind != ToolsPanelKind::Help => {
                        self.dirty_fetch = true;
                        self.notice = "更新中...".into();
                    }
                    b"l" | b"L" if self.kind == ToolsPanelKind::Extensions => {
                        if !self.extensions.is_empty() {
                            self.pending_action = Some(PendingAction::ShowExtensionLog);
                            self.notice = "拡張機能ログを取得中...".into();
                        }
                    }
                    b"\x1b[A" | b"\x1bOA" | b"k" => {
                        if self.kind == ToolsPanelKind::Settings
                            || self.kind == ToolsPanelKind::Extensions
                        {
                            self.selected = self.selected.saturating_sub(1);
                        } else {
                            self.scroll = self.scroll.saturating_sub(1);
                        }
                    }
                    b"\x1b[D" | b"\x1bOD" | b"h" if self.kind == ToolsPanelKind::Settings => {
                        self.settings_section = (self.settings_section + SETTINGS_SECTIONS.len()
                            - 1)
                            % SETTINGS_SECTIONS.len();
                        self.selected = 0;
                        self.scroll = 0;
                    }
                    b"\x1b[C" | b"\x1bOC" | b"l" if self.kind == ToolsPanelKind::Settings => {
                        self.settings_section =
                            (self.settings_section + 1) % SETTINGS_SECTIONS.len();
                        self.selected = 0;
                        self.scroll = 0;
                    }
                    b"\x1b[B" | b"\x1bOB" | b"j" => {
                        if self.kind == ToolsPanelKind::Settings {
                            let max = self.settings_row_count().saturating_sub(1);
                            self.selected = (self.selected + 1).min(max);
                        } else if self.kind == ToolsPanelKind::Extensions {
                            let max = self.extensions.len().saturating_sub(1);
                            self.selected = (self.selected + 1).min(max);
                        } else {
                            self.scroll = self.scroll.saturating_add(1);
                        }
                    }
                    b"\x1b[5~" => {
                        self.scroll = self.scroll.saturating_sub(10);
                    }
                    b"\x1b[6~" => {
                        self.scroll = self.scroll.saturating_add(10);
                    }
                    b"\r" | b"\n" | b" " if self.kind == ToolsPanelKind::Settings => {
                        self.pending_action = Some(PendingAction::ToggleSetting(
                            self.settings_section,
                            self.selected,
                        ));
                        self.notice = "設定を更新中...".into();
                    }
                    b"\r" | b"\n" | b" " if self.kind == ToolsPanelKind::Extensions => {
                        if !self.extensions.is_empty() {
                            self.pending_action = Some(PendingAction::RestartExtension);
                            self.notice = "拡張機能を再起動中...".into();
                        }
                    }
                    b"1" => self.switch_kind(ToolsPanelKind::Help),
                    b"2" => self.switch_kind(ToolsPanelKind::Goto),
                    b"3" => self.switch_kind(ToolsPanelKind::Monitor),
                    b"4" => self.switch_kind(ToolsPanelKind::Usage),
                    b"5" => self.switch_kind(ToolsPanelKind::Settings),
                    b"6" => self.switch_kind(ToolsPanelKind::Conversation),
                    b"7" => self.switch_kind(ToolsPanelKind::Extensions),
                    b"8" => self.switch_kind(ToolsPanelKind::Notifications),
                    b"9" => self.switch_kind(ToolsPanelKind::Connections),
                    _ => {}
                }
            }
        }
        false
    }

    /// Handle mouse clicks/scroll inside ToolsPanel (left sidebar switcher, top panel tabs,
    /// body rows, and mouse wheel). Returns `true` when the overlay should close.
    fn handle_mouse(&mut self, mouse: crate::input::scrollback::OuterMouse, size: Size) -> bool {
        use crate::input::scrollback::MouseKind;
        let (sidebar, main, _) = crate::tab_layout::chrome_regions(size);
        if mouse.kind == MouseKind::Wheel && matches!(mouse.button, 64 | 65) {
            if mouse.button == 64 {
                self.scroll = self.scroll.saturating_sub(3);
            } else {
                self.scroll = self.scroll.saturating_add(3);
            }
            return false;
        }
        if mouse.kind != MouseKind::Down || mouse.button != 0 {
            return false;
        }
        // Left sidebar switcher & collapse
        if let Some(sb) = sidebar
            && let Some(hit) = crate::screen::sidebar_switcher_hit(sb, mouse.x, mouse.y)
        {
            match hit {
                crate::screen::SidebarHit::ScreenTerminal => return true,
                crate::screen::SidebarHit::ScreenGraph => {
                    self.open_graph_on_close = true;
                    return true;
                }
                crate::screen::SidebarHit::ScreenMonitor => {
                    self.switch_kind(ToolsPanelKind::Usage);
                }
                crate::screen::SidebarHit::ScreenSchedule => {
                    self.switch_kind(ToolsPanelKind::Connections);
                }
                crate::screen::SidebarHit::Collapse => {
                    let _ = crate::screen::toggle_sidebar();
                }
                _ => {}
            }
            return false;
        }
        // Top ToolsPanel tab bar inside main area
        if mouse.y == main.row && mouse.x >= main.column && mouse.x < main.column + main.width {
            let lx = mouse.x - main.column;
            let cols = main.width.max(24);
            let mut bar_used = 9usize;
            for kind in ALL_KINDS {
                let label = match kind {
                    ToolsPanelKind::Help => "1:ヘルプ(?)",
                    ToolsPanelKind::Goto => "2:移動(g)",
                    ToolsPanelKind::Monitor => "3:監視(R)",
                    ToolsPanelKind::Usage => "4:利用状況($)",
                    ToolsPanelKind::Settings => "5:設定(s)",
                    ToolsPanelKind::Conversation => "6:会話(C)",
                    ToolsPanelKind::Extensions => "7:拡張(E)",
                    ToolsPanelKind::Notifications => "8:通知(!)",
                    ToolsPanelKind::Connections => "9:接続(@)",
                };
                let need = display_width(label) + if kind == self.kind { 3 } else { 1 };
                if bar_used + need > cols {
                    break;
                }
                if lx >= bar_used && lx < bar_used + need {
                    self.switch_kind(kind);
                    return false;
                }
                bar_used += need;
            }
            return false;
        }
        // Clickable body rows in Goto / Settings / Extensions
        if mouse.x > main.column
            && mouse.x + 1 < main.column + main.width
            && mouse.y >= main.row + 2
            && mouse.y + 2 < main.row + main.height
        {
            let body_row = (mouse.y - (main.row + 2)) + self.scroll;
            match self.kind {
                ToolsPanelKind::Goto => {
                    if body_row >= 3 {
                        let idx = body_row - 3;
                        let filtered = self.filtered_goto();
                        if let Some(entry) = filtered.get(idx) {
                            if self.selected == idx {
                                self.jump_target = Some((entry.tab_id, entry.pane_id));
                                return true;
                            }
                            self.selected = idx;
                        }
                    }
                }
                ToolsPanelKind::Settings => {
                    if body_row == 0 {
                        // Clickable section bar: `セクション (←/→・h/l): [端末版・表示]  テーマ(17種) ...`
                        let lx = mouse.x.saturating_sub(main.column + 2);
                        let mut cur = display_width("セクション (←/→・h/l): ");
                        for (i, sec) in SETTINGS_SECTIONS.iter().enumerate() {
                            let seg_w = display_width(sec) + 2; // `[sec]` or ` sec `
                            if lx >= cur && lx < cur + seg_w {
                                self.settings_section = i;
                                self.selected = 0;
                                self.scroll = 0;
                                break;
                            }
                            cur += seg_w + 1; // joined by single space
                        }
                    } else if body_row >= 2 {
                        let idx = body_row - 2;
                        if idx < self.settings_row_count() {
                            self.selected = idx;
                            self.pending_action =
                                Some(PendingAction::ToggleSetting(self.settings_section, idx));
                        }
                    }
                }
                ToolsPanelKind::Extensions => {
                    if body_row >= 2 {
                        let idx = body_row - 2;
                        if idx < self.extensions.len() {
                            self.selected = idx;
                        }
                    }
                }
                _ => {}
            }
        }
        false
    }

    fn render(&self, size: Size, cursor_mode: CursorMode) -> String {
        let (_, main, _) = crate::tab_layout::chrome_regions(size);
        let x_off = main.column;
        let y_off = main.row;
        let cols = main.width.max(24);
        let rows = main.height.max(10);
        let mut out = String::with_capacity(cols * rows * 2);
        // Canonical Sodashitsu palette (overlays always stay SOLID for legibility even when transparentBg is ON)
        let pal = crate::screen::current_palette();
        let bg = pal.solid_bg;
        let menu_bg = pal.solid_menu_bg;
        let active_bg = pal.active_bg;
        let accent_bg = pal.accent_bg;
        let accent_fg = pal.accent_fg;
        let fg = pal.fg;
        let idle_fg = pal.idle_fg;

        let pos = |out: &mut String, c: usize, r: usize| {
            let _ = write!(out, "\x1b[{};{}H", r + 1, c + 1);
        };
        let _ = write!(out, "\x1b[?25l{bg}{fg}");
        pos(&mut out, x_off, y_off);

        // Top tab bar inside main paneArea (keeping left sidebar & global tab bar visible!)
        let _ = write!(out, "{bg}{fg}{accent_bg}{fg}\x1b[1m 操舵室 \x1b[22m{bg} ");
        let mut bar_used = 9usize;
        for kind in ALL_KINDS {
            let label = match kind {
                ToolsPanelKind::Help => "1:ヘルプ(?)",
                ToolsPanelKind::Goto => "2:移動(g)",
                ToolsPanelKind::Monitor => "3:監視(R)",
                ToolsPanelKind::Usage => "4:利用状況($)",
                ToolsPanelKind::Settings => "5:設定(s)",
                ToolsPanelKind::Conversation => "6:会話(C)",
                ToolsPanelKind::Extensions => "7:拡張(E)",
                ToolsPanelKind::Notifications => "8:通知(!)",
                ToolsPanelKind::Connections => "9:接続(@)",
            };
            let need = display_width(label) + if kind == self.kind { 3 } else { 1 };
            if bar_used + need > cols {
                break;
            }
            bar_used += need;
            if kind == self.kind {
                let _ = write!(out, "{active_bg}{fg}\x1b[1m {label} \x1b[22m{bg} ");
            } else {
                let _ = write!(out, "{idle_fg}{label} ");
            }
        }
        for _ in bar_used..cols {
            out.push(' ');
        }

        // Top square border (TS `modes/overlay.ts` style)
        let title = match self.kind {
            ToolsPanelKind::Help => "キーバインド一覧",
            ToolsPanelKind::Goto => "クイック移動 (Goto)",
            ToolsPanelKind::Monitor => "リソース監視",
            ToolsPanelKind::Usage => "利用状況",
            ToolsPanelKind::Settings => "設定",
            ToolsPanelKind::Conversation => "会話・サブエージェント",
            ToolsPanelKind::Extensions => "拡張機能・プラグイン",
            ToolsPanelKind::Notifications => "通知・リマインダー履歴",
            ToolsPanelKind::Connections => "接続・セッション・マシン一覧",
        };
        let inner_w = cols.saturating_sub(2);
        let clipped_title = clip_display_width(title, inner_w.saturating_sub(4));
        pos(&mut out, x_off, y_off + 1);
        let _ = write!(
            out,
            "{menu_bg}{accent_fg}┌─ \x1b[1m{clipped_title}\x1b[22m "
        );
        let title_cols = display_width(&clipped_title) + 3;
        for _ in 0..inner_w.saturating_sub(title_cols) {
            out.push('─');
        }
        out.push('┐');

        let body_rows = rows.saturating_sub(4);
        let display_lines: Vec<String> = if self.kind == ToolsPanelKind::Goto {
            use crate::screen::AgentDisplayState;
            let chip = |active: bool, label: &str| {
                if active {
                    format!("[*{label}*]")
                } else {
                    format!("[{label}]")
                }
            };
            let filter_bar = format!(
                "{} {} {} {} {}",
                chip(self.goto_state_filter.is_none(), "a:全て"),
                chip(
                    self.goto_state_filter == Some(AgentDisplayState::Blocked),
                    "b:承認待ち"
                ),
                chip(
                    self.goto_state_filter == Some(AgentDisplayState::Working),
                    "w:作業中"
                ),
                chip(
                    self.goto_state_filter == Some(AgentDisplayState::Done),
                    "d:完了"
                ),
                chip(
                    self.goto_state_filter == Some(AgentDisplayState::Idle),
                    "i:待機"
                ),
            );
            let search_line = if self.goto_searching {
                format!("/ {}_", self.filter)
            } else if self.filter.is_empty() {
                "/ で絞り込み・b/w/i/d で状態・a で解除".to_owned()
            } else {
                format!("/ {} (Esc で解除)", self.filter)
            };
            let mut v = vec![search_line, filter_bar, String::new()];
            let filtered = self.filtered_goto();
            if filtered.is_empty() {
                v.push("該当するタブ・ペインがありません。".into());
            } else {
                let mut last_ws = String::new();
                let mut last_tab: Option<Uuid> = None;
                for (i, e) in filtered.iter().enumerate() {
                    if e.workspace_label != last_ws {
                        v.push(format!("  {}", e.workspace_label));
                        last_ws = e.workspace_label.clone();
                        last_tab = None;
                    }
                    if last_tab != Some(e.tab_id) {
                        let tab_panes = filtered
                            .iter()
                            .filter(|x| x.tab_id == e.tab_id)
                            .count();
                        v.push(format!("    {}  ({tab_panes} pane)", e.tab_label));
                        last_tab = Some(e.tab_id);
                    }
                    let marker = if i == self.selected { ">" } else { " " };
                    let glyph = match e.state {
                        Some(AgentDisplayState::Blocked) => "!",
                        Some(AgentDisplayState::Working) => "⠋",
                        Some(AgentDisplayState::Done) => "●",
                        Some(AgentDisplayState::Idle) => "○",
                        Some(AgentDisplayState::Unknown) => "·",
                        None => " ",
                    };
                    if e.cwd.is_empty() {
                        v.push(format!("{marker}     {glyph} {}", e.pane_label));
                    } else {
                        v.push(format!("{marker}     {glyph} {}  {}", e.pane_label, e.cwd));
                    }
                }
            }
            v
        } else if self.kind == ToolsPanelKind::Settings {
            let on_off = |b: bool| if b { "ON " } else { "OFF" };
            let cur_pal = crate::screen::current_palette();
            let rows_spec: Vec<String> = match self.settings_section % SETTINGS_SECTIONS.len() {
                0 => vec![
                    format!(
                        "背景を透過する (この端末だけ): [{}]",
                        on_off(crate::screen::transparent_bg_enabled())
                    ),
                    format!("テーマ配色 (Enterで次へ):     [{}]", cur_pal.name),
                    format!(
                        "色の出し方 (この端末だけ):    [{}]",
                        crate::screen::color_mode_label(crate::screen::color_mode())
                    ),
                    format!(
                        "左サイドバー展開表示:         [{}]",
                        on_off(crate::screen::sidebar_enabled())
                    ),
                    format!(
                        "ペイン枠表示 (always/auto/off):[{}]",
                        crate::screen::pane_borders_label(crate::screen::pane_borders_mode())
                    ),
                    format!(
                        "ペイン間の隙間 (paneGaps):    [{}]",
                        on_off(crate::screen::pane_gaps_enabled())
                    ),
                    format!(
                        "状態記号表示 (!/⠋/✓/○):       [{}]",
                        on_off(crate::screen::status_symbols_enabled())
                    ),
                    format!(
                        "ペインステータスライン:       [{}]",
                        on_off(crate::screen::pane_statusline_enabled())
                    ),
                    format!(
                        "システムフッター表示:         [{}]",
                        on_off(crate::screen::system_footer_enabled())
                    ),
                    format!(
                        "タブバー位置 (上/下):         [{}]",
                        if crate::screen::tab_bar_bottom_enabled() {
                            "下"
                        } else {
                            "上"
                        }
                    ),
                    format!(
                        "単一タブ時にタブバーを隠す:   [{}]",
                        on_off(crate::screen::hide_tab_bar_single_enabled())
                    ),
                    format!(
                        "タブバー右端に時計表示:       [{}]",
                        on_off(crate::screen::tab_bar_right_clock_enabled())
                    ),
                ],
                1 => {
                    let mut v = vec![format!(
                        "背景を透過する (全テーマ共通): [{}]",
                        on_off(crate::screen::transparent_bg_enabled())
                    )];
                    for (id, label) in THEME_IDS {
                        let mark = if cur_pal.id == id { "●" } else { "○" };
                        v.push(format!("{mark} {label}"));
                    }
                    v
                }
                2 => vec![
                    format!(
                        "画面内トースト通知:           [{}]",
                        on_off(crate::screen::notify_toast_enabled())
                    ),
                    format!(
                        "デスクトップ通知:             [{}]",
                        on_off(crate::screen::notify_desktop_enabled())
                    ),
                    format!(
                        "通知サウンド:                 [{}]",
                        on_off(crate::screen::notify_sound_enabled())
                    ),
                    format!(
                        "マウス選択時に自動コピー:     [{}]",
                        on_off(crate::screen::copy_on_select_enabled())
                    ),
                    format!(
                        "閉じる前に確認する:           [{}]",
                        on_off(crate::screen::confirm_close_enabled())
                    ),
                    format!(
                        "ペインのベル転送 (forwardBell):[{}]",
                        on_off(crate::screen::forward_bell_enabled())
                    ),
                ],
                3 => vec![
                    format!(
                        "デスクトップ共有 有効:        [{}]",
                        on_off(self.settings.desktop_enabled)
                    ),
                    format!(
                        "マウス・キーボード入力許可:   [{}]",
                        on_off(self.settings.desktop_allow_input)
                    ),
                    format!(
                        "管理者権限ウィンドウ操作:     [{}]",
                        on_off(self.settings.desktop_allow_elevated)
                    ),
                    format!(
                        "マルチモニター切替:           [{}]",
                        on_off(self.settings.desktop_allow_monitors)
                    ),
                    format!(
                        "仮想ディスプレイ:             [{}]",
                        on_off(self.settings.desktop_allow_virtual_display)
                    ),
                    format!(
                        "マイク音声転送:               [{}]",
                        on_off(self.settings.desktop_allow_microphone)
                    ),
                    format!(
                        "システム音声転送:             [{}]",
                        on_off(self.settings.desktop_allow_system_audio)
                    ),
                    format!(
                        "クリップボード同期:           [{}]",
                        on_off(self.settings.desktop_allow_clipboard)
                    ),
                    format!(
                        "解像度リサイズ許可:           [{}]",
                        on_off(self.settings.desktop_allow_display_resize)
                    ),
                    format!(
                        "ロック解除許可:               [{}]",
                        on_off(self.settings.desktop_allow_unlock)
                    ),
                    format!(
                        "リモートデスクトップ認証必須: [{}]",
                        on_off(self.settings.endpoint_required)
                    ),
                ],
                4 => vec![
                    format!(
                        "VS Code 端末共有 有効:        [{}]",
                        on_off(self.settings.vscode_enabled)
                    ),
                    format!(
                        "VS Code 端末共有 入力許可:    [{}]",
                        on_off(self.settings.vscode_allow_input)
                    ),
                    format!(
                        "VS Code 端末共有 自動fit:     [{}]",
                        on_off(self.settings.vscode_allow_fit)
                    ),
                ],
                _ => {
                    let mut rows = vec![
                        format!(
                            "サーバ起動時にセッション自動再開: [{}]",
                            on_off(self.settings.auto_resume_enabled)
                        ),
                        format!(
                            "デスクトップアシスタント:         [{}] (対応: {})",
                            on_off(self.settings.assistant_enabled),
                            if self.settings.assistant_supported {
                                "あり"
                            } else {
                                "なし"
                            }
                        ),
                    ];
                    const HOOK_LABELS: [(&str, &str); 7] = [
                        ("claude", "Claude Code フック"),
                        ("codex", "Codex CLI フック"),
                        ("copilot", "GitHub Copilot フック"),
                        ("agy", "Antigravity CLI フック"),
                        ("muse", "Muse フック"),
                        ("grok", "Grok フック"),
                        ("cursor", "Cursor フック"),
                    ];
                    for (i, (_, label)) in HOOK_LABELS.iter().enumerate() {
                        let st = self
                            .settings
                            .hooks
                            .get(i)
                            .map(|(_, s)| s.as_str())
                            .unwrap_or("unknown");
                        let badge = match st {
                            "installed" => "導入済み",
                            "needs_update" => "要更新",
                            "not_installed" => "未導入",
                            _ => "不明",
                        };
                        rows.push(format!("{label:<24}: [{badge}]"));
                    }
                    rows
                }
            };
            // 2-column Settings layout matching TypeScript `SettingsDialog.ts`:
            // Left 20-col section list │ Right items list
            let mut right_rows: Vec<String> = rows_spec
                .iter()
                .enumerate()
                .map(|(i, text)| {
                    let marker = if i == self.selected { ">" } else { " " };
                    format!("{marker} {text}")
                })
                .collect();
            if !self.lines.is_empty() {
                right_rows.push(String::new());
                right_rows.extend(self.lines.iter().cloned());
            }
            let total_rows = SETTINGS_SECTIONS.len().max(right_rows.len());
            let mut v = Vec::with_capacity(total_rows);
            let left_w = 20usize;
            for r in 0..total_rows {
                let left_raw = SETTINGS_SECTIONS
                    .get(r)
                    .map(|s| {
                        if r == self.settings_section {
                            format!("▸ {s}")
                        } else {
                            format!("  {s}")
                        }
                    })
                    .unwrap_or_default();
                let left_clipped = clip_display_width(&left_raw, left_w);
                let left_pad = left_w.saturating_sub(display_width(&left_clipped));
                let right = right_rows.get(r).map(String::as_str).unwrap_or("");
                let lead = if right.starts_with("> ") { "> " } else { "  " };
                let right_body = right.strip_prefix("> ").or_else(|| right.strip_prefix("  ")).unwrap_or(right);
                v.push(format!(
                    "{lead}{left_clipped}{} │ {right_body}",
                    " ".repeat(left_pad)
                ));
            }
            v
        } else if self.kind == ToolsPanelKind::Extensions {
            let mut v = vec!["=== 拡張機能・プラグイン管理 ===".into(), String::new()];
            if self.extensions.is_empty() {
                v.push("インストール済み拡張機能はありません (r で再取得 / R で再読込)。".into());
            } else {
                for (i, ext) in self.extensions.iter().enumerate() {
                    let marker = if i == self.selected { ">" } else { " " };
                    v.push(format!(
                        "{marker} [{}] {} ({})",
                        ext.state, ext.name, ext.key
                    ));
                }
            }
            if !self.extension_log_lines.is_empty() {
                v.push(String::new());
                v.push("--- 選択中の拡張機能ログ ---".into());
                v.extend(self.extension_log_lines.iter().cloned());
            }
            v
        } else {
            self.lines.clone()
        };

        let max_scroll = display_lines.len().saturating_sub(body_rows);
        let mut scroll = self.scroll.min(max_scroll);
        if body_rows > 0
            && let Some(sel_idx) = display_lines.iter().position(|l| l.starts_with("> "))
        {
            if sel_idx < scroll {
                scroll = sel_idx;
            } else if sel_idx >= scroll + body_rows {
                scroll = sel_idx + 1 - body_rows;
            }
        }
        let has_sb = display_lines.len() > body_rows && body_rows > 0;
        let thumb_len = if has_sb {
            ((body_rows * body_rows) / display_lines.len()).clamp(1, body_rows)
        } else {
            0
        };
        let max_scroll = display_lines.len().saturating_sub(body_rows);
        let thumb_top = if has_sb && max_scroll > 0 {
            let max_top = body_rows.saturating_sub(thumb_len);
            (scroll.min(max_scroll) * max_top + max_scroll / 2) / max_scroll
        } else {
            0
        };
        let content_w = inner_w.saturating_sub(2 + usize::from(has_sb));
        for row_idx in 0..body_rows {
            pos(&mut out, x_off, y_off + 2 + row_idx);
            let _ = write!(out, "{menu_bg}{accent_fg}│ ");
            let mut used_w = 0usize;
            if let Some(line) = display_lines.get(scroll + row_idx) {
                let is_selected = line.starts_with("> ");
                if is_selected {
                    let _ = write!(out, "{active_bg}{fg}\x1b[1m");
                } else {
                    let _ = write!(out, "{menu_bg}{fg}");
                }
                let clipped = clip_display_width(line, content_w);
                used_w = display_width(&clipped);
                out.push_str(&clipped);
                if is_selected {
                    out.push_str("\x1b[22m");
                }
            }
            out.push_str(menu_bg);
            for _ in used_w..content_w {
                out.push(' ');
            }
            if has_sb {
                let sb_ch = if row_idx >= thumb_top && row_idx < thumb_top + thumb_len {
                    '█'
                } else {
                    '░'
                };
                let _ = write!(
                    out,
                    "{}{sb_ch}",
                    if sb_ch == '█' {
                        accent_fg
                    } else {
                        pal.border_fg
                    }
                );
            }
            let _ = write!(out, " {accent_fg}│");
        }

        // Bottom square border
        pos(&mut out, x_off, y_off + 2 + body_rows);
        let _ = write!(out, "{menu_bg}{accent_fg}└");
        for _ in 0..inner_w {
            out.push('─');
        }
        out.push('┘');

        // Footer status / hint bar
        let hint = match self.kind {
            ToolsPanelKind::Help => "Tab:切替  j/k/↑↓:スクロール  Esc/q:閉じる",
            ToolsPanelKind::Goto => {
                "a/b/w/d/i:状態絞込  /:検索  j/k/↑↓:選択  Enter:移動  Tab:切替  Esc:解除/閉じる"
            }
            ToolsPanelKind::Settings => {
                "←/→・h/l:セクション  ↑↓:選択  Enter/Space:切替  r:再読込  Tab:パネル切替  Esc/q:閉じる"
            }
            ToolsPanelKind::Extensions => {
                "↑↓:選択  Enter:再起動  l:ログ  R:全再読込  r:更新  Tab:切替  Esc/q:閉じる"
            }
            _ => "r:更新  j/k/↑↓:スクロール  Tab:切替  Esc/q:閉じる",
        };
        let footer = if self.notice.is_empty() {
            hint.to_owned()
        } else {
            format!("{} | {hint}", self.notice)
        };
        let clipped_footer = clip_display_width(&footer, cols.saturating_sub(2));
        let footer_w = display_width(&clipped_footer);
        pos(&mut out, x_off, y_off + rows.saturating_sub(1));
        let _ = write!(out, "{bg}{idle_fg} {clipped_footer}");
        for _ in (footer_w + 1)..cols {
            out.push(' ');
        }
        out.push_str("\x1b[0m");
        if matches!(cursor_mode, CursorMode::Terminal) && self.kind == ToolsPanelKind::Goto {
            out.push_str("\x1b[?25h");
        }
        out
    }
}

fn char_display_width(c: char) -> usize {
    if c.is_ascii() {
        1
    } else if matches!(
        c as u32,
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3041..=0x33BF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE6F
            | 0xFF01..=0xFF60
            | 0xFFE0..=0xFFE6
    ) {
        2
    } else {
        1
    }
}

fn display_width(s: &str) -> usize {
    s.chars().map(char_display_width).sum()
}

fn clip_display_width(s: &str, max_cols: usize) -> String {
    let mut used = 0usize;
    let mut out = String::new();
    for c in s.chars() {
        let w = char_display_width(c);
        if used + w > max_cols {
            break;
        }
        used += w;
        out.push(c);
    }
    out
}

fn help_lines() -> Vec<String> {
    vec![
        "=== 操舵室 TUI キーバインド一覧 (プレフィックス: Ctrl-B) ===".into(),
        String::new(),
        "[ナビゲーション・分割]".into(),
        "  Ctrl-B h/j/k/l      方向指定でペインフォーカス移動".into(),
        "  Ctrl-B Tab/ShiftTab 次/前のペインへ切替".into(),
        "  Ctrl-B n / p        次/前のタブへ切替".into(),
        "  Ctrl-B 1..9         番号指定でタブへ切替".into(),
        "  Ctrl-B v / -        ペインを左右(v) / 上下(-)に分割".into(),
        "  Ctrl-B z            アクティブペインの拡大/解除".into(),
        "  Ctrl-B g            クイック移動ピッカー (Goto)".into(),
        "  Ctrl-B u            ワークスペース切替".into(),
        "  Ctrl-B m            マシン切替".into(),
        String::new(),
        "[タブ・ペイン・ワークスペース管理]".into(),
        "  Ctrl-B c / , / &    タブ追加 / 名前変更 / 閉じる".into(),
        "  Ctrl-B P / x        ペイン名前変更 / 閉じる".into(),
        "  Ctrl-B A / M        ペイン配置変更 / 別タブへ移動".into(),
        "  Ctrl-B N / W / D / U ワークスペース追加 / 改名 / 閉じる / 整理".into(),
        String::new(),
        "[マウス・ドラッグ操作]".into(),
        "  分割境界線ドラッグ  ペイン分割比率をライブ調整".into(),
        "  ペイン上辺ドラッグ  別ペインの端(30%)へ分割移動 / 中央で入替 / タブ・WSへ移動".into(),
        "  タブバードラッグ    タブ並べ替え (タブバー上でホイール: 前後タブ切替)".into(),
        "  サイドバー右端      ドラッグで幅変更 / ダブルクリックで初期幅へリセット".into(),
        "  右クリック          コンテキストメニュー (Shift+右クリックでアプリ転送をバイパス)"
            .into(),
        String::new(),
        "[コピーモード (Ctrl-B [)]".into(),
        "  h/j/k/l, w/b/e, W/B/E, {/}, 0/^/$, g/G, Ctrl-u/d/f  カーソル移動".into(),
        "  v / Space / V       文字 / 行選択, y / Enter でコピー, / ? n N で検索".into(),
        String::new(),
        "[ツール・画面]".into(),
        "  Ctrl-B ?            このヘルプ画面".into(),
        "  Ctrl-B g            クイック移動 (Goto: a/b/w/d/i 状態絞込・/ 検索)".into(),
        "  Ctrl-B o / O        待機中エージェント・通知一覧へジャンプ".into(),
        "  Ctrl-B r            リサイズモード (h/j/k/l でペイン分割比率を調整)".into(),
        "  Ctrl-B e            ナビゲートモード (↑↓ WS移動 / h/j/k/l ペイン移動 / b サイドバー)"
            .into(),
        "  Ctrl-B R            システムリソース監視 (CPU / メモリ / 負荷)".into(),
        "  Ctrl-B $            エージェント利用状況・コスト".into(),
        "  Ctrl-B s            設定画面 (外観・テーマ・通知・共有・連携)".into(),
        "  Ctrl-B C            アクティブペインの会話・サブエージェント".into(),
        "  Ctrl-B E            拡張機能・プラグイン管理 (一覧・再起動・ログ)".into(),
        "  Ctrl-B ! / @        通知・リマインダー履歴 / 接続・セッション一覧".into(),
        "  Ctrl-B a            エージェント連携グラフ".into(),
        "  Ctrl-B G            Git 履歴・差分".into(),
        "  Ctrl-B b            左サイドバー開閉".into(),
        "  Ctrl-B w / L / i    ローカルファイル / 作業メモ / 作業先調査".into(),
        "  Ctrl-B W            ワークスペース名変更".into(),
        "  Ctrl-B O / S / H    確認待ち通知 / 予約実行 / 履歴".into(),
        "  Ctrl-B F            エージェントのフォーク".into(),
        "  Ctrl-B [            スクロールバック閲覧・コピー".into(),
        "  Ctrl-B f            ファイル転送".into(),
        "  Ctrl-B q            TUI を終了".into(),
    ]
}

fn read_local_monitor_lines() -> Vec<String> {
    let mut lines = vec![
        "=== ローカルシステムリソース監視 ===".to_owned(),
        String::new(),
    ];
    if let Ok(load) = std::fs::read_to_string("/proc/loadavg") {
        let parts: Vec<&str> = load.split_whitespace().collect();
        if parts.len() >= 3 {
            lines.push(format!(
                "Load Average (1m / 5m / 15m): {} / {} / {}",
                parts[0], parts[1], parts[2]
            ));
        }
    }
    if let Ok(mem) = std::fs::read_to_string("/proc/meminfo") {
        let mut total_kb = 0u64;
        let mut avail_kb = 0u64;
        for line in mem.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                total_kb = rest
                    .split_whitespace()
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
            } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                avail_kb = rest
                    .split_whitespace()
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
            }
        }
        if total_kb > 0 {
            let used_kb = total_kb.saturating_sub(avail_kb);
            let pct = (used_kb as f64 * 100.0) / total_kb as f64;
            lines.push(format!(
                "メモリ使用量: {:.2} GiB / {:.2} GiB ({:.1}%)",
                used_kb as f64 / 1048576.0,
                total_kb as f64 / 1048576.0,
                pct
            ));
        }
    }
    if let Ok(up) = std::fs::read_to_string("/proc/uptime")
        && let Some(secs) = up
            .split_whitespace()
            .next()
            .and_then(|v| v.parse::<f64>().ok())
    {
        let total = secs as u64;
        let h = total / 3600;
        let m = (total % 3600) / 60;
        lines.push(format!("稼働時間: {h}時間 {m}分"));
    }
    lines
}

async fn fetch_panel(
    endpoint: Endpoint,
    session: String,
    kind: ToolsPanelKind,
    workspace: Uuid,
    pane: Uuid,
    live_states: std::collections::BTreeMap<Uuid, crate::screen::AgentDisplayState>,
) -> PanelPayload {
    match kind {
        ToolsPanelKind::Help => PanelPayload {
            kind,
            lines: help_lines(),
            goto_entries: Vec::new(),
            settings: None,
            extensions: Vec::new(),
            notice: None,
        },
        ToolsPanelKind::Goto => {
            let mut entries = Vec::new();
            let mut pane_states = live_states;
            if let Ok(vm) = endpoint
                .api_json(Method::GET, "/api/v1/view-model", &session, None)
                .await
                && let Some(agents) = vm.get("agents").and_then(Value::as_array)
            {
                for item in agents {
                    let Some(pid) = item
                        .get("paneId")
                        .and_then(Value::as_str)
                        .and_then(|s| Uuid::parse_str(s).ok())
                    else {
                        continue;
                    };
                    let st = match item.get("state").and_then(Value::as_str).unwrap_or("") {
                        "blocked" => crate::screen::AgentDisplayState::Blocked,
                        "working" => crate::screen::AgentDisplayState::Working,
                        "done" => crate::screen::AgentDisplayState::Done,
                        "idle" => crate::screen::AgentDisplayState::Idle,
                        _ => crate::screen::AgentDisplayState::Unknown,
                    };
                    pane_states.entry(pid).or_insert(st);
                }
            }
            let notice = match endpoint
                .api_json(Method::GET, "/api/v1/state", &session, None)
                .await
            {
                Ok(val) => {
                    let workspaces = val
                        .get("snapshot")
                        .and_then(|s| s.get("workspaces"))
                        .or_else(|| val.get("workspaces"))
                        .and_then(Value::as_array);
                    if let Some(workspaces) = workspaces {
                        for ws in workspaces {
                            let ws_label = ws
                                .get("label")
                                .and_then(Value::as_str)
                                .unwrap_or("workspace")
                                .to_owned();
                            if let Some(tabs) = ws.get("tabs").and_then(Value::as_array) {
                                for tab in tabs {
                                    let Some(tab_id) = tab
                                        .get("tab_id")
                                        .or_else(|| tab.get("id"))
                                        .and_then(Value::as_str)
                                        .and_then(|s| Uuid::parse_str(s).ok())
                                    else {
                                        continue;
                                    };
                                    let tab_label = tab
                                        .get("label")
                                        .and_then(Value::as_str)
                                        .unwrap_or("tab")
                                        .to_owned();
                                    if let Some(panes) = tab.get("panes").and_then(Value::as_array)
                                    {
                                        for p in panes {
                                            let Some(pane_id) = p
                                                .get("pane_id")
                                                .or_else(|| p.get("id"))
                                                .and_then(Value::as_str)
                                                .and_then(|s| Uuid::parse_str(s).ok())
                                            else {
                                                continue;
                                            };
                                            let pane_label = p
                                                .get("label")
                                                .and_then(Value::as_str)
                                                .filter(|s| !s.is_empty())
                                                .unwrap_or("terminal")
                                                .to_owned();
                                            let cwd = p
                                                .get("content")
                                                .and_then(|c| c.get("cwd"))
                                                .and_then(Value::as_str)
                                                .or_else(|| ws.get("cwd").and_then(Value::as_str))
                                                .unwrap_or("")
                                                .to_owned();
                                            entries.push(GotoEntry {
                                                workspace_label: ws_label.clone(),
                                                tab_label: tab_label.clone(),
                                                pane_label,
                                                cwd,
                                                tab_id,
                                                pane_id,
                                                state: pane_states.get(&pane_id).copied(),
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Some(format!("{} 件のペイン", entries.len()))
                }
                Err(e) => Some(format!("状態取得失敗: {e}")),
            };
            PanelPayload {
                kind,
                lines: Vec::new(),
                goto_entries: entries,
                settings: None,
                extensions: Vec::new(),
                notice,
            }
        }
        ToolsPanelKind::Monitor => {
            let mut lines = read_local_monitor_lines();
            lines.push(String::new());
            lines.push("=== 操舵室サーバー状態 ===".into());
            let notice = match endpoint
                .api_json(Method::GET, "/api/v1/state", &session, None)
                .await
            {
                Ok(val) => {
                    let workspaces = val
                        .get("snapshot")
                        .and_then(|s| s.get("workspaces"))
                        .or_else(|| val.get("workspaces"))
                        .and_then(Value::as_array);
                    let ws_count = workspaces.map(|a| a.len()).unwrap_or(0);
                    let mut tab_count = 0usize;
                    let mut pane_count = 0usize;
                    if let Some(workspaces) = workspaces {
                        for ws in workspaces {
                            if let Some(tabs) = ws.get("tabs").and_then(Value::as_array) {
                                tab_count += tabs.len();
                                for tab in tabs {
                                    if let Some(panes) = tab.get("panes").and_then(Value::as_array)
                                    {
                                        pane_count += panes.len();
                                    }
                                }
                            }
                        }
                    }
                    lines.push(format!("接続先: {}", endpoint.address()));
                    lines.push(format!(
                        "ワークスペース: {ws_count} / タブ: {tab_count} / ペイン: {pane_count}"
                    ));
                    Some("更新完了".into())
                }
                Err(e) => {
                    lines.push(format!("サーバー状態取得エラー: {e}"));
                    Some("一部取得失敗".into())
                }
            };
            PanelPayload {
                kind,
                lines,
                goto_entries: Vec::new(),
                settings: None,
                extensions: Vec::new(),
                notice,
            }
        }
        ToolsPanelKind::Usage => {
            let mut lines = vec!["=== エージェント利用状況 ===".to_owned(), String::new()];
            let notice = match endpoint
                .api_json(Method::GET, "/api/v1/agents/usage/live", &session, None)
                .await
            {
                Ok(val) => {
                    let bar = |pct: f64| -> String {
                        let clamped = pct.clamp(0.0, 100.0);
                        let filled = ((clamped / 10.0).round() as usize).min(10);
                        format!(
                            "[{}{}] {:>5.1}%",
                            "█".repeat(filled),
                            "░".repeat(10 - filled),
                            clamped
                        )
                    };
                    if let Some(entries) = val
                        .get("panes")
                        .or_else(|| val.get("items"))
                        .or_else(|| val.get("sessions"))
                        .and_then(Value::as_array)
                    {
                        if entries.is_empty() {
                            lines.push("稼働中のエージェント利用状況はまだありません。".into());
                        }
                        for entry in entries {
                            let kind_str =
                                entry.get("kind").and_then(Value::as_str).unwrap_or("agent");
                            let model = entry.get("model").and_then(Value::as_str).unwrap_or("-");
                            let in_tok = entry
                                .get("inputTokens")
                                .or_else(|| entry.get("input_tokens"))
                                .and_then(Value::as_u64)
                                .unwrap_or(0);
                            let out_tok = entry
                                .get("outputTokens")
                                .or_else(|| entry.get("output_tokens"))
                                .and_then(Value::as_u64)
                                .unwrap_or(0);
                            let cost = entry
                                .get("costUsd")
                                .or_else(|| entry.get("cost_usd"))
                                .and_then(Value::as_f64);
                            lines.push(format!("● {kind_str}  model: {model}"));
                            if let Some(pct) = entry
                                .get("contextPercent")
                                .or_else(|| entry.get("context_percent"))
                                .and_then(Value::as_f64)
                            {
                                lines.push(format!("    context: {}", bar(pct)));
                            }
                            let cost_str =
                                cost.map(|c| format!("  cost: ${c:.4}")).unwrap_or_default();
                            lines
                                .push(format!("    tokens: in={in_tok} / out={out_tok}{cost_str}"));
                            lines.push(String::new());
                        }
                    } else if let Some(obj) = val.as_object() {
                        for (k, v) in obj {
                            if let Some(s) = v.as_str() {
                                lines.push(format!("  {k}: {s}"));
                            } else if let Some(n) = v.as_f64() {
                                lines.push(format!("  {k}: {n}"));
                            } else if let Some(b) = v.as_bool() {
                                lines.push(format!("  {k}: {}", if b { "ON" } else { "OFF" }));
                            }
                        }
                    }
                    if lines.len() <= 2 {
                        let pretty = serde_json::to_string_pretty(&val).unwrap_or_default();
                        for l in pretty.lines().take(120) {
                            lines.push(l.to_owned());
                        }
                    }
                    Some("利用状況を取得しました".into())
                }
                Err(e) => {
                    lines.push(format!(
                        "アクティブペインの利用状況を取得できません ({e})。"
                    ));
                    lines.push("エージェント実行中ペインで再度 r を押してください。".into());
                    Some("取得失敗".into())
                }
            };
            PanelPayload {
                kind,
                lines,
                goto_entries: Vec::new(),
                settings: None,
                extensions: Vec::new(),
                notice,
            }
        }
        ToolsPanelKind::Settings => {
            let mut settings = InteractiveSettings::default();
            let mut lines = Vec::new();
            if let Ok(val) = endpoint
                .api_json(Method::GET, "/api/v1/assistant/settings", &session, None)
                .await
            {
                settings.assistant_enabled =
                    val.get("enabled").and_then(Value::as_bool).unwrap_or(false);
                settings.assistant_supported = val
                    .get("supported")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
            }
            if let Ok(val) = endpoint
                .api_json(Method::GET, "/api/v1/vscode/settings", &session, None)
                .await
            {
                let perms = val.get("permissions").unwrap_or(&val);
                settings.vscode_enabled = perms
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                settings.vscode_allow_input = perms
                    .get("allowInput")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                settings.vscode_allow_fit = perms
                    .get("allowFit")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
            }
            if let Ok(val) = endpoint
                .api_json(
                    Method::GET,
                    "/api/v1/desktop/endpoint/status",
                    &session,
                    None,
                )
                .await
            {
                settings.endpoint_required = val
                    .get("required")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
            }
            if let Ok(val) = endpoint
                .api_json(
                    Method::GET,
                    "/api/v1/agents/integrations/auto-resume",
                    &session,
                    None,
                )
                .await
            {
                settings.auto_resume_enabled =
                    val.get("enabled").and_then(Value::as_bool).unwrap_or(false);
            }
            if let Ok(val) = endpoint
                .api_json(Method::GET, "/api/v1/agents/integrations", &session, None)
                .await
                && let Some(agents) = val.get("agents")
            {
                for (i, key) in [
                    "claude", "codex", "copilot", "agy", "muse", "grok", "cursor",
                ]
                .iter()
                .enumerate()
                {
                    let st = agents
                        .get(*key)
                        .and_then(|a| a.get("hook"))
                        .and_then(Value::as_str)
                        .unwrap_or("unknown")
                        .to_owned();
                    settings.hooks[i] = ((*key).to_owned(), st);
                }
            }
            if let Ok(val) = endpoint
                .api_json(Method::GET, "/api/v1/desktop-settings", &session, None)
                .await
            {
                let ds = val
                    .get("policy")
                    .or_else(|| val.get("settings"))
                    .unwrap_or(&val);
                let b = |k: &str| ds.get(k).and_then(Value::as_bool).unwrap_or(false);
                settings.desktop_enabled = b("enabled");
                settings.desktop_allow_input = b("allowInput");
                settings.desktop_allow_elevated = b("allowElevated");
                settings.desktop_allow_monitors = b("allowMonitors");
                settings.desktop_allow_virtual_display = b("allowVirtualDisplay");
                settings.desktop_allow_microphone = b("allowMicrophone");
                settings.desktop_allow_system_audio = b("allowAudio") || b("allowSystemAudio");
                settings.desktop_allow_clipboard = b("allowClipboard");
                settings.desktop_allow_display_resize = b("allowDisplayResize");
                settings.desktop_allow_unlock = b("allowUnlock");
            }
            lines.push(format!("接続先サーバー: {}", endpoint.address()));
            PanelPayload {
                kind,
                lines,
                goto_entries: Vec::new(),
                settings: Some(settings),
                extensions: Vec::new(),
                notice: Some("設定を読み込みました".into()),
            }
        }
        ToolsPanelKind::Conversation => {
            let mut lines = vec![
                "=== エージェント会話・サブエージェント ===".to_owned(),
                format!("対象ワークスペース: {workspace} / ペイン: {pane}"),
                String::new(),
            ];
            match endpoint
                .api_json(Method::GET, "/api/v1/agents/sessions", &session, None)
                .await
            {
                Ok(val) => {
                    let sessions = val
                        .get("sessions")
                        .or_else(|| val.get("items"))
                        .and_then(Value::as_array)
                        .or_else(|| val.as_array());
                    if let Some(arr) = sessions {
                        lines.push(format!(
                            "[検出されたエージェントセッション: {} 件]",
                            arr.len()
                        ));
                        if arr.is_empty() {
                            lines.push("  (アクティブなエージェントセッションはありません)".into());
                        }
                        for item in arr {
                            let kind_str =
                                item.get("kind").and_then(Value::as_str).unwrap_or("agent");
                            let st = item
                                .get("state")
                                .and_then(Value::as_str)
                                .unwrap_or("unknown");
                            let glyph = match st {
                                "blocked" => "!",
                                "working" => "⠋",
                                "done" => "✓",
                                "idle" => "○",
                                _ => "·",
                            };
                            let sid = item
                                .get("session_id")
                                .or_else(|| item.get("sessionId"))
                                .and_then(Value::as_str)
                                .unwrap_or("-");
                            let model = item.get("model").and_then(Value::as_str).unwrap_or("");
                            let model_part = if model.is_empty() {
                                String::new()
                            } else {
                                format!("  [{model}]")
                            };
                            lines.push(format!(
                                "  {glyph} {kind_str} ({st}){model_part}  id: {sid}"
                            ));
                            if let Some(summary) = item.get("summary").and_then(Value::as_str)
                                && !summary.is_empty()
                            {
                                lines.push(format!("      {summary}"));
                            }
                        }
                    } else if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                        for l in pretty.lines().take(120) {
                            lines.push(format!("  {l}"));
                        }
                    }
                }
                Err(e) => lines.push(format!("エージェントセッション取得失敗 ({e})")),
            }
            PanelPayload {
                kind,
                lines,
                goto_entries: Vec::new(),
                settings: None,
                extensions: Vec::new(),
                notice: Some("会話・エージェントセッション情報を更新しました".into()),
            }
        }
        ToolsPanelKind::Extensions => {
            let mut extensions = Vec::new();
            let notice = match endpoint
                .api_json(Method::GET, "/api/v1/extensions", &session, None)
                .await
            {
                Ok(val) => {
                    let items = val
                        .get("extensions")
                        .or_else(|| val.get("items"))
                        .and_then(Value::as_array)
                        .or_else(|| val.as_array());
                    if let Some(arr) = items {
                        for item in arr {
                            let key = item
                                .get("key")
                                .or_else(|| item.get("id"))
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_owned();
                            if key.is_empty() {
                                continue;
                            }
                            let name = item
                                .get("name")
                                .or_else(|| item.get("displayName"))
                                .and_then(Value::as_str)
                                .unwrap_or(&key)
                                .to_owned();
                            let state = item
                                .get("state")
                                .or_else(|| item.get("status"))
                                .and_then(Value::as_str)
                                .unwrap_or("unknown")
                                .to_owned();
                            extensions.push(ExtensionEntry { key, name, state });
                        }
                    }
                    Some(format!("{} 件の拡張機能", extensions.len()))
                }
                Err(e) => Some(format!("拡張機能一覧の取得失敗: {e}")),
            };
            PanelPayload {
                kind,
                lines: Vec::new(),
                goto_entries: Vec::new(),
                settings: None,
                extensions,
                notice,
            }
        }
        ToolsPanelKind::Notifications => {
            let mut lines = vec!["=== 通知・リマインダー履歴 ===".into(), String::new()];
            if let Ok(val) = endpoint
                .api_json(Method::GET, "/api/v1/extension-notices", &session, None)
                .await
                && let Some(arr) = val.get("notices").and_then(Value::as_array)
            {
                for n in arr {
                    let t = n.get("title").and_then(Value::as_str).unwrap_or("通知");
                    let m = n
                        .get("body")
                        .or_else(|| n.get("message"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    lines.push(format!("• [{t}] {m}"));
                }
            }
            if let Ok(val) = endpoint
                .api_json(Method::GET, "/api/v1/assistant/reminders", &session, None)
                .await
                && let Some(arr) = val.get("reminders").and_then(Value::as_array)
            {
                lines.push(String::new());
                lines.push("--- リマインダー ---".into());
                for r in arr {
                    let t = r
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or("リマインダー");
                    let m = r.get("message").and_then(Value::as_str).unwrap_or("");
                    let ack = r
                        .get("acknowledged")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    lines.push(format!("  [{}] {t}: {m}", if ack { "済" } else { "待" }));
                }
            }
            if lines.len() <= 2 {
                lines.push("通知はありません。".into());
            }
            PanelPayload {
                kind,
                lines,
                goto_entries: Vec::new(),
                settings: None,
                extensions: Vec::new(),
                notice: None,
            }
        }
        ToolsPanelKind::Connections => {
            let mut lines = vec!["=== サーバーセッション・接続一覧 ===".into(), String::new()];
            if let Ok(val) = endpoint
                .api_json(Method::GET, "/api/v1/server/sessions", &session, None)
                .await
                && let Some(arr) = val.get("sessions").and_then(Value::as_array)
            {
                lines.push("--- 名前付きセッション ---".into());
                for s in arr {
                    let name = s.get("name").and_then(Value::as_str).unwrap_or("default");
                    let cur = s.get("current").and_then(Value::as_bool).unwrap_or(false);
                    lines.push(format!("  {} {name}", if cur { "●" } else { "○" }));
                }
            }
            if let Ok(val) = endpoint
                .api_json(
                    Method::GET,
                    "/api/v1/machines/reverse-connections",
                    &session,
                    None,
                )
                .await
                && let Some(arr) = val.get("connections").and_then(Value::as_array)
            {
                lines.push(String::new());
                lines.push("--- リモート逆接続 ---".into());
                for c in arr {
                    let target = c
                        .get("target")
                        .or_else(|| c.get("host"))
                        .and_then(Value::as_str)
                        .unwrap_or("-");
                    let st = c.get("status").and_then(Value::as_str).unwrap_or("unknown");
                    lines.push(format!("  [{st}] {target}"));
                }
            }
            PanelPayload {
                kind,
                lines,
                goto_entries: Vec::new(),
                settings: None,
                extensions: Vec::new(),
                notice: None,
            }
        }
    }
}

pub(super) enum OverlayScreen {
    Graph,
    Tools(ToolsPanelKind),
}

enum ToolsOutcome {
    Exit(Exit),
    ResumeTab { jump_target: Option<(Uuid, Uuid)> },
    OpenGraph,
}

impl Viewer<'_> {
    /// Drive GraphView and ToolsPanel in a single paused-tab session so switching
    /// between `グラフ` ↔ `状況` ↔ `その他` never flashes the intermediate `端末` tab.
    pub(super) async fn run_overlay_loop(
        &mut self,
        mut screen: OverlayScreen,
    ) -> Result<Option<Exit>, Error> {
        let original = self
            .active
            .and_then(|id| self.panes.get(&id))
            .map(|p| p.target);
        let owner_tab = self.connection.selection.scope.tab;
        loop {
            match screen {
                OverlayScreen::Graph => match self.run_graph_paused().await? {
                    super::graph::GraphOutcome::Exit(exit) => return Ok(Some(exit)),
                    super::graph::GraphOutcome::Done => return Ok(None),
                    super::graph::GraphOutcome::ResumeTab => {
                        crate::screen::set_active_screen(0);
                        return self.resume_paused_tab().await;
                    }
                    super::graph::GraphOutcome::OpenTools(kind) => {
                        screen = OverlayScreen::Tools(kind);
                    }
                },
                OverlayScreen::Tools(kind) => match self.run_tools_panel_paused(kind).await? {
                    ToolsOutcome::Exit(exit) => return Ok(Some(exit)),
                    ToolsOutcome::OpenGraph => {
                        if self.endpoint.supports_machine_selection() && !self.signals.remote {
                            self.connection.graph_begin()?;
                            screen = OverlayScreen::Graph;
                        } else {
                            crate::screen::set_active_screen(0);
                            return self.resume_paused_tab().await;
                        }
                    }
                    ToolsOutcome::ResumeTab { jump_target } => {
                        crate::screen::set_active_screen(0);
                        let target_tab = jump_target.map(|(t, _)| t).unwrap_or(owner_tab);
                        let target_pane = jump_target.map(|(_, p)| p);
                        if target_tab == owner_tab && target_pane.is_none() {
                            return self.resume_paused_tab().await;
                        }
                        let mut heartbeat = overlay_heartbeat();
                        let endpoint = self.endpoint;
                        let session = self.session;
                        let future = endpoint.connect_tab(target_tab, session);
                        tokio::pin!(future);
                        let mut next = loop {
                            tokio::select! {
                                biased;
                                event = self.paused_overlay_event(&mut heartbeat) => {
                                    if let OverlayEvent::Exit(exit) = event? { return Ok(Some(exit)); }
                                }
                                result = &mut future => break result?,
                            }
                        };
                        if let Some(tp) = target_pane {
                            next.initial_focus = tp;
                        } else if let Some(orig) = original
                            && next.targets().any(|current| current == orig)
                        {
                            next.initial_focus = orig.pane_id;
                        }
                        self.signals.tools_panel_keys.clear();
                        self.pending_initial_pty_sync = true;
                        return self.display_tab(next, false, target_tab != owner_tab).await;
                    }
                },
            }
        }
    }

    pub(super) async fn show_tools_panel(
        &mut self,
        initial: ToolsPanelKind,
    ) -> Result<Option<Exit>, Error> {
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        self.run_overlay_loop(OverlayScreen::Tools(initial)).await
    }

    async fn run_tools_panel_paused(
        &mut self,
        initial: ToolsPanelKind,
    ) -> Result<ToolsOutcome, Error> {
        let active_pane = self.active.unwrap_or(self.connection.initial_focus);
        let workspace = self.connection.selection.scope.workspace;

        let mut state = PanelState::new(initial);
        let mut heartbeat = overlay_heartbeat();
        let mut pending: Option<tokio::task::JoinHandle<PanelPayload>> = None;
        let mut first = true;
        let mut mouse_published = false;
        let mut last_size: Option<Size> = None;

        loop {
            let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
            for key in std::mem::take(&mut self.signals.tools_panel_keys) {
                let should_close = match key {
                    ToolsPanelKey::Mouse(mouse) => state.handle_mouse(mouse, size),
                    other => state.handle_key(other),
                };
                if should_close {
                    if let Some(task) = pending.take() {
                        task.abort();
                    }
                    if let Some(input) = self.signals.input.as_mut() {
                        input.suspend_input();
                    }
                    self.signals.tools_panel_keys.clear();
                    if state.open_graph_on_close {
                        return Ok(ToolsOutcome::OpenGraph);
                    }
                    return Ok(ToolsOutcome::ResumeTab {
                        jump_target: state.jump_target,
                    });
                }
            }

            if let Some(action) = state.pending_action.take() {
                let endpoint = self.endpoint;
                let session = self.session.to_owned();
                match action {
                    PendingAction::ToggleSetting(section, idx) => {
                        let res: Result<&str, String> =
                            match (section % SETTINGS_SECTIONS.len(), idx) {
                                (0, 0) | (1, 0) => {
                                    let on = crate::screen::toggle_transparent_bg();
                                    state.notice = if on {
                                        "背景透過を ON にしました".into()
                                    } else {
                                        "背景透過を OFF にしました".into()
                                    };
                                    Ok("")
                                }
                                (0, 1) => {
                                    let name = crate::screen::cycle_theme();
                                    state.notice = format!("TUI テーマを {name} へ切り替えました");
                                    Ok("")
                                }
                                (0, 2) => {
                                    let mode = crate::screen::cycle_color_mode();
                                    state.notice = format!("色の出し方を {mode} へ切り替えました");
                                    Ok("")
                                }
                                (0, 3) => {
                                    let on = crate::screen::toggle_sidebar();
                                    state.notice = if on {
                                        "左サイドバーを展開表示にしました".into()
                                    } else {
                                        "左サイドバーを折りたたみ表示にしました".into()
                                    };
                                    Ok("")
                                }
                                (0, 4) => {
                                    let mode = crate::screen::cycle_pane_borders_mode();
                                    state.notice = format!(
                                        "ペイン枠表示を {} へ切り替えました",
                                        crate::screen::pane_borders_label(mode)
                                    );
                                    Ok("")
                                }
                                (0, 5) => {
                                    let on = crate::screen::toggle_pane_gaps();
                                    state.notice = format!(
                                        "ペイン間の隙間を {} にしました",
                                        if on { "ON" } else { "OFF" }
                                    );
                                    Ok("")
                                }
                                (0, 6) => {
                                    let on = crate::screen::toggle_status_symbols();
                                    state.notice = format!(
                                        "状態記号表示を {} にしました",
                                        if on { "ON" } else { "OFF" }
                                    );
                                    Ok("")
                                }
                                (0, 7) => {
                                    let on = crate::screen::toggle_pane_statusline();
                                    state.notice = format!(
                                        "ペインステータスラインを {} にしました",
                                        if on { "ON" } else { "OFF" }
                                    );
                                    Ok("")
                                }
                                (0, 8) => {
                                    let on = crate::screen::toggle_system_footer();
                                    state.notice = format!(
                                        "システムフッターを {} にしました",
                                        if on { "ON" } else { "OFF" }
                                    );
                                    Ok("")
                                }
                                (0, 9) => {
                                    let bottom = crate::screen::toggle_tab_bar_bottom();
                                    state.notice = format!(
                                        "タブバー位置を {} にしました",
                                        if bottom { "下" } else { "上" }
                                    );
                                    Ok("")
                                }
                                (0, 10) => {
                                    let on = crate::screen::toggle_hide_tab_bar_single();
                                    state.notice = format!(
                                        "単一タブ時のタブバー非表示を {} にしました",
                                        if on { "ON" } else { "OFF" }
                                    );
                                    Ok("")
                                }
                                (0, _) => {
                                    let on = crate::screen::toggle_tab_bar_right_clock();
                                    state.notice = format!(
                                        "タブバー右端の時計を {} にしました",
                                        if on { "ON" } else { "OFF" }
                                    );
                                    Ok("")
                                }
                                (1, theme_row) => {
                                    if let Some((id, _)) =
                                        THEME_IDS.get(theme_row.saturating_sub(1))
                                        && let Some(name) = crate::screen::set_theme_by_name(id)
                                    {
                                        state.notice = format!("テーマを {name} に変更しました");
                                    }
                                    Ok("")
                                }
                                (2, n_idx) => {
                                    let (label, on) = match n_idx {
                                        0 => (
                                            "画面内トースト通知",
                                            crate::screen::toggle_notify_toast(),
                                        ),
                                        1 => (
                                            "デスクトップ通知",
                                            crate::screen::toggle_notify_desktop(),
                                        ),
                                        2 => ("通知サウンド", crate::screen::toggle_notify_sound()),
                                        3 => (
                                            "マウス選択時自動コピー",
                                            crate::screen::toggle_copy_on_select(),
                                        ),
                                        4 => (
                                            "閉じる前の確認",
                                            crate::screen::toggle_confirm_close(),
                                        ),
                                        _ => (
                                            "ペインのベル転送",
                                            crate::screen::toggle_forward_bell(),
                                        ),
                                    };
                                    state.notice = format!(
                                        "{label}を {} にしました",
                                        if on { "ON" } else { "OFF" }
                                    );
                                    Ok("")
                                }
                                (3, 10) => {
                                    let next = !state.settings.endpoint_required;
                                    let body =
                                        serde_json::to_vec(&json!({ "required": next })).ok();
                                    endpoint
                                        .api_json(
                                            Method::POST,
                                            "/api/v1/desktop/endpoint/required",
                                            &session,
                                            body,
                                        )
                                        .await
                                        .map(|_| {
                                            state.settings.endpoint_required = next;
                                            "リモートデスクトップ認証必須設定を更新しました"
                                        })
                                }
                                (3, field_idx) => {
                                    let (key, next) = match field_idx {
                                        0 => ("enabled", !state.settings.desktop_enabled),
                                        1 => ("allowInput", !state.settings.desktop_allow_input),
                                        2 => (
                                            "allowElevated",
                                            !state.settings.desktop_allow_elevated,
                                        ),
                                        3 => (
                                            "allowMonitors",
                                            !state.settings.desktop_allow_monitors,
                                        ),
                                        4 => (
                                            "allowVirtualDisplay",
                                            !state.settings.desktop_allow_virtual_display,
                                        ),
                                        5 => (
                                            "allowMicrophone",
                                            !state.settings.desktop_allow_microphone,
                                        ),
                                        6 => (
                                            "allowAudio",
                                            !state.settings.desktop_allow_system_audio,
                                        ),
                                        7 => (
                                            "allowClipboard",
                                            !state.settings.desktop_allow_clipboard,
                                        ),
                                        8 => (
                                            "allowDisplayResize",
                                            !state.settings.desktop_allow_display_resize,
                                        ),
                                        _ => ("allowUnlock", !state.settings.desktop_allow_unlock),
                                    };
                                    let current = endpoint
                                        .api_json(
                                            Method::GET,
                                            "/api/v1/desktop-settings",
                                            &session,
                                            None,
                                        )
                                        .await;
                                    match current {
                                        Ok(cur) => {
                                            let rev = cur.get("revision").cloned().unwrap_or(Value::Null);
                                            let mut policy = cur
                                                .get("policy")
                                                .cloned()
                                                .unwrap_or_else(|| json!({
                                                    "enabled": state.settings.desktop_enabled,
                                                    "allowInput": state.settings.desktop_allow_input,
                                                    "allowClipboard": state.settings.desktop_allow_clipboard,
                                                }));
                                            if let Some(obj) = policy.as_object_mut() {
                                                if matches!(
                                                    key,
                                                    "enabled"
                                                        | "allowInput"
                                                        | "allowClipboard"
                                                        | "allowAudio"
                                                        | "allowMonitors"
                                                        | "allowMicrophone"
                                                        | "allowSystemAudio"
                                                ) {
                                                    obj.insert(key.to_owned(), Value::Bool(next));
                                                    if key == "allowAudio" {
                                                        obj.insert("allowSystemAudio".to_owned(), Value::Bool(next));
                                                    }
                                                }
                                            }
                                            let body = serde_json::to_vec(&json!({
                                                "expected_revision": rev,
                                                "policy": policy,
                                            }))
                                            .ok();
                                            endpoint
                                                .api_json(
                                                    Method::POST,
                                                    "/api/v1/desktop-settings",
                                                    &session,
                                                    body,
                                                )
                                                .await
                                                .map(|_| "デスクトップ共有設定を更新しました")
                                        }
                                        Err(e) => Err(e),
                                    }
                                }
                                (4, field_idx) => {
                                    let mut next = state.settings.clone();
                                    match field_idx {
                                        0 => next.vscode_enabled = !next.vscode_enabled,
                                        1 => {
                                            next.vscode_allow_input = !next.vscode_allow_input;
                                            if !next.vscode_allow_input {
                                                next.vscode_allow_fit = false;
                                            }
                                        }
                                        _ => next.vscode_allow_fit = !next.vscode_allow_fit,
                                    }
                                    let body = serde_json::to_vec(&json!({
                                        "enabled": next.vscode_enabled,
                                        "allowInput": next.vscode_allow_input,
                                        "allowFit": next.vscode_allow_fit,
                                    }))
                                    .ok();
                                    endpoint
                                        .api_json(
                                            Method::POST,
                                            "/api/v1/vscode/settings",
                                            &session,
                                            body,
                                        )
                                        .await
                                        .map(|_| {
                                            state.settings = next;
                                            "VS Code 共有設定を更新しました"
                                        })
                                }
                                (_, 0) => {
                                    let next = !state.settings.auto_resume_enabled;
                                    let body = serde_json::to_vec(&json!({ "enabled": next })).ok();
                                    endpoint
                                        .api_json(
                                            Method::POST,
                                            "/api/v1/agents/integrations/auto-resume",
                                            &session,
                                            body,
                                        )
                                        .await
                                        .map(|_| {
                                            state.settings.auto_resume_enabled = next;
                                            "エージェント自動再開設定を更新しました"
                                        })
                                }
                                (_, 1) => {
                                    let next = !state.settings.assistant_enabled;
                                    let body = serde_json::to_vec(&json!({ "enabled": next })).ok();
                                    endpoint
                                        .api_json(
                                            Method::POST,
                                            "/api/v1/assistant/settings",
                                            &session,
                                            body,
                                        )
                                        .await
                                        .map(|_| {
                                            state.settings.assistant_enabled = next;
                                            "デスクトップアシスタント設定を更新しました"
                                        })
                                }
                                (_, hook_row) => {
                                    const HOOK_KINDS: [&str; 7] = [
                                        "claude", "codex", "copilot", "agy", "muse", "grok",
                                        "cursor",
                                    ];
                                    let h_idx =
                                        hook_row.saturating_sub(2).min(HOOK_KINDS.len() - 1);
                                    let kind = HOOK_KINDS[h_idx];
                                    let cur = state
                                        .settings
                                        .hooks
                                        .get(h_idx)
                                        .map(|(_, s)| s.as_str())
                                        .unwrap_or("not_installed");
                                    let action = if cur == "installed" {
                                        "uninstall"
                                    } else {
                                        "install"
                                    };
                                    let body = serde_json::to_vec(
                                        &json!({ "kind": kind, "action": action }),
                                    )
                                    .ok();
                                    endpoint
                                        .api_json(
                                            Method::POST,
                                            "/api/v1/agents/integrations/hook",
                                            &session,
                                            body,
                                        )
                                        .await
                                        .map(|_| {
                                            if action == "install" {
                                                "CLI エージェントフックを導入しました"
                                            } else {
                                                "CLI エージェントフックを解除しました"
                                            }
                                        })
                                }
                            };
                        match res {
                            Ok(msg) => {
                                if !msg.is_empty() {
                                    state.notice = msg.into();
                                    state.dirty_fetch = true;
                                }
                            }
                            Err(e) => {
                                state.notice = format!("設定変更失敗: {e}");
                            }
                        }
                    }
                    PendingAction::RestartExtension => {
                        if let Some(ext) = state.extensions.get(state.selected) {
                            let body = serde_json::to_vec(&json!({ "key": ext.key })).ok();
                            match endpoint
                                .api_json(
                                    Method::POST,
                                    "/api/v1/extensions/restart",
                                    &session,
                                    body,
                                )
                                .await
                            {
                                Ok(_) => {
                                    state.notice = format!("{} を再起動しました", ext.name);
                                    state.dirty_fetch = true;
                                }
                                Err(e) => state.notice = format!("再起動失敗: {e}"),
                            }
                        }
                    }
                    PendingAction::ReloadExtensions => {
                        match endpoint
                            .api_json(Method::POST, "/api/v1/extensions/reload", &session, None)
                            .await
                        {
                            Ok(_) => {
                                state.notice = "拡張機能を再読込しました".into();
                                state.dirty_fetch = true;
                            }
                            Err(e) => state.notice = format!("再読込失敗: {e}"),
                        }
                    }
                    PendingAction::ShowExtensionLog => {
                        if let Some(ext) = state.extensions.get(state.selected) {
                            let body = serde_json::to_vec(&json!({ "key": ext.key })).ok();
                            match endpoint
                                .api_json(Method::POST, "/api/v1/extensions/log", &session, body)
                                .await
                            {
                                Ok(val) => {
                                    let pretty =
                                        serde_json::to_string_pretty(&val).unwrap_or_default();
                                    state.extension_log_lines =
                                        pretty.lines().take(60).map(str::to_owned).collect();
                                    state.notice = format!("{} のログを取得しました", ext.name);
                                }
                                Err(e) => state.notice = format!("ログ取得失敗: {e}"),
                            }
                        }
                    }
                }
            }

            if state.dirty_fetch {
                state.dirty_fetch = false;
                if let Some(task) = pending.take() {
                    task.abort();
                }
                let endpoint = self.endpoint;
                let session = self.session.to_owned();
                let kind = state.kind;
                let mut live_states = self.connection.agent_display_states().clone();
                for row in self.connection.visible_waiting_rows() {
                    live_states.insert(
                        row.target.pane_id,
                        crate::screen::AgentDisplayState::Blocked,
                    );
                }
                pending = Some(tokio::spawn(fetch_panel(
                    endpoint,
                    session,
                    kind,
                    workspace,
                    active_pane,
                    live_states,
                )));
            }

            crate::screen::set_active_screen(if state.kind == ToolsPanelKind::Usage {
                2
            } else {
                3
            });
            let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
            if last_size != Some(size) {
                if last_size.is_some() {
                    mouse_published = false;
                }
                last_size = Some(size);
            }
            let mut frame = state.render(size, self.cursor_mode);
            if let (Some(sb), _, _) = crate::tab_layout::chrome_regions(size) {
                let waiting_panes: Vec<Uuid> = self
                    .connection
                    .visible_waiting_rows()
                    .iter()
                    .map(|r| r.target.pane_id)
                    .collect();
                let sidebar_panes = self.sidebar_pane_entries();
                let ws_states = self.workspace_agent_states(&waiting_panes);
                crate::screen::paint_sidebar(
                    &mut frame,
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
            let exit = if first {
                first = false;
                mouse_published = false;
                self.write_overlay(&frame, Overlay::ToolsPanel).await?
            } else {
                self.write(&frame, None).await?
            };
            if let Some(exit) = exit {
                if let Some(task) = pending.take() {
                    task.abort();
                }
                crate::screen::set_active_screen(0);
                return Ok(ToolsOutcome::Exit(exit));
            }
            if !mouse_published
                && let Some(input) = self.signals.input.as_mut()
                && let Some(epoch) = input.next_draw_epoch()
            {
                let pending_in = self
                    .terminal
                    .pending_input()
                    .map_err(|_| Error::TerminalIo)?;
                input.publish_mouse_frame(epoch, pending_in);
                mouse_published = true;
            }
            if !self.signals.tools_panel_keys.is_empty() {
                continue;
            }

            tokio::select! {
                biased;
                event = self.paused_overlay_event(&mut heartbeat) => {
                    if let OverlayEvent::Exit(exit) = event? {
                        if let Some(task) = pending.take() { task.abort(); }
                        crate::screen::set_active_screen(0);
                        return Ok(ToolsOutcome::Exit(exit));
                    }
                }
                result = async {
                    match pending.as_mut() {
                        Some(task) => Some(task.await),
                        None => std::future::pending().await,
                    }
                } => {
                    pending = None;
                    if let Some(Ok(payload)) = result && payload.kind == state.kind {
                        state.lines = payload.lines;
                        state.goto_entries = payload.goto_entries;
                        if let Some(s) = payload.settings {
                            state.settings = s;
                        }
                        if !payload.extensions.is_empty() || state.kind == ToolsPanelKind::Extensions
                        {
                            state.extensions = payload.extensions;
                            if state.selected >= state.extensions.len() {
                                state.selected = state.extensions.len().saturating_sub(1);
                            }
                        }
                        if let Some(n) = payload.notice {
                            state.notice = n;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_panel_renders_and_closes_on_escape() {
        let mut state = PanelState::new(ToolsPanelKind::Help);
        let frame = state.render(
            Size {
                columns: 80,
                rows: 24,
            },
            CursorMode::Terminal,
        );
        assert!(frame.contains("操舵室 TUI キーバインド一覧"));
        assert!(!state.handle_key(ToolsPanelKey::Key(b"j".to_vec())));
        assert_eq!(state.scroll, 1);
        assert!(state.handle_key(ToolsPanelKey::Cancel));
    }

    #[test]
    fn goto_panel_filters_and_selects_target() {
        let mut state = PanelState::new(ToolsPanelKind::Goto);
        let t1 = Uuid::new_v4();
        let p1 = Uuid::new_v4();
        let t2 = Uuid::new_v4();
        let p2 = Uuid::new_v4();
        state.goto_entries = vec![
            GotoEntry {
                workspace_label: "alpha".into(),
                tab_label: "main".into(),
                pane_label: "shell".into(),
                cwd: "/tmp/alpha".into(),
                tab_id: t1,
                pane_id: p1,
                state: Some(crate::screen::AgentDisplayState::Idle),
            },
            GotoEntry {
                workspace_label: "beta".into(),
                tab_label: "build".into(),
                pane_label: "cargo".into(),
                cwd: "/tmp/beta".into(),
                tab_id: t2,
                pane_id: p2,
                state: Some(crate::screen::AgentDisplayState::Working),
            },
        ];
        // State filter `w` narrows to working entry
        assert!(!state.handle_key(ToolsPanelKey::Key(b"w".to_vec())));
        assert_eq!(state.filtered_goto().len(), 1);
        assert_eq!(state.filtered_goto()[0].pane_id, p2);
        // `a` restores all
        assert!(!state.handle_key(ToolsPanelKey::Key(b"a".to_vec())));
        assert_eq!(state.filtered_goto().len(), 2);
        // `/` enters search mode and filters by substring
        assert!(!state.handle_key(ToolsPanelKey::Key(b"/".to_vec())));
        assert!(!state.handle_key(ToolsPanelKey::Key(b"car".to_vec())));
        assert_eq!(state.filtered_goto().len(), 1);
        assert!(state.handle_key(ToolsPanelKey::Key(b"\r".to_vec())));
        assert_eq!(state.jump_target, Some((t2, p2)));
    }

    #[test]
    fn tab_cycles_all_seven_panel_kinds() {
        let mut state = PanelState::new(ToolsPanelKind::Help);
        for expected in [
            ToolsPanelKind::Goto,
            ToolsPanelKind::Monitor,
            ToolsPanelKind::Usage,
            ToolsPanelKind::Settings,
            ToolsPanelKind::Conversation,
            ToolsPanelKind::Extensions,
            ToolsPanelKind::Notifications,
            ToolsPanelKind::Connections,
            ToolsPanelKind::Help,
        ] {
            assert!(!state.handle_key(ToolsPanelKey::Key(b"\t".to_vec())));
            assert_eq!(state.kind, expected);
        }
    }

    #[test]
    fn settings_row_navigation_and_toggle_action() {
        let mut state = PanelState::new(ToolsPanelKind::Settings);
        assert_eq!(state.selected, 0);
        assert!(!state.handle_key(ToolsPanelKey::Key(b"j".to_vec())));
        assert_eq!(state.selected, 1);
        assert!(!state.handle_key(ToolsPanelKey::Key(b"\r".to_vec())));
        assert_eq!(
            state.pending_action,
            Some(PendingAction::ToggleSetting(0, 1))
        );
    }

    #[test]
    fn tools_panel_mouse_handles_sidebar_tabs_top_bar_and_wheel() {
        use crate::input::scrollback::{
            DrawEpoch, Modifiers as MouseModifiers, MouseKind, OuterMouse,
        };
        let size = Size {
            columns: 100,
            rows: 30,
        };
        let (sidebar, main, _) = crate::tab_layout::chrome_regions(size);
        let sb = sidebar.expect("sidebar visible at 100x30");
        let mut state = PanelState::new(ToolsPanelKind::Help);

        // Wheel down / up scrolls by 3
        assert!(!state.handle_mouse(
            OuterMouse {
                kind: MouseKind::Wheel,
                button: 65,
                x: main.column + 5,
                y: main.row + 5,
                modifiers: MouseModifiers::default(),
                epoch: DrawEpoch(1),
            },
            size,
        ));
        assert_eq!(state.scroll, 3);
        assert!(!state.handle_mouse(
            OuterMouse {
                kind: MouseKind::Wheel,
                button: 64,
                x: main.column + 5,
                y: main.row + 5,
                modifiers: MouseModifiers::default(),
                epoch: DrawEpoch(1),
            },
            size,
        ));
        assert_eq!(state.scroll, 0);

        // Sidebar `状況` switches to Usage
        assert!(!state.handle_mouse(
            OuterMouse {
                kind: MouseKind::Down,
                button: 0,
                x: sb.column + 13,
                y: sb.row,
                modifiers: MouseModifiers::default(),
                epoch: DrawEpoch(1),
            },
            size,
        ));
        assert_eq!(state.kind, ToolsPanelKind::Usage);

        // Sidebar `他 ▾` switches to Connections
        assert!(!state.handle_mouse(
            OuterMouse {
                kind: MouseKind::Down,
                button: 0,
                x: sb.column + 18,
                y: sb.row,
                modifiers: MouseModifiers::default(),
                epoch: DrawEpoch(1),
            },
            size,
        ));
        assert_eq!(state.kind, ToolsPanelKind::Connections);

        // Sidebar `グラフ` requests close + open_graph_on_close
        assert!(state.handle_mouse(
            OuterMouse {
                kind: MouseKind::Down,
                button: 0,
                x: sb.column + 6,
                y: sb.row,
                modifiers: MouseModifiers::default(),
                epoch: DrawEpoch(1),
            },
            size,
        ));
        assert!(state.open_graph_on_close);

        // Sidebar `端末` closes cleanly without opening graph
        state.open_graph_on_close = false;
        assert!(state.handle_mouse(
            OuterMouse {
                kind: MouseKind::Down,
                button: 0,
                x: sb.column + 1,
                y: sb.row,
                modifiers: MouseModifiers::default(),
                epoch: DrawEpoch(1),
            },
            size,
        ));
        assert!(!state.open_graph_on_close);
    }
}
