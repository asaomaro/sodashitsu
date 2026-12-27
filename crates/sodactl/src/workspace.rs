use crate::{Failure, client, machines::Server};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use sodashitsu_apps::Id;
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

mod files;
mod git;
mod organize;
mod project;
mod reference;
mod work;

pub(super) struct Error {
    failure: Failure,
    phase: &'static str,
    workspace: Option<Id>,
    operation: Option<Id>,
    document: Option<sodashitsu_workspace_files::Id>,
    result: Option<Value>,
    code: Option<String>,
}
impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        Self {
            failure,
            phase: "not_sent",
            workspace: None,
            operation: None,
            document: None,
            result: None,
            code: None,
        }
    }
}
impl Error {
    fn new(name: &'static str, message: &'static str, phase: &'static str) -> Self {
        Self {
            failure: Failure {
                name,
                message: message.into(),
                code: 1,
            },
            phase,
            workspace: None,
            operation: None,
            document: None,
            result: None,
            code: None,
        }
    }
    fn output(self) -> ExitCode {
        let mut value = json!({"error":{"name":self.failure.name,"message":self.failure.message},"phase":self.phase});
        if let Some(v) = self.workspace {
            value["workspace_id"] = json!(v);
        }
        if let Some(v) = self.operation {
            value["operation_id"] = json!(v);
        }
        if let Some(v) = self.document {
            value["document_id"] = json!(v);
        }
        if let Some(v) = self.result {
            value["result"] = v;
        }
        if let Some(v) = self.code {
            value["code"] = json!(v);
        }
        let _ = writeln!(io::stderr().lock(), "{value}");
        ExitCode::from(self.failure.code)
    }
}
fn syntax() -> Failure {
    Failure::input("invalid workspace command or options")
}
fn parse_id(v: &OsString) -> Result<Id, Failure> {
    Id::parse(v.to_str().ok_or_else(syntax)?).map_err(|_| syntax())
}
fn text(v: &OsString) -> Result<String, Failure> {
    v.to_str().map(str::to_owned).ok_or_else(syntax)
}
fn label(v: &OsString) -> Result<String, Failure> {
    let value = text(v)?;
    if value.len() > sodashitsu_domain::MAX_TEXT_BYTES || value.chars().any(char::is_control) {
        return Err(syntax());
    }
    Ok(value)
}
fn project_path(v: &OsString) -> Result<String, Failure> {
    let value = absolute(v)?;
    if value.len() > sodashitsu_domain::MAX_PROJECT_BYTES {
        return Err(syntax());
    }
    Ok(value)
}
fn absolute(v: &OsString) -> Result<String, Failure> {
    let v = text(v)?;
    if !v.starts_with('/')
        || v.len() > sodashitsu_domain::MAX_TEXT_BYTES
        || v.chars().any(char::is_control)
    {
        return Err(Failure::input("expected an absolute path"));
    }
    Ok(v)
}
enum Action {
    List,
    Organize(organize::Action),
    File(files::Action),
    Git(git::Action),
    Create(String, String),
    Rename(Id, String),
    Close(Id),
    Get(Id),
    Set(Id, Option<String>),
    Operation(Id),
}
struct Args {
    action: Action,
    url: reqwest::Url,
    ca: Option<PathBuf>,
}
impl Args {
    fn parse(args: &[OsString]) -> Result<Self, Failure> {
        let first = args.first().and_then(|s| s.to_str()).ok_or_else(syntax)?;
        if first == "organize" {
            return organize::parse(args);
        }
        if first == "file" || first == "git" {
            return parse_subcommand(first, args);
        }
        let (kind, n) = if first == "project" {
            (args.get(1).and_then(|s| s.to_str()).ok_or_else(syntax)?, 2)
        } else {
            (first, 1)
        };
        let mut o = client::option_pairs(&args[n..], syntax)?;
        let url = match o.remove("--url") {
            Some(v) => text(v)?,
            None => client::default_url(),
        };
        let ca = o.remove("--ca-file").map(Path::new);
        let (url, ca) = client::server(&url, ca)?;
        let action = match (first, kind) {
            ("list", _) => Action::List,
            ("create", _) => Action::Create(
                absolute(o.remove("--cwd").ok_or_else(syntax)?)?,
                absolute(o.remove("--shell").ok_or_else(syntax)?)?,
            ),
            ("rename", _) => Action::Rename(
                parse_id(o.remove("--workspace").ok_or_else(syntax)?)?,
                label(o.remove("--label").ok_or_else(syntax)?)?,
            ),
            ("close", _) => {
                let id = parse_id(o.remove("--workspace").ok_or_else(syntax)?)?;
                if parse_id(o.remove("--confirm").ok_or_else(syntax)?)? != id {
                    return Err(syntax());
                }
                Action::Close(id)
            }
            ("project", "get") => {
                Action::Get(parse_id(o.remove("--workspace").ok_or_else(syntax)?)?)
            }
            ("project", "set") => Action::Set(
                parse_id(o.remove("--workspace").ok_or_else(syntax)?)?,
                Some(project_path(o.remove("--path").ok_or_else(syntax)?)?),
            ),
            ("project", "clear") => {
                Action::Set(parse_id(o.remove("--workspace").ok_or_else(syntax)?)?, None)
            }
            ("project", "operation") => {
                Action::Operation(parse_id(o.remove("--operation-id").ok_or_else(syntax)?)?)
            }
            _ => return Err(syntax()),
        };
        if !o.is_empty() {
            return Err(syntax());
        }
        Ok(Self { action, url, ca })
    }
}

