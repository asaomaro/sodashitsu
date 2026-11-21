//! Bounded Node wrapper identification from Sodashitsu's fixed ProcessMatcher.ts.
use crate::RuntimeWrapper;
use std::{ffi::OsStr, path::Path, str};

pub(super) fn identify(executable: &[u8], prefix: &[u8]) -> Option<RuntimeWrapper> {
    if !executable.ends_with(b"/node") {
        return None;
    }
    let executable = absolute(executable)?;
    let mut args = prefix
        .split_inclusive(|&byte| byte == 0)
        .map_while(|arg| arg.strip_suffix(&[0]));
    let argv0 = args.next()?;
    let launcher = argv0.rsplit(|&byte| byte == b'/').next()?;
    let first = args.next()?;
    let system_ca = first == b"--use-system-ca";
    let script = absolute(if system_ca { args.next()? } else { first })?;

    if launcher == b"node"
        && !system_ca
        && (script.ends_with("bin/bob") || script.ends_with("bobshell/dist/bob.js"))
    {
        return Some(RuntimeWrapper::Bob);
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
