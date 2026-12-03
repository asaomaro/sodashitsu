//! Bounded, shared speaker-list contract for the CLI and desktop.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_BYTES: usize = 256 * 1024;
pub const MAX_SPEAKERS: usize = 1024;
pub const LIMITS: crate::json::Limits = crate::json::Limits {
    input_bytes: MAX_BYTES,
    output_bytes: MAX_BYTES,
    max_depth: 16,
    max_nodes: 65_536,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Speaker {
    pub id: u32,
    pub name: String,
    pub style: String,
}

pub fn valid_label(value: &str) -> bool {
    !value.is_empty() && value.len() <= 256 && !value.chars().any(char::is_control)
}

pub fn validate(rows: &[Speaker]) -> bool {
    let mut ids = HashSet::new();
    !rows.is_empty()
        && rows.len() <= MAX_SPEAKERS
        && rows.iter().all(|row| {
            row.id <= i32::MAX as u32
                && ids.insert(row.id)
                && valid_label(&row.name)
                && valid_label(&row.style)
        })
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Speaker>, ()> {
    if !bytes.ends_with(b"\n") || bytes.len() > MAX_BYTES {
        return Err(());
    }
    let value = crate::json::parse(bytes, LIMITS).map_err(|_| ())?;
    let rows: Vec<Speaker> = serde_json::from_value(value).map_err(|_| ())?;
    if validate(&rows) { Ok(rows) } else { Err(()) }
}

pub fn encode(rows: &[Speaker]) -> Result<Vec<u8>, ()> {
    if !validate(rows) {
        return Err(());
    }
    let value = serde_json::to_value(rows).map_err(|_| ())?;
    let mut bytes = crate::json::encode(&value, LIMITS)
        .map_err(|_| ())?
        .into_bytes();
    bytes.push(b'\n');
    if bytes.len() > MAX_BYTES {
        return Err(());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contract_rejects_duplicate_ids_unknown_fields_and_missing_newline() {
        let row = Speaker {
            id: 1,
            name: "声".into(),
            style: "通常".into(),
        };
        assert_eq!(
            parse(&encode(&[row.clone()]).unwrap()).unwrap(),
            vec![row.clone()]
        );
        assert!(encode(&[row.clone(), row]).is_err());
        assert!(parse(b"[{\"id\":1,\"name\":\"n\",\"style\":\"s\",\"extra\":0}]\n").is_err());
        assert!(parse(b"[]").is_err());
    }
}
