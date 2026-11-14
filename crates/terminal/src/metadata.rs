use crate::query::CwdPlatform;
use std::{borrow::Cow, sync::Arc};

/// An immutable, cheap snapshot. Text is shared with the session until its field changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Metadata {
    pub(super) title: Arc<str>,
    pub(super) progress: Option<Arc<str>>,
    pub(super) cwd: Option<Arc<str>>,
}
impl Default for Metadata {
    fn default() -> Self {
        Self {
            title: Arc::from(""),
            progress: None,
            cwd: None,
        }
    }
}
impl Metadata {
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn progress(&self) -> Option<&str> {
        self.progress.as_deref()
    }
    pub fn cwd_hint(&self) -> Option<&str> {
        self.cwd.as_deref()
    }
}

pub(super) fn js_trim(s: &str) -> &str {
    s.trim_matches(|c| {
        matches!(c, '\u{9}'..='\u{d}' | ' ' | '\u{a0}' | '\u{1680}'
        | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}'
        | '\u{205f}' | '\u{3000}' | '\u{feff}')
    })
}
pub(super) fn sanitize_osc(s: &str) -> Cow<'_, str> {
    let excluded = |c: char| matches!(c, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{7f}');
    if s.chars().any(excluded) {
        Cow::Owned(s.chars().filter(|&c| !excluded(c)).collect())
    } else {
        Cow::Borrowed(s)
    }
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let x = (*b.get(i + 1)? as char).to_digit(16)?;
            let y = (*b.get(i + 2)? as char).to_digit(16)?;
            out.push((16 * x + y) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}
fn separator(b: u8) -> bool {
    b == b'/' || b == b'\\'
}

/// Only absolute drive/UNC paths reach this lexical normalizer. It never consults the host FS.
fn windows_absolute(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let (prefix, tail) =
        if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && separator(b[2]) {
            (s[..2].to_owned(), &s[3..])
        } else if b.len() >= 3 && separator(b[0]) && separator(b[1]) && !separator(b[2]) {
            let server_end = s[2..].find(['/', '\\'])? + 2;
            let share_start = server_end + 1;
            if b.get(share_start).is_none_or(|&c| separator(c)) {
                return None;
            }
            let share_end = s[share_start..]
                .find(['/', '\\'])
                .map_or(s.len(), |i| i + share_start);
            (
                format!("\\\\{}\\{}", &s[2..server_end], &s[share_start..share_end]),
                &s[share_end..],
            )
        } else {
            return None;
        };
    let mut parts = Vec::new();
    for part in tail.split(['/', '\\']) {
        match part {
            "" | "." => (),
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    let mut out = prefix;
    out.push('\\');
    out.push_str(&parts.join("\\"));
    if !parts.is_empty() && b.last().is_some_and(|&c| separator(c)) {
        out.push('\\');
    }
    Some(out)
}

pub(super) fn parse_osc7(data: &str, platform: CwdPlatform) -> Option<String> {
    let url = url::Url::parse(data).ok()?;
    if url.scheme() != "file" {
        return None;
    }
    let path = percent_decode(url.path())?;
    let b = path.as_bytes();
    if platform == CwdPlatform::Windows
        && b.len() >= 3
        && b[0] == b'/'
        && b[1].is_ascii_alphabetic()
        && b[2] == b':'
        && (b.len() == 3 || b[3] == b'/')
    {
        return windows_absolute(&format!("{}\\{}", &path[1..3], path.get(4..).unwrap_or("")));
    }
    Some(path)
}
pub(super) fn parse_osc9(data: &str, platform: CwdPlatform) -> Option<String> {
    let path = js_trim(data.strip_prefix("9;")?);
    let path = if path.len() >= 2 && path.starts_with('"') && path.ends_with('"') {
        &path[1..path.len() - 1]
    } else {
        path
    };
    let path = sanitize_osc(path);
    if platform == CwdPlatform::Windows {
        windows_absolute(&path)
    } else if path.starts_with('/') {
        Some(path.into_owned())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_path_cases_match_on_both_declared_platforms() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tools/compat/terminal/query-metadata.json"
        ))
        .unwrap();
        let cases = fixture["pathCases"].as_array().unwrap();
        assert_eq!(cases.len(), 50);
        for c in cases {
            let platform = if c["platform"] == "win32" {
                CwdPlatform::Windows
            } else {
                CwdPlatform::Posix
            };
            let input = c["input"].as_str().unwrap();
            let actual = if c["kind"] == "osc7" {
                parse_osc7(input, platform)
            } else {
                parse_osc9(input, platform)
            };
            assert_eq!(serde_json::to_value(actual).unwrap(), c["expected"], "{c}");
        }
    }
}
