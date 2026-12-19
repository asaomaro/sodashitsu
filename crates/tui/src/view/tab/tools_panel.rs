//! Unified TUI tools panels: Help (`Ctrl-B ?`), Goto (`Ctrl-B g`), Resource Monitor (`Ctrl-B r`),
//! Usage (`Ctrl-B $`), Settings (`Ctrl-B s`), and Conversation/Subagents (`Ctrl-B C`).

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

const ALL_KINDS: [ToolsPanelKind; 6] = [
    ToolsPanelKind::Help,
    ToolsPanelKind::Goto,
    ToolsPanelKind::Monitor,
    ToolsPanelKind::Usage,
    ToolsPanelKind::Settings,
    ToolsPanelKind::Conversation,
];

#[derive(Clone, Debug)]
struct GotoEntry {
    workspace_label: String,
    tab_label: String,
    pane_label: String,
    tab_id: Uuid,
    pane_id: Uuid,
}

#[derive(Clone, Debug)]
struct PanelPayload {
    kind: ToolsPanelKind,
    lines: Vec<String>,
    goto_entries: Vec<GotoEntry>,
    assistant_enabled: Option<bool>,
    notice: Option<String>,
}

struct PanelState {
    kind: ToolsPanelKind,
    scroll: usize,
    selected: usize,
    filter: String,
    lines: Vec<String>,
    goto_entries: Vec<GotoEntry>,
    assistant_enabled: Option<bool>,
    notice: String,
    dirty_fetch: bool,
    toggle_assistant_pending: bool,
    jump_target: Option<(Uuid, Uuid)>,
}

