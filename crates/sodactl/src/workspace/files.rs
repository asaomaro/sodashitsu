use super::*;
use sodashitsu_workspace_files as f;
use std::{collections::BTreeMap, io::Read};

type Options<'a> = BTreeMap<&'a str, &'a OsString>;
pub(super) enum Action {
    Scope(Id),
    List(Id, f::RelativePath),
    Read(Id, f::FilePath),
    Search(Id, f::RelativePath, f::Query, f::SearchMode, bool),
    Save(f::Id),
    Status(f::Id),
}
impl Action {
    pub(super) fn document(&self) -> Option<f::Id> {
        match self {
            Self::Save(id) | Self::Status(id) => Some(*id),
            _ => None,
        }
    }
    pub(super) fn workspace(&self) -> Option<Id> {
        match self {
            Self::Scope(id) | Self::List(id, _) | Self::Read(id, _) | Self::Search(id, ..) => {
                Some(*id)
            }
            _ => None,
        }
    }
}
fn required(o: &mut Options<'_>, name: &str) -> Result<String, Failure> {
    text(o.remove(name).ok_or_else(syntax)?)
}
fn path(o: &mut Options<'_>) -> Result<f::RelativePath, Failure> {
    f::RelativePath::parse(
        &o.remove("--path")
            .map(text)
            .transpose()?
            .unwrap_or_default(),
    )
    .map_err(|_| syntax())
}
pub(super) fn parse(kind: &str, o: &mut Options<'_>, flag: bool) -> Result<Action, Failure> {
    if kind == "save" || kind == "status" {
        let id = f::Id::parse(&required(o, "--document-id")?).map_err(|_| syntax())?;
        return Ok(if kind == "save" {
            Action::Save(id)
        } else {
            Action::Status(id)
        });
    }
    let id = parse_id(o.remove("--workspace").ok_or_else(syntax)?)?;
    Ok(match kind {
        "scope" => Action::Scope(id),
        "list" => Action::List(id, path(o)?),
        "read" => Action::Read(
            id,
            f::FilePath::parse(&required(o, "--path")?).map_err(|_| syntax())?,
        ),
        "search" => Action::Search(
            id,
            path(o)?,
            f::Query::parse(&required(o, "--query")?).map_err(|_| syntax())?,
            match required(o, "--mode")?.as_str() {
                "name" => f::SearchMode::Name,
                "text" => f::SearchMode::Text,
                _ => return Err(syntax()),
            },
            flag,
        ),
        _ => return Err(syntax()),
    })
}
fn invalid_reply() -> Error {
    Error::new(
        "InvalidResponse",
        "response could not be verified",
        "unknown",
    )
}
fn encode<T>(result: f::Result<T>) -> Result<T, Error> {
    result.map_err(|_| syntax().into())
}
fn file_id(id: Id) -> f::Id {
    f::Id::parse(&id.to_string()).expect("validated workspace ID")
}

