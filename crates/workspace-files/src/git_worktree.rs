//! Bounded results from Git status and working-tree diff.
use crate::{Error, FilePath, GitDiffMode, Id, Result, limits};
use serde::Serialize;
use serde_json::{Value, json};
use sodashitsu_protocol::{
    git_diff::Patch,
    git_history::{GIT_BYTES, REPLY_BYTES},
    json::{self as wire, Limits},
};
use std::{collections::HashSet, str};

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    path: String,
    status: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Changes {
    NotRepository,
    Changed(Vec<Change>),
}

fn change_status(code: &[u8]) -> Result<&str> {
    let valid = match code {
        b"??" | b"DD" | b"AU" | b"UD" | b"UA" | b"DU" | b"AA" | b"UU" => true,
        [index, worktree] => {
            let ordinary = b" MTAD";
            code != b"  " && ordinary.contains(index) && ordinary.contains(worktree)
        }
        _ => false,
    };
    if !valid {
        return Err(Error::Invalid);
    }
    str::from_utf8(code).map_err(|_| Error::Invalid)
}

fn project_change(name: &str, status: &str) -> Result<Change> {
    // An embedded repository can appear as one untracked directory.
    let directory = status == "??" && name.ends_with('/');
    let file = name.strip_suffix('/').filter(|_| directory).unwrap_or(name);
    let mut path = String::from(FilePath::parse(file)?);
    if directory {
        path.push('/');
    }
    Ok(Change {
        path,
        status: status.to_owned(),
    })
}

fn record<'a>(bytes: &mut &'a [u8]) -> Result<&'a [u8]> {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .ok_or(Error::Invalid)?;
    let value = &bytes[..end];
    *bytes = &bytes[end + 1..];
    Ok(value)
}

fn path_in_project<'a>(raw: &'a [u8], prefix: Option<&[u8]>) -> Result<&'a str> {
    let raw = match prefix {
        Some(prefix) => raw
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_prefix(b"/"))
            .ok_or(Error::Invalid)?,
        None => raw,
    };
    str::from_utf8(raw).map_err(|_| Error::Invalid)
}

impl Changes {
    pub fn parse(mut bytes: &[u8], prefix: Option<&[u8]>) -> Result<Self> {
        if bytes.len() > GIT_BYTES {
            return Err(Error::Limit);
        }
        let mut files = Vec::new();
        let mut seen = HashSet::new();
        while !bytes.is_empty() {
            if files.len() == limits::LIST_ENTRIES {
                return Err(Error::Limit);
            }
            let row = record(&mut bytes)?;
            let [first, second, b' ', raw @ ..] = row else {
                return Err(Error::Invalid);
            };
            let code = [*first, *second];
            let status = change_status(&code)?;
            let name = path_in_project(raw, prefix)?;
            let untracked = status == "??";
            if !seen.insert((name, untracked)) {
                return Err(Error::Invalid);
            }
            files.push(project_change(name, status)?);
        }
        Ok(Self::Changed(files))
    }

    pub fn encode(self, workspace: Id) -> Result<String> {
        let mut document = self.to_value();
        document["version"] = json!(1);
        document["workspace_id"] = json!(workspace);
        encode(&document)
    }

    pub fn to_value(&self) -> Value {
        match self {
            Self::NotRepository => json!({"status":"not_repository","files":[]}),
            Self::Changed(files) => json!({"status":"changes","files":files}),
        }
    }

    /// Decode a change set from a bounded, duplicate-rejecting envelope.
    pub fn from_value(value: &Value) -> Result<Self> {
        let document = value
            .as_object()
            .filter(|m| m.len() == 2)
            .ok_or(Error::Invalid)?;
        let rows = document
            .get("files")
            .and_then(Value::as_array)
            .ok_or(Error::Invalid)?;
        match document.get("status").and_then(Value::as_str) {
            Some("not_repository") if rows.is_empty() => return Ok(Self::NotRepository),
            Some("changes") => {}
            _ => return Err(Error::Invalid),
        }
        if rows.len() > limits::LIST_ENTRIES {
            return Err(Error::Limit);
        }
        let mut seen = HashSet::with_capacity(rows.len());
        let mut files = Vec::with_capacity(rows.len());
        for row in rows {
            let row = row
                .as_object()
                .filter(|m| m.len() == 2)
                .ok_or(Error::Invalid)?;
            let name = row
                .get("path")
                .and_then(Value::as_str)
                .ok_or(Error::Invalid)?;
            let status = row
                .get("status")
                .and_then(Value::as_str)
                .ok_or(Error::Invalid)?;
            let status = change_status(status.as_bytes())?;
            if !seen.insert((name, status == "??")) {
                return Err(Error::Invalid);
            }
            files.push(project_change(name, status)?);
        }
        Ok(Self::Changed(files))
    }
}

