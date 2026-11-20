//! Bounded records from Git's explicit four-field history format.
use crate::json::{self, Limits};
use serde_json::{Value, json as value};
use std::collections::BTreeSet;
use uuid::Uuid;

pub const MAX_COMMITS: usize = 150;
pub const GIT_RECORDS: usize = MAX_COMMITS + 1;
pub const GIT_BYTES: usize = 1024 * 1024;
pub const REPLY_BYTES: usize = 3 * 1024 * 1024;
pub const FORMAT: &str = "--format=%H%x00%P%x00%s%x00%D";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
}

#[derive(PartialEq, Eq)]
pub struct Commit {
    id: String,
    parents: Vec<String>,
    subject: String,
    decorations: String,
}

pub enum History {
    NotRepository,
    Log {
        commits: Vec<Commit>,
        truncated: bool,
    },
}

/// Validate a complete lowercase SHA-1 or SHA-256 object ID.
pub fn object_id(bytes: &[u8]) -> Result<&str, Error> {
    if !matches!(bytes.len(), 40 | 64)
        || !bytes
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
    {
        return Err(Error::Invalid);
    }
    std::str::from_utf8(bytes).map_err(|_| Error::Invalid)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .chars()
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect()
}

impl History {
    pub fn parse(stdout: &[u8]) -> Result<Self, Error> {
        if stdout.len() > GIT_BYTES {
            return Err(Error::Limit);
        }
        let mut commits = Vec::new();
        if stdout.is_empty() {
            return Ok(Self::Log {
                commits,
                truncated: false,
            });
        }
        let bytes = stdout.strip_suffix(&[0]).ok_or(Error::Invalid)?;
        let mut fields = bytes.split(|byte| *byte == 0);
        let mut seen = BTreeSet::new();
        let mut width = None;
        while let Some(bytes) = fields.next() {
            let id = object_id(bytes)?;
            if seen.len() == GIT_RECORDS {
                return Err(Error::Limit);
            }
            if *width.get_or_insert(id.len()) != id.len() || !seen.insert(id) {
                return Err(Error::Invalid);
            }
            let raw_parents = fields.next().ok_or(Error::Invalid)?;
            let subject = fields.next().ok_or(Error::Invalid)?;
            let decorations = fields.next().ok_or(Error::Invalid)?;
            let mut parents = Vec::new();
            if !raw_parents.is_empty() {
                let mut parent_ids = BTreeSet::new();
                for bytes in raw_parents.split(|byte| *byte == b' ') {
                    let parent = object_id(bytes)?;
                    if parent.len() != id.len() || id == parent || !parent_ids.insert(parent) {
                        return Err(Error::Invalid);
                    }
                    parents.push(parent.to_owned());
                }
            }
            if commits.len() < MAX_COMMITS {
                commits.push(Commit {
                    id: id.to_owned(),
                    parents,
                    subject: text(subject),
                    decorations: text(decorations),
                });
            }
        }
        Ok(Self::Log {
            commits,
            truncated: seen.len() > MAX_COMMITS,
        })
    }

    pub fn contains_commit(&self, id: &str) -> bool {
        match self {
            Self::NotRepository => false,
            Self::Log { commits, .. } => commits.iter().any(|commit| commit.id == id),
        }
    }

    pub fn to_value(&self) -> Value {
        let (status, truncated, commits) = match self {
            Self::NotRepository => ("not_repository", false, &[][..]),
            Self::Log { commits, truncated } => ("history", *truncated, commits.as_slice()),
        };
        let commits: Vec<Value> = commits.iter().map(|commit| value!({
            "id":commit.id, "parents":commit.parents, "subject":commit.subject, "decorations":commit.decorations,
        })).collect();
        value!({"status":status,"commits":commits,"truncated":truncated})
    }

    /// Decode a history from an already bounded, duplicate-rejecting envelope.
    pub fn from_value(value: &Value) -> Result<Self, Error> {
        let fields = value
            .as_object()
            .filter(|fields| fields.len() == 3)
            .ok_or(Error::Invalid)?;
        let results = fields
            .get("commits")
            .and_then(Value::as_array)
            .ok_or(Error::Invalid)?;
        let truncated = fields
            .get("truncated")
            .and_then(Value::as_bool)
            .ok_or(Error::Invalid)?;
        match fields.get("status").and_then(Value::as_str) {
            Some("not_repository") if results.is_empty() && !truncated => {
                return Ok(Self::NotRepository);
            }
            Some("history") => {}
            _ => return Err(Error::Invalid),
        }
        if results.len() > MAX_COMMITS {
            return Err(Error::Limit);
        }
        if truncated && results.len() != MAX_COMMITS {
            return Err(Error::Invalid);
        }
        let mut commits = Vec::with_capacity(results.len());
        let mut seen = BTreeSet::new();
        let mut width = None;
        for result in results {
            let record = result
                .as_object()
                .filter(|record| record.len() == 4)
                .ok_or(Error::Invalid)?;
            let id = record
                .get("id")
                .and_then(Value::as_str)
                .ok_or(Error::Invalid)?;
            object_id(id.as_bytes())?;
            if *width.get_or_insert(id.len()) != id.len() || !seen.insert(id) {
                return Err(Error::Invalid);
            }
            let parents = record
                .get("parents")
                .and_then(Value::as_array)
                .ok_or(Error::Invalid)?;
            let mut parent_ids = BTreeSet::new();
            let mut parent_names = Vec::with_capacity(parents.len());
            for value in parents {
                let parent = value.as_str().ok_or(Error::Invalid)?;
                object_id(parent.as_bytes())?;
                if parent.len() != id.len() || parent == id || !parent_ids.insert(parent) {
                    return Err(Error::Invalid);
                }
                parent_names.push(parent.to_owned());
            }
            let string = |key| {
                record
                    .get(key)
                    .and_then(Value::as_str)
                    .filter(|text| !text.chars().any(char::is_control))
                    .map(str::to_owned)
                    .ok_or(Error::Invalid)
            };
            commits.push(Commit {
                id: id.to_owned(),
                parents: parent_names,
                subject: string("subject")?,
                decorations: string("decorations")?,
            });
        }
        Ok(Self::Log { commits, truncated })
    }