fn parse_subcommand(first: &str, args: &[OsString]) -> Result<Args, Failure> {
    let kind = args.get(1).and_then(|s| s.to_str()).ok_or_else(syntax)?;
    let mut pairs = Vec::new();
    let mut flag = false;
    let flag_name = if first == "file" && kind == "search" {
        "--case-sensitive"
    } else if first == "git" && kind == "diff" {
        "--staged"
    } else {
        ""
    };
    let mut index = 2;
    while index < args.len() {
        if args[index] == flag_name && !flag_name.is_empty() {
            if flag {
                return Err(syntax());
            }
            flag = true;
            index += 1;
        } else {
            if index + 1 >= args.len() {
                return Err(syntax());
            }
            pairs.push(args[index].clone());
            pairs.push(args[index + 1].clone());
            index += 2;
        }
    }
    let mut o = client::option_pairs(&pairs, syntax)?;
    let url = match o.remove("--url") {
        Some(v) => text(v)?,
        None => client::default_url(),
    };
    let ca = o.remove("--ca-file").map(Path::new);
    let (url, ca) = client::server(&url, ca)?;
    let action = if first == "file" {
        Action::File(files::parse(kind, &mut o, flag)?)
    } else {
        Action::Git(git::parse(kind, &mut o, flag)?)
    };
    if !o.is_empty() {
        return Err(syntax());
    }
    Ok(Args { action, url, ca })
}

