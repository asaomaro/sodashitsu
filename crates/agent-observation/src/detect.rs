use crate::{Evidence, Kind, Screen};
use sodashitsu_terminal::ProgressHint;

/// Canonical herdr display-state detection for UI status indicators (sidebar/graph/notifications).
/// Uses herdr TOML manifests for all known agents with `DEFAULT_KNOWN_AGENT_IDLE_FALLBACK`.
/// Never used for write/input authorization (`editable_composer` / `explicit_approval_choice`).
pub fn detect_display(kind: Kind, screen: &Screen) -> crate::manifests::DisplayJudgment {
    let fallback_progress = match screen.progress {
        Some(ProgressHint::Active) => "4;1;-1",
        Some(ProgressHint::Cleared) => "4;0;0",
        None => "",
    };
    let progress = screen
        .progress_raw
        .as_deref()
        .unwrap_or(fallback_progress);
    let combined: Vec<String> = screen
        .prior_lines
        .iter()
        .chain(&screen.lines)
        .cloned()
        .collect();
    crate::manifests::detect_display_manifest(
        kind,
        &combined,
        screen.title.as_deref().unwrap_or_default(),
        progress,
    )
}

/// The visible choice has Yes selected, with Enter to confirm and Escape to cancel.
pub fn explicit_approval_choice(kind: Kind, screen: &Screen) -> bool {
    matches!(kind, Kind::Claude | Kind::Codex)
        && blocker(kind, screen)
        && detect(kind, screen) == Evidence::ScreenBlocked
}

/// Deliberately narrow English screen inference. Missing/contradictory markers are unknown.
pub fn detect(kind: Kind, screen: &Screen) -> Evidence {
    if !matches!(kind, Kind::Claude | Kind::Codex) {
        let fallback_progress = match screen.progress {
            Some(ProgressHint::Active) => "4;1;-1",
            Some(ProgressHint::Cleared) => "4;0;0",
            None => "",
        };
        let progress = screen
            .progress_raw
            .as_deref()
            .unwrap_or(fallback_progress);
        let qwen_lines;
        let muse_lines;
        let lines = if kind == Kind::Muse {
            match &screen.muse_window {
                crate::screen::MuseWindow::NotApplicable => &screen.lines,
                crate::screen::MuseWindow::Unavailable => return Evidence::None,
                crate::screen::MuseWindow::Complete(prefix) => {
                    muse_lines = prefix
                        .iter()
                        .chain(&screen.prior_lines)
                        .chain(&screen.lines)
                        .cloned()
                        .collect::<Vec<_>>();
                    &muse_lines
                }
            }
        } else if kind == Kind::Qwen {
            qwen_lines = screen
                .prior_lines
                .iter()
                .chain(&screen.lines)
                .cloned()
                .collect::<Vec<_>>();
            &qwen_lines
        } else {
            &screen.lines
        };
        return crate::manifests::detect_extended(
            kind,
            lines,
            screen.title.as_deref().unwrap_or_default(),
            progress,
            screen.extended_available,
        );
    }
    if kind == Kind::Codex {
        if let Some(evidence) = detect_codex_live(screen) {
            return evidence;
        }
    }
    if screen.cursor_row_wrapped {
        return Evidence::None;
    }
    let lines = &screen.lines;
    let meaningful: Vec<_> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.is_empty())
        .collect();
    // These views cannot prove the current input composer. Never retain an old idle value.
    if meaningful.iter().any(|(_, line)| diagnostic(line)) {
        return Evidence::None;
    }
    let blocked = blocker(kind, screen);
    let prompt = match kind {
        Kind::Codex => codex_prompt(screen),
        Kind::Claude => claude_prompt(screen),
        _ => None,
    };
    let busy = prompt.is_some_and(|row| {
        lines[..row]
            .iter()
            .rev()
            .find(|l| !l.is_empty())
            .is_some_and(|l| busy_line(kind, l))
    });
    if blocked {
        return if meaningful.iter().any(|(_, l)| busy_line(kind, l)) {
            Evidence::None
        } else {
            Evidence::ScreenBlocked
        };
    }
    if prompt.is_none() {
        if kind == Kind::Codex
            && !meaningful
                .iter()
                .rev()
                .take(5)
                .any(|(_, l)| l.trim_start().starts_with('›'))
            && meaningful
                .iter()
                .rev()
                .take(8)
                .any(|(_, l)| busy_line(kind, l))
        {
            return Evidence::ScreenWorking;
        }
        return Evidence::None;
    }
    if busy {
        return Evidence::ScreenWorking;
    }
    // A malformed/old busy suffix must not become idle just because it failed its positive rule.
    if meaningful.iter().any(|(_, l)| {
        l.to_ascii_lowercase().contains("esc to interrupt")
            || l.to_ascii_lowercase().contains("esc to cancel")
    }) {
        return Evidence::None;
    }
    Evidence::ScreenIdle
}
const DIAGNOSTICS: &[&str] = &[
    "```",
    "showing detailed transcript",
    "↑/↓ to scroll",
    "sign in",
    "log in",
    "authentication",
    "/login",
    "error:",
    "■ turn interrupted",
    "■ model interrupted",
];

