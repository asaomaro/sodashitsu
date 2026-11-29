//! Classify the one-shot private tab-management response conservatively.
use super::*;
use sodashitsu_protocol::local_tui::{
    MANAGE_TAB_BODY_BYTES, MANAGE_TAB_PATH, TabManagementAction, TabManagementRejection,
    TabManagementReply, TabManagementRequest, TabManagementResult,
};

pub(crate) enum Outcome {
    Success(TabManagementResult),
    Rejected(TabManagementRejection),
    AdmissionRejected(StatusCode),
    Unknown,
}

fn classify(status: StatusCode, bytes: &[u8], action: &TabManagementAction) -> Outcome {
    let Ok(reply) = serde_json::from_slice::<TabManagementReply>(bytes) else {
        return match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::PAYLOAD_TOO_LARGE => {
                Outcome::AdmissionRejected(status)
            }
            _ => Outcome::Unknown,
        };
    };
    match reply {
        TabManagementReply::Ok { result } if status == StatusCode::OK => {
            let valid = match (&result, action) {
                (
                    TabManagementResult::Added {
                        tab_id, selected, ..
                    },
                    TabManagementAction::Add {},
                ) => !tab_id.is_nil() && !selected.pane_id.is_nil() && !selected.run_id.is_nil(),
                (TabManagementResult::Renamed {}, TabManagementAction::Rename { .. }) => true,
                (TabManagementResult::Closed { focus, .. }, TabManagementAction::Close { .. }) => {
                    focus.as_ref().is_none_or(|f| {
                        !f.workspace_id.is_nil() && !f.tab_id.is_nil() && !f.pane_id.is_nil()
                    })
                }
                _ => false,
            };
            if valid {
                Outcome::Success(result)
            } else {
                Outcome::Unknown
            }
        }
        TabManagementReply::Rejected { code } => {
            let expected = match code {
                TabManagementRejection::InvalidInput => StatusCode::BAD_REQUEST,
                TabManagementRejection::Unauthorized => StatusCode::UNAUTHORIZED,
                TabManagementRejection::TargetChanged => StatusCode::CONFLICT,
                TabManagementRejection::Busy => StatusCode::TOO_MANY_REQUESTS,
                TabManagementRejection::SpawnFailed => StatusCode::SERVICE_UNAVAILABLE,
            };
            if status == expected {
                Outcome::Rejected(code)
            } else {
                Outcome::Unknown
            }
        }
        _ => Outcome::Unknown,
    }
}

impl Endpoint {
    pub(crate) async fn manage_tab(
        &self,
        session: &str,
        connection: Uuid,
        request: &TabManagementRequest,
    ) -> Result<Outcome, Error> {
        if serde_json::to_vec(request)
            .map_err(|_| Error::Protocol)?
            .len()
            > MANAGE_TAB_BODY_BYTES
        {
            return Err(Error::Protocol);
        }
        let mut http = self.local_json_post(MANAGE_TAB_PATH, session, request)?;
        http.headers_mut().insert(
            "soda-connection-id",
            connection
                .to_string()
                .parse()
                .map_err(|_| Error::Protocol)?,
        );
        let response = match timeout(OPEN_DEADLINE, self.send(http)).await {
            Ok(Ok(response)) => response,
            _ => return Ok(Outcome::Unknown),
        };
        let status = response.status();
        let bytes = match timeout(OPEN_DEADLINE, bounded_body(response)).await {
            Ok(Ok(bytes)) => bytes,
            _ => return Ok(Outcome::Unknown),
        };
        Ok(classify(status, &bytes, &request.action))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gateway_timeout_is_unknown_after_possible_admission() {
        assert!(
            matches!(
                classify(
                    StatusCode::GATEWAY_TIMEOUT,
                    b"",
                    &TabManagementAction::Add {}
                ),
                Outcome::Unknown
            ),
            "504 can occur after the actor accepted the job"
        );
    }

    #[test]
    fn response_requires_status_and_operation_to_match() {
        let renamed = br#"{"status":"ok","result":{"op":"renamed"}}"#;
        assert!(matches!(
            classify(
                StatusCode::OK,
                renamed,
                &TabManagementAction::Rename {
                    label: String::new()
                }
            ),
            Outcome::Success(_)
        ));
        assert!(matches!(
            classify(
                StatusCode::CONFLICT,
                renamed,
                &TabManagementAction::Rename {
                    label: String::new()
                }
            ),
            Outcome::Unknown
        ));
        assert!(matches!(
            classify(StatusCode::OK, renamed, &TabManagementAction::Add {}),
            Outcome::Unknown
        ));
        assert!(matches!(
            classify(
                StatusCode::OK,
                br#"{"status":"ok","result":{"op":"renamed","extra":1}}"#,
                &TabManagementAction::Rename {
                    label: String::new()
                }
            ),
            Outcome::Unknown
        ));
        assert!(matches!(
            classify(
                StatusCode::SERVICE_UNAVAILABLE,
                b"",
                &TabManagementAction::Add {}
            ),
            Outcome::Unknown
        ));
        assert!(matches!(
            classify(StatusCode::UNAUTHORIZED, b"", &TabManagementAction::Add {}),
            Outcome::AdmissionRejected(_)
        ));
        let busy = br#"{"status":"rejected","code":"busy"}"#;
        assert!(matches!(
            classify(
                StatusCode::TOO_MANY_REQUESTS,
                busy,
                &TabManagementAction::Add {}
            ),
            Outcome::Rejected(_)
        ));
        assert!(matches!(
            classify(
                StatusCode::SERVICE_UNAVAILABLE,
                busy,
                &TabManagementAction::Add {}
            ),
            Outcome::Unknown
        ));
    }
}
