//! The CLI talks to the selected local server. Remote reads always traverse its scope.
use super::{Failure, client};
use reqwest::{Client, Method, RequestBuilder, Response, StatusCode, Url, header};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sodashitsu_machines::{Change, ChangeRequest, OperationRef, Record, RemoteDirectory, Target};
use sodashitsu_protocol::json::{self as strict_json, Limits};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
use uuid::Uuid;

const CATALOG_BYTES: usize = 128 * 1024;
const RECORD_BYTES: usize = 32 * 1024;
const STATE_BYTES: usize = sodashitsu_domain::MAX_DOCUMENT_BYTES + 8192;
const PANE_BYTES: usize = 2 * 1024 * 1024;
const BASE: &str = "api/v1/machines";

pub(super) fn matches(args: &[OsString]) -> bool {
    args.first().is_some_and(|arg| {
        arg == "machine"
            || arg == "pane"
            || arg == "state" && args.iter().skip(1).any(|arg| arg == "--machine")
    })
}

#[derive(Debug)]
enum Action {
    List,
    Change(Change, Option<PinnedChange>),
    Receipt(OperationRef, bool),
    Read(Uuid, Read),
}
#[derive(Debug)]
struct PinnedChange {
    reference: OperationRef,
    revision: Uuid,
}
#[derive(Debug)]
enum Read {
    State,
    PaneInfo(Uuid),
    PaneStatus(Uuid),
}
impl Read {
    fn route(&self) -> String {
        match self {
            Self::State => "api/v1/state".into(),
            Self::PaneInfo(pane) => format!("api/v1/panes/{pane}"),
            Self::PaneStatus(pane) => format!("api/v1/panes/{pane}/status"),
        }
    }
    fn output(&self, bytes: &[u8]) -> Result<Value, Failure> {
        match self {
            Self::State => {
                let state = sodashitsu_domain::SessionDocument::parse(bytes)
                    .map_err(|_| client::network())?;
                serde_json::to_value(state).map_err(|_| client::network())
            }
            Self::PaneInfo(pane) | Self::PaneStatus(pane) => {
                let payload = parse_object(bytes, PANE_BYTES, 4096)?;
                let object = payload.as_object().expect("validated object");
                let valid_status = matches!(
                    payload["status"].as_str(),
                    Some("running" | "failed" | "exited" | "not_running")
                );
                let nullable = |key: &str, valid: fn(&Value) -> bool| {
                    object
                        .get(key)
                        .is_some_and(|value| value.is_null() || valid(value))
                };
                if object.len() != 7
                    || payload["pane_id"].as_str().and_then(canonical_id) != Some(*pane)
                    || !valid_status
                    || !nullable("run_id", |value| {
                        value.as_str().and_then(canonical_id).is_some()
                    })
                    || !nullable("pid", |value| {
                        value.as_u64().is_some_and(|pid| u32::try_from(pid).is_ok())
                    })
                    || !nullable("exit", Value::is_object)
                    || !nullable("error", Value::is_string)
                    || !nullable("terminal", Value::is_object)
                    || (matches!(self, Self::PaneStatus(_)) && !payload["terminal"].is_null())
                {
                    return Err(client::network());
                }
                Ok(payload)
            }
        }
    }
}

