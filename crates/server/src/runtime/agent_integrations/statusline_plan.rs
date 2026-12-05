//! Pure change planning; persistence must still recheck file identity at commit.
use super::statusline_edit as edit;
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use sodashitsu_protocol::statusline_wrap::{Original, Sidecar};

#[derive(Debug, PartialEq, Eq)]
pub enum Restore {
    Write(Vec<u8>),
    Remove,
    Unchanged,
}

/// File absence and empty file remain distinct. Empty/absent settings are
/// represented as an empty object only while composing the installed document.
pub fn install(original: Option<&[u8]>, command: &str) -> Result<(Vec<u8>, Sidecar), ()> {
    let file = original.unwrap_or_default();
    let text = std::str::from_utf8(file).map_err(|_| ())?;
    let working = if text.is_empty() { "{}" } else { text };
    let object = edit::scan(working)?;
    let (original_value_text, original_command, value) =
        edit::installed_value(working, &object, command)?;
    // Preserve all existing value bytes except the command itself. New values
    // use the same span-aware append formatting as the reference editor.
    let installed = if let Some(raw) = &original_value_text {
        let inner = edit::scan(raw)?;
        let member = inner
            .members
            .iter()
            .find(|m| m.key == "command")
            .ok_or(())?;
        let command_text = serde_json::to_string(command).map_err(|_| ())?;
        let replacement = edit::replace(raw, member, &command_text);
        let outer = object
            .members
            .iter()
            .find(|m| m.key == "statusLine")
            .ok_or(())?;
        edit::replace(working, outer, &replacement)
    } else {
        edit::put(working, &object, &value)?
    };
    let sidecar = Sidecar {
        version: 1,
        original_command,
        original_value_text,
        original_file_base64: original.map(|b| STANDARD.encode(b)),
        installed_text: installed.clone(),
    };
    Ok((installed.into_bytes(), sidecar))
}

/// Only restore a changed document if its current command remains ours. The
/// sidecar and this comparison are not substitutes for a commit-time check.
pub fn uninstall(
    current: &[u8],
    sidecar: &Sidecar,
    installed_command: &str,
) -> Result<Restore, ()> {
    let text = std::str::from_utf8(current).map_err(|_| ())?;
    if text == sidecar.installed_text {
        return match &sidecar.original_file_base64 {
            None => Ok(Restore::Remove),
            Some(s) => Ok(Restore::Write(STANDARD.decode(s).map_err(|_| ())?)),
        };
    }
    let obj = edit::scan(text)?;
    let Some((i, m)) = obj
        .members
        .iter()
        .enumerate()
        .find(|(_, m)| m.key == "statusLine")
    else {
        return Ok(Restore::Unchanged);
    };
    let value: serde_json::Value =
        serde_json::from_str(&text[m.value_start..m.value_end]).map_err(|_| ())?;
    if value.get("type").and_then(serde_json::Value::as_str) != Some("command")
        || value.get("command").and_then(serde_json::Value::as_str) != Some(installed_command)
    {
        return Ok(Restore::Unchanged);
    }
    let restored = match &sidecar.original_value_text {
        Some(raw) => {
            let _: serde_json::Value = serde_json::from_str(raw).map_err(|_| ())?;
            edit::replace(text, m, raw)
        }
        None => edit::remove(text, &obj, i),
    };
    Ok(Restore::Write(restored.into_bytes()))
}

/// Recover from a missing sidecar only when the current native argument carries
/// the original value. A full-file restore requires a reconstructed exact
/// installed document, otherwise restore only the current member.
pub fn uninstall_inline(
    current: &[u8],
    arg: &Original,
    installed_command: &str,
) -> Result<Restore, ()> {
    let Original::Inline {
        original,
        value_text,
        file_before,
        ..
    } = arg
    else {
        return Err(());
    };
    if let Some(before) = file_before {
        let bytes = if before == "!" {
            None
        } else {
            Some(URL_SAFE_NO_PAD.decode(before).map_err(|_| ())?)
        };
        let (expected, sidecar) = install(bytes.as_deref(), installed_command)?;
        if expected == current {
            return uninstall(current, &sidecar, installed_command);
        }
    }
    let original_value_text = match (original, value_text) {
        (None, _) => None,
        (Some(_), Some(text)) => Some(text.clone()),
        (Some(value), None) => Some(serde_json::to_string(value).map_err(|_| ())?),
    };
    let sidecar = Sidecar {
        version: 1,
        original_command: None,
        original_value_text,
        original_file_base64: None,
        installed_text: String::new(),
    };
    uninstall(current, &sidecar, installed_command)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restores_exact_absent_empty_and_changed_other_fields() {
        for original in [
            None,
            Some(&b""[..]),
            Some(&b"{\r\n  \"user\": 1\r\n}\r\n"[..]),
        ] {
            let (installed, sidecar) = install(original, "our-command").unwrap();
            let expected = original.map_or(Restore::Remove, |s| Restore::Write(s.to_vec()));
            assert_eq!(
                uninstall(&installed, &sidecar, "our-command").unwrap(),
                expected
            );
            let current = String::from_utf8(installed)
                .unwrap()
                .replace("\"user\": 1", "\"user\": 2");
            if current.contains("\"user\": 2") {
                let Restore::Write(restored) =
                    uninstall(current.as_bytes(), &sidecar, "our-command").unwrap()
                else {
                    panic!()
                };
                assert!(String::from_utf8(restored).unwrap().contains("\"user\": 2"));
            }
        }
    }
    #[test]
    fn never_overwrites_user_new_command() {
        let (installed, s) = install(
            Some(br#"{"statusLine":{"type":"command","command":"old"}}"#),
            "our-command",
        )
        .unwrap();
        let changed = String::from_utf8(installed)
            .unwrap()
            .replace("our-command", "new-command");
        assert_eq!(
            uninstall(changed.as_bytes(), &s, "our-command").unwrap(),
            Restore::Unchanged
        );
    }
    #[test]
    fn inline_recovers_without_sidecar() {
        let before = br#"{"statusLine":{"type":"command","command":"old","padding":2},"other":1}"#;
        let (installed, _) = install(Some(before), "our-command").unwrap();
        let value = serde_json::json!({"type":"command","command":"old","padding":2});
        let arg = Original::Inline {
            version: 1,
            original: Some(value),
            value_text: Some(r#"{"type":"command","command":"old","padding":2}"#.into()),
            file_before: Some(URL_SAFE_NO_PAD.encode(before)),
        };
        assert_eq!(
            uninstall_inline(&installed, &arg, "our-command").unwrap(),
            Restore::Write(before.to_vec())
        );
        let changed = String::from_utf8(installed)
            .unwrap()
            .replace("\"other\": 1", "\"other\": 2")
            .replace("\"other\":1", "\"other\":2");
        let Restore::Write(restored) =
            uninstall_inline(changed.as_bytes(), &arg, "our-command").unwrap()
        else {
            panic!()
        };
        assert!(String::from_utf8(restored).unwrap().contains("\"other\":2"));
    }
}