    pub fn encode(&self, workspace: Uuid) -> Result<String, Error> {
        if workspace.is_nil() {
            return Err(Error::Invalid);
        }
        let mut document = self.to_value();
        document["version"] = value!(1);
        document["workspace_id"] = value!(workspace);
        json::encode(
            &document,
            Limits {
                input_bytes: REPLY_BYTES,
                output_bytes: REPLY_BYTES,
                max_depth: 6,
                max_nodes: 65_536,
            },
        )
        .map_err(|_| Error::Limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str, parents: &str, subject: &[u8], decorations: &str) -> Vec<u8> {
        [
            id.as_bytes(),
            parents.as_bytes(),
            subject,
            decorations.as_bytes(),
        ]
        .into_iter()
        .flat_map(|field| field.iter().copied().chain([0]))
        .collect()
    }

    #[test]
    fn graph_uses_complete_native_ids_and_keeps_full_decorations_as_one_label() {
        for width in [40, 64] {
            let id = "a".repeat(width);
            let parent_a = "b".repeat(width);
            let parent_b = "c".repeat(width);
            let parents = format!("{parent_a} {parent_b}");
            let decoration = "HEAD -> refs/heads/clean, refs/tags/commas,too";
            let output = record(&id, &parents, "合流".as_bytes(), decoration);
            let encoded = History::parse(&output)
                .unwrap()
                .encode(Uuid::from_u128(1))
                .unwrap();
            let actual: Value = serde_json::from_str(&encoded).unwrap();
            assert_eq!(
                actual,
                value!({"version":1,"workspace_id":Uuid::from_u128(1),"status":"history",
                "commits":[{"id":id,"parents":[parent_a,parent_b],"subject":"合流","decorations":decoration}],
                "truncated":false})
            );
        }
    }

    #[test]
    fn framing_is_strict_and_text_cannot_contain_terminal_controls() {
        let id = "1".repeat(40);
        let mut output = record(&id, "", b"\x1b[33m\xff\nsubject", "\u{009b}decoration");
        let encoded = History::parse(&output)
            .unwrap()
            .encode(Uuid::from_u128(1))
            .unwrap();
        let result: Value = serde_json::from_str(&encoded).unwrap();
        assert_eq!(result["commits"][0]["subject"], "�[33m��subject");
        assert_eq!(result["commits"][0]["decorations"], "�decoration");
        output.pop();
        assert!(matches!(History::parse(&output), Err(Error::Invalid)));
        let output = record(&id, "", b"", "");
        let duplicate = [output.clone(), output.clone()].concat();
        assert!(matches!(History::parse(&duplicate), Err(Error::Invalid)));
        let mixed = [output, record(&"2".repeat(64), "", b"", "")].concat();
        assert!(matches!(History::parse(&mixed), Err(Error::Invalid)));
        assert!(matches!(
            History::parse(&record(&id, &id, b"", "")),
            Err(Error::Invalid)
        ));
        assert!(matches!(
            History::parse(&record(&id, &"F".repeat(40), b"", "")),
            Err(Error::Invalid)
        ));
    }

    #[test]
    fn a_complete_sentinel_distinguishes_150_from_a_longer_log() {
        let mut output = Vec::new();
        for index in 0..MAX_COMMITS {
            output.extend(record(&format!("{index:040x}"), "", b"", ""));
        }
        assert!(
            matches!(History::parse(&output), Ok(History::Log { commits, truncated: false }) if commits.len() == MAX_COMMITS)
        );
        output.extend(record(&format!("{MAX_COMMITS:040x}"), "", b"", ""));
        assert!(
            matches!(History::parse(&output), Ok(History::Log { commits, truncated: true }) if commits.len() == MAX_COMMITS)
        );
        output.extend(record(&format!("{GIT_RECORDS:040x}"), "", b"", ""));
        assert!(matches!(History::parse(&output), Err(Error::Limit)));
        assert!(matches!(
            History::parse(&vec![0; GIT_BYTES + 1]),
            Err(Error::Limit)
        ));
    }

    #[test]
    fn empty_repository_differs_from_a_directory_without_git() {
        let workspace = Uuid::from_u128(1);
        let history = History::parse(b"").unwrap().encode(workspace).unwrap();
        let missing = History::NotRepository.encode(workspace).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&history).unwrap()["status"],
            "history"
        );
        assert_eq!(
            serde_json::from_str::<Value>(&missing).unwrap()["status"],
            "not_repository"
        );
    }

    #[test]
    fn json_has_its_own_measured_limit_after_lossy_decoding() {
        let id = "a".repeat(40);
        let overhead = record(&id, "", b"", "").len();
        let full = record(&id, "", &vec![0xff; GIT_BYTES - overhead], "");
        assert_eq!(full.len(), GIT_BYTES);
        assert!(matches!(
            History::parse(&full).unwrap().encode(Uuid::from_u128(1)),
            Err(Error::Limit)
        ));
        let escaped = record(&id, "", &vec![b'\\'; GIT_BYTES - overhead], "");
        let reply = History::parse(&escaped)
            .unwrap()
            .encode(Uuid::from_u128(1))
            .unwrap();
        assert!((GIT_BYTES..=REPLY_BYTES).contains(&reply.len()));
    }
}
