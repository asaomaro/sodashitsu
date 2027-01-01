//! Paint a committed projection into the outer terminal.
use crate::projection::{Begin, Buffer, Error, Row, RowKey, Snapshot};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use crate::tab_layout::Area;
use sodashitsu_terminal::render::{RenderColor, Shape, Style, Underline};
use std::fmt::Write;

const DRAW_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub columns: usize,
    pub rows: usize,
}

#[derive(Clone, Copy)]
pub enum CursorMode {
    Terminal,
    Cell,
}

pub fn reconnecting(size: Size, cursor_mode: CursorMode) -> String {
    clear_and_heading(size, "Reconnecting to the same pane", cursor_mode)
}

pub(crate) fn clear_and_heading(size: Size, heading: &str, cursor_mode: CursorMode) -> String {
    let pal = current_palette();
    let mut output = String::new();
    if matches!(cursor_mode, CursorMode::Terminal) {
        output.push_str("\x1b[?25l");
    }
    let _ = write!(output, "\x1b[0m{}{}\x1b[2J", pal.bg, pal.fg);
    position(&mut output, 0, 0);
    safe_heading(&mut output, heading, size.columns);
    output
}

fn safe_heading(output: &mut String, heading: &str, columns: usize) {
    use unicode_width::UnicodeWidthChar;
    let mut remaining = columns;
    for character in heading.chars().filter(|c| !c.is_control()) {
        let Some(width) = character.width() else {
            continue;
        };
        if width > remaining {
            break;
        }
        remaining -= width;
        output.push(character);
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn refresh_heading(size: Size, heading: &str) -> String {
    let mut output = String::from("\x1b7\x1b[0m\x1b[1;1H\x1b[2K");
    safe_heading(&mut output, heading, size.columns);
    output.push_str("\x1b8");
    output
}

// Canonical Sodashitsu palettes (Dracula, TokyoNight, Catppuccin, Transparent),
// persisted in `~/.local/state/sodashitsu-rust/tui-state.json`.
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering as AtomicOrdering};

pub const THEME_COUNT: u8 = 19;

static ACTIVE_THEME: AtomicU8 = AtomicU8::new(0);
static TRANSPARENT_BG: AtomicBool = AtomicBool::new(false);
static COLOR_MODE: AtomicU8 = AtomicU8::new(0); // 0=auto, 1=truecolor, 2=256
static SIDEBAR_ENABLED: AtomicBool = AtomicBool::new(true);
static SIDEBAR_COLS: AtomicUsize = AtomicUsize::new(24);
static PANE_BORDERS_MODE: AtomicU8 = AtomicU8::new(0); // 0=always, 1=auto, 2=off
static SINGLE_PANE_TAB: AtomicBool = AtomicBool::new(false);
pub(crate) fn set_single_pane_tab(single: bool) {
    SINGLE_PANE_TAB.store(single, AtomicOrdering::Relaxed);
}
pub(crate) fn is_single_pane_tab() -> bool {
    SINGLE_PANE_TAB.load(AtomicOrdering::Relaxed)
}
static STATUS_SYMBOLS: AtomicBool = AtomicBool::new(true);
static PANE_STATUSLINE: AtomicBool = AtomicBool::new(true);
static SYSTEM_FOOTER: AtomicBool = AtomicBool::new(false);
static ONBOARDING_SEEN: AtomicBool = AtomicBool::new(false);
pub(crate) fn onboarding_seen() -> bool {
    ensure_tui_state_loaded();
    ONBOARDING_SEEN.load(AtomicOrdering::Relaxed)
}
pub(crate) fn mark_onboarding_seen() {
    ensure_tui_state_loaded();
    if !ONBOARDING_SEEN.swap(true, AtomicOrdering::Relaxed) {
        save_tui_state();
    }
}
pub(crate) fn is_light_theme() -> bool {
    ensure_tui_state_loaded();
    let idx = ACTIVE_THEME.load(AtomicOrdering::Relaxed) % THEME_COUNT;
    matches!(idx, 10..=17)
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn paint_onboarding_modal(output: &mut String, size: Size) {
    use unicode_width::UnicodeWidthChar;
    let body_lines: [&str; 7] = [
        "マウスで操作できる端末です。",
        "サイドバーを押して workspace を切り替え、pane の境界をドラッグして",
        "大きさを変え、右クリックでメニューを開きます。",
        "",
        "ctrl+b で prefix モード · ctrl+b ? でキー割り当て",
        "ctrl+b s で設定を開きます。",
        "次に：設定の「エージェント連携」で、状態をより確かに取れます。",
    ];
    let width = 72usize.min(size.columns.saturating_sub(2));
    let height = (body_lines.len() + 7).min(size.rows.saturating_sub(2));
    if width < 24 || height < 10 {
        return;
    }
    let pal = current_palette();
    let x0 = (size.columns.saturating_sub(width)) / 2;
    let y0 = (size.rows.saturating_sub(height)) / 2;
    let inner_w = width - 2;
    let pad_line = |out: &mut String, text: &str, max_w: usize| {
        let mut used = 0usize;
        for ch in text.chars() {
            let Some(w) = ch.width() else { continue };
            if used + w > max_w {
                break;
            }
            out.push(ch);
            used += w;
        }
        for _ in used..max_w {
            out.push(' ');
        }
    };

    position(output, x0, y0);
    let _ = write!(output, "{}{}┌{}┐", pal.menu_bg, pal.border_fg, "─".repeat(inner_w));
    for r in 1..(height - 1) {
        position(output, x0, y0 + r);
        let _ = write!(output, "{}{}│", pal.menu_bg, pal.border_fg);
        let content_w = inner_w.saturating_sub(2);
        output.push(' ');
        if r == 1 {
            let _ = write!(output, "{}\x1b[1m", pal.fg);
            pad_line(output, "Sodashitsu（操舵室）", content_w);
            output.push_str("\x1b[22m");
        } else if r == 2 {
            output.push_str(pal.idle_fg);
            pad_line(output, "コーディングエージェントのための端末の作業場", content_w);
        } else if r >= 4 && r < 4 + body_lines.len() {
            output.push_str(pal.fg);
            pad_line(output, body_lines[r - 4], content_w);
        } else if r == height - 2 {
            let btn = " ↵ はじめる ";
            let btn_w: usize = btn.chars().filter_map(UnicodeWidthChar::width).sum();
            let left_pad = content_w.saturating_sub(btn_w);
            for _ in 0..left_pad {
                output.push(' ');
            }
            let _ = write!(output, "{}{}\x1b[1m{btn}\x1b[22m{}", pal.accent_bg, pal.fg, pal.menu_bg);
        } else {
            for _ in 0..content_w {
                output.push(' ');
            }
        }
        let _ = write!(output, "{} {}│", pal.menu_bg, pal.border_fg);
    }
    position(output, x0, y0 + height - 1);
    let _ = write!(output, "{}{}└{}┘\x1b[0m", pal.menu_bg, pal.border_fg, "─".repeat(inner_w));
}
static SPACES_COLLAPSED: AtomicBool = AtomicBool::new(false);
static AGENTS_COLLAPSED: AtomicBool = AtomicBool::new(false);
static WORKSPACE_SORT_NAME: AtomicBool = AtomicBool::new(false);
static AGENT_SORT_PRIORITY: AtomicBool = AtomicBool::new(false);
static SPACES_SCROLL: AtomicUsize = AtomicUsize::new(0);
static AGENTS_SCROLL: AtomicUsize = AtomicUsize::new(0);
pub(crate) fn workspace_sort_name() -> bool {
    WORKSPACE_SORT_NAME.load(AtomicOrdering::Relaxed)
}
pub(crate) fn toggle_workspace_sort() -> bool {
    let next = !WORKSPACE_SORT_NAME.load(AtomicOrdering::Relaxed);
    WORKSPACE_SORT_NAME.store(next, AtomicOrdering::Relaxed);
    SPACES_SCROLL.store(0, AtomicOrdering::Relaxed);
    save_tui_state();
    next
}
pub(crate) fn agent_sort_priority() -> bool {
    AGENT_SORT_PRIORITY.load(AtomicOrdering::Relaxed)
}
pub(crate) fn toggle_agent_sort() -> bool {
    let next = !AGENT_SORT_PRIORITY.load(AtomicOrdering::Relaxed);
    AGENT_SORT_PRIORITY.store(next, AtomicOrdering::Relaxed);
    AGENTS_SCROLL.store(0, AtomicOrdering::Relaxed);
    save_tui_state();
    next
}
pub(crate) fn scroll_sidebar(section_agents: bool, delta: isize, total: usize) {
    let cell = if section_agents {
        &AGENTS_SCROLL
    } else {
        &SPACES_SCROLL
    };
    let cur = cell.load(AtomicOrdering::Relaxed) as isize;
    let max = total.saturating_sub(1) as isize;
    let next = (cur + delta).clamp(0, max) as usize;
    cell.store(next, AtomicOrdering::Relaxed);
}
pub(crate) fn set_sidebar_scroll(section_agents: bool, offset: usize, total: usize, visible: usize) {
    let cell = if section_agents {
        &AGENTS_SCROLL
    } else {
        &SPACES_SCROLL
    };
    let max = total.saturating_sub(visible);
    cell.store(offset.min(max), AtomicOrdering::Relaxed);
}
static ACTIVE_SCREEN: AtomicU8 = AtomicU8::new(0); // 0=terminal, 1=graph, 2=usage/monitor, 3=other
pub(crate) fn active_screen() -> u8 {
    ACTIVE_SCREEN.load(AtomicOrdering::Relaxed)
}
pub(crate) fn set_active_screen(screen: u8) {
    ACTIVE_SCREEN.store(screen, AtomicOrdering::Relaxed);
}
fn ordered_workspaces(workspaces: &[(uuid::Uuid, String)]) -> Vec<(uuid::Uuid, String)> {
    let mut out = workspaces.to_vec();
    if workspace_sort_name() {
        out.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    }
    out
}
fn resolve_pane_display_state(
    pane_id: uuid::Uuid,
    waiting_panes: &[uuid::Uuid],
    agent_states: &std::collections::BTreeMap<uuid::Uuid, AgentDisplayState>,
) -> AgentDisplayState {
    if waiting_panes.contains(&pane_id) {
        AgentDisplayState::Blocked
    } else if let Some(&state) = agent_states.get(&pane_id) {
        state
    } else {
        AgentDisplayState::Unknown
    }
}

fn ordered_panes(
    panes: &[(uuid::Uuid, String)],
    waiting_panes: &[uuid::Uuid],
    agent_states: &std::collections::BTreeMap<uuid::Uuid, AgentDisplayState>,
) -> Vec<(uuid::Uuid, String)> {
    let mut out = panes.to_vec();
    if agent_sort_priority() {
        out.sort_by_key(|(id, _)| {
            match resolve_pane_display_state(*id, waiting_panes, agent_states) {
                AgentDisplayState::Blocked => 0u8,
                AgentDisplayState::Working => 1u8,
                AgentDisplayState::Done => 2u8,
                AgentDisplayState::Idle => 3u8,
                AgentDisplayState::Unknown => 4u8,
            }
        });
    }
    out
}
static NOTIFY_TOAST: AtomicBool = AtomicBool::new(true);
static NOTIFY_DESKTOP: AtomicBool = AtomicBool::new(true);
static NOTIFY_SOUND: AtomicBool = AtomicBool::new(false);
static PANE_GAPS: AtomicBool = AtomicBool::new(false);
static COPY_ON_SELECT: AtomicBool = AtomicBool::new(true);
static CONFIRM_CLOSE: AtomicBool = AtomicBool::new(true);
static TAB_BAR_BOTTOM: AtomicBool = AtomicBool::new(false);
static HIDE_TAB_BAR_SINGLE: AtomicBool = AtomicBool::new(false);
static TAB_BAR_RIGHT_CLOCK: AtomicBool = AtomicBool::new(false);
static FORWARD_BELL: AtomicBool = AtomicBool::new(true);
static TUI_STATE_LOADED: AtomicBool = AtomicBool::new(false);

fn tui_state_path() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        let base = std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .map(|h| std::path::PathBuf::from(h).join(".local").join("state"))
            })?;
        return Some(base.join("sodashitsu-rust").join("tui-state.json"));
    }
    #[cfg(not(windows))]
    {
        let base = std::env::var_os("XDG_STATE_HOME")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/state"))
            })?;
        Some(base.join("sodashitsu-rust").join("tui-state.json"))
    }
}

pub fn theme_index_by_name(name: &str) -> Option<u8> {
    match name.trim().to_ascii_lowercase().as_str() {
        "dracula" => Some(0),
        "tokyo-night" | "tokyonight" => Some(1),
        "catppuccin" | "catppuccin-mocha" => Some(2),
        "nord" => Some(3),
        "gruvbox" => Some(4),
        "one-dark" | "onedark" => Some(5),
        "solarized" | "solarized-dark" => Some(6),
        "kanagawa" => Some(7),
        "rose-pine" | "rosepine" => Some(8),
        "vesper" => Some(9),
        "catppuccin-latte" => Some(10),
        "tokyo-night-day" => Some(11),
        "gruvbox-light" => Some(12),
        "one-light" => Some(13),
        "solarized-light" => Some(14),
        "kanagawa-lotus" => Some(15),
        "rose-pine-dawn" => Some(16),
        "sodashitsu-assistant" => Some(17),
        "sodashitsu-assistant-dark" => Some(18),
        _ => None,
    }
}

fn ensure_tui_state_loaded() {
    if TUI_STATE_LOADED.swap(true, AtomicOrdering::AcqRel) {
        return;
    }
    let Some(path) = tui_state_path() else {
        return;
    };
    if let Ok(bytes) = std::fs::read(&path)
        && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes)
    {
        if let Some(name) = val.get("themeName").and_then(serde_json::Value::as_str)
            && let Some(idx) = theme_index_by_name(name)
        {
            ACTIVE_THEME.store(idx, AtomicOrdering::Relaxed);
        } else if let Some(t) = val.get("theme").and_then(serde_json::Value::as_u64) {
            ACTIVE_THEME.store((t as u8) % THEME_COUNT, AtomicOrdering::Relaxed);
        }
        if let Some(tr) = val
            .get("transparentBg")
            .or_else(|| val.get("transparent_bg"))
            .and_then(serde_json::Value::as_bool)
        {
            TRANSPARENT_BG.store(tr, AtomicOrdering::Relaxed);
        }
        if let Some(cm) = val.get("colorMode").and_then(serde_json::Value::as_str) {
            let mode = match cm {
                "truecolor" => 1,
                "256" => 2,
                _ => 0,
            };
            COLOR_MODE.store(mode, AtomicOrdering::Relaxed);
        }
        if let Some(sb) = val.get("sidebar").and_then(serde_json::Value::as_bool) {
            SIDEBAR_ENABLED.store(sb, AtomicOrdering::Relaxed);
        }
        if let Some(cols) = val.get("sidebar_cols").and_then(serde_json::Value::as_u64) {
            SIDEBAR_COLS.store((cols as usize).clamp(14, 48), AtomicOrdering::Relaxed);
        }
        if let Some(pb) = val.get("pane_borders").and_then(serde_json::Value::as_u64) {
            PANE_BORDERS_MODE.store((pb % 3) as u8, AtomicOrdering::Relaxed);
        }
        if let Some(sym) = val.get("status_symbols").and_then(serde_json::Value::as_bool) {
            STATUS_SYMBOLS.store(sym, AtomicOrdering::Relaxed);
        }
        if let Some(ps) = val.get("pane_statusline").and_then(serde_json::Value::as_bool) {
            PANE_STATUSLINE.store(ps, AtomicOrdering::Relaxed);
        }
        if let Some(sf) = val.get("system_footer").and_then(serde_json::Value::as_bool) {
            SYSTEM_FOOTER.store(sf, AtomicOrdering::Relaxed);
        }
        if let Some(sc) = val.get("spaces_collapsed").and_then(serde_json::Value::as_bool) {
            SPACES_COLLAPSED.store(sc, AtomicOrdering::Relaxed);
        }
        if let Some(ac) = val.get("agents_collapsed").and_then(serde_json::Value::as_bool) {
            AGENTS_COLLAPSED.store(ac, AtomicOrdering::Relaxed);
        }
        if let Some(v) = val.get("notify_toast").and_then(serde_json::Value::as_bool) {
            NOTIFY_TOAST.store(v, AtomicOrdering::Relaxed);
        }
        if let Some(v) = val.get("notify_desktop").and_then(serde_json::Value::as_bool) {
            NOTIFY_DESKTOP.store(v, AtomicOrdering::Relaxed);
        }
        if let Some(v) = val.get("notify_sound").and_then(serde_json::Value::as_bool) {
            NOTIFY_SOUND.store(v, AtomicOrdering::Relaxed);
        }
        if let Some(v) = val.get("pane_gaps").and_then(serde_json::Value::as_bool) {
            PANE_GAPS.store(v, AtomicOrdering::Relaxed);
        }
        if let Some(v) = val.get("copy_on_select").and_then(serde_json::Value::as_bool) {
            COPY_ON_SELECT.store(v, AtomicOrdering::Relaxed);
        }
        if let Some(v) = val.get("confirm_close").and_then(serde_json::Value::as_bool) {
            CONFIRM_CLOSE.store(v, AtomicOrdering::Relaxed);
        }
        if let Some(v) = val.get("tab_bar_bottom").and_then(serde_json::Value::as_bool) {
            TAB_BAR_BOTTOM.store(v, AtomicOrdering::Relaxed);
        }
        if let Some(v) = val.get("hide_tab_bar_single").and_then(serde_json::Value::as_bool) {
            HIDE_TAB_BAR_SINGLE.store(v, AtomicOrdering::Relaxed);
        }
        if let Some(v) = val.get("tab_bar_right_clock").and_then(serde_json::Value::as_bool) {
            TAB_BAR_RIGHT_CLOCK.store(v, AtomicOrdering::Relaxed);
        }
        if let Some(v) = val.get("forward_bell").and_then(serde_json::Value::as_bool) {
            FORWARD_BELL.store(v, AtomicOrdering::Relaxed);
        }
        if let Some(v) = val.get("sidebar_spaces_rows").and_then(serde_json::Value::as_u64) {
            SPACES_ROWS.store(v as usize, AtomicOrdering::Relaxed);
        }
        if let Some(v) = val.get("workspace_sort_name").and_then(serde_json::Value::as_bool) {
            WORKSPACE_SORT_NAME.store(v, AtomicOrdering::Relaxed);
        }
        if let Some(v) = val.get("agent_sort_priority").and_then(serde_json::Value::as_bool) {
            AGENT_SORT_PRIORITY.store(v, AtomicOrdering::Relaxed);
        }
        if let Some(v) = val.get("onboarding_seen").and_then(serde_json::Value::as_bool) {
            ONBOARDING_SEEN.store(v, AtomicOrdering::Relaxed);
        }
    }
    if let Some(ov_path) = path.parent().map(|p| p.join("tui-theme-overrides.json"))
        && let Ok(bytes) = std::fs::read(ov_path)
        && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes)
        && let Some(name) = val.get("theme").and_then(serde_json::Value::as_str)
    {
        if name.eq_ignore_ascii_case("transparent") {
            TRANSPARENT_BG.store(true, AtomicOrdering::Relaxed);
        } else if let Some(idx) = theme_index_by_name(name) {
            ACTIVE_THEME.store(idx, AtomicOrdering::Relaxed);
        }
    }
}

