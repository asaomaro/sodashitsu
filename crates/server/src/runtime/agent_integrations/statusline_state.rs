//! Pure status classification from an actual settings snapshot and sidecar.
use super::{statusline_command as command, statusline_edit as edit};
use base64::{Engine, engine::general_purpose::STANDARD};
use sodashitsu_protocol::statusline_wrap::{Original, Sidecar};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    None,
    Recoverable,
    Installed,
    Detached,
    Invalid,
}
pub struct Status {
    pub state: State,
    pub installed_command: Option<String>,
    pub original: Option<Original>,
}
pub fn classify(settings: Option<&[u8]>, sidecar: Option<&Sidecar>, state_path: &Path) -> Status {
    let invalid = || Status {
        state: State::Invalid,
        installed_command: None,
        original: None,
    };
    let text = match settings {
        None => "{}",
        Some(bytes) => match std::str::from_utf8(bytes) {
            Ok("") => "{}",
            Ok(s) => s,
            Err(_) => return invalid(),
        },
    };
    let obj = match edit::scan(text) {
        Ok(o) => o,
        Err(_) => return invalid(),
    };
    let member = obj.members.iter().find(|m| m.key == "statusLine");
    let value = match member {
        None => None,
        Some(m) => {
            match serde_json::from_str::<serde_json::Value>(&text[m.value_start..m.value_end]) {
                Ok(v) => Some(v),
                Err(_) => return invalid(),
            }
        }
    };
    let current = match &value {
        None => None,
        Some(v) => match (
            v.get("type").and_then(serde_json::Value::as_str),
            v.get("command").and_then(serde_json::Value::as_str),
        ) {
            (Some("command"), Some(c)) => Some(c),
            _ => return invalid(),
        },
    };
    if let Some(current) = current {
        if let Ok(original) = command::recognize(current, state_path) {
            if matches!(original, Original::Sidecar { .. }) && sidecar.is_none() {
                return invalid();
            }
            if let Some(sidecar) = sidecar {
                let original_installed = match edit::scan(&sidecar.installed_text) {
                    Ok(obj) => obj,
                    Err(_) => return invalid(),
                };
                let Some(m) = original_installed
                    .members
                    .iter()
                    .find(|m| m.key == "statusLine")
                else {
                    return invalid();
                };
                let v: serde_json::Value =
                    match serde_json::from_str(&sidecar.installed_text[m.value_start..m.value_end])
                    {
                        Ok(v) => v,
                        Err(_) => return invalid(),
                    };
                if v.get("command").and_then(serde_json::Value::as_str) != Some(current) {
                    return invalid();
                }
            }
            return Status {
                state: State::Installed,
                installed_command: Some(current.to_owned()),
                original: Some(original),
            };
        }
    }
    let state = match sidecar {
        None => State::None,
        Some(s) => {
            let before = match &s.original_file_base64 {
                None => None,
                Some(value) => match STANDARD.decode(value) {
                    Ok(bytes) => Some(bytes),
                    Err(_) => return invalid(),
                },
            };
            if before.as_deref() == settings {
                State::Recoverable
            } else {
                State::Detached
            }
        }
    };
    Status {
        state,
        installed_command: None,
        original: None,
    }
}
#[cfg(test)]
mod tests {
    use super::super::statusline_plan;
    use super::*;
    #[test]
    fn distinguishes_recovery_installed_and_user_replacement() {
        let path = Path::new("/tmp/private/state.json");
        let arg = sodashitsu_protocol::statusline_wrap::encode_original(&Original::Inline {
            version: 1,
            original: None,
            value_text: None,
            file_before: Some("!".into()),
        })
        .unwrap();
        let cmd = command::command(&arg, path).unwrap();
        let (installed, sidecar) = statusline_plan::install(None, &cmd).unwrap();
        assert_eq!(
            classify(None, Some(&sidecar), path).state,
            State::Recoverable
        );
        assert_eq!(
            classify(Some(&installed), Some(&sidecar), path).state,
            State::Installed
        );
        assert_eq!(
            classify(
                Some(br#"{"statusLine":{"type":"command","command":"user"}}"#),
                Some(&sidecar),
                path
            )
            .state,
            State::Detached
        );
        assert_eq!(
            classify(Some(&installed), None, path).state,
            State::Installed
        );
    }
}
