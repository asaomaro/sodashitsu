//! Bounded Node wrapper identification from Sodashitsu's fixed ProcessMatcher.ts.
use crate::RuntimeWrapper;
use std::{ffi::OsStr, path::Path, str};

#[cfg(test)]
fn identify(executable: &[u8], prefix: &[u8]) -> Option<RuntimeWrapper> {
    identify_with_eof(executable, prefix, None, false)
}
pub(super) fn identify_with_eof(
    executable: &[u8],
    prefix: &[u8],
    comm: Option<&str>,
    eof: bool,
) -> Option<RuntimeWrapper> {
    let executable = absolute(executable)?;
    if executable.ends_with("node_modules/cline/bin/.cline")
        || executable.ends_with("node_modules/@cline/cli-linux-x64/bin/cline")
        || executable.ends_with("node_modules/@cline/cli-linux-arm64/bin/cline")
    {
        return Some(RuntimeWrapper::Cline);
    }
    let runtime = executable.file_name()?.to_str()?;
    let node = runtime == "node";
    let bun = runtime == "bun";
    let python = runtime.strip_prefix("python").is_some_and(|v| {
        v.is_empty()
            || v.split('.')
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    });
    if eof && prefix.ends_with(&[0]) {
        for (runtime_ok, title, kind) in [
            (node, "pi", RuntimeWrapper::Pi),
            (python, "hermes", RuntimeWrapper::Hermes),
        ] {
            if runtime_ok
                && comm == Some(title)
                && prefix
                    .strip_prefix(title.as_bytes())
                    .is_some_and(|rest| !rest.is_empty() && rest.iter().all(|b| *b == 0))
            {
                return Some(kind);
            }
        }
    }
    if !(node || bun || python) {
        return None;
    }
    let mut args = prefix
        .split_inclusive(|&byte| byte == 0)
        .map_while(|arg| arg.strip_suffix(&[0]));
    let argv0 = args.next()?;
    let launcher = argv0.rsplit(|&byte| byte == b'/').next()?;
    let first = args.next()?;
    if python {
        let script = absolute(first)?;
        return (script.file_name() == Some(OsStr::new("hermes")))
            .then_some(RuntimeWrapper::Hermes);
    }
    let mut candidate = first;
    for _ in 0..16 {
        if candidate == b"--" {
            candidate = args.next()?;
            break;
        } else if matches!(candidate, b"-e" | b"--eval" | b"-p" | b"--print")
            || candidate.starts_with(b"--eval=")
            || candidate.starts_with(b"--print=")
            || candidate.starts_with(b"-e=")
            || candidate.starts_with(b"-p=")
        {
            return None;
        } else if matches!(
            candidate,
            b"-r" | b"--require" | b"--import" | b"--loader" | b"--conditions" | b"-C"
        ) {
            let _flag_val = args.next()?;
            candidate = args.next()?;
        } else if candidate.starts_with(b"-") {
            candidate = args.next()?;
        } else {
            break;
        }
    }
    let script = absolute(candidate)?;

    if node
        && launcher == b"node"
        && (script.ends_with("bin/bob") || script.ends_with("bobshell/dist/bob.js"))
    {
        return Some(RuntimeWrapper::Bob);
    }

    {
        let known = [
            (
                "node_modules/@earendil-works/pi-coding-agent/dist/cli.js",
                RuntimeWrapper::Pi,
            ),
            (
                "node_modules/@earendil-works/pi-coding-agent/dist/bundle/cli.js",
                RuntimeWrapper::Pi,
            ),
            (
                "node_modules/@oh-my-pi/pi-coding-agent/dist/cli.js",
                RuntimeWrapper::Omp,
            ),
            (
                "node_modules/mastracode/dist/cli.js",
                RuntimeWrapper::Mastracode,
            ),
            (
                "node_modules/mastracode/dist/cli.mjs",
                RuntimeWrapper::Mastracode,
            ),
            (
                "node_modules/@google/gemini-cli/dist/index.js",
                RuntimeWrapper::Gemini,
            ),
            (
                "node_modules/@moonshot-ai/kimi-code/dist/main.mjs",
                RuntimeWrapper::Kimi,
            ),
            (
                "node_modules/@qwen-code/qwen-code/dist/index.js",
                RuntimeWrapper::Qwen,
            ),
            (
                "node_modules/@letta-ai/letta-code/letta",
                RuntimeWrapper::Letta,
            ),
            ("node_modules/cline/bin/cline", RuntimeWrapper::Cline),
            ("node_modules/cline/bin/.cline", RuntimeWrapper::Cline),
        ];
        for (suffix, kind) in known {
            if script.ends_with(suffix) {
                return Some(kind);
            }
        }
        if let Some(base) = script.file_name().and_then(|n| n.to_str()) {
            let low = base.to_ascii_lowercase();
            let stem = low
                .strip_suffix(".mjs")
                .or_else(|| low.strip_suffix(".cjs"))
                .or_else(|| low.strip_suffix(".js"))
                .unwrap_or(&low);
            match stem {
                "pi" => return Some(RuntimeWrapper::Pi),
                "omp" => return Some(RuntimeWrapper::Omp),
                "mastracode" => return Some(RuntimeWrapper::Mastracode),
                "gemini" => return Some(RuntimeWrapper::Gemini),
                "kimi" | "kimi-code" => return Some(RuntimeWrapper::Kimi),
                "qwen" | "qwen-code" => return Some(RuntimeWrapper::Qwen),
                "letta" | "letta-code" => return Some(RuntimeWrapper::Letta),
                _ => {}
            }
        }
    }
    if !node {
        return None;
    }
    let version = script.parent()?;
    let installed = version.parent()?;
    let valid_argv0 = match launcher {
        b"cursor-agent" => argv0 == launcher || absolute(argv0).is_some(),
        b"node" => absolute(argv0).and_then(Path::parent) == Some(version),
        _ => false,
    };
    if valid_argv0
        && executable.parent() == Some(version)
        && script.file_name() == Some(OsStr::new("index.js"))
        && version
            .file_name()
            .is_some_and(|name| !name.to_string_lossy().trim().is_empty())
        && installed.ends_with("cursor-agent/versions")
    {
        Some(RuntimeWrapper::Cursor)
    } else {
        None
    }
}

fn absolute(bytes: &[u8]) -> Option<&Path> {
    let text = str::from_utf8(bytes).ok()?;
    (text.starts_with('/')
        && !text.ends_with('/')
        && !text.chars().any(char::is_control)
        && !text.split('/').any(|part| part == "." || part == ".."))
    .then(|| Path::new(text))
}

#[cfg(test)]
mod tests;
