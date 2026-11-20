use serde::{Deserialize, Deserializer};
use serde_json::Value;
use sodashitsu_tasks::machine_operator::project_skill::{Kind, Operation, ReadRequest};
use sodashitsu_workspace_files::{FilePath, Id};

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Arguments {
    List {
        kind: Kind,
    },
    Read {
        catalogue_id: Id,
        item_id: Id,
        #[serde(default, deserialize_with = "specified_path")]
        path: Option<FilePath>,
    },
}

fn specified_path<'de, D: Deserializer<'de>>(input: D) -> Result<Option<FilePath>, D::Error> {
    FilePath::deserialize(input).map(Some)
}

pub(super) fn parse(value: Value) -> Option<Operation> {
    Some(match serde_json::from_value(value).ok()? {
        Arguments::List { kind } => Operation::List(kind),
        Arguments::Read {
            catalogue_id,
            item_id,
            path,
        } => Operation::Read(ReadRequest::new(catalogue_id, item_id, path).ok()?),
    })
}