impl PanelState {
    fn new(kind: ToolsPanelKind) -> Self {
        let mut s = Self {
            kind,
            scroll: 0,
            selected: 0,
            filter: String::new(),
            lines: Vec::new(),
            goto_entries: Vec::new(),
            assistant_enabled: None,
            notice: String::new(),
            dirty_fetch: kind != ToolsPanelKind::Help,
            toggle_assistant_pending: false,
            jump_target: None,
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
                q.is_empty()
                    || e.workspace_label.to_ascii_lowercase().contains(&q)
                    || e.tab_label.to_ascii_lowercase().contains(&q)
                    || e.pane_label.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }

    /// Returns `true` when the overlay should close.
    fn handle_key(&mut self, key: ToolsPanelKey) -> bool {
        match key {
            ToolsPanelKey::Cancel => return true,
            ToolsPanelKey::Open(kind) => {
                self.switch_kind(kind);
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

                // Goto filter typing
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
                        b"\x7f" | b"\x08" => {
                            self.filter.pop();
                            self.selected = 0;
                            return false;
                        }
                        _ => {
                            if let Ok(text) = std::str::from_utf8(&bytes)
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

                // General navigation across Help / Monitor / Usage / Settings / Conversation
                match bytes.as_slice() {
                    b"q" | b"Q" => return true,
                    b"r" | b"R" if self.kind != ToolsPanelKind::Help => {
                        self.dirty_fetch = true;
                        self.notice = "更新中...".into();
                    }
                    b"\x1b[A" | b"\x1bOA" | b"k" => {
                        self.scroll = self.scroll.saturating_sub(1);
                    }
                    b"\x1b[B" | b"\x1bOB" | b"j" => {
                        self.scroll = self.scroll.saturating_add(1);
                    }
                    b"\x1b[5~" => {
                        self.scroll = self.scroll.saturating_sub(10);
                    }
                    b"\x1b[6~" => {
                        self.scroll = self.scroll.saturating_add(10);
                    }
                    b"\r" | b"\n" | b" " if self.kind == ToolsPanelKind::Settings => {
                        self.toggle_assistant_pending = true;
                        self.notice = "アシスタント設定を切替中...".into();
                    }
                    b"1" => self.switch_kind(ToolsPanelKind::Help),
                    b"2" => self.switch_kind(ToolsPanelKind::Goto),
                    b"3" => self.switch_kind(ToolsPanelKind::Monitor),
                    b"4" => self.switch_kind(ToolsPanelKind::Usage),
                    b"5" => self.switch_kind(ToolsPanelKind::Settings),
                    b"6" => self.switch_kind(ToolsPanelKind::Conversation),
                    _ => {}
                }
            }
        }
        false
    }

    fn render(&self, size: Size, cursor_mode: CursorMode) -> String {
        let cols = size.columns.max(20);
        let rows = size.rows.max(8);
        let mut out = String::with_capacity(cols * rows);
        let _ = write!(out, "\x1b[?25l\x1b[2J\x1b[H");

        // Header tab bar
        out.push_str("\x1b[48;5;17m\x1b[38;5;221m ");
        for (idx, kind) in ALL_KINDS.iter().enumerate() {
            let label = match kind {
                ToolsPanelKind::Help => "1:ヘルプ(?)",
                ToolsPanelKind::Goto => "2:移動(g)",
                ToolsPanelKind::Monitor => "3:監視(r)",
                ToolsPanelKind::Usage => "4:利用状況($)",
                ToolsPanelKind::Settings => "5:設定(s)",
                ToolsPanelKind::Conversation => "6:会話(C)",
            };
            if *kind == self.kind {
                let _ = write!(out, "\x1b[7m {label} \x1b[27m ");
            } else {
                let _ = write!(out, "{label} ");
            }
            if idx == ALL_KINDS.len() - 1 {
                out.push_str("\x1b[K\x1b[0m\r\n");
            }
        }

        let body_rows = rows.saturating_sub(3);
        let display_lines: Vec<String> = if self.kind == ToolsPanelKind::Goto {
            let mut v = vec![format!("絞り込み: {}_", self.filter), String::new()];
            let filtered = self.filtered_goto();
            if filtered.is_empty() {
                v.push("該当するタブ・ペインがありません。".into());
            } else {
                for (i, e) in filtered.iter().enumerate() {
                    let marker = if i == self.selected { ">" } else { " " };
                    v.push(format!(
                        "{marker} [{}] {} / {}",
                        e.workspace_label, e.tab_label, e.pane_label
                    ));
                }
            }
            v
        } else {
            self.lines.clone()
        };

        let max_scroll = display_lines.len().saturating_sub(body_rows);
        let scroll = self.scroll.min(max_scroll);
        for row_idx in 0..body_rows {
            if let Some(line) = display_lines.get(scroll + row_idx) {
                let clipped: String = line.chars().take(cols.saturating_sub(1)).collect();
                out.push_str(&clipped);
            }
            out.push_str("\x1b[K\r\n");
        }

        // Footer status / hint bar
        let hint = match self.kind {
            ToolsPanelKind::Help => "Tab:切替  j/k/↑↓:スクロール  Esc/q:閉じる",
            ToolsPanelKind::Goto => "文字入力:絞込  ↑↓:選択  Enter:移動  Tab:切替  Esc:閉じる",
            ToolsPanelKind::Settings => {
                "Enter/Space:アシスタントON/OFF  r:再読込  Tab:切替  Esc/q:閉じる"
            }
            _ => "r:更新  j/k/↑↓:スクロール  Tab:切替  Esc/q:閉じる",
        };
        let footer = if self.notice.is_empty() {
            hint.to_owned()
        } else {
            format!("{} | {hint}", self.notice)
        };
        let clipped_footer: String = footer.chars().take(cols.saturating_sub(1)).collect();
        let _ = write!(
            out,
            "\x1b[48;5;236m\x1b[38;5;252m {clipped_footer}\x1b[K\x1b[0m"
        );
        if matches!(cursor_mode, CursorMode::Terminal) && self.kind == ToolsPanelKind::Goto {
            out.push_str("\x1b[?25h");
        }
        out
    }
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
        "[ツール・画面]".into(),
        "  Ctrl-B ?            このヘルプ画面".into(),
        "  Ctrl-B r            システムリソース監視 (CPU / メモリ / 負荷)".into(),
        "  Ctrl-B $            エージェント利用状況・コスト".into(),
        "  Ctrl-B s            設定画面 (デスクトップアシスタント切替等)".into(),
        "  Ctrl-B C            アクティブペインの会話・サブエージェント".into(),
        "  Ctrl-B a            エージェント連携グラフ".into(),
        "  Ctrl-B G            Git 履歴・差分".into(),
        "  Ctrl-B w / b / i    ローカルファイル / 作業メモ / 作業先調査".into(),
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
) -> PanelPayload {
    match kind {
        ToolsPanelKind::Help => PanelPayload {
            kind,
            lines: help_lines(),
            goto_entries: Vec::new(),
            assistant_enabled: None,
            notice: None,
        },
        ToolsPanelKind::Goto => {
            let mut entries = Vec::new();
            let notice = match endpoint
                .api_json(Method::GET, "/api/v1/state", &session, None)
                .await
            {
                Ok(val) => {
                    if let Some(workspaces) = val.get("workspaces").and_then(Value::as_array) {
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
                                            entries.push(GotoEntry {
                                                workspace_label: ws_label.clone(),
                                                tab_label: tab_label.clone(),
                                                pane_label,
                                                tab_id,
                                                pane_id,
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
                assistant_enabled: None,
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
                    let ws_count = val
                        .get("workspaces")
                        .and_then(Value::as_array)
                        .map(|a| a.len())
                        .unwrap_or(0);
                    let mut tab_count = 0usize;
                    let mut pane_count = 0usize;
                    if let Some(workspaces) = val.get("workspaces").and_then(Value::as_array) {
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
                assistant_enabled: None,
                notice,
            }
        }
        ToolsPanelKind::Usage => {
            let mut lines = vec!["=== エージェント利用状況 ===".to_owned(), String::new()];
            let path = format!("/api/v1/agents/usage?workspace_id={workspace}&pane_id={pane}");
            let notice = match endpoint.api_json(Method::GET, &path, &session, None).await {
                Ok(val) => {
                    let pretty = serde_json::to_string_pretty(&val).unwrap_or_default();
                    for l in pretty.lines().take(200) {
                        lines.push(l.to_owned());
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
                assistant_enabled: None,
                notice,
            }
        }
        ToolsPanelKind::Settings => {
            let mut lines = vec!["=== 操舵室 TUI 設定 ===".to_owned(), String::new()];
            let mut assistant_enabled = None;
            match endpoint
                .api_json(Method::GET, "/api/v1/assistant/settings", &session, None)
                .await
            {
                Ok(val) => {
                    let enabled = val.get("enabled").and_then(Value::as_bool).unwrap_or(false);
                    let supported = val
                        .get("supported")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    assistant_enabled = Some(enabled);
                    lines.push(format!(
                        "[Enter/Space で切替] デスクトップアシスタント: {} (対応: {})",
                        if enabled {
                            "有効 (ON)"
                        } else {
                            "無効 (OFF)"
                        },
                        if supported { "あり" } else { "なし" }
                    ));
                }
                Err(e) => lines.push(format!("デスクトップアシスタント設定: 取得失敗 ({e})")),
            }
            lines.push(String::new());
            match endpoint
                .api_json(Method::GET, "/api/v1/desktop-settings", &session, None)
                .await
            {
                Ok(val) => {
                    lines.push("リモートデスクトップ共有設定:".into());
                    if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                        for l in pretty.lines().take(40) {
                            lines.push(format!("  {l}"));
                        }
                    }
                }
                Err(e) => lines.push(format!("リモートデスクトップ共有設定: 取得失敗 ({e})")),
            }
            lines.push(String::new());
            lines.push(format!("接続先サーバー: {}", endpoint.address()));
            PanelPayload {
                kind,
                lines,
                goto_entries: Vec::new(),
                assistant_enabled,
                notice: Some("設定を読み込みました".into()),
            }
        }
        ToolsPanelKind::Conversation => {
            let mut lines = vec![
                "=== エージェント会話・サブエージェント ===".to_owned(),
                format!("対象ワークスペース: {workspace} / ペイン: {pane}"),
                String::new(),
            ];
            let rep_path =
                format!("/api/v1/agents/reported?workspace_id={workspace}&pane_id={pane}");
            match endpoint
                .api_json(Method::GET, &rep_path, &session, None)
                .await
            {
                Ok(val) => {
                    lines.push("[報告されたエージェントセッション]".into());
                    if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                        for l in pretty.lines().take(60) {
                            lines.push(format!("  {l}"));
                        }
                    }
                }
                Err(e) => lines.push(format!("エージェント報告なし / 取得失敗 ({e})")),
            }
            lines.push(String::new());
            let sub_path =
                format!("/api/v1/agents/subagents?workspace_id={workspace}&pane_id={pane}");
            match endpoint
                .api_json(Method::GET, &sub_path, &session, None)
                .await
            {
                Ok(val) => {
                    lines.push("[サブエージェント一覧]".into());
                    if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                        for l in pretty.lines().take(120) {
                            lines.push(format!("  {l}"));
                        }
                    }
                }
                Err(e) => lines.push(format!("サブエージェントなし / 取得失敗 ({e})")),
            }
            PanelPayload {
                kind,
                lines,
                goto_entries: Vec::new(),
                assistant_enabled: None,
                notice: Some("会話・サブエージェント情報を更新しました".into()),
            }
        }
    }
}

impl Viewer<'_> {
    pub(super) async fn show_tools_panel(
        &mut self,
        initial: ToolsPanelKind,
    ) -> Result<Option<Exit>, Error> {
        let original = self
            .active
            .and_then(|id| self.panes.get(&id))
            .map(|p| p.target);
        let active_pane = self.active.unwrap_or(self.connection.initial_focus);
        let workspace = self.connection.selection.scope.workspace;
        let owner_tab = self.connection.selection.scope.tab;
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }

        let mut state = PanelState::new(initial);
        let mut heartbeat = overlay_heartbeat();
        let mut pending: Option<tokio::task::JoinHandle<PanelPayload>> = None;
        let mut first = true;

        loop {
            for key in std::mem::take(&mut self.signals.tools_panel_keys) {
                if state.handle_key(key) {
                    if let Some(task) = pending.take() {
                        task.abort();
                    }
                    if let Some(input) = self.signals.input.as_mut() {
                        input.suspend_input();
                    }
                    let target_tab = state.jump_target.map(|(t, _)| t).unwrap_or(owner_tab);
                    let target_pane = state.jump_target.map(|(_, p)| p);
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
                    return self.display_tab(next, false, target_tab != owner_tab).await;
                }
            }

            if state.toggle_assistant_pending {
                state.toggle_assistant_pending = false;
                let next_enabled = !state.assistant_enabled.unwrap_or(false);
                let body = serde_json::to_vec(&json!({ "enabled": next_enabled })).ok();
                let endpoint = self.endpoint;
                let session = self.session.to_owned();
                let res = endpoint
                    .api_json(Method::POST, "/api/v1/assistant/settings", &session, body)
                    .await;
                match res {
                    Ok(_) => {
                        state.assistant_enabled = Some(next_enabled);
                        state.dirty_fetch = true;
                        state.notice = if next_enabled {
                            "デスクトップアシスタントを有効にしました".into()
                        } else {
                            "デスクトップアシスタントを無効にしました".into()
                        };
                    }
                    Err(e) => {
                        state.notice = format!("設定変更失敗: {e}");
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
                pending = Some(tokio::spawn(fetch_panel(
                    endpoint,
                    session,
                    kind,
                    workspace,
                    active_pane,
                )));
            }

            let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
            let frame = state.render(size, self.cursor_mode);
            let exit = if first {
                first = false;
                self.write_overlay(&frame, Overlay::ToolsPanel).await?
            } else {
                self.write(&frame, None).await?
            };
            if exit.is_some() {
                if let Some(task) = pending.take() {
                    task.abort();
                }
                return Ok(exit);
            }
            if !self.signals.tools_panel_keys.is_empty() {
                continue;
            }

            tokio::select! {
                biased;
                event = self.paused_overlay_event(&mut heartbeat) => {
                    if let OverlayEvent::Exit(exit) = event? {
                        if let Some(task) = pending.take() { task.abort(); }
                        return Ok(Some(exit));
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
                        if payload.assistant_enabled.is_some() {
                            state.assistant_enabled = payload.assistant_enabled;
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
                tab_id: t1,
                pane_id: p1,
            },
            GotoEntry {
                workspace_label: "beta".into(),
                tab_label: "build".into(),
                pane_label: "cargo".into(),
                tab_id: t2,
                pane_id: p2,
            },
        ];
        assert!(!state.handle_key(ToolsPanelKey::Key(b"car".to_vec())));
        assert_eq!(state.filtered_goto().len(), 1);
        assert!(state.handle_key(ToolsPanelKey::Key(b"\r".to_vec())));
        assert_eq!(state.jump_target, Some((t2, p2)));
    }

    #[test]
    fn tab_cycles_all_six_panel_kinds() {
        let mut state = PanelState::new(ToolsPanelKind::Help);
        for expected in [
            ToolsPanelKind::Goto,
            ToolsPanelKind::Monitor,
            ToolsPanelKind::Usage,
            ToolsPanelKind::Settings,
            ToolsPanelKind::Conversation,
            ToolsPanelKind::Help,
        ] {
            assert!(!state.handle_key(ToolsPanelKey::Key(b"\t".to_vec())));
            assert_eq!(state.kind, expected);
        }
    }
}