// The server's file errors have their own strict status/code pairs.
pub(super) async fn post(
    server: &Server,
    route: &str,
    body: Vec<u8>,
    limit: usize,
) -> Result<Vec<u8>, Error> {
    let reply = server
        .request(Method::POST, route)?
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(body)
        .send()
        .await
        .map_err(|_| invalid_reply())?;
    let status = reply.status();
    if status == StatusCode::OK {
        if !client::json_response(&reply) {
            return Err(invalid_reply());
        }
        return client::response_bytes(reply, limit)
            .await
            .map_err(|_| invalid_reply());
    }
    let code = if client::json_response(&reply) {
        client::response_bytes(reply, 4096)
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
    let c = code.as_deref();
    let auth = matches!(
        (status, c),
        (StatusCode::UNAUTHORIZED, Some("authentication_required"))
            | (StatusCode::FORBIDDEN, Some("origin_or_host_rejected"))
    );
    let rejected = matches!(
        (status, c),
        (StatusCode::BAD_REQUEST, Some("file_invalid"))
            | (StatusCode::NOT_FOUND, Some("file_not_found"))
            | (
                StatusCode::CONFLICT,
                Some(
                    "file_stale"
                        | "file_changed"
                        | "file_unsupported"
                        | "git_path_not_file"
                        | "git_unsupported"
                        | "git_changed"
                )
            )
            | (StatusCode::TOO_MANY_REQUESTS, Some("file_busy"))
            | (StatusCode::PAYLOAD_TOO_LARGE, Some("git_limit"))
    );
    if auth || rejected {
        let mut e = if auth {
            let mut e: Error = client::unauthorized().into();
            e.phase = "rejected";
            e
        } else {
            Error::new("ServerRejected", "server rejected the request", "rejected")
        };
        e.code = code;
        return Err(e);
    }
    Err(invalid_reply())
}
async fn scope(server: &Server, id: Id) -> Result<f::ScopeReply, Error> {
    let body = encode(encode(f::ScopeRequest::new(file_id(id)))?.encode())?;
    let b = post(server, "api/v1/files/scope", body, f::limits::SMALL_BYTES).await?;
    let reply = f::ScopeReply::parse(&b).map_err(|_| invalid_reply())?;
    if *reply.workspace_id() != file_id(id) {
        return Err(invalid_reply());
    }
    Ok(reply)
}
fn stdin_text<R: Read>(input: R) -> Result<f::Text, Error> {
    let mut bytes = Vec::new();
    input
        .take((f::limits::TEXT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(Failure::io)?;
    let text = String::from_utf8(bytes).map_err(|_| syntax())?;
    encode(f::Text::parse(&text))
}
fn receipt(
    id: f::Id,
    body: &[u8],
    expected: Option<&f::Version>,
    save: bool,
) -> Result<Value, Error> {
    let r = f::WriteStatus::parse(body).map_err(|_| invalid_reply())?;
    if *r.document_id() != id
        || (save && *r.state() == f::State::Idle)
        || (r.state() == &f::State::Saved
            && expected.is_some_and(|v| r.version().as_ref() != Some(v)))
    {
        return Err(invalid_reply());
    }
    let phase = if !save {
        "observed"
    } else {
        match r.state() {
            f::State::Saved => "saved",
            f::State::Queued | f::State::Writing | f::State::Committed => "accepted",
            f::State::Failed | f::State::Cancelled
                if *r.effect() == f::Effect::Replaced || *r.cleanup_incomplete() =>
            {
                "partial"
            }
            f::State::Failed | f::State::Cancelled => "rejected",
            f::State::Unknown => "unknown",
            f::State::Idle => unreachable!(),
        }
    };
    if matches!(phase, "partial" | "rejected" | "unknown") {
        let mut e = Error::new(
            "SaveFailed",
            "save did not complete successfully; inspect the receipt",
            phase,
        );
        e.document = Some(id);
        e.result = Some(json!({"receipt":r}));
        return Err(e);
    }
    Ok(json!({"document_id":id,"phase":phase,"result":r}))
}
pub(super) async fn execute(server: &Server, action: Action) -> Result<Value, Error> {
    let doc = action.document();
    let ws = action.workspace();
    let result = execute_inner(server, action).await;
    result.map_err(|mut e| {
        e.document = doc;
        e.workspace = ws;
        e
    })
}
async fn execute_inner(server: &Server, action: Action) -> Result<Value, Error> {
    match action {
        Action::Save(id) => {
            let text = stdin_text(io::stdin().lock())?;
            let version = f::Version::of(text.as_str().as_bytes());
            let body = encode(encode(f::SaveRequest::new(id, text))?.encode())?;
            let bytes = post(server, "api/v1/files/save", body, f::limits::SMALL_BYTES).await?;
            receipt(id, &bytes, Some(&version), true)
        }
        Action::Status(id) => {
            let body = encode(encode(f::StatusRequest::new(id))?.encode())?;
            let bytes = post(server, "api/v1/files/status", body, f::limits::SMALL_BYTES).await?;
            receipt(id, &bytes, None, false)
        }
        Action::Scope(id) => Ok(json!({"scope":scope(server,id).await?})),
        Action::List(id, path) => {
            let scope = scope(server, id).await?;
            let body =
                encode(encode(f::ListRequest::new(*scope.scope_id(), path.clone()))?.encode())?;
            let b = post(server, "api/v1/files/list", body, f::limits::LARGE_BYTES).await?;
            let r = f::ListReply::parse(&b).map_err(|_| invalid_reply())?;
            if r.path() != &path {
                return Err(invalid_reply());
            }
            Ok(json!({"scope":scope,"result":r}))
        }
        Action::Read(id, path) => {
            let scope = scope(server, id).await?;
            let body =
                encode(encode(f::ReadRequest::new(*scope.scope_id(), path.clone()))?.encode())?;
            let b = post(server, "api/v1/files/read", body, f::limits::LARGE_BYTES).await?;
            let r = f::ReadReply::parse(&b).map_err(|_| invalid_reply())?;
            if r.path() != &path {
                return Err(invalid_reply());
            }
            Ok(json!({"scope":scope,"result":r}))
        }
        Action::Search(id, path, query, mode, sensitive) => {
            let scope = scope(server, id).await?;
            let body = encode(
                encode(f::SearchRequest::new(
                    *scope.scope_id(),
                    path,
                    query,
                    mode,
                    sensitive,
                ))?
                .encode(),
            )?;
            let b = post(server, "api/v1/files/search", body, f::limits::LARGE_BYTES).await?;
            let r = f::SearchReply::parse(&b).map_err(|_| invalid_reply())?;
            Ok(json!({"scope":scope,"result":r}))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "11111111-1111-4111-8111-111111111111";
    fn status(
        id: &str,
        state: &str,
        effect: &str,
        cleanup: bool,
        error: Option<&str>,
        version: Option<&str>,
    ) -> Vec<u8> {
        serde_json::to_vec(&json!({"document_id":id,"path":"a.txt","state":state,"effect":effect,"cleanup_incomplete":cleanup,"error":error,"version":version})).unwrap()
    }
    #[test]
    fn stdin_bound_and_utf8_are_checked() {
        assert!(stdin_text(&vec![b'a'; f::limits::TEXT_BYTES][..]).is_ok());
        assert!(stdin_text(&vec![b'a'; f::limits::TEXT_BYTES + 1][..]).is_err());
        assert!(stdin_text(&[0xff][..]).is_err());
    }
    #[test]
    fn save_receipt_is_bound_and_classified() {
        let id = f::Id::parse(ID).unwrap();
        let pending = status(ID, "committed", "none", false, None, None);
        assert_eq!(
            receipt(id, &pending, None, true).ok().unwrap()["phase"],
            "accepted"
        );
        let failed = status(ID, "failed", "replaced", false, Some("file_io"), None);
        let error = receipt(id, &failed, None, true).err().unwrap();
        assert_eq!(error.phase, "partial");
        assert_eq!(error.document, Some(id));
        assert_eq!(error.result.unwrap()["receipt"]["state"], "failed");
        let failed = status(ID, "failed", "none", false, Some("file_changed"), None);
        assert_eq!(
            receipt(id, &failed, None, true).err().unwrap().phase,
            "rejected"
        );
        let unknown = status(
            ID,
            "unknown",
            "unknown",
            false,
            Some("file_result_unknown"),
            None,
        );
        assert_eq!(
            receipt(id, &unknown, None, true).err().unwrap().phase,
            "unknown"
        );
        assert_eq!(
            receipt(id, &unknown, None, false).ok().unwrap()["phase"],
            "observed"
        );
        let idle = status(ID, "idle", "none", false, None, None);
        assert!(receipt(id, &idle, None, true).is_err());
        assert!(
            receipt(
                f::Id::parse("22222222-2222-4222-8222-222222222222").unwrap(),
                &pending,
                None,
                true
            )
            .is_err()
        );
    }
    #[tokio::test]
    async fn strict_file_errors_do_not_confuse_server_failures_with_rejections() {
        for (status, code, phase) in [
            (409, "file_changed", "rejected"),
            (503, "file_io", "unknown"),
            (409, "other", "unknown"),
            (401, "authentication_required", "rejected"),
        ] {
            let body = json!({"error":{"code":code}}).to_string();
            let server = super::super::tests::http_fixture(status, &body, 1);
            let error = post(&server, "api/v1/files/save", b"{}".to_vec(), 4096)
                .await
                .err()
                .unwrap();
            assert_eq!(error.phase, phase);
        }
    }
}
