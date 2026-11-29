use super::*;
use crate::connection::pane_arrangement::Outcome;
use sodashitsu_protocol::local_tui::{
    ArrangementRequest as Request, ArrangementResult as ResultValue, ArrangementWitness as Witness,
};

#[derive(Clone)]
pub(super) enum Expected {
    Arrangement(Witness),
    Transfer(sodashitsu_protocol::local_tui::TransferExpected),
}
impl Expected {
    pub(super) fn screen(&self) -> &sodashitsu_protocol::local_tui::ArrangementScreen {
        match self {
            Self::Arrangement(w) => &w.screen,
            Self::Transfer(sodashitsu_protocol::local_tui::TransferExpected::Before { source }) => {
                &source.screen
            }
            Self::Transfer(sodashitsu_protocol::local_tui::TransferExpected::After {
                screen,
                ..
            }) => screen,
        }
    }
}

pub(super) enum Pending {
    Editing,
    Awaiting {
        expected: Expected,
        epoch: Uuid,
        notice: Option<&'static str>,
    },
}
impl Pending {
    pub(super) fn awaiting_draw(&self) -> bool {
        matches!(self, Self::Awaiting { .. })
    }
}
impl Viewer<'_> {
    pub(super) async fn reconcile_arrangement(
        &mut self,
        expected: Expected,
        notice: Option<&'static str>,
    ) -> Result<Option<Exit>, Error> {
        self.overlay_restore_by = None;
        self.signals.tab_management_keys.clear();
        self.suspend_for_switch().await?;
        let endpoint = self.endpoint;
        let session = self.session;
        let mut connected = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                connected = Some(
                    endpoint
                        .connect_tab(expected.screen().tab_id, session)
                        .await,
                );
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let mut candidate = match connected {
            Some(Ok(c)) => c,
            _ => {
                return self
                    .arrangement_exit("Arrangement destination unavailable")
                    .await;
            }
        };
        if candidate
            .verify_arrangement_screen(expected.screen())
            .is_err()
        {
            return self
                .arrangement_exit("Arrangement destination changed")
                .await;
        }

        let mut verified = None;
        let grant = candidate.management_connection_id();
        let exit = self
            .signals
            .guard(self.terminal, async {
                verified = Some(verify(&endpoint, session, grant, &expected).await);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        if !matches!(verified, Some(true)) {
            return self
                .arrangement_exit("Arrangement could not be verified")
                .await;
        }
        let stopped = expected
            .screen()
            .input
            .is_none()
            .then_some(expected.screen().selected_pane_id);
        if let Some(exit) = self
            .display_tab_with_stopped(candidate, false, stopped.is_some(), stopped)
            .await?
        {
            return Ok(Some(exit));
        }
        self.layout_pending = Some(Pending::Awaiting {
            expected,
            epoch: self.connection_epoch,
            notice,
        });
        Ok(None)
    }
    pub(super) fn arrangement_projection_ready(&self) -> bool {
        self.queued.is_empty()
            && self.signals.restore_by.is_none()
            && self.overlay_restore_by.is_none()
            && self.signals.reply_by().is_none()
            && self.signals.machine_key.is_none()
            && self.signals.cycle.is_none()
            && self.signals.pane_direction.is_none()
            && self.signals.tab_move.is_none()
            && self.signals.workspace_key.is_none()
            && self.signals.question_key.is_none()
            && self.signals.waiting_key.is_none()
            && self.signals.fork_key.is_none()
            && self.signals.fork_branch_keys.is_empty()
            && self.signals.schedule_keys.is_empty()
            && self.signals.history_key.is_none()
            && self.signals.git_keys.is_empty()
            && self.signals.tab_management_keys.is_empty()
            && self.signals.edit_tab.is_none()
            && self.connection.is_settled()
            && self.panes.values().all(|p| {
                !p.projection.has_pending()
                    && p.painted
                    && p.projection
                        .current()
                        .is_some_and(|s| p.acknowledged == Some(s.sequence()))
            })
    }
    fn arrangement_local_matches(&mut self, expected: &Expected, epoch: Uuid) -> bool {
        let input = expected.screen().input.as_ref();
        let selected = expected.screen().selected_pane_id;
        epoch == self.connection_epoch
            && self
                .connection
                .verify_arrangement_screen(expected.screen())
                .is_ok()
            && match input {
                Some(run) => {
                    self.active == Some(selected)
                        && !self.require_pane_choice
                        && self.arrangement_stopped_selection.is_none()
                        && self
                            .panes
                            .get(&selected)
                            .is_some_and(|p| p.target.run_id == run.run_id)
                }
                None => {
                    self.active.is_none()
                        && self.require_pane_choice
                        && self.arrangement_stopped_selection == Some(selected)
                }
            }
            && self.arrangement_projection_ready()
    }
    fn arrangement_final_exit(expected: &Expected, message: &str) -> Option<Exit> {
        Some(Exit::TabManagementOutcome(Cow::Owned(format!(
            "{}: {}",
            &expected.screen().selected_pane_id.simple().to_string()[..8],
            message
        ))))
    }
    pub(super) async fn finish_arrangement(&mut self) -> Result<Option<Exit>, Error> {
        let Some(Pending::Awaiting {
            expected,
            epoch,
            notice,
        }) = self.layout_pending.take()
        else {
            return Err(connection::Error::Protocol.into());
        };
        self.layout_pending = Some(Pending::Editing);
        if !self.arrangement_local_matches(&expected, epoch) {
            return Ok(Self::arrangement_final_exit(
                &expected,
                "Arrangement changed after drawing",
            ));
        }

        let endpoint = self.endpoint;
        let session = self.session;
        let grant = self.connection.management_connection_id();
        let mut verified = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                verified = Some(verify(&endpoint, session, grant, &expected).await);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        if !matches!(verified, Some(true)) || !self.arrangement_local_matches(&expected, epoch) {
            return Ok(Self::arrangement_final_exit(
                &expected,
                "Arrangement final verification failed",
            ));
        }
        if let Some(input) = self.signals.input.as_mut() {
            input.quarantine_batch_tail();
            if let Some(notice) = notice {
                input.set_priority_notice(Some(Cow::Borrowed(notice)));
            }
        }
        self.witness = None;
        if let Some(exit) = self.redraw().await? {
            return Ok(Some(exit));
        }
        if !self.arrangement_local_matches(&expected, epoch) {
            return Ok(Self::arrangement_final_exit(
                &expected,
                "Arrangement changed during redraw",
            ));
        }
        if let Some(run) = &expected.screen().input {
            let valid = self.witness.as_ref().is_some_and(|w| {
                w.owner.connection_epoch == epoch
                    && w.owner.scope == self.connection.selection.scope
                    && w.owner.target.pane_id == run.pane_id
                    && w.owner.target.run_id == run.run_id
                    && self
                        .panes
                        .get(&run.pane_id)
                        .is_some_and(|p| p.acknowledged == Some(w.stamp.sequence))
            });
            if !valid {
                return Ok(Self::arrangement_final_exit(
                    &expected,
                    "Arrangement redraw could not be verified",
                ));
            }
        }
        self.layout_pending = None;
        self.resume_input()?;
        Ok(None)
    }
}

async fn verify(
    endpoint: &crate::connection::Endpoint,
    session: &str,
    grant: Uuid,
    expected: &Expected,
) -> bool {
    match expected {
        Expected::Arrangement(w) => matches!(
            endpoint
                .arrange_pane(
                    session,
                    grant,
                    &Request::Verify {
                        expected: w.clone()
                    }
                )
                .await,
            Ok(Outcome::Success(ResultValue::Verified {}))
        ),
        Expected::Transfer(w) => matches!(
            endpoint
                .transfer_pane(
                    session,
                    grant,
                    &sodashitsu_protocol::local_tui::TransferRequest::Verify {
                        expected: w.clone()
                    }
                )
                .await,
            Ok(crate::connection::pane_transfer::Outcome::Success(
                sodashitsu_protocol::local_tui::TransferResult::Verified {}
            ))
        ),
    }
}
