//! Explicit current registration endpoints; no caller-provided filesystem path.
use super::super::{
    Error, Result,
    extensions::{Operation, RegistrationEditRequest, RegistrationTarget},
    lifecycle::ConnectionGrant,
};
use super::*;
use serde_json::Value;
use sodashitsu_extension_host::{
    registration::{Entry, RegistrationEdit},
    store::edit::SourceVersion,
};
use sodashitsu_protocol::json::{self as native, Limits};
pub(super) const EDIT_BYTES: usize = 128 * 1024;

pub(super) fn large_edit(request: &Request) -> bool {
    request.method() == axum::http::Method::POST
        && request.uri().path() == "/api/v1/extension-registrations/edit"
}
pub(super) fn edit_grant(headers: &HeaderMap, shared: &Shared) -> Result<ConnectionGrant> {
    if !authenticated(headers, shared) {
        return Err(Error::Unauthorized);
    }
    let secret = session(headers, shared).ok_or(Error::Unauthorized)?;
    let id = target(single(headers, "soda-connection-id").ok_or(Error::InvalidInput)?)?;
    shared.clients.connection(&shared.auth, secret, id)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    target: RegistrationTarget,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    operation_id: String,
    target: RegistrationTarget,
    version: String,
    edit: Change,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    Add { id: String, entry: Value },
    Replace { id: String, entry: Value },
    Remove { id: String },
}
fn parse<T: serde::de::DeserializeOwned>(headers: &HeaderMap, body: &[u8]) -> Result<T> {
    if single(headers, "content-type").and_then(|value| value.split(';').next())
        != Some("application/json")
    {
        return Err(Error::InvalidInput);
    }
    let value = native::parse(
        body,
        Limits {
            input_bytes: EDIT_BYTES,
            output_bytes: EDIT_BYTES,
            max_depth: 8,
            max_nodes: 4096,
        },
    )
    .map_err(|error| match error {
        native::Error::InputLimit
        | native::Error::OutputLimit
        | native::Error::DepthLimit
        | native::Error::NodeLimit
        | native::Error::Allocation => Error::ObservationLimit,
        _ => Error::InvalidInput,
    })?;
    serde_json::from_value(value).map_err(|_| Error::InvalidInput)
}
fn current_entry(
    value: Value,
    scope: sodashitsu_extension_host::registration::Scope,
    id: &str,
) -> Result<Entry> {
    let entry = Entry::from_value(value, scope).map_err(|error| match error {
        sodashitsu_extension_host::registration::Error::Limit => Error::ObservationLimit,
        _ => Error::InvalidInput,
    })?;
    if entry.id() != id {
        return Err(Error::InvalidInput);
    }
    Ok(entry)
}
fn request(input: Edit, grant: ConnectionGrant) -> Result<RegistrationEditRequest> {
    let operation_id = target(&input.operation_id)?;
    let scope = input.target.core()?.scope();
    let version = SourceVersion::from_hex(&input.version).ok_or(Error::InvalidInput)?;
    let edit = match input.edit {
        Change::Add { id, entry } => RegistrationEdit::add(current_entry(entry, scope, &id)?),
        Change::Replace { id, entry } => {
            RegistrationEdit::replace(id.clone(), current_entry(entry, scope, &id)?)
        }
        Change::Remove { id } => RegistrationEdit::remove(id),
    };
    Ok(RegistrationEditRequest {
        operation_id,
        target: input.target,
        version,
        edit,
        grant,
    })
}
fn response(result: Result<Value>, limit: usize) -> Response {
    match result {
        Ok(value) => match serde_json::to_vec(&value) {
            Ok(bytes) if bytes.len() <= limit => {
                ([(header::CONTENT_TYPE, "application/json")], bytes).into_response()
            }
            Ok(_) => operation_error(Error::ObservationLimit),
            Err(_) => operation_error(Error::Internal),
        },
        Err(error) => operation_error(error),
    }
}
pub(super) async fn handle(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(action): Path<String>,
    body: Bytes,
) -> Response {
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    let Some(secret) = session(&headers, &shared) else {
        return failure(StatusCode::UNAUTHORIZED);
    };
    match action.as_str() {
        "read" => {
            let input = match parse::<Read>(&headers, &body) {
                Ok(input) => input,
                Err(error) => return operation_error(error),
            };
            if let Err(error) = input.target.core() {
                return operation_error(error);
            }
            response(
                shared
                    .extensions
                    .call(secret, Operation::RegistrationRead(input.target))
                    .await,
                128 * 1024,
            )
        }
        "edit" => {
            // Recheck after bounded body collection; a connection may have closed.
            let grant = match edit_grant(&headers, &shared) {
                Ok(grant) => grant,
                Err(error) => return operation_error(error),
            };
            let input = match parse::<Edit>(&headers, &body) {
                Ok(input) => input,
                Err(error) => return operation_error(error),
            };
            let request = match request(input, grant) {
                Ok(request) => request,
                Err(error) => return operation_error(error),
            };
            response(
                shared
                    .extensions
                    .call(secret, Operation::RegistrationEdit(request))
                    .await,
                16 * 1024,
            )
        }
        "operation" => {
            let input = match parse::<ExtensionOperationId>(&headers, &body) {
                Ok(input) => input,
                Err(error) => return operation_error(error),
            };
            let id = match target(&input.operation_id) {
                Ok(id) => id,
                Err(error) => return operation_error(error),
            };
            response(
                shared.extensions.registration_operation(&secret, id),
                16 * 1024,
            )
        }
        _ => failure(StatusCode::NOT_FOUND),
    }
}
