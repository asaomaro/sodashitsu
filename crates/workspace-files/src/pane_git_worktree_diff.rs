//! Working tree comparisons over the authenticated local operator pane.
use crate::{FilePath, GitDiffMode, git_worktree::WorktreeDiff, limits};
use serde::Deserialize;
use serde_json::{Value, json};
use sodashitsu_protocol::{
    git_history::REPLY_BYTES,
    json::{self as wire, Limits},
};

pub const REQUEST_LINE_BYTES: usize = limits::SMALL_BYTES + 1;
pub const REPLY_LINE_BYTES: usize = REPLY_BYTES + 1;

const REQUEST_LIMITS: Limits = Limits {
    input_bytes: REQUEST_LINE_BYTES - 1,
    output_bytes: REQUEST_LINE_BYTES - 1,
    max_depth: 3,
    max_nodes: 6,
};
const REPLY_LIMITS: Limits = Limits {
    input_bytes: REPLY_BYTES,
    output_bytes: REPLY_BYTES,
    max_depth: 4,
    max_nodes: 10,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub mode: GitDiffMode,
    pub path: Option<FilePath>,
}

impl Selection {
    fn from_value(value: &Value) -> Option<Self> {
        let path = match value.get("path")? {
            Value::Null => None,
            Value::String(path) => Some(FilePath::parse(path).ok()?),
            _ => return None,
        };
        Some(Self {
            mode: GitDiffMode::deserialize(value.get("mode")?).ok()?,
            path,
        })
    }

    fn value(&self) -> Value {
        json!({"version":1,"mode":self.mode,"path":self.path})
    }

    pub fn encode_request(&self) -> Option<Vec<u8>> {
        encode(&self.value(), REQUEST_LIMITS)
    }

    pub fn encode_reply(&self, diff: &WorktreeDiff) -> Option<Vec<u8>> {
        if !diff.valid_for(self.mode, self.path.as_ref()) {
            return None;
        }
        let mut document = self.value();
        document["result"] = diff.to_value();
        encode(&document, REPLY_LIMITS)
    }

    pub fn parse_reply(&self, line: &[u8]) -> Option<WorktreeDiff> {
        let message = parse(line, REPLY_LIMITS, 4)?;
        if Self::from_value(&message)? != *self {
            return None;
        }
        let diff = WorktreeDiff::from_value(message.get("result")?).ok()?;
        diff.valid_for(self.mode, self.path.as_ref())
            .then_some(diff)
    }
}

pub fn parse_request(line: &[u8]) -> Option<Selection> {
    Selection::from_value(&parse(line, REQUEST_LIMITS, 3)?)
}

fn parse(line: &[u8], limits: Limits, fields: usize) -> Option<Value> {
    let raw = line.strip_suffix(b"\n")?;
    if raw.contains(&b'\n') {
        return None;
    }
    let message = wire::parse(raw, limits).ok()?;
    (message.as_object()?.len() == fields && message["version"].as_u64()? == 1).then_some(message)
}

fn encode(value: &Value, limits: Limits) -> Option<Vec<u8>> {
    let mut bytes = wire::encode(value, limits).ok()?.into_bytes();
    bytes.push(b'\n');
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::git_diff::Patch;

    #[test]
    fn request_is_one_line_and_accepts_the_full_relative_path_budget() {
        let selection = Selection {
            mode: GitDiffMode::Unstaged,
            path: Some(FilePath::parse(&"\"".repeat(limits::PATH_BYTES)).unwrap()),
        };
        let request = selection.encode_request().unwrap();
        assert!(request.len() > 4 * 1024 && request.len() <= REQUEST_LINE_BYTES);
        assert_eq!(parse_request(&request), Some(selection));
        for bad in [
            &b"{\"version\":1,\"mode\":\"other\",\"path\":null}\n"[..],
            b"{\"version\":1,\"mode\":\"unstaged\",\"path\":\"../other\"}\n",
            b"{\"version\":1,\"mode\":\"staged\",\"path\":null,\"path\":null}\n",
            b"{\"version\":1,\"mode\":\"staged\",\"path\":null}\n{}\n",
            b"{\"version\":1,\"mode\":\"staged\",\"path\":null,\"run_id\":\"foreign\"}\n",
        ] {
            assert!(parse_request(bad).is_none());
        }
        let mut large = vec![b' '; REQUEST_LINE_BYTES];
        large.extend(request);
        assert!(parse_request(&large).is_none());
    }

    #[test]
    fn response_echoes_the_selection_and_has_a_closed_patch_shape() {
        let selection = Selection {
            mode: GitDiffMode::Unstaged,
            path: Some(FilePath::parse("notes.md").unwrap()),
        };
        for result in [
            WorktreeDiff::NotRepository,
            WorktreeDiff::Diff(Patch::parse(b"").unwrap()),
            WorktreeDiff::Untracked(Patch::parse("本文\n".as_bytes()).unwrap()),
        ] {
            let line = selection.encode_reply(&result).unwrap();
            assert_eq!(selection.parse_reply(&line), Some(result));
            let other = Selection {
                mode: GitDiffMode::Staged,
                path: selection.path.clone(),
            };
            assert!(other.parse_reply(&line).is_none());
        }

        let untracked = WorktreeDiff::Untracked(Patch::parse(b"text").unwrap());
        assert!(
            Selection {
                mode: GitDiffMode::Unstaged,
                path: None,
            }
            .encode_reply(&untracked)
            .is_none()
        );
        let mut oversized = vec![b' '; REPLY_LINE_BYTES];
        oversized.extend(
            selection
                .encode_reply(&WorktreeDiff::NotRepository)
                .unwrap(),
        );
        assert!(selection.parse_reply(&oversized).is_none());
    }
}
