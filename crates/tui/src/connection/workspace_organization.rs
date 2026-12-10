//! Normal-session organization requests; a lost response is never retried.
use super::*;
use sodashitsu_protocol::workspace_organization::{self as wire, Reply, Request};

pub(crate) enum Outcome { Success, Rejected, Unknown }
fn classify(status: StatusCode, bytes: &[u8], request: &Request) -> Outcome {
    if let Ok(value) = sodashitsu_protocol::json::parse(bytes, sodashitsu_protocol::json::Limits {input_bytes:4096,output_bytes:4096,max_depth:4,max_nodes:32}) {
        let code = value.as_object().filter(|m|m.len()==1).and_then(|m|m.get("error")).and_then(|v|v.as_object()).filter(|m|m.len()==1).and_then(|m|m.get("code")).and_then(|v|v.as_str());
        if matches!((status,code), (StatusCode::UNAUTHORIZED,Some("authentication_required")) | (StatusCode::FORBIDDEN,Some("origin_or_host_rejected")) | (StatusCode::PAYLOAD_TOO_LARGE,Some("input_limit"))) { return Outcome::Rejected; }
    }
    match serde_json::from_slice::<Reply>(bytes) {
        Ok(Reply::Ok { op, result, target_id }) if status == StatusCode::OK
            && (op, target_id) == request.identity()
            && (!matches!(request, Request::CreateGroup { .. } | Request::DeleteGroup { .. }) || result == wire::ChangeResult::Changed) => Outcome::Success,
        Ok(Reply::Rejected { code }) if status == match code {
            wire::Rejection::InvalidInput => StatusCode::BAD_REQUEST,
            wire::Rejection::Unauthorized => StatusCode::UNAUTHORIZED,
            wire::Rejection::TargetChanged => StatusCode::CONFLICT,
            wire::Rejection::Busy => StatusCode::TOO_MANY_REQUESTS,
            wire::Rejection::SaveFailed => StatusCode::SERVICE_UNAVAILABLE,
        } => Outcome::Rejected,
        _ => Outcome::Unknown,
    }
}
impl Endpoint {
    pub(crate) async fn organize_workspace(&self, session: &str, request: &Request) -> Result<Outcome, Error> {
        if serde_json::to_vec(request).map_err(|_| Error::Protocol)?.len() > wire::MAX_BODY_BYTES { return Err(Error::Protocol); }
        let http = self.local_json_post(wire::PATH, session, request)?;
        let response = match timeout(OPEN_DEADLINE, self.send(http)).await { Ok(Ok(r)) => r, _ => return Ok(Outcome::Unknown) };
        let status = response.status();
        let bytes = match timeout(OPEN_DEADLINE, bounded_body_with_limit(response, 4096)).await { Ok(Ok(b)) => b, _ => return Ok(Outcome::Unknown) };
        Ok(classify(status, &bytes, request))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_organization_matches_status_op_and_identity() {
        let id = Uuid::new_v4();
        let request = Request::CreateGroup {group_id:id, label:"a".into()};
        let body = serde_json::to_vec(&Reply::Ok {op:wire::Op::CreateGroup,result:wire::ChangeResult::Changed,target_id:Some(id)}).unwrap();
        assert!(matches!(classify(StatusCode::OK, &body, &request), Outcome::Success));
        assert!(matches!(classify(StatusCode::CONFLICT, &body, &request), Outcome::Unknown));
        let other = Request::CreateGroup {group_id:Uuid::new_v4(),label:"a".into()};
        assert!(matches!(classify(StatusCode::OK, &body, &other), Outcome::Unknown));
    }
}
