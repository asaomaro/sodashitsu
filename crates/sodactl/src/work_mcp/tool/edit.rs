use serde::Deserialize;
use serde_json::Value;
use sodashitsu_workspace_files::{Id, Text, Version, pane_edit};

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Arguments {
    Read {
        path: String,
    },
    Save {
        path: String,
        document_id: Id,
        version: Version,
        text: Text,
    },
    Status {
        path: String,
        document_id: Id,
    },
}

pub(super) fn parse(value: Value) -> Option<pane_edit::Request> {
    Some(match serde_json::from_value(value).ok()? {
        Arguments::Read { path } => pane_edit::Request::Read(pane_edit::path(&path)?),
        Arguments::Save {
            path,
            document_id,
            version,
            text,
        } => pane_edit::Request::Save {
            path: pane_edit::path(&path)?,
            document_id,
            version,
            text,
        },
        Arguments::Status { path, document_id } => pane_edit::Request::Status {
            path: pane_edit::path(&path)?,
            document_id,
        },
    })
}
