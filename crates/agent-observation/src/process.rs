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
        _ => {
            let lower = name.trim().to_ascii_lowercase();
            let stripped = [".exe", ".cmd", ".bat", ".ps1", ".js"]
                .into_iter()
                .find_map(|suffix| lower.strip_suffix(suffix))
                .unwrap_or(&lower);
            match stripped {
                "claude" if name != stripped => Some(Kind::Claude),
                "codex" if name != stripped => Some(Kind::Codex),
                _ => additional_kind(name),
            }
        }
    }
}

fn additional_kind(name: &str) -> Option<Kind> {
    let lower = name.trim().to_ascii_lowercase();
    let name = [".exe", ".cmd", ".bat", ".ps1", ".js"]
        .into_iter()
        .find_map(|suffix| lower.strip_suffix(suffix))
        .unwrap_or(&lower);
    match name {
        "claude-code" => Some(Kind::Claude),
        "pi" | "herdr:pi" => Some(Kind::Pi),
        "gemini" => Some(Kind::Gemini),
        "devin" | "devin-cli" | "devin cli" => Some(Kind::Devin),
        "cline" | ".cline" => Some(Kind::Cline),
        "opencode" | "opencode2" | "open-code" | "herdr:opencode" => Some(Kind::Opencode),
        "kimi" | "kimi-code" | "kimi code" => Some(Kind::Kimi),
        "kiro" | "kiro-cli" => Some(Kind::Kiro),
        "droid" => Some(Kind::Droid),
        "amp" | "amp-local" => Some(Kind::Amp),
        "hermes" | "hermes-agent" => Some(Kind::Hermes),
        "kilo" | "kilo-code" | "kilo code" | "herdr:kilo" => Some(Kind::Kilo),
        "qodercli" | "qoderclicn" | "qoder" | "qodercn" => Some(Kind::Qodercli),
        "qwen" | "qwen-code" | "qwen code" => Some(Kind::Qwen),
        "letta" | "letta-code" | "letta code" => Some(Kind::Letta),
        "maki" => Some(Kind::Maki),
        "muse" | "muse-code" | "muse-cli" => Some(Kind::Muse),
        "agy" | "antigravity" | "antigravity-cli" => Some(Kind::Agy),
        _ if name
            .strip_prefix("agy.")
            .or_else(|| name.strip_prefix("antigravity."))
            .or_else(|| name.strip_prefix("antigravity-cli."))
            .is_some_and(|rest| {
                rest == "old"
                    || rest.strip_suffix(".old").is_some_and(|stamp| {
                        !stamp.is_empty() && stamp.bytes().all(|b| b.is_ascii_digit())
                    })
            }) =>
        {
            Some(Kind::Agy)
        }
        "copilot" | "github-copilot" | "ghcs" => Some(Kind::Copilot),
        "bob" | "bob-shell" | "bobshell" => Some(Kind::Bob),
        "grok" | "grok-build" => Some(Kind::Grok),
        "cursor" | "cursor-agent" => Some(Kind::Cursor),
        "omp" => Some(Kind::Omp),
        "mastracode" | "mastra-code" | "mastra code" => Some(Kind::Mastracode),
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
        RuntimeWrapper::Claude => Kind::Claude,
        RuntimeWrapper::Codex => Kind::Codex,
        RuntimeWrapper::Copilot => Kind::Copilot,
        RuntimeWrapper::Opencode => Kind::Opencode,
        RuntimeWrapper::Bob => Kind::Bob,
        RuntimeWrapper::Cursor => Kind::Cursor,
        RuntimeWrapper::Pi => Kind::Pi,
        RuntimeWrapper::Gemini => Kind::Gemini,
        RuntimeWrapper::Cline => Kind::Cline,
        RuntimeWrapper::Kimi => Kind::Kimi,
        RuntimeWrapper::Hermes => Kind::Hermes,
        RuntimeWrapper::Qwen => Kind::Qwen,
        RuntimeWrapper::Letta => Kind::Letta,
        RuntimeWrapper::Omp => Kind::Omp,
        RuntimeWrapper::Mastracode => Kind::Mastracode,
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
pub(crate) fn agent_boundary(process: &ProcessObservation) -> bool {
    !matches!(kind(process), Ok(None))
}
pub(crate) fn nearest_provider(
    processes: Vec<ProcessObservation>,
    expected: Kind,
) -> Option<ProcessObservation> {
    let mut nearest = None;
    for process in &processes {
        match kind(process) {
            Ok(Some(kind)) if kind == expected => {
                nearest = Some(process.pid());
                break;
            }
            Ok(Some(_)) | Err(()) => return None,
            Ok(None) => {}
        }
    }
    let nearest = nearest?;
    match select(processes) {
        Selection::Selected(kind, process) if kind == expected && process.pid() == nearest => {
            Some(process)
        }
        _ => None,
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_fixed_executables_are_recognized() {
        for kind in Kind::ALL {
            assert_eq!(literal(kind.executable()), Some(kind), "{:?}", kind);
        }
        assert_eq!(literal("node"), None);
        assert_eq!(literal("python3"), None);
        assert_eq!(literal("agy.1798115637789259290.old"), Some(Kind::Agy));
        assert_eq!(literal("agy.old"), Some(Kind::Agy));
        assert_eq!(literal("antigravity.12345.old"), Some(Kind::Agy));
        assert_eq!(literal("antigravity-cli.999.old"), Some(Kind::Agy));
        assert_eq!(literal("herdr:pi"), Some(Kind::Pi));
        assert_eq!(literal("herdr:opencode"), Some(Kind::Opencode));
        assert_eq!(literal("herdr:kilo"), Some(Kind::Kilo));
        assert_eq!(literal("agy.notanumber.old"), None);
    }
}
