use crate::project_read::FileObservation;
use serde::Deserialize;
use serde_json::{Value, json};
use sodashitsu_protocol::pane_invocation::project_read;
use sodashitsu_workspace_files::{SearchMode, limits, operator_search::Filter, pane_listing};

pub(super) fn schema() -> [Value; 3] {
    let directory = json!({
        "type":"string","default":"",
        "description":"UTF-8 directory relative to the fixed project. An empty string selects the root.",
    });
    [
        json!({
            "additionalProperties":false,
            "required":["operation","action","path"],
            "properties":{
                "operation":{"const":"file"},"action":{"const":"read"},
                "path":{"type":"string","description":"UTF-8 file path relative to the fixed project."},
            },
        }),
        json!({
            "additionalProperties":false,
            "required":["operation","action"],
            "properties":{"operation":{"const":"file"},"action":{"const":"list"},"path":directory},
        }),
        json!({
            "additionalProperties":false,
            "required":["operation","action","query"],
            "properties":{
                "operation":{"const":"file"},"action":{"const":"search"},"path":directory,
                "query":{
                    "type":"string","minLength":1,"maxLength":limits::QUERY_BYTES,
                    "description":"Literal search query, at most 256 UTF-8 bytes.",
                },
                "mode":{"type":"string","enum":["name","text"],"default":"text"},
                "case_sensitive":{"type":"boolean","default":false},
            },
        }),
    ]
}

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
