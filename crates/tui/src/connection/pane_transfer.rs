//! Single-attempt private transport for pane transfers.
use super::*;
use sodashitsu_protocol::local_tui::{
    MOVE_PANE_BODY_BYTES, MOVE_PANE_PATH, TransferDestination, TransferExpected, TransferRejection,
    TransferReply, TransferRequest, TransferResult,
};

pub(crate) enum Outcome {
    Success(TransferResult),
    Rejected(TransferRejection),
    AdmissionRejected(StatusCode),
    Unknown,
}

fn valid_label(label: &str) -> bool {
    label.len() <= 128 && !label.chars().any(char::is_control)
}

fn classify(status: StatusCode, bytes: &[u8], request: &TransferRequest, grant: Uuid) -> Outcome {
    let Ok(reply) = serde_json::from_slice::<TransferReply>(bytes) else {
        return if matches!(
            status,
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::PAYLOAD_TOO_LARGE
        ) {
            Outcome::AdmissionRejected(status)
        } else {
            Outcome::Unknown
        };
    };
    match reply {
        TransferReply::Ok { result } if status == StatusCode::OK => {
            let valid = match (&result, request) {
                (
                    TransferResult::Begun {
                        source,
                        source_label,
                        targets,
                    },
                    TransferRequest::Begin { screen },
                ) => {
                    let mut workspaces = std::collections::HashSet::new();
                    let mut tabs = std::collections::HashSet::new();
                    let mut total = 0usize;
                    source.screen == *screen
                        && source.edit_connection_id == grant
                        && valid_label(source_label)
                        && targets.len() <= 64
                        && targets.iter().all(|w| {
                            let mut new_tabs = 0;
                            !w.workspace_id.is_nil()
                                && workspaces.insert(w.workspace_id)
                                && valid_label(&w.label)
                                && w.choices.iter().all(|c| {
                                    total += 1;
                                    c.tab_label.as_ref().is_none_or(|s| valid_label(s))
                                        && match &c.destination {
                                            TransferDestination::Existing {
                                                workspace_id,
                                                tab_id,
                                            } => {
                                                *workspace_id == w.workspace_id
                                                    && !tab_id.is_nil()
                                                    && tabs.insert(*tab_id)
                                                    && c.anchor_id.is_some_and(|id| !id.is_nil())
                                            }
                                            TransferDestination::NewTab { workspace_id } => {
                                                new_tabs += 1;
                                                *workspace_id == w.workspace_id
                                                    && c.anchor_id.is_none()
                                                    && c.tab_label.is_none()
                                            }
                                        }
                                })
                                && new_tabs <= 1
                        })
                        && total <= 128
                        && tabs.len() <= 64
                }
                (
                    TransferResult::Prepared { plan },
                    TransferRequest::Prepare {
                        source,
                        destination,
                        choice_digest,
                    },
                ) => {
                    plan.source == *source
                        && plan.destination == *destination
                        && plan.choice_digest == *choice_digest
                        && !plan.reserved_id.is_nil()
                        && matches!(&plan.after, TransferExpected::After { screen, edit_connection_id, previous_workspace_id, previous_tab_id, .. }
                            if super::pane_arrangement::valid_screen(screen) && *edit_connection_id == grant && *previous_workspace_id == source.screen.workspace_id && *previous_tab_id == source.screen.tab_id && screen.selected_pane_id == source.screen.selected_pane_id && screen.input == source.screen.input
                              && match destination { TransferDestination::Existing { workspace_id, tab_id } => screen.workspace_id == *workspace_id && screen.tab_id == *tab_id, TransferDestination::NewTab { workspace_id } => screen.workspace_id == *workspace_id && screen.tab_id == plan.reserved_id })
                }
                (TransferResult::Applied { after }, TransferRequest::Apply { plan }) => {
                    *after == plan.after
                }
                (TransferResult::Verified {}, TransferRequest::Verify { .. }) => true,
                _ => false,
            };
            if valid {
                Outcome::Success(result)
            } else {
                Outcome::Unknown
            }
        }
        TransferReply::Rejected { code }
            if status
                == match code {
                    TransferRejection::InvalidInput => StatusCode::BAD_REQUEST,
                    TransferRejection::Unauthorized => StatusCode::UNAUTHORIZED,
                    TransferRejection::Busy => StatusCode::TOO_MANY_REQUESTS,
                    _ => StatusCode::CONFLICT,
                } =>
        {
            Outcome::Rejected(code)
        }
        _ => Outcome::Unknown,
    }
}

