//! Extract the visible heading and directory from a bounded record prefix.
use crate::{
    conversation::{record, text_at_limit},
    parse_line,
};
use sodashitsu_protocol::{
    agent_conversation::Role,
    agent_report::{Engine, SessionId},
};

pub const HEADER_BYTES: usize = 128 * 1024;
const TITLE_UNITS: usize = 150;
const CWD_UNITS: usize = 4096;

pub struct Header {
    pub title: String,
    pub cwd: Option<String>,
}

pub fn header(engine: Engine, session: &SessionId, prefix: &[u8]) -> Header {
    let prefix = &prefix[..prefix.len().min(HEADER_BYTES)];
    let mut cwd = None;
    let mut title = None;
    for line in prefix.split(|byte| *byte == b'\n') {
        let Some(row) = parse_line(line) else {
            continue;
        };
        if cwd.is_none() {
            let mut value = &row["cwd"];
            if value.is_null() && row["type"] == "session_meta" {
                value = &row["payload"]["cwd"];
            }
            cwd = value
                .as_str()
                .map(|path| text_at_limit(path, CWD_UNITS).0.to_owned());
        }
        if title.is_none()
            && let Some((message, _)) = record(&row, engine, session, 0)
            && message.role == Role::User
        {
            title = Some(heading(&message.text));
        }
        if title.is_some() && cwd.is_some() {
            break;
        }
    }
    Header {
        title: title
            .unwrap_or_else(|| session.as_str()[..session.as_str().len().min(8)].to_owned()),
        cwd,
    }
}

fn heading(text: &str) -> String {
    let mut in_space = false;
    let mut title = String::new();
    for ch in text.chars() {
        let space = ch.is_whitespace() || ch == '\u{feff}';
        if !space || !in_space {
            title.push(if space { ' ' } else { ch });
        }
        in_space = space;
    }
    text_at_limit(&title, TITLE_UNITS).0.to_owned()
}

#[cfg(test)]
mod tests;