fn diagnostic(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    DIAGNOSTICS.iter().any(|marker| lower.contains(marker))
}

fn conflicting_output(lines: &[String]) -> bool {
    lines.iter().any(|line| {
        let lower = line.to_ascii_lowercase();
        DIAGNOSTICS
            .iter()
            .chain(&[
                "would you like to run the following command?",
                "do you want to proceed?",
                "authorization required",
                "enter to confirm",
                "esc to interrupt",
                "esc to cancel",
            ])
            .any(|marker| lower.contains(marker))
    })
}

/// Recognize the foreground input composer after a tracked write may have filled it.
pub fn editable_composer(kind: Kind, screen: &Screen) -> bool {
    if !matches!(kind, Kind::Claude | Kind::Codex) || !screen.composer_geometry {
        return false;
    }
    let empty = match detect(kind, screen) {
        Evidence::ScreenIdle => true,
        Evidence::ScreenBlocked | Evidence::ScreenWorking => return false,
        Evidence::None => false,
    };
    if screen.cursor.0 < 2 || blocker(kind, screen) {
        return false;
    }
    let lines = &screen.lines;
    let row = screen.cursor.1;
    match kind {
        Kind::Codex => {
            let prompt = if empty {
                row
            } else {
                let Some(prompt) = lines[..=row]
                    .iter()
                    .rposition(|line| line.starts_with("› "))
                else {
                    return false;
                };
                prompt
            };
            if conflicting_output(&lines[..prompt]) || !indented_input(&lines[prompt + 1..=row]) {
                return false;
            }
            if empty {
                return true;
            }
            codex_footer_lines(&footer(&lines[row + 1..]), true)
        }
        Kind::Claude => {
            let Some(top) = lines[..row].iter().rposition(|line| rule(line)) else {
                return false;
            };
            let Some(bottom) = (row + 1..lines.len()).find(|&index| rule(&lines[index])) else {
                return false;
            };
            if conflicting_output(&lines[..top]) {
                return false;
            }
            if empty {
                return true;
            }
            let prompt = &lines[top + 1];
            (prompt.starts_with("❯ ") || prompt.starts_with("❯\u{a0}"))
                && indented_input(&lines[top + 2..bottom])
                && matches!(
                    footer(&lines[bottom + 1..]).as_slice(),
                    ["? for shortcuts"]
                        | ["⏵⏵ auto mode on (shift+tab to cycle)"]
                        | ["⏵⏵ auto mode on (shift+tab to cycle) · ← for agents"]
                )
        }
        _ => false,
    }
}

