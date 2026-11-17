use crate::{Evidence, Kind, Screen};

/// Deliberately narrow English screen inference. Missing/contradictory markers are unknown.
pub fn detect(kind: Kind, screen: &Screen) -> Evidence {
    if !matches!(kind, Kind::Claude | Kind::Codex) {
        return Evidence::None;
    }
    let lines = &screen.lines;
    let meaningful: Vec<_> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.is_empty())
        .collect();
    // These views cannot prove the current input composer. Never retain an old idle value.
    if meaningful.iter().any(|(_, l)| {
        let lower = l.to_ascii_lowercase();
        [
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
        ]
        .iter()
        .any(|s| lower.contains(s))
    }) {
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
fn codex_prompt(s: &Screen) -> Option<usize> {
    let row = s.cursor.1;
    if s.lines.get(row)?.as_str() != "›" || s.cursor.0 != 2 {
        return None;
    }
    let after: Vec<_> = s.lines[row + 1..]
        .iter()
        .filter(|l| !l.is_empty())
        .collect();
    (after.len() == 1 && after[0].trim_start_matches(' ') == "? for shortcuts").then_some(row)
}
fn rule(line: &str) -> bool {
    line.chars().count() >= 3 && line.chars().all(|c| c == '─')
}
fn claude_prompt(s: &Screen) -> Option<usize> {
    let row = s.cursor.1;
    if s.lines.get(row)?.as_str() != "❯"
        || s.cursor.0 != 2
        || row == 0
        || !rule(&s.lines[row - 1])
        || !rule(s.lines.get(row + 1)?)
    {
        return None;
    }
    let after: Vec<_> = s.lines[row + 2..]
        .iter()
        .filter(|l| !l.is_empty())
        .collect();
    (after.len() == 1 && after[0].trim_start_matches(' ') == "? for shortcuts").then_some(row - 1)
}
fn busy_line(kind: Kind, line: &str) -> bool {
    let line = line.trim_start_matches(' ');
    let Some((mark, rest)) = line.split_once(' ') else {
        return false;
    };
    let valid = match kind {
        Kind::Codex => ["•", "◦"].contains(&mark),
        Kind::Claude => ["*", "·", "✢", "✳", "✶", "✻", "✽"].contains(&mark),
        _ => false,
    };
    if !valid {
        return false;
    }
    let Some((label, timer)) = rest.rsplit_once(" (") else {
        return false;
    };
    if label.is_empty() || !label.chars().next().is_some_and(char::is_alphabetic) {
        return false;
    }
    let Some(elapsed) = timer.strip_suffix(" • esc to interrupt)") else {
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