struct Args {
    action: Action,
    url: Url,
    ca_file: Option<PathBuf>,
}
fn syntax() -> Failure {
    Failure::input(super::USAGE)
}
fn canonical_id(raw: &str) -> Option<Uuid> {
    let id = Uuid::parse_str(raw).ok()?;
    (!id.is_nil() && id.to_string() == raw).then_some(id)
}
fn argument_id(raw: &OsString) -> Result<Uuid, Failure> {
    raw.to_str()
        .and_then(canonical_id)
        .ok_or_else(|| Failure::input("expected a complete canonical UUID"))
}
impl Args {
    fn parse(args: &[OsString]) -> Result<Self, Failure> {
        let verb = |index: usize| {
            args.get(index)
                .and_then(|arg| arg.to_str())
                .ok_or_else(syntax)
        };
        let root = verb(0)?;
        let sub = if root == "state" { "" } else { verb(1)? };
        let positional = match (root, sub) {
            ("state", "") => 1,
            ("machine", "list" | "add" | "status" | "cancel") => 2,
            ("machine", "replace" | "rename" | "enable" | "disable" | "remove" | "reconnect")
            | ("pane", "info" | "status") => 3,
            _ => return Err(syntax()),
        };
        let id = || argument_id(args.get(2).ok_or_else(syntax)?);
        let options = args.get(positional..).ok_or_else(syntax)?;
        let mut options_map = BTreeMap::new();
        let (pairs, remainder) = options.as_chunks::<2>();
        if !remainder.is_empty() {
            return Err(syntax());
        }
        for [flag, value] in pairs {
            let flag = flag
                .to_str()
                .filter(|flag| flag.starts_with("--"))
                .ok_or_else(syntax)?;
            if options_map.insert(flag, value).is_some() {
                return Err(syntax());
            }
        }
        let mut take = |name: &str| options_map.remove(name).ok_or_else(syntax);
        let text = |value: &'_ OsString| value.to_str().map(str::to_owned).ok_or_else(syntax);
        let url = text(take("--url")?)?;
        let action = match (root, sub) {
            ("state", _) => Action::Read(argument_id(take("--machine")?)?, Read::State),
            ("pane", "info") => {
                Action::Read(argument_id(take("--machine")?)?, Read::PaneInfo(id()?))
            }
            ("pane", "status") => {
                Action::Read(argument_id(take("--machine")?)?, Read::PaneStatus(id()?))
            }
            ("machine", "list") => Action::List,
            ("machine", "status" | "cancel") => {
                let runtime = argument_id(take("--runtime-id")?)?;
                let operation = argument_id(take("--operation-id")?)?;
                let reference = OperationRef::new(runtime, operation).map_err(|_| syntax())?;
                Action::Receipt(reference, sub == "cancel")
            }
            ("machine", _) => {
                let change = match sub {
                    "add" | "replace" => {
                        let label = text(take("--label")?)?;
                        let target = Target::parse(&text(take("--target")?)?)
                            .map_err(|_| Failure::input("invalid SSH target"))?;
                        let remote_state_dir =
                            RemoteDirectory::parse(&text(take("--remote-state-dir")?)?)
                                .map_err(|_| Failure::input("invalid remote state directory"))?;
                        if sub == "add" {
                            Change::Add {
                                label,
                                target,
                                remote_state_dir,
                            }
                        } else {
                            Change::Replace {
                                machine_id: id()?,
                                label,
                                target,
                                remote_state_dir,
                            }
                        }
                    }
                    "rename" => Change::Rename {
                        machine_id: id()?,
                        label: text(take("--label")?)?,
                    },
                    "enable" => Change::Enable { machine_id: id()? },
                    "disable" => Change::Disable { machine_id: id()? },
                    "remove" => Change::Remove { machine_id: id()? },
                    "reconnect" => Change::Reconnect { machine_id: id()? },
                    _ => return Err(syntax()),
                };
                let pinned = if let Some(operation) = options_map.remove("--operation-id") {
                    let runtime =
                        argument_id(options_map.remove("--runtime-id").ok_or_else(syntax)?)?;
                    let revision = argument_id(
                        options_map
                            .remove("--expected-revision")
                            .ok_or_else(syntax)?,
                    )?;
                    let reference = OperationRef::new(runtime, argument_id(operation)?)
                        .map_err(|_| syntax())?;
                    Some(PinnedChange {
                        reference,
                        revision,
                    })
                } else {
                    None
                };
                Action::Change(change, pinned)
            }
            _ => return Err(syntax()),
        };
        let (url, ca_file) = client::server(&url, options_map.remove("--ca-file").map(Path::new))?;
        if !options_map.is_empty() {
            return Err(syntax());
        }
        Ok(Self {
            action,
            url,
            ca_file,
        })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    runtime_id: String,
    revision: String,
    machines: Vec<Row>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Row {
    id: String,
    label: String,
    target: String,
    remote_state_dir: String,
    enabled: bool,
    profile_generation: String,
    status: String,
    peer_instance_id: Option<String>,
    connection_id: Option<String>,
    error: Option<String>,
    last_response_ms: Option<u64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Scope {
    scope_id: String,
    runtime_id: String,
    machine_id: String,
    profile_generation: String,
    peer_instance_id: String,
    connection_id: String,
    capabilities: Vec<String>,
}
impl Scope {
    pub(super) fn socket_route(&self) -> String {
        format!(
            "api/v1/machine-channels/{}/ws/{}",
            self.scope_id, self.connection_id
        )
    }
}

pub(super) struct Server {
    http: Client,
    url: Url,
    session: String,
}
impl Server {
    #[cfg(test)]
    pub(super) fn fixture(http: Client, url: Url) -> Self {
        Self {
            http,
            url,
            session: "fixture".into(),
        }
    }

    pub(super) async fn connect(url: Url, ca_file: Option<PathBuf>) -> Result<Self, Failure> {
        Ok(Self {
            http: client::http(ca_file).await?,
            url,
            session: client::secret("SODA_SESSION")?,
        })
    }

    pub(super) fn origin(&self) -> String {
        self.url.origin().ascii_serialization()
    }

    pub(super) fn request(&self, method: Method, route: &str) -> Result<RequestBuilder, Failure> {
        let target = self.url.join(route).map_err(|_| client::network())?;
        Ok(self.http.request(method, target).header(
            header::COOKIE,
            format!("soda_rust_session={}", self.session),
        ))
    }
    async fn catalog(&self) -> Result<Catalog, Failure> {
        let response = self
            .request(Method::GET, BASE)?
            .send()
            .await
            .map_err(|_| client::network())?;
        let bytes = read_success(response, StatusCode::OK, CATALOG_BYTES).await?;
        let value = parse_object(&bytes, CATALOG_BYTES, 512)?;
        if !value["machines"]
            .as_array()
            .is_some_and(|rows| rows.iter().all(Value::is_object))
        {
            return Err(client::network());
        }
        let catalog: Catalog = serde_json::from_value(value).map_err(|_| client::network())?;
        let mut ids = BTreeSet::new();
        if canonical_id(&catalog.runtime_id).is_none()
            || canonical_id(&catalog.revision).is_none()
            || catalog.machines.len() > sodashitsu_machines::limits::PROFILES
            || catalog.machines.iter().any(|row| {
                canonical_id(&row.id).is_none()
                    || canonical_id(&row.profile_generation).is_none()
                    || !ids.insert(&row.id)
            })
        {
            return Err(client::network());
        }
        Ok(catalog)
    }
    async fn receipt(
        &self,
        route: &str,
        body: Vec<u8>,
        reference: OperationRef,
        machine: Option<Uuid>,
        expected: StatusCode,
        changes_state: bool,
    ) -> Result<Value, Error> {
        let unknown = || Error::unknown(reference);
        let invalid = || {
            if changes_state {
                unknown()
            } else {
                client::network().into()
            }
        };
        let response = self
            .request(Method::POST, route)?
            .header(header::CONTENT_TYPE, "application/json")
            .body(body)
            .send()
            .await
            .map_err(|_| invalid())?;
        if response.status() != expected {
            return Err(match rejection(response).await {
                Some(error) => error.into(),
                None => invalid(),
            });
        }
        if !client::json_response(&response) {
            return Err(invalid());
        }
        let bytes = client::response_bytes(response, RECORD_BYTES)
            .await
            .map_err(|_| invalid())?;
        let receipt = Record::parse(&bytes).map_err(|_| invalid())?;
        if receipt.reference() != reference
            || machine.is_some_and(|id| receipt.machine_id() != Some(id))
        {
            return Err(invalid());
        }
        serde_json::to_value(receipt).map_err(|_| invalid())
    }
    pub(super) async fn open_scope(&self, machine: Uuid) -> Result<Scope, Failure> {
        let catalog = self.catalog().await?;
        let machine_id = machine.to_string();
        let row = catalog
            .machines
            .iter()
            .find(|row| row.id == machine_id)
            .ok_or_else(not_found)?;
        if row.status != "online" {
            return Err(unavailable());
        }
        let generation = canonical_id(&row.profile_generation).ok_or_else(client::network)?;
        let response = self
            .request(Method::POST, "api/v1/machines/open")?
            .json(&json!({"machine_id":machine,"expected_generation":generation}))
            .send()
            .await
            .map_err(|_| client::network())?;
        let bytes = read_success(response, StatusCode::OK, 4096).await?;
        let scope: Scope = serde_json::from_value(parse_object(&bytes, 4096, 64)?)
            .map_err(|_| client::network())?;
        canonical_id(&scope.scope_id).ok_or_else(client::network)?;
        if scope.runtime_id != catalog.runtime_id
            || scope.machine_id != machine_id
            || scope.profile_generation != row.profile_generation
            || Some(scope.connection_id.as_str()) != row.connection_id.as_deref()
            || Some(scope.peer_instance_id.as_str()) != row.peer_instance_id.as_deref()
            || canonical_id(&scope.connection_id).is_none()
            || canonical_id(&scope.peer_instance_id).is_none()
            || scope.capabilities.len() > 32
        {
            return Err(changed());
        }
        Ok(scope)
    }

    pub(super) async fn scoped_state(&self, scope: &Scope) -> Result<Vec<u8>, Failure> {
        self.remote_bytes(scope, &Read::State).await
    }

    async fn remote_bytes(&self, scope: &Scope, read: &Read) -> Result<Vec<u8>, Failure> {
        let route = format!(
            "api/v1/machine-channels/{}/{}",
            scope.scope_id,
            read.route()
        );
        let response = self
            .request(Method::GET, &route)?
            .header("soda-machine-connection-id", &scope.connection_id)
            .send()
            .await
            .map_err(|_| client::network())?;
        let maximum = if matches!(read, Read::State) {
            STATE_BYTES
        } else {
            PANE_BYTES
        };
        read_success(response, StatusCode::OK, maximum).await
    }

    async fn remote_read(&self, machine: Uuid, read: Read) -> Result<Value, Failure> {
        let scope = self.open_scope(machine).await?;
        let bytes = self.remote_bytes(&scope, &read).await?;
        read.output(&bytes)
    }
}

async fn run_command(args: Args) -> Result<Value, Error> {
    let server = Server::connect(args.url, args.ca_file).await?;
    match args.action {
        Action::List => {
            serde_json::to_value(server.catalog().await?).map_err(|_| client::network().into())
        }
        Action::Change(change, pinned) => {
            let PinnedChange {
                reference,
                revision,
            } = match pinned {
                Some(pinned) => pinned,
                None => {
                    let catalog = server.catalog().await?;
                    let runtime = canonical_id(&catalog.runtime_id).ok_or_else(client::network)?;
                    let revision = canonical_id(&catalog.revision).ok_or_else(client::network)?;
                    let operation = sodashitsu_domain::new_id().map_err(|_| client::network())?;
                    let reference =
                        OperationRef::new(runtime, operation).map_err(|_| client::network())?;
                    PinnedChange {
                        reference,
                        revision,
                    }
                }
            };
            let machine = change.machine_id();
            let body = ChangeRequest::new(reference, revision, change)
                .and_then(|change| change.encode())
                .map_err(|_| Failure::input("invalid machine change"))?;
            server
                .receipt(
                    "api/v1/machines/change",
                    body,
                    reference,
                    machine,
                    StatusCode::ACCEPTED,
                    true,
                )
                .await
        }
        Action::Receipt(reference, cancel) => {
            let route = if cancel {
                "api/v1/machines/cancel"
            } else {
                "api/v1/machines/operation"
            };
            let body = reference.encode().map_err(|_| syntax())?;
            server
                .receipt(route, body, reference, None, StatusCode::OK, cancel)
                .await
        }
        Action::Read(machine, read) => Ok(server.remote_read(machine, read).await?),
    }
}

fn not_found() -> Failure {
    failure("MachineNotFound", "machine or receipt not found")
}
fn unavailable() -> Failure {
    failure("MachineUnavailable", "machine connection unavailable")
}
fn changed() -> Failure {
    failure("MachineChanged", "machine, connection or registry changed")
}
fn failure(name: &'static str, message: &'static str) -> Failure {
    Failure {
        name,
        message: message.into(),
        code: 1,
    }
}
fn parse_object(bytes: &[u8], maximum: usize, max_nodes: usize) -> Result<Value, Failure> {
    let value = strict_json::parse(
        bytes,
        Limits {
            input_bytes: maximum,
            output_bytes: maximum,
            max_depth: 4,
            max_nodes,
        },
    )
    .map_err(|_| client::network())?;
    if !value.is_object() {
        return Err(client::network());
    }
    Ok(value)
}

async fn rejection(response: Response) -> Option<Failure> {
    let status = response.status();
    if !client::json_response(&response) {
        return None;
    }
    let body = client::response_bytes(response, 1024).await.ok()?;
    let value = parse_object(&body, 1024, 16).ok()?;
    let envelope = value.as_object()?;
    let error = envelope.get("error")?.as_object()?;
    if envelope.len() != 1 || error.len() != 1 {
        return None;
    }
    let code = error.get("code")?.as_str()?;
    match (status, code) {
        (StatusCode::UNAUTHORIZED, "authentication_required") => Some(client::unauthorized()),
        (StatusCode::BAD_REQUEST, "machine_invalid") => {
            Some(Failure::input("machine request rejected"))
        }
        (StatusCode::NOT_FOUND, "machine_not_found") => Some(not_found()),
        (StatusCode::CONFLICT, "machine_changed") => Some(changed()),
        (StatusCode::TOO_MANY_REQUESTS, "machine_busy") => {
            Some(failure("MachineBusy", "machine service busy"))
        }
        _ => None,
    }
}
async fn read_success(
    response: Response,
    expected: StatusCode,
    limit: usize,
) -> Result<Vec<u8>, Failure> {
    let status = response.status();
    if status == expected {
        if !client::json_response(&response) {
            return Err(client::network());
        }
        return client::bounded_body(response, limit).await;
    }
    if status == StatusCode::UNAUTHORIZED {
        return Err(client::unauthorized());
    }
    Err(rejection(response).await.unwrap_or_else(client::network))
}

struct Error {
    failure: Failure,
    reference: Option<OperationRef>,
}
impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        Self {
            failure,
            reference: None,
        }
    }
}
impl Error {
    fn unknown(reference: OperationRef) -> Self {
        Self {
            failure: failure(
                "MachineOutcomeUnknown",
                "operation outcome unconfirmed; query machine status with these IDs",
            ),
            reference: Some(reference),
        }
    }
    fn output(self) -> ExitCode {
        let mut value = json!({"error":{"name":self.failure.name,"message":self.failure.message}});
        if let Some(reference) = self.reference {
            value["runtime_id"] = json!(reference.runtime_id());
            value["operation_id"] = json!(reference.operation_id());
        }
        let _ = writeln!(io::stderr().lock(), "{value}");
        ExitCode::from(self.failure.code)
    }
}
fn execute(args: &[OsString]) -> Result<(), Error> {
    let args = Args::parse(args)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| client::network())?;
    let value = runtime.block_on(run_command(args))?;
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{value}").map_err(Failure::io)?;
    stdout.flush().map_err(Failure::io)?;
    Ok(())
}
pub(super) fn run(args: &[OsString]) -> ExitCode {
    execute(args).map_or_else(Error::output, |()| ExitCode::SUCCESS)
}