/// A strictly scoped Muse fork-notice composer proof. `filled` is used only
/// to keep the existing split-write gate alive after notice bytes are echoed.
/// This does not authorize a general prompt or any other agent operation.
pub fn muse_fork_composer(screen: &Screen, filled: bool) -> bool {
    let state = detect(Kind::Muse, screen);
    if !screen.composer_geometry || screen.cursor.0 < 2 {
        return false;
    }
    match state {
        Evidence::ScreenIdle => {}
        Evidence::None if filled && !matches!(screen.progress, Some(ProgressHint::Active)) => {}
        _ => return false,
    }
    let row = screen.cursor.1;
    let lines = &screen.lines;
    let Some(top) = lines[..row].iter().rposition(|line| rule(line)) else {
        return false;
    };
    let Some(bottom) = (row + 1..lines.len()).find(|&i| rule(&lines[i])) else {
        return false;
    };
    if conflicting_output(&lines[..top]) || top + 1 >= bottom {
        return false;
    }
    // The generic Muse idle manifest is intentionally weaker than authorization.
    // In particular, a trust dialog may coexist with an old visible composer.
    let blockers = [
        "trust and continue",
        "enter to select",
        "enter to toggle",
        "tab for an optional note",
        "enter confirm",
        "enter save",
        "esc go back",
        "space toggle",
        "type filter",
        "allow this stage once",
        "always allow in this workspace",
        "allow once",
        "allow for this session",
        "yes, proceed",
        "yes, don't ask again this session",
        "esc to interrupt",
        "esc to cancel",
    ];
    if lines.iter().any(|line| {
        let lower = line.to_ascii_lowercase();
        blockers.iter().any(|marker| lower.contains(marker))
    }) {
        return false;
    }
    if lines.iter().any(|line| {
        line.to_ascii_lowercase()
            .contains("do you trust this workspace?")
    }) && lines
        .iter()
        .any(|line| line.to_ascii_lowercase().contains("use up/down"))
    {
        return false;
    }
    let prompt = lines[top + 1].as_str();
    if !(prompt == "❯" || prompt.starts_with("❯ ")) {
        return false;
    }
    if !indented_input(&lines[top + 2..bottom]) {
        return false;
    }
    if !filled && (row != top + 1 || screen.cursor.0 != 2 || prompt != "❯" || bottom != row + 1) {
        return false;
    }
    let foot = footer(&lines[bottom + 1..]);
    let [status] = foot.as_slice() else {
        return false;
    };
    let Some((model, rest)) = status.split_once(" · ") else {
        return false;
    };
    let Some((cwd, permission)) = rest.rsplit_once(" · ") else {
        return false;
    };
    !model.trim().is_empty()
        && !cwd.trim().is_empty()
        && matches!(permission, "Read only" | "Auto-review")
}

/// Fork-only proof of the observed Copilot composer; it grants no general input authority.
pub fn copilot_fork_composer(screen: &Screen, filled: bool) -> bool {
    if !screen.composer_geometry
        || screen.cursor.0 < 2
        || matches!(screen.progress, Some(ProgressHint::Active))
        || matches!(
            detect(Kind::Copilot, screen),
            Evidence::ScreenWorking | Evidence::ScreenBlocked
        )
    {
        return false;
    }
    let row = screen.cursor.1;
    let lines = &screen.lines;
    let Some(top) = lines[..row].iter().rposition(|line| rule(line)) else {
        return false;
    };
    let Some(bottom) = (row + 1..lines.len()).find(|&i| rule(&lines[i])) else {
        return false;
    };
    if top + 1 >= bottom || conflicting_output(&lines[..top]) {
        return false;
    }
    let blockers = [
        "esc cancel",
        "esc to cancel",
        "esc again to cancel",
        "esc interrupt",
        "esc to interrupt",
        "enter to select",
        "enter to confirm",
        "enter to submit",
        "enter accept",
        "do you trust",
        "trust and continue",
        "sign in",
        "log in",
        "authentication required",
        "authorize",
        "permission required",
        "waiting for background agents",
        "◎ working",
        "○ working",
    ];
    if lines.iter().any(|line| {
        let lower = line.to_ascii_lowercase();
        blockers.iter().any(|marker| lower.contains(marker))
    }) {
        return false;
    }
    let prompt = lines[top + 1].as_str();
    if !(prompt == "❯" || prompt.starts_with("❯ ")) || !indented_input(&lines[top + 2..bottom])
    {
        return false;
    }
    if !filled && (row != top + 1 || screen.cursor.0 != 2 || prompt != "❯" || bottom != row + 1) {
        return false;
    }
    let foot = footer(&lines[bottom + 1..]);
    let [status] = foot.as_slice() else {
        return false;
    };
    copilot_fork_footer(status, filled)
}

