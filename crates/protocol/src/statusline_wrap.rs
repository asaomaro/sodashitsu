//! Current native statusline configuration and receipts.
use crate::json::{self, Limits};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};

pub const MAX_ORIGINAL_ARG: usize = 8192;
pub const MAX_SIDECAR_BYTES: usize = 2 * 1024 * 1024;
pub const INSTALL_METHOD: &str = "agent_statusline_install";
pub const UNINSTALL_METHOD: &str = "agent_statusline_uninstall";
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    None,
    Installed,
    Detached,
    Invalid,
    Unsupported,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MutationOutcome {
    Committed,
    Unchanged,
    Partial,
    OutcomeUnknown,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mutation {
    pub outcome: MutationOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case", deny_unknown_fields)]
pub enum Original {
    Inline {
        version: u8,
        original: Option<serde_json::Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value_text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file_before: Option<String>,
    },
    Sidecar {
        version: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sidecar {
    pub version: u8,
    pub original_command: Option<String>,
    pub original_value_text: Option<String>,
    pub original_file_base64: Option<String>,
    pub installed_text: String,
}

fn bounded(bytes: &[u8], limit: usize) -> Result<serde_json::Value, ()> {
    let limits = Limits {
        input_bytes: limit,
        max_depth: 16,
        max_nodes: 64,
        ..Limits::default()
    };
    json::parse(bytes, limits).map_err(|_| ())
}
pub fn decode_original(arg: &str) -> Result<Original, ()> {
    if arg.len() > MAX_ORIGINAL_ARG {
        return Err(());
    }
    let bytes = URL_SAFE_NO_PAD.decode(arg).map_err(|_| ())?;
    let raw = bounded(&bytes, MAX_ORIGINAL_ARG)?;
    if raw.get("source").and_then(serde_json::Value::as_str) == Some("inline")
        && raw.get("original").is_none()
    {
        return Err(());
    }
    let value: Original = serde_json::from_value(raw).map_err(|_| ())?;
    if match &value {
        Original::Inline { version, .. } | Original::Sidecar { version } => *version,
    } != 1
    {
        return Err(());
    }
    if let Original::Inline {
        original,
        value_text,
        file_before,
        ..
    } = &value
    {
        // "!" records an absent file; otherwise this is URL-safe base64 of
        // actual bytes, including "" for a present empty file.
        if let Some(s) = file_before {
            if s.len() > 512 || (s != "!" && URL_SAFE_NO_PAD.decode(s).is_err()) {
                return Err(());
            }
        }
        if let Some(s) = value_text {
            if original.as_ref() != Some(&bounded(s.as_bytes(), MAX_ORIGINAL_ARG)?) {
                return Err(());
            }
        }
    }
    if !matches!(value, Original::Sidecar { .. }) {
        original_command(&value)?;
    }
    Ok(value)
}
/// `Sidecar` is resolved separately from the private file. Null and empty
/// command remain different. Invalid/non-command statusLine is rejected.
pub fn original_command(value: &Original) -> Result<Option<String>, ()> {
    let object = match value {
        Original::Inline { original: None, .. } => return Ok(None),
        Original::Inline {
            original: Some(v), ..
        } => v.clone(),
        Original::Sidecar { .. } => return Err(()),
    };
    if object.get("type").and_then(serde_json::Value::as_str) != Some("command") {
        return Err(());
    }
    Ok(Some(
        object
            .get("command")
            .and_then(serde_json::Value::as_str)
            .ok_or(())?
            .to_owned(),
    ))
}
pub fn encode_original(value: &Original) -> Result<String, ()> {
    let encoded = URL_SAFE_NO_PAD.encode(serde_json::to_vec(value).map_err(|_| ())?);
    if encoded.len() > MAX_ORIGINAL_ARG {
        return Err(());
    }
    decode_original(&encoded)?;
    Ok(encoded)
}
pub fn encode_best(
    original: Option<serde_json::Value>,
    value_text: Option<String>,
    file: Option<Option<&[u8]>>,
) -> Result<String, ()> {
    let file_before = file.and_then(|f| {
        let value = f.map_or_else(|| "!".to_owned(), |bytes| URL_SAFE_NO_PAD.encode(bytes));
        (value.len() <= 512).then_some(value)
    });
    let full = Original::Inline {
        version: 1,
        original: original.clone(),
        value_text,
        file_before,
    };
    original_command(&full)?;
    if let Ok(value) = encode_original(&full) {
        return Ok(value);
    }
    let compact = Original::Inline {
        version: 1,
        original,
        value_text: None,
        file_before: None,
    };
    if let Ok(value) = encode_original(&compact) {
        return Ok(value);
    }
    encode_original(&Original::Sidecar { version: 1 })
}
pub fn decode_sidecar(bytes: &[u8]) -> Result<Sidecar, ()> {
    let raw = bounded(bytes, MAX_SIDECAR_BYTES)?;
    for name in [
        "original_command",
        "original_value_text",
        "original_file_base64",
    ] {
        if raw.get(name).is_none() {
            return Err(());
        }
    }
    let sidecar: Sidecar = serde_json::from_value(raw).map_err(|_| ())?;
    if sidecar.version != 1 {
        return Err(());
    }
    Ok(sidecar)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_codec_preserves_absent_and_empty() {
        for command in [None, Some(String::new()), Some("printf hello".to_owned())] {
            let value = Original::Inline {
                version: 1,
                original: command.map(|c| serde_json::json!({"type":"command","command":c})),
                value_text: None,
                file_before: None,
            };
            assert_eq!(
                decode_original(&encode_original(&value).unwrap()),
                Ok(value)
            );
        }
        assert!(
            decode_original(
                &URL_SAFE_NO_PAD.encode(br#"{"version":1,"version":1,"source":"sidecar"}"#)
            )
            .is_err()
        );
        assert!(
            decode_original(
                &URL_SAFE_NO_PAD.encode(br#"{"version":1,"source":"sidecar","command":null}"#)
            )
            .is_err()
        );
        assert!(decode_original(&"A".repeat(MAX_ORIGINAL_ARG + 1)).is_err());
    }
    #[test]
    fn details_then_object_then_sidecar() {
        let small = serde_json::json!({"type":"command","command":"echo hi"});
        let s = encode_best(
            Some(small.clone()),
            Some(serde_json::to_string(&small).unwrap()),
            Some(Some(b"{}")),
        )
        .unwrap();
        assert!(matches!(
            decode_original(&s).unwrap(),
            Original::Inline {
                value_text: Some(_),
                file_before: Some(_),
                ..
            }
        ));
        let mut mid = small.clone();
        mid["padding"] = serde_json::json!("x".repeat(5000));
        let text = serde_json::to_string(&mid).unwrap();
        let s = encode_best(Some(mid), Some(text), None).unwrap();
        assert!(matches!(
            decode_original(&s).unwrap(),
            Original::Inline {
                value_text: None,
                ..
            }
        ));
        let huge = serde_json::json!({"type":"command","command":"x".repeat(9000)});
        let s = encode_best(Some(huge), None, None).unwrap();
        assert!(matches!(
            decode_original(&s).unwrap(),
            Original::Sidecar { .. }
        ));
    }
}
