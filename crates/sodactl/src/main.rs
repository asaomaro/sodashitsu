use serde_json::{Value, json};
mod agent_fork;
mod agent_hook;
mod agent_integrations;
mod agent_keys;
mod agent_monitor;
mod agent_names;
mod agent_prompt;
mod agent_read;
mod agent_session_tools;
mod agent_start;
mod approval_reply;
mod board;
mod cdp_bridge;
mod client;
mod ext;
mod graph_reads;
mod handoff;
mod machines;
mod operations;
mod pane_display;
mod pane_invocation;
mod pane_question;
mod plugin;
mod project_exec;
mod project_read;
#[cfg(target_os = "linux")]
mod project_transport;
mod shortcuts;
mod statusline_run;
mod web_preview;
mod work_items;
#[cfg(target_os = "linux")]
mod work_mcp;
mod workspace;
mod ws_client;
use sodashitsu_extension_host::lines::{LineItem, LineReader};
use sodashitsu_protocol::{FRAME_VERSION, Frame, decode_frame};
use std::{
    env,
    ffi::OsString,
    fs::File,
    io::{self, Read, Write},
    process::ExitCode,
};

const MAX_INPUT: usize = 16 * 1024 * 1024;
const USAGE: &str = "Usage: sodactl agent rename PANE|@NAME (--name NAME|--clear) --url URL [--ca-file ABS]\n       sodactl agent start PANE --engine claude|codex [--name NAME] --url URL [--ca-file ABS] [--timeout MS] [-- ARG ...]\n       sodactl agent prompt PANE|@NAME --text TEXT [--wait [--until idle|working|blocked] [--timeout MS]] --url URL [--ca-file ABS]\nUsage: sodactl ext list|reload --url URL [--ca-file ABS]\n       sodactl ext log|restart REF --url URL [--ca-file ABS]\nExt success: {phase: observed, result: ...}; errors: {phase, code}. Exit 0 success, 1 unobserved, 2 not sent, 3 rejected. After outcome_unknown, inspect list and logs before acting.\nUsage: sodactl login|session|state|logout --url URL [--ca-file ABS]\n       sodactl workspace list --url URL [--ca-file ABS]\n       sodactl workspace create --cwd ABS --shell ABS --url URL [--ca-file ABS]\n       sodactl workspace rename --workspace UUID --label LABEL --url URL [--ca-file ABS]\n       sodactl workspace close --workspace UUID --confirm UUID --url URL [--ca-file ABS]\n       sodactl workspace project get|clear --workspace UUID --url URL [--ca-file ABS]\n       sodactl workspace project set --workspace UUID --path ABS --url URL [--ca-file ABS]\n       sodactl workspace project operation --operation-id UUID --url URL [--ca-file ABS]\n       sodactl workspace reference list --workspace UUID --kind claude|codex --url URL [--ca-file ABS]\n       sodactl workspace reference read --catalogue-id UUID --item-id UUID [--path REL] --url URL [--ca-file ABS]\n       sodactl workspace file scope --workspace UUID --url URL [--ca-file ABS]\n       sodactl workspace file list --workspace UUID [--path REL] --url URL [--ca-file ABS]\n       sodactl workspace file read --workspace UUID --path REL --url URL [--ca-file ABS]\n       sodactl workspace file search --workspace UUID --query TEXT --mode name|text [--path REL] [--case-sensitive] --url URL [--ca-file ABS]\n       sodactl workspace file save|status --document-id UUID --url URL [--ca-file ABS]\n       sodactl workspace git status|history --workspace UUID --url URL [--ca-file ABS]\n       sodactl workspace git show --workspace UUID --commit HEX [--path REL] --url URL [--ca-file ABS]\n       sodactl workspace git diff --workspace UUID [--staged] [--path REL] --url URL [--ca-file ABS]\n       sodactl workspace binding status --workspace UUID --pane UUID --run UUID --url URL [--ca-file ABS]\n       sodactl workspace binding prepare set --target-workspace UUID --expect-revision UUID|none --workspace UUID --pane UUID --run UUID --url URL [--ca-file ABS]\n       sodactl workspace binding prepare clear --expect-revision UUID --workspace UUID --pane UUID --run UUID --url URL [--ca-file ABS]\n       sodactl workspace binding set --confirm UUID --target-workspace UUID --expect-revision UUID|none --workspace UUID --pane UUID --run UUID --url URL [--ca-file ABS]\n       sodactl workspace binding clear --confirm UUID --expect-revision UUID --workspace UUID --pane UUID --run UUID --url URL [--ca-file ABS]\n       sodactl workspace memory context --binding-revision UUID --workspace UUID --pane UUID --run UUID --url URL [--ca-file ABS]\n       sodactl workspace memory list --context UUID --binding-revision UUID --workspace UUID --pane UUID --run UUID --url URL [--ca-file ABS]\n       sodactl workspace memory read NAME --context UUID --binding-revision UUID --workspace UUID --pane UUID --run UUID --url URL [--ca-file ABS]\n       sodactl workspace memory write NAME --context UUID --binding-revision UUID --expect-version new|SHA256 --workspace UUID --pane UUID --run UUID --url URL [--ca-file ABS] < FILE\n       sodactl machine list --url URL [--ca-file ABS]\n       sodactl machine add --label LABEL --target SSH --remote-state-dir DIR --url URL\n       sodactl machine replace UUID --label LABEL --target SSH --remote-state-dir DIR --url URL\n       sodactl machine rename UUID --label LABEL --url URL\n       sodactl machine enable|disable|remove|reconnect UUID --url URL\n       sodactl machine status|cancel --runtime-id UUID --operation-id UUID --url URL\n       sodactl state --machine UUID --url URL\n       sodactl pane info|status UUID --machine UUID --url URL\n       sodactl pane status --current (Linux)\n       sodactl pane split --current --direction right|down (Linux)\n       sodactl agent integrations --url URL [--ca-file ABS] [--json]\n       sodactl agent list --url URL [--ca-file ABS]\n       sodactl agent read PANE|@NAME [--lines N] --url URL [--ca-file ABS]\n       sodactl agent wait PANE|@NAME --until idle|working|blocked [--timeout MS] --url URL [--ca-file ABS]\n       sodactl agent get|usage|subagents --workspace UUID --pane UUID --run UUID --url URL [--ca-file ABS]\n       sodactl agent send-keys TARGET|@NAME KEY... --url URL [--ca-file ABS]\n       sodactl agent fork TARGET --url URL [--worktree BRANCH [--first-notice]] [--ca-file ABS] [--no-wait] [--timeout MS] [--json]\n       sodactl agent reply-approval REQUEST approve|cancel (Linux pane)\n       sodactl graph show [--json] --url URL [--ca-file ABS]\n       sodactl graph history [LINE] [--limit N] [--json] --url URL [--ca-file ABS]\n       sodactl graph pause|resume --url URL [--ca-file ABS]\n       sodactl graph link add|set|rm|pause|resume ... --url URL [--ca-file ABS]\n       sodactl agent report-hook --engine claude|codex|copilot|agy|muse|grok|cursor [--after for cursor] (Linux hooks)\n       sodactl ask [--timeout MS] < form.json (Linux)\n       sodactl display --help (Linux)\n       sodactl preview register --name NAME --port PORT [--replace] (Linux pane)\n       sodactl preview list|viewers|stop ID|remove ID (Linux pane)\n       sodactl preview open [APP] [--viewer VIEWER] (Linux pane)\n       sodactl preview helper --url URL --viewer UUID [--machine UUID] [--ca-file ABS]\n       sodactl work file read --path PATH (Linux operator pane)\n       sodactl work file read --edit --path PATH (Linux operator pane)\n       sodactl work file write --path PATH --document-id UUID --version SHA256 < FILE (Linux operator pane)\n       sodactl work file status --path PATH --document-id UUID (Linux operator pane)\n       sodactl work file list [--path PATH] (Linux operator pane)\n       sodactl work file search --query QUERY [--path PATH] [--mode name|text] [--case-sensitive] (Linux operator pane)\n       sodactl work skill list --kind codex|claude (Linux operator pane)\n       sodactl work skill read --catalogue-id UUID --item-id UUID [--path FILE] (Linux operator pane)\n       sodactl work git status (Linux operator pane)\n       sodactl work git history (Linux operator pane)\n       sodactl work git show COMMIT [--path PATH | --path=PATH] (Linux operator pane)\n       sodactl work git diff [--staged] [--path PATH | --path=PATH] (Linux operator pane)\n       sodactl work exec [--cwd DIR] [--timeout MS] [--id UUID] -- COMMAND (Linux operator pane)\n       sodactl work exec status|cancel UUID (Linux operator pane)\n       sodactl work mcp (Linux operator pane)\n       sodactl work handoff --workspace UUID --pane UUID --run UUID --machine UUID --target-workspace UUID --url URL [--ca-file ABS]\nMachine changes accept --runtime-id UUID --expected-revision UUID --operation-id UUID together. HTTP commands accept --ca-file ABS.\n       sodactl plugin pack SOURCE --out OUTPUT [--timeout-ms N]\n       sodactl plugin inspect INPUT [--timeout-ms N]\n       sodactl plugin install INPUT (--state-dir DIR|--project-dir DIR) [--timeout-ms N]\n       sodactl plugin list (--state-dir DIR|--project-dir DIR) [--timeout-ms N]\n       sodactl plugin enable|disable|remove ID (--state-dir DIR|--project-dir DIR) [--timeout-ms N]\n       sodactl plugin operations KEY (--pane|--tab|--workspace|--instance) PREFIX --url URL [--ca-file ABS]\n       sodactl plugin call KEY OP (--pane|--tab|--workspace|--instance) PREFIX --params JSON [--operation-id UUID] --url URL [--ca-file ABS]\n       sodactl plugin operation UUID --url URL [--ca-file ABS]\nURL: verified HTTPS, or loopback HTTP\nHTTP login reads SODA_TOKEN. Other HTTP commands read SODA_SESSION.\nDevelopment diagnostics:\n       sodactl debug frame-inspect --hex HEX\n       sodactl debug frame-inspect --file PATH\n       sodactl debug line-inspect --hex HEX\n       sodactl debug line-inspect --file PATH";