fn copilot_fork_footer(status: &str, filled: bool) -> bool {
    let stems: &[&str] = if filled {
        &["Interactive · Manual Approval · @ files · # issues"]
    } else {
        &[
            "Interactive · Manual Approval · / commands · ? help · tab next tab",
            "Interactive · Manual Approval · / commands · tab next tab",
        ]
    };
    let mut candidates = Vec::new();
    for stem in stems {
        candidates.push((*stem).to_owned());
        candidates.push(format!("← open sidebar · {stem}"));
    }
    // A clipped operation hint alone is never a model caption.
    if candidates.iter().any(|full| full.starts_with(status)) {
        return false;
    }
    let required = if filled {
        "Interactive · Manual Approval · @"
    } else {
        "Interactive · Manual Approval · /"
    };
    let mut longest: Option<usize> = None;
    for full in &candidates {
        for (end, _) in full
            .char_indices()
            .chain(std::iter::once((full.len(), '\0')))
        {
            let left = full[..end].trim_end();
            let stripped = left.strip_prefix("← open sidebar · ").unwrap_or(left);
            if !stripped.starts_with(required) || left.is_empty() {
                continue;
            }
            if status
                .strip_prefix(left)
                .is_some_and(|tail| tail.starts_with(' ') && !tail.trim().is_empty())
                && longest.is_none_or(|n| left.len() > n)
            {
                longest = Some(left.len());
            }
        }
    }
    let Some(end) = longest else {
        return false;
    };
    let right = status[end..].trim();
    copilot_fork_model_caption(right)
}

fn copilot_fork_model_caption(value: &str) -> bool {
    fn model_id(value: &str) -> bool {
        let mut bytes = value.bytes();
        bytes.next().is_some_and(|b| b.is_ascii_alphanumeric())
            && bytes
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'/'))
            && ![
                "none",
                "minimal",
                "low",
                "medium",
                "high",
                "max",
                "help",
                "commands",
                "files",
                "issues",
                "tab",
                "next",
                "auto",
                "agent",
                "premium",
                "tier",
                "interactive",
                "manual",
                "approval",
                "sidebar",
            ]
            .iter()
            .any(|word| value.eq_ignore_ascii_case(word))
    }
    fn model_label(value: &str) -> bool {
        !value.is_empty()
            && value.split_ascii_whitespace().all(model_id)
            && value.bytes().all(|b| {
                b.is_ascii_alphanumeric() || matches!(b, b' ' | b'.' | b'_' | b'-' | b':' | b'/')
            })
    }
    if let Some(model) = value.strip_prefix("Auto → ") {
        return model_label(model.trim());
    }
    if let Some((model, effort)) = value.rsplit_once(" · ") {
        return matches!(
            effort,
            "None" | "Minimal" | "Low" | "Medium" | "High" | "Extra High" | "Max"
        ) && model_label(model);
    }
    model_id(value)
}

fn indented_input(rows: &[String]) -> bool {
    rows.iter()
        .all(|line| line.is_empty() || line.starts_with("  "))
}

fn footer(lines: &[String]) -> Vec<&str> {
    lines
        .iter()
        .filter(|line| !line.is_empty())
        .map(|line| line.trim_start_matches(' '))
        .collect()
}

fn codex_prompt(s: &Screen) -> Option<usize> {
    let row = s.cursor.1;
    if s.cursor.0 == 2 {
        if let Some(prompt) = s.lines.get(row).map(String::as_str) {
            let after = footer(&s.lines[row + 1..]);
            let prompt_ok = prompt == "›" || (prompt.starts_with("› ") && s.dim_cursor_suffix);
            if prompt_ok && codex_footer_lines(&after, false) {
                return Some(row);
            }
        }
    }
    // Fallback for real Codex CLI when the hardware cursor is hidden/parked
    // (e.g. after server handoff replay or ratatui cursor parking): require an
    // empty `›` prompt (or default placeholder) near the bottom followed by a
    // genuine Codex model footer.
    for (idx, line) in s
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.is_empty())
        .rev()
        .take(8)
    {
        let prompt_ok = line == "›" || (line.starts_with("› ") && s.dim_cursor_suffix);
        if prompt_ok {
            let after = footer(&s.lines[idx + 1..]);
            if codex_footer_lines(&after, false) && !matches!(after.as_slice(), ["? for shortcuts"]) {
                return Some(idx);
            }
        }
    }
    None
}
fn detect_codex_live(screen: &Screen) -> Option<Evidence> {
    if let Some(title) = screen.title.as_deref() {
        if title.contains("Action Required") {
            return Some(Evidence::ScreenBlocked);
        }
        if title
            .chars()
            .any(|c| matches!(c, '⠋' | '⠙' | '⠹' | '⠸' | '⠼' | '⠴' | '⠦' | '⠧' | '⠇' | '⠏'))
        {
            return Some(Evidence::ScreenWorking);
        }
    }
    let meaningful: Vec<_> = screen
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.is_empty())
        .collect();
    if blocker(Kind::Codex, screen) {
        return if meaningful.iter().any(|(_, l)| busy_line(Kind::Codex, l)) {
            Some(Evidence::None)
        } else {
            Some(Evidence::ScreenBlocked)
        };
    }
    // Check recent lines for a live Codex busy indicator even when earlier output
    // wrapped or contains code blocks / error messages. Stop if a later interruption
    // marker or indented/quoted prompt appears below the busy line.
    for &(_, line) in meaningful.iter().rev().take(10) {
        let lower = line.to_ascii_lowercase();
        if lower.contains("■ turn interrupted")
            || lower.contains("■ model interrupted")
            || (line.starts_with(' ') && line.trim_start().starts_with('›'))
        {
            return None;
        }
        if busy_line(Kind::Codex, line) {
            return Some(Evidence::ScreenWorking);
        }
    }
    None
}
fn codex_controls(controls: &str) -> bool {
    let controls = controls
        .strip_prefix('←')
        .map(str::trim_start)
        .and_then(|rest| rest.strip_prefix("for agents · "))
        .unwrap_or(controls);
    controls
        .strip_prefix("? for shortcuts")
        .is_some_and(|suffix| {
            suffix.is_empty() || codex_warning(suffix.trim_start_matches(' '))
        })
}