async fn state(server: &Server) -> Result<sodashitsu_domain::SessionDocument, Error> {
    let reply = server
        .request(Method::GET, "api/v1/state")?
        .send()
        .await
        .map_err(|_| client::network())?;
    let bytes = response(
        reply,
        StatusCode::OK,
        sodashitsu_domain::MAX_DOCUMENT_BYTES + 8192,
    )
    .await?;
    sodashitsu_domain::SessionDocument::parse(&bytes).map_err(|_| client::network().into())
}
async fn response(
    r: reqwest::Response,
    expected: StatusCode,
    limit: usize,
) -> Result<Vec<u8>, Error> {
    let status = r.status();
    if status != expected {
        let code = if client::json_response(&r) {
            client::response_bytes(r, 4096)
                .await
                .ok()
                .and_then(|b| {
                    sodashitsu_protocol::json::parse(
                        &b,
                        sodashitsu_protocol::json::Limits {
                            input_bytes: 4096,
                            output_bytes: 4096,
                            max_depth: 4,
                            max_nodes: 16,
                        },
                    )
                    .ok()
                })
                .and_then(|v| {
                    let outer = v.as_object()?;
                    if outer.len() != 1 {
                        return None;
                    }
                    let error = outer.get("error")?.as_object()?;
                    if error.len() != 1 {
                        return None;
                    }
                    error.get("code")?.as_str().map(str::to_owned)
                })
        } else {
            None
        };
        let auth = matches!(
            (status, code.as_deref()),
            (StatusCode::UNAUTHORIZED, Some("authentication_required"))
                | (StatusCode::FORBIDDEN, Some("origin_or_host_rejected"))
        );
        if auth {
            let mut e: Error = client::unauthorized().into();
            e.phase = "rejected";
            e.code = code;
            return Err(e);
        }
        let known = matches!(
            (status, code.as_deref()),
            (StatusCode::BAD_REQUEST, Some("invalid_request"))
                | (StatusCode::NOT_FOUND, Some("not_found"))
                | (StatusCode::CONFLICT, Some("invalid_request"))
                | (StatusCode::PAYLOAD_TOO_LARGE, Some("input_limit"))
                | (StatusCode::TOO_MANY_REQUESTS, Some("rate_limit"))
        );
        let mut e = if known {
            Error::new("ServerRejected", "server rejected the request", "rejected")
        } else {
            Error::new(
                "OutcomeUnknown",
                "response could not be verified",
                "unknown",
            )
        };
        if known {
            e.code = code;
        }
        return Err(e);
    }
    if !client::json_response(&r) {
        return Err(client::network().into());
    }
    client::response_bytes(r, limit).await.map_err(Into::into)
}
fn current(doc: &sodashitsu_domain::SessionDocument, id: Id) -> Result<Option<String>, Error> {
    doc.snapshot()
        .workspaces
        .iter()
        .find(|w| w.id == id.as_uuid())
        .map(|w| w.project_dir.clone())
        .ok_or_else(|| {
            let mut e = Error::new(
                "WorkspaceNotFound",
                "workspace not found; refresh state",
                "rejected",
            );
            e.workspace = Some(id);
            e
        })
}
async fn mutation(
    server: &Server,
    route: &str,
    body: Value,
    expected: StatusCode,
    workspace: Option<Id>,
    close: bool,
) -> Result<Value, Error> {
    let unknown = || {
        let mut e = Error::new(
            "OutcomeUnknown",
            "request outcome unknown; inspect workspace state before taking further action",
            "unknown",
        );
        e.workspace = workspace;
        e
    };
    let r = match server
        .request(Method::POST, route)?
        .json(&body)
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => {
            let mut e = unknown();
            if let Ok(doc) = state(server).await {
                e.result = Some(json!({"observed":doc}));
            }
            return Err(e);
        }
    };
    let status = r.status();
    let bytes = match response(r, expected, 4096).await {
        Ok(v) => v,
        Err(mut e) => {
            if e.phase == "not_sent" || e.phase == "unknown" {
                let mut unknown = unknown();
                if let Ok(doc) = state(server).await {
                    unknown.result = Some(json!({"observed":doc}));
                }
                return Err(unknown);
            }
            e.workspace = workspace;
            if close && status == StatusCode::TOO_MANY_REQUESTS {
                e.phase = "partial";
                e.failure.message = "close may have stopped panes; inspect workspace state before a new explicit close".into();
            }
            if let Ok(doc) = state(server).await {
                e.result = Some(json!({"observed": doc}));
            }
            return Err(e);
        }
    };
    let v = sodashitsu_protocol::json::parse(
        &bytes,
        sodashitsu_protocol::json::Limits {
            input_bytes: 4096,
            output_bytes: 4096,
            max_depth: 4,
            max_nodes: 32,
        },
    )
    .map_err(|_| unknown())?;
    if let Some(id) = workspace {
        let key = if close { "closed" } else { "updated" };
        if v.as_object().is_none_or(|m| m.len() != 1) || !v[key].is_boolean() {
            return Err(unknown());
        }
        Ok(if close {
            json!({"workspace_id":id,"closed":v[key]})
        } else {
            json!({"workspace_id":id,"updated":v[key]})
        })
    } else {
        if v.as_object().is_none_or(|m| m.len() != 3)
            || ["workspace_id", "tab_id", "pane_id"]
                .iter()
                .any(|key| v[*key].as_str().and_then(|s| Id::parse(s).ok()).is_none())
        {
            return Err(unknown());
        }
        Ok(v)
    }
}
async fn execute(args: Args) -> Result<Value, Error> {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(15);
    let document = match &args.action {
        Action::File(action) => action.document(),
        _ => None,
    };
    let workspace = match &args.action {
        Action::File(action) => action.workspace(),
        Action::Git(action) => Some(action.workspace()),
        _ => None,
    };
    let server = tokio::time::timeout_at(deadline, Server::connect(args.url, args.ca))
        .await
        .map_err(|_| client::network())
        .and_then(|v| v)
        .map_err(|failure| {
            let mut error: Error = failure.into();
            error.document = document;
            error.workspace = workspace;
            error
        })?;
    match args.action {
        Action::Organize(action) => organize::execute(&server, action).await,
        Action::File(action) => files::execute(&server, action).await,
        Action::Git(action) => git::execute(&server, action).await,
        Action::List => {
            let doc = state(&server).await?;
            let s = doc.snapshot();
            Ok(
                json!({"workspaces":s.workspaces.iter().map(|w| json!({"workspace_id":w.id,"label":w.label,"project_dir":w.project_dir})).collect::<Vec<_>>(),"focused_workspace_id":s.focus.as_ref().map(|f| f.workspace_id)}),
            )
        }
        Action::Create(cwd, shell) => {
            mutation(
                &server,
                "api/v1/workspaces",
                json!({"cwd":cwd,"shell":shell}),
                StatusCode::CREATED,
                None,
                false,
            )
            .await
        }
        Action::Rename(id, label) => {
            mutation(
                &server,
                "api/v1/workspace-operations",
                json!({"op":"rename_workspace","workspace_id":id,"label":label}),
                StatusCode::OK,
                Some(id),
                false,
            )
            .await
        }
        Action::Close(id) => {
            mutation(
                &server,
                "api/v1/workspace-operations",
                json!({"op":"close_workspace","workspace_id":id}),
                StatusCode::OK,
                Some(id),
                true,
            )
            .await
        }
        Action::Get(id) => {
            Ok(json!({"workspace_id":id,"project_dir":current(&state(&server).await?, id)?}))
        }
        Action::Set(id, path) => project::set(&server, id, path, deadline).await,
        Action::Operation(id) => project::operation(&server, id, deadline).await,
    }
}
pub(super) fn run(args: &[OsString]) -> ExitCode {
    if args.first().is_some_and(|arg| arg == "reference") {
        return reference::run(args);
    }
    if args
        .first()
        .is_some_and(|arg| arg == "binding" || arg == "memory")
    {
        return work::run(args);
    }
    let result = (|| -> Result<(), Error> {
        let args = Args::parse(args)?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| client::network())?;
        let value = rt.block_on(execute(args))?;
        writeln!(io::stdout().lock(), "{value}").map_err(Failure::io)?;
        Ok(())
    })();
    result.map_or_else(Error::output, |()| ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn http_fixture(status: u16, body: &str, requests: usize) -> Server {
        let _ = rustls::crypto::ring::default_provider().install_default();
        use std::{
            io::{Read, Write},
            net::TcpListener,
            thread,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let body = body.to_owned();
        thread::spawn(move || {
            for index in 0..requests {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(2)))
                    .unwrap();
                let mut request = Vec::new();
                let mut chunk = [0; 4096];
                loop {
                    let n = stream.read(&mut chunk).unwrap();
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&chunk[..n]);
                    if let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&request[..end]);
                        let length = headers
                            .lines()
                            .find_map(|line| {
                                let (key, value) = line.split_once(':')?;
                                key.eq_ignore_ascii_case("content-length")
                                    .then(|| value.trim().parse::<usize>().ok())
                                    .flatten()
                            })
                            .unwrap_or(0);
                        if request.len() >= end + 4 + length {
                            break;
                        }
                    }
                }
                let (status, body) = if index == 0 {
                    (status, body.as_str())
                } else {
                    (503, "{}")
                };
                let reply = format!(
                    "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        Server::fixture(http, format!("http://{address}/").parse().unwrap())
    }
    #[tokio::test]
    async fn http_auth_error_requires_exact_status_and_bounded_json() {
        let cases = [
            (
                401,
                r#"{"error":{"code":"authentication_required"}}"#,
                "rejected",
                3,
            ),
            (
                403,
                r#"{"error":{"code":"origin_or_host_rejected"}}"#,
                "rejected",
                3,
            ),
            (401, r#"{"error":{"code":"other"}}"#, "unknown", 1),
            (
                403,
                r#"{"error":{"code":"authentication_required"}}"#,
                "unknown",
                1,
            ),
            (
                401,
                r#"{"error":{"code":"authentication_required","code":"authentication_required"}}"#,
                "unknown",
                1,
            ),
            (401, "{", "unknown", 1),
        ];
        for (status, body, phase, exit) in cases {
            let server = http_fixture(status, body, 1);
            let reply = server
                .request(Method::POST, "api/v1/workspace-operations")
                .unwrap()
                .send()
                .await
                .unwrap();
            let e = response(reply, StatusCode::OK, 4096).await.err().unwrap();
            assert_eq!(e.phase, phase);
            assert_eq!(e.failure.code, exit);
            if phase == "unknown" {
                assert!(e.code.is_none());
            }
        }
    }
    #[tokio::test]
    async fn mutation_auth_response_preserves_workspace_and_send_phase() {
        let id = Id::parse("11111111-1111-4111-8111-111111111111").unwrap();
        for (body, phase, exit) in [
            (
                r#"{"error":{"code":"authentication_required"}}"#,
                "rejected",
                3,
            ),
            (r#"{"error":{"code":"fake"}}"#, "unknown", 1),
        ] {
            let server = http_fixture(401, body, 2);
            let e = mutation(
                &server,
                "api/v1/workspace-operations",
                json!({"op":"close_workspace","workspace_id":id}),
                StatusCode::OK,
                Some(id),
                true,
            )
            .await
            .err()
            .unwrap();
            assert_eq!(e.phase, phase);
            assert_eq!(e.failure.code, exit);
            assert_eq!(e.workspace, Some(id));
        }
    }
    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }
    #[test]
    fn destructive_operations_require_exact_id_and_explicit_confirmation() {
        let id = "11111111-1111-4111-8111-111111111111";
        let other = "22222222-2222-4222-8222-222222222222";
        assert!(
            Args::parse(&args(&[
                "close",
                "--workspace",
                id,
                "--confirm",
                id,
                "--url",
                "http://127.0.0.1:1234"
            ]))
            .is_ok()
        );
        assert!(
            Args::parse(&args(&[
                "close",
                "--workspace",
                id,
                "--confirm",
                other,
                "--url",
                "http://127.0.0.1:1234"
            ]))
            .is_err()
        );
        assert!(
            Args::parse(&args(&[
                "close",
                "--workspace",
                id,
                "--url",
                "http://127.0.0.1:1234"
            ]))
            .is_err()
        );
        assert!(
            Args::parse(&args(&[
                "close",
                "--workspace",
                "11111111",
                "--confirm",
                "11111111",
                "--url",
                "http://127.0.0.1:1234"
            ]))
            .is_err()
        );
    }
    #[test]
    fn paths_and_options_are_rejected_before_network() {
        let id = "11111111-1111-4111-8111-111111111111";
        assert!(
            Args::parse(&args(&[
                "project",
                "set",
                "--workspace",
                id,
                "--path",
                "relative",
                "--url",
                "http://127.0.0.1:1234"
            ]))
            .is_err()
        );
        assert!(
            Args::parse(&args(&[
                "create",
                "--cwd",
                "/tmp",
                "--shell",
                "sh",
                "--url",
                "http://127.0.0.1:1234"
            ]))
            .is_err()
        );
        assert!(
            Args::parse(&args(&[
                "project",
                "clear",
                "--workspace",
                id,
                "--path",
                "/tmp",
                "--url",
                "http://127.0.0.1:1234"
            ]))
            .is_err()
        );
        assert!(
            Args::parse(&args(&[
                "list",
                "--url",
                "http://127.0.0.1:1234",
                "--url",
                "http://127.0.0.1:1234"
            ]))
            .is_err()
        );
    }
}

#[cfg(test)]
mod file_git_args_tests {
    use super::*;
    fn parse(values: &[&str]) -> Result<Args, Failure> {
        Args::parse(&values.iter().map(OsString::from).collect::<Vec<_>>())
    }
    #[test]
    fn file_save_cannot_override_document_target_and_flags_are_unique() {
        let id = "11111111-1111-4111-8111-111111111111";
        let url = "http://127.0.0.1:1234";
        assert!(parse(&["file", "save", "--document-id", id, "--url", url]).is_ok());
        assert!(
            parse(&[
                "file",
                "save",
                "--document-id",
                id,
                "--path",
                "a",
                "--url",
                url
            ])
            .is_err()
        );
        assert!(
            parse(&[
                "file",
                "status",
                "--document-id",
                id,
                "--workspace",
                id,
                "--url",
                url
            ])
            .is_err()
        );
        assert!(
            parse(&[
                "file",
                "search",
                "--workspace",
                id,
                "--query",
                "a",
                "--mode",
                "text",
                "--case-sensitive",
                "--case-sensitive",
                "--url",
                url
            ])
            .is_err()
        );
        assert!(parse(&["git", "diff", "--workspace", id, "--staged", "--url", url]).is_ok());
        assert!(
            parse(&[
                "git",
                "show",
                "--workspace",
                id,
                "--commit",
                "HEAD",
                "--url",
                url
            ])
            .is_err()
        );
    }
}