/// Git's combined raw/patch output starts with NUL-separated header/path pairs
/// and an empty field. A pathspec that widened to a directory has another name.
pub fn single_file_patch<'a>(mut bytes: &'a [u8], path: &FilePath) -> Result<Option<&'a [u8]>> {
    if bytes.len() > GIT_BYTES {
        return Err(Error::Limit);
    }
    if bytes.is_empty() {
        return Ok(Some(bytes));
    }
    let mut matched = false;
    loop {
        let header = record(&mut bytes)?;
        if header.is_empty() {
            return if matched && !bytes.is_empty() {
                Ok(Some(bytes))
            } else {
                Err(Error::Invalid)
            };
        }
        if header[0] != b':' || header.len() < 3 || !header.iter().all(u8::is_ascii) {
            return Err(Error::Invalid);
        }
        if record(&mut bytes)? != path.as_str().as_bytes() {
            return Ok(None);
        }
        matched = true;
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum WorktreeDiff {
    NotRepository,
    Diff(Patch),
    Untracked(Patch),
}

impl WorktreeDiff {
    pub fn encode(self, workspace: Id, mode: GitDiffMode) -> Result<String> {
        let mut document = self.to_value();
        document["version"] = json!(1);
        document["workspace_id"] = json!(workspace);
        document["mode"] = json!(mode);
        encode(&document)
    }

    pub fn valid_for(&self, mode: GitDiffMode, path: Option<&FilePath>) -> bool {
        !matches!(self, Self::Untracked(_)) || (mode == GitDiffMode::Unstaged && path.is_some())
    }

    pub fn to_value(&self) -> Value {
        let (status, patch) = match self {
            Self::NotRepository => ("not_repository", ""),
            Self::Diff(patch) => ("diff", patch.as_str()),
            Self::Untracked(patch) => ("untracked", patch.as_str()),
        };
        json!({"status": status, "patch": patch})
    }

    pub fn from_value(value: &Value) -> Result<Self> {
        let document = value
            .as_object()
            .filter(|map| map.len() == 2)
            .ok_or(Error::Invalid)?;
        let patch = document
            .get("patch")
            .and_then(Value::as_str)
            .ok_or(Error::Invalid)?;
        let parse = || {
            Patch::from_normalized_text(patch).map_err(|error| match error {
                sodashitsu_protocol::git_history::Error::Limit => Error::Limit,
                _ => Error::Invalid,
            })
        };
        match document.get("status").and_then(Value::as_str) {
            Some("not_repository") if patch.is_empty() => Ok(Self::NotRepository),
            Some("diff") => parse().map(Self::Diff),
            Some("untracked") => parse().map(Self::Untracked),
            _ => Err(Error::Invalid),
        }
    }
}

fn encode(value: &Value) -> Result<String> {
    wire::encode(
        value,
        Limits {
            input_bytes: REPLY_BYTES,
            output_bytes: REPLY_BYTES,
            max_depth: 4,
            max_nodes: 3 * limits::LIST_ENTRIES + 16,
        },
    )
    .map_err(|_| Error::Limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace() -> Id {
        Id::parse("0452ef55-ed70-4f22-9fd7-0c2b457f8f2e").unwrap()
    }

    #[test]
    fn status_keeps_both_columns_conflicts_and_literal_file_names() {
        let bytes =
            "MM area/a\0 M area/日本語\0D  area/deleted\0UU area/a conflict\0?? area/untracked\0";
        let data = Changes::parse(bytes.as_bytes(), Some(b"area")).unwrap();
        let reply: Value = serde_json::from_str(&data.encode(workspace()).unwrap()).unwrap();
        assert_eq!(reply["status"], "changes");
        assert_eq!(
            reply["files"],
            json!([
                {"path":"a","status":"MM"},
                {"path":"日本語","status":" M"},
                {"path":"deleted","status":"D "},
                {"path":"a conflict","status":"UU"},
                {"path":"untracked","status":"??"}
            ]),
        );
    }

    #[test]
    fn status_rejects_nonfile_wrong_scope_and_invalid_frames() {
        for invalid in [
            b"M  adjacent/a\0".as_slice(),
            b"M  area-other/a\0",
            b"M  area\0",
            b"M  area/\0",
            b"M  area/a//b\0",
            b"M  area/a\0M  area/a\0",
            b"M  area/\xff\0",
            b"M  area/a",
            b"R  area/a\0area/b\0",
            b"M Xarea/a\0",
            b"   area/a\0",
            b"\0",
        ] {
            assert!(
                Changes::parse(invalid, Some(b"area")).is_err(),
                "{invalid:?}"
            );
        }
    }

    #[test]
    fn staged_delete_and_untracked_replacement_can_share_a_name() {
        let data = Changes::parse(
            b"D  nested/recreated\0?? nested/recreated\0?? nested/repo/\0",
            Some(b"nested"),
        )
        .unwrap();
        let reply: Value = serde_json::from_str(&data.encode(workspace()).unwrap()).unwrap();
        assert_eq!(
            reply["files"],
            json!([
                {"path":"recreated","status":"D "},
                {"path":"recreated","status":"??"},
                {"path":"repo/","status":"??"},
            ]),
        );
    }

    #[test]
    fn status_caps_records_and_separates_clean_and_absent_repositories() {
        let mut bytes = (0..limits::LIST_ENTRIES)
            .flat_map(|n| format!("?? {n}\0").into_bytes())
            .collect::<Vec<_>>();
        assert!(
            Changes::parse(&bytes, None)
                .unwrap()
                .encode(workspace())
                .is_ok()
        );
        bytes.extend_from_slice(b"?? over\0");
        assert!(matches!(Changes::parse(&bytes, None), Err(Error::Limit)));
        assert!(matches!(
            Changes::parse(&vec![0; GIT_BYTES + 1], None),
            Err(Error::Limit)
        ));
        let clean = Changes::parse(b"", None)
            .unwrap()
            .encode(workspace())
            .unwrap();
        let absent = Changes::NotRepository.encode(workspace()).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&clean).unwrap()["files"],
            json!([])
        );
        assert_eq!(
            serde_json::from_str::<Value>(&absent).unwrap()["status"],
            "not_repository"
        );
    }

    #[test]
    fn raw_records_reject_an_expanded_single_path_before_publishing_patch() {
        let header = b":100644 100644 3367afd 0000000 M\0";
        let patch = b"diff --git a/file b/file\n+modified\n";
        let path = FilePath::parse("file").unwrap();
        let wire = [header.as_slice(), b"file\0\0", patch].concat();
        assert_eq!(
            single_file_patch(&wire, &path).unwrap(),
            Some(patch.as_slice())
        );
        let expanded = [
            header.as_slice(),
            b"file/child\0",
            header,
            b"file/other\0\0",
            patch,
        ]
        .concat();
        assert_eq!(single_file_patch(&expanded, &path).unwrap(), None);
        assert_eq!(single_file_patch(b"", &path).unwrap(), Some(b"".as_slice()));
        for bad in [
            b"\0".as_slice(),
            b"header\0file\0\0patch",
            b":bad\0file\0",
            b":bad\0file\0\0",
        ] {
            assert!(single_file_patch(bad, &path).is_err());
        }
    }

    #[test]
    fn diff_wire_keeps_mode_and_separates_untracked_and_patch() {
        let untracked = WorktreeDiff::Untracked(Patch::parse(b"text\t\x1b\n").unwrap())
            .encode(workspace(), GitDiffMode::Unstaged)
            .unwrap();
        let reply: Value = serde_json::from_str(&untracked).unwrap();
        assert_eq!(reply["mode"], "unstaged");
        assert_eq!(reply["status"], "untracked");
        assert_eq!(reply["patch"], "text\t\u{fffd}\n");
        let staged = WorktreeDiff::Diff(Patch::parse(b"").unwrap())
            .encode(workspace(), GitDiffMode::Staged)
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&staged).unwrap()["status"],
            "diff"
        );
    }
}