fn codex_wrapped_model_continuation(line: &str) -> bool {
    line.contains(" · ")
        && !line.starts_with('←')
        && !line.starts_with("? ")
        && !line.contains("? for shortcuts")
        && !line.contains("Press enter")
        && !line.contains("f2 to view")
}

fn codex_footer_lines(after: &[&str], allow_warning_only: bool) -> bool {
    if after.is_empty() || after.len() > 4 {
        return false;
    }
    if after.len() == 1 {
        return after[0] == "? for shortcuts" || codex_model_footer(after[0]);
    }
    let last = after[after.len() - 1];
    let has_trailing_controls =
        codex_controls(last) || (allow_warning_only && codex_warning(last));
    let model_lines = if has_trailing_controls {
        &after[..after.len() - 1]
    } else {
        after
    };
    if model_lines.is_empty() {
        return false;
    }
    if model_lines[1..]
        .iter()
        .any(|line| !codex_wrapped_model_continuation(line))
    {
        return false;
    }
    let model = model_lines.join(" ");
    codex_model_footer(&model)
}

fn codex_model_footer(model: &str) -> bool {
    let parts: Vec<_> = model.split(" · ").collect();
    if parts.len() < 2 {
        return false;
    }
    let profile = parts[0];
    let profile_ok = if let Some((name, effort)) = profile.rsplit_once(' ') {
        !name.is_empty()
            && name.split_whitespace().count() <= 3
            && name.bytes().any(|c| c.is_ascii_digit())
            && name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-: ".contains(&c))
            && [
                "default", "minimal", "none", "low", "medium", "high", "xhigh", "max",
            ]
            .contains(&effort)
    } else {
        !profile.is_empty()
            && profile
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-:".contains(&c))
            && profile.bytes().any(|c| c.is_ascii_digit())
    };
    if !profile_ok {
        return false;
    }
    parts[1..].iter().any(|part| {
        part.starts_with('/')
            || part.starts_with("~/")
            || (part.len() >= 3
                && part.as_bytes()[0].is_ascii_alphabetic()
                && part.as_bytes()[1] == b':'
                && matches!(part.as_bytes()[2], b'\\' | b'/'))
            || part.ends_with("% left")
            || part.ends_with("% context left")
    })
}

