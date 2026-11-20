//! Private authority from the pane Hub for work on a current conversation.
use super::owner::BindingRun;
use crate::runtime::agents::{Failure, Result, Target};
use crate::runtime::lifecycle::RunSendGate;
use sodashitsu_protocol::agent_report::State;
use std::sync::{Arc, Weak};

pub(in crate::runtime) struct BindingScope {
    target: Target,
    run: BindingRun,
    generation: Weak<RunSendGate>,
    report: State,
}

impl BindingScope {
    pub(super) fn new(
        target: Target,
        run: BindingRun,
        generation: Weak<RunSendGate>,
        report: State,
    ) -> Self {
        Self {
            target,
            run,
            generation,
            report,
        }
    }

    #[cfg(test)]
    pub(in crate::runtime) fn check_run(&self) -> Result<()> {
        self.target.with_current(|| self.check_live_run())
    }

    pub(in crate::runtime) fn check_report(&self) -> Result<&State> {
        self.target.with_current(|| self.check_live_report())
    }

    pub(in crate::runtime) fn is_for(
        &self,
        context: &Arc<crate::runtime::agents::Context>,
    ) -> bool {
        self.target.is_for(context)
    }

    /// Call only while checking the actual session and current Source elsewhere.
    pub(in crate::runtime) fn check_live_run(&self) -> Result<()> {
        if self.run.is_current() {
            Ok(())
        } else {
            Err(Failure::Changed)
        }
    }

    pub(in crate::runtime) fn check_live_report(&self) -> Result<&State> {
        self.check_live_run()?;
        if self
            .generation
            .upgrade()
            .is_none_or(|generation| generation.while_open(|| ()).is_none())
        {
            return Err(Failure::Changed);
        }
        Ok(&self.report)
    }

    pub(in crate::runtime) fn workspace_epoch(&self) -> u64 {
        self.target.workspace_epoch()
    }

    pub(in crate::runtime) fn check_snapshot(
        &self,
        document: &sodashitsu_domain::SessionDocument,
    ) -> Result<()> {
        self.target.check_snapshot(document)
    }
}
