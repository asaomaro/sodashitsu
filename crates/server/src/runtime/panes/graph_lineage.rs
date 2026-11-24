use super::{
    AuthenticatedJob, State, graph_node_ids, graph_settings_error, graph_tabs, terminal_ids,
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
        // Graph deliveries take these same gates in run ID order.
        let runs = if child.run_id < parent.run_id {
            [child_gate, parent_gate]
        } else {
            [parent_gate, child_gate]
        };
        self.persist_graph_settings(candidate, bytes, Some(runs), live)
            .await
    }

    fn lineage_gate(&self, target: Target) -> Option<Arc<RunSendGate>> {
        let slot = self
            .slots
            .get(&target.pane_id)
            .filter(|slot| slot.active_run(target.run_id))?;
        Some(slot.handle.as_ref()?.binding_run().send_gate)
    }
}
