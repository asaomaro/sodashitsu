//! A-side authority for a local/remote graph delivery.
use crate::runtime::{
    agents::Target,
    lifecycle::{Clients, RunSendGate},
    machines::graph_proof::RemoteProof,
    panes::{PinnedActor, Source},
};
use sodashitsu_domain::graph_links::{
    DeliveryReservation,
    trigger::{Actor, Cause},
};
use std::{
    sync::{Arc, OnceLock},
    time::Instant,
};

/// No A lock crosses the network await. The same proof is checked again for
/// each physical poll of this one delivery's dedicated channel.
pub(in crate::runtime::panes) struct MixedWrite {
    pub source: Source,
    pub clients: Arc<Clients>,
    pub local: Target,
    pub local_actor: Actor,
    pub local_cause: Option<Cause>,
    pub remote: RemoteProof,
    pub rule: Arc<RunSendGate>,
    pub deadline: Instant,
    reservation: OnceLock<DeliveryReservation>,
    local_source: bool,
    source_pin: OnceLock<PinnedActor>,
    source_output: OnceLock<sodashitsu_pty::OutputStamp>,
}
impl MixedWrite {
    pub fn new(
        source: Source,
        clients: Arc<Clients>,
        local: Target,
        local_actor: Actor,
        local_cause: Option<Cause>,
        remote: RemoteProof,
        rule: Arc<RunSendGate>,
        deadline: Instant,
        local_source: bool,
    ) -> Option<Arc<Self>> {
        if local.graph_selection().is_none()
            || local.request().run_id() != local_actor.run_id
            || Instant::now() >= deadline
        {
            return None;
        }
        Some(Arc::new(Self {
            source,
            clients,
            local,
            local_actor,
            local_cause,
            remote,
            rule,
            deadline,
            local_source,
            source_pin: OnceLock::new(),
            source_output: OnceLock::new(),
            reservation: OnceLock::new(),
        }))
    }
    pub fn local_is_source(&self) -> bool {
        self.local_source
    }
    pub fn commit_reservation(&self, reservation: DeliveryReservation) -> bool {
        self.reservation.set(reservation).is_ok()
    }
    pub fn set_source_material(
        &self,
        pin: PinnedActor,
        output: Option<sodashitsu_pty::OutputStamp>,
    ) -> bool {
        if matches!(self.local_cause, Some(Cause::Approval(_))) && output.is_none() {
            return false;
        }
        if let Some(output) = output
            && self.source_output.set(output).is_err()
        {
            return false;
        }
        self.source_pin.set(pin).is_ok()
    }
    pub fn write_if_current<T>(&self, write: impl FnOnce() -> T) -> Option<T> {
        self.reservation.get()?;
        self.with_current(|| {
            if self.local_source {
                let pin = self.source_pin.get()?;
                if Instant::now() >= pin.expires || !pin.current() {
                    return None;
                }
            }
            match self.source_output.get() {
                Some(output) => output.with_current(write),
                None => Some(write()),
            }
        })
        .flatten()
    }
    pub fn with_current<T>(&self, write: impl FnOnce() -> T) -> Option<T> {
        if Instant::now() >= self.deadline {
            return None;
        }
        let workspace = self.local.request().workspace_id();
        self.clients.while_running(|| {
            self.source
                .with_workspace_epochs(&[(workspace, self.local.workspace_epoch())], |document| {
                    self.local.check_snapshot(document).ok()?;
                    let _rule = self.rule.lock_open()?;
                    let selection = self.local.graph_selection()?;
                    let _run = selection.run().lock_current()?;
                    let _actor = selection.lock_observed(
                        self.local_actor.agent_id,
                        self.local_cause,
                        Instant::now(),
                    )?;
                    if Instant::now() >= self.deadline {
                        return None;
                    }
                    self.remote.with_current(write)
                })
                .ok()
                .flatten()
        })
    }
}
