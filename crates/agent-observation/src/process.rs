use crate::Kind;
use sodashitsu_pty::{ProcessObservation, RuntimeWrapper};

pub(crate) enum Selection {
    Unrecognized,
    Ambiguous,
    Selected(Kind, ProcessObservation),
}
fn literal(name: &str) -> Option<Kind> {
    match name {
        "claude" => Some(Kind::Claude),
        "codex" => Some(Kind::Codex),
        _ => additional_kind(name),
    }
}

fn additional_kind(name: &str) -> Option<Kind> {
    let lower = name.trim().to_ascii_lowercase();
    let name = [".exe", ".cmd", ".bat", ".ps1", ".js"]
        .into_iter()
        .find_map(|suffix| lower.strip_suffix(suffix))
        .unwrap_or(&lower);
    match name {
        "muse" | "muse-code" | "muse-cli" => Some(Kind::Muse),
        "agy" | "antigravity" | "antigravity-cli" => Some(Kind::Agy),
        "copilot" | "github-copilot" | "ghcs" => Some(Kind::Copilot),
        "bob" | "bob-shell" | "bobshell" => Some(Kind::Bob),
        "grok" | "grok-build" => Some(Kind::Grok),
        "cursor" | "cursor-agent" => Some(Kind::Cursor),
        _ if name
            .strip_prefix("muse-bin-")
            .is_some_and(|version| version.as_bytes().first().is_some_and(u8::is_ascii_digit)) =>
        {
            Some(Kind::Muse)
        }
        _ => None,
    }
}
fn claude_version(name: &str) -> bool {
    let parts: Vec<_> = name.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|s| !s.is_empty() && s.len() <= 9 && s.bytes().all(|b| b.is_ascii_digit()))
}
fn kind(process: &ProcessObservation) -> std::result::Result<Option<Kind>, ()> {
    let Some(exe) = process.executable_name() else {
        return Ok(None);
    };
    let executable = literal(exe);
    let argv = process.argv0_name().and_then(literal);
    let comm = process.command_name().and_then(literal);
    let wrapper = process.runtime_wrapper().map(|wrapper| match wrapper {
        RuntimeWrapper::Bob => Kind::Bob,
        RuntimeWrapper::Cursor => Kind::Cursor,
    });
    let found = executable.or(wrapper).or_else(|| {
        (claude_version(exe) && (argv == Some(Kind::Claude) || comm == Some(Kind::Claude)))
            .then_some(Kind::Claude)
    });
    if let Some(found) = found {
        if [executable, argv, comm]
            .into_iter()
            .flatten()
            .any(|kind| kind != found)
        {
            return Err(());
        }
    }
    Ok(found)
}
pub(crate) fn select(mut processes: Vec<ProcessObservation>) -> Selection {
    if processes.len() > 32 {
        return Selection::Ambiguous;
    }
    let mut candidates = Vec::new();
    for (i, p) in processes.iter().enumerate() {
        match kind(p) {
            Ok(Some(kind)) => candidates.push((i, kind)),
            Err(()) => return Selection::Ambiguous,
            _ => {}
        }
    }
    let mut outer = Vec::new();
    for &(index, kind) in &candidates {
        let mut parent = processes[index].parent_pid();
        let mut visited = std::collections::BTreeSet::new();
        let mut nested = false;
        while let Some(ancestor) = processes.iter().position(|p| p.pid() == parent) {
            if !visited.insert(parent) || visited.len() > 32 {
                return Selection::Ambiguous;
            }
            if candidates.iter().any(|(i, _)| *i == ancestor) {
                nested = true;
                break;
            }
            parent = processes[ancestor].parent_pid();
        }
        if !nested {
            outer.push((index, kind));
        }
    }
    match outer.as_slice() {
        [] => Selection::Unrecognized,
        [(index, kind)] => Selection::Selected(*kind, processes.swap_remove(*index)),
        _ => Selection::Ambiguous,
    }
}
