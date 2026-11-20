use super::{Fault, INVALID_PARAMS};
use crate::project_read::{FileObservation, GitObservation};
use serde::Deserialize;
use serde_json::{Value, json};
use sodashitsu_tasks::machine_operator::project_skill;
use sodashitsu_workspace_files::{Id, RelativePath, limits, pane_edit, pane_exec as wire};

mod edit;
mod file;
mod git;
mod memory;
mod skill;

pub(super) enum Input {
    Edit(pane_edit::Request),
    Exec(wire::Request),
    File(FileObservation),
    Git(GitObservation),
    Memory(sodashitsu_protocol::work_memory::Action),
    Skill(project_skill::Operation),
}

const NAME: &str = "remote_work";
const DEFAULT_TIMEOUT_MS: u64 = 30_000;

pub(super) fn list() -> Value {
    // A single object is understood by both engines. Dispatch still validates
    // the exact permitted arguments for the selected operation and action.
    json!({
        "tools":[{
            "name":NAME,
            "description":"Read project rules and skills, manage work memos, read, search or edit files, inspect Git, and run commands in the fixed connected project. An execution Start returns a receipt. Use the execution ID for Status or explicit Cancel. If a Start receipt is lost, check Status with the same ID instead of resubmitting a command.",
            "inputSchema":{
                "type":"object",
                "required":["operation","action"],
                "additionalProperties":false,
                "properties":{
                    "operation":{"type":"string","enum":["exec","file","git","edit","skill","memory"]},
                    "action":{
                        "type":"string","enum":["start","status","cancel","read","list","search","history","diff","show","save","write"],
                        "description":"For exec use start, status or cancel. For file use read, list or search. For git use status, history, diff or show. For skill use list or read. For memory use list, read or write. For edit use read, save or status. If a save receipt is lost, check status with the same document ID. Include only fields for the selected action.",
                    },
                    "exec_id":{
                        "type":"string","format":"uuid",
                        "pattern":"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$",
                        "description":"Required for every exec action. Choose a fresh canonical non-nil UUID for start. Reuse the same ID for status or cancel.",
                    },
                    "command":{
                        "type":"string","minLength":1,"maxLength":sodashitsu_protocol::project_exec::COMMAND_BYTES,
                        "description":"Required for exec start. Nonblank shell command, at most 16 KiB in UTF-8 with no NUL.",
                    },
                    "cwd":{
                        "type":"string",
                        "description":"Optional project-relative working directory for exec start. The default is the project root.",
                    },
                    "timeout_ms":{
                        "type":"integer","minimum":1,"maximum":300000,
                        "description":"Optional time limit for exec start, in milliseconds. The default is 30000.",
                    },
                    "path":{
                        "type":"string",
                        "description":"Required UTF-8 project-relative file path for file read and every edit action. For file list or search, an omitted or empty path selects the project root. For git diff or show, an omitted path selects the entire fixed project. For skill read, an optional path selects a resource inside the chosen skill.",
                    },
                    "document_id":{
                        "type":"string","format":"uuid",
                        "description":"Required for edit save and status. Use the document ID returned by edit read.",
                    },
                    "version":{
                        "type":"string","pattern":"^[0-9a-f]{64}$",
                        "description":"For edit save, use the SHA-256 version returned by edit read. For memory write, use the content_version returned by memory read for an update and omit version for creation.",
                    },
                    "text":{
                        "type":"string","maxLength":limits::TEXT_BYTES,
                        "description":"Required for edit save. Complete UTF-8 replacement content, up to 512 KiB in bytes, no NUL. Empty text is allowed.",
                    },
                    "name":{
                        "type":"string",
                        "description":"For memory read and write, the filename of a note in the originating B pane.",
                    },
                    "content":{
                        "type":"string",
                        "description":"For memory write, UTF-8 memo text up to 256 KiB.",
                    },
                    "kind":{
                        "type":"string","enum":["codex","claude"],
                        "description":"Required for skill list to select the corresponding engine rules and skills.",
                    },
                    "catalogue_id":{
                        "type":"string","format":"uuid",
                        "description":"Required for skill read. Use a current catalogue ID from skill list.",
                    },
                    "item_id":{
                        "type":"string","format":"uuid",
                        "description":"Required for skill read. Use the rule or skill ID in that catalogue.",
                    },
                    "query":{
                        "type":"string","minLength":1,"maxLength":limits::QUERY_BYTES,
                        "description":"Required for file search. Literal search query, at most 256 bytes in UTF-8.",
                    },
                    "mode":{
                        "type":"string","enum":["name","text"],
                        "description":"Optional for file search. The default is text.",
                    },
                    "case_sensitive":{
                        "type":"boolean",
                        "description":"Optional for file search. The default is false.",
                    },
                    "commit_id":{
                        "type":"string","pattern":"^([0-9a-f]{40}|[0-9a-f]{64})$",
                        "description":"Required for git show. Complete SHA-1 or SHA-256 ID from git history.",
                    },
                    "staged":{
                        "type":"boolean",
                        "description":"Optional for git diff. True selects staged changes. The default is unstaged.",
                    },
                },
            },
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

enum ArgumentError {
    Invalid,
    MemoryLimit,
}

fn operation(value: Value) -> Result<Input, ArgumentError> {
    use ArgumentError::{Invalid, MemoryLimit};
    let Value::Object(mut arguments) = value else {
        return Err(Invalid);
    };
    let operation = arguments.remove("operation").ok_or(Invalid)?;
    let arguments = Value::Object(arguments);
    let input = match operation.as_str().ok_or(Invalid)? {
        "edit" => edit::parse(arguments).map(Input::Edit),
        "exec" => execution(arguments).map(Input::Exec),
        "file" => file::parse(arguments).map(Input::File),
        "git" => git::parse(arguments).map(Input::Git),
        "memory" => {
            use sodashitsu_protocol::work_memory::Error;
            return memory::parse(arguments)
                .map(Input::Memory)
                .map_err(|error| match error {
                    Error::Invalid => Invalid,
                    Error::Limit => MemoryLimit,
                });
        }
        "skill" => skill::parse(arguments).map(Input::Skill),
        _ => None,
    };
    input.ok_or(Invalid)
}

pub(super) fn is_large_write(params: &Value) -> bool {
    if params["name"].as_str() != Some(NAME) {
        return false;
    }
    let args = &params["arguments"];
    matches!(
        (args["operation"].as_str(), args["action"].as_str()),
        (Some("edit"), Some("save")) | (Some("memory"), Some("write"))
    )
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
        Ok(command) => exchange(command),
        Err(ArgumentError::Invalid) => (json!({"error":"invalid_arguments"}), true),
        Err(ArgumentError::MemoryLimit) => {
            let reason = sodashitsu_tasks::machine_operator::project_memory::Failure::ResourceLimit;
            (
                json!({"error":{"name":"ProjectMemoryError","message":reason.code()}}),
                true,
            )
        }
    };
    Ok(json!({"isError":failed,"content":[{"type":"text","text":value.to_string()}]}))
}