struct Failure {
    name: &'static str,
    message: String,
    code: u8,
}
impl std::fmt::Debug for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Failure")
            .field("name", &self.name)
            .field("code", &self.code)
            .finish_non_exhaustive()
    }
}
impl Failure {
    fn input(message: impl Into<String>) -> Self {
        Self {
            name: "InputError",
            message: message.into(),
            code: 2,
        }
    }
    fn io(error: io::Error) -> Self {
        Self {
            name: "IOError",
            message: error.to_string(),
            code: 1,
        }
    }
}

fn usage() -> String {
    USAGE.replacen(
        "agent start PANE --engine claude|codex",
        &format!("agent start PANE --engine {}", agent_start::engine_names()),
        1,
    )
}

fn input(args: &[OsString]) -> Result<Vec<u8>, Failure> {
    if args.len() != 4
        || args[0] != "debug"
        || (args[1] != "frame-inspect" && args[1] != "line-inspect")
    {
        return Err(Failure::input(usage()));
    }
    if args[2] == "--hex" {
        let hex = args[3]
            .to_str()
            .ok_or_else(|| Failure::input("hex must be ASCII hexadecimal"))?;
        if hex.len() > MAX_INPUT * 2 {
            return Err(Failure::input("input exceeds 16 MiB"));
        }
        if hex.len() % 2 != 0 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(Failure::input(
                "hex must contain an even number of ASCII hexadecimal digits",
            ));
        }
        Ok(hex
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| {
                // Validation above guarantees both ASCII hex digits and UTF-8 boundaries.
                u8::from_str_radix(std::str::from_utf8(c).expect("validated ASCII"), 16)
                    .expect("validated hex")
            })
            .collect())
    } else if args[2] == "--file" {
        let file = File::open(&args[3]).map_err(Failure::io)?;
        let mut bytes = Vec::new();
        file.take((MAX_INPUT + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(Failure::io)?;
        if bytes.len() > MAX_INPUT {
            return Err(Failure::input("input exceeds 16 MiB"));
        }
        Ok(bytes)
    } else {
        Err(Failure::input(usage()))
    }
}

fn inspect(bytes: &[u8]) -> Result<Value, Failure> {
    let frame = decode_frame(bytes).map_err(|e| Failure {
        name: "FrameError",
        message: e.to_string(),
        code: 2,
    })?;
    Ok(match frame {
        Frame::Output { pane_id, chunk } => {
            json!({"version":FRAME_VERSION,"type":1,"paneId":pane_id,"chunk":chunk})
        }
        Frame::Input { pane_id, bytes } => {
            json!({"version":FRAME_VERSION,"type":3,"paneId":pane_id,"bytes":bytes})
        }
        Frame::Snapshot {
            pane_id,
            cols,
            rows,
            text,
        } => {
            json!({"version":FRAME_VERSION,"type":2,"paneId":pane_id,"cols":cols,"rows":rows,"text":text})
        }
    })
}

fn run(args: &[OsString]) -> Result<(), Failure> {
    if args
        .first()
        .is_some_and(|arg| arg == "login" || arg == "session" || arg == "state" || arg == "logout")
    {
        return client::run(args);
    }
    let mut stdout = io::stdout().lock();
    if args.len() == 1 && (args[0] == "--help" || args[0] == "help") {
        writeln!(stdout, "{}", usage()).map_err(Failure::io)?;
        writeln!(
            stdout,
            "       sodactl agent notes|todos [PANE --url URL [--ca-file ABS]]"
        )
        .map_err(Failure::io)?;
        return stdout.flush().map_err(Failure::io);
    }
    let bytes = input(args)?;
    if args[1] == "line-inspect" {
        let mut reader = LineReader::default();
        reader.push(&bytes);
        while let Some(item) = reader.next_item() {
            let result = match item {
                LineItem::Line { text, bytes } => json!({"kind":"line","text":text,"bytes":bytes}),
                LineItem::TooLong { bytes } => json!({"kind":"too_long","bytes":bytes}),
                LineItem::BadUtf8 { bytes } => json!({"kind":"bad_utf8","bytes":bytes}),
            };
            writeln!(stdout, "{result}").map_err(Failure::io)?;
        }
    } else {
        let result = inspect(&bytes)?;
        writeln!(stdout, "{result}").map_err(Failure::io)?;
    }
    stdout.flush().map_err(Failure::io)
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.len() == 1 && (args[0] == "--version" || args[0] == "-V") {
        println!("sodactl {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if cdp_bridge::matches(&args) {
        return handle_result(cdp_bridge::run(&args).map(|()| ExitCode::SUCCESS));
    }
    // Extract global `--token <TOKEN>` or `--token=<TOKEN>` before `--` (TS `sodactl --token` parity).
    let mut filtered = Vec::with_capacity(args.len());
    let mut after_sep = false;
    let mut prev_expects_value = false;
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let s = arg.to_str();
        if !after_sep && arg == "--" {
            after_sep = true;
            prev_expects_value = false;
            filtered.push(arg);
        } else if !after_sep && !prev_expects_value && arg == "--token" {
            let Some(val) = it.next().and_then(|v| v.into_string().ok()) else {
                return handle_result(Err(Failure::input("--token requires a value")));
            };
            if val.contains('=') {
                // `NAME=VALUE` belongs to `report-metadata --token`, not CLI auth token.
                filtered.push(arg);
                filtered.push(OsString::from(val));
            } else {
                client::set_cli_token(val);
            }
            prev_expects_value = false;
        } else if !after_sep
            && !prev_expects_value
            && let Some(rest) = s.and_then(|v| v.strip_prefix("--token="))
        {
            if rest.is_empty() {
                return handle_result(Err(Failure::input("--token requires a value")));
            }
            if rest.contains('=') {
                filtered.push(arg);
            } else {
                client::set_cli_token(rest.to_owned());
            }
            prev_expects_value = false;
        } else {
            prev_expects_value = !after_sep
                && !prev_expects_value
                && s.is_some_and(|v| {
                    matches!(
                        v,
                        "--text"
                            | "--label"
                            | "--name"
                            | "--expect"
                            | "--source"
                            | "--clear-token"
                            | "--url"
                            | "--ca-file"
                            | "--machine"
                            | "--worktree"
                            | "--until"
                            | "--timeout"
                            | "--cwd"
                            | "--shell"
                            | "--path"
                    )
                });
            filtered.push(arg);
        }
    }
    let mut args = filtered;
    if args.len() >= 3 && args[0] == "--machine" {
        let machine_flag = args[0].clone();
        let machine_val = args[1].clone();
        let mut reordered = args[2..].to_vec();
        reordered.push(machine_flag);
        reordered.push(machine_val);
        if machines::matches(&reordered) {
            args = reordered;
        } else {
            return handle_result(Err(Failure::input(
                "--machine is only supported for state, pane info, and pane status",
            )));
        }
    }
    if args.first().is_some_and(|arg| arg == "board") {
        return board::run(&args[1..]);
    }
    if args.first().is_some_and(|arg| arg == "work-item") {
        return work_items::run(&args[1..]);
    }
    if args.first().is_some_and(|arg| arg == "statusline-run") {
        return statusline_run::run(&args[1..]);
    }
    if matches!(args.as_slice(), [agent, integrations, ..] if agent == "agent" && integrations == "integrations")
    {
        return handle_result(agent_integrations::run(&args[2..]).map(|()| ExitCode::SUCCESS));
    }
    if agent_names::matches(&args) {
        return handle_result(agent_names::run(&args[2..]).map(|()| ExitCode::SUCCESS));
    }
    if agent_start::matches(&args) {
        return handle_result(agent_start::run(&args[2..]));
    }
    if agent_prompt::matches(&args) {
        return handle_result(agent_prompt::run(&args[2..]));
    }
    if graph_reads::control::matches(&args) {
        return graph_reads::control::run(&args[1..]);
    }
    if args.first().is_some_and(|arg| arg == "ext") {
        return ext::run(&args[1..]);
    }
    if matches!(args.as_slice(), [ws, sub, ..] if ws == "workspace" && sub == "report-metadata") {
        return handle_result(shortcuts::run(&args).map(|()| ExitCode::SUCCESS));
    }
    if args.first().is_some_and(|arg| arg == "workspace") {
        return workspace::run(&args[1..]);
    }
    if matches!(args.as_slice(), [work, handoff, ..] if work == "work" && handoff == "handoff") {
        return handle_result(handoff::run(&args[2..]));
    }
    if matches!(args.as_slice(), [work, exec, ..] if work == "work" && exec == "exec") {
        return handle_result(project_exec::run(&args[2..]));
    }
    if args.first().is_some_and(|arg| arg == "skill") {
        if args.len() == 1
            || (args.len() == 2 && (args[1] == "--print" || args[1] == "show"))
        {
            const BUNDLED_SKILL_MD: &str = include_str!("../skills/sodactl/SKILL.md");
            let mut out = io::stdout().lock();
            if out.write_all(BUNDLED_SKILL_MD.as_bytes()).is_err() || out.flush().is_err() {
                return ExitCode::from(1);
            }
            return ExitCode::SUCCESS;
        }
        let mut rewritten = Vec::with_capacity(args.len() + 1);
        rewritten.push(std::ffi::OsString::from("work"));
        rewritten.extend(args);
        return handle_result(project_read::run(&rewritten).map(|()| ExitCode::SUCCESS));
    }
    if args.first().is_some_and(|arg| arg == "exec") {
        return handle_result(project_exec::run(&args[1..]));
    }
    if cdp_bridge::matches(&args) {
        return handle_result(cdp_bridge::run(&args).map(|()| ExitCode::SUCCESS));
    }
    if shortcuts::matches(&args) {
        return handle_result(shortcuts::run(&args).map(|()| ExitCode::SUCCESS));
    }
    #[cfg(target_os = "linux")]
    if matches!(args.as_slice(), [work, mcp, ..] if work == "work" && mcp == "mcp") {
        return handle_result(work_mcp::run(&args[2..]).map(|()| ExitCode::SUCCESS));
    }
    let result = if pane_invocation::matches(&args) {
        pane_invocation::run(&args)
    } else if agent_hook::matches(&args) {
        agent_hook::run(&args)
    } else if agent_keys::matches(&args) {
        agent_keys::run(&args[2..])
    } else if agent_fork::matches(&args) {
        agent_fork::run(&args[2..])
    } else if approval_reply::matches(&args) {
        approval_reply::run(&args[2..])
    } else if agent_monitor::matches(&args) {
        agent_monitor::run(&args)
    } else if agent_read::matches(&args) {
        agent_read::run(&args)
    } else if agent_session_tools::matches(&args) {
        agent_session_tools::run(&args)
    } else if args.first().is_some_and(|arg| arg == "graph") {
        graph_reads::run(&args[1..])
    } else if web_preview::matches(&args) {
        web_preview::run(&args)
    } else if args.first().is_some_and(|arg| arg == "work") {
        project_read::run(&args[1..])
    } else if args.first().is_some_and(|arg| arg == "display") {
        pane_display::run(&args[1..])
    } else if args.first().is_some_and(|arg| arg == "ask") {
        pane_question::run(&args[1..])
    } else {
        if machines::matches(&args) {
            return machines::run(&args);
        }
        if operations::matches(&args) {
            return operations::run(&args);
        }
        if args.first().is_some_and(|arg| arg == "plugin") {
            return plugin::run(&args);
        }
        run(&args)
    };
    handle_result(result.map(|()| ExitCode::SUCCESS))
}

fn handle_result(result: Result<ExitCode, Failure>) -> ExitCode {
    match result {
        Ok(code) => code,
        Err(error) => {
            let value =
                json!({"error":{"name":error.name,"code":error.name,"message":error.message}});
            let _ = writeln!(io::stderr().lock(), "{value}");
            ExitCode::from(error.code)
        }
    }
}
