use crate::Kind;
use sodashitsu_pty::ProcessObservation;

pub(crate) enum Selection {
    Unrecognized,
    Ambiguous,
    Selected(Kind, ProcessObservation),
}
fn literal(name: &str) -> Option<Kind> {
    match name {
        "claude" => Some(Kind::Claude),
        "codex" => Some(Kind::Codex),
        "muse" => Some(Kind::Muse),
        "agy" => Some(Kind::Agy),
        "copilot" => Some(Kind::Copilot),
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
    let found = executable.or_else(|| {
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
    // Generic runtimes/shells and arbitrary path/argument substrings are not agent evidence.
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
