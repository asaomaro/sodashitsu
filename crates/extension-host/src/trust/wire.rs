use super::Record;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Document {
    pub schema_version: u32,
    pub records: Vec<RecordData>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RecordData {
    pub root: String,
    pub id: String,
    pub decision: Decision,
}
#[derive(Deserialize)]
#[serde(tag = "state", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Decision {
    Approved {
        digest: String,
        at_ms: u64,
        entry: Value,
    },
    Denied {
        digest: String,
        at_ms: u64,
        #[serde(deserialize_with = "required_option")]
        previous: Option<Value>,
    },
}
fn required_option<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Option::<Value>::deserialize(d)
}
#[derive(Serialize)]
pub(super) struct DocumentRef<'a> {
    pub schema_version: u32,
    pub records: &'a [Record],
}