impl Endpoint {
    pub(crate) async fn transfer_pane(
        &self,
        session: &str,
        connection: Uuid,
        request: &TransferRequest,
    ) -> Result<Outcome, Error> {
        if serde_json::to_vec(request)
            .map_err(|_| Error::Protocol)?
            .len()
            > MOVE_PANE_BODY_BYTES
        {
            return Err(Error::Protocol);
        }
        let mut http = self.local_json_post(MOVE_PANE_PATH, session, request)?;
        http.headers_mut().insert(
            "soda-connection-id",
            connection
                .to_string()
                .parse()
                .map_err(|_| Error::Protocol)?,
        );
        let response = match timeout(OPEN_DEADLINE, self.send(http)).await {
            Ok(Ok(r)) => r,
            _ => return Ok(Outcome::Unknown),
        };
        let status = response.status();
        let bytes = match timeout(
            OPEN_DEADLINE,
            bounded_body_with_limit(response, MOVE_PANE_BODY_BYTES),
        )
        .await
        {
            Ok(Ok(b)) => b,
            _ => return Ok(Outcome::Unknown),
        };
        Ok(classify(status, &bytes, request, connection))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::local_tui::ArrangementScreen;
    #[test]
    fn begun_rejects_duplicate_workspaces_and_long_labels() {
        use sodashitsu_protocol::local_tui::{
            TransferChoice, TransferSource, TransferTargetWorkspace,
        };
        let screen = ArrangementScreen {
            workspace_id: Uuid::from_u128(1),
            tab_id: Uuid::from_u128(2),
            selected_pane_id: Uuid::from_u128(3),
            layout_digest: [0; 32],
            visible_runs: vec![],
            input: None,
            saved_focus: None,
        };
        let grant = Uuid::from_u128(4);
        let request = TransferRequest::Begin {
            screen: screen.clone(),
        };
        let target = TransferTargetWorkspace {
            workspace_id: Uuid::from_u128(5),
            label: "target".into(),
            choices: vec![TransferChoice {
                destination: TransferDestination::NewTab {
                    workspace_id: Uuid::from_u128(5),
                },
                tab_label: None,
                anchor_id: None,
                disabled: None,
                digest: [0; 32],
            }],
        };
        let response = |targets| {
            serde_json::to_vec(&TransferReply::Ok {
                result: TransferResult::Begun {
                    source: TransferSource {
                        screen: screen.clone(),
                        edit_connection_id: grant,
                        digest: [0; 32],
                    },
                    source_label: "source".into(),
                    targets,
                },
            })
            .unwrap()
        };
        assert!(matches!(
            classify(
                StatusCode::OK,
                &response(vec![target.clone()]),
                &request,
                grant
            ),
            Outcome::Success(_)
        ));
        assert!(matches!(
            classify(
                StatusCode::OK,
                &response(vec![target.clone(), target.clone()]),
                &request,
                grant
            ),
            Outcome::Unknown
        ));
        let mut bad = target;
        bad.label = "x".repeat(129);
        assert!(matches!(
            classify(StatusCode::OK, &response(vec![bad]), &request, grant),
            Outcome::Unknown
        ));
    }
    #[test]
    fn prepared_binds_owner_destination_reserved_and_selected_run() {
        use sodashitsu_protocol::local_tui::{DisplayedRun, TransferPlan, TransferSource};
        let run = DisplayedRun {
            pane_id: Uuid::from_u128(3),
            run_id: Uuid::from_u128(8),
        };
        let screen = ArrangementScreen {
            workspace_id: Uuid::from_u128(1),
            tab_id: Uuid::from_u128(2),
            selected_pane_id: run.pane_id,
            layout_digest: [0; 32],
            visible_runs: vec![run.clone()],
            input: Some(run),
            saved_focus: None,
        };
        let owner = Uuid::from_u128(4);
        let source = TransferSource {
            screen: screen.clone(),
            edit_connection_id: owner,
            digest: [0; 32],
        };
        let destination = TransferDestination::NewTab {
            workspace_id: Uuid::from_u128(5),
        };
        let reserved = Uuid::from_u128(6);
        let mut after_screen = screen;
        after_screen.workspace_id = Uuid::from_u128(5);
        after_screen.tab_id = reserved;
        let expected = TransferExpected::After {
            screen: after_screen,
            edit_connection_id: owner,
            previous_workspace_id: Uuid::from_u128(1),
            previous_tab_id: Uuid::from_u128(2),
            digest: [0; 32],
        };
        let plan = TransferPlan {
            source: source.clone(),
            destination: destination.clone(),
            choice_digest: [1; 32],
            scope_digest: [2; 32],
            reserved_id: reserved,
            closes_tab: true,
            closes_workspace: true,
            after: expected.clone(),
            digest: [3; 32],
        };
        let request = TransferRequest::Prepare {
            source,
            destination,
            choice_digest: [1; 32],
        };
        let check = |plan: TransferPlan, grant| {
            let bytes = serde_json::to_vec(&TransferReply::Ok {
                result: TransferResult::Prepared { plan },
            })
            .unwrap();
            matches!(
                classify(StatusCode::OK, &bytes, &request, grant),
                Outcome::Success(_)
            )
        };
        assert!(check(plan.clone(), owner));
        assert!(!check(plan.clone(), Uuid::from_u128(99)));
        let mut wrong = plan.clone();
        wrong.destination = TransferDestination::NewTab {
            workspace_id: Uuid::from_u128(9),
        };
        assert!(!check(wrong, owner));
        let mut wrong = plan.clone();
        wrong.reserved_id = Uuid::from_u128(9);
        assert!(!check(wrong, owner));
        let mut wrong = plan.clone();
        if let TransferExpected::After { screen, .. } = &mut wrong.after {
            screen.selected_pane_id = Uuid::from_u128(9);
        }
        assert!(!check(wrong, owner));
        let mut wrong = plan;
        if let TransferExpected::After { screen, .. } = &mut wrong.after {
            screen.input = None;
            screen.visible_runs.clear();
        }
        assert!(!check(wrong, owner));
        let verify = TransferRequest::Verify { expected };
        let body = br#"{"status":"ok","result":{"op":"verified"}}"#;
        assert!(matches!(
            classify(StatusCode::OK, body, &verify, Uuid::from_u128(99)),
            Outcome::Success(TransferResult::Verified {})
        ));
    }
    #[test]
    fn malformed_and_wrong_operation_are_unknown() {
        let req = TransferRequest::Begin {
            screen: ArrangementScreen {
                workspace_id: Uuid::from_u128(1),
                tab_id: Uuid::from_u128(2),
                selected_pane_id: Uuid::from_u128(3),
                layout_digest: [0; 32],
                visible_runs: vec![],
                input: None,
                saved_focus: None,
            },
        };
        assert!(matches!(
            classify(StatusCode::OK, b"{", &req, Uuid::from_u128(4)),
            Outcome::Unknown
        ));
        assert!(matches!(
            classify(
                StatusCode::OK,
                br#"{"status":"ok","result":{"op":"verified"}}"#,
                &req,
                Uuid::from_u128(4)
            ),
            Outcome::Unknown
        ));
        assert!(matches!(
            classify(
                StatusCode::SERVICE_UNAVAILABLE,
                br#"{"status":"outcome_unknown"}"#,
                &req,
                Uuid::from_u128(4)
            ),
            Outcome::Unknown
        ));
    }
}
