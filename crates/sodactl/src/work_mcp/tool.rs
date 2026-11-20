use super::{Fault, INVALID_PARAMS};
use crate::project_read::FileObservation;
use serde::Deserialize;
use serde_json::{Value, json};
use sodashitsu_workspace_files::{Id, RelativePath, pane_exec as wire};

mod file;

pub(super) enum Input {
    Exec(wire::Request),
    File(FileObservation),
}

const NAME: &str = "remote_work";
const DEFAULT_TIMEOUT_MS: u64 = 30_000;

pub(super) fn list() -> Value {
    let id = json!({
        "type":"string",
        "format":"uuid",
        "pattern":"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$",
        "not":{"const":"00000000-0000-0000-0000-000000000000"},
        "description":"Choose a fresh canonical non-nil UUID before starting a new command. Use that same execution ID for Status or Cancel.",
    });
    let control = |action| {
        json!({
            "additionalProperties":false,
            "required":["operation","action","exec_id"],
            "properties":{"operation":{"const":"exec"},"action":{"const":action},"exec_id":id},
        })
    };
    let start = json!({
        "additionalProperties":false,
        "required":["operation","action","exec_id","command"],
        "properties":{
            "operation":{"const":"exec"},"action":{"const":"start"},"exec_id":id,
            "command":{
                "type":"string","minLength":1,"maxLength":sodashitsu_protocol::project_exec::COMMAND_BYTES,
                "description":"Nonblank shell command with no NUL characters, at most 16 KiB when UTF-8 encoded.",
            },
            "cwd":{"type":"string","description":"Project-relative directory. The project root is the default."},
            "timeout_ms":{"type":"integer","minimum":1,"maximum":300000,"default":DEFAULT_TIMEOUT_MS},
        },
    });
    let mut choices = vec![start, control("status"), control("cancel")];
    choices.extend(file::schema());
    json!({
        "tools":[{
            "name":NAME,
            "description":"Read or search files and run commands in the fixed connected project. An execution Start returns a receipt. Use the execution ID for Status or explicit Cancel. If a Start receipt is lost, check Status with the same ID instead of resubmitting a command.",
            "inputSchema":{"type":"object","oneOf":choices},
        }],
    })
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Arguments {
    Start {
        exec_id: Id,
        command: String,
        #[serde(default = "project_root")]
        cwd: RelativePath,
        #[serde(default = "default_timeout")]
        timeout_ms: u64,
    },
    Status {
        exec_id: Id,
    },
    Cancel {
        exec_id: Id,
    },
}

fn project_root() -> RelativePath {
    RelativePath::parse("").expect("project root")
}

fn default_timeout() -> u64 {
    DEFAULT_TIMEOUT_MS
}

fn execution(arguments: Value) -> Option<wire::Request> {
    let input = serde_json::from_value(arguments).ok()?;
    let (exec_id, operation) = match input {
        Arguments::Start {
            exec_id,
            command,
            cwd,
            timeout_ms,
        } => {
            let command = wire::CommandText::new(command.into_boxed_str()).ok()?;
            let timeout = wire::Timeout::from_millis(timeout_ms).ok()?;
            (
                exec_id,
                wire::Operation::Start {
                    command,
                    directory: cwd,
                    timeout,
                },
            )
        }
        Arguments::Status { exec_id } => (exec_id, wire::Operation::Status),
        Arguments::Cancel { exec_id } => (exec_id, wire::Operation::Cancel),
    };
    Some(wire::Request {
        exec_id,
        operation,
        expected_input: None,
    })
}

fn operation(value: Value) -> Option<Input> {
    let Value::Object(mut arguments) = value else {
        return None;
    };
    let operation = arguments.remove("operation")?;
    let arguments = Value::Object(arguments);
    match operation.as_str()? {
        "exec" => execution(arguments).map(Input::Exec),
        "file" => file::parse(arguments).map(Input::File),
        _ => None,
    }
}

pub(super) fn call(
    params: Option<Value>,
    mut exchange: impl FnMut(Input) -> (Value, bool),
) -> Result<Value, Fault> {
    let Some(Value::Object(mut params)) = params else {
        return Err(INVALID_PARAMS);
    };
    if params.remove("_meta").is_some_and(|meta| !meta.is_object()) {
        return Err(INVALID_PARAMS);
    }
    let name = params.remove("name").ok_or(INVALID_PARAMS)?;
    let arguments = params.remove("arguments").unwrap_or_else(|| json!({}));
    if !params.is_empty() || !arguments.is_object() {
        return Err(INVALID_PARAMS);
    }
    if name.as_str().ok_or(INVALID_PARAMS)? != NAME {
        return Err(Fault(-32602, "Unknown tool"));
    }
    let (value, failed) = match operation(arguments) {
        Some(command) => exchange(command),
        None => (json!({"error":"invalid_arguments"}), true),
    };
    Ok(json!({"isError":failed,"content":[{"type":"text","text":value.to_string()}]}))
}
