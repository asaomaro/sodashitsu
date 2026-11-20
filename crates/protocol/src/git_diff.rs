//! Structured, bounded results for a committed diff from the system Git.
use crate::{
    git_history::{Error, GIT_BYTES, REPLY_BYTES, object_id},
    json::{self, Limits},
};
use serde_json::json as value;
use uuid::Uuid;

pub const OBJECT_FORMAT: &str = "--batch-check=%(objectname) %(objecttype)";
pub const PROBE_BYTES: usize = 32 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectType {
    Commit,
    Tree,
    Blob,
    Tag,
    Submodule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectEntry<'a> {
    Missing,
    Found { id: &'a str, kind: ObjectType },
}

/// A line excludes its record delimiter. Missing identity must match the query
/// verbatim, including the tree path if one was specified.
pub fn object_entry<'a>(query: &[u8], line: &'a [u8]) -> Result<ObjectEntry<'a>, Error> {
    let split = line
        .iter()
        .rposition(|byte| *byte == b' ')
        .ok_or(Error::Invalid)?;
    let (name, kind) = line.split_at(split);
    let kind = match &kind[1..] {
        b"missing" if name == query => return Ok(ObjectEntry::Missing),
        b"commit" => ObjectType::Commit,
        b"tree" => ObjectType::Tree,
        b"blob" => ObjectType::Blob,
        b"tag" => ObjectType::Tag,
        b"submodule" => ObjectType::Submodule,
        _ => return Err(Error::Invalid),
    };
    Ok(ObjectEntry::Found {
        id: object_id(name)?,
        kind,
    })
}

#[derive(Debug, PartialEq, Eq)]
pub struct Patch(String);

impl Patch {
    pub fn parse(raw: &[u8]) -> Result<Self, Error> {
        if raw.len() > GIT_BYTES {
            return Err(Error::Limit);
        }
        let text = String::from_utf8_lossy(raw)
            .chars()
            .map(|character| {
                if character.is_control() && !matches!(character, '\n' | '\t') {
                    '\u{fffd}'
                } else {
                    character
                }
            })
            .collect();
        Ok(Self(text))
    }

    /// Decode text that has already been normalized for the wire.
    pub fn from_normalized_text(text: &str) -> Result<Self, Error> {
        if text.len() > REPLY_BYTES {
            return Err(Error::Limit);
        }
        if text
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\t'))
        {
            return Err(Error::Invalid);
        }
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

pub enum CommitDiff {
    NotRepository,
    CommitNotFound,
    NotCommit,
    Diff(Patch),
}

impl CommitDiff {
    pub fn encode(self, workspace: Uuid, commit: &str) -> Result<String, Error> {
        if workspace.is_nil() {
            return Err(Error::Invalid);
        }
        let id = object_id(commit.as_bytes())?;
        let (status, patch) = match self {
            Self::NotRepository => ("not_repository", String::new()),
            Self::CommitNotFound => ("commit_not_found", String::new()),
            Self::NotCommit => ("not_commit", String::new()),
            Self::Diff(patch) => ("diff", patch.into_string()),
        };
        json::encode(
            &value!({"version":1,"workspace_id":workspace,"commit_id":id,"status":status,"patch":patch}),
            Limits { input_bytes: REPLY_BYTES, output_bytes: REPLY_BYTES, max_depth: 3, max_nodes: 16 },
        ).map_err(|_| Error::Limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const WORKSPACE: &str = "0452ef55-ed70-4f22-9fd7-0c2b457f8f2e";

    #[test]
    fn object_check_requires_full_ids_and_exact_missing_queries() {
        let oid40 = "a".repeat(40);
        let oid64 = "b".repeat(64);
        for (wire, kind) in [
            ("commit", ObjectType::Commit),
            ("tree", ObjectType::Tree),
            ("blob", ObjectType::Blob),
            ("tag", ObjectType::Tag),
            ("submodule", ObjectType::Submodule),
        ] {
            let line = format!("{oid64} {wire}");
            assert_eq!(
                object_entry(oid40.as_bytes(), line.as_bytes()),
                Ok(ObjectEntry::Found { id: &oid64, kind })
            );
        }
        let query = format!("{oid40}^1:sub/path with spaces");
        let missing = format!("{query} missing");
        assert_eq!(
            object_entry(query.as_bytes(), missing.as_bytes()),
            Ok(ObjectEntry::Missing)
        );
        assert_eq!(
            object_entry(oid40.as_bytes(), missing.as_bytes()),
            Err(Error::Invalid)
        );
        for line in ["short commit", "tree only", "missing", " bad", ""] {
            assert_eq!(
                object_entry(oid40.as_bytes(), line.as_bytes()),
                Err(Error::Invalid)
            );
        }
    }

    #[test]
    fn patch_preserves_lines_tabs_and_removes_control_sequences() {
        let id = "a".repeat(40);
        let workspace = Uuid::parse_str(WORKSPACE).unwrap();
        let patch = Patch::parse(b"+change\x1b[3m\r\n-\ttext\xff\n").unwrap();
        let wire = CommitDiff::Diff(patch).encode(workspace, &id).unwrap();
        let decoded: serde_json::Value = serde_json::from_str(&wire).unwrap();
        assert_eq!(
            decoded,
            value!({"version":1,"workspace_id":WORKSPACE,"commit_id":id,
                                    "status":"diff","patch":"+change\u{fffd}[3m\u{fffd}\n-\ttext\u{fffd}\n"})
        );
        for (result, status) in [
            (CommitDiff::Diff(Patch::parse(b"").unwrap()), "diff"),
            (CommitDiff::NotRepository, "not_repository"),
            (CommitDiff::CommitNotFound, "commit_not_found"),
            (CommitDiff::NotCommit, "not_commit"),
        ] {
            let wire = result.encode(workspace, &"1".repeat(64)).unwrap();
            let parsed: serde_json::Value = serde_json::from_str(&wire).unwrap();
            assert_eq!(parsed["status"], status);
            assert_eq!(parsed["patch"], "");
        }
    }

    #[test]
    fn git_stdout_and_encoded_patch_have_separate_budgets() {
        assert!(matches!(
            Patch::parse(&vec![b' '; GIT_BYTES + 1]),
            Err(Error::Limit)
        ));
        let patch = CommitDiff::Diff(Patch::parse(&vec![1; GIT_BYTES]).unwrap());
        assert_eq!(
            patch.encode(Uuid::parse_str(WORKSPACE).unwrap(), &"5".repeat(40)),
            Err(Error::Limit)
        );
    }
}