fn save_tui_state() {
    use std::io::Write as _;
    let Some(path) = tui_state_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let idx = ACTIVE_THEME.load(AtomicOrdering::Relaxed) % THEME_COUNT;
    let color_mode = match COLOR_MODE.load(AtomicOrdering::Relaxed) % 3 {
        1 => "truecolor",
        2 => "256",
        _ => "auto",
    };
    let body = serde_json::json!({
        "theme": idx,
        "themeName": theme_palette_spec(idx).id,
        "transparentBg": TRANSPARENT_BG.load(AtomicOrdering::Relaxed),
        "colorMode": color_mode,
        "sidebar": SIDEBAR_ENABLED.load(AtomicOrdering::Relaxed),
        "sidebar_cols": SIDEBAR_COLS.load(AtomicOrdering::Relaxed),
        "pane_borders": PANE_BORDERS_MODE.load(AtomicOrdering::Relaxed) % 3,
        "status_symbols": STATUS_SYMBOLS.load(AtomicOrdering::Relaxed),
        "pane_statusline": PANE_STATUSLINE.load(AtomicOrdering::Relaxed),
        "system_footer": SYSTEM_FOOTER.load(AtomicOrdering::Relaxed),
        "spaces_collapsed": SPACES_COLLAPSED.load(AtomicOrdering::Relaxed),
        "agents_collapsed": AGENTS_COLLAPSED.load(AtomicOrdering::Relaxed),
        "notify_toast": NOTIFY_TOAST.load(AtomicOrdering::Relaxed),
        "notify_desktop": NOTIFY_DESKTOP.load(AtomicOrdering::Relaxed),
        "notify_sound": NOTIFY_SOUND.load(AtomicOrdering::Relaxed),
        "pane_gaps": PANE_GAPS.load(AtomicOrdering::Relaxed),
        "copy_on_select": COPY_ON_SELECT.load(AtomicOrdering::Relaxed),
        "confirm_close": CONFIRM_CLOSE.load(AtomicOrdering::Relaxed),
        "tab_bar_bottom": TAB_BAR_BOTTOM.load(AtomicOrdering::Relaxed),
        "hide_tab_bar_single": HIDE_TAB_BAR_SINGLE.load(AtomicOrdering::Relaxed),
        "tab_bar_right_clock": TAB_BAR_RIGHT_CLOCK.load(AtomicOrdering::Relaxed),
        "forward_bell": FORWARD_BELL.load(AtomicOrdering::Relaxed),
        "sidebar_spaces_rows": SPACES_ROWS.load(AtomicOrdering::Relaxed),
        "workspace_sort_name": WORKSPACE_SORT_NAME.load(AtomicOrdering::Relaxed),
        "agent_sort_priority": AGENT_SORT_PRIORITY.load(AtomicOrdering::Relaxed),
        "onboarding_seen": ONBOARDING_SEEN.load(AtomicOrdering::Relaxed),
    });
    if let Ok(bytes) = serde_json::to_vec(&body) {
        let tmp = path.with_extension("json.tmp");
        let mut opts = std::fs::OpenOptions::new();
        opts.create(true).write(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        if let Ok(mut f) = opts.open(&tmp)
            && f.write_all(&bytes).is_ok()
        {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

pub fn transparent_bg_enabled() -> bool {
    ensure_tui_state_loaded();
    TRANSPARENT_BG.load(AtomicOrdering::Relaxed)
}

pub fn toggle_transparent_bg() -> bool {
    ensure_tui_state_loaded();
    let next = !TRANSPARENT_BG.load(AtomicOrdering::Relaxed);
    TRANSPARENT_BG.store(next, AtomicOrdering::Relaxed);
    save_tui_state();
    next
}

pub fn color_mode() -> u8 {
    ensure_tui_state_loaded();
    COLOR_MODE.load(AtomicOrdering::Relaxed) % 3
}

pub fn cycle_color_mode() -> &'static str {
    ensure_tui_state_loaded();
    let next = (COLOR_MODE.load(AtomicOrdering::Relaxed) + 1) % 3;
    COLOR_MODE.store(next, AtomicOrdering::Relaxed);
    save_tui_state();
    color_mode_label(next)
}

pub fn color_mode_label(mode: u8) -> &'static str {
    match mode % 3 {
        1 => "truecolor",
        2 => "256",
        _ => "auto",
    }
}

pub fn use_256_color() -> bool {
    if let Ok(v) = std::env::var("SODA_TRUECOLOR") {
        if v == "1" {
            return false;
        }
        if v == "0" {
            return true;
        }
    }
    match color_mode() {
        1 => false,
        2 => true,
        _ => {
            let colorterm = std::env::var("COLORTERM")
                .unwrap_or_default()
                .to_ascii_lowercase();
            let term = std::env::var("TERM")
                .unwrap_or_default()
                .to_ascii_lowercase();
            let term_program = std::env::var("TERM_PROGRAM")
                .unwrap_or_default()
                .to_ascii_lowercase();
            let truecolor = colorterm.contains("truecolor")
                || colorterm.contains("24bit")
                || term.contains("-direct")
                || std::env::var_os("WT_SESSION").is_some()
                || std::env::var_os("KITTY_WINDOW_ID").is_some()
                || matches!(
                    term_program.as_str(),
                    "wezterm" | "iterm.app" | "ghostty" | "vscode" | "alacritty" | "rio"
                );
            !truecolor
        }
    }
}

fn rgb_to_256([r, g, b]: [u8; 3]) -> u8 {
    const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let near = |v: u8| -> usize {
        if v < 48 {
            0
        } else if v < 115 {
            1
        } else {
            ((usize::from(v) - 35) / 40).min(5)
        }
    };
    let (ri, gi, bi) = (near(r), near(g), near(b));
    let cube = 16 + 36 * ri + 6 * gi + bi;
    let avg = (u16::from(r) + u16::from(g) + u16::from(b)) / 3;
    let gray_idx = if avg > 238 {
        23
    } else {
        usize::from(avg.saturating_sub(8) / 10)
    };
    let gv = (8 + gray_idx * 10) as i32;
    let dist = |x: i32, y: i32, z: i32| {
        let (dr, dg, db) = (i32::from(r) - x, i32::from(g) - y, i32::from(b) - z);
        dr * dr + dg * dg + db * db
    };
    if dist(gv, gv, gv) < dist(i32::from(CUBE[ri]), i32::from(CUBE[gi]), i32::from(CUBE[bi])) {
        (232 + gray_idx) as u8
    } else {
        cube as u8
    }
}

pub fn set_theme_by_name(name: &str) -> Option<&'static str> {
    ensure_tui_state_loaded();
    let idx = theme_index_by_name(name)?;
    ACTIVE_THEME.store(idx, AtomicOrdering::Relaxed);
    save_tui_state();
    Some(theme_palette_spec(idx).name)
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn sidebar_enabled() -> bool {
    ensure_tui_state_loaded();
    SIDEBAR_ENABLED.load(AtomicOrdering::Relaxed)
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn toggle_sidebar() -> bool {
    ensure_tui_state_loaded();
    let next = !SIDEBAR_ENABLED.load(AtomicOrdering::Relaxed);
    SIDEBAR_ENABLED.store(next, AtomicOrdering::Relaxed);
    save_tui_state();
    next
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn sidebar_width() -> usize {
    ensure_tui_state_loaded();
    SIDEBAR_COLS.load(AtomicOrdering::Relaxed).clamp(14, 48)
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn set_sidebar_width_preview(cols: usize) {
    ensure_tui_state_loaded();
    SIDEBAR_COLS.store(cols.clamp(14, 48), AtomicOrdering::Relaxed);
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn set_sidebar_width(cols: usize) {
    ensure_tui_state_loaded();
    SIDEBAR_COLS.store(cols.clamp(14, 48), AtomicOrdering::Relaxed);
    save_tui_state();
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn pane_borders_mode() -> u8 {
    ensure_tui_state_loaded();
    PANE_BORDERS_MODE.load(AtomicOrdering::Relaxed) % 3
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn cycle_pane_borders_mode() -> u8 {
    ensure_tui_state_loaded();
    let next = (PANE_BORDERS_MODE.load(AtomicOrdering::Relaxed) + 1) % 3;
    PANE_BORDERS_MODE.store(next, AtomicOrdering::Relaxed);
    save_tui_state();
    next
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn pane_borders_label(mode: u8) -> &'static str {
    match mode % 3 {
        1 => "auto",
        2 => "off",
        _ => "always",
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn status_symbols_enabled() -> bool {
    ensure_tui_state_loaded();
    STATUS_SYMBOLS.load(AtomicOrdering::Relaxed)
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn toggle_status_symbols() -> bool {
    ensure_tui_state_loaded();
    let next = !STATUS_SYMBOLS.load(AtomicOrdering::Relaxed);
    STATUS_SYMBOLS.store(next, AtomicOrdering::Relaxed);
    save_tui_state();
    next
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn pane_statusline_enabled() -> bool {
    ensure_tui_state_loaded();
    PANE_STATUSLINE.load(AtomicOrdering::Relaxed)
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn toggle_pane_statusline() -> bool {
    ensure_tui_state_loaded();
    let next = !PANE_STATUSLINE.load(AtomicOrdering::Relaxed);
    PANE_STATUSLINE.store(next, AtomicOrdering::Relaxed);
    save_tui_state();
    next
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn system_footer_enabled() -> bool {
    ensure_tui_state_loaded();
    SYSTEM_FOOTER.load(AtomicOrdering::Relaxed)
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn toggle_system_footer() -> bool {
    ensure_tui_state_loaded();
    let next = !SYSTEM_FOOTER.load(AtomicOrdering::Relaxed);
    SYSTEM_FOOTER.store(next, AtomicOrdering::Relaxed);
    save_tui_state();
    next
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn spaces_collapsed() -> bool {
    ensure_tui_state_loaded();
    SPACES_COLLAPSED.load(AtomicOrdering::Relaxed)
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn toggle_spaces_collapsed() -> bool {
    ensure_tui_state_loaded();
    let next = !SPACES_COLLAPSED.load(AtomicOrdering::Relaxed);
    SPACES_COLLAPSED.store(next, AtomicOrdering::Relaxed);
    save_tui_state();
    next
}

pub(crate) fn agents_collapsed() -> bool {
    ensure_tui_state_loaded();
    AGENTS_COLLAPSED.load(AtomicOrdering::Relaxed)
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn toggle_agents_collapsed() -> bool {
    ensure_tui_state_loaded();
    let next = !AGENTS_COLLAPSED.load(AtomicOrdering::Relaxed);
    AGENTS_COLLAPSED.store(next, AtomicOrdering::Relaxed);
    save_tui_state();
    next
}

pub fn notify_toast_enabled() -> bool { ensure_tui_state_loaded(); NOTIFY_TOAST.load(AtomicOrdering::Relaxed) }
pub fn toggle_notify_toast() -> bool { ensure_tui_state_loaded(); let n = !NOTIFY_TOAST.load(AtomicOrdering::Relaxed); NOTIFY_TOAST.store(n, AtomicOrdering::Relaxed); save_tui_state(); n }
pub fn notify_desktop_enabled() -> bool { ensure_tui_state_loaded(); NOTIFY_DESKTOP.load(AtomicOrdering::Relaxed) }
pub fn toggle_notify_desktop() -> bool { ensure_tui_state_loaded(); let n = !NOTIFY_DESKTOP.load(AtomicOrdering::Relaxed); NOTIFY_DESKTOP.store(n, AtomicOrdering::Relaxed); save_tui_state(); n }
pub fn notify_sound_enabled() -> bool { ensure_tui_state_loaded(); NOTIFY_SOUND.load(AtomicOrdering::Relaxed) }
pub fn toggle_notify_sound() -> bool { ensure_tui_state_loaded(); let n = !NOTIFY_SOUND.load(AtomicOrdering::Relaxed); NOTIFY_SOUND.store(n, AtomicOrdering::Relaxed); save_tui_state(); n }
pub fn pane_gaps_enabled() -> bool { ensure_tui_state_loaded(); PANE_GAPS.load(AtomicOrdering::Relaxed) }
pub fn toggle_pane_gaps() -> bool { ensure_tui_state_loaded(); let n = !PANE_GAPS.load(AtomicOrdering::Relaxed); PANE_GAPS.store(n, AtomicOrdering::Relaxed); save_tui_state(); n }
pub fn copy_on_select_enabled() -> bool { ensure_tui_state_loaded(); COPY_ON_SELECT.load(AtomicOrdering::Relaxed) }
pub fn toggle_copy_on_select() -> bool { ensure_tui_state_loaded(); let n = !COPY_ON_SELECT.load(AtomicOrdering::Relaxed); COPY_ON_SELECT.store(n, AtomicOrdering::Relaxed); save_tui_state(); n }
pub fn confirm_close_enabled() -> bool { ensure_tui_state_loaded(); CONFIRM_CLOSE.load(AtomicOrdering::Relaxed) }
pub fn toggle_confirm_close() -> bool { ensure_tui_state_loaded(); let n = !CONFIRM_CLOSE.load(AtomicOrdering::Relaxed); CONFIRM_CLOSE.store(n, AtomicOrdering::Relaxed); save_tui_state(); n }
pub fn tab_bar_bottom_enabled() -> bool { ensure_tui_state_loaded(); TAB_BAR_BOTTOM.load(AtomicOrdering::Relaxed) }
pub fn toggle_tab_bar_bottom() -> bool { ensure_tui_state_loaded(); let n = !TAB_BAR_BOTTOM.load(AtomicOrdering::Relaxed); TAB_BAR_BOTTOM.store(n, AtomicOrdering::Relaxed); save_tui_state(); n }
pub fn hide_tab_bar_single_enabled() -> bool { ensure_tui_state_loaded(); HIDE_TAB_BAR_SINGLE.load(AtomicOrdering::Relaxed) }
pub fn toggle_hide_tab_bar_single() -> bool { ensure_tui_state_loaded(); let n = !HIDE_TAB_BAR_SINGLE.load(AtomicOrdering::Relaxed); HIDE_TAB_BAR_SINGLE.store(n, AtomicOrdering::Relaxed); save_tui_state(); n }
pub fn tab_bar_right_clock_enabled() -> bool { ensure_tui_state_loaded(); TAB_BAR_RIGHT_CLOCK.load(AtomicOrdering::Relaxed) }
pub fn toggle_tab_bar_right_clock() -> bool { ensure_tui_state_loaded(); let n = !TAB_BAR_RIGHT_CLOCK.load(AtomicOrdering::Relaxed); TAB_BAR_RIGHT_CLOCK.store(n, AtomicOrdering::Relaxed); save_tui_state(); n }
pub fn forward_bell_enabled() -> bool { ensure_tui_state_loaded(); FORWARD_BELL.load(AtomicOrdering::Relaxed) }
pub fn toggle_forward_bell() -> bool { ensure_tui_state_loaded(); let n = !FORWARD_BELL.load(AtomicOrdering::Relaxed); FORWARD_BELL.store(n, AtomicOrdering::Relaxed); save_tui_state(); n }

/// Auto-scroll Spaces list so `active_idx` stays visible (`fitScroll`).
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn fit_spaces_scroll(active_idx: usize, visible_rows: usize) {
    if visible_rows == 0 {
        return;
    }
    let cur = SPACES_SCROLL.load(AtomicOrdering::Relaxed);
    if active_idx < cur {
        SPACES_SCROLL.store(active_idx, AtomicOrdering::Relaxed);
    } else if active_idx >= cur + visible_rows {
        SPACES_SCROLL.store(active_idx + 1 - visible_rows, AtomicOrdering::Relaxed);
    }
}

/// Paint a clickable top-right floating toast notification box.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn paint_floating_toast(output: &mut String, size: Size, message: &str) {
    use unicode_width::UnicodeWidthStr;
    if size.columns < 24 || size.rows < 4 || message.is_empty() {
        return;
    }
    let pal = current_palette();
    let max_inner = size.columns.saturating_sub(6).min(48);
    let mut clipped = String::new();
    let mut w = 0usize;
    for ch in message.chars().filter(|c| !c.is_control()) {
        let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
        if w + cw > max_inner {
            break;
        }
        clipped.push(ch);
        w += cw;
    }
    let box_w = clipped.width() + 4;
    let col = size.columns.saturating_sub(box_w + 1);
    let row = 1usize;
    position(output, col, row);
    output.push_str(pal.solid_menu_bg);
    output.push_str(pal.accent_fg);
    output.push_str("┌");
    for _ in 0..(box_w - 2) {
        output.push('─');
    }
    output.push('┐');
    position(output, col, row + 1);
    output.push_str("│ ");
    output.push_str(pal.fg);
    output.push_str(&clipped);
    output.push_str(pal.accent_fg);
    output.push_str(" │");
    position(output, col, row + 2);
    output.push_str("└");
    for _ in 0..(box_w - 2) {
        output.push('─');
    }
    output.push_str("┘\x1b[0m");
}

/// Hit-test a mouse click against the top-right floating toast box.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn floating_toast_hit_test(size: Size, x: usize, y: usize, message: &str) -> bool {
    use unicode_width::UnicodeWidthStr;
    if size.columns < 24 || size.rows < 4 || message.is_empty() {
        return false;
    }
    let max_inner = size.columns.saturating_sub(6).min(48);
    let w = message.width().min(max_inner);
    let box_w = w + 4;
    let col = size.columns.saturating_sub(box_w + 1);
    x >= col && x < col + box_w && (1..=3).contains(&y)
}

/// Compute bounded top-left `(col, row, width, height)` for a floating context menu.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn context_menu_rect(
    size: Size,
    anchor_x: usize,
    anchor_y: usize,
    items: &[&str],
) -> (usize, usize, usize, usize) {
    use unicode_width::UnicodeWidthStr;
    let max_item = items.iter().map(|s| s.width()).max().unwrap_or(10);
    let w = (max_item + 4).clamp(16, size.columns.max(4));
    let h = (items.len() + 2).min(size.rows.max(3));
    let x = anchor_x.min(size.columns.saturating_sub(w));
    let y = anchor_y.min(size.rows.saturating_sub(h));
    (x, y, w, h)
}

/// Hit-test a click against a floating context menu; returns item index if inside.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn context_menu_hit_test(
    size: Size,
    anchor_x: usize,
    anchor_y: usize,
    items: &[&str],
    click_x: usize,
    click_y: usize,
) -> Option<usize> {
    let (x, y, w, h) = context_menu_rect(size, anchor_x, anchor_y, items);
    if click_x > x && click_x + 1 < x + w && click_y > y && click_y + 1 < y + h {
        let idx = click_y - y - 1;
        if idx < items.len() {
            return Some(idx);
        }
    }
    None
}

/// Paint a solid floating Unicode-bordered context menu (`TS ContextMenu.ts` style).
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn paint_context_menu(
    output: &mut String,
    size: Size,
    anchor_x: usize,
    anchor_y: usize,
    title: &str,
    items: &[&str],
    selected: usize,
) {
    use unicode_width::UnicodeWidthChar;
    let (x, y, w, h) = context_menu_rect(size, anchor_x, anchor_y, items);
    if w < 6 || h < 3 {
        return;
    }
    let pal = current_palette();
    let inner = w - 2;
    position(output, x, y);
    output.push_str(pal.solid_menu_bg);
    output.push_str(pal.accent_fg);
    output.push('╭');
    let mut used = 0usize;
    if !title.is_empty() && inner >= 4 {
        output.push_str("─ ");
        used += 2;
        for ch in title.chars().filter(|c| !c.is_control()) {
            let Some(cw) = ch.width() else { continue };
            if used + cw + 1 >= inner {
                break;
            }
            output.push(ch);
            used += cw;
        }
        output.push(' ');
        used += 1;
    }
    while used < inner {
        output.push('─');
        used += 1;
    }
    output.push('╮');
    for (idx, item) in items.iter().take(h - 2).enumerate() {
        position(output, x, y + 1 + idx);
        output.push_str(pal.solid_menu_bg);
        output.push_str(pal.accent_fg);
        output.push('│');
        if idx == selected {
            output.push_str(pal.active_bg);
            output.push_str(pal.fg);
            output.push_str("\x1b[1m");
        } else {
            output.push_str(pal.solid_menu_bg);
            output.push_str(pal.fg);
        }
        output.push(' ');
        let mut iw = 1usize;
        for ch in item.chars().filter(|c| !c.is_control()) {
            let Some(cw) = ch.width() else { continue };
            if iw + cw + 1 > inner {
                break;
            }
            output.push(ch);
            iw += cw;
        }
        while iw < inner {
            output.push(' ');
            iw += 1;
        }
        output.push_str("\x1b[22m");
        output.push_str(pal.solid_menu_bg);
        output.push_str(pal.accent_fg);
        output.push('│');
    }
    position(output, x, y + h - 1);
    output.push_str(pal.solid_menu_bg);
    output.push_str(pal.accent_fg);
    output.push('╰');
    for _ in 0..inner {
        output.push('─');
    }
    output.push('╯');
    output.push_str("\x1b[0m");
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn current_spinner_frame() -> usize {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    ((ms / 90) as usize) % WORKING_SPINNER_FRAMES.len()
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) const WORKING_SPINNER_FRAMES: [char; 10] =
    ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AgentDisplayState {
    Blocked,
    Working,
    Done,
    Idle,
    Unknown,
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn agent_state_glyph(state: AgentDisplayState, frame: usize) -> char {
    if !status_symbols_enabled() {
        return '●';
    }
    match state {
        AgentDisplayState::Blocked => '!',
        AgentDisplayState::Working => WORKING_SPINNER_FRAMES[frame % WORKING_SPINNER_FRAMES.len()],
        AgentDisplayState::Done => '✓',
        AgentDisplayState::Idle => '○',
        AgentDisplayState::Unknown => '·',
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn agent_state_color(pal: &TuiPalette, state: AgentDisplayState) -> &'static str {
    match state {
        AgentDisplayState::Blocked => pal.blocked_fg,
        AgentDisplayState::Working => pal.working_fg,
        AgentDisplayState::Done => pal.done_fg,
        AgentDisplayState::Idle => pal.idle_fg,
        AgentDisplayState::Unknown => pal.idle_fg,
    }
}

pub struct TuiPalette {
    pub id: &'static str,
    pub name: &'static str,
    pub bg: &'static str,
    pub menu_bg: &'static str,
    pub solid_bg: &'static str,
    pub solid_menu_bg: &'static str,
    pub active_bg: &'static str,
    pub accent_bg: &'static str,
    pub accent_fg: &'static str,
    pub border_fg: &'static str,
    pub fg: &'static str,
    pub idle_fg: &'static str,
    pub done_fg: &'static str,
    pub blocked_fg: &'static str,
    pub working_fg: &'static str,
    pub pane_bg_rgb: [u8; 3],
    pub pane_fg_rgb: [u8; 3],
}

fn theme_palette_spec(index: u8) -> TuiPalette {
    match index % THEME_COUNT {
        1 => TuiPalette {
            id: "tokyo-night", name: "Tokyo Night",
            bg: "\x1b[48;2;26;27;38m", menu_bg: "\x1b[48;2;36;40;59m",
            solid_bg: "\x1b[48;2;26;27;38m", solid_menu_bg: "\x1b[48;2;36;40;59m",
            active_bg: "\x1b[48;2;65;72;104m", accent_bg: "\x1b[48;2;122;162;247m",
            accent_fg: "\x1b[38;2;122;162;247m", border_fg: "\x1b[38;2;65;72;104m",
            fg: "\x1b[38;2;192;202;245m", idle_fg: "\x1b[38;2;120;134;180m",
            done_fg: "\x1b[38;2;158;206;106m", blocked_fg: "\x1b[38;2;247;118;142m",
            working_fg: "\x1b[38;2;224;175;104m", pane_bg_rgb: [26, 27, 38], pane_fg_rgb: [192, 202, 245],
        },
        2 => TuiPalette {
            id: "catppuccin", name: "Catppuccin Mocha",
            bg: "\x1b[48;2;30;30;46m", menu_bg: "\x1b[48;2;49;50;68m",
            solid_bg: "\x1b[48;2;30;30;46m", solid_menu_bg: "\x1b[48;2;49;50;68m",
            active_bg: "\x1b[48;2;69;71;90m", accent_bg: "\x1b[48;2;137;180;250m",
            accent_fg: "\x1b[38;2;137;180;250m", border_fg: "\x1b[38;2;88;91;112m",
            fg: "\x1b[38;2;205;214;244m", idle_fg: "\x1b[38;2;147;153;178m",
            done_fg: "\x1b[38;2;166;227;161m", blocked_fg: "\x1b[38;2;243;139;168m",
            working_fg: "\x1b[38;2;249;226;175m", pane_bg_rgb: [30, 30, 46], pane_fg_rgb: [205, 214, 244],
        },
        3 => TuiPalette {
            id: "nord", name: "Nord",
            bg: "\x1b[48;2;46;52;64m", menu_bg: "\x1b[48;2;59;66;82m",
            solid_bg: "\x1b[48;2;46;52;64m", solid_menu_bg: "\x1b[48;2;59;66;82m",
            active_bg: "\x1b[48;2;67;76;94m", accent_bg: "\x1b[48;2;136;192;208m",
            accent_fg: "\x1b[38;2;136;192;208m", border_fg: "\x1b[38;2;76;86;106m",
            fg: "\x1b[38;2;236;239;244m", idle_fg: "\x1b[38;2;143;155;179m",
            done_fg: "\x1b[38;2;163;190;140m", blocked_fg: "\x1b[38;2;191;97;106m",
            working_fg: "\x1b[38;2;235;203;139m", pane_bg_rgb: [46, 52, 64], pane_fg_rgb: [236, 239, 244],
        },
        4 => TuiPalette {
            id: "gruvbox", name: "Gruvbox Dark",
            bg: "\x1b[48;2;40;40;40m", menu_bg: "\x1b[48;2;60;56;54m",
            solid_bg: "\x1b[48;2;40;40;40m", solid_menu_bg: "\x1b[48;2;60;56;54m",
            active_bg: "\x1b[48;2;80;73;69m", accent_bg: "\x1b[48;2;215;153;33m",
            accent_fg: "\x1b[38;2;250;189;47m", border_fg: "\x1b[38;2;102;92;84m",
            fg: "\x1b[38;2;235;219;178m", idle_fg: "\x1b[38;2;168;153;132m",
            done_fg: "\x1b[38;2;184;187;38m", blocked_fg: "\x1b[38;2;251;73;52m",
            working_fg: "\x1b[38;2;250;189;47m", pane_bg_rgb: [40, 40, 40], pane_fg_rgb: [235, 219, 178],
        },
        5 => TuiPalette {
            id: "one-dark", name: "One Dark",
            bg: "\x1b[48;2;40;44;52m", menu_bg: "\x1b[48;2;33;37;43m",
            solid_bg: "\x1b[48;2;40;44;52m", solid_menu_bg: "\x1b[48;2;33;37;43m",
            active_bg: "\x1b[48;2;62;68;81m", accent_bg: "\x1b[48;2;97;175;239m",
            accent_fg: "\x1b[38;2;97;175;239m", border_fg: "\x1b[38;2;75;82;99m",
            fg: "\x1b[38;2;171;178;191m", idle_fg: "\x1b[38;2;127;132;142m",
            done_fg: "\x1b[38;2;152;195;121m", blocked_fg: "\x1b[38;2;224;108;117m",
            working_fg: "\x1b[38;2;229;192;123m", pane_bg_rgb: [40, 44, 52], pane_fg_rgb: [171, 178, 191],
        },
        6 => TuiPalette {
            id: "solarized", name: "Solarized Dark",
            bg: "\x1b[48;2;0;43;54m", menu_bg: "\x1b[48;2;7;54;66m",
            solid_bg: "\x1b[48;2;0;43;54m", solid_menu_bg: "\x1b[48;2;7;54;66m",
            active_bg: "\x1b[48;2;17;72;87m", accent_bg: "\x1b[48;2;38;139;210m",
            accent_fg: "\x1b[38;2;38;139;210m", border_fg: "\x1b[38;2;88;110;117m",
            fg: "\x1b[38;2;147;161;161m", idle_fg: "\x1b[38;2;101;123;131m",
            done_fg: "\x1b[38;2;133;153;0m", blocked_fg: "\x1b[38;2;220;50;47m",
            working_fg: "\x1b[38;2;181;137;0m", pane_bg_rgb: [0, 43, 54], pane_fg_rgb: [147, 161, 161],
        },
        7 => TuiPalette {
            id: "kanagawa", name: "Kanagawa",
            bg: "\x1b[48;2;31;31;40m", menu_bg: "\x1b[48;2;42;42;55m",
            solid_bg: "\x1b[48;2;31;31;40m", solid_menu_bg: "\x1b[48;2;42;42;55m",
            active_bg: "\x1b[48;2;54;54;70m", accent_bg: "\x1b[48;2;126;156;216m",
            accent_fg: "\x1b[38;2;126;156;216m", border_fg: "\x1b[38;2;84;84;109m",
            fg: "\x1b[38;2;220;215;186m", idle_fg: "\x1b[38;2;147;138;169m",
            done_fg: "\x1b[38;2;152;187;108m", blocked_fg: "\x1b[38;2;232;36;36m",
            working_fg: "\x1b[38;2;230;195;132m", pane_bg_rgb: [31, 31, 40], pane_fg_rgb: [220, 215, 186],
        },
        8 => TuiPalette {
            id: "rose-pine", name: "Rosé Pine",
            bg: "\x1b[48;2;25;23;36m", menu_bg: "\x1b[48;2;31;29;46m",
            solid_bg: "\x1b[48;2;25;23;36m", solid_menu_bg: "\x1b[48;2;31;29;46m",
            active_bg: "\x1b[48;2;64;61;82m", accent_bg: "\x1b[48;2;196;167;231m",
            accent_fg: "\x1b[38;2;196;167;231m", border_fg: "\x1b[38;2;82;79;103m",
            fg: "\x1b[38;2;224;222;244m", idle_fg: "\x1b[38;2;144;140;170m",
            done_fg: "\x1b[38;2;156;207;216m", blocked_fg: "\x1b[38;2;235;111;146m",
            working_fg: "\x1b[38;2;246;193;119m", pane_bg_rgb: [25, 23, 36], pane_fg_rgb: [224, 222, 244],
        },
        9 => TuiPalette {
            id: "vesper", name: "Vesper",
            bg: "\x1b[48;2;16;16;16m", menu_bg: "\x1b[48;2;28;28;28m",
            solid_bg: "\x1b[48;2;16;16;16m", solid_menu_bg: "\x1b[48;2;28;28;28m",
            active_bg: "\x1b[48;2;52;52;52m", accent_bg: "\x1b[48;2;255;199;153m",
            accent_fg: "\x1b[38;2;255;199;153m", border_fg: "\x1b[38;2;68;68;68m",
            fg: "\x1b[38;2;255;255;255m", idle_fg: "\x1b[38;2;160;160;160m",
            done_fg: "\x1b[38;2;153;255;228m", blocked_fg: "\x1b[38;2;255;128;128m",
            working_fg: "\x1b[38;2;255;199;153m", pane_bg_rgb: [16, 16, 16], pane_fg_rgb: [255, 255, 255],
        },
        10 => TuiPalette {
            id: "catppuccin-latte", name: "Catppuccin Latte",
            bg: "\x1b[48;2;239;241;245m", menu_bg: "\x1b[48;2;230;233;239m",
            solid_bg: "\x1b[48;2;239;241;245m", solid_menu_bg: "\x1b[48;2;230;233;239m",
            active_bg: "\x1b[48;2;204;208;218m", accent_bg: "\x1b[48;2;30;102;245m",
            accent_fg: "\x1b[38;2;30;102;245m", border_fg: "\x1b[38;2;172;176;190m",
            fg: "\x1b[38;2;76;79;105m", idle_fg: "\x1b[38;2;108;111;133m",
            done_fg: "\x1b[38;2;64;160;43m", blocked_fg: "\x1b[38;2;210;15;57m",
            working_fg: "\x1b[38;2;223;142;29m", pane_bg_rgb: [239, 241, 245], pane_fg_rgb: [76, 79, 105],
        },
        11 => TuiPalette {
            id: "tokyo-night-day", name: "Tokyo Night Day",
            bg: "\x1b[48;2;225;226;231m", menu_bg: "\x1b[48;2;213;214;219m",
            solid_bg: "\x1b[48;2;225;226;231m", solid_menu_bg: "\x1b[48;2;213;214;219m",
            active_bg: "\x1b[48;2;180;184;204m", accent_bg: "\x1b[48;2;46;125;233m",
            accent_fg: "\x1b[38;2;46;125;233m", border_fg: "\x1b[38;2;150;153;163m",
            fg: "\x1b[38;2;55;96;191m", idle_fg: "\x1b[38;2;97;114;176m",
            done_fg: "\x1b[38;2;88;117;57m", blocked_fg: "\x1b[38;2;245;42;101m",
            working_fg: "\x1b[38;2;140;108;62m", pane_bg_rgb: [225, 226, 231], pane_fg_rgb: [55, 96, 191],
        },
        12 => TuiPalette {
            id: "gruvbox-light", name: "Gruvbox Light",
            bg: "\x1b[48;2;251;241;199m", menu_bg: "\x1b[48;2;235;219;178m",
            solid_bg: "\x1b[48;2;251;241;199m", solid_menu_bg: "\x1b[48;2;235;219;178m",
            active_bg: "\x1b[48;2;213;196;161m", accent_bg: "\x1b[48;2;181;118;20m",
            accent_fg: "\x1b[38;2;181;118;20m", border_fg: "\x1b[38;2;189;174;147m",
            fg: "\x1b[38;2;60;56;54m", idle_fg: "\x1b[38;2;124;111;100m",
            done_fg: "\x1b[38;2;121;116;14m", blocked_fg: "\x1b[38;2;157;0;6m",
            working_fg: "\x1b[38;2;181;118;20m", pane_bg_rgb: [251, 241, 199], pane_fg_rgb: [60, 56, 54],
        },
        13 => TuiPalette {
            id: "one-light", name: "One Light",
            bg: "\x1b[48;2;250;250;250m", menu_bg: "\x1b[48;2;240;240;241m",
            solid_bg: "\x1b[48;2;250;250;250m", solid_menu_bg: "\x1b[48;2;240;240;241m",
            active_bg: "\x1b[48;2;219;219;220m", accent_bg: "\x1b[48;2;64;120;242m",
            accent_fg: "\x1b[38;2;64;120;242m", border_fg: "\x1b[38;2;160;161;167m",
            fg: "\x1b[38;2;56;58;66m", idle_fg: "\x1b[38;2;105;108;119m",
            done_fg: "\x1b[38;2;80;161;79m", blocked_fg: "\x1b[38;2;228;86;73m",
            working_fg: "\x1b[38;2;193;132;1m", pane_bg_rgb: [250, 250, 250], pane_fg_rgb: [56, 58, 66],
        },
        14 => TuiPalette {
            id: "solarized-light", name: "Solarized Light",
            bg: "\x1b[48;2;253;246;227m", menu_bg: "\x1b[48;2;238;232;213m",
            solid_bg: "\x1b[48;2;253;246;227m", solid_menu_bg: "\x1b[48;2;238;232;213m",
            active_bg: "\x1b[48;2;211;203;183m", accent_bg: "\x1b[48;2;38;139;210m",
            accent_fg: "\x1b[38;2;38;139;210m", border_fg: "\x1b[38;2;147;161;161m",
            fg: "\x1b[38;2;101;123;131m", idle_fg: "\x1b[38;2;131;148;150m",
            done_fg: "\x1b[38;2;133;153;0m", blocked_fg: "\x1b[38;2;220;50;47m",
            working_fg: "\x1b[38;2;181;137;0m", pane_bg_rgb: [253, 246, 227], pane_fg_rgb: [101, 123, 131],
        },
        15 => TuiPalette {
            id: "kanagawa-lotus", name: "Kanagawa Lotus",
            bg: "\x1b[48;2;242;236;188m", menu_bg: "\x1b[48;2;231;219;160m",
            solid_bg: "\x1b[48;2;242;236;188m", solid_menu_bg: "\x1b[48;2;231;219;160m",
            active_bg: "\x1b[48;2;213;206;163m", accent_bg: "\x1b[48;2;77;105;155m",
            accent_fg: "\x1b[38;2;77;105;155m", border_fg: "\x1b[38;2;138;137;128m",
            fg: "\x1b[38;2;84;84;100m", idle_fg: "\x1b[38;2;113;110;97m",
            done_fg: "\x1b[38;2;111;137;78m", blocked_fg: "\x1b[38;2;200;64;83m",
            working_fg: "\x1b[38;2;119;113;63m", pane_bg_rgb: [242, 236, 188], pane_fg_rgb: [84, 84, 100],
        },
        16 => TuiPalette {
            id: "rose-pine-dawn", name: "Rosé Pine Dawn",
            bg: "\x1b[48;2;250;244;237m", menu_bg: "\x1b[48;2;242;233;225m",
            solid_bg: "\x1b[48;2;250;244;237m", solid_menu_bg: "\x1b[48;2;242;233;225m",
            active_bg: "\x1b[48;2;223;218;217m", accent_bg: "\x1b[48;2;144;122;169m",
            accent_fg: "\x1b[38;2;144;122;169m", border_fg: "\x1b[38;2;152;147;165m",
            fg: "\x1b[38;2;87;82;121m", idle_fg: "\x1b[38;2;121;117;147m",
            done_fg: "\x1b[38;2;40;105;131m", blocked_fg: "\x1b[38;2;180;99;122m",
            working_fg: "\x1b[38;2;234;157;52m", pane_bg_rgb: [250, 244, 237], pane_fg_rgb: [87, 82, 121],
        },
        17 => TuiPalette {
            id: "sodashitsu-assistant", name: "Sodashitsu",
            bg: "\x1b[48;2;251;248;240m", menu_bg: "\x1b[48;2;248;245;236m",
            solid_bg: "\x1b[48;2;251;248;240m", solid_menu_bg: "\x1b[48;2;248;245;236m",
            active_bg: "\x1b[48;2;229;220;198m", accent_bg: "\x1b[48;2;201;166;79m",
            accent_fg: "\x1b[38;2;134;98;15m", border_fg: "\x1b[38;2;217;209;189m",
            fg: "\x1b[38;2;23;36;56m", idle_fg: "\x1b[38;2;82;101;122m",
            done_fg: "\x1b[38;2;35;111;67m", blocked_fg: "\x1b[38;2;163;47;56m",
            working_fg: "\x1b[38;2;134;98;15m", pane_bg_rgb: [251, 248, 240], pane_fg_rgb: [23, 36, 56],
        },
        18 => TuiPalette {
            id: "sodashitsu-assistant-dark", name: "Sodashitsu Dark",
            bg: "\x1b[48;2;23;36;56m", menu_bg: "\x1b[48;2;20;33;54m",
            solid_bg: "\x1b[48;2;23;36;56m", solid_menu_bg: "\x1b[48;2;20;33;54m",
            active_bg: "\x1b[48;2;38;60;86m", accent_bg: "\x1b[48;2;201;166;79m",
            accent_fg: "\x1b[38;2;229;190;97m", border_fg: "\x1b[38;2;38;60;86m",
            fg: "\x1b[38;2;237;243;250m", idle_fg: "\x1b[38;2;134;155;180m",
            done_fg: "\x1b[38;2;142;215;166m", blocked_fg: "\x1b[38;2;255;155;155m",
            working_fg: "\x1b[38;2;229;190;97m", pane_bg_rgb: [23, 36, 56], pane_fg_rgb: [237, 243, 250],
        },
        _ => TuiPalette {
            id: "dracula", name: "Dracula",
            bg: "\x1b[48;2;30;31;41m", menu_bg: "\x1b[48;2;40;42;54m",
            solid_bg: "\x1b[48;2;30;31;41m", solid_menu_bg: "\x1b[48;2;40;42;54m",
            active_bg: "\x1b[48;2;68;71;90m", accent_bg: "\x1b[48;2;96;112;161m",
            accent_fg: "\x1b[38;2;96;112;161m", border_fg: "\x1b[38;2;68;71;90m",
            fg: "\x1b[38;2;248;248;242m", idle_fg: "\x1b[38;2;138;154;208m",
            done_fg: "\x1b[38;2;80;250;123m", blocked_fg: "\x1b[38;2;255;110;110m",
            working_fg: "\x1b[38;2;241;250;140m", pane_bg_rgb: [30, 31, 41], pane_fg_rgb: [248, 248, 242],
        },
    }
}

pub fn current_palette() -> TuiPalette {
    ensure_tui_state_loaded();
    let mut pal = theme_palette_spec(ACTIVE_THEME.load(AtomicOrdering::Relaxed));
    if TRANSPARENT_BG.load(AtomicOrdering::Relaxed) {
        pal.bg = "\x1b[49m";
        pal.menu_bg = "\x1b[49m";
    }
    pal
}

pub fn cycle_theme() -> &'static str {
    ensure_tui_state_loaded();
    let next = (ACTIVE_THEME.load(AtomicOrdering::Relaxed) + 1) % THEME_COUNT;
    ACTIVE_THEME.store(next, AtomicOrdering::Relaxed);
    save_tui_state();
    current_palette().name
}

const SODA_BG: &str = "\x1b[48;2;30;31;41m"; // --soda-bg #1e1f29
const SODA_FG: &str = "\x1b[38;2;248;248;242m"; // --soda-fg #f8f8f2
const SODA_ACCENT_BG: &str = "\x1b[48;2;96;112;161m"; // --soda-accent #6070a1
const SODA_ACCENT_FG: &str = "\x1b[38;2;96;112;161m"; // --soda-accent #6070a1
const SODA_BORDER_FG: &str = "\x1b[38;2;68;71;90m"; // --soda-menu-border #44475a
const SODA_ACTIVE_BG: &str = "\x1b[48;2;68;71;90m"; // --soda-menu-active-bg #44475a
const SODA_IDLE_FG: &str = "\x1b[38;2;138;154;208m"; // --soda-state-idle #8a9ad0
const SODA_DONE_FG: &str = "\x1b[38;2;80;250;123m"; // --soda-state-done #50fa7b

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn write_styled_tab_bar(output: &mut String, columns: usize, heading: &str) {
    use unicode_width::UnicodeWidthChar;
    let pal = current_palette();
    output.push_str(pal.bg);
    output.push_str(pal.fg);
    let mut used = 0usize;
    if columns >= 100 && !sidebar_enabled() {
        output.push_str(pal.menu_bg);
        output.push_str(pal.accent_fg);
        output.push_str(" » ");
        output.push_str(pal.bg);
        output.push_str(pal.fg);
        used += 3;
    }
    let badge = " 操舵室 ";
    let badge_w: usize = badge.chars().filter_map(UnicodeWidthChar::width).sum();
    if columns >= badge_w + 6 {
        output.push_str(pal.accent_bg);
        output.push_str(pal.fg);
        output.push_str("\x1b[1m");
        output.push_str(badge);
        output.push_str("\x1b[22m");
        output.push_str(pal.bg);
        output.push(' ');
        used += badge_w + 1;
    }
    let hint = " Ctrl-B ? ヘルプ ";
    let hint_w: usize = hint.chars().filter_map(UnicodeWidthChar::width).sum();
    let reserve_hint = columns > used + hint_w + 16;
    let max_heading = if reserve_hint {
        columns.saturating_sub(used + hint_w)
    } else {
        columns.saturating_sub(used)
    };
    output.push_str(pal.active_bg);
    output.push_str(pal.fg);
    let mut heading_used = 0usize;
    if max_heading > 0 {
        output.push(' ');
        heading_used += 1;
    }
    for ch in heading.chars().filter(|c| !c.is_control()) {
        let Some(w) = ch.width() else { continue };
        if heading_used + w + 1 > max_heading {
            break;
        }
        output.push(ch);
        heading_used += w;
    }
    if heading_used < max_heading {
        output.push(' ');
        heading_used += 1;
    }
    used += heading_used;
    output.push_str(pal.bg);
    if reserve_hint {
        let gap = columns.saturating_sub(used + hint_w);
        for _ in 0..gap {
            output.push(' ');
        }
        output.push_str(pal.idle_fg);
        output.push_str(hint);
    } else {
        output.push_str("\x1b[K");
    }
    output.push_str("\x1b[0m");
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) struct TabBarChrome<'a> {
    pub workspace_label: &'a str,
    pub tabs: &'a [(uuid::Uuid, String)],
    pub active_tab: uuid::Uuid,
    pub zoomed: bool,
    pub mode_badge: Option<&'a str>,
    pub tab_scroll: usize,
    pub status: &'a str,
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) enum TabBarHit {
    Tab(uuid::Uuid),
    AddTab,
    AddView,
    ScrollLeft,
    ScrollRight,
    ExpandSidebar,
    Switch,
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn tab_bar_x_start(columns: usize) -> usize {
    if columns >= 80 && sidebar_enabled() {
        sidebar_width().min(columns.saturating_sub(40)).max(14)
    } else if columns >= 60 && !sidebar_enabled() {
        crate::tab_layout::COLLAPSED_SIDEBAR_WIDTH
    } else {
        0
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn tab_bar_hit(
    columns: usize,
    chrome: &TabBarChrome<'_>,
    x: usize,
) -> Option<TabBarHit> {
    use unicode_width::UnicodeWidthChar;
    let width_of = |s: &str| -> usize { s.chars().filter_map(UnicodeWidthChar::width).sum() };
    if columns < 80 {
        let sw_w = width_of(" switch ");
        let sw_start = columns.saturating_sub(sw_w);
        if x >= sw_start && x < columns {
            return Some(TabBarHit::Switch);
        }
        return None;
    }
    let x_start = tab_bar_x_start(columns);
    if x < x_start {
        return None;
    }
    let local_x = x - x_start;
    let bar_cols = columns.saturating_sub(x_start);
    let mut used = 0usize;
    if let Some(mode) = chrome.mode_badge {
        let badge = format!(" {mode} ");
        let badge_w = width_of(&badge);
        if bar_cols >= badge_w + 6 {
            used += badge_w + 1;
        }
    } else if chrome.zoomed {
        let badge_w = width_of(" ZOOM ");
        if bar_cols >= badge_w + 6 {
            used += badge_w + 1;
        }
    }
    let clock_str = if TAB_BAR_RIGHT_CLOCK.load(AtomicOrdering::Relaxed) {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mins = (secs / 60) % (24 * 60);
        format!(" {:02}:{:02} ", mins / 60, mins % 60)
    } else {
        String::new()
    };
    let right_budget = width_of(&clock_str);
    let mut right_start = bar_cols.saturating_sub(right_budget + 1);
    let add_view_label = "[ ＋作業ビュー ]";
    let add_view_w = width_of(add_view_label);
    if right_start.saturating_sub(used) >= add_view_w + 12 {
        let vx = right_start.saturating_sub(add_view_w + 1);
        if local_x >= vx && local_x < vx + add_view_w {
            return Some(TabBarHit::AddView);
        }
        right_start = vx;
    }
    let first = chrome.tab_scroll.min(chrome.tabs.len().saturating_sub(1));
    if first > 0 {
        if local_x >= used && local_x < used + 2 {
            return Some(TabBarHit::ScrollLeft);
        }
        used += 2;
    }
    let tab_limit = right_start.saturating_sub(5);
    let mut overflow_right = false;
    for (idx, (tab_id, label)) in chrome.tabs.iter().enumerate().skip(first) {
        let num = (idx + 1).to_string();
        let item = if label == &num {
            format!(" {label} ")
        } else {
            format!(" {num}:{label} ")
        };
        let w = width_of(&item);
        if used + w > tab_limit {
            overflow_right = true;
            break;
        }
        if local_x >= used && local_x < used + w {
            return Some(TabBarHit::Tab(*tab_id));
        }
        used += w;
    }
    if overflow_right {
        if local_x >= used && local_x < used + 2 {
            return Some(TabBarHit::ScrollRight);
        }
        used += 2;
    }
    if used + 3 <= right_start && local_x >= used && local_x < used + 3 {
        return Some(TabBarHit::AddTab);
    }
    None
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn write_styled_tab_bar_chrome(output: &mut String, columns: usize, chrome: &TabBarChrome<'_>) {
    use unicode_width::UnicodeWidthChar;
    let width_of = |s: &str| -> usize { s.chars().filter_map(UnicodeWidthChar::width).sum() };
    let pal = current_palette();

    output.push_str(pal.bg);
    output.push_str(pal.fg);
    let mut used = 0usize;

    // Narrow / mobile single-row header below 80 cols (herdr narrowHeader.ts)
    if columns < 80 {
        let active_idx = chrome
            .tabs
            .iter()
            .position(|(id, _)| *id == chrome.active_tab)
            .unwrap_or(0);
        let tab_label = chrome
            .tabs
            .get(active_idx)
            .map(|(_, l)| l.as_str())
            .unwrap_or("tab");
        let ws = if chrome.workspace_label.is_empty() {
            "no workspace"
        } else {
            chrome.workspace_label
        };
        let switch_btn = " switch ";
        let switch_w = width_of(switch_btn);
        let left_budget = columns.saturating_sub(switch_w + 1);
        let summary = if let Some(mode) = chrome.mode_badge {
            format!(" [{mode}] {ws} · {}/{} {tab_label}", active_idx + 1, chrome.tabs.len().max(1))
        } else {
            format!(" {ws} · {}/{} {tab_label}", active_idx + 1, chrome.tabs.len().max(1))
        };
        for ch in summary.chars().filter(|c| !c.is_control()) {
            let Some(w) = ch.width() else { continue };
            if used + w > left_budget {
                break;
            }
            output.push(ch);
            used += w;
        }
        while used < left_budget {
            output.push(' ');
            used += 1;
        }
        if columns > switch_w {
            output.push(' ');
            output.push_str(pal.active_bg);
            output.push_str(pal.fg);
            output.push_str(switch_btn);
            output.push_str(pal.bg);
        }
        output.push_str("\x1b[0m");
        return;
    }

    // Mode badge (`PREFIX` / `NAVIGATE` / `COPY` / `RESIZE`) or `ZOOM`
    if let Some(mode) = chrome.mode_badge {
        let badge = format!(" {mode} ");
        let badge_w = width_of(&badge);
        if columns >= badge_w + 6 {
            output.push_str(pal.accent_bg);
            output.push_str(pal.fg);
            output.push_str("\x1b[1m");
            output.push_str(&badge);
            output.push_str("\x1b[22m");
            output.push_str(pal.bg);
            output.push(' ');
            used += badge_w + 1;
        }
    } else if chrome.zoomed {
        let badge = " ZOOM ";
        let badge_w = width_of(badge);
        if columns >= badge_w + 6 {
            output.push_str(pal.accent_bg);
            output.push_str(pal.fg);
            output.push_str("\x1b[1m");
            output.push_str(badge);
            output.push_str("\x1b[22m");
            output.push_str(pal.bg);
            output.push(' ');
            used += badge_w + 1;
        }
    }

    // Right-side status / hint budget (TS `tabBar.ts`: clean `[ ＋作業ビュー ]` + optional clock)
    let clock_str = if TAB_BAR_RIGHT_CLOCK.load(AtomicOrdering::Relaxed) {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mins = (secs / 60) % (24 * 60);
        format!(" {:02}:{:02} ", mins / 60, mins % 60)
    } else {
        String::new()
    };
    let right_text = clock_str;
    let right_budget = width_of(&right_text);
    let mut right_start = columns.saturating_sub(right_budget + 1);
    let add_view_label = "[ ＋作業ビュー ]";
    let add_view_w = width_of(add_view_label);
    let show_add_view = right_start.saturating_sub(used) >= add_view_w + 12;
    if show_add_view {
        right_start = right_start.saturating_sub(add_view_w + 1);
    }

    let first = chrome.tab_scroll.min(chrome.tabs.len().saturating_sub(1));
    if first > 0 && used + 2 < right_start {
        output.push_str(pal.active_bg);
        output.push_str(pal.fg);
        output.push_str("‹");
        output.push_str(pal.bg);
        output.push(' ');
        used += 2;
    }

    let tab_limit = right_start.saturating_sub(5);
    let mut overflow_right = false;
    // Horizontal tab strip (matching TS `tabBar.ts`)
    for (idx, (tab_id, label)) in chrome.tabs.iter().enumerate().skip(first) {
        let num = (idx + 1).to_string();
        let item = if label == &num {
            format!(" {label} ")
        } else {
            format!(" {num}:{label} ")
        };
        let w = width_of(&item);
        if used + w > tab_limit {
            overflow_right = true;
            break;
        }
        if *tab_id == chrome.active_tab {
            output.push_str(pal.active_bg);
            output.push_str(pal.fg);
            output.push_str("\x1b[1m");
            output.push_str(&item);
            output.push_str("\x1b[22m");
            output.push_str(pal.bg);
        } else {
            output.push_str(pal.idle_fg);
            output.push_str(&item);
        }
        used += w;
    }
    if overflow_right && used + 2 <= right_start {
        output.push_str(pal.active_bg);
        output.push_str(pal.fg);
        output.push_str("›");
        output.push_str(pal.bg);
        output.push(' ');
        used += 2;
    }
    if used + 3 <= right_start {
        output.push_str(pal.idle_fg);
        output.push_str(" ＋");
        used += 3;
    }

    if show_add_view && used < right_start {
        let gap = right_start.saturating_sub(used);
        output.push_str(pal.bg);
        for _ in 0..gap {
            output.push(' ');
        }
        output.push_str(pal.active_bg);
        output.push_str(pal.fg);
        output.push_str(add_view_label);
        output.push_str(pal.bg);
        used = right_start + add_view_w;
    }

    // Right-aligned status
    if right_budget > 0 && columns > used + 2 {
        let avail = columns.saturating_sub(used);
        let mut clipped = String::new();
        let mut cw = 0usize;
        for ch in right_text.chars().filter(|c| !c.is_control()) {
            let Some(w) = ch.width() else { continue };
            if cw + w > avail {
                break;
            }
            clipped.push(ch);
            cw += w;
        }
        let gap = columns.saturating_sub(used + cw);
        output.push_str(pal.bg);
        for _ in 0..gap {
            output.push(' ');
        }
        output.push_str(pal.idle_fg);
        output.push_str(&clipped);
    } else {
        output.push_str(pal.bg);
        output.push_str("\x1b[K");
    }
    output.push_str("\x1b[0m");
}

fn stripped_window_title(raw: &str) -> String {
    // Strip leading Braille spinner (U+2800..U+28FF) and Claude activity glyphs (herdr windowTitle.ts).
    let trimmed = raw.trim_start_matches(|c: char| {
        c.is_whitespace()
            || ('\u{2800}'..='\u{28FF}').contains(&c)
            || matches!(
                c,
                '·' | '✢' | '✳' | '✶' | '✻' | '✽' | '◐' | '◓' | '◑' | '◒'
            )
    });
    let clean: String = trimmed
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    if clean.is_empty() {
        "soda".to_owned()
    } else {
        clean
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
static LAST_WINDOW_TITLE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
#[cfg(any(target_os = "linux", target_os = "windows"))]
static HAS_WAITING_NOTIFICATIONS: AtomicBool = AtomicBool::new(false);

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn write_window_title_if_changed(
    output: &mut String,
    workspace_label: &str,
    has_notifications: bool,
) {
    if workspace_label.is_empty() {
        return;
    }
    let clean = stripped_window_title(workspace_label);
    let title = if has_notifications {
        format!("🔔 Sodashitsu — {clean}")
    } else {
        format!("Sodashitsu — {clean}")
    };
    let mut last = LAST_WINDOW_TITLE.lock().unwrap_or_else(|e| e.into_inner());
    if last.as_deref() != Some(title.as_str()) {
        let _ = write!(output, "\x1b]2;{title}\x07");
        *last = Some(title);
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn clear_and_tab_bar_chrome(
    size: Size,
    chrome: &TabBarChrome<'_>,
    cursor_mode: CursorMode,
    clear_screen: bool,
) -> String {
    let pal = current_palette();
    let mut output = String::new();
    if matches!(cursor_mode, CursorMode::Terminal) {
        output.push_str("\x1b[?25l");
    }
    write_window_title_if_changed(
        &mut output,
        chrome.workspace_label,
        HAS_WAITING_NOTIFICATIONS.load(AtomicOrdering::Relaxed),
    );
    if clear_screen {
        let _ = write!(output, "\x1b[0m{}{}\x1b[2J", pal.bg, pal.fg);
    } else {
        let _ = write!(output, "\x1b[0m{}{}\x1b[H", pal.bg, pal.fg);
    }
    let x_start = tab_bar_x_start(size.columns);
    position(&mut output, x_start, 0);
    write_styled_tab_bar_chrome(&mut output, size.columns.saturating_sub(x_start), chrome);
    output
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn refresh_tab_bar_chrome(size: Size, chrome: &TabBarChrome<'_>) -> String {
    let x_start = tab_bar_x_start(size.columns);
    let mut output = String::from("\x1b7\x1b[0m");
    write_window_title_if_changed(
        &mut output,
        chrome.workspace_label,
        HAS_WAITING_NOTIFICATIONS.load(AtomicOrdering::Relaxed),
    );
    position(&mut output, x_start, 0);
    output.push_str("\x1b[K");
    write_styled_tab_bar_chrome(&mut output, size.columns.saturating_sub(x_start), chrome);
    output.push_str("\x1b8");
    output
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn clear_and_tab_bar(size: Size, heading: &str, cursor_mode: CursorMode) -> String {
    let mut output = String::new();
    if matches!(cursor_mode, CursorMode::Terminal) {
        output.push_str("\x1b[?25l");
    }
    output.push_str("\x1b[0m\x1b[2J");
    position(&mut output, 0, 0);
    write_styled_tab_bar(&mut output, size.columns, heading);
    output
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn refresh_tab_bar(size: Size, heading: &str) -> String {
    let mut output = String::from("\x1b7\x1b[0m\x1b[1;1H\x1b[2K");
    write_styled_tab_bar(&mut output, size.columns, heading);
    output.push_str("\x1b8");
    output
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PaneAgentMeta {
    pub kind: String,
    pub kind_label: String,
    pub name: String,
    pub state_str: String,
    pub session_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaneHeaderButton {
    Menu,
    Info,
    AddView,
    Messages,
    Summary,
    Notes,
    Todos,
    Compact,
    Usage,
    Permissions,
    Fork,
    AgentMore,
    SplitRight,
    SplitDown,
    Zoom,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PaneHeaderButtonHit {
    pub x: usize,
    pub w: usize,
    pub action: PaneHeaderButton,
    pub text: &'static str,
}

/// Compute exact TypeScript `frame.ts:paneButtons()` + `conversation.ts:headerActionsFor()`
/// layout for a pane top border, shared between painting and mouse hit-testing.
pub(crate) fn pane_header_buttons(
    area: Area,
    has_agent: bool,
    zoomed: bool,
    agent_kind: Option<&str>,
    has_session: bool,
) -> Vec<PaneHeaderButtonHit> {
    if area.width < 8 {
        return Vec::new();
    }
    let kind = agent_kind.unwrap_or("");
    let mut extras: Vec<(PaneHeaderButton, &'static str)> = Vec::new();
    if has_agent {
        let is_claude_or_codex = matches!(kind, "claude" | "codex");
        if is_claude_or_codex {
            extras.push((PaneHeaderButton::Messages, "[≡]"));
            extras.push((PaneHeaderButton::Summary, "[Σ]"));
        }
        if !kind.is_empty() {
            extras.push((PaneHeaderButton::Notes, "[✎]"));
        }
        if is_claude_or_codex {
            extras.push((PaneHeaderButton::Todos, "[☑]"));
        }
        if matches!(kind, "claude" | "codex" | "copilot") {
            extras.push((PaneHeaderButton::Compact, "[↘]"));
        }
        if matches!(kind, "claude" | "codex" | "copilot" | "agy") {
            extras.push((PaneHeaderButton::Usage, "[%]"));
            extras.push((PaneHeaderButton::Permissions, "[✓]"));
        }
        if matches!(kind, "claude" | "codex" | "copilot") {
            extras.push((PaneHeaderButton::Fork, "[⑂]"));
        }
    }
    let _ = has_session;
    let room = area.width.saturating_sub(39) / 3;
    let overflow = extras.len() > room;
    let take = if overflow {
        room.saturating_sub(1)
    } else {
        extras.len().min(room)
    };
    let mut actions: Vec<(PaneHeaderButton, &'static str)> = Vec::new();
    if area.width >= 11 {
        actions.push((PaneHeaderButton::Menu, "[⋮]"));
    }
    if has_agent && area.width >= 16 {
        actions.push((PaneHeaderButton::Info, "[i]"));
    }
    if area.width >= 19 {
        actions.push((PaneHeaderButton::AddView, "[+]"));
    }
    actions.extend_from_slice(&extras[..take]);
    if overflow && area.width >= 16 {
        actions.push((PaneHeaderButton::AgentMore, "[⋯]"));
    }
    if area.width >= 25 {
        actions.push((PaneHeaderButton::SplitRight, "[│]"));
        actions.push((PaneHeaderButton::SplitDown, "[─]"));
    }
    actions.push((PaneHeaderButton::Zoom, if zoomed { "[↙]" } else { "[□]" }));
    actions.push((PaneHeaderButton::Close, "[×]"));

    let total_w = actions.len() * 3;
    let mut x = (area.column + area.width).saturating_sub(1 + total_w);
    actions
        .into_iter()
        .map(|(action, text)| {
            let hit = PaneHeaderButtonHit { x, w: 3, action, text };
            x += 3;
            hit
        })
        .collect()
}

/// Paint a TypeScript `frame.ts`-style 4-sided box border and top header bar for a pane
/// (`┌─ ● title ─── [⋮][i][+][≡][Σ][✎][☑][↘][%][✓][⑂][│][─][□][×]─┐`, `│ ... │`, `└────────┘`).
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn pane_frame_heading(
    output: &mut String,
    area: Area,
    heading: &str,
    focused: bool,
    zoomed: bool,
    state: Option<AgentDisplayState>,
    cropped: bool,
    agent_kind: Option<&str>,
    has_session: bool,
) {
    use unicode_width::UnicodeWidthChar;
    if area.width == 0 || area.height == 0 {
        return;
    }
    position(output, area.column, area.row);
    let pal = current_palette();
    let border_fg = if focused {
        pal.accent_fg
    } else {
        pal.border_fg
    };
    let has_agent = state.is_some() || agent_kind.is_some_and(|k| !k.is_empty());
    let btn_hits = pane_header_buttons(area, has_agent, zoomed, agent_kind, has_session);
    let buttons: String = btn_hits.iter().map(|b| b.text).collect();
    let btn_w: usize = btn_hits.len() * 3;
    output.push_str(pal.bg);
    output.push_str(border_fg);
    if focused {
        output.push_str("\x1b[1m");
    }
    if area.width < 6 {
        safe_heading(output, heading, area.width);
        output.push_str("\x1b[0m");
        return;
    }
    output.push_str("┌─ ");
    let mut used = 3usize;
    if let Some(st) = state {
        output.push_str(agent_state_color(&pal, st));
        output.push(agent_state_glyph(st, current_spinner_frame()));
        output.push_str(if focused { pal.fg } else { border_fg });
        output.push(' ');
        used += 2;
    } else if focused {
        output.push_str(pal.done_fg);
        output.push('●');
        output.push_str(pal.fg);
        output.push(' ');
        used += 2;
    } else {
        output.push_str(pal.idle_fg);
        output.push('○');
        output.push_str(border_fg);
        output.push(' ');
        used += 2;
    }
    let tail_reserve = if btn_w > 0 { btn_w + 3 } else { 2 };
    let title_budget = area.width.saturating_sub(used + tail_reserve);
    for ch in heading.chars().filter(|c| !c.is_control()) {
        let Some(w) = ch.width() else { continue };
        if used + w + tail_reserve > area.width || title_budget == 0 {
            break;
        }
        output.push(ch);
        used += w;
    }
    output.push_str(border_fg);
    if used < area.width {
        output.push(' ');
        used += 1;
    }
    let fill_end = area
        .width
        .saturating_sub(if btn_w > 0 { btn_w + 2 } else { 1 });
    while used < fill_end {
        output.push('─');
        used += 1;
    }
    if btn_w > 0 && used + btn_w + 1 <= area.width {
        output.push_str("\x1b[22m");
        output.push_str(pal.menu_bg);
        output.push_str(pal.fg);
        output.push_str(&buttons);
        used += btn_w;
        output.push_str(pal.bg);
        output.push_str(border_fg);
        if focused {
            output.push_str("\x1b[1m");
        }
    }
    while used + 1 < area.width {
        output.push('─');
        used += 1;
    }
    if used < area.width {
        output.push('┐');
    }
    // Paint left, right, and bottom borders when the pane has a full 4-sided frame and borders are not off.
    if area.has_full_frame() && pane_borders_mode() != 2 {
        let right_col = area.column + area.width - 1;
        let bottom_row = area.row + area.height - 1;
        for r in (area.row + 1)..bottom_row {
            position(output, area.column, r);
            output.push('│');
            position(output, right_col, r);
            output.push('│');
        }
        position(output, area.column, bottom_row);
        output.push('└');
        for _ in 1..(area.width - 1) {
            output.push('─');
        }
        output.push(if cropped { '⋯' } else { '┘' });
    }
    output.push_str("\x1b[0m");
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn paint_drop_zone(
    output: &mut String,
    area: crate::tab_layout::Area,
    zone: crate::tab_layout::DropZone,
) {
    let pal = current_palette();
    let edge_w = ((area.width as f64 * 0.30).round() as usize).max(2).min(area.width);
    let edge_h = ((area.height as f64 * 0.30).round() as usize).max(2).min(area.height);
    let rect = match zone {
        crate::tab_layout::DropZone::Left => crate::tab_layout::Area {
            width: edge_w,
            ..area
        },
        crate::tab_layout::DropZone::Right => crate::tab_layout::Area {
            column: area.column + area.width.saturating_sub(edge_w),
            width: edge_w,
            ..area
        },
        crate::tab_layout::DropZone::Up => crate::tab_layout::Area {
            height: edge_h,
            ..area
        },
        crate::tab_layout::DropZone::Down => crate::tab_layout::Area {
            row: area.row + area.height.saturating_sub(edge_h),
            height: edge_h,
            ..area
        },
        crate::tab_layout::DropZone::Center => area,
    };
    if rect.width < 2 || rect.height < 2 {
        return;
    }
    output.push_str(pal.accent_fg);
    output.push_str("\x1b[1m");
    position(output, rect.column, rect.row);
    output.push('┏');
    for _ in 1..(rect.width - 1) {
        output.push('━');
    }
    output.push('┓');
    let bottom = rect.row + rect.height - 1;
    let right = rect.column + rect.width - 1;
    for r in (rect.row + 1)..bottom {
        position(output, rect.column, r);
        output.push('┃');
        position(output, right, r);
        output.push('┃');
    }
    position(output, rect.column, bottom);
    output.push('┗');
    for _ in 1..(rect.width - 1) {
        output.push('━');
    }
    output.push('┛');
    output.push_str("\x1b[0m");
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SidebarHit {
    ScreenTerminal,
    ScreenGraph,
    ScreenMonitor,
    ScreenSchedule,
    NewWorkspace,
    ToggleSpaces,
    ToggleSpacesSort,
    ToggleAgents,
    ToggleAgentsSort,
    Workspace(uuid::Uuid),
    AgentPane(uuid::Uuid),
    Settings,
    Notifications,
    Collapse,
    ResizeBorder,
    AgentsDivider,
    Scrollbar {
        agents: bool,
        row: usize,
        visible: usize,
        total: usize,
    },
}

/// Persisted height (in rows) of the Spaces list section (`0` = auto/natural height,
/// matching TS `prefs.sidebarSpacesRows`).
static SPACES_ROWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(crate) fn set_spaces_rows(rows: usize) {
    SPACES_ROWS.store(rows.max(1), AtomicOrdering::Relaxed);
}

pub(crate) fn set_spaces_rows_persist(rows: usize) {
    SPACES_ROWS.store(rows.max(1), AtomicOrdering::Relaxed);
    save_tui_state();
}

/// Number of header rows used by the expanded sidebar screen switcher:
/// 1 row (` 端末 グラフ 状況 他 ▾` = 22 cols) when `inner_w >= 23`,
/// otherwise 2 rows (Row 0: `端末`/`グラフ`, Row 1: `状況`/`その他 ▾`), matching TS `sidebar.ts:306-310`.
pub(crate) fn switcher_rows(inner_w: usize) -> usize {
    if inner_w >= 23 { 1 } else { 2 }
}

/// Shared hit-test for sidebar screen switcher buttons (`端末`, `グラフ`, `状況`, `他 ▾`/`その他 ▾`)
/// and the collapse toggle (`«`/`»`), used by both main tab view and overlays (`GraphView`, `ToolsPanel`).
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn sidebar_switcher_hit(area: Area, x: usize, y: usize) -> Option<SidebarHit> {
    if area.width == 0 || area.height == 0 {
        return None;
    }
    if x < area.column || x >= area.column + area.width || y < area.row || y >= area.row + area.height {
        return None;
    }
    let inner_w = area.width.saturating_sub(1);
    let rx = x - area.column;
    let ry = y - area.row;
    if rx >= inner_w {
        return None;
    }
    if area.width <= crate::tab_layout::COLLAPSED_SIDEBAR_WIDTH {
        return match ry {
            0 => Some(SidebarHit::ScreenTerminal),
            1 => Some(SidebarHit::ScreenGraph),
            2 => Some(SidebarHit::ScreenMonitor),
            3 => Some(SidebarHit::ScreenSchedule),
            r if r + 1 == area.height => Some(SidebarHit::Collapse),
            _ => None,
        };
    }
    if area.width < 6 {
        return None;
    }
    let sw_rows = switcher_rows(inner_w);
    if sw_rows == 1 {
        if ry == 0 {
            return if rx < 6 {
                Some(SidebarHit::ScreenTerminal)
            } else if rx < 13 {
                Some(SidebarHit::ScreenGraph)
            } else if rx < 18 {
                Some(SidebarHit::ScreenMonitor)
            } else {
                Some(SidebarHit::ScreenSchedule)
            };
        }
    } else {
        let half = inner_w / 2;
        if ry == 0 {
            return if rx < half {
                Some(SidebarHit::ScreenTerminal)
            } else {
                Some(SidebarHit::ScreenGraph)
            };
        }
        if ry == 1 {
            return if rx < half {
                Some(SidebarHit::ScreenMonitor)
            } else {
                Some(SidebarHit::ScreenSchedule)
            };
        }
    }
    if area.height >= 8 && ry == area.height - 1 && rx >= inner_w.saturating_sub(3) {
        return Some(SidebarHit::Collapse);
    }
    None
}

/// Compute the height (in rows) of the Spaces section between its header and the Agents divider.
/// Matches TS `sidebar.ts:563-577`: when Agents are present and neither section is folded,
/// uses `SPACES_ROWS` (or `ws_len + 1` by default) clamped to `1..=body_h-2` so the divider
/// can be freely dragged both UP and DOWN even when `ws_len` is small.
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn spaces_section_height(
    body_end: usize,
    spaces_start: usize,
    ws_len: usize,
    has_agents: bool,
) -> usize {
    if spaces_collapsed() {
        return 0;
    }
    let avail = body_end.saturating_sub(spaces_start);
    if !has_agents {
        return avail;
    }
    if agents_collapsed() {
        return avail.saturating_sub(1);
    }
    let max_h = avail.saturating_sub(2).max(1);
    let pref = SPACES_ROWS.load(AtomicOrdering::Relaxed);
    let desired = if pref == 0 { ws_len + 1 } else { pref };
    desired.clamp(1, max_h)
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn spaces_divider_row(area: Area, ws_len: usize, has_agents: bool) -> usize {
    let body_end = if area.height >= 8 {
        area.height - 2
    } else {
        area.height
    };
    let spaces_start = switcher_rows(area.width.saturating_sub(1)) + 1;
    let spaces_h = spaces_section_height(body_end, spaces_start, ws_len, has_agents);
    (spaces_start + spaces_h).min(body_end)
}

fn scrollbar_glyph(row_in_view: usize, visible: usize, total: usize, scroll: usize) -> Option<char> {
    if total <= visible || visible == 0 {
        return None;
    }
    let thumb_len = ((visible * visible) / total).clamp(1, visible);
    let max_scroll = total - visible;
    let max_top = visible - thumb_len;
    let thumb_top = if max_scroll == 0 {
        0
    } else {
        (scroll.min(max_scroll) * max_top + max_scroll / 2) / max_scroll
    };
    Some(
        if row_in_view >= thumb_top && row_in_view < thumb_top + thumb_len {
            '█'
        } else {
            '░'
        },
    )
}

/// Hit-test a click at screen coordinates `(x, y)` inside the left sidebar (expanded or 3-col collapsed strip).
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn sidebar_hit_test(
    area: Area,
    x: usize,
    y: usize,
    workspaces: &[(uuid::Uuid, String)],
    panes: &[(uuid::Uuid, String)],
    waiting_panes: &[uuid::Uuid],
    agent_states: &std::collections::BTreeMap<uuid::Uuid, AgentDisplayState>,
) -> Option<SidebarHit> {
    if area.width == 0 || area.height == 0 {
        return None;
    }
    if x < area.column || x >= area.column + area.width || y < area.row || y >= area.row + area.height {
        return None;
    }
    let inner_w = area.width.saturating_sub(1);
    let rx = x - area.column;
    let ry = y - area.row;
    if rx >= inner_w {
        return if area.width > crate::tab_layout::COLLAPSED_SIDEBAR_WIDTH {
            Some(SidebarHit::ResizeBorder)
        } else {
            None
        };
    }
    // 3-column collapsed strip (`sidebar.ts:249-304`)
    if area.width <= crate::tab_layout::COLLAPSED_SIDEBAR_WIDTH {
        if ry == 0 {
            return Some(SidebarHit::ScreenTerminal);
        }
        if ry == 1 {
            return Some(SidebarHit::ScreenGraph);
        }
        if ry == 2 {
            return Some(SidebarHit::ScreenMonitor);
        }
        if ry == 3 {
            return Some(SidebarHit::ScreenSchedule);
        }
        if ry + 1 == area.height {
            return Some(SidebarHit::Collapse);
        }
        if area.height >= 7 && ry + 2 == area.height {
            return Some(SidebarHit::Notifications);
        }
        if area.height >= 7 && ry + 3 == area.height {
            return Some(SidebarHit::Settings);
        }
        if area.height >= 7 && ry + 4 == area.height {
            return Some(SidebarHit::NewWorkspace);
        }
        let body_start = 4usize;
        let body_end = area.height.saturating_sub(if area.height >= 7 { 4 } else { 1 });
        if ry >= body_start && ry < body_end {
            let slot = ry - body_start;
            if let Some((ws_id, _)) = workspaces.get(slot) {
                return Some(SidebarHit::Workspace(*ws_id));
            }
            if let Some((pane_id, _)) = panes.get(slot.saturating_sub(workspaces.len())) {
                return Some(SidebarHit::AgentPane(*pane_id));
            }
        }
        return None;
    }
    if area.width < 6 {
        return None;
    }
    // Screen switcher (1 row if inner_w >= 26, else 2 rows) and collapse button
    if let Some(hit) = sidebar_switcher_hit(area, x, y) {
        return Some(hit);
    }
    let sw_rows = switcher_rows(inner_w);
    // Footer controls on last 2 rows when tall enough (`area.height >= 8`), matching TS `sidebar.ts:311-320`
    if area.height >= 8 {
        if ry == area.height - 1 {
            return None;
        }
        if ry == area.height - 2 {
            return if inner_w >= 16 {
                if rx < 8 {
                    Some(SidebarHit::NewWorkspace)
                } else if rx < inner_w.saturating_sub(5) {
                    Some(SidebarHit::Settings)
                } else {
                    Some(SidebarHit::Notifications)
                }
            } else if rx < 4 {
                Some(SidebarHit::NewWorkspace)
            } else if rx < inner_w.saturating_sub(2) {
                Some(SidebarHit::Settings)
            } else {
                Some(SidebarHit::Notifications)
            };
        }
    }
    // Spaces header row: ` ▾ Spaces` + sort label (TS `sidebar.ts:624-649`)
    if ry == sw_rows {
        return if !spaces_collapsed() && inner_w >= 18 && rx >= inner_w.saturating_sub(10) {
            Some(SidebarHit::ToggleSpacesSort)
        } else {
            Some(SidebarHit::ToggleSpaces)
        };
    }
    let body_end = if area.height >= 8 {
        area.height - 2
    } else {
        area.height
    };
    if ry >= body_end {
        return None;
    }
    let ordered_ws = ordered_workspaces(workspaces);
    let spaces_start = sw_rows + 1;
    let spaces_h = spaces_section_height(body_end, spaces_start, ordered_ws.len(), !panes.is_empty());
    let spaces_end = (spaces_start + spaces_h).min(body_end);
    let spaces_scroll = SPACES_SCROLL
        .load(AtomicOrdering::Relaxed)
        .min(ordered_ws.len().saturating_sub(spaces_h));
    if ry >= spaces_start && ry < spaces_end {
        let row_in_view = ry - spaces_start;
        if ordered_ws.len() > spaces_h && rx + 1 == inner_w {
            return Some(SidebarHit::Scrollbar {
                agents: false,
                row: row_in_view,
                visible: spaces_h,
                total: ordered_ws.len(),
            });
        }
        return ordered_ws
            .get(spaces_scroll + row_in_view)
            .map(|(id, _)| SidebarHit::Workspace(*id));
    }
    // Combined divider + Agents header row (TS `sidebar.ts:734-761`: drag resizes spaces height,
    // click without drag toggles agents collapse, right sort label toggles sort).
    let agents_header = spaces_end;
    let agents_start = agents_header + 1;
    if !panes.is_empty() && ry == agents_header && ry < body_end {
        return if inner_w >= 20 && rx >= inner_w.saturating_sub(11) {
            Some(SidebarHit::ToggleAgentsSort)
        } else {
            Some(SidebarHit::AgentsDivider)
        };
    }
    let ordered_ag = ordered_panes(panes, waiting_panes, agent_states);
    let agents_visible = body_end.saturating_sub(agents_start);
    let agents_scroll = AGENTS_SCROLL
        .load(AtomicOrdering::Relaxed)
        .min(ordered_ag.len().saturating_sub(agents_visible));
    if !ordered_ag.is_empty() && !agents_collapsed() && ry >= agents_start && ry < body_end {
        let row_in_view = ry - agents_start;
        if ordered_ag.len() > agents_visible && rx + 1 == inner_w {
            return Some(SidebarHit::Scrollbar {
                agents: true,
                row: row_in_view,
                visible: agents_visible,
                total: ordered_ag.len(),
            });
        }
        return ordered_ag
            .get(agents_scroll + row_in_view)
            .map(|(id, _)| SidebarHit::AgentPane(*id));
    }
    None
}

/// Paint TypeScript `sidebar.ts`-style left sidebar (both 3-col collapsed strip and expanded view):
/// - Collapsed (width <= 3): `▣` `◇` `%` `▾` + state glyphs + `＋` `⋯` `🔔` `»`
/// - Expanded: Row 0 switcher, `▾ Spaces` + `＋`, `▾ Agents`, footer `＋新規 ⋯設定 🔔N`, bottom `«`
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn paint_sidebar(
    output: &mut String,
    area: Area,
    workspaces: &[(uuid::Uuid, String)],
    active_workspace: uuid::Uuid,
    panes: &[(uuid::Uuid, String)],
    active_pane: Option<uuid::Uuid>,
    waiting_panes: &[uuid::Uuid],
    agent_states: &std::collections::BTreeMap<uuid::Uuid, AgentDisplayState>,
    workspace_states: &std::collections::BTreeMap<uuid::Uuid, AgentDisplayState>,
) {
    let notification_count = waiting_panes.len();
    let has_notifications = notification_count > 0;
    HAS_WAITING_NOTIFICATIONS.store(has_notifications, AtomicOrdering::Relaxed);
    if let Some((_, ws_label)) = workspaces.iter().find(|(id, _)| *id == active_workspace) {
        write_window_title_if_changed(output, ws_label, has_notifications);
    }
    use unicode_width::UnicodeWidthChar;
    if area.width == 0 || area.height == 0 {
        return;
    }
    let pal = current_palette();
    let inner_w = area.width.saturating_sub(1);

    // 3-column collapsed strip (`sidebar.ts:249-304`)
    if area.width <= crate::tab_layout::COLLAPSED_SIDEBAR_WIDTH {
        let cur_screen = active_screen();
        let body_slots = area.height.saturating_sub(if area.height >= 7 { 8 } else { 5 });
        let spaces_slots = workspaces.len().min(body_slots.div_ceil(2));
        for r in 0..area.height {
            position(output, area.column, area.row + r);
            let (bg, fg, ch) = if r == 0 {
                (if cur_screen == 0 { pal.active_bg } else { pal.menu_bg }, pal.fg, '▣')
            } else if r == 1 {
                (if cur_screen == 1 { pal.active_bg } else { pal.menu_bg }, pal.fg, '◇')
            } else if r == 2 {
                (if cur_screen == 2 { pal.active_bg } else { pal.menu_bg }, pal.fg, '%')
            } else if r == 3 {
                (if cur_screen == 3 { pal.active_bg } else { pal.menu_bg }, pal.fg, '▾')
            } else if r + 1 == area.height {
                (pal.active_bg, pal.fg, '»')
            } else if area.height >= 7 && r + 2 == area.height {
                (
                    pal.menu_bg,
                    if notification_count > 0 { pal.accent_fg } else { pal.fg },
                    '!',
                )
            } else if area.height >= 7 && r + 3 == area.height {
                (pal.menu_bg, pal.fg, '⋯')
            } else if area.height >= 7 && r + 4 == area.height {
                (pal.menu_bg, pal.fg, '+')
            } else {
                let slot = r.saturating_sub(4);
                if slot < spaces_slots && let Some((ws_id, _)) = workspaces.get(slot) {
                    let bg = if *ws_id == active_workspace { pal.active_bg } else { pal.menu_bg };
                    if let Some(&st) = workspace_states.get(ws_id) {
                        (bg, agent_state_color(&pal, st), agent_state_glyph(st, current_spinner_frame()))
                    } else if *ws_id == active_workspace {
                        (bg, pal.done_fg, '●')
                    } else {
                        (bg, pal.idle_fg, '○')
                    }
                } else if let Some((pane_id, _)) = panes.get(slot.saturating_sub(spaces_slots)) {
                    let state =
                        resolve_pane_display_state(*pane_id, waiting_panes, agent_states);
                    let bg = if active_pane == Some(*pane_id) {
                        pal.active_bg
                    } else {
                        pal.menu_bg
                    };
                    (
                        bg,
                        agent_state_color(&pal, state),
                        agent_state_glyph(state, current_spinner_frame()),
                    )
                } else {
                    (pal.menu_bg, pal.idle_fg, ' ')
                }
            };
            output.push_str(bg);
            output.push_str(fg);
            if inner_w >= 2 {
                output.push(' ');
                output.push(ch);
                for _ in 2..inner_w {
                    output.push(' ');
                }
            } else if inner_w == 1 {
                output.push(ch);
            }
            output.push_str(pal.menu_bg);
            output.push_str(pal.border_fg);
            output.push('│');
            output.push_str("\x1b[0m");
        }
        return;
    }

    if area.width < 6 {
        return;
    }
    let body_end = if area.height >= 8 {
        area.height - 2
    } else {
        area.height
    };
    let spaces_folded = spaces_collapsed();
    let agents_folded = agents_collapsed();

    let write_padded = |out: &mut String, text: &str, max_w: usize| {
        let mut used = 0usize;
        for ch in text.chars().filter(|c| !c.is_control()) {
            let Some(w) = ch.width() else { continue };
            if used + w > max_w {
                break;
            }
            out.push(ch);
            used += w;
        }
        while used < max_w {
            out.push(' ');
            used += 1;
        }
    };

    let sw_rows = switcher_rows(inner_w);
    let spaces_header = sw_rows;
    let spaces_start = sw_rows + 1;

    for r in 0..area.height {
        position(output, area.column, area.row + r);
        if r < sw_rows {
            // Top screen switcher matching TS `sidebar.ts:306-310`:
            // 1 row (` 端末 グラフ 状況 他 ▾` / `その他 ▾`) when inner_w >= 23,
            // 2 rows (`端末`/`グラフ`, `状況`/`その他 ▾`) when inner_w < 23.
            output.push_str(pal.menu_bg);
            output.push_str(pal.fg);
            let cur = active_screen();
            if sw_rows == 1 {
                let other_lbl = if inner_w < 26 { "他 ▾" } else { "その他 ▾" };
                let items: [(usize, &str, bool); 4] = [
                    (1, "端末", cur == 0),
                    (6, "グラフ", cur == 1),
                    (13, "状況", cur == 2),
                    (18, other_lbl, cur == 3),
                ];
                let mut col = 0usize;
                for (start_x, label, is_cur) in items {
                    while col < start_x && col < inner_w {
                        output.push(' ');
                        col += 1;
                    }
                    if col >= inner_w {
                        break;
                    }
                    if is_cur {
                        output.push_str(pal.active_bg);
                    }
                    for ch in label.chars() {
                        let Some(w) = ch.width() else { continue };
                        if col + w > inner_w {
                            break;
                        }
                        output.push(ch);
                        col += w;
                    }
                    if is_cur {
                        output.push_str(pal.menu_bg);
                    }
                }
                while col < inner_w {
                    output.push(' ');
                    col += 1;
                }
            } else {
                let half = inner_w / 2;
                let right_w = inner_w.saturating_sub(half);
                let (left_seg, left_cur, right_seg, right_cur) = if r == 0 {
                    (" 端末", cur == 0, " グラフ", cur == 1)
                } else {
                    (" 状況", cur == 2, if right_w < 9 { " 他 ▾" } else { " その他 ▾" }, cur == 3)
                };
                if left_cur {
                    output.push_str(pal.active_bg);
                }
                write_padded(output, left_seg, half);
                if left_cur {
                    output.push_str(pal.menu_bg);
                }
                if right_cur {
                    output.push_str(pal.active_bg);
                }
                write_padded(output, right_seg, right_w);
                if right_cur {
                    output.push_str(pal.menu_bg);
                }
            }
        } else if area.height >= 8 && r == area.height - 2 {
            // Footer controls matching TS `sidebar.ts:311-320`: ` ＋新規 ⋯   暗 🔔 0`
            output.push_str(pal.menu_bg);
            output.push_str(pal.fg);
            let mode_glyph = if is_light_theme() { "明" } else { "暗" };
            let bell = if inner_w >= 20 {
                format!("{mode_glyph} 🔔 {notification_count}")
            } else if inner_w >= 16 {
                format!("🔔{notification_count}")
            } else {
                "🔔".into()
            };
            let bell_w: usize = bell.chars().filter_map(UnicodeWidthChar::width).sum();
            let left = if inner_w >= 16 {
                " ＋新規  ⋯"
            } else {
                " ＋ ⋯"
            };
            let left_budget = inner_w.saturating_sub(bell_w + 1);
            let mut used = 0usize;
            for ch in left.chars() {
                let Some(w) = ch.width() else { continue };
                if used + w > left_budget {
                    break;
                }
                output.push(ch);
                used += w;
            }
            let gap = inner_w.saturating_sub(used + bell_w + 1);
            for _ in 0..gap {
                output.push(' ');
                used += 1;
            }
            if used + bell_w <= inner_w {
                if notification_count > 0 {
                    output.push_str(pal.accent_fg);
                }
                output.push_str(&bell);
                output.push_str(pal.fg);
                used += bell_w;
            }
            while used < inner_w {
                output.push(' ');
                used += 1;
            }
        } else if area.height >= 8 && r == area.height - 1 {
            // Bottom row: right-aligned `«` collapse button (`sidebar.ts:693-698`)
            output.push_str(pal.menu_bg);
            output.push_str(pal.fg);
            let pad = inner_w.saturating_sub(2);
            for _ in 0..pad {
                output.push(' ');
            }
            if inner_w >= 2 {
                output.push_str(pal.active_bg);
                output.push('«');
                output.push_str(pal.menu_bg);
                output.push(' ');
            } else {
                for _ in 0..inner_w {
                    output.push(' ');
                }
            }
        } else if r == spaces_header {
            // Spaces header matching TS `sidebar.ts:624-649`: dim ` ▾ Spaces` + right-aligned underline sort label
            output.push_str(pal.menu_bg);
            output.push_str(pal.fg);
            output.push_str("\x1b[2m");
            let arrow = if spaces_folded { "▸" } else { "▾" };
            let title = if spaces_folded {
                format!(" {arrow} Spaces {}", workspaces.len())
            } else {
                format!(" {arrow} Spaces")
            };
            let sort_lbl = if workspace_sort_name() {
                "名前順"
            } else {
                "開いた順"
            };
            let sort_w: usize = sort_lbl.chars().filter_map(UnicodeWidthChar::width).sum();
            if !spaces_folded && inner_w >= 18 {
                let title_budget = inner_w.saturating_sub(sort_w + 2);
                write_padded(output, &title, title_budget);
                output.push_str("\x1b[22m\x1b[4m");
                output.push_str(pal.fg);
                output.push_str(sort_lbl);
                output.push_str("\x1b[24m  ");
            } else {
                write_padded(output, &title, inner_w);
                output.push_str("\x1b[22m");
            }
        } else {
            let ordered_ws = ordered_workspaces(workspaces);
            let ordered_ag = ordered_panes(panes, waiting_panes, agent_states);
            let spaces_h =
                spaces_section_height(body_end, spaces_start, ordered_ws.len(), !ordered_ag.is_empty());
            let spaces_end = (spaces_start + spaces_h).min(body_end);
            let spaces_scroll = SPACES_SCROLL
                .load(AtomicOrdering::Relaxed)
                .min(ordered_ws.len().saturating_sub(spaces_h));
            let agents_header = spaces_end;
            let agents_start = agents_header + 1;
            let agents_visible = body_end.saturating_sub(agents_start);
            let agents_scroll = AGENTS_SCROLL
                .load(AtomicOrdering::Relaxed)
                .min(ordered_ag.len().saturating_sub(agents_visible));
            if r >= spaces_start && r < spaces_end {
                let row_in_view = r - spaces_start;
                let idx = spaces_scroll + row_in_view;
                let sb_char = scrollbar_glyph(row_in_view, spaces_h, ordered_ws.len(), spaces_scroll);
                let row_w = if sb_char.is_some() {
                    inner_w.saturating_sub(1)
                } else {
                    inner_w
                };
                if let Some((id, label)) = ordered_ws.get(idx) {
                    let active = *id == active_workspace;
                    let bg = if active { pal.active_bg } else { pal.menu_bg };
                    output.push_str(bg);
                    let ws_state = workspace_states.get(id).copied();
                    if let Some(st) = ws_state {
                        let glyph = agent_state_glyph(st, current_spinner_frame());
                        let glyph_fg = agent_state_color(&pal, st);
                        output.push_str("  ");
                        output.push_str(glyph_fg);
                        output.push(glyph);
                        output.push(' ');
                        output.push_str(pal.fg);
                        write_padded(output, label, row_w.saturating_sub(4));
                    } else {
                        output.push_str(pal.fg);
                        let prefix = if label.contains('(') {
                            if idx + 1 == ordered_ws.len() {
                                "└ ⎇"
                            } else {
                                "├ ⎇"
                            }
                        } else {
                            " "
                        };
                        let text = format!("  {prefix} {label}");
                        write_padded(output, &text, row_w);
                    }
                } else {
                    output.push_str(pal.menu_bg);
                    for _ in 0..row_w {
                        output.push(' ');
                    }
                }
                if let Some(ch) = sb_char {
                    output.push_str(pal.menu_bg);
                    output.push_str(if ch == '█' { pal.accent_fg } else { pal.border_fg });
                    output.push(ch);
                }
            } else if !ordered_ag.is_empty() && r == agents_header && r < body_end {
                // Combined divider + Agents header row matching TS `sidebar.ts:665-688`:
                // `─ ▾ Agents ──── グループ順 ` (dim fg title, full ─ border rule, underline sort)
                output.push_str(pal.menu_bg);
                output.push_str(pal.border_fg);
                output.push('─');
                output.push_str(pal.fg);
                output.push_str("\x1b[2m");
                let arrow = if agents_folded { "▸" } else { "▾" };
                let title = if agents_folded {
                    if !waiting_panes.is_empty() {
                        format!(" {arrow} Agents {} ! ", ordered_ag.len())
                    } else {
                        format!(" {arrow} Agents {} ", ordered_ag.len())
                    }
                } else {
                    format!(" {arrow} Agents ")
                };
                let sort_lbl = if agent_sort_priority() {
                    "優先度順"
                } else {
                    "グループ順"
                };
                let sort_w: usize = sort_lbl.chars().filter_map(UnicodeWidthChar::width).sum();
                let mut used = 1usize;
                for ch in title.chars() {
                    let Some(w) = ch.width() else { continue };
                    if used + w > inner_w {
                        break;
                    }
                    output.push(ch);
                    used += w;
                }
                output.push_str("\x1b[22m");
                if !agents_folded && inner_w >= 20 && used + sort_w + 1 <= inner_w {
                    let rule_len = inner_w.saturating_sub(used + sort_w + 1);
                    output.push_str(pal.border_fg);
                    for _ in 0..rule_len {
                        output.push('─');
                    }
                    output.push_str("\x1b[4m");
                    output.push_str(pal.fg);
                    output.push_str(sort_lbl);
                    output.push_str("\x1b[24m");
                    output.push_str(pal.border_fg);
                    output.push('─');
                } else {
                    output.push_str(pal.border_fg);
                    for _ in used..inner_w {
                        output.push('─');
                    }
                }
            } else if !ordered_ag.is_empty() && !agents_folded && r >= agents_start && r < body_end {
                let row_in_view = r - agents_start;
                let sb_char = scrollbar_glyph(
                    row_in_view,
                    agents_visible,
                    ordered_ag.len(),
                    agents_scroll,
                );
                let row_w = if sb_char.is_some() {
                    inner_w.saturating_sub(1)
                } else {
                    inner_w
                };
                if let Some((pane_id, label)) = ordered_ag.get(agents_scroll + row_in_view) {
                    let active = active_pane == Some(*pane_id);
                    let state =
                        resolve_pane_display_state(*pane_id, waiting_panes, agent_states);
                    let bg = if active { pal.active_bg } else { pal.menu_bg };
                    let glyph = agent_state_glyph(state, current_spinner_frame());
                    let glyph_fg = agent_state_color(&pal, state);
                    output.push_str(bg);
                    output.push_str("  ");
                    output.push_str(glyph_fg);
                    output.push(glyph);
                    output.push(' ');
                    if active {
                        output.push_str(pal.fg);
                        output.push_str("\x1b[1m");
                    } else {
                        output.push_str(pal.idle_fg);
                    }
                    write_padded(output, label, row_w.saturating_sub(4));
                    output.push_str("\x1b[22m");
                } else {
                    output.push_str(pal.menu_bg);
                    for _ in 0..row_w {
                        output.push(' ');
                    }
                }
                if let Some(ch) = sb_char {
                    output.push_str(pal.menu_bg);
                    output.push_str(if ch == '█' { pal.accent_fg } else { pal.border_fg });
                    output.push(ch);
                }
            } else {
                output.push_str(pal.menu_bg);
                for _ in 0..inner_w {
                    output.push(' ');
                }
            }
        }
        output.push_str(pal.menu_bg);
        output.push_str(pal.border_fg);
        output.push('│');
        output.push_str("\x1b[0m");
    }
}

/// Paint vertical split border dividers only for tiny panes that cannot render full 4-sided frames.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn paint_pane_dividers(
    output: &mut String,
    boxes: &[crate::tab_layout::PaneBox],
    active: Option<uuid::Uuid>,
) {
    if boxes.len() <= 1 {
        return;
    }
    let pal = current_palette();
    let max_col = boxes
        .iter()
        .map(|b| b.area.column + b.area.width)
        .max()
        .unwrap_or(0);
    for entry in boxes {
        if entry.area.has_full_frame() {
            continue;
        }
        let right_edge = entry.area.column + entry.area.width;
        if right_edge < max_col && entry.area.width >= 4 {
            let fg = if active == Some(entry.pane) {
                pal.accent_fg
            } else {
                pal.border_fg
            };
            output.push_str(pal.bg);
            output.push_str(fg);
            for r in 1..entry.area.height {
                position(output, right_edge.saturating_sub(1), entry.area.row + r);
                output.push('│');
            }
            output.push_str("\x1b[0m");
        }
    }
}

/// Paint TypeScript `PaneStatuslines`-style per-pane bottom session statusline
/// (`⋮  <name> · <engine> · <state> · <session> ... ↕`).
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn paint_pane_statusline(
    output: &mut String,
    area: Area,
    heading: &str,
    focused: bool,
    state: Option<AgentDisplayState>,
    agent_meta: Option<&PaneAgentMeta>,
    enabled: bool,
) {
    use unicode_width::UnicodeWidthChar;
    let Some(row) = area.statusline_row(enabled) else {
        return;
    };
    let inner = area.pane_body();
    if inner.width < 8 {
        return;
    }
    let pal = current_palette();
    position(output, inner.column, row);
    output.push_str(pal.bg);
    output.push_str(pal.fg);
    output.push('⋮');
    output.push(' ');
    let mut used = 2usize;
    let max_body = inner.width.saturating_sub(1); // reserve 1 col for right `↕`

    let mut segments: Vec<(String, &str)> = Vec::new();
    if let Some(meta) = agent_meta {
        let name = if !meta.name.trim().is_empty() {
            meta.name.clone()
        } else if !heading.trim().is_empty() {
            heading.to_owned()
        } else {
            meta.kind_label.clone()
        };
        if !name.is_empty() {
            segments.push((name, pal.working_fg));
        }
        if !meta.kind.is_empty() {
            segments.push((meta.kind.clone(), pal.working_fg));
        }
        let st_text = match state {
            Some(AgentDisplayState::Working) => ("working", pal.working_fg),
            Some(AgentDisplayState::Blocked) => ("blocked", pal.blocked_fg),
            Some(AgentDisplayState::Done) => ("done", pal.done_fg),
            Some(AgentDisplayState::Idle) => ("idle", pal.done_fg),
            Some(AgentDisplayState::Unknown) => ("unknown", pal.idle_fg),
            None => (
                if meta.state_str.is_empty() {
                    "idle"
                } else {
                    meta.state_str.as_str()
                },
                pal.done_fg,
            ),
        };
        segments.push((st_text.0.to_owned(), st_text.1));
        if let Some(sid) = meta.session_id.as_deref().filter(|s| !s.is_empty()) {
            let short = if sid.len() > 12 { &sid[..12] } else { sid };
            segments.push((short.to_owned(), pal.idle_fg));
        }
    } else if let Some(st) = state {
        if !heading.trim().is_empty() {
            segments.push((heading.to_owned(), pal.working_fg));
        }
        let (st_text, st_fg) = match st {
            AgentDisplayState::Working => ("working", pal.working_fg),
            AgentDisplayState::Blocked => ("blocked", pal.blocked_fg),
            AgentDisplayState::Done => ("done", pal.done_fg),
            AgentDisplayState::Idle => ("idle", pal.done_fg),
            AgentDisplayState::Unknown => ("unknown", pal.idle_fg),
        };
        segments.push((st_text.to_owned(), st_fg));
    } else {
        let state_ch = if focused { '●' } else { '○' };
        segments.push((format!("{state_ch} {heading}"), if focused { pal.fg } else { pal.idle_fg }));
    }

    for (idx, (text, color)) in segments.iter().enumerate() {
        if idx > 0 {
            if used + 3 > max_body {
                break;
            }
            output.push_str(pal.idle_fg);
            output.push_str(" · ");
            used += 3;
        }
        output.push_str(color);
        for ch in text.chars().filter(|c| !c.is_control()) {
            let Some(w) = ch.width() else { continue };
            if used + w > max_body {
                break;
            }
            output.push(ch);
            used += w;
        }
    }
    output.push_str(pal.bg);
    while used < max_body {
        output.push(' ');
        used += 1;
    }
    output.push_str(pal.fg);
    output.push('↕');
    output.push_str("\x1b[0m");
}

/// Paint TypeScript `systemFooter`-style bottom bar (clickable `⋮`, CPU load, RAM, theme, key hints).
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn paint_system_footer(
    output: &mut String,
    size: Size,
    footer_row: usize,
    panes: usize,
) {
    use unicode_width::UnicodeWidthChar;
    let pal = current_palette();
    position(output, 0, footer_row);
    let load = std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|s| s.split_whitespace().next().map(str::to_owned))
        .unwrap_or_else(|| "-".to_owned());
    let mem_pct = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| {
            let mut total = 0u64;
            let mut avail = 0u64;
            for line in s.lines() {
                if let Some(r) = line.strip_prefix("MemTotal:") {
                    total = r.split_whitespace().next()?.parse().ok()?;
                } else if let Some(r) = line.strip_prefix("MemAvailable:") {
                    avail = r.split_whitespace().next()?.parse().ok()?;
                }
            }
            (total > 0).then(|| ((total.saturating_sub(avail)) * 100) / total)
        })
        .map(|p| format!("{p}%"))
        .unwrap_or_else(|| "-".to_owned());

    let left = format!(
        " ⋮ LOAD {load} │ MEM {mem_pct} │ PANES {panes} │ {}",
        pal.name
    );
    let right = "Ctrl-B g:移動  Ctrl-B s:設定  Ctrl-B E:拡張  Ctrl-B ?:ヘルプ ";
    let width_of = |s: &str| -> usize { s.chars().filter_map(UnicodeWidthChar::width).sum() };

    output.push_str(pal.bg);
    output.push_str(pal.idle_fg);
    let mut used = 0usize;
    for ch in left.chars() {
        let Some(w) = ch.width() else { continue };
        if used + w >= size.columns {
            break;
        }
        output.push(ch);
        used += w;
    }
    let rw = width_of(right);
    if size.columns > used + rw + 2 {
        for _ in 0..size.columns.saturating_sub(used + rw) {
            output.push(' ');
        }
        output.push_str(pal.idle_fg);
        output.push_str(right);
    } else {
        output.push_str("\x1b[K");
    }
    output.push_str("\x1b[0m");
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn pane_heading(output: &mut String, area: Area, heading: &str) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    position(output, area.column, area.row);
    safe_heading(output, heading, area.width);
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn pane_text(output: &mut String, area: Area, text: &str) {
    use unicode_width::UnicodeWidthChar;
    if area.width == 0 || area.height == 0 {
        return;
    }
    position(output, area.column, area.row);
    let mut remaining = area.width;
    for character in text.chars().filter(|character| !character.is_control()) {
        let Some(width) = character.width() else {
            continue;
        };
        if width > remaining {
            break;
        }
        remaining -= width;
        output.push(character);
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn workspace_picker(
    size: Size,
    choices: &[crate::navigation::WorkspaceChoice],
    cursor_mode: CursorMode,
) -> String {
    use unicode_width::UnicodeWidthChar;

    let mut output = clear_and_heading(size, "Choose workspace (1-9, Esc)", cursor_mode);
    for (index, choice) in choices.iter().take(size.rows.saturating_sub(1)).enumerate() {
        position(&mut output, 0, index + 1);
        let line = format!("{}. {}", index + 1, choice.title);
        let mut columns = size.columns;
        for character in line.chars() {
            let Some(width) = character.width() else {
                continue;
            };
            if width > columns {
                break;
            }
            columns -= width;
            output.push(character);
        }
    }
    output
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
#[derive(Clone, Copy)]
pub(crate) enum Viewport<'a> {
    Live { rail: bool },
    Browse(crate::scrollback::BrowseDraw<'a>),
}
#[cfg(any(target_os = "linux", target_os = "windows"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BodyHit {
    Body { row: usize, col: usize },
    Rail { row: usize },
}
#[cfg(any(target_os = "linux", target_os = "windows"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BodyGeometry {
    pub(crate) body: Area,
    pub(crate) rail: Option<Area>,
    pub(crate) first_row: usize,
    pub(crate) first_col: usize,
    pub(crate) rows: usize,
    pub(crate) columns: usize,
    pub(crate) thumb_top: usize,
    pub(crate) thumb_len: usize,
}
#[cfg(any(target_os = "linux", target_os = "windows"))]
impl BodyGeometry {
    pub(crate) fn hit(&self, x: usize, y: usize) -> Option<BodyHit> {
        if let Some(r) = self.rail {
            if x >= r.column && x < r.column + r.width && y >= r.row && y < r.row + r.height {
                return Some(BodyHit::Rail { row: y - r.row });
            }
        }
        let a = self.body;
        if x >= a.column && x < a.column + self.columns && y >= a.row && y < a.row + self.rows {
            Some(BodyHit::Body {
                row: self.first_row + y - a.row,
                col: self.first_col + x - a.column,
            })
        } else {
            None
        }
    }
}
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) struct VisibleBody<'a> {
    pub(crate) snapshot: &'a Snapshot,
    pub(crate) area: Area,
    pub(crate) columns: usize,
    pub(crate) rows: &'a [RowKey],
    pub(crate) cursor: Option<(usize, usize)>,
    pub(crate) left: usize,
    pub(crate) selection: Option<&'a crate::scrollback::SelectionProof>,
    geometry: BodyGeometry,
    browse: bool,
}
#[cfg(any(target_os = "linux", target_os = "windows"))]
impl VisibleBody<'_> {
    pub(crate) fn geometry(&self) -> BodyGeometry {
        self.geometry
    }
}
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn visible_body(snapshot: &Snapshot, area: Area) -> VisibleBody<'_> {
    visible_body_with_viewport(snapshot, area, Viewport::Live { rail: false })
}
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn visible_body_with_viewport<'a>(
    snapshot: &'a Snapshot,
    area: Area,
    viewport: Viewport<'a>,
) -> VisibleBody<'a> {
    let buffer = snapshot.buffer();
    let total = buffer.lines.len();
    let rail_enabled = area.width > 1
        && buffer.history > 0
        && snapshot.buffer_kind() == crate::projection::BufferKind::Normal
        && match viewport {
            Viewport::Live { rail } => rail,
            Viewport::Browse(_) => true,
        };
    let body_area = Area {
        width: area.width - usize::from(rail_enabled),
        ..area
    };
    let rail = rail_enabled.then_some(Area {
        column: area.column + body_area.width,
        width: 1,
        ..area
    });
    let (top, left, cursor, selection, browse) = match viewport {
        Viewport::Live { .. } => {
            let (live, _) = viewport_live(buffer, area.height);
            let top = buffer.history + live;
            (
                top,
                0,
                visible_cursor(
                    snapshot,
                    body_area.width.min(snapshot.header.cols),
                    area.height,
                    live,
                ),
                None,
                false,
            )
        }
        Viewport::Browse(draw) => {
            let top = draw.top.min(total.saturating_sub(area.height));
            let left = draw.left.min(snapshot.header.cols.saturating_sub(1));
            let cursor = draw.cursor.and_then(|(row, col)| {
                (row >= top
                    && row < top + area.height
                    && col >= left
                    && col < left + body_area.width)
                    .then(|| (col - left, row - top))
            });
            (top, left, cursor, draw.selection, true)
        }
    };
    let columns = body_area
        .width
        .min(snapshot.header.cols.saturating_sub(left));
    let rows = &buffer.lines[top..total.min(top.saturating_add(area.height))];
    let thumb_len = if total == 0 || area.height == 0 {
        0
    } else {
        (area
            .height
            .saturating_mul(total.min(area.height))
            .saturating_add(total / 2)
            / total)
            .clamp(1, area.height)
    };
    let max_top = total.saturating_sub(area.height);
    let thumb_top = if max_top == 0 {
        0
    } else {
        top.min(max_top)
            .saturating_mul(area.height - thumb_len)
            .saturating_add(max_top / 2)
            / max_top
    };
    let geometry = BodyGeometry {
        body: body_area,
        rail,
        first_row: top,
        first_col: left,
        rows: rows.len(),
        columns,
        thumb_top,
        thumb_len,
    };
    VisibleBody {
        snapshot,
        area: body_area,
        columns,
        rows,
        cursor,
        left,
        selection,
        geometry,
        browse,
    }
}
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn pane_body(
    output: &mut String,
    snapshot: &Snapshot,
    area: Area,
    highlight_cursor: bool,
) -> Result<(), Error> {
    if !area.can_show_content() {
        return Err(Error::Invalid);
    }
    let body = visible_body(snapshot, area.pane_body());
    pane_body_visible(output, &body, highlight_cursor)
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn pane_body_visible(
    output: &mut String,
    body: &VisibleBody<'_>,
    highlight_cursor: bool,
) -> Result<(), Error> {
    let pal = current_palette();
    for index in 0..body.area.height {
        output.push_str("\x1b[0m");
        output.push_str(pal.bg);
        position(output, body.area.column, body.area.row + index);
        let _ = write!(output, "\x1b[{}X", body.area.width);
        if let Some(key) = body.rows.get(index) {
            let row = body.snapshot.row(key).ok_or(Error::Invalid)?;
            let cursor = if highlight_cursor || body.browse {
                cursor_on_row(body.cursor, index).map(|c| c + body.left)
            } else {
                None
            };
            paint_row_range(
                output,
                row,
                &body.snapshot.header,
                body.left,
                body.columns,
                cursor,
                body.selection.map(|p| (p, key)),
            );
        }
        if output.len() > DRAW_BYTES {
            return Err(Error::Limit);
        }
    }
    if let Some(rail) = body.geometry.rail {
        for i in 0..rail.height {
            position(output, rail.column, rail.row + i);
            output.push_str(
                if i >= body.geometry.thumb_top
                    && i < body.geometry.thumb_top + body.geometry.thumb_len
                {
                    "█"
                } else {
                    "│"
                },
            );
        }
    }
    output.push_str("\x1b[0m");
    Ok(())
}
fn cursor_shape_seq(shape: &sodashitsu_terminal::render::Shape) -> &'static str {
    use sodashitsu_terminal::render::Shape;
    match shape {
        Shape::Underline => "\x1b[4 q",
        Shape::Beam => "\x1b[6 q",
        Shape::Block | Shape::HollowBlock | Shape::Hidden => "\x1b[2 q",
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn pane_cursor_visible(output: &mut String, body: &VisibleBody<'_>) {
    if !body.browse {
        if let Some((x, y)) = body.cursor {
            output.push_str(cursor_shape_seq(&body.snapshot.header.cursor.shape));
            position(output, body.area.column + x, body.area.row + y);
            output.push_str("\x1b[?25h");
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn pane_cursor(output: &mut String, snapshot: &Snapshot, area: Area) {
    if !area.can_show_content() {
        return;
    }
    let body = visible_body(snapshot, area.pane_body());
    if let Some((x, y)) = body.cursor {
        output.push_str(cursor_shape_seq(&snapshot.header.cursor.shape));
        position(output, body.area.column + x, body.area.row + y);
        output.push_str("\x1b[?25h");
    }
}

pub fn paint(
    snapshot: &Snapshot,
    size: Size,
    heading: &str,
    cursor_mode: CursorMode,
) -> Result<String, Error> {
    if size.columns == 0 || size.rows == 0 {
        return Err(Error::Invalid);
    }
    let mut output = clear_and_heading(size, heading, cursor_mode);

    let header = &snapshot.header;
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    let body = visible_body(
        snapshot,
        Area {
            column: 0,
            row: 1,
            width: size.columns,
            height: size.rows.saturating_sub(1),
        },
    );
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    let (columns, height, visible, cursor) =
        (body.columns, body.area.height, body.rows, body.cursor);
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    let (columns, height, visible, cursor) = {
        let columns = size.columns.min(header.cols);
        let height = size.rows.saturating_sub(1);
        let (start, visible) = viewport_live(snapshot.buffer(), height);
        (
            columns,
            height,
            visible,
            visible_cursor(snapshot, columns, height, start),
        )
    };
    for (y, key) in visible.iter().take(height).enumerate() {
        position(&mut output, 0, y + 1);
        let row = snapshot.row(key).ok_or(Error::Invalid)?;
        let highlighted = match cursor_mode {
            CursorMode::Cell => cursor_on_row(cursor, y),
            CursorMode::Terminal => None,
        };
        paint_row(&mut output, row, header, columns, highlighted);
        if output.len() > DRAW_BYTES {
            return Err(Error::Limit);
        }
    }
    output.push_str("\x1b[0m");
    if let (CursorMode::Terminal, Some((x, y))) = (cursor_mode, cursor) {
        output.push_str(cursor_shape_seq(&header.cursor.shape));
        position(&mut output, x, y + 1);
        output.push_str("\x1b[?25h");
    }
    Ok(output)
}

fn visible_cursor(
    snapshot: &Snapshot,
    columns: usize,
    height: usize,
    start: usize,
) -> Option<(usize, usize)> {
    let header = &snapshot.header;
    let (column, row) = snapshot.buffer().cursor;
    let column = column.min(header.cols - 1);
    (header.cursor.visible
        && header.cursor.shape != Shape::Hidden
        && column < columns
        && (start..start + height).contains(&row))
    .then(|| (column, row - start))
}

fn cursor_on_row(cursor: Option<(usize, usize)>, row: usize) -> Option<usize> {
    cursor
        .filter(|(_, cursor_row)| *cursor_row == row)
        .map(|(x, _)| x)
}

fn viewport_live(buffer: &Buffer, height: usize) -> (usize, &[RowKey]) {
    let rows = &buffer.lines[buffer.history..];
    let start = (buffer.cursor.1 + 1).saturating_sub(height).min(rows.len());
    (start, &rows[start..])
}

pub(crate) fn position(output: &mut String, x: usize, y: usize) {
    let _ = write!(output, "\x1b[{};{}H", y + 1, x + 1);
}

fn paint_row(
    output: &mut String,
    row: &Row,
    header: &Begin,
    columns: usize,
    cursor: Option<usize>,
) {
    paint_row_range(output, row, header, 0, columns, cursor, None);
}

fn paint_row_range(
    output: &mut String,
    row: &Row,
    header: &Begin,
    left: usize,
    columns: usize,
    cursor: Option<usize>,
    selection: Option<(&crate::scrollback::SelectionProof, &RowKey)>,
) {
    let mut spans = row.styles.iter().peekable();
    let mut style = row.styles[0].style;
    let mut hyperlink: Option<&str> = row.styles[0].hyperlink.as_deref();
    let mut active_hyperlink: Option<&str> = None;
    let mut applied = None;
    let right = left.saturating_add(columns);
    let selected = selection.and_then(|(proof, key)| proof.row_range(key));
    for (column, (width, text)) in row.columns().enumerate() {
        if let Some(span) = spans.next_if(|span| span.column == column) {
            style = span.style;
            hyperlink = span.hyperlink.as_deref();
        }
        if column >= right {
            break;
        }
        if width == 0 {
            continue;
        }
        if column + width <= left {
            continue;
        }
        let mut cell_style = style;
        if selected
            .as_ref()
            .is_some_and(|range| column <= *range.end() && column + width > *range.start())
        {
            cell_style.inverse = !cell_style.inverse;
        }
        if cursor.is_some_and(|c| (column..column + width).contains(&c)) {
            cell_style.inverse = !cell_style.inverse;
            cell_style.hidden = false;
        }
        if applied != Some(cell_style) {
            sgr(output, header, cell_style);
            applied = Some(cell_style);
        }
        if active_hyperlink != hyperlink {
            output.push_str("\x1b]8;;");
            if let Some(uri) = hyperlink {
                for ch in uri.chars().filter(|c| !c.is_control()) {
                    output.push(ch);
                }
            }
            output.push_str("\x1b\\");
            active_hyperlink = hyperlink;
        }
        if column < left || column + width > right {
            output.push(' ');
        } else if let Some(combining) = text.strip_prefix('\t') {
            output.push(' ');
            output.push_str(combining);
        } else {
            output.push_str(text);
        }
    }
    if active_hyperlink.is_some() {
        output.push_str("\x1b]8;;\x1b\\");
    }
}

fn rgb(header: &Begin, color: RenderColor) -> [u8; 3] {
    if let Some((_, value)) = header
        .palette
        .iter()
        .find(|(candidate, _)| *candidate == color)
    {
        return *value;
    }
    let host = &header.host_palette;
    let dim = |rgb: [u8; 3]| rgb.map(|channel| (u16::from(channel) * 66 / 100) as u8);
    match color {
        RenderColor::Indexed(index) => host.ansi[usize::from(index)],
        RenderColor::Dim(index) => dim(host.ansi[usize::from(index)]),
        RenderColor::Rgb(value) => value,
        RenderColor::Foreground | RenderColor::BrightForeground => host.foreground,
        RenderColor::DimForeground => dim(host.foreground),
        RenderColor::Background => host.background,
        RenderColor::Cursor => host.cursor,
    }
}

fn sgr(output: &mut String, header: &Begin, style: Style) {
    output.push_str("\x1b[0");
    for (on, code) in [
        (style.bold, ";1"),
        (style.dim, ";2"),
        (style.italic, ";3"),
        (style.blink, ";5"),
        (style.inverse, ";7"),
        (style.hidden, ";8"),
        (style.strikethrough, ";9"),
        (style.overline, ";53"),
    ] {
        if on {
            output.push_str(code);
        }
    }
    match style.underline {
        Underline::None => {}
        Underline::Single => output.push_str(";4"),
        Underline::Double => output.push_str(";4:2"),
        Underline::Curly => output.push_str(";4:3"),
        Underline::Dotted => output.push_str(";4:4"),
        Underline::Dashed => output.push_str(";4:5"),
    }
    let pal = current_palette();
    let fg_rgb = if style.foreground == RenderColor::Foreground {
        pal.pane_fg_rgb
    } else {
        rgb(header, style.foreground)
    };
    color(output, 38, fg_rgb);
    if style.background == RenderColor::Background {
        // In transparent mode, omit the background SGR so the outer terminal's
        // transparent background shows through every cell (TS `color.ts:127-133`).
        if !transparent_bg_enabled() {
            color(output, 48, pal.pane_bg_rgb);
        }
    } else {
        color(output, 48, rgb(header, style.background));
    }
    if let Some(underline) = style.underline_color {
        color(output, 58, rgb(header, underline));
    }
    output.push('m');
}

fn color(output: &mut String, prefix: u8, rgb_val: [u8; 3]) {
    if use_256_color() {
        let idx = rgb_to_256(rgb_val);
        let _ = write!(output, ";{prefix};5;{idx}");
    } else {
        let [r, g, b] = rgb_val;
        let _ = write!(output, ";{prefix};2;{r};{g};{b}");
    }
}

/// Downgrades 24-bit TrueColor SGR parameters (`38;2;R;G;B`, `48;2;R;G;B`, `58;2;R;G;B`)
/// — both standalone and embedded inside combined CSI `...m` sequences — to 256-color SGR.
pub fn downgrade_truecolor_sgr(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == 0x1b && i + 2 < bytes.len() && bytes[i + 1] == b'[' {
            let mut end = i + 2;
            while end < bytes.len()
                && (bytes[end].is_ascii_digit() || bytes[end] == b';' || bytes[end] == b':')
            {
                end += 1;
            }
            if end < bytes.len() && bytes[end] == b'm' && end > i + 2 {
                let body = &input[i + 2..end];
                if body.contains("38;2;") || body.contains("48;2;") || body.contains("58;2;") {
                    let parts: Vec<&str> = body.split(';').collect();
                    let mut rewritten = Vec::with_capacity(parts.len());
                    let mut k = 0usize;
                    while k < parts.len() {
                        if k + 4 < parts.len()
                            && matches!(parts[k], "38" | "48" | "58")
                            && parts[k + 1] == "2"
                            && let (Ok(r), Ok(g), Ok(b)) = (
                                parts[k + 2].parse::<u8>(),
                                parts[k + 3].parse::<u8>(),
                                parts[k + 4].parse::<u8>(),
                            )
                        {
                            let idx = rgb_to_256([r, g, b]);
                            rewritten.push(format!("{};5;{idx}", parts[k]));
                            k += 5;
                            continue;
                        }
                        rewritten.push(parts[k].to_owned());
                        k += 1;
                    }
                    out.push_str("\x1b[");
                    out.push_str(&rewritten.join(";"));
                    out.push('m');
                    i = end + 1;
                    continue;
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(all(test, target_os = "linux"))]
mod sidebar_parity_tests {
    use super::*;
    use crate::tab_layout::Area;
    use std::collections::BTreeMap;
    use uuid::Uuid;

    fn reset_sidebar_globals() {
        SPACES_COLLAPSED.store(false, AtomicOrdering::Relaxed);
        AGENTS_COLLAPSED.store(false, AtomicOrdering::Relaxed);
        SPACES_ROWS.store(0, AtomicOrdering::Relaxed);
        SPACES_SCROLL.store(0, AtomicOrdering::Relaxed);
        AGENTS_SCROLL.store(0, AtomicOrdering::Relaxed);
        set_active_screen(0);
    }

    #[test]
    fn switcher_1row_at_default_width_24_and_2row_below_23() {
        reset_sidebar_globals();
        // Default sidebar width = 24 -> inner_w = 23 -> 1 row (` 端末 グラフ 状況 他 ▾`) matching TS sidebar.ts:306-310
        assert_eq!(switcher_rows(23), 1);
        assert_eq!(switcher_rows(22), 2);

        let sb24 = Area { column: 0, row: 1, width: 24, height: 24 };
        assert_eq!(sidebar_switcher_hit(sb24, 1, 1), Some(SidebarHit::ScreenTerminal));
        assert_eq!(sidebar_switcher_hit(sb24, 6, 1), Some(SidebarHit::ScreenGraph));
        assert_eq!(sidebar_switcher_hit(sb24, 13, 1), Some(SidebarHit::ScreenMonitor));
        assert_eq!(sidebar_switcher_hit(sb24, 18, 1), Some(SidebarHit::ScreenSchedule));
        // Bottom-right `«` collapse button
        assert_eq!(sidebar_switcher_hit(sb24, 21, 24), Some(SidebarHit::Collapse));

        // Narrow width = 20 -> inner_w = 19 -> 2 rows
        let sb20 = Area { column: 0, row: 1, width: 20, height: 24 };
        assert_eq!(sidebar_switcher_hit(sb20, 1, 1), Some(SidebarHit::ScreenTerminal));
        assert_eq!(sidebar_switcher_hit(sb20, 10, 1), Some(SidebarHit::ScreenGraph));
        assert_eq!(sidebar_switcher_hit(sb20, 1, 2), Some(SidebarHit::ScreenMonitor));
        assert_eq!(sidebar_switcher_hit(sb20, 10, 2), Some(SidebarHit::ScreenSchedule));

        // Rendered output at width 24 uses `他 ▾`, at width 28 uses `その他 ▾`
        let ws = vec![(Uuid::from_u128(1), "main".into())];
        let panes = vec![(Uuid::from_u128(2), "claude".into())];
        let mut out24 = String::new();
        paint_sidebar(&mut out24, sb24, &ws, ws[0].0, &panes, None, &[], &BTreeMap::new(), &BTreeMap::new());
        assert!(out24.contains("他 ▾"), "width 24 should use compact `他 ▾`");
        assert!(out24.contains("＋新規") && out24.contains("⋯") && !out24.contains("⋯設定"));

        let sb28 = Area { column: 0, row: 1, width: 28, height: 24 };
        let mut out28 = String::new();
        paint_sidebar(&mut out28, sb28, &ws, ws[0].0, &panes, None, &[], &BTreeMap::new(), &BTreeMap::new());
        assert!(out28.contains("その他 ▾"), "width 28 should show full `その他 ▾`");
    }

    #[test]
    fn spaces_agents_divider_drags_down_past_workspace_count_and_up_with_scrollbar() {
        reset_sidebar_globals();
        let sb = Area { column: 0, row: 1, width: 24, height: 26 };
        let ws: Vec<(Uuid, String)> = (1..=2)
            .map(|i| (Uuid::from_u128(i), format!("ws-{i}")))
            .collect();
        let panes: Vec<(Uuid, String)> = (10..=14)
            .map(|i| (Uuid::from_u128(i), format!("agent-{i}")))
            .collect();
        let empty = BTreeMap::new();

        // Natural default: ws.len() + 1 = 3 rows, spaces_start = 2 -> divider at ry = 5 (screen y = 6)
        assert_eq!(spaces_divider_row(sb, ws.len(), true), 5);
        assert_eq!(
            sidebar_hit_test(sb, 5, sb.row + 5, &ws, &panes, &[], &empty),
            Some(SidebarHit::AgentsDivider)
        );

        // Dragging divider DOWN to 10 rows must move divider even though only 2 workspaces exist!
        set_spaces_rows(10);
        assert_eq!(spaces_divider_row(sb, ws.len(), true), 12);
        assert_eq!(
            sidebar_hit_test(sb, 5, sb.row + 12, &ws, &panes, &[], &empty),
            Some(SidebarHit::AgentsDivider)
        );

        // Dragging divider UP to 1 row with 5 workspaces activates Spaces scrollbar on column inner_w - 1
        let ws5: Vec<(Uuid, String)> = (1..=5)
            .map(|i| (Uuid::from_u128(i), format!("ws-{i}")))
            .collect();
        set_spaces_rows(1);
        assert_eq!(spaces_divider_row(sb, ws5.len(), true), 3);
        assert!(matches!(
            sidebar_hit_test(sb, 22, sb.row + 2, &ws5, &panes, &[], &empty),
            Some(SidebarHit::Scrollbar { agents: false, visible: 1, total: 5, .. })
        ));
    }
}
