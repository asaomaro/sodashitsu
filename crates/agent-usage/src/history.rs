//! Extract the visible heading and directory from a bounded record prefix.
use crate::{
    conversation::{
        agy_message_text, copilot_message_text, cursor_message_text, grok_message_text,
        message_text, muse_matches, muse_message_text, text_at_limit,
    },
    parse_line,
};
use sodashitsu_protocol::{
    agent_conversation::Role,
    agent_report::{ReportedEngine, SessionId},
};

pub const HEADER_BYTES: usize = 128 * 1024;
const TITLE_UNITS: usize = 150;
const CWD_UNITS: usize = 4096;

pub struct Header {
    pub title: String,
    pub cwd: Option<String>,
}

pub fn header(engine: ReportedEngine, session: &SessionId, prefix: &[u8]) -> Header {
    let prefix = &prefix[..prefix.len().min(HEADER_BYTES)];
    let mut cwd = None;
    let mut title = None;
    for line in prefix.split(|byte| *byte == b'\n') {
        let Some(row) = parse_line(line) else {
            continue;
        };
        if engine == ReportedEngine::Muse && !muse_matches(&row, session) {
            continue;
        }
        if cwd.is_none() && !matches!(engine, ReportedEngine::Grok | ReportedEngine::Cursor) {
            let value = if engine == ReportedEngine::Muse {
                if row["payload_type"] == "runtime.session.metadata"
                    && row["payload"]["kind"] == "metadata"
                {
                    &row["payload"]["record"]["workspace_root"]
                } else {
                    &serde_json::Value::Null
                }
            } else if row["cwd"].is_null() && row["type"] == "session_meta" {
                &row["payload"]["cwd"]
            } else {
                &row["cwd"]
            };
            cwd = value
                .as_str()
                .map(|path| text_at_limit(path, CWD_UNITS).0.to_owned());
        }
        if title.is_none()
            && let Some((Role::User, text)) = (match engine {
                ReportedEngine::Core(core) => message_text(&row, core),
                ReportedEngine::Copilot => copilot_message_text(&row),
                ReportedEngine::Agy => agy_message_text(&row),
                ReportedEngine::Muse => muse_message_text(&row, session),
                ReportedEngine::Grok => grok_message_text(&row),
                ReportedEngine::Cursor => cursor_message_text(&row),
            })
        {
            title = Some(heading(&text));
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
    let mut remaining = TITLE_UNITS;
    for ch in text.chars() {
        let space = ch.is_whitespace() || ch == '\u{feff}';
        if space && in_space {
            continue;
        }
        let visible = if space { ' ' } else { ch };
        let units = visible.len_utf16();
        if units > remaining {
            break;
        }
        title.push(visible);
        remaining -= units;
        in_space = space;
    }
    title
}

#[cfg(test)]
mod tests;
