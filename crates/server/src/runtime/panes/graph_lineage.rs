use super::{
    AuthenticatedJob, Job, State, graph_node_ids, graph_settings_error, graph_tabs,
    operator_jobs::PublicationRouting, terminal_ids,
};
use crate::runtime::{Error, Result, lifecycle::RunSendGate};
use sodashitsu_protocol::{agent_report, pane_invocation::Target};
use std::sync::Arc;
use tokio::sync::mpsc;

impl State {
    pub(super) fn take_ready_lineage(&mut self, child: Target) -> Option<Target> {
        let slot = self.slots.get_mut(&child.pane_id)?;
        if !slot.active_run(child.run_id)
            || !matches!(slot.report.parent(), agent_report::State::Reported { .. })
        {
            return None;
        }
        slot.lineage_parent.take()
    }

    pub(super) fn queue_lineage(&self, child: Target, parent: Target) -> Result<()> {
        let route = self
            .graph_job_route
            .as_ref()
            .and_then(mpsc::WeakSender::upgrade)
            .ok_or(Error::Closed)?;
        PublicationRouting::enqueue(&route, &self.operator_publications, |routing| {
            Job::GraphLineage {
                child,
                parent,
                routing,
            }
        })
    }

    pub(super) async fn commit_lineage(
        &mut self,
        child: Target,
        parent: Target,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<()> {
        if child.pane_id == parent.pane_id {
            return Ok(());
        }
        self.ensure_graph_links(live).await?;
        let current = self.current()?;
        let terminals = graph_tabs(&current).flat_map(terminal_ids).collect();
        let saved = self.graph_links.as_ref().ok_or(Error::Internal)?;
        let Some((candidate, bytes)) = saved
            .apply_lineage(
                child.pane_id,
                parent.pane_id,
                &terminals,
                &graph_node_ids(&current),
            )
            .map_err(graph_settings_error)?
        else {
            return Ok(());
        };
        let Some(child_gate) = self.lineage_gate(child) else {
            return Ok(());
        };
        let Some(parent_gate) = self.lineage_gate(parent) else {
            return Ok(());
        };
        if self
            .clients
            .while_running(|| {
                child_gate
                    .while_open(|| parent_gate.while_open(|| ()))
                    .flatten()
            })
            .is_none()
        {
            return Ok(());
        }
        self.persist_graph_settings(candidate, bytes, live).await
    }

    fn lineage_gate(&self, target: Target) -> Option<Arc<RunSendGate>> {
        let slot = self
            .slots
            .get(&target.pane_id)
            .filter(|slot| slot.active_run(target.run_id))?;
        Some(slot.handle.as_ref()?.binding_run().send_gate)
    }
}
