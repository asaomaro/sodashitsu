use super::*;
use crate::runtime::agents::{self, Failure};
use sodashitsu_agent_observation::Status as AgentStatus;

impl State {
    /// Only forwards a typed, admitted request; never waits for process observation IO here.
    pub(super) async fn agent_job(&mut self, job: agents::Job) {
        let target = job.admission.target();
        let request = target.request();
        let checked = (|| {
            if !target.is_for(&self.agents) {
                return Err(Failure::Unauthorized);
            }
            target.check()?;
            if job.reply.is_closed() {
                return Err(Failure::Cancelled);
            }
            let slot = self
                .slots
                .get(&request.pane_id())
                .ok_or(Failure::NotFound)?;
            if slot.run_id != Some(request.run_id()) {
                return Err(Failure::Changed);
            }
            Ok(())
        })();
        if let Err(error) = checked {
            job.reject(error);
            return;
        }
        let slot = self.slots.get_mut(&request.pane_id()).unwrap();
        // refresh only joins a completed owner. A live owner's observation drain is never awaited.
        if let Err(_) = slot.refresh().await {
            self.clients.fault();
            job.reject(Failure::Internal);
            return;
        }
        match &slot.handle {
            Some(handle) => {
                #[cfg(target_os = "linux")]
                if target.graph_delivery_proof().is_some() {
                    self.graph_sampling
                        .yield_for_input(request.pane_id(), tokio::time::Instant::now());
                }
                handle.observe_agent(job)
            }
            None => {
                #[cfg(target_os = "linux")]
                let retired_name = self.agents.names.remove_run(request);
                let value = agents::reply(request, AgentStatus::NotRunning);
                let result = target.with_current(|| value);
                let _ = job.reply.send(result);
                #[cfg(target_os = "linux")]
                drop(retired_name);
            }
        }
    }
}
