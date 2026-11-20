use crate::project_read::FileObservation;
use serde::Deserialize;
use serde_json::Value;
use sodashitsu_protocol::pane_invocation::project_read;
use sodashitsu_workspace_files::{SearchMode, operator_search::Filter, pane_listing};

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Arguments {
    Read {
        path: String,
    },
    List {
        #[serde(default)]
        path: String,
    },
    Search {
        query: String,
        #[serde(default)]
        path: String,
        #[serde(default = "text_mode")]
        mode: SearchMode,
        #[serde(default)]
        case_sensitive: bool,
    },
}

fn text_mode() -> SearchMode {
    SearchMode::Text
}

pub(super) fn parse(value: Value) -> Option<FileObservation> {
    match serde_json::from_value(value).ok()? {
        Arguments::Read { path } => {
            project_read::valid_path(&path).then_some(FileObservation::Read(path))
        }
        Arguments::List { path } => pane_listing::path(&path).map(FileObservation::List),
        Arguments::Search {
            query,
            path,
            mode,
            case_sensitive,
        } => Filter::new(&path, &query, mode, case_sensitive).map(FileObservation::Search),
    }
}
