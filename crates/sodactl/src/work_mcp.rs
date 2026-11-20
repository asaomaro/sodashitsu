use crate::{Failure, project_exec, project_read};
use serde_json::{Value, json};
use sodashitsu_extension_host::lines::{LineItem, LineReader};
use sodashitsu_protocol::json::{self as document, Limits};
use std::{
    ffi::OsString,
    io::{self, Read, Write},
};

mod tool;

const PROTOCOL: &str = "2025-11-25";
const INPUT_BYTES: usize = 128 * 1024;
const SAVE_INPUT_BYTES: usize = sodashitsu_workspace_files::limits::LARGE_BYTES + 16 * 1024;
// A Git reply can occupy 3 MiB before it is quoted as MCP text.
const OUTPUT_BYTES: usize = 2 * sodashitsu_protocol::git_history::REPLY_BYTES + 64 * 1024;
const LIMITS: Limits = Limits {
    input_bytes: SAVE_INPUT_BYTES,
    output_bytes: OUTPUT_BYTES,
    max_depth: 16,
    max_nodes: 1024,
};
const MAX_ID: i64 = (1 << 53) - 1;

struct Fault(i32, &'static str);

impl Fault {
    fn reply(self, id: Value) -> Value {
        json!({"jsonrpc":"2.0","id":id,"error":{"code":self.0,"message":self.1}})
    }
}

const INVALID_FRAME: Fault = Fault(-32700, "Invalid JSON frame");
const INVALID_REQUEST: Fault = Fault(-32600, "Invalid request");
const INVALID_PARAMS: Fault = Fault(-32602, "Invalid params");
const NOT_INITIALIZED: Fault = Fault(-32000, "Initialize first");

struct Request {
    id: Option<Value>,
    method: String,
    params: Option<Value>,
}

impl Request {
    fn parse(value: Value) -> Result<Self, Option<Value>> {
        let Value::Object(mut value) = value else {
            return Err(None);
        };
        let id = value.remove("id");
        if id.as_ref().is_some_and(|id| !valid_id(id)) {
            return Err(None);
        }
        if value.remove("jsonrpc").as_ref().and_then(Value::as_str) != Some("2.0") {
            return Err(id);
        }
        let Some(Value::String(method)) = value.remove("method") else {
            return Err(id);
        };
        let params = value.remove("params");
        if method.is_empty() || !value.is_empty() {
            return Err(id);
        }
        Ok(Self { id, method, params })
    }
}

fn valid_id(id: &Value) -> bool {
    id.as_str().map_or_else(
        || {
            id.as_i64()
                .is_some_and(|value| (-MAX_ID..=MAX_ID).contains(&value))
        },
        |value| value.len() <= 128,
    )
}

#[derive(Default, PartialEq, Eq)]
enum Session {
    #[default]
    New,
    AwaitingNotice,
    Ready,
}

impl Session {
    fn handle(
        &mut self,
        item: LineItem,
        exchange: &mut impl FnMut(tool::Input) -> (Value, bool),
    ) -> Option<Value> {
        let LineItem::Line { text, bytes } = item else {
            return Some(INVALID_FRAME.reply(Value::Null));
        };
        let large = bytes > INPUT_BYTES;
        if large && *self != Self::Ready {
            return Some(INVALID_FRAME.reply(Value::Null));
        }
        let request = match document::parse(text.as_bytes(), LIMITS) {
            Ok(value) => Request::parse(value),
            Err(_) if large => return Some(INVALID_FRAME.reply(Value::Null)),
            Err(_) => return Some(Fault(-32700, "Parse error").reply(Value::Null)),
        };
        let request = match request {
            Ok(request) => request,
            Err(_) if large => return Some(INVALID_FRAME.reply(Value::Null)),
            Err(id) => return Some(INVALID_REQUEST.reply(id.unwrap_or(Value::Null))),
        };
        if large
            && !(request.id.is_some()
                && request.method == "tools/call"
                && request.params.as_ref().is_some_and(tool::is_large_write))
        {
            return Some(INVALID_FRAME.reply(Value::Null));
        }
        let Some(id) = request.id else {
            if *self == Self::AwaitingNotice
                && request.method == "notifications/initialized"
                && only_metadata(request.params.as_ref())
            {
                *self = Self::Ready;
            }
            return None;
        };
        Some(
            match self.dispatch(&request.method, request.params, exchange) {
                Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
                Err(fault) => fault.reply(id),
            },
        )
    }

    fn dispatch(
        &mut self,
        method: &str,
        params: Option<Value>,
        exchange: &mut impl FnMut(tool::Input) -> (Value, bool),
    ) -> Result<Value, Fault> {
        if method == "ping" {
            return only_metadata(params.as_ref())
                .then(|| json!({}))
                .ok_or(INVALID_PARAMS);
        }
        if method == "initialize" {
            if *self != Self::New {
                return Err(INVALID_REQUEST);
            }
            if !params.as_ref().is_some_and(initialize_params) {
                return Err(INVALID_PARAMS);
            }
            *self = Self::AwaitingNotice;
            return Ok(json!({
                "protocolVersion":PROTOCOL,
                "capabilities":{"tools":{}},
                "serverInfo":{"name":"sodashitsu-remote-work","version":env!("CARGO_PKG_VERSION")},
            }));
        }
        if *self != Self::Ready {
            return Err(NOT_INITIALIZED);
        }
        match method {
            "tools/list" if only_metadata(params.as_ref()) => Ok(tool::list()),
            "tools/call" => tool::call(params, exchange),
            "tools/list" => Err(INVALID_PARAMS),
            _ => Err(Fault(-32601, "Method not found")),
        }
    }
}

fn only_metadata(params: Option<&Value>) -> bool {
    params.is_none_or(|params| {
        params.as_object().is_some_and(|params| {
            params
                .iter()
                .all(|(key, value)| key == "_meta" && value.is_object())
        })
    })
}

fn initialize_params(params: &Value) -> bool {
    let nonempty = |value: &Value| {
        value
            .as_str()
            .is_some_and(|s| !s.is_empty() && s.len() <= 128)
    };
    nonempty(&params["protocolVersion"])
        && params["capabilities"].is_object()
        && nonempty(&params["clientInfo"]["name"])
        && nonempty(&params["clientInfo"]["version"])
}

fn serve(
    mut input: impl Read,
    mut output: impl Write,
    mut exchange: impl FnMut(tool::Input) -> (Value, bool),
) -> io::Result<()> {
    let mut session = Session::default();
    let mut lines =
        LineReader::with_blank_limit(SAVE_INPUT_BYTES, INPUT_BYTES).expect("MCP line limits");
    let mut chunk = [0; 4096];
    loop {
        let bytes = input.read(&mut chunk)?;
        if bytes == 0 {
            if lines.pending_line_bytes() > INPUT_BYTES {
                write_frame(&mut output, &INVALID_FRAME.reply(Value::Null))?;
            }
            return Ok(());
        }
        lines.push(&chunk[..bytes]);
        while let Some(item) = lines.next_item() {
            let Some(reply) = session.handle(item, &mut exchange) else {
                continue;
            };
            write_frame(&mut output, &reply)?;
        }
    }
}

fn write_frame(output: &mut impl Write, reply: &Value) -> io::Result<()> {
    let response = document::encode(reply, LIMITS).map_err(io::Error::other)?;
    output.write_all(response.as_bytes())?;
    output.write_all(b"\n")?;
    output.flush()
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    if !args.is_empty() {
        return Err(Failure::input("expected sodactl work mcp"));
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(Failure::io)?;
    serve(io::stdin().lock(), io::stdout().lock(), |request| {
        runtime.block_on(async move {
            let output = match request {
                tool::Input::Edit(request) => project_read::observe_edit(request).await,
                tool::Input::Exec(request) => return project_exec::receipt(request).await,
                tool::Input::File(query) => project_read::observe_files(query).await,
                tool::Input::Git(query) => project_read::observe_git(query).await,
                tool::Input::Memory(query) => project_read::observe_memory(query).await,
                tool::Input::Skill(query) => project_read::observe_skill(query).await,
            };
            match output {
                Ok(value) => (value, false),
                Err(error) => (
                    json!({"error":{"name":error.name,"message":error.message}}),
                    true,
                ),
            }
        })
    })
    .map_err(Failure::io)
}

#[cfg(test)]
mod tests;
