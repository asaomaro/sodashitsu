use crate::{Error, Result};
use serde_json::Value;
pub(crate) fn text(v: Value) -> Result<Value> {
    if v.is_string() {
        Ok(v)
    } else {
        Err(Error::InvalidSession)
    }
}
pub(crate) fn boolean(v: Value) -> Result<Value> {
    if v.is_boolean() {
        Ok(v)
    } else {
        Err(Error::InvalidSession)
    }
}
pub(crate) fn number(v: Value) -> Result<Value> {
    if v.is_number() {
        Ok(v)
    } else {
        Err(Error::InvalidSession)
    }
}
pub(crate) fn string(v: Value, test: impl FnOnce(&str) -> bool) -> Result<Value> {
    if v.as_str().is_some_and(test) {
        Ok(v)
    } else {
        Err(Error::InvalidSession)
    }
}
pub(crate) fn choices(v: Value, options: &[&str]) -> Result<Value> {
    string(v, |s| options.contains(&s))
}
pub(crate) fn codepoints(s: &str) -> usize {
    s.chars().count()
}
pub(crate) fn display(v: Value) -> Result<Value> {
    string(v, |s| {
        (1..=32).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    })
}
pub(crate) fn command(v: Value) -> Result<Value> {
    string(v, |s| {
        (1..=64).contains(&s.len())
            && (s.as_bytes()[0].is_ascii_lowercase() || s.as_bytes()[0].is_ascii_digit())
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
    })
}
pub(crate) fn uuid(v: Value) -> Result<Value> {
    string(v, valid_uuid)
}
fn valid_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 36
        || ![8, 13, 18, 23].into_iter().all(|i| b[i] == b'-')
        || !b
            .iter()
            .enumerate()
            .all(|(i, c)| [8, 13, 18, 23].contains(&i) || c.is_ascii_hexdigit())
    {
        return false;
    }
    s == "00000000-0000-0000-0000-000000000000"
        || s == "ffffffff-ffff-ffff-ffff-ffffffffffff"
        || ((b'1'..=b'8').contains(&b[14]) && b"89abAB".contains(&b[19]))
}
pub(crate) fn device(v: Value) -> Result<Value> {
    uuid(v).map(|v| Value::from(v.as_str().expect("uuid").to_ascii_lowercase()))
}
pub(crate) fn agent(v: Value) -> Result<Value> {
    choices(
        v,
        &[
            "pi", "claude", "codex", "gemini", "cursor", "devin", "agy", "cline", "opencode",
            "copilot", "kimi", "kiro", "droid", "amp", "grok", "hermes", "kilo", "qodercli",
            "qwen", "letta", "maki", "muse", "bob",
        ],
    )
}
pub(crate) fn assistant_name(device: &str) -> String {
    let hex: String = device.chars().filter(|&c| c != '-').collect();
    let mut n = u128::from_str_radix(&hex, 16).expect("validated uuid");
    let mut digits = Vec::new();
    loop {
        digits.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    digits.reverse();
    format!("asst-{}", String::from_utf8(digits).expect("ascii"))
}