fn codex_warning(controls: &str) -> bool {
    let Some((warning, view)) = controls.split_once(" · ") else {
        return false;
    };
    let Some((count, noun)) = warning.strip_prefix("⚠ ").and_then(|s| s.split_once(' ')) else {
        return false;
    };
    view == "f2 to view"
        && (noun == "warning" || noun == "warnings")
        && !count.is_empty()
        && count.bytes().all(|digit| digit.is_ascii_digit())
}
fn rule(line: &str) -> bool {
    line.chars().count() >= 3 && line.chars().all(|c| c == '─')
}
fn claude_prompt(s: &Screen) -> Option<usize> {
    let row = s.cursor.1;
    let prompt = s.lines.get(row)?.as_str();
    if s.cursor.0 != 2 || row == 0 || !rule(&s.lines[row - 1]) || !rule(s.lines.get(row + 1)?) {
        return None;
    }
    let after = footer(&s.lines[row + 2..]);
    let [status] = after.as_slice() else {
        return None;
    };
    let status = status.strip_suffix(" · ← for agents").unwrap_or(status);
    match (prompt, status) {
        ("❯", "? for shortcuts") => Some(row - 1),
        (p, "? for shortcuts") if p.starts_with("❯ ") && s.dim_cursor_suffix => Some(row - 1),
        ("❯\u{a0}", "⏵⏵ auto mode on (shift+tab to cycle)") => Some(row - 1),
        (
            "❯\u{a0}" | "❯",
            "⏵⏵ accept edits on (shift+tab to cycle)"
            | "⏸ plan mode on (shift+tab to cycle)"
            | "⏵⏵ bypass permissions on (shift+tab to cycle)",
        ) => Some(row - 1),
        (
            p,
            "⏵⏵ auto mode on (shift+tab to cycle)"
            | "⏵⏵ accept edits on (shift+tab to cycle)"
            | "⏸ plan mode on (shift+tab to cycle)"
            | "⏵⏵ bypass permissions on (shift+tab to cycle)",
        ) if (p.starts_with("❯ ") || p.starts_with("❯\u{a0}")) && s.dim_cursor_suffix => {
            Some(row - 1)
        }
        _ => None,
    }
}
fn busy_line(kind: Kind, line: &str) -> bool {
    let line = line.trim_start_matches(' ');
    let rest = match kind {
        Kind::Codex => {
            if let Some((mark, after)) = line.split_once(' ') {
                let is_bullet = ["•", "◦", "●"].contains(&mark)
                    || (mark.chars().count() == 1
                        && mark
                            .chars()
                            .next()
                            .is_some_and(|c| ('\u{2800}'..='\u{28FF}').contains(&c)));
                if is_bullet {
                    after
                } else {
                    // Codex animations can hide the leading bullet.
                    line
                }
            } else {
                return false;
            }
        }
        Kind::Claude => {
            let Some((mark, after)) = line.split_once(' ') else {
                return false;
            };
            if !["*", "·", "✢", "✳", "✶", "✻", "✽"].contains(&mark) {
                return false;
            }
            after
        }
        _ => return false,
    };
    let Some((label, timer)) = rest.rsplit_once(" (") else {
        return false;
    };
    if label.is_empty() || !label.chars().next().is_some_and(char::is_alphabetic) {
        return false;
    }
    let timer = timer
        .split_once(')')
        .map_or(timer, |(head, _)| head);
    let timer_lower = timer.to_ascii_lowercase();
    let Some(elapsed) = timer_lower
        .strip_suffix(" • esc to interrupt")
        .or_else(|| timer_lower.strip_suffix(" · esc to interrupt"))
    else {
        return false;
    };
    let parts: Vec<_> = elapsed.split(' ').collect();
    if parts.is_empty() || parts.len() > 3 {
        return false;
    }
    let units = match parts.len() {
        1 => &[b's'][..],
        2 => &[b'm', b's'][..],
        _ => &[b'h', b'm', b's'][..],
    };
    parts.iter().zip(units).all(|(p, u)| {
        p.len() >= 2
            && p.len() <= 7
            && p.as_bytes().last() == Some(u)
            && p[..p.len() - 1].bytes().all(|b| b.is_ascii_digit())
    })
}
fn blocker(kind: Kind, s: &Screen) -> bool {
    let rows: Vec<_> = s
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.is_empty())
        .collect();
    let shape = match kind {
        Kind::Codex => [
            "Would you like to run the following command?",
            "› 1. Yes, proceed (y)",
            "  2. No, and tell Codex what to do differently (esc)",
            "Press enter to confirm or esc to cancel",
        ],
        Kind::Claude => [
            "Do you want to proceed?",
            "❯ 1. Yes",
            "  2. No",
            "Enter to confirm · Esc to cancel",
        ],
        _ => return false,
    };
    if rows.len() < 4 {
        return false;
    }
    let last = &rows[rows.len() - 4..];
    last.iter()
        .zip(shape)
        .all(|((_, l), expected)| l.as_str() == expected)
        && s.cursor.1 == last[1].0
        && s.cursor.0 < last[1].1.chars().count()
}

#[cfg(test)]
mod tests;
