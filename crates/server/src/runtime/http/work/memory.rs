//! HTTP adapter for the bounded, local work memory service.
use super::*;
use sodashitsu_protocol::work_memory as core;

pub(super) const PATH: &str = "/api/v1/work/memory";
pub(super) const BODY_BYTES: usize = core::HTTP_BYTES;

#[derive(Clone, Copy)]
pub(super) struct LimitResponse;

pub(super) fn limit() -> Response {
    let mut response = (
        StatusCode::PAYLOAD_TOO_LARGE,
        Json(json!({"error":{"code":"work_memory_limit"}})),
    )
        .into_response();
    response.extensions_mut().insert(LimitResponse);
    response
}

fn error_response(error: Error) -> Response {
    if error == Error::ResourceLimit {
        limit()
    } else {
        binding_error(error)
    }
}

pub(super) async fn execute(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if shared.actor.is_some() {
        return error(Failure::NotFound);
    }
    let result = async {
        let caller = input(&headers, &shared).map_err(error)?;
        if caller.session().is_bridge() {
            return Err(error(Failure::Unauthorized));
        }
        let request = core::NormalRequest::parse(&body).map_err(|reason| match reason {
            core::Error::Invalid => error(Failure::Invalid),
            core::Error::Limit => limit(),
        })?;
        let output = shared
            .work_binding
            .execute_normal_memory(caller, request)
            .await
            .map_err(error_response)?;
        Ok((
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            output,
        )
            .into_response())
    }
    .await;
    result.unwrap_or_else(|response| response)
}
