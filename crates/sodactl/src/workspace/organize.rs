//! Workspace organization over the normal authenticated HTTP session.
use super::*;
use sodashitsu_protocol::workspace_organization::{self as wire, Direction, Reply, Request};
use uuid::Uuid;

pub(super) enum Action {
    List(Option<Uuid>),
    Create(String),
    Rename(Uuid, String),
    Membership(Uuid, Option<Uuid>, Option<Uuid>),
    MoveWorkspace(Uuid, Option<Uuid>, Direction),
    MoveGroup(Uuid, Direction),
    Collapse(Uuid, bool),
    Delete(Uuid, Option<(String, Vec<Uuid>)>),
}
fn id(value: &OsString) -> Result<Uuid, Failure> {
    Ok(parse_id(value)?.as_uuid())
}
fn optional(value: &OsString) -> Result<Option<Uuid>, Failure> {
    if value == "none" {
        Ok(None)
    } else {
        id(value).map(Some)
    }
}
fn organization_label(value: &OsString) -> Result<String, Failure> {
    let value = text(value)?;
    if value.len() > wire::MAX_LABEL_BYTES || value.contains('\0') {
        return Err(syntax());
    }
    Ok(value)
}
fn direction(value: &OsString) -> Result<Direction, Failure> {
    match value.to_str() {
        Some("previous") => Ok(Direction::Previous),
        Some("next") => Ok(Direction::Next),
        _ => Err(syntax()),
    }
}
pub(super) fn parse(args: &[OsString]) -> Result<Args, Failure> {
    let kind = args.get(1).and_then(|x| x.to_str()).ok_or_else(syntax)?;
    let mut o = client::option_pairs(&args[2..], syntax)?;
    let url = match o.remove("--url") {
        Some(v) => text(v)?,
        None => client::default_url(),
    };
    let ca = o.remove("--ca-file").map(Path::new);
    let (url, ca) = client::server(&url, ca)?;
    let action = match kind {
        "list" => Action::List(o.remove("--group").map(id).transpose()?),
        "group-create" => {
            Action::Create(organization_label(o.remove("--label").ok_or_else(syntax)?)?)
        }
        "group-rename" => Action::Rename(
            id(o.remove("--group").ok_or_else(syntax)?)?,
            organization_label(o.remove("--label").ok_or_else(syntax)?)?,
        ),
        "set-membership" => Action::Membership(
            id(o.remove("--workspace").ok_or_else(syntax)?)?,
            optional(o.remove("--expect-group").ok_or_else(syntax)?)?,
            optional(o.remove("--group").ok_or_else(syntax)?)?,
        ),
        "move-workspace" => Action::MoveWorkspace(
            id(o.remove("--workspace").ok_or_else(syntax)?)?,
            optional(o.remove("--expect-group").ok_or_else(syntax)?)?,
            direction(o.remove("--direction").ok_or_else(syntax)?)?,
        ),
        "move-group" => Action::MoveGroup(
            id(o.remove("--group").ok_or_else(syntax)?)?,
            direction(o.remove("--direction").ok_or_else(syntax)?)?,
        ),
        "collapse-group" | "expand-group" => Action::Collapse(
            id(o.remove("--group").ok_or_else(syntax)?)?,
            kind == "collapse-group",
        ),
        "group-delete" => {
            let group = id(o.remove("--group").ok_or_else(syntax)?)?;
            let confirmation = match (
                o.remove("--confirm"),
                o.remove("--expect-label"),
                o.remove("--expect-members"),
            ) {
                (None, None, None) => None,
                (Some(c), Some(l), Some(m)) if id(c)? == group => {
                    let raw = text(m)?;
                    let members = if raw == "none" {
                        vec![]
                    } else {
                        raw.split(',')
                            .map(|v| id(&OsString::from(v)))
                            .collect::<Result<Vec<_>, _>>()?
                    };
                    if members.len() > wire::MAX_MEMBER_IDS {
                        return Err(syntax());
                    }
                    if members
                        .iter()
                        .collect::<std::collections::HashSet<_>>()
                        .len()
                        != members.len()
                    {
                        return Err(syntax());
                    }
                    Some((organization_label(l)?, members))
                }
                _ => return Err(syntax()),
            };
            Action::Delete(group, confirmation)
        }
        _ => return Err(syntax()),
    };
    if !o.is_empty() {
        return Err(syntax());
    }
    Ok(Args {
        action: super::Action::Organize(action),
        url,
        ca,
    })
}
fn rejected(target: Option<Uuid>, message: &'static str) -> Error {
    let mut e = Error::new("TargetChanged", message, "not_sent");
    e.result = target.map(|id| json!({"target_id":id}));
    e
}
fn neighbor(ids: &[Uuid], id: Uuid, d: Direction) -> Option<Uuid> {
    let index = ids.iter().position(|x| *x == id)?;
    match d {
        Direction::Previous => index.checked_sub(1).and_then(|i| ids.get(i)).copied(),
        Direction::Next => ids.get(index + 1).copied(),
    }
}
fn listing(doc: &sodashitsu_domain::SessionDocument, group: Option<Uuid>) -> Value {
    let s = doc.snapshot();
    json!({"groups":s.groups.iter().filter(|g| group.is_none_or(|id| id == g.id)).map(|g| json!({"group_id":g.id,"label":g.label,"collapsed":g.collapsed})).collect::<Vec<_>>(),"workspaces":s.workspaces.iter().filter(|w| group.is_none_or(|id| Some(id)==w.group_id)).map(|w| json!({"workspace_id":w.id,"label":w.label,"group_id":w.group_id})).collect::<Vec<_>>()})
}
pub(super) async fn execute(server: &Server, action: Action) -> Result<Value, Error> {
    let target = match &action {
        Action::List(id) => *id,
        Action::Create(_) => None,
        Action::Rename(id, _)
        | Action::Membership(id, _, _)
        | Action::MoveWorkspace(id, _, _)
        | Action::MoveGroup(id, _)
        | Action::Collapse(id, _)
        | Action::Delete(id, _) => Some(*id),
    };
    let doc = tokio::time::timeout(std::time::Duration::from_secs(15), state(server))
        .await
        .map_err(|_| client::network())
        .map_err(Error::from)
        .and_then(|result| result)
        .map_err(|mut error| {
            error.phase = "not_sent";
            error.result = target.map(|id| json!({"target_id":id}));
            error
        })?;
    let snapshot = doc.snapshot();
    let group = |id| {
        snapshot
            .groups
            .iter()
            .find(|g| g.id == id)
            .ok_or_else(|| rejected(Some(id), "group changed; inspect current state"))
    };
    let workspace = |id| {
        snapshot
            .workspaces
            .iter()
            .find(|w| w.id == id)
            .ok_or_else(|| rejected(Some(id), "workspace changed; inspect current state"))
    };
    let request = match action {
        Action::List(id) => {
            if let Some(id) = id {
                group(id)?;
            }
            return Ok(listing(&doc, id));
        }
        Action::Create(label) => Request::CreateGroup {
            group_id: sodashitsu_domain::new_id()
                .map_err(|_| Error::new("Entropy", "could not allocate group ID", "not_sent"))?,
            label,
        },
        Action::Rename(id, label) => Request::RenameGroup {
            group_id: id,
            expected_label: group(id)?.label.clone(),
            label,
        },
        Action::Membership(id, expected, destination) => {
            if workspace(id)?.group_id != expected {
                return Err(rejected(
                    Some(id),
                    "membership changed; inspect current state",
                ));
            }
            Request::SetMembership {
                workspace_id: id,
                expected_group_id: expected,
                destination: destination
                    .map(|id| {
                        group(id).map(|g| wire::Destination {
                            group_id: id,
                            expected_label: g.label.clone(),
                        })
                    })
                    .transpose()?,
            }
        }
        Action::MoveWorkspace(id, expected, direction) => {
            if workspace(id)?.group_id != expected {
                return Err(rejected(
                    Some(id),
                    "membership changed; inspect current state",
                ));
            }
            let ids: Vec<_> = snapshot
                .workspaces
                .iter()
                .filter(|w| w.group_id == expected)
                .map(|w| w.id)
                .collect();
            Request::MoveWorkspace {
                workspace_id: id,
                expected_group_id: expected,
                direction,
                expected_neighbor_id: neighbor(&ids, id, direction),
            }
        }
        Action::MoveGroup(id, direction) => {
            group(id)?;
            let ids: Vec<_> = snapshot.groups.iter().map(|g| g.id).collect();
            Request::MoveGroup {
                group_id: id,
                direction,
                expected_neighbor_id: neighbor(&ids, id, direction),
            }
        }
        Action::Collapse(id, collapsed) => Request::SetCollapsed {
            group_id: id,
            expected_collapsed: group(id)?.collapsed,
            collapsed,
        },
        Action::Delete(id, confirmation) => {
            let g = group(id)?;
            let members: Vec<_> = snapshot
                .workspaces
                .iter()
                .filter(|w| w.group_id == Some(id))
                .map(|w| w.id)
                .collect();
            match confirmation {
                None => {
                    return Ok(
                        json!({"group_id":id,"label":g.label,"member_ids":members,"effect":"workspaces remain and become ungrouped"}),
                    );
                }
                Some((label, expected)) if label == g.label && expected == members => {
                    Request::DeleteGroup {
                        group_id: id,
                        expected_label: label,
                        expected_member_ids: expected,
                    }
                }
                _ => {
                    let mut e = rejected(Some(id), "confirmation changed; preview again");
                    e.result = Some(listing(&doc, Some(id)));
                    return Err(e);
                }
            }
        }
    };
    submit(server, &request).await
}
fn classify(
    status: StatusCode,
    body: &[u8],
    request: &Request,
) -> Option<Result<Value, &'static str>> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct HttpError {
        error: HttpCode,
    }
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct HttpCode {
        code: String,
    }
    let parsed = sodashitsu_protocol::json::parse(
        body,
        sodashitsu_protocol::json::Limits {
            input_bytes: 4096,
            output_bytes: 4096,
            max_depth: 4,
            max_nodes: 16,
        },
    )
    .ok()?;
    if let Ok(error) = serde_json::from_value::<HttpError>(parsed.clone()) {
        let code = match (status, error.error.code.as_str()) {
            (StatusCode::UNAUTHORIZED, "authentication_required") => "authentication_required",
            (StatusCode::FORBIDDEN, "origin_or_host_rejected") => "origin_or_host_rejected",
            (StatusCode::BAD_REQUEST, "invalid_request") => "invalid_request",
            (StatusCode::PAYLOAD_TOO_LARGE, "input_limit") => "input_limit",
            (StatusCode::TOO_MANY_REQUESTS, "rate_limit") => "rate_limit",
            _ => return None,
        };
        return Some(Err(code));
    }
    let reply: Reply = serde_json::from_value(parsed).ok()?;
    match reply {
        Reply::Ok {
            op,
            result,
            target_id,
        } if status == StatusCode::OK
            && (op, target_id) == request.identity()
            && (!matches!(
                request,
                Request::CreateGroup { .. } | Request::DeleteGroup { .. }
            ) || result == wire::ChangeResult::Changed) =>
        {
            Some(Ok(json!({"op":op,"target_id":target_id,"result":result})))
        }
        Reply::Rejected { code }
            if status
                == match code {
                    wire::Rejection::InvalidInput => StatusCode::BAD_REQUEST,
                    wire::Rejection::Unauthorized => StatusCode::UNAUTHORIZED,
                    wire::Rejection::TargetChanged => StatusCode::CONFLICT,
                    wire::Rejection::Busy => StatusCode::TOO_MANY_REQUESTS,
                    wire::Rejection::SaveFailed => StatusCode::SERVICE_UNAVAILABLE,
                } =>
        {
            Some(Err(match code {
                wire::Rejection::InvalidInput => "invalid_input",
                wire::Rejection::Unauthorized => "unauthorized",
                wire::Rejection::TargetChanged => "target_changed",
                wire::Rejection::Busy => "busy",
                wire::Rejection::SaveFailed => "save_failed",
            }))
        }
        _ => None,
    }
}
async fn submit(server: &Server, request: &Request) -> Result<Value, Error> {
    let (op, id) = request.identity();
    let unknown = || {
        let mut e = Error::new(
            "OutcomeUnknown",
            "outcome unknown; use workspace organize list to inspect current state",
            "unknown",
        );
        e.result = Some(json!({"op":op,"target_id":id}));
        e
    };
    let bytes = serde_json::to_vec(request).map_err(|_| unknown())?;
    if bytes.len() > wire::MAX_BODY_BYTES {
        return Err(rejected(id, "request too large"));
    }
    let builder = server
        .request(Method::POST, wire::PATH.trim_start_matches('/'))
        .map_err(|failure| {
            let mut error = Error::from(failure);
            error.result = Some(json!({"op":op,"target_id":id}));
            error
        })?;
    let (status, bytes) = tokio::time::timeout(std::time::Duration::from_secs(15), async {
        let response = builder
            .header("content-type", "application/json")
            .body(bytes)
            .send()
            .await
            .map_err(|_| ())?;
        let status = response.status();
        if !client::json_response(&response) {
            return Err(());
        }
        let bytes = client::response_bytes(response, 4096)
            .await
            .map_err(|_| ())?;
        Ok::<_, ()>((status, bytes))
    })
    .await
    .map_err(|_| unknown())?
    .map_err(|_| unknown())?;
    match classify(status, &bytes, request) {
        Some(Ok(value)) => Ok(value),
        Some(Err(code))
            if matches!(
                code,
                "authentication_required" | "origin_or_host_rejected" | "unauthorized"
            ) =>
        {
            let mut e: Error = client::unauthorized().into();
            e.phase = "rejected";
            e.code = Some(code.into());
            e.result = Some(json!({"op":op,"target_id":id}));
            Err(e)
        }
        Some(Err(code)) => {
            let mut e = Error::new(
                "ServerRejected",
                "organization request rejected",
                "rejected",
            );
            e.code = Some(code.into());
            e.result = Some(json!({"op":op,"target_id":id}));
            Err(e)
        }
        None => Err(unknown()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_organization_reply_requires_status_op_and_target() {
        let id = Uuid::new_v4();
        let request = Request::CreateGroup {
            group_id: id,
            label: "test".into(),
        };
        let ok = serde_json::to_vec(&Reply::Ok {
            op: wire::Op::CreateGroup,
            result: wire::ChangeResult::Changed,
            target_id: Some(id),
        })
        .unwrap();
        assert!(matches!(
            classify(StatusCode::OK, &ok, &request),
            Some(Ok(_))
        ));
        assert!(classify(StatusCode::CONFLICT, &ok, &request).is_none());
        let other = Request::CreateGroup {
            group_id: Uuid::new_v4(),
            label: "test".into(),
        };
        assert!(classify(StatusCode::OK, &ok, &other).is_none());
        assert!(classify(StatusCode::SERVICE_UNAVAILABLE, b"{}", &request).is_none());
        let unchanged = serde_json::to_vec(&Reply::Ok {
            op: wire::Op::CreateGroup,
            result: wire::ChangeResult::Unchanged,
            target_id: Some(id),
        })
        .unwrap();
        assert!(classify(StatusCode::OK, &unchanged, &request).is_none());
        assert!(matches!(
            classify(
                StatusCode::SERVICE_UNAVAILABLE,
                br#"{"status":"rejected","code":"save_failed"}"#,
                &request
            ),
            Some(Err("save_failed"))
        ));
        assert!(
            classify(
                StatusCode::CONFLICT,
                br#"{"status":"rejected","code":"save_failed"}"#,
                &request
            )
            .is_none()
        );
        assert!(
            classify(
                StatusCode::SERVICE_UNAVAILABLE,
                br#"{"status":"outcome_unknown"}"#,
                &request
            )
            .is_none()
        );
        assert!(matches!(
            classify(
                StatusCode::UNAUTHORIZED,
                br#"{"error":{"code":"authentication_required"}}"#,
                &request
            ),
            Some(Err("authentication_required"))
        ));
        assert!(
            classify(
                StatusCode::FORBIDDEN,
                br#"{"error":{"code":"authentication_required"}}"#,
                &request
            )
            .is_none()
        );
    }
    #[test]
    fn workspace_organization_parse_requires_full_delete_confirmation() {
        let id = Uuid::new_v4().to_string();
        let args = |parts: Vec<&str>| parts.into_iter().map(OsString::from).collect::<Vec<_>>();
        assert!(
            parse(&args(vec![
                "organize",
                "group-delete",
                "--url",
                "http://127.0.0.1:8080",
                "--group",
                &id
            ]))
            .is_ok()
        );
        assert!(
            parse(&args(vec![
                "organize",
                "group-delete",
                "--url",
                "http://127.0.0.1:8080",
                "--group",
                &id,
                "--confirm",
                &id
            ]))
            .is_err()
        );
        assert!(
            parse(&args(vec![
                "organize",
                "group-delete",
                "--url",
                "http://127.0.0.1:8080",
                "--group",
                "ABCD"
            ]))
            .is_err()
        );
        let duplicate = format!("{id},{id}");
        assert!(
            parse(&args(vec![
                "organize",
                "group-delete",
                "--url",
                "http://127.0.0.1:8080",
                "--group",
                &id,
                "--confirm",
                &id,
                "--expect-label",
                "",
                "--expect-members",
                &duplicate
            ]))
            .is_err()
        );
        assert!(
            parse(&args(vec![
                "organize",
                "set-membership",
                "--url",
                "http://127.0.0.1:8080",
                "--workspace",
                &id,
                "--group",
                "none"
            ]))
            .is_err()
        );
    }
    #[test]
    fn workspace_organization_neighbors_do_not_wrap() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        assert_eq!(neighbor(&[a, b], a, Direction::Previous), None);
        assert_eq!(neighbor(&[a, b], a, Direction::Next), Some(b));
    }
}
